//! src/hooks/push-guard.ts `checkWorkerPush` birebir.

use crate::text::{is_js_ws, js_re, js_trim};
use regex::Regex;
use std::sync::OnceLock;

pub const NOT_PATTERN: &str = "çalışan push reddedildi: komut tam kalıba uymuyor (izinli: [cd <dizin> && ]git push [-u] origin vlad/<kendi-id> [2>&1]; commit mesajında git+push geçiyorsa `git commit -F <dosya>`)";
pub const NOT_OWN: &str = "çalışan push reddedildi: yalnız kendi vlad/<id> dalı";

fn re(cell: &'static OnceLock<Regex>, src: &str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(&js_re(src)).expect("statik regex"))
}

const LONG_ARG: [&str; 6] = ["--git-dir", "--work-tree", "--namespace", "--super-prefix", "--config-env", "--attr-source"]; // `--exec-path` ayrı argüman almaz

/// TS `decodeAnsiC` birebir: `$'…'` içeriğini çözer; çözülmüş `'` atılır.
fn decode_ansi_c(body: &str) -> String {
    let b: Vec<char> = body.chars().collect();
    let mut o = String::new();
    let mut i = 0;
    while i < b.len() {
        let ch = b[i];
        if ch != '\\' || i + 1 >= b.len() { o.push(ch); i += 1; continue; }
        let n = b[i + 1];
        i += 2;
        match n {
            'n' => o.push('\n'),
            't' => o.push('\t'),
            'r' => o.push('\r'),
            'v' => o.push('\x0B'),
            'f' => o.push('\x0C'),
            'x' | 'u' | 'U' => {
                let max = match n { 'x' => 2, 'u' => 4, _ => 8 };
                let mut h = String::new();
                while h.len() < max && i < b.len() && b[i].is_ascii_hexdigit() { h.push(b[i]); i += 1; }
                if let Some(c) = u32::from_str_radix(&h, 16).ok().and_then(char::from_u32) { o.push(c); }
            }
            '0'..='7' => {
                let mut d = String::from(n);
                while d.len() < 3 && i < b.len() && ('0'..='7').contains(&b[i]) { d.push(b[i]); i += 1; }
                if let Some(c) = u32::from_str_radix(&d, 8).ok().and_then(char::from_u32) { o.push(c); }
            }
            _ => o.push(n),
        }
    }
    o.retain(|c| c != '\'');
    o
}

fn is_family(x: &str) -> bool {
    let t = x.to_ascii_lowercase(); // harf duyarsız: APFS'te `git Send-Pack` git-send-pack'i bulur
    let t = t.as_str();
    t == "send-pack" || t == "http-push" || t.strip_prefix("remote-").is_some_and(|r| !r.is_empty() && r.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '+' | '.' | '-')))
}

/// TS `tokenize` birebir: `\x` kaçışı, `$(…)`/ters tırnak tek sözcük, `;&|(){}` ayrı sözcük; group=true tırnak içini tek sözcükte tutar.
fn tokenize(s: &str, group: bool) -> Vec<String> {
    let s: Vec<char> = s.chars().collect();
    let n = s.len();
    let mut out: Vec<String> = Vec::new();
    let mut cur = String::new();
    let mut has = false;
    let mut i = 0;
    let sl = |a: usize, b: usize| -> String { s[a.min(n)..b.min(n).max(a.min(n))].iter().collect() };
    while i < n {
        let ch = s[i];
        if ch == '\\' {
            if i + 1 < n { cur.push(s[i + 1]); has = true; }
            i += 2;
            continue;
        }
        if ch == '$' && i + 1 < n && (s[i + 1] == '\'' || s[i + 1] == '"') { i += 1; continue; } // ANSI-C/yerelleştirilmiş tırnak
        if ch == '"' || ch == '\'' {
            if group {
                let e = (i + 1..n).find(|&k| s[k] == ch).unwrap_or(n);
                cur.push_str(&sl(i + 1, e));
                has = true;
                i = e + 1;
            } else {
                i += 1;
            }
            continue;
        }
        if ch == '$' && i + 1 < n && s[i + 1] == '(' {
            let mut d = 0i32;
            let mut j = i + 1;
            while j < n {
                let q = s[j];
                if q == '\'' || q == '"' {
                    match (j + 1..n).find(|&k| s[k] == q) { Some(e) => j = e, None => break }
                } else if q == '\\' { j += 1; } else if q == '(' { d += 1; } else if q == ')' { d -= 1; if d == 0 { break; } }
                j += 1;
            }
            cur.push_str(&sl(i, j + 1));
            has = true;
            i = j + 1;
            continue;
        }
        if ch == '`' {
            let e = (i + 1..n).find(|&k| s[k] == '`').unwrap_or(n - 1);
            cur.push_str(&sl(i, e + 1));
            has = true;
            i = e + 1;
            continue;
        }
        if is_js_ws(ch) {
            if has { out.push(std::mem::take(&mut cur)); has = false; }
            i += 1;
            continue;
        }
        if ch == '&' && (cur.ends_with('>') || cur.ends_with('<')) { cur.push(ch); i += 1; continue; } // 2>&1
        if ";&|(){}".contains(ch) {
            if has { out.push(std::mem::take(&mut cur)); has = false; }
            out.push(ch.to_string());
            i += 1;
            continue;
        }
        cur.push(ch);
        has = true;
        i += 1;
    }
    if has { out.push(cur); }
    out
}

