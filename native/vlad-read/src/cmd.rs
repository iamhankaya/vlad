//! Komutlar — SÖZLEŞME (T20261128-20). Her komut stdout metnini BELLEKTE kurar (`String`, sonda `\n`), ya da defer
//! eder. Çıkış kodu her başarılı yolda 0'dır (TS hata yolları — `--limit 0` vb. — argv aşamasında defer edilir).
//! Alan/anahtar sıraları `native/vlad-read/contract.json` `output` bölümüyle aynıdır; vitest sözleşme testi TS çıktısını
//! bu listelere karşı sabitler (`test/vlad-read/contract.test.ts`).

use crate::cli::{Invocation, TaskListArgs};
use crate::defer::Defer;
use crate::env::Env;
use crate::json::Value;
use crate::paths::{ConfigView, KbPaths};

/// Tek çağrının bağlamı (main kurar).
#[derive(Debug, Clone)]
pub struct Ctx {
    pub env: Env,
    pub cfg: ConfigView,
    pub kb: KbPaths,
    /// `Env::now_ms()` — çağrı başında bir kez alınır (TS `new Date()` handler başında bir kez).
    pub now_ms: i64,
}

/// `task list --json` varsayılan alanları (TS `src/cli/groups/task-list.ts` SHORT_FIELDS ile aynı, aynı sıra).
pub const TASK_LIST_FIELDS: [&str; 18] = [
    "id",
    "project",
    "title",
    "kind",
    "state",
    "autonomy",
    "branch",
    "worktree",
    "session_id",
    "created",
    "updated",
    "error",
    "role",
    "parent",
    "depends_on",
    "phase",
    "machine",
    "effective_model",
];

/// `task idle --json` görev nesnesi anahtarları (TS `IdleTask`, `src/tasks/liveness.ts`).
pub const TASK_IDLE_FIELDS: [&str; 7] = [
    "id",
    "state",
    "project",
    "title",
    "idle_minutes",
    "branch",
    "last_log",
];

/// `status --json --no-mark` üst düzey anahtarları, sırayla; `?` ile bitenler yalnız koşul sağlanınca yazılır.
pub const STATUS_KEYS: [&str; 15] = [
    "counts",
    "active",
    "failed",
    "newlyStalled",
    "inbox",
    "undigested",
    "oldestUndigested?",
    "openSevereFindings",
    "mode",
    "pendingDigest",
    "staleSummaries",
    "kbDirty?",
    "kbLint",
    "diskWarning?",
    "emulatorWarning?",
];

/// `counts` anahtarları (TS ALL_STATES sırası).
pub const STATE_ORDER: [&str; 8] = [
    "queued",
    "running",
    "blocked",
    "stalled",
    "awaiting_approval",
    "done",
    "failed",
    "cancelled",
];

/// `active` durumları (TS ACTIVE).
pub const ACTIVE_STATES: [&str; 4] = ["running", "blocked", "stalled", "awaiting_approval"];

pub fn run(inv: &Invocation, ctx: &Ctx) -> Result<String, Defer> {
    match inv {
        Invocation::TaskList(a) => task_list(a, ctx),
        Invocation::TaskIdle { minutes } => task_idle(*minutes, ctx),
        Invocation::Status => status(ctx),
    }
}

/// `{"tasks":[…],"warnings":[]}` — satır: `TASK_LIST_FIELDS` sırasıyla, `f in full` (frontmatter'da olmayan alan
/// atlanır; `effective_model` her zaman var). `--undigested` → state=["done"] + `digested` boş/yok olanlar.
/// `--limit n` → filtrelenmiş listenin son n'i.
pub fn task_list(_a: &TaskListArgs, _ctx: &Ctx) -> Result<String, Defer> {
    Err(Defer::NotImplemented("task list"))
}

/// `{"minutes":N,"tasks":[…]}` — running/blocked, `kind != pipeline`; `idle = floor((now - Date.parse(updated)) / 60000)`;
/// `idle >= minutes`; `last_log` = `## İlerleme` bölümünün boş olmayan son satırı ?? null; `branch ?? null`;
/// kararlı azalan `idle_minutes` sırası (eşitlerde dosya adı sırası korunur — JS `sort` kararlıdır).
pub fn task_idle(_minutes: u64, _ctx: &Ctx) -> Result<String, Defer> {
    Err(Defer::NotImplemented("task idle"))
}

