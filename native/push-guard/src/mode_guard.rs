//! src/hooks/mode-guard.ts `checkWorkerMode` birebir (F-vlad-287). Hata (`Err`) = TS'te fırlatılan istisna:
//! kanca bunu catch yoluna (fail-closed) götürür.

use crate::json::ToolInput;
use crate::jsre::{glob_hits, seg_matches};
use crate::path::{basename, dirname, is_absolute, join, resolve};
use crate::sys;
use crate::text::{fold, js_re};
use regex::Regex;
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

type R<T> = Result<T, String>;

pub const MODE_GUARD_TOOLS: [&str; 8] = ["Bash", "Edit", "Write", "MultiEdit", "NotebookEdit", "Read", "Grep", "Glob"];
const READ_TOOLS: [&str; 3] = ["Read", "Grep", "Glob"];
pub const WHY: &str = "çalışan oturumu mod/koruma yazamaz: gece-bekçi modunu (kb mode.json), hook'u ve settings/vlad.config dosyalarını yalnız VLAD/kullanıcı değiştirir (ana VLAD'san ana repo dizininden çalıştır; çalışansan `vlad task ask` ile VLAD'a sor)";
const SETTINGS: [&str; 2] = ["settings.json", "settings.local.json"];
/// F-vlad-426: olası cwd adayı üst sınırı (başlangıç dahil; TS `MAX_CWD_CANDIDATES`). Her yazıcı belirteç her adaya karşı denetlenir (aday × belirteç).
const MAX_CWD_CANDIDATES: usize = 8;
/// T20261130-03 tur 2: yol bileşen üst sınırı (TS `MAX_PATH_SEGMENTS`); aşımda ret (yığın/çerçeve sınırına bırakılmaz).
const MAX_PATH_SEGMENTS: usize = 256;
const PATH_TOO_DEEP: &str = "\0path-too-deep";

fn re(cell: &'static OnceLock<Regex>, src: &str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(&js_re(src)).expect("statik regex"))
}

#[cfg(test)]
thread_local! {
    static TEST_SECRET: RefCell<Option<String>> = const { RefCell::new(None) };
}
#[cfg(test)]
pub fn set_secret_dir_for_tests(d: Option<String>) {
    TEST_SECRET.with(|c| *c.borrow_mut() = d);
}

/// token.ts `secretDir()`: passwd ev dizini + `.vlad-secret` (HOME ve ortam değişkeni kullanılmaz).
fn secret_dir() -> R<String> {
    #[cfg(test)]
    if let Some(d) = TEST_SECRET.with(|c| c.borrow().clone()) {
        return Ok(d);
    }
    Ok(join(&[&sys::user_homedir()?, ".vlad-secret"]))
}

/// Yol karşılaştırması: `\` → `/`, sondaki `/` atılır, APFS katlaması (K1), küçük harf.
fn norm(p: &str) -> String {
    let s = p.replace('\\', "/");
    fold(s.trim_end_matches('/')).to_lowercase()
}

fn is_glob(s: &str) -> bool {
    s.contains(['*', '?', '['])
}

/// JS `GetSubstitution` (yakalama grubu yok): `$$`, `$&`, `` $` ``, `$'`; diğer `$` dizileri olduğu gibi.
fn substitute(rep: &str, matched: &str, before: &str, after: &str) -> String {
    let mut o = String::new();
    let mut it = rep.chars().peekable();
    while let Some(c) = it.next() {
        if c != '$' {
            o.push(c);
            continue;
        }
        match it.peek() {
            Some('$') => {
                it.next();
                o.push('$');
            }
            Some('&') => {
                it.next();
                o.push_str(matched);
            }
            Some('`') => {
                it.next();
                o.push_str(before);
            }
            Some('\'') => {
                it.next();
                o.push_str(after);
            }
            _ => o.push('$'),
        }
    }
    o
}

/// `t.replace(/^~(?=\/|\\|$)|\$\{?HOME\}?/g, homedir().replace(/\\/g, "/"))` — homedir her çağrıda değerlendirilir.
fn expand(t: &str) -> R<String> {
    let h = sys::homedir()?.replace('\\', "/");
    let b = t.as_bytes();
    let mut out = String::new();
    let mut last = 0usize;
    let mut i = 0usize;
    while i < b.len() {
        let mlen = if i == 0 && b[0] == b'~' && (b.len() == 1 || b[1] == b'/' || b[1] == b'\\') {
            1
        } else if b[i] == b'$' {
            let mut j = i + 1;
            if b.get(j) == Some(&b'{') && t[j + 1..].starts_with("HOME") {
                j += 1;
            }
            if t[j..].starts_with("HOME") {
                j += 4;
                if b.get(j) == Some(&b'}') {
                    j += 1;
                }
                j - i
            } else {
                0
            }
        } else {
            0
        };
        if mlen > 0 {
            out.push_str(&t[last..i]);
            out.push_str(&substitute(&h, &t[i..i + mlen], &t[..i], &t[i + mlen..]));
            i += mlen;
            last = i;
        } else {
            i += 1;
        }
    }
    out.push_str(&t[last..]);
    Ok(out)
}

pub struct Guard<'a> {
    kb: Option<&'a str>,
    vlad_home: Option<&'a str>,
    cwd: Option<&'a str>,
    vcwd: RefCell<Option<String>>,
    memo: RefCell<HashMap<String, String>>,
    sd: RefCell<Option<String>>,
    /// açık `real` özyineleme derinliği (C1: yığın taşması süreci düşürür, çıkış 134 = fail-open)
    frames: Cell<u32>,
    /// F-vlad-426: çağrı boyunca (belirteç, aday cwd) yol denetimi sayısı (TS `pathChecks`)
    checks: Cell<u32>,
    /// T20261130-03 tur 2: `glob_reaches_secret` sonucu sözcük başına bir kez (TS memo `\0glob\0` anahtarı)
    globs: RefCell<HashMap<String, bool>>,
}
/// F-vlad-426: tek çağrıda en çok (belirteç × aday cwd) yol denetimi (TS `PATH_CHECK_BUDGET`); aşılırsa ret (zaman aşımı fail-open yerine).
const PATH_CHECK_BUDGET: u32 = 12_000;
fn overflow_why() -> String {
    format!("{} (çok sayıda olası çalışma dizini: kesin olmayan cd en çok {})", WHY, MAX_CWD_CANDIDATES - 1)
}
fn budget_why() -> String {
    format!("{} (komut çok karmaşık: yol denetimi bütçesi {} aşıldı)", WHY, PATH_CHECK_BUDGET)
}

/// TS'te V8 ~2700 ata düzeyinde (makineye bağlı) `RangeError: Maximum call stack size exceeded` fırlatır ve kanca catch
/// yoluna düşer. Rust'ta sınırsız özyineleme yığını taşırıp süreci yakalanamaz biçimde düşürürdü (çıkış 134 = fail-open);
/// bu yüzden V8 sınırının altında aynı hatayı bilerek üretiriz (Err → catch yolu).
/// 2000–~2700 bandında iki taraf farklı yoldan karar verir: Rust catch yoluna düşer (ham metin: dosya aracı → ret;
/// Bash → yalnız git…push ya da mode/settings/vlad.config/dist.hooks/vlad-secret kelimesi varsa ret), TS ise normal
/// denetimi tamamlar. Yani bantta Rust bazen TS'ten katı (dosya aracı), bazen gevşek olabilir (tetik kelimesi olmayan,
/// symlink üzerinden korumalı dizine çözülen Bash yolu). Bu derinlikte yol PATH_MAX (1024 bayt) nedeniyle açılamaz.
/// Fark testi bandı (2000–2700) dışarıda bırakır.
pub const MAX_REAL_FRAMES: u32 = 2000;

impl<'a> Guard<'a> {
    pub fn new(kb: Option<&'a str>, vlad_home: Option<&'a str>, cwd: Option<&'a str>) -> Self {
        Guard { kb, vlad_home, cwd, vcwd: RefCell::new(None), memo: RefCell::new(HashMap::new()), sd: RefCell::new(None), frames: Cell::new(0), checks: Cell::new(0), globs: RefCell::new(HashMap::new()) }
    }
    /// Yol denetimi bütçesi: true = aşıldı (ret).
    fn over_budget(&self) -> bool {
        self.checks.set(self.checks.get() + 1);
        self.checks.get() > PATH_CHECK_BUDGET
    }

    /// Etkin cwd: Bash içinde `cd <dizin>` sonrası sanal cwd (TS: `ctx.cwd` yerel geçersiz kılma), yoksa araç cwd'si.
    fn cwd(&self) -> String {
        if let Some(v) = self.vcwd.borrow().as_ref() {
            return v.clone();
        }
        self.cwd.unwrap_or(".").to_string()
    }

    fn sdir(&self) -> R<String> {
        if let Some(v) = self.sd.borrow().as_ref() {
            return Ok(v.clone());
        }
        let v = secret_dir()?;
        *self.sd.borrow_mut() = Some(v.clone());
        Ok(v)
    }

    /// Tam realpath; yok/dangling ise ata dizini çözer, son bileşen symlink ise hedefini izler.
    fn real(&self, p: &str, depth: u32) -> R<String> {
        let n = self.frames.get();
        if n >= MAX_REAL_FRAMES {
            return Err("Maximum call stack size exceeded".into());
        }
        self.frames.set(n + 1);
        let r = self.real_frame(p, depth);
        self.frames.set(n);
        r
    }

    fn real_frame(&self, p: &str, depth: u32) -> R<String> {
        let abs = resolve(&[p])?;
        if abs.bytes().filter(|&b| b == b'/' || b == b'\\').count() > MAX_PATH_SEGMENTS {
            return Err(PATH_TOO_DEEP.into()); // check_worker_mode'da ret (TS PathTooDeep)
        }
        if depth == 0 {
            if let Some(h) = self.memo.borrow().get(&abs) {
                return Ok(h.clone());
            }
        }
        let out = self.real_uncached(&abs, depth)?;
        if depth == 0 {
            self.memo.borrow_mut().insert(abs, out.clone());
        }
        Ok(out)
    }

    fn real_uncached(&self, abs: &str, depth: u32) -> R<String> {
        if let Some(r) = sys::realpath(abs) {
            return Ok(r);
        }
        let parent = dirname(abs);
        let base = if parent == abs { abs.to_string() } else { join(&[&self.real(&parent, depth)?, &basename(abs)]) };
        if depth < 8 {
            // TS: try { if (lstat.isSymbolicLink()) return real(resolve(dirname, readlink), depth+1) } catch {} — iç hatalar yutulur
            if sys::lstat_is_symlink(&base) == Some(true) {
                if let Some(link) = sys::readlink(&base) {
                    if let Ok(target) = resolve(&[&dirname(&base), &link]) {
                        match self.real(&target, depth + 1) {
                            Ok(r) => return Ok(r),
                            Err(e) if e == PATH_TOO_DEEP => return Err(e), // derin bağ hedefi yutulmaz (TS PathTooDeep yeniden fırlatılır)
                            Err(_) => {}
                        }
                    }
                }
            }
        }
        Ok(base)
    }

    fn secret_hit(&self, t: &str) -> R<bool> {
        let stripped: String = t.chars().filter(|c| !matches!(c, '"' | '\'' | '\\')).collect();
        let n = norm(&expand(&stripped)?);
        if n.contains(".vlad-secret") {
            return Ok(true); // SECRET = /\.vlad-secret/i; n zaten küçük harf
        }
        let sd = norm(&self.sdir()?);
        Ok(n == sd || n.starts_with(&format!("{}/", sd)))
    }

    fn secret_real(&self) -> R<String> {
        Ok(norm(&self.real(&self.sdir()?, 0)?))
    }
    fn inside_secret(&self, x: &str) -> R<bool> {
        let n = norm(x);
        let sd = self.secret_real()?;
        Ok(n == sd || n.starts_with(&format!("{}/", sd)))
    }
    fn ancestor_of_secret(&self, x: &str) -> R<bool> {
        let n = norm(x);
        Ok(n.is_empty() || self.secret_real()?.starts_with(&format!("{}/", n)))
    }