/// 0 yönlendirme değil, 1 tek sözcük, 2 sonraki sözcüğü de tüketir.
fn redirect(o: &str) -> u8 {
    let r = o.trim_start_matches(|c: char| c.is_ascii_digit());
    if r.starts_with('>') || r.starts_with('<') {
        if r.trim_start_matches(['<', '>', '&']).is_empty() { 2 } else { 1 }
    } else {
        0
    }
}

fn is_sep(x: &str) -> bool {
    let mut it = x.chars();
    matches!((it.next(), it.next()), (Some(c), None) if ";&|(){}".contains(c))
}

/// Yürütülebilir adı: son `/` ya da `\` sonrası, ASCII küçük harf, `.exe` atılmış.
fn bin_of(tok: &str) -> String {
    let n = tok.rsplit(['/', '\\']).next().unwrap_or("").to_ascii_lowercase();
    n.strip_suffix(".exe").map(str::to_string).unwrap_or(n)
}

thread_local! { static WORK: std::cell::Cell<usize> = const { std::cell::Cell::new(0) }; }
const WORK_LIMIT: usize = 600_000;
/// Genel boyut sınırı (TS `MAX_WORKER_CMD` ile aynı): çalışanda bundan uzun Bash komutu ayrıştırılmadan reddedilir.
pub const MAX_WORKER_CMD: usize = 16384;
pub const CMD_TOO_LONG: &str = "komut çok uzun (en çok 16384 karakter); dosyaya yazıp betik olarak çalıştır";

/// Gönderimi etkileyen ya da komut çalıştıran anahtarlar (TS `PUSH_KEY`).
fn is_push_key(l: &str) -> bool {
    ["alias.", "url.", "remote.", "include.", "includeif.", "credential.", "pager.", "filter.", "diff.", "merge.", "gpg.", "sequence.editor", "interactive.difffilter"].iter().any(|p| l.starts_with(p))
        || l.strip_prefix("core.").is_some_and(|r| ["pager", "sshcommand", "editor", "fsmonitor", "hookspath", "gitproxy", "askpass"].iter().any(|p| r.starts_with(p)))
}
/// `rename-section` hedefi olursa gönderim anahtarlarını üreten bölümler (TS `PUSH_SECTION`).
fn is_push_section(l: &str) -> bool {
    ["alias", "url", "remote", "include", "includeif", "credential", "pager", "filter", "diff", "merge", "gpg", "core", "sequence", "interactive"].iter().any(|s| l.strip_prefix(s).is_some_and(|r| r.is_empty() || r.starts_with('.')))
}
fn is_dyn(s: &str) -> bool {
    s.contains(['$', '`', '*', '?', '['])
}

