//! Yol ve config çözümü — SÖZLEŞME (T20261128-20). TS kaynakları birebir:
//! - `vlad_home`: `src/kb/home.ts` getVladHome — `VLAD_HOME` ?? ikili konumu `<home>/dist/bin/vlad-read` → `<home>`.
//! - `resolve_kb_dir`: `resolveKbDir` — `VLAD_KB_DIR` (home'a göre `path.resolve`) ?? config katmanlarının `kbDir`
//!   (mutlak ya da home'a göre) ?? `<home>/kb` (explicit=false). Açık dizin yoksa `Defer::Kb` (TS `kbPaths` hata verir).
//! - `read_config_layers`: `src/kb/config-layer.ts` — `vlad.config.json` + `vlad.config.local.json` birleşimi; ikili
//!   birleştirme kuralını birebir taşır, emin olunamayan durumda (`__proto__`, null ile silme, bozuk JSON) `Defer::Config`.
//! - `worker_state`: `src/agent/forward.ts` workerState — `VLAD_FORWARDED` → Off; `machines` anahtarı yok → Off;
//!   kimlik `VLAD_MACHINE` ?? `<home>/vlad.local.json` `self`; kimlik machines'te yoksa/okunamazsa Unknown;
//!   kimlik == brain → Brain, değilse Worker. Worker ve Unknown'da üç komut da `Defer::Forward` (task list/idle TS'te
//!   forwardIfWorker'a, status worker'da kbDirty/işaretleme kuralına gider; eşlik orada TS'e bırakılır).
//!
//! Bilinen sınır (sözleşme, raporda açık nokta): Rust config ŞEMA doğrulaması yapmaz (`loadConfig` ajv). Şemaya
//! uymayan config TS'te hata verirken ikili cevap verebilir. Eşlik testleri geçerli config ile koşar.

use crate::defer::Defer;
use crate::env::Env;
use crate::json::{Obj, Value};
use std::path::{Path, PathBuf};

/// `kbPaths()` alt kümesi (yalnız okunan dizinler).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KbPaths {
    pub home: PathBuf,
    pub kb: PathBuf,
    pub tasks: PathBuf,
    pub projects: PathBuf,
    pub findings: PathBuf,
    pub inbox: PathBuf,
    pub logs: PathBuf,
    pub journal: PathBuf,
    pub decisions: PathBuf,
    /// `<home>/roles` (modelInfo)
    pub roles: PathBuf,
    /// `<home>/schemas` (şema sha sabitlemesi; ikili şemayı çalışma anında okumaz)
    pub schemas: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WorkerKind {
    Off,
    Brain,
    Worker,
    Unknown,
}

/// Komutların okuduğu config alanları (yalnız bunlar; geri kalanı yok sayılır).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ConfigView {
    /// Birleşik katmanların ham hali (alan eklemek için tek kaynak)
    pub raw: Obj,
}

impl ConfigView {
    pub fn get(&self, k: &str) -> Option<&Value> {
        self.raw.get(k)
    }
    /// `{...defaultConfig(), ...user}.worktreeDir`
    pub fn worktree_dir(&self) -> Option<&str> {
        match self.get("worktreeDir") {
            None => Some("{repo}-wt"),
            Some(Value::Str(s)) => Some(s),
            Some(_) => None,
        }
    }
    pub fn brain(&self) -> Option<&str> {
        self.raw.str("brain").filter(|b| !b.is_empty())
    }
    /// `machineDef(cfg, cfg.brain)?.roots ?? []` — biçim beklenmedikse None (çağıran defer eder).
    pub fn brain_roots(&self) -> Option<Vec<String>> {
        let Some(brain) = self.brain() else {
            return Some(Vec::new());
        };
        let Some(Value::Arr(ms)) = self.get("machines") else {
            return Some(Vec::new());
        };
        let m = ms.iter().find_map(|m| match m {
            Value::Obj(o) if o.str("name") == Some(brain) => Some(o),
            _ => None,
        });
        match m.and_then(|o| o.get("roots")) {
            None => Some(Vec::new()),
            Some(Value::Arr(rs)) => rs
                .iter()
                .map(|r| match r {
                    Value::Str(s) => Some(s.clone()),
                    _ => None,
                })
                .collect(),
            Some(_) => None,
        }
    }
}