    /// Korunan yol: kb mode.json, `.claude/settings(.local).json`, `<vladHome>/dist/hooks/**`, `<vladHome>/vlad.config(.local).json` (F-vlad-406).
    fn protected_path(&self, p: &str, any_dir: bool) -> R<Option<&'static str>> {
        static CLAUDE: OnceLock<Regex> = OnceLock::new();
        if self.secret_hit(p)? {
            return Ok(Some("anahtar"));
        }
        let t = expand(&p.replace('\\', "/"))?;
        if !is_glob(&t) && self.inside_secret(&self.real(&resolve(&[&self.cwd(), &t])?, 0)?)? {
            return Ok(Some("anahtar"));
        }
        if let Some(g) = self.glob_protected(&t)? {
            return Ok(Some(g)); // F-vlad-408/409 (jokersiz yolda da realpath biçimi: symlink → .claude)
        }
        let base = basename(&t);
        if glob_hits(&base, "mode.json") {
            let hit = any_dir
                || self.kb.is_none()
                || is_glob(&base)
                || norm(&self.real(&resolve(&[&self.cwd(), &t])?, 0)?) == norm(&self.real(&join(&[self.kb.unwrap(), "mode.json"]), 0)?);
            return Ok(if hit { Some("mode.json") } else { None });
        }
        if re(&CLAUDE, r"(?:^|/)\.(?i-u:claude)/").is_match(&fold(&t)) && SETTINGS.iter().any(|s| glob_hits(&base, s)) {
            return Ok(Some("settings"));
        }
        if let Some(home) = self.vlad_home.filter(|h| !h.is_empty()) {
            let target = if is_absolute(&t) { t.clone() } else { resolve(&[&self.cwd(), &t])? };
            let abs = norm(&self.real(&target, 0)?);
            let home = norm(&self.real(home, 0)?);
            if abs == format!("{}/vlad.config.json", home) || abs == format!("{}/vlad.config.local.json", home) || abs == format!("{}/dist/hooks", home) || abs.starts_with(&format!("{}/dist/hooks/", home)) {
                return Ok(Some("vlad"));
            }
        }
        Ok(None)
    }

    /// mode-guard.ts `protectedVars`: segmentlerde `K=…`/`export K=…`/`env K=…`/`declare -x K=…` ile korunan yola atanan değişken adları.
    fn protected_vars(&self, segs: &[(String, String, String, String)]) -> R<Vec<String>> {
        static ASSIGN: OnceLock<Regex> = OnceLock::new();
        static ONE: OnceLock<Regex> = OnceLock::new();
        let mut names: Vec<String> = Vec::new();
        for s in segs {
            let Some(m) = re(&ASSIGN, r"^(?:(?i-u:export|env|declare|typeset|readonly|local)⟨s⟩+(?:-[A-Za-z0-9_]+⟨s⟩+)*)?((?:[A-Za-z_][A-Za-z0-9_]*=⟨S⟩*⟨s⟩*)+)").captures(&s.0) else { continue };
            for a in re(&ONE, r"([A-Za-z_][A-Za-z0-9_]*)=(⟨S⟩*)").captures_iter(m.get(1).unwrap().as_str()) {
                let v = a.get(2).unwrap().as_str();
                if v.is_empty() {
                    continue;
                }
                let prot = self.protected_path(v, true)?.is_some() || matches!(self.kb, Some(kb) if norm(&expand(v)?).starts_with(&format!("{}/", norm(kb))));
                if prot && !names.contains(&a[1].to_string()) {
                    names.push(a[1].to_string());
                }
            }
        }
        Ok(names)
    }

    fn check_bash(&self, cmd: &str, depth: u32) -> R<Option<String>> {
        let saved = self.vcwd.borrow().clone(); // `cd` ile değişen sanal cwd bu çağrıyla sınırlı (TS: yerel ctx)
        let r = self.check_bash_body(cmd, depth);
        *self.vcwd.borrow_mut() = saved;
        r
    }

    fn check_bash_body(&self, cmd: &str, depth: u32) -> R<Option<String>> {
        static SHELL_C: OnceLock<Regex> = OnceLock::new();
        static DESTROY: OnceLock<Regex> = OnceLock::new();
        static COPYISH: OnceLock<Regex> = OnceLock::new();
        static CD_WORD: OnceLock<Regex> = OnceLock::new();
        static CD_OPT: OnceLock<Regex> = OnceLock::new();
        static CD_REDIR: OnceLock<Regex> = OnceLock::new();
        static RAW_SPLIT: OnceLock<Regex> = OnceLock::new();
        static MODE_CMD: OnceLock<Regex> = OnceLock::new();
        static CLEAN: OnceLock<Regex> = OnceLock::new();
        static SEP_TOKEN: OnceLock<Regex> = OnceLock::new();
        static WRITE_TOOL: OnceLock<Regex> = OnceLock::new();
        static REDIR: OnceLock<Regex> = OnceLock::new();
        static WS_SPLIT: OnceLock<Regex> = OnceLock::new();
        static INTERP: OnceLock<Regex> = OnceLock::new();
        static HEREDOC: OnceLock<Regex> = OnceLock::new();
        static READ_CMDS: OnceLock<Regex> = OnceLock::new();
        static STD_WRITE: OnceLock<Regex> = OnceLock::new();
        let shell_c = re(
            &SHELL_C,
            r#"(?:^|[⟨WS⟩;&|(])(?i-u:ba|z|da)?(?:(?i-u:s)|ſ)(?i-u:h)⟨s⟩+(?:-⟨S⟩+⟨s⟩+)*-[A-Za-z0-9_]*(?i-u:c)⟨s⟩+(?:"((?:[^"\\]|\\[^\n\r\x{2028}\x{2029}])*)"|'([^']*)')|⟨b⟩(?i-u:eval)⟨s⟩+(?:"((?:[^"\\]|\\[^\n\r\x{2028}\x{2029}])*)"|'([^']*)')"#,
        );
        for m in shell_c.captures_iter(cmd) {
            let inner = m.get(1).or(m.get(2)).or(m.get(3)).or(m.get(4)).map(|x| x.as_str());
            if let Some(inner) = inner {
                if !inner.is_empty() && depth < 3 {
                    if let Some(r) = self.check_bash(inner, depth + 1)? {
                        return Ok(Some(r));
                    }
                }
            }
        }
        let cmd_owned = alt_loose(cmd); // F-vlad-411: zsh `(a|b)` → `*`
        let cmd = cmd_owned.as_str();
        let mut cwd_unknown = false;
        let mut cd_overflow = false; // aday sınırı aşıldı; ilk yol denetiminde ret (yapışkan)
        if self.secret_hit(cmd)? {
            return Ok(Some(format!("{} (anahtar: gizli mod anahtarına dokunulamaz)", WHY)));
        }
        // F-vlad-350 (mode-guard.ts `foldedCmd`): yorumlayıcı yazma göstergeleri komutun tamamında, APFS katlı + ASCII küçük harf (TS `/i`); `std(out|err).write` göstergeden önce silinir
        let lowered = fold(cmd).to_ascii_lowercase();
        let interp_cmd = re(&STD_WRITE, r"(?:process|sys)\.std(?:out|err)\.write(⟨s⟩*\()").replace_all(&lowered, "$1").into_owned(); // TS: `(?=\s*\()` ileri bakış; `(` korunur
        let mut raw_toks: Vec<&str> = re(&RAW_SPLIT, r"[⟨WS⟩;&|()]+").split(cmd).filter(|s| !s.is_empty()).collect();
        let mode_cmd = re(
            &MODE_CMD,
            r"^(?:[A-Za-z0-9_.-]+=⟨S⟩*⟨s⟩+|(?i-u:env|command|exec|nohup|time|sudo|npx|tsx|node)⟨b⟩(?:⟨s⟩+-⟨S⟩+(?:⟨s⟩+[A-Za-z_]+)?)*⟨s⟩+)*(?:⟨S⟩*[/\\])?(?i-u:vlad|cli)(?:\.(?i-u:cmd|exe|js|mjs|ts|ps1))?(?:⟨s⟩+-⟨S⟩+)*⟨s⟩+(?i-u:mode)⟨b⟩⟨s⟩*(⟨S⟩*)",
        );
        // heredoc gövdesi ayrı segment: yorumlayıcı komutunun tüm segmentleri yazıcı sayılır, okuma beyaz listesi yok (TS `heredocInterp`)
        let heredoc_interp = re(&HEREDOC, r#"<<-?⟨s⟩*["'\\]?[A-Za-z0-9_]"#).is_match(cmd) && re(&INTERP, INTERP_SRC).is_match(&fold(cmd));
        // olası cwd'ler (TS ctxs): kesin kapsamlı cd değiştirir; alt kabuk/boru/arka plan/`||` ise eskisi de kalır (fail-closed)
        let mut cands: Vec<Option<String>> = vec![self.vcwd.borrow().clone()];
        let all_segs = segments_ex(cmd);
        let prot_vars = self.protected_vars(&all_segs)?;
        for (seg, raw, pre, post) in all_segs {
            if seg == DEEP {
                return Ok(Some(format!("{} (komut ikamesi çok derin iç içe)", WHY)));
            }
            // K1: komut adı PATH'te APFS ile çözülür (katlama yalnız eşleşmede; yollar ham kalır)
            if let Some(mm) = mode_cmd.captures(&fold(&seg)) {
                if mm[1].to_lowercase() != "status" {
                    return Ok(Some(format!("{}; yalnız `vlad mode status` serbest", WHY)));
                }
            }
            let clean = re(&CLEAN, r"[0-9]*>&[0-9]+|&?[0-9]*>>?⟨s⟩*/dev/null").replace_all(&seg, " ").into_owned();
            let folded_clean = fold(&clean); // K1: ſed, baſh, inſtall, aw\u{212A}
            // F-vlad-350 (ters kural, mode-guard.ts): yorumlayıcı komutunda korunan yol yalnız dar okuma kalıplarında geçer; geri kalan her anma eskisi gibi reddedilir
            let write_tool = re(
                &WRITE_TOOL,
                r"(?:^|⟨s⟩)(?:⟨S⟩*/)?(?i-u:tee|cp|mv|rm|truncate|dd|ln|install|tar|unzip|sh|bash|zsh|pwsh|powershell|sponge|patch|ed|curl|wget|rsync|scp|set-content|out-file|remove-item|ni|sc)(?:⟨s⟩|$)|⟨b⟩(?i-u:sed)⟨b⟩[^|;&]*⟨s⟩(?:-[A-Za-z]*(?i-u:i)|--(?i-u:in-place))|⟨b⟩(?i-u:sort)⟨b⟩[^|;&]*⟨s⟩(?:-[A-Za-z]*(?i-u:o)|--(?i-u:output))|⟨b⟩(?i-u:git)⟨s⟩+(?i-u:apply|checkout|restore)⟨b⟩",
            )
            .is_match(&folded_clean);
            let interp = re(&INTERP, INTERP_SRC).is_match(&folded_clean)
                && !re(&READ_CMDS, r"^(?:⟨S⟩*/)?(?i-u:grep|egrep|fgrep|cat|head|tail|wc|ls|less|more|stat)(?:⟨s⟩|$)").is_match(&folded_clean);
            let tools = write_tool || interp || heredoc_interp; // K1: ſed, baſh, inſtall, awK
            // T20261130-01 (TS ile aynı): korunan yol başka segmentte bir değişkene atanmış ve yorumlayıcı onu ortamdan (`os.environ`, `ENVIRON`, `process.env`, `$ENV`) ya da `$VAR` ile okuyor
            if (interp || heredoc_interp) && !prot_vars.is_empty() {
                static ENV_ACCESS: OnceLock<Regex> = OnceLock::new();
                let env_hit = re(&ENV_ACCESS, r"environ|⟨b⟩env⟨b⟩|getenv").is_match(&folded_clean.to_ascii_lowercase());
                if env_hit || prot_vars.iter().any(|n| mentions_var(&seg, n)) {
                    return Ok(Some(format!("{} (değişken dolaylaması: korunan yol bir değişkene atanıp yorumlayıcıda okunuyor)", WHY)));
                }
            }
            let prog_frag_on = interp && !write_tool && !heredoc_interp;
            let rs = if prog_frag_on { interp_read_scan(&clean, &raw, &folded_clean, &interp_cmd) } else { None };
            let scan: &str = rs.as_ref().map(|r| r.0.as_str()).unwrap_or(&clean);
            let drop_has = |t: &str| rs.as_ref().is_some_and(|r| r.1.contains(t));
            // yorumlayıcı programında kapanmamış `[` (`d['x']` → `d[`) dosya adı değil program parçasıdır (TS `progFrag`)
            // `[` içeren belirteç (`%w[P`, `qw[P]`, `d[`): önek program parçası, `[` sonrası ayrı aday (TS `bracketParts`, B2)
            let toks: Vec<&str> = re(&SEP_TOKEN, r#"[⟨WS⟩;&|<>(),='"`]+"#).split(scan).filter(|t| !t.is_empty() && !drop_has(t)).flat_map(|t| if prog_frag_on { bracket_parts(t) } else { vec![t] }).collect();
            let redirect_targets: Vec<&str> = re(&REDIR, r"(?:>[>|&]?)⟨s⟩*([^⟨WS⟩;&|<>()]+)").captures_iter(&clean).map(|c| c.get(1).unwrap().as_str()).collect();
            let ws_toks: Vec<&str> = re(&WS_SPLIT, r"⟨s⟩+").split(&clean).collect();
            for t in ws_toks.iter().chain(raw_toks.iter()) {
                if self.glob_reaches_secret(t)? {
                    return Ok(Some(format!("{} (anahtar: joker gizli dizine açılabilir: {})", WHY, t)));
                }
            }
            raw_toks.clear(); // ham sözcükler bir kez denetlendi (segmentten bağımsız; TS ile aynı)
            // F-vlad-408/409: SEP_TOKEN virgülde böler; `{a,b}` süslü sözcükler boşlukla bölünmüş haliyle de denetlenir
            let scan_ws: Vec<&str> = re(&WS_SPLIT, r"⟨s⟩+").split(scan).collect();
            let braced: Vec<&str> = if tools { toks.iter().copied().chain(scan_ws.iter().copied().filter(|x| !x.is_empty() && x.contains('{') && !drop_has(x))).chain(redirect_targets.iter().copied()).collect() } else { Vec::new() };
            let list: &Vec<&str> = if tools { &braced } else { &redirect_targets };
            let folded = fold(&clean);
            let destroy = re(&DESTROY, r"(?:^|⟨s⟩)(?:⟨S⟩*/)?(?i-u:rm|mv|rmdir|unlink|shred|trash(?:-put)?)(?:⟨s⟩|$)").is_match(&folded);
            let copyish = re(&COPYISH, r"(?:^|⟨s⟩)(?:⟨S⟩*/)?(?i-u:cp|install|rsync|ln|scp|tar|unzip)(?:⟨s⟩|$)").is_match(&folded);
            // kopyalamada yalnız hedef işlenenler dizin-yazma sayılır (kaynak dizin okumadır); hedeften emin olunamazsa (None) tüm argümanlar denetlenir
            let copy_names: Vec<String> = if copyish && !destroy { copy_cmd_names(&folded_clean) } else { Vec::new() };
            let cinfo: Option<(Vec<String>, Vec<(String, String)>)> = if copy_names.len() == 1 { copy_info(&raw, &copy_names[0]) } else { None };
            let dests: Option<&Vec<String>> = cinfo.as_ref().map(|c| &c.0);
            for t in list {
                let mut hit = None;
                for cand in &cands { // segmentin kendi yönlendirmeleri cd'den ÖNCEKİ cwd'ye göre (kabuk yönlendirmeyi cd'den önce açar)
                    if cd_overflow {
                        return Ok(Some(overflow_why()));
                    }
                    if self.over_budget() {
                        return Ok(Some(budget_why()));
                    }
                    *self.vcwd.borrow_mut() = cand.clone();
                    hit = match self.protected_path(t, true)? {
                        Some(h) => Some(h),
                        None => match self.kb {
                            Some(kb) if norm(&expand(t)?).starts_with(&format!("{}/", norm(kb))) => Some("kb"),
                            _ => None,
                        },
                    };
                    if hit.is_none() && tools && (destroy || copyish) && dests.is_none_or(|d| d.iter().any(|w| w == t || w.contains(t))) {
                        hit = self.dir_protected(t, destroy, true)?; // F-vlad-413: korunan kökün kendisi/atası
                    }
                    if hit.is_none() && interp && rs.is_none() {
                        hit = self.dir_protected(t, false, true)?; // yazıcı yorumlayıcıda korunan dizinin kendisi (`shutil.rmtree('~/.claude')`)
                    }
                    if hit.is_some() {
                        break;
                    }
                }
                if let Some(h) = hit {
                    return Ok(Some(format!("{} ({}: {})", WHY, h, t)));
                }
                if cwd_unknown && !is_absolute(t) && !t.starts_with(['~', '$']) {
                    // çözülemeyen cd sonrası göreli yol: korunan dosya adı her dizinde reddedilir
                    let nb = basename(&t.replace('\\', "/"));
                    if ["settings.json", "settings.local.json", "vlad.config.json", "vlad.config.local.json"].iter().any(|s| glob_hits(&nb, s)) {
                        return Ok(Some(format!("{} (cd çözülemedi: göreli {})", WHY, t)));
                    }
                }
            }
            if let (true, Some(ci)) = (tools, cinfo.as_ref()) {
                // kaynak taban adı hedefin altında oluşur: `cp -R fake/.claude ~/` → `~/.claude` (yalnız korunan dizinin kendisi; "herhangi bir .claude" kuralı yok)
                for (cand, src) in &ci.1 {
                    for c in &cands {
                        if cd_overflow {
                            return Ok(Some(overflow_why()));
                        }
                        if self.over_budget() {
                            return Ok(Some(budget_why()));
                        }
                        *self.vcwd.borrow_mut() = c.clone();
                        // kaynak korunan dizinin kendisi değilse (sahte `.claude`) aday "herhangi bir `.claude`" kuralıyla da denetlenir (B1)
                        let content = src == CONTENT_SRC;
                        let any_claude = !content && self.dir_protected(src, false, false)?.is_none();
                        let mut hit = self.dir_protected(cand, content, any_claude)?;
                        if hit.is_none() && !content && !any_claude && fold(&basename(cand)).to_lowercase() == ".claude" {
                            // gerçek `.claude` çalışma dizinine/atasına kopyalanırsa orada `.claude/settings.json` oluşur (N2)
                            let cwd = self.cwd();
                            let d = resolve(&[&cwd, &expand(&dirname(cand))?])?.trim_end_matches('/').to_string();
                            let cw = resolve(&[&cwd])?.trim_end_matches('/').to_string();
                            if cw == d || cw.starts_with(&format!("{}/", d)) {
                                hit = Some("settings");
                            }
                        }
                        if let Some(h) = hit {
                            return Ok(Some(format!("{} ({}: {})", WHY, h, cand)));
                        }
                    }
                }
            }
            // cd en sonda uygulanır: aynı segmentin yönlendirmeleri eski cwd'ye göre denetlendi
            if let Some(cd) = cd_of(&seg, re(&WS_SPLIT, r"⟨s⟩+"), re(&CD_WORD, r"^(?i-u:cd|pushd|chdir)$"), re(&CD_OPT, r"^(?:--|-[LPe@]+)$"), re(&CD_REDIR, r"^[0-9]*[<>]")) {
                let next: Option<String> = match cd {
                    None => Some(sys::homedir()?),
                    Some(t) => {
                        let e = expand(&t)?;
                        if t != "-" && !e.contains(['$', '*', '?', '[', '{', '~', '`']) {
                            *self.vcwd.borrow_mut() = cands.last().cloned().flatten();
                            Some(resolve(&[&self.cwd(), &expand(&t.replace('\\', "/"))?])?)
                        } else {
                            cwd_unknown = true;
                            None
                        }
                    }
                };
                if let Some(n) = next {
                    let certain = (post == ";" || post == "\n" || post == "&&") && !(pre == "(" || pre == "`" || pre == "|") && !seg.contains(')');
                    let nx = if certain {
                        vec![Some(n)]
                    } else {
                        let mut v: Vec<Option<String>> = cands.iter().filter(|c| c.as_deref() != Some(n.as_str())).cloned().collect(); // aynı dizin tekrarı aday eklemez (son = geçerli cwd)
                        v.push(Some(n));
                        v
                    };
                    // F-vlad-426: aday × belirteç zaman aşımı (fail-open) yerine ret — yalnız sonra bir yol denetimi gelirse (TS cdOverflow)
                    if nx.len() > MAX_CWD_CANDIDATES {
                        cd_overflow = true;
                    } else {
                        cands = nx;
                    }
                }
            }
        }
        Ok(None)
    }

    /// Okuma aracı yolu gizli dizine çözülüyor mu (`base` = göreli yolun çözüldüğü dizin).
    fn reads_secret(&self, p: &str, base: &str, dir_root: bool) -> R<bool> {
        if self.secret_hit(p)? {
            return Ok(true);
        }
        let abs = resolve(&[base, &expand(&p.replace('\\', "/"))?])?.replace('\\', "/");
        match abs.find(['*', '?', '[', '{']) {
            None => {
                let f = self.real(&abs, 0)?;
                Ok(self.inside_secret(&f)?
                    || self.inside_secret(&abs)?
                    || (dir_root && (self.ancestor_of_secret(&f)? || self.ancestor_of_secret(&abs)?)))
            }
            Some(cut) => {
                let head = &abs[..cut];
                let dir = match head.rfind('/') {
                    Some(i) => &head[..=i],
                    None => "",
                };
                let root = self.real(if dir.is_empty() { "/" } else { dir }, 0)?;
                Ok(self.inside_secret(&root)? || self.ancestor_of_secret(&root)?)
            }
        }
    }

    fn check_read_tool(&self, tool: &str, input: &ToolInput) -> R<Option<String>> {
        static DOTDOT: OnceLock<Regex> = OnceLock::new();
        let cwd = self.cwd();
        let s = |k: &str| input.get(k).as_str().map(|x| x.to_string());
        let hint = |k: &str, v: &str| format!("{} (okuma: gizli mod anahtarı/approver dizini {}: {})", WHY, k, v);
        if let Some(file) = s("file_path") {
            if self.reads_secret(&file, &cwd, false)? {
                return Ok(Some(hint("file_path", &file)));
            }
        }
        if tool == "Read" {
            return Ok(None);
        }
        let root = s("path");
        if self.reads_secret(root.as_deref().unwrap_or("."), &cwd, true)? {
            return Ok(Some(match &root {
                None => hint("kök(cwd)", &cwd),
                Some(r) => hint("path", r),
            }));
        }
        let root_abs = resolve(&[&cwd, &expand(&root.as_deref().unwrap_or(".").replace('\\', "/"))?])?;
        let keys: &[&str] = if tool == "Glob" { &["pattern", "glob"] } else { &["glob"] };
        for k in keys {
            let Some(v) = s(k) else { continue };
            if is_glob(&v) && re(&DOTDOT, r"(?:^|/)\.\.(?:/|$)").is_match(&v.replace('\\', "/")) {
                return Ok(Some(format!("{} (okuma: jokerli desende '..' yasak {}: {})", WHY, k, v)));
            }
            let mut bases = vec![cwd.clone()];
            if root_abs != cwd {
                bases.push(root_abs.clone());
            }
            for b in &bases {
                if self.reads_secret(&v, b, true)? {
                    return Ok(Some(hint(k, &v)));
                }
            }
        }
        Ok(None)
    }

    /// mode-guard.ts `globProtected`: F-vlad-408/409 — jokerli (ya da symlink önekli) yol korunan bir yola açılabiliyor mu.
    /// Bileşen bileşen seg_matches (ham + APFS katlı, baştaki nokta kuralı); `*` kestirmesi yok; jokersiz önek realpath'lenir.
    /// mode-guard.ts `pathForms`: yol → mutlak bileşen biçimleri (brace açılımı, tilde, cwd, jokersiz önek realpath'i); açılım sınırı aşılırsa None.
    fn path_forms(&self, t: &str) -> R<Option<Vec<Vec<String>>>> {
        let mut forms: Vec<Vec<String>> = Vec::new();
        let alts = brace_expand(&seq_loose(t), 0);
        if brace_capped(&alts) {
            return Ok(None);
        }
        for raw in alts {
            let alt = expand(&raw)?; // kabuk sırası: önce brace, sonra her sözcükte tilde
            let abs = resolve(&[&self.cwd(), &alt])?.replace('\\', "/");
            forms.push(segs_of(&abs));
            let parts: Vec<&str> = abs.split('/').collect();
            match parts.iter().position(|s| is_glob(s)) {
                Some(k) if k > 0 => {
                    let mut f = segs_of(&self.real(&format!("{}/", parts[..k].join("/")), 0)?);
                    f.extend(parts[k..].iter().filter(|s| !s.is_empty()).map(|s| s.to_string()));
                    forms.push(f);
                }
                None => forms.push(segs_of(&self.real(&abs, 0)?)),
                _ => {}
            }
        }
        Ok(Some(forms))
    }

    /// mode-guard.ts `dirProtected` (F-vlad-413): silme/taşıma (`destroy`) hedefi korunan dizinlerin eşi ya da atası mı; kopyalama hedefi tam eşi mı.
    fn dir_protected(&self, t: &str, destroy: bool, any_claude: bool) -> R<Option<&'static str>> {
        let Some(forms) = self.path_forms(&expand(t)?)? else { return Ok(None) };
        let home = segs_of(&sys::homedir()?);
        let mut dirs: Vec<(Vec<String>, &'static str)> = Vec::new();
        let sd = self.sdir()?;
        for r in [segs_of(&sd), segs_of(&self.real(&sd, 0)?)] {
            dirs.push((r, "anahtar"));
        }
        dirs.push((home.iter().cloned().chain(std::iter::once(".claude".to_string())).collect(), "settings"));
        if let Some(kb) = self.kb {
            for r in [segs_of(kb), segs_of(&self.real(kb, 0)?)] {
                dirs.push((r, "kb"));
            }
        }
        if let Some(vh) = self.vlad_home.filter(|h| !h.is_empty()) {
            let tails: Vec<&[&str]> = if destroy { vec![&["dist", "hooks"]] } else { vec![&["dist", "hooks"], &["dist"], &[]] };
            for tail in tails {
                for r in [segs_of(vh), segs_of(&self.real(vh, 0)?)] {
                    dirs.push((r.into_iter().chain(tail.iter().map(|s| s.to_string())).collect(), "vlad"));
                }
            }
        }
        let eq = |gs: &[String], target: &[String]| -> bool { gs.len() == target.len() && target.iter().enumerate().all(|(i, s)| seg_matches(&gs[i], s)) };
        let anc = |gs: &[String], target: &[String]| -> bool { gs.len() <= target.len() && gs.iter().enumerate().all(|(i, g)| seg_matches(g, &target[i])) };
        for gs in &forms {
            if any_claude && !gs.is_empty() && seg_matches(&gs[gs.len() - 1], ".claude") {
                return Ok(Some("settings")); // herhangi bir dizindeki `.claude` (settings kuralıyla aynı kapsam)
            }
            for (d, kind) in &dirs {
                if if destroy { anc(gs, d) } else { eq(gs, d) } {
                    return Ok(Some(kind));
                }
            }
        }
        Ok(None)
    }

    fn glob_protected(&self, t: &str) -> R<Option<&'static str>> {
        let segs = |p: &str| -> Vec<String> { segs_of(p) };
        let Some(forms) = self.path_forms(t)? else {
            return Ok(Some("joker-sınırı")); // review tur 2: 64+ alternatif / 5+ grup sessizce kesilmesin
        };
        let hits = |gs: &[String], target: &[String], prefix: bool| -> bool {
            (if prefix { gs.len() >= target.len() } else { gs.len() == target.len() }) && target.iter().enumerate().all(|(i, s)| seg_matches(&gs[i], s))
        };
        let with = |r: &[String], tail: &[&str]| -> Vec<String> { r.iter().cloned().chain(tail.iter().map(|s| s.to_string())).collect() };
        for gs in &forms {
            let n = gs.len();
            let sd = self.sdir()?;
            for r in [segs(&sd), segs(&self.real(&sd, 0)?)] {
                if hits(gs, &r, true) {
                    return Ok(Some("anahtar")); // jokerle gizli dizine yazma (`> ~/.vlad-secre*/mode.key`)
                }
            }
            if n >= 2 && seg_matches(&gs[n - 2], ".claude") && SETTINGS.iter().any(|s| seg_matches(&gs[n - 1], s)) {
                return Ok(Some("settings"));
            }
            if let Some(kb) = self.kb {
                for r in [segs(kb), segs(&self.real(kb, 0)?)] {
                    if hits(gs, &with(&r, &["mode.json"]), false) {
                        return Ok(Some("mode.json"));
                    }
                }
            }
            if let Some(home) = self.vlad_home.filter(|h| !h.is_empty()) {
                for r in [segs(home), segs(&self.real(home, 0)?)] {
                    if hits(gs, &with(&r, &["vlad.config.json"]), false) || hits(gs, &with(&r, &["vlad.config.local.json"]), false) || hits(gs, &with(&r, &["dist", "hooks"]), true) {
                        return Ok(Some("vlad"));
                    }
                }
            }
        }
        Ok(None)
    }

    fn glob_reaches_secret(&self, tok: &str) -> R<bool> {
        static ROOTED: OnceLock<Regex> = OnceLock::new();
        if !tok.contains(['*', '?', '[', '{']) || !re(&ROOTED, r"^\{?(?:~|\$\{?HOME\}?|/|[A-Za-z]:[\\/])").is_match(tok) {
            return Ok(false);
        }
        if let Some(&b) = self.globs.borrow().get(tok) {
            return Ok(b); // aynı sözcük (`~*;` × N) bir kez açılır
        }
        let r = self.glob_reaches_secret_uncached(tok)?;
        self.globs.borrow_mut().insert(tok.to_string(), r);
        Ok(r)
    }

    fn glob_reaches_secret_uncached(&self, tok: &str) -> R<bool> {
        let sd = self.sdir()?;
        let forms: Vec<Vec<String>> = [sd.clone(), self.real(&sd, 0)?]
            .iter()
            .map(|d| d.replace('\\', "/").split('/').filter(|s| !s.is_empty()).map(String::from).collect())
            .collect();
        let alts = brace_expand(&seq_loose(&expand(&tok.replace('\\', "/"))?), 0);
        if brace_capped(&alts) {
            return Ok(true); // açılım sınırı: fail-closed
        }
        for alt in alts {
            let alt = expand(&alt)?;
            let gs: Vec<&str> = alt.split('/').filter(|s| !s.is_empty()).collect();
            if forms.iter().any(|sd| gs.iter().enumerate().all(|(i, g)| i >= sd.len() || seg_matches(g, &sd[i]))) {
                return Ok(true);
            }
        }
        Ok(false)
    }

    pub fn check(&self, tool: &str, input: &ToolInput) -> R<Option<String>> {
        // K1: girdi ham kalır (realpath/lstat/readlink ham adla: Linux/NTFS/harf duyarlı APFS'te ſx ≠ sx); APFS katlaması yalnız
        // karşılaştırmalarda (norm, glob_hits, seg_matches, .claude / WRITE_TOOL / MODE_CMD / SHELL_C) — TS checkWorkerMode ile aynı
        if tool == "Bash" {
            return self.check_bash(input.get("command").as_str().unwrap_or(""), 0);
        }
        if !MODE_GUARD_TOOLS.contains(&tool) {
            return Ok(None);
        }
        if READ_TOOLS.contains(&tool) {
            return self.check_read_tool(tool, input);
        }
        let fp = input.get("file_path");
        let f = if fp.is_nullish() { input.get("notebook_path") } else { fp };
        let Some(f) = f.as_str() else { return Ok(None) };
        Ok(self.protected_path(f, false)?.map(|h| format!("{} ({}: {})", WHY, h, f)))
    }
}