/// T20261130-03 R2 (TS `configScope`): 0 hafif (aile adı + değerin kendi içi), 1 tam (eski davranış), 2 ret.
/// Tam: PUSH_KEY sözcüğü ya da son konumsal dışında dinamik/joker konumsal. Ret: `rename-section` hedefi gönderim bölümü ya da dinamik.
fn config_scope(t: &[String]) -> u8 {
    let end = t.iter().position(|x| is_sep(x) || bin_of(x) == "git").unwrap_or(t.len()); // sonraki `git` kendi turunda taranır → doğrusal
    let args = &t[..end];
    let mut pos: Vec<&str> = Vec::new();
    let (mut rename, mut full, mut opts, mut last_pos_dyn) = (false, false, true, false);
    let mut dyn_words = 0usize;
    let mut k = 0;
    while k < args.len() {
        let a = args[k].as_str();
        let l = a.to_ascii_lowercase();
        if is_push_key(&l) { full = true; }
        if l == "rename-section" || (l.len() >= 5 && "--rename-section".starts_with(l.as_str())) { rename = true; } // parse-options tekil önek kabul eder
        let r = redirect(a);
        if r == 2 {
            k += 2; // yönlendirme hedefi argv'ye girmez
            continue;
        }
        k += 1;
        if r == 1 { continue; }
        if is_dyn(a) { dyn_words += 1; } // seçenek, seçenek argümanı ya da konumsal: sözcük bölünmesi konumu kaydırabilir
        if opts && a == "--" {
            opts = false;
            continue;
        }
        if opts && cfg_val_opt(a) {
            if args.get(k).is_some_and(|n| is_dyn(n)) { dyn_words += 1; }
            k += 1; // değer alan seçeneğin argümanı anahtar değildir (`-f x`, `--typ path`)
            continue;
        }
        if opts && a.starts_with('-') { continue; }
        pos.push(a);
        last_pos_dyn = is_dyn(a);
    }
    if rename && pos.iter().any(|p| *p != "rename-section" && (is_push_section(&p.to_ascii_lowercase()) || is_dyn(p))) { return 2; }
    if full { return 1; }
    // tur 2 (TS ile aynı): hafif kapsam yalnız anahtar konumu statikse ve tek dinamik sözcük son konumsal (değer) ise
    let ki = usize::from(pos.first().is_some_and(|p| CFG_SUB.contains(p)));
    if pos.get(ki).is_some_and(|p| is_dyn(p)) { return 1; }
    if dyn_words > usize::from(last_pos_dyn) { return 1; }
    0
}
/// `git config` fiilleri (TS `CFG_SUB`).
const CFG_SUB: [&str; 11] = ["set", "get", "unset", "list", "edit", "rename-section", "remove-section", "get-color", "get-colorbool", "get-regexp", "get-urlmatch"];
/// Sonraki sözcüğü değer olarak alan seçenek (TS `cfgValOpt`; parse-options tekil öneki dahil, `=` yoksa).
fn cfg_val_opt(a: &str) -> bool {
    // kısa: `-f`/`-t` ya da değer almayan bayrak demetinin sonunda (`-zt`, `-lf`); TS `/^-[a-eg-su-zA-Z]*[ft]$/`
    if let Some(r) = a.strip_prefix('-') {
        if let Some(last) = r.chars().last() {
            let head = &r[..r.len() - last.len_utf8()];
            if (last == 'f' || last == 't') && head.chars().all(|c| c.is_ascii_alphabetic() && c != 'f' && c != 't') { return true; }
        }
    }
    if !a.starts_with("--") || a.contains('=') || a.chars().count() < 3 { return false; }
    let p = a[2..].to_ascii_lowercase();
    ["file", "type", "default", "comment", "blob", "value", "url"].iter().any(|n| n.starts_with(p.as_str()))
}

