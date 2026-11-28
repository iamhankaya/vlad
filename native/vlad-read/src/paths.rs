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
use crate::json::Obj;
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

pub fn vlad_home(_env: &Env) -> Result<PathBuf, Defer> {
    Err(Defer::NotImplemented("paths::vlad_home"))
}

/// (dizin, explicit)
pub fn resolve_kb_dir(
    _home: &Path,
    _env: &Env,
    _cfg: &ConfigView,
) -> Result<(PathBuf, bool), Defer> {
    Err(Defer::NotImplemented("paths::resolve_kb_dir"))
}

pub fn kb_paths(_home: &Path, _env: &Env, _cfg: &ConfigView) -> Result<KbPaths, Defer> {
    Err(Defer::NotImplemented("paths::kb_paths"))
}

pub fn read_config_layers(_home: &Path) -> Result<ConfigView, Defer> {
    Err(Defer::NotImplemented("paths::read_config_layers"))
}

/// `src/agent/forward.ts` workerState eşi. `env.vlad_machine` UTF-8 değilse `Unknown` (TS kayıplı kimlikle eşleşemez).
pub fn worker_state(_home: &Path, _env: &Env, _cfg: &ConfigView) -> Result<WorkerKind, Defer> {
    Err(Defer::NotImplemented("paths::worker_state"))
}
