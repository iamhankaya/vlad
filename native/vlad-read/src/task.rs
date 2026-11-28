//! Görev kayıtları — SÖZLEŞME (T20261128-20). TS kaynakları:
//! - `list_tasks`: `src/tasks/store.ts` listTasksWithWarnings — `listMdFiles(tasks)` sırası, her dosya parseDoc +
//!   validate("task"); filtre okuma+doğrulamadan SONRA (`state` içerme, `project ===`, `parent ===`).
//!   Rust: herhangi bir dosyada okuma/ayrıştırma/şema hatası → `Defer` (TS o dosyayı `warnings`'e yazar; ileti metnini
//!   TS üretir). Dolayısıyla ikilinin ürettiği çıktıda `warnings` her zaman `[]`'dir. Filtre dışı kalan dosya da
//!   doğrulanır (TS gibi: hatalı dosya filtreden bağımsız uyarı üretir).
//! - `model_info`: `modelInfo` — `role` doluysa `<home>/roles/<role>.md` frontmatter `model`; rol okunamazsa/yoksa
//!   role_model null; `effective_model = task.model ?? role_model ?? null`. TS `getRole` doğrulaması (rol şeması)
//!   Rust'ta birebir değilse `Defer::Role`. Aynı çağrıda rol dosyası bir kez okunur (önbellek).
//! - `integration_worktrees`: `src/tasks/launch.ts` integrationWorktrees + kit `integrationInfo` — yalnız
//!   `kind: pipeline`; çatının ve fazlarının projeleri (ilk görülme sırası), kartı olmayan proje atlanır, `projectPath`
//!   ve `worktreePath(cfg, repo, id, platform)`; aynı worktree bir kez. Hata → alan YOK (kit `catch { return {} }`).
//!   Rust: `projectPath`/`worktreePath` kurallarından emin olunamazsa `Defer::Config`.

use crate::defer::Defer;
use crate::json::{Obj, Value};
use crate::paths::{ConfigView, KbPaths};
use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Task {
    /// Frontmatter, YAML anahtar sırasıyla (JS `{...t.data}` sırası).
    pub data: Obj,
    pub body: String,
    pub file: PathBuf,
}

impl Task {
    pub fn str_field(&self, k: &str) -> Option<&str> {
        match self.data.get(k) {
            Some(Value::Str(s)) => Some(s),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TaskFilter {
    pub state: Option<Vec<String>>,
    pub project: Option<String>,
    pub parent: Option<String>,
}

/// Rol dosyası önbelleği (tek çağrı ömrü).
#[derive(Debug, Default)]
pub struct RoleCache {
    pub models: Vec<(String, Option<String>)>,
}

/// Filtreye uyan görevler (dosya adı sırası). Tüm kb doğrulanır; bir dosya bile hatalıysa defer.
pub fn list_tasks(_kb: &KbPaths, _f: &TaskFilter) -> Result<Vec<Task>, Defer> {
    Err(Defer::NotImplemented("task::list_tasks"))
}

/// (role_model, effective_model) — ikisi de `Value::Str` ya da `Value::Null`.
pub fn model_info(
    _kb: &KbPaths,
    _cache: &mut RoleCache,
    _t: &Task,
) -> Result<(Value, Value), Defer> {
    Err(Defer::NotImplemented("task::model_info"))
}

/// Pipeline görevi için `integration_worktrees` değeri; `Ok(None)` = alan yazılmaz (pipeline değil ya da TS catch yolu).
/// Her öğe `{"project","repo","branch","worktree"}` sırasıyla.
pub fn integration_worktrees(
    _kb: &KbPaths,
    _cfg: &ConfigView,
    _t: &Task,
    _all: &[Task],
) -> Result<Option<Value>, Defer> {
    Err(Defer::NotImplemented("task::integration_worktrees"))
}