fn scan_tokens(t: &[String], depth: u32) -> bool {
    let has_xargs = t.iter().any(|x| bin_of(x) == "xargs");
    for i in 0..t.len() {
        let tok = &t[i];
        if tok.starts_with("$(") || tok.starts_with('`') {
            let cs: Vec<char> = tok.chars().collect();
            let inner: String = if tok.starts_with('`') {
                let end = if tok.ends_with('`') && cs.len() > 1 { cs.len() - 1 } else { cs.len() };
                cs[1..end].iter().collect()
            } else {
                let end = if tok.ends_with(')') { cs.len() - 1 } else { cs.len() };
                cs[2..end.max(2)].iter().collect()
            };
            if depth < 8 && scan_text(&inner, depth + 1) { return true; } // `$(git --exec-path)/git-send-pack` için ad denetimine de düşer
        }
        if let Some(eq) = tok.find('=') {
            let nm = &tok[..eq];
            let mut cs = nm.chars();
            if eq > 0 && cs.next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_') && cs.all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.') && is_family(&tok[eq + 1..]) { return true; } // `X=send-pack git --config-env=…`, `GIT_CONFIG_VALUE_0=send-pack`
        }
        let bin_s = bin_of(tok);
        let bin = bin_s.as_str();
        if bin.strip_prefix("git-").is_some_and(is_family) { return true; } // git-send-pack, /usr/lib/git-core/git-http-push
        if bin != "git" { continue; }
        let mut j = i + 1;
        while j < t.len() {
            let o = t[j].as_str();
            if o == "{" { j += 1; continue; } // `git {send-pack,} …`
            if o == "-c" || o == "-C" {
                if let (true, Some(v)) = (o == "-c", t.get(j + 1)) {
                    if v.to_ascii_lowercase().starts_with("alias.") && v.contains('=') && depth < 8 {
                        let val = &v[v.find('=').unwrap() + 1..];
                        if scan_text(&format!("git {val}"), depth + 1) || scan_text(val.strip_prefix('!').unwrap_or(val), depth + 1) { return true; }
                    }
                }
                j += 2;
                continue;
            }
            if LONG_ARG.contains(&o) { j += 2; continue; }
            if o.starts_with('-') { j += 1; continue; }
            match redirect(o) {
                2 => { j += 2; continue; }
                1 => { j += 1; continue; }
                _ => break,
            }
        }
        if j >= t.len() || is_sep(&t[j]) {
            if has_xargs { return true; } // `echo send-pack … | xargs git`: alt komut girdiden gelir
            continue;
        }
        let sub = t[j].split(['<', '>', ',']).next().unwrap_or("");
        let sub = if sub.len() >= 4 && sub.is_char_boundary(sub.len() - 4) && sub[sub.len() - 4..].eq_ignore_ascii_case(".exe") { &sub[..sub.len() - 4] } else { sub };
        if is_family(sub) { return true; } // `git send-pack>o`, `git {send-pack,}`
        if t[j].starts_with('$') || t[j].starts_with('`') { return true; } // dinamik alt komut: ret
        if t[j] == "config" && depth < 8 {
            let scope = config_scope(&t[j + 1..]);
            if scope == 2 { return true; }
            // `git config alias.sp send-pack` / `'!git send-pack …'`; sonraki `git` sözcüğüne kadar (o kendi turunda taranır) → doğrusal
            for tk in t[j + 1..].iter().take_while(|x| !is_sep(x) && bin_of(x) != "git") {
                let mut v = tk.as_str();
                if v.to_ascii_lowercase().starts_with("alias.") { if let Some(p) = v.find('=') { v = &v[p + 1..]; } }
                let val = v.strip_prefix('!').unwrap_or(v);
                if is_family(val) || (scope == 1 && scan_text(&format!("git {val}"), depth + 1)) || scan_text(val, depth + 1) { return true; }
            }
        }
    }
    false
}

/// Sözcükleme hem tırnak gruplayarak hem silerek yapılır; `${IFS}`/`$IFS` boşluk sayılır.
fn scan_text(text: &str, depth: u32) -> bool {
    let w = WORK.with(|c| { c.set(c.get() + text.encode_utf16().count()); c.get() });
    if w > WORK_LIMIT { return true; } // iş bütçesi aşıldı: fail-closed ret
    static ANSI_C: OnceLock<Regex> = OnceLock::new();
    let s = re(&ANSI_C, r"\$'((?:[^'\\]|\\(?s:.))*)'")
        .replace_all(text, |c: &regex::Captures| format!("'{}'", decode_ansi_c(&c[1])))
        .replace("${IFS}", " ")
        .replace("$IFS", " ");
    scan_tokens(&tokenize(&s, true), depth) || scan_tokens(&tokenize(&s, false), depth)
}