fn os_to_string(v: &std::ffi::OsStr, what: &str) -> Result<String, Defer> {
    v.to_str()
        .map(str::to_string)
        .ok_or_else(|| Defer::Config(format!("{what} UTF-8 değil")))
}

pub fn vlad_home(env: &Env) -> Result<PathBuf, Defer> {
    if let Some(h) = &env.vlad_home {
        // TS path.resolve sözcüksel: `<link>/../H` fiziksel değil sözcüksel çözülür (F-vlad-421)
        return Ok(js_resolve(
            Path::new("."),
            Path::new(&os_to_string(h, "VLAD_HOME")?),
        ));
    }
    let home = env
        .exe
        .as_deref()
        .and_then(|e| e.parent()?.parent()?.parent())
        .ok_or_else(|| Defer::Config("ikili konumundan kök bulunamadı".into()))?;
    if !home.join("dist").join("cli.js").is_file() {
        return Err(Defer::Config(format!(
            "{}: dist/cli.js yok",
            home.display()
        )));
    }
    Ok(home.to_path_buf())
}

/// node `path.resolve(base, p)`: mutlak sonuç, `.`/`..`/çift ayırıcı/sondaki ayırıcı normalize.
pub fn js_resolve(base: &Path, p: &Path) -> PathBuf {
    let joined = if p.is_absolute() {
        p.to_path_buf()
    } else if base.is_absolute() {
        base.join(p)
    } else {
        std::env::current_dir()
            .unwrap_or_default()
            .join(base)
            .join(p)
    };
    let mut out = PathBuf::new();
    for c in joined.components() {
        match c {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                if out.parent().is_some() {
                    out.pop();
                }
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// (dizin, explicit)
pub fn resolve_kb_dir(home: &Path, env: &Env, cfg: &ConfigView) -> Result<(PathBuf, bool), Defer> {
    if let Some(d) = &env.vlad_kb_dir {
        return Ok((
            js_resolve(home, Path::new(&os_to_string(d, "VLAD_KB_DIR")?)),
            true,
        ));
    }
    if let Some(k) = cfg.raw.str("kbDir").filter(|k| !k.is_empty()) {
        let p = Path::new(k);
        return Ok((
            js_resolve(home, p), // mutlak da sözcüksel normalize (F-vlad-421)
            true,
        ));
    }
    Ok((home.join("kb"), false))
}

pub fn kb_paths(home: &Path, env: &Env, cfg: &ConfigView) -> Result<KbPaths, Defer> {
    let (kb, explicit) = resolve_kb_dir(home, env, cfg)?;
    if explicit && !crate::kb::exists(&kb) {
        return Err(Defer::Kb(format!("kb deposu bulunamadı: {}", kb.display())));
    }
    Ok(KbPaths {
        home: home.to_path_buf(),
        tasks: kb.join("tasks"),
        projects: kb.join("projects"),
        findings: kb.join("findings"),
        inbox: kb.join("inbox"),
        logs: kb.join("logs"),
        journal: kb.join("journal"),
        decisions: kb.join("decisions"),
        roles: home.join("roles"),
        schemas: home.join("schemas"),
        kb,
    })
}

/// `readObject`: yok → {}; okunamaz/bozuk/nesne değil → TS hata verir (loadConfig) → defer.
fn read_object(file: &Path) -> Result<Obj, Defer> {
    if !crate::kb::exists(file) {
        return Ok(Obj::new());
    }
    let text =
        std::fs::read(file).map_err(|e| Defer::Config(format!("{}: {e}", file.display())))?;
    let text = String::from_utf8(text)
        .map_err(|_| Defer::Config(format!("{}: UTF-8 değil", file.display())))?;
    match crate::json::parse(&text) {
        Ok(Value::Obj(o)) => Ok(o),
        Ok(_) => Err(Defer::Config(format!("{}: nesne olmalı", file.display()))),
        Err(e) => Err(Defer::Config(format!("{}: {e:?}", file.display()))),
    }
}

pub fn read_config_layers(home: &Path) -> Result<ConfigView, Defer> {
    let mut raw = read_object(&home.join("vlad.config.json"))?;
    for (k, v) in read_object(&home.join("vlad.config.local.json"))?.0 {
        if v == Value::Null {
            raw.remove(&k);
        } else {
            raw.set(&k, v);
        }
    }
    Ok(ConfigView { raw })
}

/// `autoCompactTokens(v)` aralık denetimi (`^(\d+(?:\.\d+)?)([kKmM]?)$`, 100000–1000000).
fn auto_compact_ok(v: &str) -> bool {
    let (num, mult) = match v.char_indices().last() {
        Some((i, 'k' | 'K')) => (&v[..i], 1e3),
        Some((i, 'm' | 'M')) => (&v[..i], 1e6),
        _ => (v, 1.0),
    };
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    let shape = match num.split_once('.') {
        Some((a, b)) => digits(a) && digits(b),
        None => digits(num),
    };
    let n = num.parse::<f64>().map(|x| x * mult);
    shape && n.is_ok_and(|n| (100_000.0..=1_000_000.0).contains(&n))
}

/// `checkWorktreeDir`: `{repo}` yalnız başta ve en çok bir kez.
fn worktree_dir_ok(d: &str) -> bool {
    d.find("{repo}").is_none_or(|i| i == 0) && d.matches("{repo}").count() <= 1
}

/// `loadConfig` + `checkMachines` (şema dışı denetimler); false → TS `unknown`.
fn machines_config_ok(cfg: &ConfigView) -> Option<Vec<String>> {
    let Some(Value::Arr(ms)) = cfg.get("machines") else {
        return None;
    };
    match cfg.get("workerAutoCompact") {
        None => {}
        Some(Value::Str(s)) if auto_compact_ok(s) => {}
        Some(_) => return None,
    }
    if !worktree_dir_ok(cfg.worktree_dir()?) {
        return None;
    }
    let mut names = Vec::new();
    let mut agents = Vec::new();
    for m in ms {
        let Value::Obj(o) = m else { return None };
        let name = o.str("name")?;
        let Some(Value::Obj(agent)) = o.get("agent") else {
            return None;
        };
        match o.get("worktreeDir") {
            None => {}
            Some(Value::Str(d)) if worktree_dir_ok(d) => {}
            Some(_) => return None,
        }
        names.push(name.to_string());
        agents.push(agent);
    }
    let consoles: Vec<String> = match cfg.get("consoles") {
        None => Vec::new(),
        Some(Value::Arr(cs)) => cs
            .iter()
            .map(|c| match c {
                Value::Obj(o) => o.str("name").map(str::to_string),
                _ => None,
            })
            .collect::<Option<_>>()?,
        Some(_) => return None,
    };
    let dup = |v: &[String]| v.iter().enumerate().any(|(i, n)| v[..i].contains(n));
    let brain = cfg.brain()?;
    if names.iter().chain(&consoles).any(|n| n == "self")
        || dup(&names)
        || !names.iter().any(|n| n == brain)
    {
        return None;
    }
    if consoles.iter().any(|c| names.contains(c)) || dup(&consoles) {
        return None;
    }
    let no_host = names
        .iter()
        .zip(&agents)
        .any(|(n, a)| n != brain && !a.str("host").is_some_and(|h| !h.is_empty()));
    (!no_host).then_some(names)
}

/// `loadConfig()` denetimleri: `{...defaultConfig(), ...katmanlar}` şeması + workerAutoCompact aralığı + worktreeDir +
/// checkMachines. TS bunlarda hata verir; ikili aynı girdide `Defer::Config` (geçersiz config'i TS raporlar).
pub fn check_config(home: &Path, cfg: &ConfigView) -> Result<(), Defer> {
    crate::schema::check_pin(&home.join("schemas"), "config")?;
    let bad = |m: &str| Err(Defer::Config(m.to_string()));
    let Ok(Value::Obj(mut merged)) = crate::json::parse(DEFAULT_CONFIG) else {
        return bad("varsayılan config");
    };
    for (k, v) in &cfg.raw.0 {
        merged.set(k, v.clone());
    }
    if crate::schema::validate_config(&merged).is_err() {
        return bad("config şemaya uymuyor");
    }
    if let Some(Value::Str(s)) = merged.get("workerAutoCompact") {
        if !s.is_empty() && !auto_compact_ok(s) {
            return bad("workerAutoCompact aralık dışı");
        }
    }
    let view = ConfigView { raw: merged };
    if !view.worktree_dir().is_some_and(worktree_dir_ok) {
        return bad("worktreeDir");
    }
    let ok = match view.get("machines") {
        None => {
            view.brain().is_none()
                && !matches!(view.get("consoles"), Some(Value::Arr(a)) if !a.is_empty())
        }
        Some(_) => machines_config_ok(&view).is_some(),
    };
    if ok {
        Ok(())
    } else {
        bad("machines/brain/consoles")
    }
}

/// `src/kb/config.ts` defaultConfig()
const DEFAULT_CONFIG: &str = r#"{"roots":["C:\\dev"],"ignore":["*-wt","node_modules","vlad"],"defaultAutonomy":"commit","staleAfterHours":6,"launcher":"auto","worktreeDir":"{repo}-wt","projects":{}}"#;

/// `selfName()`: `VLAD_MACHINE || readLocal().self`; belirsiz → None.
fn self_name(home: &Path, env: &Env) -> Option<String> {
    if let Some(m) = &env.vlad_machine {
        return m.to_str().map(str::to_string);
    }
    let file = match &env.vlad_local_file {
        Some(f) => PathBuf::from(f),
        None => home.join("vlad.local.json"),
    };
    let text = String::from_utf8(std::fs::read(file).ok()?).ok()?;
    let Ok(Value::Obj(o)) = crate::json::parse(&text) else {
        return None;
    };
    o.str("self").filter(|s| !s.is_empty()).map(str::to_string)
}

/// `src/agent/forward.ts` workerState eşi. `env.vlad_machine` UTF-8 değilse `Unknown` (TS kayıplı kimlikle eşleşemez).
pub fn worker_state(home: &Path, env: &Env, cfg: &ConfigView) -> Result<WorkerKind, Defer> {
    if env.vlad_forwarded || !cfg.raw.has("machines") {
        return Ok(WorkerKind::Off);
    }
    let Some(names) = machines_config_ok(cfg) else {
        return Ok(WorkerKind::Unknown);
    };
    let Some(me) = self_name(home, env) else {
        return Ok(WorkerKind::Unknown);
    };
    if !names.contains(&me) {
        return Ok(WorkerKind::Unknown);
    }
    Ok(if cfg.brain() == Some(me.as_str()) {
        WorkerKind::Brain
    } else {
        WorkerKind::Worker
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kb::testutil::TempDir;

    fn cfg(json: &str) -> ConfigView {
        let crate::json::Value::Obj(raw) = crate::json::parse(json).unwrap() else {
            panic!()
        };
        ConfigView { raw }
    }

    #[test]
    fn config_layers_merge_shallow_and_null_deletes() {
        let t = TempDir::new("cfg");
        assert_eq!(read_config_layers(t.path()).unwrap(), ConfigView::default());
        t.write("vlad.config.json", r#"{"a":1,"b":{"x":1},"c":3}"#);
        t.write("vlad.config.local.json", r#"{"b":{"y":2},"c":null,"d":4}"#);
        assert_eq!(
            read_config_layers(t.path()).unwrap(),
            cfg(r#"{"a":1,"b":{"y":2},"d":4}"#)
        );
        t.write("vlad.config.local.json", "[]");
        assert_eq!(read_config_layers(t.path()).unwrap_err().code(), "config");
        t.write("vlad.config.local.json", "{bozuk");
        assert_eq!(read_config_layers(t.path()).unwrap_err().code(), "config");
    }

    #[test]
    fn kb_dir_resolution_order() {
        let t = TempDir::new("kbdir");
        let home = t.path();
        let none = Env::default();
        assert_eq!(
            resolve_kb_dir(home, &none, &ConfigView::default()).unwrap(),
            (home.join("kb"), false)
        );
        assert_eq!(
            resolve_kb_dir(home, &none, &cfg(r#"{"kbDir":"../x/./y/"}"#))
                .unwrap()
                .0,
            home.parent().unwrap().join("x/y")
        );
        assert_eq!(
            resolve_kb_dir(home, &none, &cfg(r#"{"kbDir":"/abs/k"}"#)).unwrap(),
            (PathBuf::from("/abs/k"), true)
        );
        assert!(
            !resolve_kb_dir(home, &none, &cfg(r#"{"kbDir":""}"#))
                .unwrap()
                .1
        );
        assert!(
            !resolve_kb_dir(home, &none, &cfg(r#"{"kbDir":5}"#))
                .unwrap()
                .1
        );
        let e = Env::from_pairs(&[("VLAD_KB_DIR", "rel/kb")]);
        assert_eq!(
            resolve_kb_dir(home, &e, &cfg(r#"{"kbDir":"/abs/k"}"#)).unwrap(),
            (home.join("rel/kb"), true)
        );
        // açık ve yok → kb defer; varsayılan yok → hata değil
        assert_eq!(
            kb_paths(home, &e, &ConfigView::default())
                .unwrap_err()
                .code(),
            "kb"
        );
        let p = kb_paths(home, &none, &ConfigView::default()).unwrap();
        assert_eq!(
            (p.tasks, p.roles),
            (home.join("kb/tasks"), home.join("roles"))
        );
    }

    #[test]
    fn home_from_env_or_binary_location() {
        let t = TempDir::new("home");
        assert_eq!(
            vlad_home(&Env::from_pairs(&[("VLAD_HOME", "/h")])).unwrap(),
            PathBuf::from("/h")
        );
        let e = Env {
            exe: Some(t.path().join("dist/bin/vlad-read")),
            ..Env::default()
        };
        assert_eq!(vlad_home(&e).unwrap_err().code(), "config"); // dist/cli.js yok
        t.write("dist/cli.js", "");
        assert_eq!(vlad_home(&e).unwrap(), t.path());
    }

    const MACHINES: &str = r#"{"brain":"mac","workerAutoCompact":"300k","machines":[{"name":"mac","agent":{"host":"h","port":1}},{"name":"win","agent":{"host":"w","port":1}}]}"#;

    #[test]
    fn check_config_like_load_config() {
        let t = TempDir::new("cc");
        let real = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../schemas/config.schema.json");
        let schemas = t.path().join("schemas");
        std::fs::create_dir_all(&schemas).unwrap();
        let c = |j: &str| check_config(t.path(), &cfg(j)).map_err(|e| e.code());
        assert_eq!(c("{}"), Err("schema")); // şema dosyası yok
        std::fs::copy(real, schemas.join("config.schema.json")).unwrap();
        for ok in [
            "{}",
            r#"{"minFreeDiskGb":1,"worktreeDir":"/wt","workerAutoCompact":""}"#,
            r#"{"workerAutoCompact":"0.1M"}"#,
            r#"{"brain":"mac","machines":[{"name":"mac","os":"darwin","agent":{"port":7777}}]}"#,
        ] {
            assert_eq!(c(ok), Ok(()), "{ok}");
        }
        for bad in [
            r#"{"minFreeDiskGb":0}"#,
            r#"{"roots":null}"#,
            r#"{"x":1}"#,
            r#"{"workerAutoCompact":"50k"}"#,
            r#"{"worktreeDir":"/x/{repo}-wt"}"#,
            r#"{"brain":"mac"}"#,
            r#"{"consoles":[{"name":"tel"}]}"#,
            r#"{"brain":"w","machines":[{"name":"mac","os":"darwin","agent":{"port":7777}}]}"#,
            r#"{"brain":"mac","machines":[{"name":"mac","os":"darwin","agent":{"port":7777},"worktreeDir":"a{repo}"}]}"#,
        ] {
            assert_eq!(c(bad), Err("config"), "{bad}");
        }
    }

    #[test]
    fn worker_state_like_ts() {
        let t = TempDir::new("ws");
        let home = t.path();
        let m = |pairs: &[(&str, &str)], c: &str| {
            worker_state(home, &Env::from_pairs(pairs), &cfg(c)).unwrap()
        };
        assert_eq!(m(&[], "{}"), WorkerKind::Off);
        assert_eq!(m(&[("VLAD_FORWARDED", "1")], MACHINES), WorkerKind::Off);
        assert_eq!(m(&[("VLAD_MACHINE", "mac")], MACHINES), WorkerKind::Brain);
        assert_eq!(m(&[("VLAD_MACHINE", "win")], MACHINES), WorkerKind::Worker);
        assert_eq!(m(&[("VLAD_MACHINE", "x")], MACHINES), WorkerKind::Unknown);
        assert_eq!(m(&[], MACHINES), WorkerKind::Unknown); // kimlik yok
        t.write("vlad.local.json", r#"{"self":"mac","keys":{}}"#);
        assert_eq!(m(&[], MACHINES), WorkerKind::Brain);
        let lf = t.write("other.json", r#"{"self":"win"}"#);
        assert_eq!(
            m(&[("VLAD_LOCAL_FILE", lf.to_str().unwrap())], MACHINES),
            WorkerKind::Worker
        );
        t.write("vlad.local.json", r#"{"self":7}"#);
        assert_eq!(m(&[], MACHINES), WorkerKind::Unknown);
        // loadConfig denetimleri (checkMachines, worktreeDir, workerAutoCompact) → unknown
        let mac = &[("VLAD_MACHINE", "mac")];
        for bad in [
            r#"{"machines":[{"name":"mac","agent":{"host":"h"}}]}"#,
            r#"{"brain":"x","machines":[{"name":"mac","agent":{"host":"h"}}]}"#,
            r#"{"brain":"mac","machines":[{"name":"mac","agent":{}},{"name":"mac","agent":{"host":"h"}}]}"#,
            r#"{"brain":"mac","machines":[{"name":"mac","agent":{}},{"name":"w","agent":{}}]}"#,
            r#"{"brain":"mac","machines":[{"name":"mac","agent":{}}],"consoles":[{"name":"mac"}]}"#,
            r#"{"brain":"mac","machines":[{"name":"mac","agent":{}}],"consoles":[{"name":"self"}]}"#,
            r#"{"brain":"mac","machines":[{"name":"mac","agent":{}}],"workerAutoCompact":"50k"}"#,
            r#"{"brain":"mac","machines":[{"name":"mac","agent":{}}],"worktreeDir":"/x/{repo}-wt"}"#,
            r#"{"brain":"mac","machines":[{"name":"mac","agent":{},"worktreeDir":"{repo}{repo}"}]}"#,
            r#"{"brain":"mac","machines":"mac"}"#,
            r#"{"brain":"mac","machines":null}"#,
        ] {
            assert_eq!(m(mac, bad), WorkerKind::Unknown, "{bad}");
        }
        assert_eq!(
            m(
                mac,
                r#"{"brain":"mac","machines":[{"name":"mac","agent":{}}],"workerAutoCompact":"0.1M"}"#
            ),
            WorkerKind::Brain
        );
    }
}