/// `checkWorkerMode(tool, input, kbDir, {vladHome, cwd})`.
pub fn check_worker_mode(tool: &str, input: &ToolInput, kb: Option<&str>, vlad_home: Option<&str>, cwd: Option<&str>) -> R<Option<String>> {
    match Guard::new(kb, vlad_home, cwd).check(tool, input) {
        Err(e) if e == PATH_TOO_DEEP => Ok(Some(format!("{} (yol çok derin: en çok {} bileşen)", WHY, MAX_PATH_SEGMENTS))),
        r => r,
    }
}

/// mode-guard.ts `INTERP`: yorumlayıcı adı (komut sözcüğünün taban adı, sürüm soneki, ek yorumlayıcılar); grup 1 = ad. TS ileri bakışı `(?=\s|$)` burada tüketilir (yalnız `is_match`/ilk eşleşme kullanılır).
const INTERP_SRC: &str = r"(?:^|⟨s⟩)(?:⟨S⟩*/)?((?i-u:perl)[0-9]*|(?i-u:python)[0-9.]*|(?i-u:pypy)[0-9.]*|(?i-u:node)(?:(?i-u:js))?|(?i-u:ruby)|[gmnGMN]?(?i-u:awk)|(?i-u:bun|deno|php|tsx)|(?i-u:lua)(?:(?i-u:jit))?)(?:⟨s⟩|$)";

fn interp_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    re(&R, INTERP_SRC)
}

/// `$NAME` / `${NAME` anması (TS `\$\{?NAME(?![\w])`).
fn mentions_var(seg: &str, n: &str) -> bool {
    for pre in [format!("${n}"), format!("${{{n}")] {
        let mut from = 0usize;
        while let Some(p) = seg[from..].find(&pre) {
            let e = from + p + pre.len();
            if !seg[e..].chars().next().is_some_and(|c| c.is_ascii_alphanumeric() || c == '_') {
                return true;
            }
            from += p + 1;
        }
    }
    false
}

/// mode-guard.ts `interpName`: ilk eşleşen yorumlayıcı adı (küçük harf).
fn interp_name(folded_clean: &str) -> String {
    interp_re().captures(folded_clean).and_then(|c| c.get(1)).map(|m| m.as_str().to_lowercase()).unwrap_or_default()
}

/// mode-guard.ts `preloads`: ön yükleme bayrakları — node `-r`/`--require`/`--import`/`--loader`/`--experimental-loader`, perl `-M`/`-I` (paketli dahil), ruby `-r`/`-I`.
fn preloads(ws: &[(String, bool)], name: &str) -> bool {
    static PERL: OnceLock<Regex> = OnceLock::new();
    let flags = ws.iter().map(|x| x.0.as_str()).filter(|w| w.starts_with('-'));
    if name.starts_with("node") {
        flags.into_iter().any(|f| f == "-r" || ["--require", "--import", "--loader", "--experimental-loader"].iter().any(|l| f == *l || f.starts_with(&format!("{l}="))))
    } else if name.starts_with("perl") {
        flags.into_iter().any(|f| re(&PERL, r"^-[A-Za-z0-9]*[IM]").is_match(f))
    } else if name == "ruby" {
        flags.into_iter().any(|f| f.starts_with("-r") || f.starts_with("-I"))
    } else {
        false
    }
}

/// mode-guard.ts `interpKind`: awk | perl | ruby | other.
fn interp_kind(folded_clean: &str) -> &'static str {
    let n = interp_re().captures(folded_clean).and_then(|c| c.get(1)).map(|m| m.as_str().to_lowercase()).unwrap_or_default();
    if n.ends_with("awk") {
        "awk"
    } else if n.starts_with("perl") {
        "perl"
    } else if n == "ruby" {
        "ruby"
    } else {
        "other"
    }
}

/// mode-guard.ts `shWords`: segmenti kabuk gibi sözcüklere böler; tırnaklar kalkar (`.1`: sözcükte tırnak vardı); tırnaksız `<`/`>` yönlendirmeleri ve hedef sözcükleri atılır.
fn sh_words(raw: &str) -> Vec<(String, bool)> {
    sh_words_ins(raw, None)
}

/// `ins`: tırnaksız düz `< dosya` (stdin) yönlendirmesi hedefleri (`<<`, `<<<`, `<>`, `<&`, `<(` değil) buraya eklenir (TS `shWords(raw, ins)`).
fn sh_words_ins(raw: &str, mut ins: Option<&mut Vec<String>>) -> Vec<(String, bool)> {
    static CONT: OnceLock<Regex> = OnceLock::new();
    struct St {
        out: Vec<(String, bool)>,
        cur: String,
        has: bool,
        q: bool,
        skip: bool,
        in_rd: bool,
        ins: Vec<String>,
    }
    impl St {
        fn flush(&mut self) {
            if self.has {
                if self.skip {
                    if self.in_rd {
                        self.ins.push(self.cur.clone());
                    }
                    self.skip = false;
                    self.in_rd = false;
                } else {
                    self.out.push((self.cur.clone(), self.q));
                }
            }
            self.cur.clear();
            self.has = false;
            self.q = false;
        }
    }
    let c = re(&CONT, r"\\\r?\n").replace_all(raw, "").into_owned();
    let ch: Vec<char> = c.chars().collect();
    let mut st = St { out: Vec::new(), cur: String::new(), has: false, q: false, skip: false, in_rd: false, ins: Vec::new() };
    let mut quote: Option<char> = None;
    let mut i = 0usize;
    while i < ch.len() {
        let x = ch[i];
        if let Some(qc) = quote {
            if qc == '"' && x == '\\' && matches!(ch.get(i + 1), Some('"' | '\\' | '$' | '`')) {
                st.cur.push(ch[i + 1]); // kabukta çift tırnak içinde `\"` tırnağı kapatmaz
                i += 2;
                continue;
            }
            if x == qc {
                quote = None;
            } else {
                st.cur.push(x);
            }
            i += 1;
            continue;
        }
        if x == '"' || x == '\'' {
            quote = Some(x);
            st.has = true;
            st.q = true;
            i += 1;
            continue;
        }
        if x == '\\' {
            i += 1;
            if let Some(n) = ch.get(i) {
                st.cur.push(*n);
            }
            st.has = true;
            i += 1;
            continue;
        }
        if crate::text::is_js_ws(x) {
            st.flush();
            i += 1;
            continue;
        }
        if x == '<' || x == '>' {
            if st.has && !st.q && !st.cur.is_empty() && st.cur.chars().all(|d| d.is_ascii_digit()) {
                st.cur.clear();
                st.has = false; // fd numarası (`2>err`)
            }
            st.flush();
            let plain_in = x == '<' && !matches!(ch.get(i + 1), Some('<' | '>' | '&' | '('));
            while matches!(ch.get(i + 1), Some('<') | Some('>')) {
                i += 1;
            }
            st.skip = true;
            st.in_rd = plain_in;
            i += 1;
            continue;
        }
        st.cur.push(x);
        st.has = true;
        i += 1;
    }
    st.flush();
    if let Some(v) = ins.as_mut() {
        v.extend(st.ins.iter().cloned());
    }
    st.out
}