/// null = serbest, Some = ret nedeni.
pub fn check_worker_push(command: &str, own_id: Option<&str>) -> Option<&'static str> {
    static CONT: OnceLock<Regex> = OnceLock::new();
    static GIT: OnceLock<Regex> = OnceLock::new();
    static PUSH: OnceLock<Regex> = OnceLock::new();
    static ALLOWED: OnceLock<Regex> = OnceLock::new();
    let joined = re(&CONT, r"\\\r?\n").replace_all(command, ""); // satır devamı: bash birleştirir
    let c = js_trim(&joined);
    let bare: String = c.chars().filter(|ch| !matches!(ch, '"' | '\'' | '\\')).collect();
    // T20261130-01 (TS ile aynı): `push-guard` (dizin/dosya/ileti adı) push sözcüğü değildir; `\bpush\b` tireyi sınır sayıp bunları yakalıyordu
    static PG_NAME: OnceLock<Regex> = OnceLock::new();
    let bare = re(&PG_NAME, "⟨b⟩(?i-u:push-guard)⟨b⟩").replace_all(&bare, "pg").into_owned();
    // F-vlad-425 (TS ile aynı): `http-push.c` yol adı push sözcüğü değil; gerçek `git http-push` aşağıdaki PUSH_FAMILY ile yakalanır
    static HP_NAME: OnceLock<Regex> = OnceLock::new();
    let bare = re(&HP_NAME, r"⟨b⟩http-push\.").replace_all(&bare, "hp.").into_owned(); // K2: yalnız `http-push.c` gibi dosya adı
    // F-vlad-425 (K1): send-pack/http-push/remote-<yardımcı> git alt komutu konumunda ya da `git-<ad>` ikilisi; regex değil sözcük döngüsü (TS scanText ile aynı)
    WORK.with(|w| w.set(0));
    let push_like = scan_text(c, 0);
    // F-vlad-405: TS `/\bgit\b/i` (non-unicode /i yalnız ASCII katlar = `(?i-u:…)`)
    if !push_like && (!re(&GIT, "⟨b⟩(?i-u:git)⟨b⟩").is_match(&bare) || !re(&PUSH, "⟨b⟩(?i-u:push)⟨b⟩").is_match(&bare)) {
        return None;
    }
    let allowed = re(
        &ALLOWED,
        r#"^(?:cd [^⟨WS⟩;&|$`"'()<>*?{}\\]+ && )?git push(?: -u| --set-upstream)? origin vlad/(T[0-9]{8}-[0-9]+)(?: 2>&1)?$"#,
    );
    let Some(m) = allowed.captures(c) else { return Some(NOT_PATTERN) };
    if let Some(id) = own_id {
        if &m[1] != id {
            return Some(NOT_OWN);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    const ID: &str = "T20261112-10";

    // test/hooks/push-guard.test.ts vakaları
    #[test]
    fn allowed_forms() {
        for cmd in [
            format!("git push origin vlad/{ID}"), format!("git push -u origin vlad/{ID}"), format!("git push --set-upstream origin vlad/{ID}"),
            format!("git push origin vlad/{ID} 2>&1"), format!("cd /Users/x/dev/vlad-wt/{ID} && git push origin vlad/{ID}"),
            format!("  git push -u origin vlad/{ID}  "), format!("git push origin \\\nvlad/{ID}"),
        ] {
            assert_eq!(check_worker_push(&cmd, Some(ID)), None, "{cmd:?}");
        }
    }

    #[test]
    fn rejected_bypasses() {
        let id = ID;
        for cmd in [
            format!("git push origin vlad/{id} +main"), format!("git push origin +vlad/{id}"), format!("git push origin vlad/{id} main"),
            format!("git push -u origin vlad/{id} main"), format!("git push origin vlad/{id}:main"), format!("git push origin HEAD:vlad/{id}"),
            format!("git push origin :vlad/{id}"), format!("git push -uvf origin vlad/{id}"), format!("git push -fu origin vlad/{id}"),
            format!("git push --no-verify origin vlad/{id}"), format!("git push origin vlad/{id} --no-verify"), "git push --mirror origin".into(),
            format!("git push --prune origin vlad/{id}"), format!("git push -o x=y origin vlad/{id}"), format!("git push --force-with-lease origin vlad/{id}"),
            format!("git push --delete origin vlad/{id}"), "git push origin vlad/T20261112-99".into(), "git push origin main".into(), "git push".into(),
            format!("git push upstream vlad/{id}"), "git push --all origin".into(), "git push --tags origin".into(),
            format!("git push origin vlad/{id} && git push origin main"), format!("git push origin vlad/{id}; git push -f origin main"),
            format!("git push origin vlad/{id} | tail -3"), format!("git push origin vlad/{id} > /tmp/x"), "git push origin $(echo main)".into(),
            format!("git push origin 'vlad/{id}'"), format!("git push origin vlad/{id}$X"), format!("git -c remote.origin.pushurl=/x push origin vlad/{id}"),
            format!("git -c core.hooksPath=/x push origin vlad/{id}"), format!("git -C /w push origin vlad/{id}"), format!("git --git-dir=/g push origin vlad/{id}"),
            "git >/dev/null push origin main".into(), format!("timeout 30 git push origin vlad/{id}:main"), format!("timeout 30 git push origin vlad/{id}"),
            format!("nohup git push origin vlad/{id}"), "env -i git push origin main".into(), "time git push origin main".into(),
            "true & git push origin main".into(), "(git push origin main)".into(), "if true; then git push origin main; fi".into(),
            "{ git push origin main; }".into(), "FOO=1 git push origin main".into(), "command git push origin main".into(), "/usr/bin/git push origin main".into(),
            "bash -lc 'git push origin main'".into(), "sh -ec 'git push -f origin main'".into(), "echo $(git push -f origin main)".into(),
            "git -c alias.p=push p origin +main".into(), "git config alias.p push".into(), "git 'push' origin main".into(),
            format!("git \"push\" origin vlad/{id}:main"), "\"git\" push origin +main".into(), "git p\\ush origin main".into(),
            "git \\\npush --force origin main".into(), "git \\\r\npush origin main".into(), "git push \\\n--force origin vlad/T20261112-10".into(),
            format!("cd x && git push origin vlad/{id}:main"), format!("cd x; git push origin vlad/{id}"), format!("git push origin vlad/{id}\ngit push -f origin main"),
            "git commit -m \"fix; git push guard\"".into(), "git log --grep='git push'".into(),
        ] {
            assert!(check_worker_push(&cmd, Some(ID)).is_some(), "{cmd:?}");
        }
    }

    #[test]
    fn push_guard_name_is_not_push() {
        // T20261130-01: `push-guard` yol/dosya/ileti adı push sözcüğü değildir (TS test/hooks/push-guard.test.ts ile aynı vakalar)
        for cmd in ["git add native/push-guard/src/mode_guard.rs", "git log --oneline -- src/hooks/push-guard.ts", "git status --short src/hooks/push-guard-hook.ts", "git commit -m \"fix: push-guard\"",
            "git diff --stat && node scripts/push-guard-diff.mjs --count 10", "git --version; node scripts/push-guard-diff.mjs", "git add Push-Guard/x"] {
            assert_eq!(check_worker_push(cmd, Some(ID)), None, "{cmd:?}");
        }
        for cmd in ["git push origin main", "git add native/push-guard/x && git push -f origin main", "git commit -m \"push-guard\"; git push origin main", "git -c alias.push-guard=push push-guard origin main",
            "git config alias.pg push", "git push-guard; git push origin +main", "git push -guard origin main"] {
            assert!(check_worker_push(cmd, Some(ID)).is_some(), "{cmd:?}");
        }
    }

    #[test]
    fn push_family_send_pack() {
        // F-vlad-425 (TS test/hooks/push-guard.test.ts ile aynı vakalar)
        assert!(check_worker_push(&format!("git send-pack origin vlad/{ID}"), Some(ID)).is_some()); // K1 P5: send-pack için izinli dal yok
        // K1: kabuk sarmalayıcı, .exe, kaçışlı boşluk, ikame değer, takma ad, ${IFS}, yönlendirme (TS test ile aynı)
        for cmd in [
            "bash -c 'git send-pack origin main'", "sh -c \"git send-pack origin main\"", "eval \"git send-pack origin main\"", "git.exe send-pack origin main", "/mingw64/bin/git.exe send-pack origin main",
            "git -C /my\\ dir send-pack origin main", "git -c remote.a\\ b.url=x send-pack origin main", "git -C $(git rev-parse --show-toplevel) send-pack origin main", "git -C `pwd` send-pack origin main",
            "git -c alias.x=send-pack x origin main", "git -c \"alias.x=!git send-pack origin main\" x", "git${IFS}send-pack origin main", "git $IFS send-pack origin main", "echo $(git send-pack origin main)", "echo `git send-pack origin main`",
            "git >/dev/null send-pack origin main", "git > /dev/null send-pack origin main", "git 2>&1 send-pack origin main", "git -c a=b -C /w --git-dir /g --no-pager http-push x",
            "git Send-Pack origin main", "git config alias.sp send-pack", "git config alias.sp '!git send-pack origin main'", "git -C $'/my dir' send-pack origin main", "$(git --exec-path)/git-send-pack origin main", "\"$(git --exec-path)/git-send-pack\" origin main",
        ] {
            assert!(check_worker_push(cmd, Some(ID)).is_some(), "{cmd:?}");
        }
        for cmd in ["git config user.name x", "git config --get alias.p","git -c alias.x=status x", "git -C /my\\ dir log -- send-pack.c", "bash -c 'git log -- http-push.c'", "git.exe status", "echo $(git rev-parse HEAD)"] {
            assert_eq!(check_worker_push(cmd, Some(ID)), None, "{cmd:?}");
        }
        // tur 2: K1 config karesel değil; K2 http-push yalnız dosya adı; K3; ANSI-C, süslü genişleme, xargs, dinamik alt komut, NAME=aile (TS test ile aynı)
        for cmd in [
            format!("{}; git push --force origin main", "git config ".repeat(3600)), "git -c Alias.x=http-push x".into(), "git -c ALIAS.X=send-pack x origin main".into(), "git {http-push,} https://h/r.git main".into(),
            "git {send-pack,} origin main".into(), "git $(echo http-push) https://h/r.git main".into(), "git $c origin main".into(),
            r#""C:\Program Files\Git\cmd\git.exe" send-pack origin main"#.into(), "git send-pack>o origin main".into(), "git send-pack.exe origin main".into(), "git --exec-path send-pack origin main".into(),
            "git -c a.b=$(echo ')') send-pack origin main".into(), "git -C $(echo \")\") send-pack origin main".into(), r"bash -c $'git\tsend-pack origin main'".into(), r"bash -c $'git\x20http-push https://h/r.git main'".into(),
            "echo send-pack origin main | xargs git".into(), "X=send-pack git --config-env=alias.x=X x origin main".into(),
            "GIT_CONFIG_COUNT=1 GIT_CONFIG_KEY_0=alias.x GIT_CONFIG_VALUE_0=send-pack git x origin main".into(), "x=http-push; git ${x#http-} origin main".into(),
        ] {
            assert!(check_worker_push(&cmd, Some(ID)).is_some(), "{:?}", &cmd[..cmd.len().min(60)]);
        }
        for cmd in ["git add http-push.c", "git log --oneline -- http-push.c", "git config alias.st status", "git -c alias.l='log --oneline' l", "git config --get remote.origin.url", "cat docs/git-send-pack.md", "git -C $(echo ')') status"] {
            assert_eq!(check_worker_push(cmd, Some(ID)), None, "{cmd:?}");
        }
        // K1 P1: doğrusal süre
        let big = format!("git {}send-pack o m", "--git-dir ".repeat(20000));
        let t = std::time::Instant::now();
        assert!(check_worker_push(&big, Some(ID)).is_some());
        assert!(t.elapsed().as_millis() < 500);
        for cmd in [
            "git send-pack origin main", "git send-pack /srv/repo.git main", "git send-pack --force origin main", &format!("git send-pack origin vlad/{ID}:main"), "git send-pack --all origin",
            "git http-push https://h/r.git main", "git remote-https origin https://h/r.git", "git remote-http origin http://h/r.git", "git remote-ext origin x", "git remote-curl origin https://h/r.git",
            "git -c core.sshCommand=x send-pack origin main", "git -C /w send-pack origin main", "git --git-dir=/g send-pack origin main", "git --git-dir /g send-pack origin main", "git -c \"a b\" -C /w send-pack origin main",
            "git --no-pager send-pack origin main", "/usr/bin/git send-pack origin main", "GIT send-pack origin main", "FOO=1 git send-pack origin main", "(git send-pack origin main)", "true && git send-pack origin main",
            "git-send-pack origin main", "/usr/lib/git-core/git-send-pack origin main", "/usr/lib/git-core/git-http-push https://h/r.git main", "git-remote-https origin https://h/r.git",
            &format!("git send-pack origin vlad/{ID} main"), "cd /x && git send-pack origin vlad/T20261112-99",
        ] {
            assert!(check_worker_push(cmd, Some(ID)).is_some(), "{cmd:?}");
        }
        for cmd in ["git log -- send-pack.c", "git commit -m \"send-pack notu\"", "git add builtin/send-pack.c http-push.c", "git diff -- remote-curl.c", "git log --oneline -- http-push.c", "git remote -v", "git remote add send-pack x",
            "git status", "git commit -m 'remote-https notu'"] {
            assert_eq!(check_worker_push(cmd, Some(ID)), None, "{cmd:?}");
        }
    }

    #[test]
    fn case_insensitive_trigger() {
        // F-vlad-405: macOS/Windows'ta `GIT push` git'i çalıştırır; tetik harf duyarsız, ALLOWED küçük harf kalır → ret
        for cmd in ["GIT push --force origin main", &format!("Git push origin vlad/{ID}"), "git PUSH origin main", "gIt Push -f origin main", &format!("GIT -C /w PUSH origin vlad/{ID}"), "G\"I\"T push origin main"] {
            assert_eq!(check_worker_push(cmd, Some(ID)), Some(NOT_PATTERN), "{cmd:?}");
        }
        assert_eq!(check_worker_push("GIT status", Some(ID)), None);
        // JS /i (non-unicode) ASCII dışını ASCII'ye katlamaz: ı/İ/ſ eşleşmez
        assert_eq!(check_worker_push("gıt push", Some(ID)), None);
        assert_eq!(check_worker_push("git puſh", Some(ID)), None);
    }

    #[test]
    fn config_value_scan_only_push_keys() {
        // T20261130-03 R2 (TS test/hooks/push-guard.test.ts ile aynı)
        for cmd in ["git config x \"$(git config y)\"", "git config user.name \"$(git config user.email)\"", "git config --global user.name `whoami`", "git config --get user.name \"$(echo x)\"",
            "git config x \"$(git config y)\" 2>&1", "git config -f x core.y \"$(git config z)\"", "git config set user.name \"$(id -un)\"", "git config --rename-section old new", "git config --remove-section alias",
            "git config x.y $KV", "git config --global user.name $N", "git config -- x $KV", "git config branch.x.merge \"$u\"", "git config x 2> $f"] {
            assert_eq!(check_worker_push(cmd, Some(ID)), None, "{cmd:?}");
        }
        for cmd in ["git config alias.p '!git push'", "git config --global alias.p '!git push origin main'", "git config alias.sp send-pack", "git config alias.sp '!git send-pack origin main'", "git config alias.sp \"$(echo send-pack)\"",
            "git config --global Alias.sp send-pack", "git config -f x alias.sp send-pack", "git config set alias.sp send-pack", "git config \"$(echo alias.sp)\" send-pack", "git config $k send-pack", "git config $k $v",
            "git config url.x.insteadOf \"$(echo send-pack)\"", "git config remote.o.pushurl \"$(x)\"", "git config include.path send-pack", "git config x \"$(git send-pack origin main)\"",
            // review: değer alan seçenek (kısa/önek) anahtar konumunu kaydırır; rename-section; çalıştırılabilir anahtarlar; değer aile adı
            "git config -t path \"$(echo alias.sp)\" send-pack", "git config set -t path \"$(echo alias.sp)\" send-pack", "git config --typ path \"$(echo alias.sp)\" send-pack", "git config --fil .git/config \"$(echo alias.sp)\" send-pack",
            "git config --comm c \"$(echo alias.sp)\" send-pack", "git config -t path $k send-pack", "git config $(echo alias.sp send-pack)",
            "git config --rename-section x alias", "git config rename-section x Alias", "git config --rename-section x $s", "git config rename-section x url.y",
            "git config credential.helper '!git send-pack origin main'", "git config core.pager '$(echo git) send-pack origin main'", "git config core.sshCommand '`echo git` send-pack origin main'",
            // tur 2 (kör inceleme): son konumsal dinamik, öncesinde gerçek statik anahtar yok
            "git config set $(printf 'alias.%s %s-pack' sp send)", "git config -f .git/config $(printf 'alias.%s %s-pack' sp send)", "git config --type path $(printf 'alias.%s %s-pack' sp send)",
            "git config --comment c $(printf 'alias.%s %s-pack' sp send)", "git config --default d $(printf 'alias.%s %s-pack' sp send)", "git config set --local $(printf 'alias.%s %s-pack' sp send)",
            "git config set $(cat k.txt)", "git config set `cat k.txt`", "K='alias.sp send-pack'; git config set $K", "git config --fi .git/config $(cat k.txt)", "git config --val v $(cat k.txt)", "git config --blob b $(cat k.txt)",
            "git config --type $v alias", "git config -f $(printf '.git/config alias.sp send-pack') x", "git config -- x.y $(cat k) z",
            "git config --t path $(printf 'alias.%s %s-pack' sp send)", "git config set --t path $(cat k.txt)", "git config --c x $(cat k.txt)", "git config --d x $(cat k.txt)", "git config --v x $(cat k.txt)",
            "git config -zt path $(cat k.txt)", "git config -zf .git/config $(cat k.txt)", "git config set -zt path $(cat k.txt)", "git config -lf .git/config $(cat k.txt)", "git config --c '>' $(cat k.txt)",
            "git config x.sp send-pack", "git config x.sp '!git send-pack origin main'"] {
            assert!(check_worker_push(cmd, Some(ID)).is_some(), "{cmd:?}");
        }
    }

    #[test]
    fn untouched_commands() {
        for cmd in ["git status", "git pull origin main", "npm test", "git log --oneline", "git commit -m \"fix alias.foo\"", "git config --get alias.p", "git commit -F /tmp/msg", "echo push"] {
            assert_eq!(check_worker_push(cmd, Some(ID)), None, "{cmd:?}");
        }
    }

    #[test]
    fn unknown_id_and_messages() {
        assert_eq!(check_worker_push("git push origin vlad/T20261112-10", None), None);
        assert_eq!(check_worker_push("git push origin vlad/main", None), Some(NOT_PATTERN));
        assert_eq!(check_worker_push("git push origin vlad/T20261112-99", Some(ID)), Some(NOT_OWN));
        // JS \s: U+FEFF boşluk, \b ASCII
        assert_eq!(check_worker_push("\u{FEFF}git push origin vlad/T20261112-10\u{FEFF}", Some(ID)), None);
        assert_eq!(check_worker_push("égit épush", Some(ID)), Some(NOT_PATTERN));
        assert_eq!(check_worker_push("git\u{85}push", Some(ID)), Some(NOT_PATTERN)); // NEL sözcük karakteri değil: iki sözcük de var
        assert_eq!(check_worker_push("gitpush", Some(ID)), None);
    }
}