/// `status --json --no-mark` — anahtarlar `STATUS_KEYS`. Alan kaynakları ve defer kuralı (`status_*` fonksiyonları):
/// - counts/active/failed/undigested/oldestUndigested: tek görev listesi (`launch.ts` summaryReads). active öğesi =
///   withModel: `{...data, role_model, effective_model, integration_worktrees?}`; failed = `state==failed` ya da
///   `queued && error` (yalnız data). oldestUndigested = digest edilmemiş done'ların en küçük `updated`'ının ilk 10
///   karakteri (dizgi sıralaması), yoksa anahtar yok.
/// - newlyStalled: `--no-mark` → her zaman `[]`.
/// - inbox: `status_inbox` (`countInbox`: geçerli inbox kayıtları).
/// - openSevereFindings: `status_open_severe` (open+deferred × kritik+yüksek; bulgu şeması).
/// - mode: `status_mode` (`modeLine`): imzalı gece penceresi varsa → `Defer::Mode` (HMAC ilk aşamada taşınmaz).
/// - pendingDigest: `status_pending_digest` (`countPending`, okunamazsa 0).
/// - staleSummaries: `status_stale_summaries` (`staleSummaries` → projectStatus().summary; okunamazsa []).
/// - kbDirty: yalnız worker'da; worker zaten `Defer::Forward` → ikilide hiç yazılmaz.
/// - kbLint: `status_kb_lint` (`readLintCache`; yok/bozuk → `{"count":0,"byCode":{},"at":null}` — `head` YOK).
/// - diskWarning: `status_disk` — boş alan ≥ eşik → anahtar yok; eşik altı ya da ölçüm belirsiz → `Defer::Disk`.
/// - emulatorWarning: `status_emulator` — emülatör adayı süreç yok → anahtar yok; aday varsa/ps okunamazsa → `Defer::Emulator`.
pub fn status(_ctx: &Ctx) -> Result<String, Defer> {
    Err(Defer::NotImplemented("status"))
}

pub fn status_inbox(_ctx: &Ctx) -> Result<i64, Defer> {
    Err(Defer::NotImplemented("status inbox"))
}

pub fn status_open_severe(_ctx: &Ctx) -> Result<i64, Defer> {
    Err(Defer::NotImplemented("status openSevereFindings"))
}

/// `Value::Null` ya da `Value::Str(satır)`.
pub fn status_mode(_ctx: &Ctx) -> Result<Value, Defer> {
    Err(Defer::NotImplemented("status mode"))
}

pub fn status_pending_digest(_ctx: &Ctx) -> Result<i64, Defer> {
    Err(Defer::NotImplemented("status pendingDigest"))
}

/// `[{"slug","state","newer"}…]`
pub fn status_stale_summaries(_ctx: &Ctx) -> Result<Value, Defer> {
    Err(Defer::NotImplemented("status staleSummaries"))
}

/// `{"count","byCode","at"[,"head"]}`
pub fn status_kb_lint(_ctx: &Ctx) -> Result<Value, Defer> {
    Err(Defer::NotImplemented("status kbLint"))
}

/// `Ok(None)` = anahtar yazılmaz.
pub fn status_disk(_ctx: &Ctx) -> Result<Option<Value>, Defer> {
    Err(Defer::NotImplemented("status diskWarning"))
}

/// `Ok(None)` = anahtar yazılmaz.
pub fn status_emulator(_ctx: &Ctx, _active_ids: &[String]) -> Result<Option<Value>, Defer> {
    Err(Defer::NotImplemented("status emulatorWarning"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// contract.json'daki `"<anahtar>": [ ... ]` dizisini sırasıyla döndürür (sözleşme dosyası tek satırlık dizilerle yazılır).
    fn contract_list(key: &str) -> Vec<String> {
        let c = include_str!("../contract.json");
        let start = c
            .find(&format!("\"{key}\": ["))
            .unwrap_or_else(|| panic!("contract.json'da yok: {key}"));
        let rest = &c[start + key.len() + 5..];
        let body = &rest[..rest.find(']').expect("dizi kapanmıyor")];
        body.split(',')
            .map(|s| s.trim().trim_matches('"').to_string())
            .filter(|s| !s.is_empty())
            .collect()
    }

    #[test]
    fn output_constants_match_contract_json() {
        assert_eq!(contract_list("taskListFields"), TASK_LIST_FIELDS);
        assert_eq!(contract_list("taskIdleFields"), TASK_IDLE_FIELDS);
        assert_eq!(contract_list("statusKeys"), STATUS_KEYS);
        assert_eq!(contract_list("statusCounts"), STATE_ORDER);
        let mut codes = contract_list("codes");
        codes.sort();
        let mut ours = crate::defer::Defer::CODES.map(String::from).to_vec();
        ours.sort();
        assert_eq!(codes, ours);
    }
}
