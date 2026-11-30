//! src/hooks/push-guard.ts `checkWorkerPush` birebir.

use crate::text::{is_js_ws, js_re, js_trim};
use regex::Regex;
use std::sync::OnceLock;

pub const NOT_PATTERN: &str = "çalışan push reddedildi: komut tam kalıba uymuyor (izinli: [cd <dizin> && ]git push [-u] origin vlad/<kendi-id> [2>&1]; commit mesajında git+push geçiyorsa `git commit -F <dosya>`)";
pub const NOT_OWN: &str = "çalışan push reddedildi: yalnız kendi vlad/<id> dalı";

fn re(cell: &'static OnceLock<Regex>, src: &str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(&js_re(src)).expect("statik regex"))
}

const LONG_ARG: [&str; 7] = ["--git-dir", "--work-tree", "--namespace", "--exec-path", "--super-prefix", "--config-env", "--attr-source"];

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
                if s[j] == '(' { d += 1; } else if s[j] == ')' { d -= 1; if d == 0 { break; } }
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

fn scan_tokens(t: &[String], depth: u32) -> bool {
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
        let name = tok.rsplit('/').next().unwrap_or("").to_ascii_lowercase();
        let bin = name.strip_suffix(".exe").unwrap_or(&name);
        if bin.strip_prefix("git-").is_some_and(is_family) { return true; } // git-send-pack, /usr/lib/git-core/git-http-push
        if bin != "git" { continue; }
        let mut j = i + 1;
        while j < t.len() {
            let o = t[j].as_str();
            if o == "-c" || o == "-C" {
                if let (true, Some(v)) = (o == "-c", t.get(j + 1)) {
                    if v.starts_with("alias.") && v.contains('=') && depth < 8 {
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
        if j < t.len() && is_family(&t[j]) { return true; }
        if j < t.len() && t[j] == "config" && depth < 8 {
            // `git config alias.sp send-pack` / `'!git send-pack …'`: takma ad kurmak sonraki çağrıyı gizler
            for tk in t[j + 1..].iter().take_while(|x| !(x.chars().count() == 1 && ";&|(){}".contains(x.as_str()))) {
                let mut v = tk.as_str();
                if v.starts_with("alias.") { if let Some(p) = v.find('=') { v = &v[p + 1..]; } }
                let val = v.strip_prefix('!').unwrap_or(v);
                if is_family(val) || scan_text(&format!("git {val}"), depth + 1) || scan_text(val, depth + 1) { return true; }
            }
        }
    }
    false
}

/// Sözcükleme hem tırnak gruplayarak hem silerek yapılır; `${IFS}`/`$IFS` boşluk sayılır.
fn scan_text(text: &str, depth: u32) -> bool {
    let s = text.replace("${IFS}", " ").replace("$IFS", " ");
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
    let bare = re(&HP_NAME, "⟨b⟩http-push⟨b⟩").replace_all(&bare, "hp").into_owned();
    // F-vlad-425 (K1): send-pack/http-push/remote-<yardımcı> git alt komutu konumunda ya da `git-<ad>` ikilisi; regex değil sözcük döngüsü (TS scanText ile aynı)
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