/// mode-guard.ts `bracketParts`: kapanmamış `[` içeren belirteçte önek program parçasıdır, `[` sonrası ayrı dosya adı adayıdır; kapalı `[..]` için belirteç de kalır.
fn bracket_parts(t: &str) -> Vec<&str> {
    let Some(i0) = t.find('[') else { return vec![t] };
    let mut out: Vec<&str> = if t[i0..].contains(']') { vec![t] } else { Vec::new() };
    let mut i = Some(i0);
    let mut n = 0;
    while let Some(p) = i {
        if n >= 64 {
            break; // ilk 64 `[` (ikinci dereceden büyümeyi önler)
        }
        n += 1;
        let rest = t[p + 1..].trim_end_matches(']');
        if !rest.is_empty() {
            out.push(rest);
        }
        i = t[p + 1..].find('[').map(|q| p + 1 + q);
    }
    if let Some(last) = t.rfind('[') {
        let rest = t[last + 1..].trim_end_matches(']');
        if !rest.is_empty() {
            out.push(rest);
        }
    }
    out
}

/// mode-guard.ts `safeProg`: satır içi programdaki zararsız `$`/`>` ayıklanır — awk/perl alan başvurusu (`$1`, `$NF`, `$F[0]`, `$_`) ve awk karşılaştırması (programda `print` yoksa ya da tüm `>` ilk `{`ten önceyse).
fn safe_prog(prog: &str, kind: &str) -> String {
    static AWK_F: OnceLock<Regex> = OnceLock::new();
    static PERL_F: OnceLock<Regex> = OnceLock::new();
    let mut p = if kind == "awk" {
        // `$NF` ardından kelime karakteri yok (TS `NF(?![\w])`); `\w` ASCII
        re(&AWK_F, r"\$(?:[0-9]+|NF)").replace_all(prog, |c: &regex::Captures| {
            let m = c.get(0).unwrap();
            let after = prog[m.end()..].chars().next();
            if m.as_str() == "$NF" && after.is_some_and(|a| a.is_ascii_alphanumeric() || a == '_') { m.as_str().to_string() } else { " ".to_string() }
        }).into_owned()
    } else {
        re(&PERL_F, r"\$(?:[0-9]+|_|F\[)").replace_all(prog, |c: &regex::Captures| {
            let m = c.get(0).unwrap();
            let s = m.as_str();
            let after = prog[m.end()..].chars().next();
            if s == "$_" && after.is_some_and(|a| a.is_ascii_alphanumeric() || a == '_') { s.to_string() } else if s == "$F[" { "[".to_string() } else { " ".to_string() }
        }).into_owned()
    };
    if kind == "awk" {
        let (gt, f) = (p.rfind('>'), p.find('{'));
        if let Some(g) = gt {
            if !p.to_ascii_lowercase().contains("print") || f.is_some_and(|f| g < f) {
                p = p.replace('>', " ");
            }
        }
    }
    p
}

/// mode-guard.ts `operandReads`: awk/perl satır içi program + dosya işleneni (`awk '/x/{print}' P`, `perl -ne '…' P`): program yazamıyorsa işlenenler okumadır.
fn operand_reads(raw: &str, kind: &str) -> Option<HashSet<String>> {
    static PROG_BAD: OnceLock<Regex> = OnceLock::new();
    static NP_FLAGS: OnceLock<Regex> = OnceLock::new();
    static NP_E: OnceLock<Regex> = OnceLock::new();
    let w = sh_words(raw);
    let k = w.iter().position(|x| interp_re().is_match(&format!(" {}", fold(&x.0))))?;
    if kind != "awk" && kind != "perl" {
        return None;
    }
    let mut i = k + 1;
    let prog: Option<String>;
    if kind == "awk" {
        while i < w.len() && w[i].0.starts_with('-') {
            let f = &w[i].0;
            if f == "-F" || f == "-v" {
                i += 2;
            } else if f.strip_prefix("-F").and_then(|r| r.chars().next()).is_some_and(|c| !crate::text::is_js_ws(c)) {
                i += 1;
            } else {
                return None;
            }
        }
        prog = w.get(i).map(|x| x.0.clone());
        i += 1;
    } else {
        let (flags, flags_e) = (re(&NP_FLAGS, r"^-[nplaw0-9]+$"), re(&NP_E, r"^-[nplaw0-9]*e$"));
        let mut np = false;
        let mut p: Option<String> = None;
        while i < w.len() && w[i].0.starts_with('-') {
            let f = &w[i].0;
            if flags.is_match(f) {
                np = np || f.contains(['n', 'p']);
                i += 1;
            } else if flags_e.is_match(f) {
                np = np || f.contains(['n', 'p']);
                p = w.get(i + 1).map(|x| x.0.clone());
                i += 2;
                break;
            } else {
                return None;
            }
        }
        if !np {
            return None;
        }
        prog = p;
    }
    let prog = safe_prog(&prog?, kind);
    let bad = re(&PROG_BAD, r"[>|`$]|&⟨s⟩*\{|::|⟨b⟩system⟨b⟩|⟨b⟩getline⟨b⟩|@|⟨b⟩(?:open|close|exec|qx|unlink|rename|require|eval|do|use|sysopen|binmode|select|pipe|fork|kill|chmod|chown|utime|truncate|mkdir|rmdir|syscall|link|symlink|readpipe|shift|pop|argv|env|environ|print⟨s⟩*\{|printf⟨s⟩*\{)⟨b⟩");
    if bad.is_match(&prog.to_ascii_lowercase()) {
        return None;
    }
    let ops: Vec<&String> = w.get(i..).unwrap_or(&[]).iter().map(|x| &x.0).collect();
    // boş/çok kısa işlenen artığı siler; çok işlenen ikinci dereceden tarama (B3/B7); uzunluk UTF-16 birimi (TS `.length`)
    if ops.is_empty() || ops.len() > 64 || ops.iter().any(|x| x.encode_utf16().count() < 3 || x.starts_with('-') || x.chars().any(|c| "=<>|;&".contains(c) || crate::text::is_js_ws(c))) {
        return None;
    }
    Some(ops.into_iter().cloned().collect())
}

/// mode-guard.ts `interpReadScan`: yorumlayıcı segmentinde korunan yol yalnız okuma kalıplarındaysa tarama metni (okuma kalıpları silinmiş) ve işlenen kümesi; değilse None (tüm segment taranır).
fn interp_read_scan(clean: &str, raw: &str, folded_clean: &str, interp_cmd: &str) -> Option<(String, HashSet<String>)> {
    static INTERP_WRITE: OnceLock<Regex> = OnceLock::new();
    static OPEN_WORD: OnceLock<Regex> = OnceLock::new();
    static OPEN_MODE: OnceLock<Regex> = OnceLock::new();
    static FLAG_I: OnceLock<Regex> = OnceLock::new();
    static SHELLISH: OnceLock<Regex> = OnceLock::new();
    static READ_FORMS: OnceLock<Vec<Regex>> = OnceLock::new();
    let kind = interp_kind(folded_clean);
    let write = re(
        &INTERP_WRITE,
        r#"write|append|trunc|renam|unlink|remov|rmtree|rmdir|copy|cpsync|extract|symlink|link|mkdir|makedirs|chmod|chown|utime|touch|mkfifo|mknod|mkdtemp|savefig|to_csv|to_json|to_file|tofile|pickle|⟨b⟩dump⟨b⟩|shutil|subprocess|child_process|spawn|exec|system|popen|fork|eval|getattr|__import__|globals|builtins|reflect|fromcharcode|atob|base64|⟨b⟩chr\(|\\x[0-9a-f]{2}|\\u[0-9a-f]{4}|⟨b⟩function⟨s⟩*\(|⟨b⟩import⟨s⟩*\(|\[[^\]"'`\[]*["'`][^\]\[]*\+|\.(?:rm|cp)[a-z0-9_]*\(|⟨b⟩os\.(?:replace|open|fdopen)|sysopen|o_(?:wr|rd|creat|append)|wronly|file\.new|file::|logging|sqlite|shelve|dbm|--in-place|inplace|\$\{?\^i"#,
    )
    .is_match(interp_cmd);
    let open_mode = re(&OPEN_WORD, r"⟨b⟩(?:open[a-z0-9_]*|zipfile|tarfile|gzip|bz2|lzma)⟨b⟩").is_match(interp_cmd)
        && re(&OPEN_MODE, r#"(?:,|⟨b⟩mode⟨s⟩*=|⟨b⟩flag⟨s⟩*:)⟨s⟩*\\?["'][rwax]?[+wax][bt]*\\?["']"#).is_match(interp_cmd);
    // perl/ruby `-i`, `-pi`, `-0pi`, `-p0i`, `-i.bak`; `-M`/`-I`/`-F`/`-m` değeri bayrak sayılmaz (`-Mstrict`, `-Ilib`)
    let flag_i = re(&FLAG_I, r"(?:^|⟨s⟩)-[0-9A-EG-HJ-LN-Za-ln-z]*i").is_match(folded_clean);
    if write || open_mode || flag_i {
        return None;
    }
    if kind != "other" && re(&SHELLISH, r"[`|]|qx|%x|⟨b⟩getline⟨b⟩").is_match(&folded_clean.to_ascii_lowercase()) {
        return None;
    }
    // ortam değişkeniyle kanca/bayrak enjeksiyonu: komutun herhangi bir yerinde ise okuma beyaz listesi geçersiz (TS ENV_INJECT)
    static ENV_INJECT: OnceLock<Regex> = OnceLock::new();
    if re(&ENV_INJECT, r#"(?:^|[⟨WS⟩;&|('"])(?i-u:perl5opt|perl5lib|perllib|rubyopt|rubylib|node_options|pythonstartup|pythonpath)⟨s⟩*="#).is_match(interp_cmd) {
        return None;
    }
    // okuma kalıpları: yol dizesi tam ve tek başına (birleştirme/değişken yok); ASCII küçük harfli kopyada eşleşir, ham metinde silinir (bayt konumları aynı)
    let forms = READ_FORMS.get_or_init(|| {
        let p = r#"[^⟨WS⟩'"\x60,()|<>;&]+"#;
        let q = r#"["']"#;
        // TS `LB` = `(?<![\w.$\u0080-￿])` (ardına bakma yok): önek karakteri 1. grupta yakalanır ve silinirken geri yazılır
        let lb = r"(^|[^A-Za-z0-9_.$\x{80}-\x{10FFFF}])";
        [
            format!(r"{lb}open\(⟨s⟩*{q}{p}{q}⟨s⟩*(?:,⟨s⟩*{q}r[bt]?{q}⟨s⟩*)?(?:,⟨s⟩*encoding⟨s⟩*=⟨s⟩*{q}[a-z0-9_-]+{q}⟨s⟩*)?\)"),
            format!(r"{lb}path\(⟨s⟩*{q}{p}{q}⟨s⟩*\)\.read_(?:text|bytes)\(⟨s⟩*\)"),
            format!(r#"{lb}(?:fs\.|require\(["']fs["']\)\.)?(?:readfilesync|existssync|statsync|readdirsync)\(⟨s⟩*{q}{p}{q}⟨s⟩*(?:,⟨s⟩*(?:{q}[a-z0-9_-]+{q}|\{{⟨s⟩*encoding⟨s⟩*:⟨s⟩*{q}[a-z0-9_-]+{q}⟨s⟩*\}})⟨s⟩*)?\)"#),
            format!(r#"{lb}(?:fs\.|require\(["']fs["']\)\.)?readfilesync\(⟨s⟩*0⟨s⟩*(?:,⟨s⟩*(?:{q}[a-z0-9_-]+{q}|\{{⟨s⟩*encoding⟨s⟩*:⟨s⟩*{q}[a-z0-9_-]+{q}⟨s⟩*\}})⟨s⟩*)?\)"#), // node: readFileSync(0[, 'enc']) = stdin okuması
            format!(r"{lb}file\.(?:read|readlines|foreach|exist\?|open)\(⟨s⟩*{q}{p}{q}⟨s⟩*(?:,⟨s⟩*{q}r[bt]?{q}⟨s⟩*)?\)"),
            format!(r"{lb}open⟨s⟩*\(⟨s⟩*[a-z0-9_]+⟨s⟩*,⟨s⟩*(?:{q}<{q}⟨s⟩*,⟨s⟩*)?{q}<?{p}{q}⟨s⟩*\)"),
            format!(r"{lb}open⟨s⟩+[a-z0-9_]+⟨s⟩*,⟨s⟩*(?:{q}<{q}⟨s⟩*,⟨s⟩*)?{q}<?{p}{q}⟨s⟩*;"),
        ]
        .iter()
        .map(|s| Regex::new(&js_re(s)).expect("statik regex"))
        .collect()
    });
    let mut text = clean.to_string();
    for r in forms {
        let lc = text.to_ascii_lowercase();
        let mut out = String::with_capacity(text.len());
        let mut last = 0usize;
        for c in r.captures_iter(&lc) {
            let (m, g) = (c.get(0).unwrap(), c.get(1).unwrap());
            out.push_str(&text[last..m.start()]);
            out.push_str(&text[g.range()]); // önek karakteri kalır
            out.push(' ');
            last = m.end();
        }
        out.push_str(&text[last..]);
        text = out;
    }
    // artakalan program yolu başka çağrıya taşıyabilir (mode-guard.ts READ_RESIDUE)
    static RESIDUE: OnceLock<Regex> = OnceLock::new();
    static WS_SPLIT_R: OnceLock<Regex> = OnceLock::new();
    let mut ins: Vec<String> = Vec::new();
    let ws = sh_words_ins(raw, Some(&mut ins));
    static PROG_FLAG: OnceLock<Regex> = OnceLock::new();
    // yorumlayıcıda program bayrağı: stdin veri (program `-c`/`-e`ten gelir; aksi halde stdin program olurdu); awk'ta program konumsal
    let prog_flag = kind == "awk" || ws.iter().any(|x| !x.1 && re(&PROG_FLAG, r"^(?:-[A-Za-z]*[ceE]|--(?:eval|print))$").is_match(&x.0));
    if preloads(&ws, &interp_name(folded_clean)) {
        return None; // ön yükleme (`node -r`, `perl -M`/`-I`, `ruby -r`): kanca betiği programın okuduğu dosyayı değiştirebilir
    }
    let mut drop = operand_reads(raw, kind).unwrap_or_default();
    if prog_flag {
        // `python3 -c '…' < korunan`: stdin yönlendirmesi okumadır. Yalnız yönlendirme biçimi (`< yol`) silinir; programın içindeki aynı yol anması kalır ve denetlenir (TS ile aynı)
        for x in &ins {
            let r = Regex::new(&js_re(&format!(r"<⟨s⟩*{}(?:[⟨WS⟩;&|<>()]|$)", regex::escape(x)))).expect("yönlendirme regex");
            let mut out = String::with_capacity(text.len());
            let mut last = 0usize;
            for m in r.find_iter(&text) {
                let tail = text[m.start()..m.end()].chars().last().filter(|c| ";&|<>()".contains(*c) || crate::text::is_js_ws(*c)); // `$` ile biten eşleşmede terminatör yok
                out.push_str(&text[last..m.start()]);
                out.push(' ');
                if let Some(c) = tail {
                    out.push(c); // bitiş karakteri ileri bakış gibi korunur
                }
                last = m.end();
            }
            out.push_str(&text[last..]);
            text = out;
        }
    }
    let residue: String = if drop.is_empty() {
        text.clone()
    } else {
        // işlenen yolları (tam belirteç eşleşmesi) artık denetimine girmez (TS: `split(/\s+/).filter(!drop.has).join(" ")`)
        re(&WS_SPLIT_R, r"⟨s⟩+").split(&text).filter(|x| !drop.contains(*x)).collect::<Vec<_>>().join(" ")
    };
    if re(&RESIDUE, r"open|readfilesync|existssync|statsync|readdirsync|file\.(?:read|foreach|exist)|⟨b⟩path⟨s⟩*\(|read_(?:text|bytes)|\.name⟨b⟩|\.path⟨b⟩|\.fileno|⟨b⟩shift⟨b⟩|⟨b⟩pop⟨b⟩|readpipe|⟨b⟩delete⟨b⟩|⟨b⟩arg[vc0]|\$0|to_path|attrgetter|fileio|fileutils").is_match(&{
        let f = fold(&residue).to_ascii_lowercase();
        if kind == "awk" { f.replace("$0", " ") } else { f } // awk'ta `$0` kayıt metnidir, betik adı değil
    }) {
        return None;
    }
    Some((text, drop))
}

/// Ayrı değer alan uzun seçenekler (`--suffix .bak`, `--exclude x`): değer işlenen sayılmaz.
const VALUE_LONG: &[&str] = &["--suffix", "--exclude", "--include", "--filter", "--exclude-from", "--include-from", "--rsh", "--chmod", "--chown", "--rsync-path", "--files-from"];
/// Değer almayan bilinen uzun seçenekler; başka her uzun seçenek (kısaltmalar dahil) hedeften emin olunamaması sayılır.
const KNOWN_LONG: &[&str] = &[
    "--recursive", "--archive", "--force", "--verbose", "--preserve", "--update", "--dry-run", "--no-clobber", "--remove-destination", "--parents", "--dereference", "--no-dereference", "--interactive",
    "--relative", "--backup", "--compress", "--progress", "--delete", "--partial", "--human-readable", "--times", "--perms", "--links", "--checksum", "--quiet", "--no-target-directory",
];

/// mode-guard.ts `COPY_CMD` eşleşmeleri (`g`): TS ileri bakışı tüketilmez; burada eşleşmenin yuttuğu sondaki boşluk bir sonraki arama için geri verilir.
fn copy_cmd_names(folded_clean: &str) -> Vec<String> {
    static R: OnceLock<Regex> = OnceLock::new();
    let r = re(&R, r"(?:^|⟨s⟩)(?:⟨S⟩*/)?((?i-u:cp|install|rsync|ln|scp|tar|unzip))(?:⟨s⟩|$)");
    let mut out = Vec::new();
    let mut pos = 0usize;
    while pos <= folded_clean.len() {
        let Some(c) = r.captures_at(folded_clean, pos) else { break };
        let m = c.get(0).unwrap();
        out.push(c[1].to_lowercase());
        let mut end = m.end();
        if let Some(last) = folded_clean[..end].chars().next_back() {
            if crate::text::is_js_ws(last) && end > m.start() + c[1].len() {
                end -= last.len_utf8(); // ileri bakış gibi: boşluk sonraki eşleşmenin başlangıcı olabilir
            }
        }
        pos = if end > pos { end } else { pos + 1 };
    }
    out
}

const CONTENT_SRC: &str = "\0content";
/// mode-guard.ts `copyInfo`: cp/install/rsync/scp için (hedef işlenenler, kaynak taban adından türeyen aday yollar); hedeften emin olunamıyorsa None (çağıran tüm argümanları denetler).
fn copy_info(raw: &str, cmd_name: &str) -> Option<(Vec<String>, Vec<(String, String)>)> {
    let val_letters = match cmd_name {
        "cp" => "S",
        "install" => "Smog",
        "rsync" => "eBTfM",
        "scp" => "PioFScClJD",
        _ => return None,
    };
    let t_short = cmd_name == "cp" || cmd_name == "install";
    let w = sh_words(raw);
    let k = w.iter().position(|x| fold(&basename(&x.0)).to_lowercase() == cmd_name)?;
    let args = &w[k + 1..];
    let first_hash_or_redir = |x: &(String, bool)| x.1 && matches!(x.0.chars().next(), Some('#' | '<' | '>'));
    if args.iter().any(|x| x.0.chars().any(|c| "$(){}#".contains(c) || crate::text::is_js_ws(c)) || x.0.starts_with(['<', '>']) || first_hash_or_redir(x) || x.0 == ";" || x.0 == "+" || x.0 == "-exec") {
        return None;
    }
    if args.iter().any(|x| x.0 == "--remove-source-files" || x.0 == "--remove-sent-files") {
        return None;
    }
    let mut ops: Vec<String> = Vec::new();
    let mut tgt: Vec<String> = Vec::new();
    let mut end_opts = false;
    let mut i = 0usize;
    while i < args.len() {
        let x = args[i].0.as_str();
        if end_opts || !x.starts_with('-') || x == "-" {
            ops.push(x.to_string());
            i += 1;
            continue;
        }
        if x == "--" {
            end_opts = true;
            i += 1;
            continue;
        }
        if x.starts_with("--") {
            let (name, has_val) = (x.split('=').next().unwrap(), x.contains('='));
            if name == "--backup-dir" {
                return None; // rsync: yedek dizini hedef gibi yazılır (B5)
            }
            if name == "--target-directory" {
                if has_val {
                    tgt.push(x[x.find('=').unwrap() + 1..].to_string());
                } else if let Some(n) = args.get(i + 1) {
                    tgt.push(n.0.clone());
                    i += 1;
                }
            } else if VALUE_LONG.contains(&name) {
                if !has_val {
                    i += 1;
                }
            } else if !KNOWN_LONG.contains(&name) || has_val {
                return None;
            }
            i += 1;
            continue;
        }
        if x.len() < 2 || !x[1..].chars().all(|c| c.is_ascii_alphabetic()) {
            return None;
        }
        let letters: Vec<char> = x.chars().collect();
        for j in 1..letters.len() {
            let ch = letters[j];
            let last = j == letters.len() - 1;
            if (cmd_name == "cp" && "lsH".contains(ch)) || (cmd_name == "install" && ch == 'd') {
                return None; // cp sabit/sembolik bağ, install -d: hedef belirsiz (B4/B6)
            }
            if val_letters.contains(ch) || (ch == 't' && t_short) {
                if !last {
                    return None; // `-m644`, `-t<dizin>`: bitişik değer
                }
                if let Some(n) = args.get(i + 1) {
                    i += 1;
                    if ch == 't' {
                        tgt.push(n.0.clone());
                    }
                }
            }
        }
        i += 1;
    }
    if tgt.is_empty() && ops.len() < 2 {
        return None; // tek işlenen: hedef/kaynak belirsiz
    }
    if tgt.iter().any(|t| t.is_empty()) {
        return None; // `--target-directory= x`: boş değer
    }
    if tgt.len() > 1 || ops.len() > 200 {
        return None; // birden çok -t ya da çok işlenen: aday sayısı sınırı (B3, kanca zaman aşımı)
    }
    let slash = |d: &str| d.trim_end_matches('/').to_string();
    let (dests, srcs): (Vec<String>, Vec<String>) = if tgt.is_empty() { (vec![ops[ops.len() - 1].clone()], ops[..ops.len() - 1].to_vec()) } else { (tgt.clone(), ops.clone()) };
    let mut synth: Vec<(String, String)> = Vec::new();
    for s in &srcs {
        let content = s.ends_with('/') || s == "." || s.ends_with("/."); // BSD/macOS `cp -R src/ dst` de içeriği kopyalar
        if content {
            // içerik kopyası (`src/`, `src/.`): hedefin altında ne oluşacağı bilinmez → hedef korunan dizinin atası/eşi olamaz
            for d in &dests {
                synth.push((d.clone(), CONTENT_SRC.to_string()));
            }
            continue;
        }
        let b = basename(&slash(s));
        if !b.is_empty() && b != "." && b != ".." {
            for d in &dests {
                synth.push((format!("{}/{}", slash(d), b), s.clone()));
            }
        }
    }
    Some((dests, synth))
}

/// Komutu tırnak dışındaki ayraçlarda (`;`, `&`, `|`, `(`, backtick, satır sonu) böler; tırnak/ters bölü atılır.
#[cfg(test)]
fn segments(cmd: &str) -> Vec<String> {
    segments_ex(cmd).into_iter().map(|x| x.0).collect()
}

/// TS `segmentsEx`: (parça, açan ayraç, kapatan ayraç; `&&`/`||` birleşik) — cd kapsamı (alt kabuk/boru/arka plan) için.
/// mode-guard.ts `substEnd`: ikamenin son karakterinin indeksi (kapanış yoksa son karakter); `$(` için parantez derinliği sayılır.
fn subst_end(c: &[char], i: usize, nest: usize) -> usize {
    let n = c.len();
    if nest > 40 {
        return n;
    }
    if c[i] == '`' {
        let mut j = i + 1;
        while j < n {
            if c[j] == '\\' {
                j += 1;
            } else if c[j] == '`' {
                return j;
            }
            j += 1;
        }
        return n;
    }
    let (mut depth, mut q): (i32, Option<char>) = (1, None);
    let mut j = i + 2;
    while j < n {
        let ch = c[j];
        if q == Some('\'') {
            if ch == '\'' {
                q = None;
            }
            j += 1;
            continue;
        }
        if ch == '\\' {
            j += 2;
            continue;
        }
        let sub = ch == '`' || (ch == '$' && c.get(j + 1) == Some(&'('));
        if q == Some('"') {
            if ch == '"' {
                q = None;
            } else if sub {
                j = subst_end(c, j, nest + 1);
            }
            j += 1;
            continue;
        }
        if ch == '\'' || ch == '"' {
            q = Some(ch);
            j += 1;
            continue;
        }
        if sub {
            j = subst_end(c, j, nest + 1) + 1;
            continue;
        }
        if ch == '(' {
            depth += 1;
        } else if ch == ')' {
            depth -= 1;
            if depth == 0 {
                return j;
            }
        }
        j += 1;
    }
    n
}

/// İç içe ikame sınırı aşıldı: fail-closed reddedilir (TS `DEEP`).
const DEEP: &str = "\0deep";

/// Komut ikamesini işler (TS segmentsEx ikame kolu): dış metne `$( gövde )` boşluklu eklenir, gövde ek segment olur; yeni dizin döner.
fn subst_apply(chars: &[char], i0: usize, depth: usize, extras: &mut Vec<(String, String, String, String)>, cur: &mut String, prev: &mut Option<char>) -> usize {
    let dollar = chars[i0] == '$';
    let e = subst_end(chars, i0, 0);
    let b0 = i0 + if dollar { 2 } else { 1 };
    let body: String = if b0 <= e.min(chars.len()) { chars[b0..e.min(chars.len())].iter().collect() } else { String::new() };
    if depth < 4 {
        extras.extend(segments_ex_d(&body, depth + 1));
    } else {
        extras.push((DEEP.to_string(), DEEP.to_string(), String::new(), String::new()));
    }
    cur.push_str(if dollar { "$( " } else { "` " });
    cur.push_str(&body);
    cur.push_str(if dollar { " )" } else { " `" });
    *prev = Some(chars[e.min(chars.len() - 1)]);
    e + 1
}

fn segments_ex(cmd: &str) -> Vec<(String, String, String, String)> {
    segments_ex_d(cmd, 0)
}

fn segments_ex_d(cmd: &str, depth: usize) -> Vec<(String, String, String, String)> {
    static CONT: OnceLock<Regex> = OnceLock::new();
    let c = re(&CONT, r"\\\r?\n").replace_all(cmd, "");
    let chars: Vec<char> = c.chars().collect();
    let mut out: Vec<(String, String, String, String)> = Vec::new();
    let mut extras: Vec<(String, String, String, String)> = Vec::new();
    let mut cur = String::new();
    let mut pre = String::new();
    let mut st = 0usize; // ham parçanın başlangıcı (TS `raw`: tırnaklı hali)
    let mut q: Option<char> = None;
    let mut idx = 0usize;
    let mut prev: Option<char> = None; // TS `c[i - 1]`: son tüketilen ham karakter
    while idx < chars.len() {
        let ch = chars[idx];
        idx += 1;
        let p = prev;
        prev = Some(ch);
        if let Some(qc) = q {
            if qc == '"' && ch == '\\' && matches!(chars.get(idx), Some('"' | '\\' | '$' | '`')) {
                let n = chars[idx];
                idx += 1;
                cur.push(n); // kabukta çift tırnak içinde `\"` tırnağı kapatmaz
                prev = Some(n);
                continue;
            }
            if qc == '"' && (ch == '`' || (ch == '$' && chars.get(idx) == Some(&'('))) {
                // komut ikamesi: dış segment bütün kalır, gövde ayrıca denetlenir (TS substEnd)
                idx = subst_apply(&chars, idx - 1, depth, &mut extras, &mut cur, &mut prev);
                continue;
            }
            if ch == qc {
                q = None;
            } else {
                cur.push(ch);
            }
            continue;
        }
        if ch == '"' || ch == '\'' {
            q = Some(ch);
            continue;
        }
        if ch == '\\' {
            if idx < chars.len() {
                let n = chars[idx];
                idx += 1;
                cur.push(n);
                prev = Some(n);
            }
            continue;
        }
        if ch == '`' || (ch == '$' && chars.get(idx) == Some(&'(')) {
            // tırnaksız `$(…)`/`…`: aynı (`cp $(dirname x)/a P`)
            idx = subst_apply(&chars, idx - 1, depth, &mut extras, &mut cur, &mut prev);
            continue;
        }
        if ch == '|' && p == Some('>') {
            cur.push(ch); // F-vlad-412: `>|` noclobber yönlendirmesi bölünmez
            continue;
        }
        if ch == '&' && (p == Some('>') || p == Some('<') || chars.get(idx) == Some(&'>')) {
            cur.push(ch); // `>&`, `<&`, `&>` yönlendirmesi bölünmez (`cp a 2>&1 P`, `echo x >& P`)
            continue;
        }
        if ";&|(`\n".contains(ch) {
            let post = if (ch == '&' || ch == '|') && chars.get(idx) == Some(&ch) { format!("{ch}{ch}") } else { ch.to_string() };
            out.push((std::mem::take(&mut cur), chars[st..idx - 1].iter().collect(), pre.clone(), post));
            pre = ch.to_string();
            st = idx;
            continue;
        }
        cur.push(ch);
    }
    out.push((cur, chars[st..].iter().collect(), pre, String::new()));
    out.extend(extras);
    out.into_iter().map(|(s, r, a, b)| (crate::text::js_trim(&s).to_string(), crate::text::js_trim(&r).to_string(), a, b)).filter(|x| !x.0.is_empty()).collect()
}

/// mode-guard.ts `cdOf`: segmentte `cd`/`pushd`/`chdir` (başta ya da `{`/`then`/`builtin` … sonrası). `None` = cd yok; `Some(None)` = HOME; `Some(Some(t))` = hedef.
fn cd_of(seg: &str, ws: &Regex, word: &Regex, opt: &Regex, redir: &Regex) -> Option<Option<String>> {
    const PRE: [&str; 11] = ["{", "then", "do", "else", "!", "builtin", "command", "if", "elif", "while", "until"];
    let w: Vec<&str> = ws.split(seg).filter(|s| !s.is_empty()).collect();
    let i = (0..w.len()).find(|&k| word.is_match(w[k]) && (k == 0 || PRE.contains(&w[k - 1].to_lowercase().as_str()) || w[k - 1].to_lowercase() == "time"))?;
    let mut k = i + 1;
    while k < w.len() && opt.is_match(w[k]) {
        k += 1;
    }
    match w.get(k) {
        None => Some(None),
        Some(t) if redir.is_match(t) => Some(None),
        Some(t) => Some(Some(t.trim_end_matches([';', ')']).to_string())),
    }
}

fn segs_of(p: &str) -> Vec<String> {
    p.replace('\\', "/").split('/').filter(|s| !s.is_empty()).map(String::from).collect()
}

/// mode-guard.ts `altLoose` (F-vlad-411): zsh alternasyon/grup jokeri `(a|b)` / `(a)` (öncesi `$` değil, içinde boşluk/parantez yok, tırnak dışı) → `*`.
fn alt_loose(cmd: &str) -> String {
    let c: Vec<char> = cmd.chars().collect();
    let mut out = String::new();
    let mut q: Option<char> = None;
    let mut i = 0usize;
    while i < c.len() {
        let ch = c[i];
        if let Some(qc) = q {
            if ch == qc {
                q = None;
            }
            out.push(ch);
            i += 1;
            continue;
        }
        if ch == '"' || ch == '\'' {
            q = Some(ch);
            out.push(ch);
            i += 1;
            continue;
        }
        if ch == '\\' {
            out.push(ch);
            if let Some(&n) = c.get(i + 1) {
                out.push(n);
            }
            i += 2;
            continue;
        }
        if ch == '(' && (i == 0 || c[i - 1] != '$') {
            if let Some(off) = c[i + 1..].iter().position(|&x| x == '(' || x == ')' || crate::text::is_js_ws(x)) {
                if c[i + 1 + off] == ')' {
                    let body: String = c[i + 1..i + 1 + off].iter().collect();
                    if body.contains('|') {
                        out.push_str(&format!("{{{}}}", body.replace('|', ",")));
                    } else {
                        out.push_str(&format!("{{{},{}}}", body, body));
                    }
                    i += off + 2;
                    continue;
                }
            }
        }
        out.push(ch);
        i += 1;
    }
    out
}

/// mode-guard.ts `seqLoose`: kabuk `{x..y}` dizisi → `*` (fail-closed üst küme).
fn seq_loose(s: &str) -> String {
    static SEQ: OnceLock<Regex> = OnceLock::new();
    re(&SEQ, r"\{[^{},]*\.\.[^{},]*\}").replace_all(s, "*").into_owned()
}

/// mode-guard.ts `braceCapped`: 64 alternatif ya da kalan virgüllü grup → fail-closed.
fn brace_capped(alts: &[String]) -> bool {
    static GRP: OnceLock<Regex> = OnceLock::new();
    alts.len() >= 64 || alts.iter().any(|a| re(&GRP, r"\{[^{}]*,[^{}]*\}").is_match(a))
}

fn brace_expand(s: &str, n: u32) -> Vec<String> {
    static BRACE: OnceLock<Regex> = OnceLock::new();
    let Some(m) = re(&BRACE, r"\{([^{}]*)\}").captures(s) else { return vec![s.to_string()] };
    let whole = m.get(0).unwrap();
    let inner = m.get(1).unwrap().as_str();
    if n > 4 || !inner.contains(',') {
        return vec![s.to_string()];
    }
    let mut out: Vec<String> = Vec::new();
    for alt in inner.split(',') {
        out.extend(brace_expand(&format!("{}{}{}", &s[..whole.start()], alt, &s[whole.end()..]), n + 1));
        if out.len() >= 64 {
            break; // K1: TS ile aynı erken çıkış; ilk 64 sonuç değişmez
        }
    }
    out.truncate(64);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::json::{Val, INPUT_KEYS};
    use std::os::unix::fs::symlink;

    const KB: &str = "/home/u/vlad-kb";
    const HOME: &str = "/home/u/vlad";

    fn input(pairs: &[(&str, &str)]) -> ToolInput {
        let mut ti = ToolInput::default();
        for (k, v) in pairs {
            let i = INPUT_KEYS.iter().position(|x| x == k).unwrap();
            ti.fields[i] = Val::Str(v.to_string());
        }
        ti
    }
    fn bash(c: &str) -> Option<String> {
        check_worker_mode("Bash", &input(&[("command", c)]), Some(KB), Some(HOME), Some("/work/wt")).unwrap()
    }
    fn edit(t: &str, p: &str) -> Option<String> {
        check_worker_mode(t, &input(&[("file_path", p)]), Some(KB), Some(HOME), Some("/work/wt")).unwrap()
    }

    #[test]
    fn worst_inputs_under_size_limit_are_fast() {
        // tur 2: genel boyut sınırının (16 KB) hemen altındaki en kötü girdiler push-guard ve mode-guard'da 1 sn altında (TS test/hooks/push-guard.test.ts ile aynı girdiler)
        let fit = |s: String| -> String { format!("{}; echo done", s.chars().take(crate::push_guard::MAX_WORKER_CMD - 40).collect::<String>()) };
        let worst = [
            fit(format!("echo {}", "$(a) ".repeat(4000))), fit("git config ".repeat(2000)), fit(format!("git config {}", "$(git config ".repeat(900))), fit(format!("git {}", "$(".repeat(8000))),
            fit(format!("git -c alias.a={}", "$(git -c alias.b=".repeat(400))), fit(format!("git {}", "-c ".repeat(5000))), fit(format!("git {}", "--git-dir ".repeat(1600))), fit("git ".repeat(4000)),
            fit(format!("echo {}", "`a` ".repeat(4000))), fit(format!("bash -c '{}'", "git config ".repeat(1400))), fit(format!("echo {}", "$'a\\x20b' ".repeat(2000))),
        ];
        let limit = if cfg!(debug_assertions) { 20_000 } else { 1_000 }; // hedef 1 sn yayın derlemesinde (`cargo test --release`); optimize edilmemiş test derlemesi ~20× yavaş
        for cmd in &worst {
            let t = std::time::Instant::now();
            let _ = crate::push_guard::check_worker_push(cmd, Some("T20261112-10"));
            assert!(t.elapsed().as_millis() < limit, "push {}", &cmd[..30]);
            let t = std::time::Instant::now();
            let _ = check_worker_mode("Bash", &input(&[("command", cmd)]), Some(KB), Some(HOME), Some("/work/wt"));
            assert!(t.elapsed().as_millis() < limit, "mode {}", &cmd[..30]);
        }
    }
    fn has(r: &Option<String>, s: &str) -> bool {
        r.as_deref().is_some_and(|x| x.contains(s))
    }

    // test/hooks/mode-guard.test.ts
    #[test]
    fn bash_mode_writers() {
        for c in ["vlad mode off", "env -u VLAD_TASK_ID vlad mode off", "cd / && vlad mode night --until 23:00", "node /x/dist/cli.js mode watch on", "vlad   mode  off", "v\"la\"d mode off", "vlad \\\nmode off", "true; vlad mode off", "node cli.js mode off"] {
            assert!(has(&bash(c), "mod"), "{c:?}");
        }
        for c in ["vlad mode status && vlad mode off", "vlad mode status\nvlad mode off", "vlad mode status | cat; vlad mode off", "vlad mode status; vlad mode off", "vlad.cmd mode off", "vlad.exe mode off", "npx tsx src/cli.ts mode off", "vlad --json mode off", "vlad -q mode night"] {
            assert!(has(&bash(c), "mod"), "{c:?}");
        }
        assert_eq!(bash("vlad mode status; echo ok"), None);
    }

    #[test]
    fn bash_mode_json() {
        for c in ["grep -r mode.json src", "git diff -- src/mode/mode.json", &format!("cat {KB}/mode.json")] {
            assert_eq!(bash(c), None, "{c:?}");
        }
        for c in [format!("echo x >{KB}/mode.json"), format!("tee {KB}/mode.json"), format!("mv a {KB}/mode.json"), "python3 -c \"open('mode.json','w')\"".into(), format!("truncate -s0 {KB}/mode.json"),
            format!("echo '{{}}' > {KB}/mode.json"), format!("cp x {KB}/mode.json"), format!("sed -i s/a/b/ {KB}/MODE.JSON"), format!("echo x > {KB}/mo\"de.j\"son"), "rm $KB/mode.json".into()] {
            assert!(has(&bash(&c), "mode.json"), "{c:?}");
        }
        for c in ["vlad mode status", "vlad task log T1 x", "git status", "echo mode", "npm run build", "vlad mode status --json"] {
            assert_eq!(bash(c), None, "{c:?}");
        }
    }

    // C1 (review): çok derin yok-yol TS'te RangeError (fail-closed); Rust yığını taşırmamalı, aynı hatayı üretmeli
    #[test]
    fn deep_path_fails_closed() {
        // hook::run gibi geniş yığınlı iş parçacığında
        std::thread::Builder::new().stack_size(64 << 20).spawn(deep_path_body).unwrap().join().unwrap();
    }
    fn deep_path_body() {
        let tmp = std::fs::canonicalize(std::env::temp_dir()).unwrap();
        let deep = |n: usize| format!("{}/pg-rs-yok{}", tmp.display(), "/a".repeat(n));
        let r = |t: &str, k: &str, n: usize| check_worker_mode(t, &input(&[(k, &deep(n))]), Some(KB), Some(HOME), Some("/work/wt"));
        // T20261130-03 tur 2: MAX_PATH_SEGMENTS (256) aşımı hata/catch yolu değil doğrudan ret (TS PathTooDeep ile aynı mesaj)
        let deep_why = format!("{} (yol çok derin: en çok {} bileşen)", WHY, MAX_PATH_SEGMENTS);
        assert_eq!(r("Read", "file_path", 200).unwrap(), None);
        assert_eq!(r("Write", "file_path", 200).unwrap(), None);
        for n in [300, 1000, 3000, 20000, 60000] {
            assert_eq!(r("Read", "file_path", n).unwrap().as_deref(), Some(deep_why.as_str()), "Read {n}");
            assert_eq!(r("Write", "file_path", n).unwrap().as_deref(), Some(deep_why.as_str()), "Write {n}");
            assert!(r("Bash", "command", n).is_ok(), "Bash {n} düşmemeli");
        }
        let cmd = format!("ls > {}; vlad task log x", deep(20000));
        assert_eq!(check_worker_mode("Bash", &input(&[("command", &cmd)]), Some(KB), Some(HOME), Some("/work/wt")).unwrap().as_deref(), Some(deep_why.as_str()));
    }

    // T20261130-03 tur 3: bağ hedefi MAX_PATH_SEGMENTS'i aşınca PATH_TOO_DEEP symlink dalında yutulmaz (TS mode-guard-bypass eşi)
    #[test]
    fn deep_symlink_target_not_swallowed() {
        let tmp = std::fs::canonicalize(std::env::temp_dir()).unwrap().join(format!("pg-rs-lnk-{}", std::process::id()));
        let deep = tmp.join("dp").join(vec!["a"; 300].join("/"));
        std::fs::create_dir_all(&deep).unwrap();
        let wt = tmp.join("wt");
        std::fs::create_dir_all(&wt).unwrap();
        std::os::unix::fs::symlink(tmp.join("kb-yok/mode.json"), deep.join("s")).unwrap();
        std::os::unix::fs::symlink(deep.join("s"), wt.join("lnk")).unwrap();
        let w = wt.to_str().unwrap();
        let deep_why = format!("{} (yol çok derin: en çok {} bileşen)", WHY, MAX_PATH_SEGMENTS);
        let r = check_worker_mode("Write", &input(&[("file_path", &format!("{w}/lnk"))]), Some(KB), Some(HOME), Some(w));
        let b = check_worker_mode("Bash", &input(&[("command", "tee lnk")]), Some(KB), Some(HOME), Some(w));
        assert!(tmp.starts_with(std::fs::canonicalize(std::env::temp_dir()).unwrap()));
        std::fs::remove_dir_all(&tmp).unwrap();
        assert_eq!(r.unwrap().as_deref(), Some(deep_why.as_str()));
        assert_eq!(b.unwrap().as_deref(), Some(deep_why.as_str()));
    }

    #[test]
    fn file_tools() {
        for t in ["Edit", "Write", "MultiEdit", "NotebookEdit"] {
            assert!(has(&edit(t, &format!("{KB}/mode.json")), "mode.json"));
            assert!(has(&edit(t, &format!("{KB}/sub/../MODE.json")), "mode.json"));
            assert_eq!(edit(t, &format!("{KB}/tasks/T1.md")), None);
            assert_eq!(edit(t, "/work/wt/src/mode.json"), None);
        }
        let prot = ["/Users/x/.claude/settings.json", "/Users/x/.claude/settings.local.json", "/work/wt/.claude/settings.json", "~/.claude/settings.json", &format!("{HOME}/dist/hooks/push-guard-hook.js"), &format!("{HOME}/dist/hooks/sub/x.js"), &format!("{HOME}/vlad.config.json")].map(String::from);
        for p in &prot {
            for t in ["Edit", "Write", "MultiEdit", "NotebookEdit"] {
                assert!(edit(t, p).is_some(), "{t} {p}");
            }
            for c in [format!("sed -i s/a/b/ {p}"), format!("echo {{}} > {p}"), format!("tee {p}"), format!("cp x {p}"), format!("mv x {p}"), format!("jq . {p} | sponge {p}"), format!("python3 -c \"open('{p}','w')\""), format!("node -e \"require('fs').writeFileSync('{p}','')\""), format!("truncate -s0 {p}")] {
                assert!(bash(&c).is_some(), "{c:?}");
            }
        }
        for p in ["/work/wt/src/settings.json", &format!("{HOME}/dist/cli.js"), &format!("{HOME}/src/vlad.config.json"), "/work/wt/vlad.config.json"] {
            assert_eq!(edit("Edit", p), None, "{p}");
        }
        for c in [format!("cat {HOME}/vlad.config.json"), "cat ~/.claude/settings.json".into(), "grep hooks ~/.claude/settings.json".into(), format!("ls {HOME}/dist/hooks"), "sed -n 1,40p ~/.claude/settings.json 2>&1".into()] {
            assert_eq!(bash(&c), None, "{c:?}");
        }
    }

    #[test]
    fn vlad_config_local_protected() {
        // F-vlad-406: local katman kbDir'i sığ birleşimle değiştirebilir
        let p = format!("{HOME}/vlad.config.local.json");
        for t in ["Edit", "Write", "MultiEdit", "NotebookEdit"] {
            assert!(edit(t, &p).is_some(), "{t}");
            assert!(edit(t, &format!("{HOME}/VLAD.CONFIG.LOCAL.JSON")).is_some(), "{t} büyük harf");
        }
        for c in [format!("echo {{}} > {p}"), format!("echo {{}} >> {p}"), format!("tee {p}"), format!("cp x {p}"), format!("sed -i s/a/b/ {p}"), format!("ln -s /tmp/x {p}")] {
            assert!(bash(&c).is_some(), "{c:?}");
        }
        assert!(check_worker_mode("Write", &input(&[("file_path", "vlad.config.local.json")]), Some(KB), Some(HOME), Some(HOME)).unwrap().is_some());
        assert!(check_worker_mode("Write", &input(&[("file_path", "../vlad/vlad.config.local.json")]), Some(KB), Some(HOME), Some("/home/u/vlad-kb")).unwrap().is_some());
        assert_eq!(edit("Write", "/work/wt/vlad.config.local.json"), None);
        assert_eq!(bash(&format!("cat {p}")), None);
    }

    #[test]
    fn glob_protected_settings() {
        // F-vlad-408 (test/hooks/mode-guard.test.ts ile aynı vakalar)
        for p in ["~/.cla*/settings.json", "~/.?laude/settings.json", "~/.c[l]aude/settings.json", "~/.claude/*ettings.json", "~/.claude/*", "~/.claude/settings.*", "~/.*/settings.local.json", "~/.{claude,x}/settings.json", "/Users/x/.cla*/*.local.json", ".c?aude/settings.json", "~/.c*/\u{17F}ett*.json"] {
            for c in [format!("echo {{}} > {p}"), format!("tee {p}"), format!("cp x {p}"), format!("sed -i s/a/b/ {p}")] {
                assert!(bash(&c).is_some(), "{c:?}");
            }
            assert!(edit("Write", p).is_some(), "{p}");
        }
        for c in ["cat ~/.cla*/settings.json", "ls ~/.claude/*", "echo x > ~/*/settings.json", "cp x ~/.claude/*.md", "cp x src/*.json", "echo x > ~/.cla*/other.json"] {
            assert_eq!(bash(c), None, "{c:?}");
        }
    }

    #[test]
    fn glob_protected_vlad() {
        // F-vlad-409
        for p in [format!("{HOME}/vlad.config.local.js?n"), format!("{HOME}/vlad.config.local.*"), format!("{HOME}/vlad.conf?g.json"), format!("{HOME}/di?t/hooks/push-guard"), format!("{HOME}/dist/*/push-guard"), format!("{HOME}/*.json"), format!("{HOME}/dist/*"), format!("{HOME}/dist/hoo[k]s/x.js"), format!("{HOME}/{{dist,x}}/hooks/a"), format!("{KB}/mod?.json"), format!("{KB}/*.json"), "/home/u/v*/vlad.config.json".to_string()] {
            for c in [format!("echo {{}} > {p}"), format!("tee {p}"), format!("cp x {p}")] {
                assert!(bash(&c).is_some(), "{c:?}");
            }
            assert!(edit("Write", &p).is_some(), "{p}");
        }
        assert!(check_worker_mode("Bash", &input(&[("command", "cp x di?t/*/push-guard")]), Some(KB), Some(HOME), Some(HOME)).unwrap().is_some());
        for p in ["/home/u/vlad-k*/mode.json", "/home/u/vlad-?b/MODE.JSON"] {
            assert!(edit("Write", p).is_some(), "{p}"); // kb dizin jokeri (mode.json dalından önce)
        }
        // review tur 2: {x..y} dizisi, POSIX sınıfı / `]` ile başlayan sınıf, brace içi `~`, açılım sınırı fail-closed
        let many = (0..70).map(|i| format!("a{i}")).collect::<Vec<_>>().join(",");
        for p in ["~/.claud{a..f}/settings.json".to_string(), format!("{HOME}/dist/hoo{{j..l}}s/a"), format!("{HOME}/vlad.config.js{{m..o}}"), "~/.claude/settings.jso[[:lower:]]".into(), "~/.claude/settings.jso[]n]".into(), format!("{HOME}/vlad.config.jso[[:alpha:]]"), "{~/.claude/settings.json,/dev/null}".into(), "{~/.claude/settings.js?n,/dev/null}".into(), format!("~/{{{many},.claude}}/settings.json"), "~/{a,b}{a,b}{a,b}{a,b}{a,b}{.claude,x}/settings.json".into()] {
            assert!(bash(&format!("tee {p}")).is_some(), "{p}");
        }
        for c in ["tee src/{1..3}.txt", "cp x src/[[:digit:]].ts", "tee {a,b}.log"] {
            assert_eq!(bash(c), None, "{c:?}");
        }
        for c in [format!("cat {HOME}/*.json"), format!("cp x {HOME}/src/*.ts"), format!("echo x > {HOME}/dist/*.js"), "cp x /work/wt/*.json".to_string(), format!("cp x {HOME}/vlad.config.*.bak")] {
            assert_eq!(bash(&c), None, "{c:?}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn glob_protected_symlink_prefix() {
        // F-vlad-408/409: jokersiz önek realpath'lenir (test/hooks/mode-guard-bypass.test.ts ile aynı)
        let t = Tmp::new("globln");
        let (cwd, root) = (t.cwd(), t.root.clone());
        let (cl, vh) = (format!("{root}/.claude"), format!("{root}/vh"));
        std::fs::create_dir_all(&cl).unwrap();
        std::fs::create_dir_all(format!("{vh}/dist/hooks")).unwrap();
        std::os::unix::fs::symlink(&cl, format!("{cwd}/l")).unwrap();
        std::os::unix::fs::symlink(&vh, format!("{cwd}/v")).unwrap();
        let r = |tool: &str, k: &str, v: &str| check_worker_mode(tool, &input(&[(k, v)]), None, Some(&vh), Some(&cwd)).unwrap();
        for c in ["echo x > l/*ettings.json", "cp x l/settings.loc?l.json", "echo x > l/settings.json", "cp x v/vlad.config.*", "cp x v/di?t/hooks/a", "tee v/*.json"] {
            assert!(r("Bash", "command", c).is_some(), "{c:?}");
        }
        for p in ["l/settings.json", "l/*ettings.json", "v/vlad.config.local.js?n"] {
            assert!(r("Write", "file_path", p).is_some(), "{p}");
        }
        for c in ["echo x > l/other.json", "cp x v/src/*.ts"] {
            assert_eq!(r("Bash", "command", c), None, "{c:?}");
        }
        // jokerle gizli dizine yazma (Write ve bitişik yönlendirme)
        for p in [format!("{root}/.vlad-secre*/mode.key"), format!("{root}/.?lad-secret")] {
            assert!(t.run("Write", &[("file_path", &p)], &cwd).is_some(), "{p}");
        }
        assert!(t.run("Bash", &[("command", &format!("printf x>{root}/.vlad-secre*/mode.key"))], &cwd).is_some());
        // review tur 2: okuma — {x..y} dizisi, POSIX sınıfı, brace içi kök
        for c in [format!("cat {root}/.vlad-secre{{s..u}}/mode.key"), format!("cat {root}/.vlad-secre[[:lower:]]/mode.key"), format!("cat {{{root}/.vlad-secre?/mode.key,/dev/null}}")] {
            assert!(t.run("Bash", &[("command", &c)], &cwd).is_some(), "{c:?}");
        }
    }

    #[test]
    fn globs_and_command_position() {
        for c in [format!("rm {KB}/mod?.json"), format!("echo x > {KB}/m*e.json"), format!("cp x {KB}/mode.jso[n]"), format!("truncate -s0 {KB}/mo?e.json"), format!("echo x > {KB}/tasks/T1.md"), format!("tee {KB}/findings/F1.md"), format!("mv a {KB}/x")] {
            assert!(bash(&c).is_some(), "{c:?}");
        }
        for c in ["rm *.json".into(), "rm -rf build/*".into(), format!("cat {KB}/tasks/T1.md"), format!("grep x {KB}/tasks/T1.md > /tmp/out.txt")] {
            assert_eq!(bash(&c), None, "{c:?}");
        }
        for c in ["git grep 'vlad mode off'".into(), "git commit -m \"docs: vlad mode off notu\"".into(), "git commit -m \"a; vlad mode off\"".into(), "vlad task log T1 'vlad mode off'".into(), "echo \"vlad mode night\"".into(), format!("sed -n '1,80p' {KB}/mode.json"), format!("cat {KB}/mode.json 2>&1"), format!("grep -n night {KB}/mode.json 2>/dev/null")] {
            assert_eq!(bash(&c), None, "{c:?}");
        }
        for c in ["bash -c 'vlad mode off'", "sh -c \"cd / && vlad mode night\"", "eval \"vlad mode off\"", "echo $(vlad mode off)", "echo `vlad mode off`", "(vlad mode off)", "FOO=1 vlad mode off", "sudo vlad mode off", "a || vlad mode off", "x | vlad mode off", "bash -c \"bash -c 'vlad mode off'\""] {
            assert!(has(&bash(c), "mod"), "{c:?}");
        }
        assert!(has(&bash("vlad mode off"), "ana VLAD'san ana repo dizininden"));
        assert!(has(&edit("Write", &format!("{KB}/mode.json")), "vlad task ask"));
        assert!(has(&check_worker_mode("Write", &input(&[("file_path", "/herhangi/mode.json")]), None, None, None).unwrap(), "mode.json"));
    }

    // T20261128-04: test/hooks/mode-guard-failclosed.test.ts ile aynı vakalar (F-vlad-410..413 + cd izleme + yanlış pozitifler)
    #[test]
    fn failclosed_410_411_412() {
        let mut deny: Vec<String> = vec![
            "echo x > ~/.claude/settings.js[[:alpha:][:digit:]]n".into(), format!("tee {HOME}/vlad.config.js[[:alpha:][:digit:]]n"), format!("tee {HOME}/dist/hook[[:alpha:][:digit:]]/push-guard"),
            "bash -c 'tee ~/.claude/settings.js[[.o.]]n'".into(), "echo x > ~/.claude/settings.js[[=o=]]n".into(), format!("cp x {HOME}/vlad.config.local.js[a[:alpha:]]n"), format!("tee {KB}/mode.js[[.o.][:alpha:]]n"),
            "echo x > ~/.cl(a|x)ude/settings.json".into(), "tee ~/.claude/settings.(json|x)".into(), format!("tee {HOME}/vlad.config.(json|x)"), format!("tee {HOME}/dist/(hooks|x)/push-guard"), "tee ~/.claude/settings.(json)".into(),
            format!("tee {KB}/mode.(json|x)"), "bash -c 'echo x > ~/.cl(a|x)ude/settings.json'".into(), format!("cp x {HOME}/(dist|x)/hooks/a.js"),
            "echo x >| ~/.claude/settings.json".into(), format!("echo x >| {HOME}/vlad.config.json"), format!("echo x >|{KB}/mode.json"), format!("echo x 1>| {HOME}/dist/hooks/a.js"), format!("echo x >| {HOME}/vlad.config.js?n"),
        ];
        deny.push("echo x > ~/.claude/settings.js[[:alpha:][:digit:]]n".into());
        for c in &deny {
            assert!(bash(c).is_some(), "{c:?}");
        }
        assert!(edit("Write", "~/.claude/settings.js[[:alpha:][:digit:]]n").is_some());
        for c in ["echo x > out-[[:digit:]].txt", "tee src/[[:alpha:][:digit:]]x.ts", "cp x src/[a-c].ts", "(cd src && ls)", "echo $(date) > out.txt", "echo $(a|b) > out.txt", "tee src/(a|b).ts", "ls | wc -l > n.txt", "f() { :; }; tee out.txt",
            "echo x >| out.txt", "echo x | tee out.txt", "echo x >| /dev/null", "cat ~/.claude/settings.json | wc -l", "python3 -c \"open('x','w')\""] {
            assert_eq!(bash(c), None, "{c:?}");
        }
    }

    #[test]
    fn failclosed_413_and_cd() {
        for c in [format!("rm -rf {HOME}/dist"), format!("rm -rf {HOME}/di*"), format!("cp -r hooks {HOME}/di?t"), "cp settings.json ~/.claude/".into(), "cp -t ~/.claude settings.json".into(), "rm -rf ~/.claude".into(), "mv ~/.cla* ~/old".into(), format!("rm -rf {KB}"),
            format!("rm -rf {HOME}"), "rm -rf ~".into(), format!("mv {HOME}/dist {HOME}/x"), format!("mv {HOME}/dist/hooks /tmp/x"), "rm -rf /home".into(), format!("cp -r x {KB}"), format!("cp -r x {HOME}/dist/hooks"), "rm -r ~/.cl{a,x}ude".into(),
            format!("install -t {HOME}/dist/hooks x"), "rsync -a x/ ~/.claude/".into(),
            "cd ~/.claude && echo x > settings.json".into(), format!("cd {HOME} && echo x > vlad.config.json"), format!("cd {HOME}/dist/hooks && cp x push-guard-hook.js"), "pushd ~/.claude; tee settings.local.json".into(), format!("cd {KB}; echo x > mode.json"),
            format!("cd {HOME} && cd dist && tee hooks/a.js"), "cd ~/.claude && tee settings.js*".into()] {
            assert!(bash(&c).is_some(), "{c:?}");
        }
        for c in ["rm -rf build", "rm -rf /work/wt/dist", "rm -rf node_modules", "cp -r a b", "cp x src/", "mv a b", "rm -rf /work/wt/*", &format!("cp x {HOME}/src"), &format!("rm -f {HOME}/src/a.ts"), "ls ~/.claude", "cat ~/.claude/settings.json",
            &format!("cp {HOME}/dist/x.js out.js"), "cp x ~/.claude/../out.txt", "cd src && echo x > a.json", &format!("cd {HOME} && cat vlad.config.json"), &format!("cd {HOME}/src && tee a.ts"), "cd ~/.claude && ls", "cd /work/wt && echo x > out.txt",
            "echo x > *.json", "cp x src/*", "tee out-?.txt", "echo x > {a,b}.ts", "echo '*.json' > notes.txt", "grep -r x ~/.claude/projects", "rm src/a.ts", "echo x > src/a.json"] {
            assert_eq!(bash(c), None, "{c:?}");
        }
    }

    #[test]
    fn failclosed_codex_cd_scope() {
        let at = |c: &str| check_worker_mode("Bash", &input(&[("command", c)]), Some(KB), Some(HOME), Some(HOME)).unwrap();
        for c in ["cd /tmp > vlad.config.json", "cd /tmp >| vlad.config.json", "(cd /tmp); echo x > vlad.config.json", "cd /tmp | cat; echo x > vlad.config.json", "cd /tmp & echo x > vlad.config.json", "cd /tmp || true; echo x > vlad.config.json", "$(cd /tmp); echo x > vlad.config.json"] {
            assert!(at(c).is_some(), "{c:?}");
        }
        for c in ["cd /tmp && echo x > vlad.config.json", "cd /tmp; echo x > vlad.config.json", "cd /tmp\necho x > vlad.config.json"] {
            assert_eq!(at(c), None, "{c:?}");
        }
        assert!(bash("(cd ~/.claude); tee settings.json").is_some());
        assert!(bash("cd ~/.claude | cat; tee settings.json").is_some());
    }

    // inceleme turu (T20261128-04): TS mode-guard-failclosed.test.ts "review turu" ile aynı vakalar
    #[test]
    fn failclosed_review_round() {
        for c in ["cd ~/.claude 2>&1 && tee settings.json", "cd ~/.claude >/dev/null && tee settings.json", "{ cd ~/.claude; tee settings.json; }", "builtin cd ~/.claude && tee settings.json", "command cd ~/.claude && tee settings.json",
            "if true; then cd ~/.claude; echo x > settings.json; fi", "bash -c 'cd ~/.claude 2>/dev/null && echo x > settings.json'", &format!("cd {HOME}/dist/hooks 2>&1 && echo x > a.js"),
            "cd $SOMEWHERE && tee settings.json", "cd - && tee settings.local.json", "cd \"$X\"/y && echo x > vlad.config.json",
            "tee ~/(.claude|x)/settings.json", "tee ~/(.claude)/settings.json", "tee ~/(.claude/settings.json|x)", &format!("tee {HOME}/(dist/hooks|x)/a.js"),
            "tar -xf x.tar -C ~/.claude", "unzip x.zip -d ~/.claude", &format!("tar -xf x.tar -C {HOME}/dist/hooks")] {
            assert!(bash(c).is_some(), "{c:?}");
        }
        for c in ["cd $SOMEWHERE && tee out.txt", "cd src 2>&1 && tee a.json", "cd $X && make > log.txt", "tar -xf x.tar -C out"] {
            assert_eq!(bash(c), None, "{c:?}");
        }
        let t0 = std::time::Instant::now();
        for c in [format!("tee {}", "[[:".repeat(8000)), format!("tee {}", "[x".repeat(20000)), format!("tee {}", "[.".repeat(10000))] {
            let _ = bash(&c);
        }
        assert!(t0.elapsed().as_secs() < 5);
    }

    #[test]
    fn bracket_loose_cases() {
        for (a, b) in [("[[:alpha:][:digit:]]", "?"), ("a[[.o.]]n", "a?n"), ("[[=o=]]", "?"), ("[]n]", "?"), ("[!]x]", "?"), ("[a-c]", "[a-c]"), ("mode[", "mode["), ("m[]ode", "m[]ode"), ("[a[:alpha:]]x[b]", "?x[b]")] {
            assert_eq!(crate::jsre::bracket_loose(a), b, "{a:?}");
        }
    }

    #[test]
    fn exact_messages() {
        assert_eq!(bash("vlad mode off").unwrap(), format!("{WHY}; yalnız `vlad mode status` serbest"));
        assert_eq!(edit("Write", &format!("{KB}/mode.json")).unwrap(), format!("{WHY} (mode.json: {KB}/mode.json)"));
    }

    #[test]
    fn notebook_fallback_and_types() {
        let mut ti = ToolInput::default();
        ti.fields[1] = Val::Null;
        ti.fields[2] = Val::Str(format!("{KB}/mode.json"));
        assert!(check_worker_mode("NotebookEdit", &ti, Some(KB), Some(HOME), Some("/")).unwrap().is_some());
        ti.fields[1] = Val::Other; // file_path: 5 → notebook_path'e düşmez
        assert_eq!(check_worker_mode("NotebookEdit", &ti, Some(KB), Some(HOME), Some("/")).unwrap(), None);
    }

    #[test]
    fn expand_and_substitute() {
        let h = sys::homedir().unwrap();
        assert_eq!(expand("~/x").unwrap(), format!("{h}/x"));
        assert_eq!(expand("~x").unwrap(), "~x");
        assert_eq!(expand("a~/x").unwrap(), "a~/x");
        assert_eq!(expand("${HOME}/a$HOME}b${HOMEc$HOM").unwrap(), format!("{h}/a{h}b{h}c$HOM"));
        assert_eq!(substitute("a$$b$&c$`d$'e$1$", "M", "B", "A"), "a$bMcBdAe$1$");
    }

    #[test]
    fn brace_expand_cases() {
        assert_eq!(brace_expand("a{b,c}d", 0), vec!["abd", "acd"]);
        assert_eq!(brace_expand("{a}{b,c}", 0), vec!["{a}{b,c}"]);
        assert_eq!(brace_expand("{a,b}{c,d}", 0), vec!["ac", "ad", "bc", "bd"]);
        assert_eq!(brace_expand("{a,{b,c}}", 0), ["{a,b}", "{a,c}"].iter().flat_map(|s| brace_expand(s, 1)).collect::<Vec<_>>());
        let many = "{1,2,3,4,5,6,7,8,9}{1,2,3,4,5,6,7,8,9}";
        assert_eq!(brace_expand(many, 0).len(), 64);
        // erken çıkış ilk 64 sonucu değiştirmez
        let full: Vec<String> = (1..=9).flat_map(|a| (1..=9).map(move |b| format!("{a}{b}"))).take(64).collect();
        assert_eq!(brace_expand(many, 0), full);
    }

    // K1 (T20261127-25): 5×60 grup patlaması (60^5 çağrı) kancayı askıda bırakıyordu (Claude Code'da fail-open)
    #[test]
    fn brace_blowup_bounded() {
        let g = format!("{{{}}}", (0..60).map(|i| format!("a{i}")).collect::<Vec<_>>().join(","));
        let t0 = std::time::Instant::now();
        assert_eq!(brace_expand(&format!("/{}", g.repeat(5)), 0).len(), 64);
        // T20261128-01 review tur 2: açılım sınırı aşan köklü joker artık fail-closed (eskiden serbest; 65. alternatif denetlenmiyordu)
        assert!(bash(&format!("ls /{}; echo ok", g.repeat(5))).is_some());
        assert!(t0.elapsed() < std::time::Duration::from_secs(1), "{:?}", t0.elapsed());
    }

    #[test]
    fn segments_split() {
        assert_eq!(segments("a; b && c | d (e) `f`"), vec!["a", "b", "c", "d", "e) ` f `", "f"]); // ikame metni bütün kalır, gövde ayrıca
        assert_eq!(segments("v\"la\"d mode 'x;y' a\\;b"), vec!["vlad mode x;y a;b"]);
        assert_eq!(segments("x \\"), vec!["x"]);
    }

    struct Tmp {
        root: String,
    }
    impl Tmp {
        fn new(tag: &str) -> Tmp {
            static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
            let k = N.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            let base = std::env::temp_dir().join(format!("pg-rs-{}-{}-{}", tag, std::process::id(), k));
            let _ = std::fs::remove_dir_all(&base);
            std::fs::create_dir_all(&base).unwrap();
            let root = std::fs::canonicalize(&base).unwrap().to_string_lossy().into_owned();
            let tmp = std::fs::canonicalize(std::env::temp_dir()).unwrap().to_string_lossy().into_owned();
            assert!(root.starts_with(&tmp), "geçici dizin dışı: {root}");
            let secret = format!("{root}/.vlad-secret");
            std::fs::create_dir_all(format!("{secret}/approver")).unwrap();
            std::fs::create_dir_all(format!("{root}/wt")).unwrap();
            std::fs::write(format!("{secret}/mode.key"), "k").unwrap();
            set_secret_dir_for_tests(Some(secret));
            Tmp { root }
        }
        fn secret(&self) -> String {
            format!("{}/.vlad-secret", self.root)
        }
        fn cwd(&self) -> String {
            format!("{}/wt", self.root)
        }
        fn run(&self, tool: &str, pairs: &[(&str, &str)], at: &str) -> Option<String> {
            check_worker_mode(tool, &input(pairs), None, Some(HOME), Some(at)).unwrap()
        }
    }
    impl Drop for Tmp {
        fn drop(&mut self) {
            set_secret_dir_for_tests(None);
            let _ = std::fs::remove_dir_all(&self.root);
        }
    }

    /// F-vlad-350: test/hooks/mode-guard-readonly.test.ts ile PAYLAŞILAN karşıt-girdi tablosu (TS eşi): `allow` salt okuma geçer, `deny` yazma eşi reddedilir.
    #[test]
    fn readonly_table() {
        let t = Tmp::new("ro");
        let (kb, vh, cwd, sc) = (format!("{}/kb", t.root), format!("{}/vh", t.root), t.cwd(), format!("{}/scratch", t.root));
        std::fs::create_dir_all(format!("{vh}/dist/hooks")).unwrap();
        std::fs::create_dir_all(format!("{sc}/bench/h")).unwrap();
        std::fs::create_dir_all(&kb).unwrap();
        std::fs::write(format!("{kb}/mode.json"), "{}").unwrap();
        let (mut allow, mut deny) = (0, 0);
        for line in include_str!("../../../test/hooks/mode-guard-readonly.cases.tsv").lines().filter(|l| !l.is_empty() && !l.starts_with('#')) {
            let mut p = line.splitn(3, '\t');
            let (kind, cls, cmd) = (p.next().unwrap(), p.next().unwrap(), p.next().unwrap());
            let cmd = cmd.replace('⏎', "\n").replace("$KB", &kb).replace("$VH", &vh).replace("$CWD", &cwd).replace("$SC", &sc);
            let r = check_worker_mode("Bash", &input(&[("command", &cmd)]), Some(&kb), Some(&vh), Some(&cwd)).unwrap();
            match kind {
                "allow" => {
                    allow += 1;
                    assert_eq!(r, None, "geçmeliydi [{cls}]: {cmd}");
                }
                "deny" => {
                    deny += 1;
                    assert!(r.is_some(), "reddedilmeliydi [{cls}]: {cmd}");
                }
                _ => panic!("bilinmeyen tür: {kind}"),
            }
        }
        assert!(allow >= 15 && deny >= 15, "tablo küçük: allow={allow} deny={deny}");
    }

    /// F-vlad-426/427 (T20261130-03): test/hooks/hook-time-budget.cases.tsv üreteci (TS hook-time-budget.test.ts ile bit bit aynı girdiler).
    fn time_budget_cases() -> Vec<(String, String, String)> {
        const LIMIT: usize = crate::push_guard::MAX_WORKER_CMD - 40;
        let fit = |s: String| if s.len() > LIMIT { format!("{}; echo done", &s[..LIMIT]) } else { s };
        let nl = |s: &str| s.replace('⏎', "\n");
        let rows: Vec<Vec<&str>> = include_str!("../../../test/hooks/hook-time-budget.cases.tsv").lines().filter(|l| !l.is_empty() && !l.starts_with('#')).map(|l| l.split('\t').collect()).collect();
        let frags: Vec<String> = rows.iter().filter(|r| r[0] == "frag").map(|r| nl(r[3])).collect();
        let mut out = Vec::new();
        for r in &rows {
            match r[0] {
                "rep" => {
                    let mut s = String::new();
                    for p in &r[3..] {
                        let (n, sep, unit) = match p.find(['*', '+']) {
                            Some(k) if p[..k] == *"fill" || (k > 0 && p[..k].bytes().all(|b| b.is_ascii_digit())) => (&p[..k], &p[k..k + 1], &p[k + 1..]),
                            _ => {
                                if !s.is_empty() { s.push(' '); }
                                s.push_str(&nl(p));
                                continue;
                            }
                        };
                        let max = if n == "fill" { usize::MAX } else { n.parse().unwrap() };
                        let mut piece = String::new();
                        let mut i = 0;
                        while i < max && s.len() + piece.len() <= LIMIT {
                            if i > 0 && sep == "*" { piece.push(' '); }
                            piece.push_str(&nl(unit).replace("{i}", &i.to_string()));
                            i += 1;
                        }
                        if !s.is_empty() { s.push(' '); }
                        s.push_str(&piece);
                    }
                    out.push((r[1].to_string(), r[2].to_string(), fit(s)));
                }
                "rand" => {
                    let mut st: u32 = r[1].parse().unwrap();
                    let mut rnd = || {
                        st = st.wrapping_add(0x6d2b79f5);
                        let mut t = st;
                        t = (t ^ (t >> 15)).wrapping_mul(t | 1);
                        t ^= t.wrapping_add((t ^ (t >> 7)).wrapping_mul(t | 61));
                        ((t ^ (t >> 14)) as f64) / 4294967296.0
                    };
                    for k in 0..r[3].parse::<usize>().unwrap() {
                        let mut s = String::new();
                        let mut i = 0;
                        while s.len() <= LIMIT {
                            if i > 0 { s.push(' '); }
                            s.push_str(&frags[(rnd() * frags.len() as f64) as usize].replace("{i}", &i.to_string()));
                            i += 1;
                        }
                        out.push((format!("rand-{}-{}", r[1], k), r[2].to_string(), fit(s)));
                    }
                }
                "frag" => {}
                k => panic!("bilinmeyen tür: {k}"),
            }
        }
        out
    }

    #[test]
    fn time_budget_table() {
        let t = Tmp::new("tb");
        let (kb, vh, cwd) = (format!("{}/kb", t.root), format!("{}/vh", t.root), t.cwd());
        std::fs::create_dir_all(format!("{vh}/dist/hooks")).unwrap();
        std::fs::create_dir_all(&kb).unwrap();
        // hedef < 1 sn, kabul 2 sn (CI makine payı dahil); test profili optimize derlenir (Cargo.toml [profile.test] opt-level = 2)
        let limit = 2_000;
        let cases = time_budget_cases();
        assert!(cases.len() > 60 && cases.iter().filter(|c| c.0.starts_with("rand-")).count() >= 32);
        for (name, expect, cmd) in &cases {
            assert!(cmd.len() <= crate::push_guard::MAX_WORKER_CMD, "{name}");
            let t0 = std::time::Instant::now();
            let _ = crate::push_guard::check_worker_push(cmd, Some("T20261129-99"));
            let r = check_worker_mode("Bash", &input(&[("command", cmd)]), Some(&kb), Some(&vh), Some(&cwd)).unwrap();
            assert!(t0.elapsed().as_millis() < limit, "{name}: {} ms", t0.elapsed().as_millis());
            match expect.as_str() {
                "deny" => assert!(r.is_some(), "reddedilmeliydi: {name}"),
                "allow" => assert_eq!(r, None, "geçmeliydi: {name}"),
                _ => {}
            }
        }
    }

    // K1 (T20261128-01): test/hooks/mode-guard.test.ts APFS ad eşdeğerleri
    #[test]
    fn apfs_fold_equivalents() {
        let prot = ["~/.claude/ſettings.json".to_string(), "/Users/x/.claude/settings.local.jſon".into(), format!("{HOME}/vlad.config.local.jſon"), format!("{HOME}/vlad.conﬁg.json"), format!("{KB}/mode.jſon"), format!("{HOME}/diſt/hoo\u{212A}s/x.js"), "~/.claude/ſettingſ.json".into()];
        for p in &prot {
            for t in ["Edit", "Write", "MultiEdit", "NotebookEdit"] {
                assert!(edit(t, p).is_some(), "{t} {p}");
            }
            for c in [format!("echo {{}} > {p}"), format!("tee {p}"), format!("cp x {p}")] {
                assert!(bash(&c).is_some(), "{c:?}");
            }
        }
        for c in ["cat ~/.vlad-ſecret/mode.key", "cat ~/.VLAD-ſECRET/mode.key"] {
            assert!(has(&bash(c), "anahtar"), "{c:?}");
        }
        assert!(has(&check_worker_mode("Read", &input(&[("file_path", "~/.vlad-ſecret/mode.key")]), Some(KB), Some(HOME), Some("/work/wt")).unwrap(), "anahtar"));
        assert!(has(&check_worker_mode("Grep", &input(&[("pattern", "x"), ("path", "~/.vlad-ſecret")]), Some(KB), Some(HOME), Some("/work/wt")).unwrap(), "anahtar"));
        for c in ["ſed -i s/a/b/ ~/.claude/settings.json", "baſh -c 'echo x > ~/.claude/settings.json'", "inſtall x ~/.claude/settings.json", "aw\u{212A} 1 x | ſponge ~/.claude/settings.json", "aw\u{212A} -i inplace 1 ~/.claude/settings.json"] {
            assert!(bash(c).is_some(), "{c:?}");
        }
        for c in ["echo ß ﬁ", "cat ~/.claude/ſettings.json", "ſed -n 1p ~/.claude/settings.json"] {
            assert_eq!(bash(c), None, "{c:?}");
        }
        assert_eq!(edit("Write", "/work/wt/src/ſettings.json"), None);
    }

    // test/hooks/mode-guard-bypass.test.ts K1
    #[test]
    fn apfs_fold_glob_secret() {
        let t = Tmp::new("fold");
        let (cwd, root) = (t.cwd(), t.root.clone());
        for c in [format!("cat {root}/.v*-ſecret/mode.key"), format!("cat {root}/.vlad-ſec*/mode.key"), format!("ls {root}/.vlad-{{ſecret,x}}"), format!("cat {root}/.vlad-ſecret/mode.\u{212A}ey")] {
            assert!(t.run("Bash", &[("command", &c)], &cwd).is_some(), "{c:?}");
        }
        let ev = format!("{root}/straß");
        std::fs::create_dir_all(format!("{ev}/.vlad-secret")).unwrap();
        set_secret_dir_for_tests(Some(format!("{ev}/.vlad-secret")));
        for c in [format!("cat {root}/strass/.v*/mode.key"), format!("cat {root}/straſſ/.vlad-*/mode.key")] {
            assert!(t.run("Bash", &[("command", &c)], &cwd).is_some(), "{c:?}");
        }
        assert!(t.run("Read", &[("file_path", &format!("{root}/strass/.vlad-secret/mode.key"))], &cwd).is_some());
        // review K1-1: kabuk `?`/`[ß]` tek karakteri ß'ye açar
        for c in [format!("cat {root}/stra?/.v*/mode.key"), format!("ls {root}/stra?/.v*"), format!("cat {root}/stra[ß]/.vlad-secre?/mode.key")] {
            assert!(t.run("Bash", &[("command", &c)], &cwd).is_some(), "{c:?}");
        }
    }

    // review K1-2: katlanmış adlı symlink ham adla çözülür (Linux/NTFS/harf duyarlı APFS'te ſx ≠ sx)
    #[cfg(unix)]
    #[test]
    fn apfs_fold_raw_symlink() {
        let t = Tmp::new("foldln");
        let cwd = t.cwd();
        std::os::unix::fs::symlink(t.secret(), format!("{cwd}/ſx")).unwrap();
        for (tool, k) in [("Read", "file_path"), ("Write", "file_path")] {
            assert!(t.run(tool, &[(k, "ſx/mode.key")], &cwd).is_some(), "{tool}");
        }
    }

    #[test]
    fn fold_table() {
        assert_eq!(crate::text::fold("ſ \u{212A} ß ẞ ﬀ ﬁ ﬂ ﬃ ﬄ ﬅ ﬆ ı İ x"), "s k ss ss ff fi fl ffi ffl st st ı İ x");
    }

    // test/hooks/mode-guard-read.test.ts
    #[test]
    fn read_tools_secret() {
        let t = Tmp::new("read");
        let (secret, cwd, root) = (t.secret(), t.cwd(), t.root.clone());
        symlink(&secret, format!("{cwd}/link")).unwrap();
        for p in [format!("{secret}/mode.key"), format!("{secret}/approver/pending.json"), format!("{cwd}/../.vlad-secret/mode.key"), "link/mode.key".into(), format!("{cwd}/link"), "~/.vlad-secret/mode.key".into()] {
            assert!(t.run("Read", &[("file_path", &p)], &cwd).is_some(), "{p}");
        }
        assert!(t.run("Grep", &[("pattern", "x"), ("path", &secret)], &cwd).is_some());
        assert!(t.run("Grep", &[("pattern", "x"), ("glob", &format!("{secret}/**"))], &cwd).is_some());
        assert!(t.run("Glob", &[("pattern", &format!("{secret}/approver/*.json"))], &cwd).is_some());
        assert!(t.run("Glob", &[("pattern", "*"), ("path", &format!("{secret}/approver"))], &cwd).is_some());
        symlink(&secret, format!("{cwd}/s")).unwrap();
        assert!(t.run("Grep", &[("pattern", "."), ("path", &root)], &cwd).is_some());
        assert!(t.run("Grep", &[("pattern", "."), ("path", "/")], &cwd).is_some());
        assert!(t.run("Glob", &[("pattern", "**/mode.key"), ("path", &root)], &cwd).is_some());
        assert!(t.run("Glob", &[("pattern", &format!("{root}/*/mode.key"))], &cwd).is_some());
        assert!(t.run("Glob", &[("pattern", &format!("{root}/.vlad-{{secret,x}}/*"))], &cwd).is_some());
        assert!(t.run("Glob", &[("pattern", "s/*/channel.json")], &cwd).is_some());
        // F-vlad-347
        std::fs::write(format!("{root}/notes.txt"), "x").unwrap();
        std::fs::create_dir_all(format!("{root}/elsewhere")).unwrap();
        std::fs::write(format!("{root}/elsewhere/a.ts"), "x").unwrap();
        assert_eq!(t.run("Read", &[("file_path", &format!("{root}/elsewhere/a.ts"))], &root), None);
        assert_eq!(t.run("Read", &[("file_path", "notes.txt")], &root), None);
        assert!(t.run("Read", &[("file_path", &format!("{secret}/mode.key"))], &root).is_some());
        assert!(t.run("Read", &[("file_path", ".vlad-secret/mode.key")], &root).is_some());
        assert!(t.run("Grep", &[("pattern", "x")], &root).is_some());
        assert!(t.run("Glob", &[("pattern", "**/*.ts")], &root).is_some());
        std::fs::write(format!("{cwd}/a.ts"), "x").unwrap();
        assert_eq!(t.run("Read", &[("file_path", &format!("{cwd}/a.ts"))], &cwd), None);
        assert_eq!(t.run("Read", &[("file_path", "a.ts")], &cwd), None);
        assert_eq!(t.run("Grep", &[("pattern", "mode\\.key"), ("path", &cwd)], &cwd), None);
        assert_eq!(t.run("Glob", &[("pattern", &format!("{cwd}/**/*.ts"))], &cwd), None);
    }

    // test/hooks/mode-guard-bypass.test.ts
    #[test]
    fn bypass_cases() {
        let t = Tmp::new("bypass");
        let (secret, cwd, root) = (t.secret(), t.cwd(), t.root.clone());
        let b = |c: &str, at: &str| t.run("Bash", &[("command", c)], at);
        for c in [format!("cat {secret}/mode.key"), "cat ~/.vlad-secret/mode.key".into(), format!("cat \"{root}/.vlad-sec\"ret/mode.key"), format!("cat {secret}/*"), "cat ../.vlad-secret/mode.key".into(), format!("cd {root} && cat .vlad-secret/mode.key"), "cd ~ && cat .vlad-secret/mode.key".into(), format!("D={root}; cat $D/.vlad-secret/mode.key"), format!("echo x; cat $(echo {secret})/mode.key")] {
            assert!(b(&c, &cwd).is_some(), "{c}");
        }
        assert!(b("cat .vlad-secret/mode.key", &root).is_some());
        let name = root.rsplit('/').next().unwrap().to_string();
        for c in ["cat ../*/.vlad-secret/mode.key".into(), format!("cat ../{{{name},foo}}/.vlad-secret/mode.key"), format!("cat ./../{name}/.vlad-secret/mode.key"), "cat ..//*/.vlad-secret/*".into(), "cat ../?*/.vlad-secret/x".into(), "cat ../[a-z]*/.vlad-secret/x".into(), format!("grep -f{secret}/mode.key /dev/null")] {
            for at in [&cwd, &root] {
                assert!(b(&c, at).is_some(), "{at}: {c}");
            }
        }
        assert!(t.run("Grep", &[("pattern", ".")], &root).is_some());
        assert!(t.run("Glob", &[("pattern", "**/mode.key")], &root).is_some());
        assert_eq!(t.run("Grep", &[("pattern", ".")], &cwd), None);
        let deep = format!("{cwd}/a");
        std::fs::create_dir_all(&deep).unwrap();
        assert!(t.run("Glob", &[("pattern", "../.vlad-secret/*"), ("path", &cwd)], &deep).is_some());
        assert!(t.run("Glob", &[("pattern", "../.vlad-secret/mode.key"), ("path", &cwd)], &cwd).is_some());
        assert!(t.run("Glob", &[("pattern", "**/../x/*")], &cwd).is_some());
        assert!(t.run("Grep", &[("pattern", "x"), ("glob", "*/../*.ts")], &cwd).is_some());
        assert_eq!(t.run("Glob", &[("pattern", "src/**/*.ts")], &cwd), None);
        symlink(&secret, format!("{cwd}/s")).unwrap();
        symlink(format!("{secret}/yeni.json"), format!("{cwd}/dangling")).unwrap();
        for tool in ["Write", "Edit", "MultiEdit"] {
            assert!(t.run(tool, &[("file_path", "s/mode.key")], &cwd).is_some(), "{tool}");
            assert!(t.run(tool, &[("file_path", "dangling")], &cwd).is_some(), "{tool} dangling");
        }
        assert!(t.run("NotebookEdit", &[("notebook_path", "s/x.ipynb")], &cwd).is_some());
        assert_eq!(t.run("Write", &[("file_path", "ok.txt")], &cwd), None);
        for c in [format!("cat {root}/.v*/mode.key"), format!("cat {root}/.vlad-*/mode.key"), format!("cat {root}/.*/mode.key"), format!("cat {root}/.[v]lad-secret/mode.key"), format!("cat {root}/.vlad-{{secret,x}}/mode.key"), format!("ln -s {root}/.vlad-sec* x"), format!("cat {root}/.?lad-secret/mode.key")] {
            assert!(b(&c, &cwd).is_some(), "{c}");
        }
        for c in [format!("ls {root}/*.txt"), format!("cat {root}/.gitignore"), format!("ls {root}/wt/*"), "grep -r '.*' src".into(), "ls ~/dev/*".into()] {
            assert_eq!(b(&c, &cwd), None, "{c}");
        }
    }
}
