//! Komutlar — SÖZLEŞME (T20261128-20). Her komut stdout metnini BELLEKTE kurar (`String`, sonda `\n`), ya da defer
//! eder. Çıkış kodu her başarılı yolda 0'dır (TS hata yolları — `--limit 0` vb. — argv aşamasında defer edilir).
//! Alan/anahtar sıraları `native/vlad-read/contract.json` `output` bölümüyle aynıdır; vitest sözleşme testi TS çıktısını
//! bu listelere karşı sabitler (`test/vlad-read/contract.test.ts`).

use std::path::{Path, PathBuf};

use crate::cli::{Invocation, TaskListArgs};
use crate::defer::Defer;
use crate::env::{parse_iso_ms, Env};
use crate::json::{stringify, Obj, Value};
use crate::kb::{get_section, utf16_cmp};
use crate::paths::{ConfigView, KbPaths};
use crate::task::{
    integration_worktrees, list_tasks, load_all, model_info, read_doc, RoleCache, Task, TaskFilter,
};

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
#[cfg_attr(not(test), allow(dead_code))] // sözleşme sabiti: test contract.json'a karşı denetler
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
#[cfg_attr(not(test), allow(dead_code))] // sözleşme sabiti: test contract.json'a karşı denetler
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
pub fn task_list(a: &TaskListArgs, ctx: &Ctx) -> Result<String, Defer> {
    let filter = TaskFilter {
        state: if a.undigested {
            Some(vec!["done".into()])
        } else {
            a.state.clone()
        },
        project: a.project.clone(),
        parent: a.parent.clone(),
    };
    let mut tasks = list_tasks(&ctx.kb, &filter)?;
    if a.undigested {
        tasks.retain(|t| !truthy(t.data.get("digested")));
    }
    let shown = match a.limit {
        Some(n) if n < tasks.len() => &tasks[tasks.len() - n..],
        _ => &tasks[..],
    };
    let mut cache = RoleCache::default();
    let mut rows = Vec::with_capacity(shown.len());
    for t in shown {
        let mut full = t.data.clone();
        let (role, effective) = model_info(&ctx.kb, &mut cache, t)?;
        full.set("role_model", role);
        full.set("effective_model", effective);
        let mut row = Obj::new();
        for f in TASK_LIST_FIELDS {
            if let Some(v) = full.get(f) {
                row.set(f, v.clone());
            }
        }
        rows.push(Value::Obj(row));
    }
    let mut o = Obj::new();
    o.set("tasks", Value::Arr(rows));
    o.set("warnings", Value::Arr(Vec::new()));
    Ok(line(Value::Obj(o)))
}

/// JS doğruluk değeri (`!!v`); yok = false.
fn truthy(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) | Some(Value::Bool(false)) | Some(Value::Int(0)) => false,
        Some(Value::Str(s)) => !s.is_empty(),
        Some(_) => true,
    }
}

fn line(v: Value) -> String {
    let mut s = stringify(&v);
    s.push('\n');
    s
}

fn updated_ms(t: &Task) -> Result<i64, Defer> {
    let u = t.str_field("updated").unwrap_or_default();
    parse_iso_ms(u).ok_or_else(|| Defer::Time(format!("updated: {u}")))
}

/// `{"minutes":N,"tasks":[…]}` — running/blocked, `kind != pipeline`; `idle = floor((now - Date.parse(updated)) / 60000)`;
/// `idle >= minutes`; `last_log` = `## İlerleme` bölümünün boş olmayan son satırı ?? null; `branch ?? null`;
/// kararlı azalan `idle_minutes` sırası (eşitlerde dosya adı sırası korunur — JS `sort` kararlıdır).
pub fn task_idle(minutes: u64, ctx: &Ctx) -> Result<String, Defer> {
    let filter = TaskFilter {
        state: Some(vec!["running".into(), "blocked".into()]),
        ..TaskFilter::default()
    };
    let mut out: Vec<(i64, Obj)> = Vec::new();
    for t in list_tasks(&ctx.kb, &filter)? {
        if t.str_field("kind") == Some("pipeline") {
            continue;
        }
        let idle = (ctx.now_ms - updated_ms(&t)?).div_euclid(60_000);
        if idle < 0 || (idle as u64) < minutes {
            continue;
        }
        let log = t.last_log.clone().map_or(Value::Null, Value::Str);
        let mut o = Obj::new();
        for k in ["id", "state", "project", "title"] {
            o.set(k, t.data.get(k).cloned().unwrap_or(Value::Null));
        }
        o.set("idle_minutes", Value::Int(idle));
        o.set(
            "branch",
            t.data.get("branch").cloned().unwrap_or(Value::Null),
        );
        o.set("last_log", log);
        out.push((idle, o));
    }
    out.sort_by_key(|x| std::cmp::Reverse(x.0)); // kararlı
    let mut o = Obj::new();
    o.set(
        "minutes",
        Value::Int(i64::try_from(minutes).map_err(|_| Defer::Argv("--minutes".into()))?),
    );
    o.set(
        "tasks",
        Value::Arr(out.into_iter().map(|(_, o)| Value::Obj(o)).collect()),
    );
    Ok(line(Value::Obj(o)))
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
pub fn status(ctx: &Ctx) -> Result<String, Defer> {
    let all = load_all(&ctx.kb)?;
    let mut counts = Obj::new();
    for s in STATE_ORDER {
        counts.set(
            s,
            Value::Int(
                all.iter()
                    .filter(|t| t.str_field("state") == Some(s))
                    .count() as i64,
            ),
        );
    }
    let mut cache = RoleCache::default();
    let mut active = Vec::new();
    let mut active_ids = Vec::new();
    for t in all
        .iter()
        .filter(|t| ACTIVE_STATES.contains(&t.str_field("state").unwrap_or_default()))
    {
        let mut d = t.data.clone();
        let (role, effective) = model_info(&ctx.kb, &mut cache, t)?;
        d.set("role_model", role);
        d.set("effective_model", effective);
        if let Some(iw) = integration_worktrees(&ctx.kb, &ctx.cfg, t, &all)? {
            d.set("integration_worktrees", iw);
        }
        active_ids.push(t.str_field("id").unwrap_or_default().to_string());
        active.push(Value::Obj(d));
    }
    let failed: Vec<Value> = all
        .iter()
        .filter(|t| {
            let s = t.str_field("state");
            s == Some("failed") || (s == Some("queued") && truthy(t.data.get("error")))
        })
        .map(|t| Value::Obj(t.data.clone()))
        .collect();
    let undigested: Vec<&str> = all
        .iter()
        .filter(|t| t.str_field("state") == Some("done") && !truthy(t.data.get("digested")))
        .map(|t| t.str_field("updated").unwrap_or_default())
        .collect();
    let mode = status_mode(ctx)?;
    let mut o = Obj::new();
    o.set("counts", Value::Obj(counts));
    o.set("active", Value::Arr(active));
    o.set("failed", Value::Arr(failed));
    o.set("newlyStalled", Value::Arr(Vec::new()));
    o.set("inbox", Value::Int(status_inbox(ctx)?));
    o.set("undigested", Value::Int(undigested.len() as i64));
    if let Some(oldest) = undigested.iter().min_by(|a, b| utf16_cmp(a, b)) {
        o.set(
            "oldestUndigested",
            Value::Str(
                oldest
                    .encode_utf16()
                    .take(10)
                    .map(|u| char::from_u32(u as u32).unwrap_or('\u{fffd}'))
                    .collect(),
            ),
        );
    }
    o.set("openSevereFindings", Value::Int(status_open_severe(ctx)?));
    o.set("mode", mode);
    o.set("pendingDigest", Value::Int(status_pending_digest(ctx)?));
    o.set("staleSummaries", status_stale_summaries_with(ctx, &all)?);
    o.set("kbLint", status_kb_lint(ctx)?);
    if let Some(d) = status_disk(ctx)? {
        o.set("diskWarning", d);
    }
    if let Some(e) = status_emulator(ctx, &active_ids)? {
        o.set("emulatorWarning", e);
    }
    Ok(line(Value::Obj(o)))
}

/// Okunan JSON dosyası: `Ok(None)` = okunamadı (TS catch yolu). UTF-8 değilse ya da alt küme dışıysa defer.
fn read_json(file: &Path, what: &str) -> Result<Option<Value>, Defer> {
    let Ok(raw) = std::fs::read(file) else {
        return Ok(None);
    };
    let text = String::from_utf8(raw).map_err(|_| Defer::Utf8(file.display().to_string()))?;
    // Dört çağıranın (inbox, mode, digest-pending, kb-lint) TS'i JSON.parse hatasını "dosya yok" gibi yutar: kesin
    // geçersiz → None; geçerli ama alt küme dışı → defer
    let v = match crate::json::parse(&text) {
        Ok(v) => v,
        Err(_) if !crate::json::is_valid(&text) => return Ok(None),
        Err(e) => return Err(Defer::Kb(format!("{what}: {e:?}"))),
    };
    if crate::json::has_index_key(&v) {
        // V8 dizin biçimli anahtarları öne alır; sırayı taşımıyoruz
        return Err(Defer::Record(format!("{what}: dizin biçimli anahtar")));
    }
    Ok(Some(v))
}

pub fn status_inbox(ctx: &Ctx) -> Result<i64, Defer> {
    let dir = &ctx.kb.inbox;
    if !crate::kb::exists(dir) {
        return Ok(0);
    }
    let mut n = 0;
    for e in crate::kb::read_dir_sorted(dir)? {
        if e.is_file
            && e.name.ends_with(".json")
            && read_json(&dir.join(&e.name), "inbox")?.is_some()
        {
            n += 1;
        }
    }
    Ok(n)
}

/// Tüm bulgular doğrulanmış (dosya adı, veri). Bir dosya bile hatalıysa defer (TS uyarıyla atlar).
fn load_findings(kb: &KbPaths) -> Result<Vec<(String, Obj)>, Defer> {
    let files = crate::kb::list_md_files(&kb.findings)?;
    if !files.is_empty() {
        crate::schema::check_pin(&kb.schemas, "finding")?;
    }
    let mut out = Vec::with_capacity(files.len());
    for file in files {
        let (data, _) = read_doc(&file)?;
        // listFindingsWithWarnings: şemaya uymayan dosya uyarıyla atlanır (status uyarıyı göstermez). Yalnız kesin
        // ret (`schema`) atlanır; belirsiz (`time`: ajv kabul edebilir) defer.
        match crate::schema::validate_finding(&data) {
            Ok(()) => {}
            Err(Defer::Schema(_)) => continue,
            Err(e) => return Err(e),
        }
        let name = file
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default()
            .to_string();
        out.push((name, data));
    }
    Ok(out)
}

pub fn status_open_severe(ctx: &Ctx) -> Result<i64, Defer> {
    Ok(load_findings(&ctx.kb)?
        .iter()
        .filter(|(_, d)| {
            matches!(d.str("state"), Some("open" | "deferred"))
                && matches!(d.str("severity"), Some("kritik" | "yüksek"))
        })
        .count() as i64)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyState {
    Off,
    Ok,
    Dropped,
    Broken,
}

const MARKER_BODY: &[u8] = b"VLAD-MODE-ACTIVE1\n";

/// `token.ts` `keyState()` — `secret` gizli dizin (`<passwd ev>/.vlad-secret`), işaret `<secret>.active`.
pub fn key_state(secret: &Path) -> KeyState {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let mut marker = secret.as_os_str().to_owned();
        marker.push(".active");
        let marker = PathBuf::from(marker);
        let marker_bad = || match std::fs::symlink_metadata(&marker) {
            Err(e) => (e.raw_os_error() != Some(libc::ENOENT)).then_some(true),
            Ok(m) if !m.file_type().is_file() => Some(true),
            Ok(_) => Some(std::fs::read(&marker).map_or(true, |b| b != MARKER_BODY)),
        };
        // marker_bad: None = yok, Some(true) = bad, Some(false) = valid
        let st = match std::fs::symlink_metadata(secret) {
            Err(e) if e.raw_os_error() == Some(libc::ENOENT) => {
                return match marker_bad() {
                    Some(true) => KeyState::Broken,
                    Some(false) => KeyState::Dropped,
                    None => KeyState::Off,
                }
            }
            Err(_) => return KeyState::Broken,
            Ok(m) => m,
        };
        if st.file_type().is_symlink()
            || !st.is_dir()
            || marker_bad() == Some(true)
            || st.mode() & 0o077 != 0
        {
            return KeyState::Broken;
        }
        let key = secret.join("mode.key");
        if let Ok(ks) = std::fs::symlink_metadata(&key) {
            if ks.mode() & 0o077 != 0 {
                return KeyState::Broken;
            }
        }
        let Ok(raw) = std::fs::read(&key) else {
            return KeyState::Broken;
        };
        let Ok(text) = String::from_utf8(raw) else {
            return KeyState::Broken;
        };
        let k = crate::kb::js_trim(&text);
        if k.len() == 64 && k.bytes().all(|b| b.is_ascii_hexdigit()) {
            KeyState::Ok
        } else {
            KeyState::Broken
        }
    }
    #[cfg(not(unix))]
    {
        let _ = secret;
        KeyState::Broken
    }
}

const MODE_DROPPED: &str = "UYARI: mod belirteci düşürülmüş (etkinleştirme işareti var, gizli dizin/anahtar yok): koruma kapalı sayılmaz, korunan işlemler fail-closed; kasıtlıysa `vlad mode token --disable`";
const MODE_BROKEN: &str = "UYARI: mod belirteci anahtarı/etkinleştirme işareti geçersiz ya da okunamıyor: korunan işlemler fail-closed; `vlad mode token --reset` (SIFIRLA onayı)";

/// `modeLine(now)`: gece penceresi varsa (imza/HMAC taşınmaz) → `Defer::Mode`.
pub fn mode_line(kb_dir: &Path, ks: KeyState) -> Result<Value, Defer> {
    match ks {
        KeyState::Dropped => return Ok(Value::Str(MODE_DROPPED.into())),
        KeyState::Broken => return Ok(Value::Str(MODE_BROKEN.into())),
        KeyState::Off | KeyState::Ok => {}
    }
    let Some(Value::Obj(o)) = read_json(&kb_dir.join("mode.json"), "mode.json")? else {
        return Ok(Value::Null);
    };
    if let Some(Value::Obj(n)) = o.get("night") {
        if matches!(n.get("until"), Some(Value::Str(_))) {
            return Err(Defer::Mode("gece penceresi (imza denetimi node'da)".into()));
        }
    }
    Ok(if o.get("watch") == Some(&Value::Bool(true)) {
        Value::Str("bekçi modu açık".into())
    } else {
        Value::Null
    })
}

/// `token.ts` `secretDir()`: test shim'i (env.rs) ?? `<passwd ev>/.vlad-secret`.
#[cfg(not(test))]
fn secret_dir(env: &Env) -> Option<PathBuf> {
    env.secret_dir
        .clone()
        .or_else(|| crate::sys::passwd_home().map(|h| h.join(".vlad-secret")))
}
/// Birim testleri gerçek gizli dizine asla bakmaz.
#[cfg(test)]
fn secret_dir(env: &Env) -> Option<PathBuf> {
    Some(
        env.secret_dir
            .clone()
            .unwrap_or_else(|| PathBuf::from("/nonexistent/vlad-read-test/.vlad-secret")),
    )
}

/// `Value::Null` ya da `Value::Str(satır)`.
pub fn status_mode(ctx: &Ctx) -> Result<Value, Defer> {
    let secret =
        secret_dir(&ctx.env).ok_or_else(|| Defer::Mode("passwd ev dizini okunamadı".into()))?;
    mode_line(&ctx.kb.kb, key_state(&secret))
}

pub fn status_pending_digest(ctx: &Ctx) -> Result<i64, Defer> {
    let Some(Value::Obj(o)) = read_json(
        &ctx.kb.kb.join("digest-pending.json"),
        "digest-pending.json",
    )?
    else {
        return Ok(0);
    };
    let Some(Value::Arr(items)) = o.get("items") else {
        return Ok(0);
    };
    let mut n = 0;
    for i in items {
        match i {
            Value::Null => return Ok(0), // `null.state` fırlatır → summaryReads 0
            Value::Obj(x) if x.str("state") == Some("open") => n += 1,
            _ => {}
        }
    }
    Ok(n)
}

/// `[{"slug","state","newer"}…]`
#[cfg(test)]
pub fn status_stale_summaries(ctx: &Ctx) -> Result<Value, Defer> {
    status_stale_summaries_with(ctx, &load_all(&ctx.kb)?)
}

/// Geçerli kartlar (`listProjects`): (dosya adı kökü, veri, gövde). Okunamayan/frontmatter'sız/symlink kart TS'te atlanır.
fn list_projects(kb: &KbPaths) -> Result<Vec<(String, Obj, String)>, Defer> {
    let dir = &kb.projects;
    if !crate::kb::exists(dir) {
        return Ok(Vec::new());
    }
    let mut names: Vec<String> = crate::kb::read_dir_sorted(dir)?
        .into_iter()
        .map(|e| e.name)
        .filter(|n| n.ends_with(".md"))
        .collect();
    names.sort_by(|a, b| utf16_cmp(a, b));
    let mut out = Vec::new();
    for name in names {
        let file = dir.join(&name);
        let text = match crate::kb::read_text(&file) {
            Ok(t) => t,
            Err(Defer::Symlink(_)) => continue, // readDoc symlink reddeder → uyarı
            Err(e) => return Err(e),
        };
        let Ok((front, body)) = crate::kb::split_doc(&text) else {
            continue;
        };
        let data = crate::frontmatter::parse(&front)?;
        crate::schema::check_pin(&kb.schemas, "project")?;
        crate::schema::validate_project(&data)
            .map_err(|e| Defer::Schema(format!("{name}: {}", e.detail())))?;
        out.push((name.trim_end_matches(".md").to_string(), data, body));
    }
    Ok(out)
}

/// `^_Güncel: (.+)_$` (ilk satır; `.` satır sonlandırıcılarıyla eşleşmez)
fn as_of(first: &str) -> Option<&str> {
    let m = first.strip_prefix("_Güncel: ")?.strip_suffix('_')?;
    (!m.is_empty() && !m.contains(['\r', '\n', '\u{2028}', '\u{2029}'])).then_some(m)
}

fn line_term(c: char) -> bool {
    matches!(c, '\r' | '\n' | '\u{2028}' | '\u{2029}')
}

/// `DECISION_HEADING` tarihi: `^### (\d{4}-\d{2}-\d{2}) — (.+?) — (.*)$`
fn decision_date(l: &str) -> Option<&str> {
    let rest = l.strip_prefix("### ")?;
    let date = rest.get(..10)?;
    let ok = date.bytes().enumerate().all(|(i, b)| {
        if i == 4 || i == 7 {
            b == b'-'
        } else {
            b.is_ascii_digit()
        }
    });
    let tail = rest[10..].strip_prefix(" — ")?;
    if !ok || tail.contains(line_term) {
        return None;
    }
    // (.+?) en az bir karakter, ardından " — "
    let mut chars = tail.char_indices();
    chars.next()?;
    chars
        .any(|(i, _)| tail[i..].starts_with(" — "))
        .then_some(date)
}

/// `META` satırı mı; ID ise değeri. `^- \*\*(ID|Durum|Süre|Geçersiz kılan|Geçersiz kıldığı):\*\* (.+?)\s*$`
fn meta_line(l: &str) -> Option<(bool, String)> {
    let rest = l.strip_prefix("- **")?;
    let (label, rest) = ["ID", "Durum", "Süre", "Geçersiz kılan", "Geçersiz kıldığı"]
        .iter()
        .find_map(|k| {
            rest.strip_prefix(k)
                .and_then(|r| r.strip_prefix(":** "))
                .map(|r| (*k, r))
        })?;
    let t = rest.trim_end_matches(crate::kb::js_ws);
    let value = if t.is_empty() {
        let c = rest.chars().next()?;
        if line_term(c) {
            return None;
        }
        c.to_string()
    } else if t.contains(line_term) {
        return None;
    } else {
        t.to_string()
    };
    Some((label == "ID", value))
}

/// `listDecisions({project, all: true})` tarihleri (yalnız ID'li bloklar).
fn decision_dates(kb: &KbPaths, slug: &str) -> Result<Vec<String>, Defer> {
    let file = if slug == "genel" {
        "_genel".to_string()
    } else {
        slug.to_string()
    };
    let dir = &kb.decisions;
    if !crate::kb::exists(dir)
        || !crate::kb::read_dir_sorted(dir)?
            .iter()
            .any(|e| e.name == format!("{file}.md"))
    {
        return Ok(Vec::new());
    }
    let path = dir.join(format!("{file}.md"));
    let raw = std::fs::read(&path).map_err(|e| Defer::Io(format!("{}: {e}", path.display())))?;
    let text = String::from_utf8(raw)
        .map_err(|_| Defer::Utf8(path.display().to_string()))?
        .replace("\r\n", "\n");
    let lines: Vec<&str> = text.split('\n').collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let Some(date) = decision_date(lines[i]) else {
            i += 1;
            continue;
        };
        let mut has_id = false;
        let mut j = i + 1;
        while j < lines.len() && decision_date(lines[j]).is_none() {
            match meta_line(lines[j]) {
                Some((is_id, _)) => has_id |= is_id,
                None => break,
            }
            j += 1;
        }
        if has_id {
            out.push(date.to_string());
        }
        i += 1;
    }
    Ok(out)
}

pub fn status_stale_summaries_with(ctx: &Ctx, tasks: &[Task]) -> Result<Value, Defer> {
    let kb = &ctx.kb;
    let projects = list_projects(kb)?;
    if projects
        .iter()
        .any(|(_, d, _)| d.str("status") == Some("active"))
    {
        crate::kb::list_md_files(&kb.kb.join("ideas"))?; // countOpenIdeas: listeleme hatası projeyi atlatır
    }
    let mut findings: Option<Vec<(String, Obj)>> = None;
    let mut out = Vec::new();
    for (stem, data, body) in projects {
        if data.str("status") != Some("active") {
            continue;
        }
        let slug = data.str("slug").unwrap_or_default();
        if slug != stem {
            return Err(Defer::Record(format!("kart adı ile slug farklı: {stem}")));
        }
        let raw = get_section(&body, "## Durum özeti").filter(|r| !r.is_empty());
        let asof = raw
            .as_deref()
            .and_then(|r| as_of(r.split('\n').next().unwrap_or_default()));
        let mut newer = 0usize;
        let mut cutoff = None;
        if asof.is_none() {
            // TS projectStatusRead listDecisions'ı damgadan bağımsız okur; okuma hatası burada da yüzeye çıkar (F-vlad-420)
            decision_dates(kb, slug)?;
        }
        if let Some(a) = asof {
            let c =
                parse_iso_ms(a).ok_or_else(|| Defer::Time(format!("{slug} özet zamanı: {a}")))?;
            cutoff = Some(c);
            for t in tasks
                .iter()
                .filter(|t| t.str_field("project") == Some(slug))
            {
                if updated_ms(t)? > c {
                    newer += 1;
                }
            }
            let fs = match &findings {
                Some(f) => f,
                None => findings.insert(load_findings(kb)?),
            };
            let prefix = format!("F-{slug}-");
            for (name, d) in fs.iter() {
                let own = name
                    .strip_prefix(&prefix)
                    .and_then(|r| r.strip_suffix(".md"))
                    .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
                if own && d.str("project") == Some(slug) {
                    let u = d.str("updated").unwrap_or_default();
                    if parse_iso_ms(u).ok_or_else(|| Defer::Time(format!("updated: {u}")))? > c {
                        newer += 1;
                    }
                }
            }
            let day: String = a.chars().take(10).collect();
            if !a.is_ascii() {
                return Err(Defer::Time(format!("özet zamanı: {a}")));
            }
            newer += decision_dates(kb, slug)?
                .iter()
                .filter(|d| utf16_cmp(d, &day).is_gt())
                .count();
        }
        let state = match (&raw, cutoff) {
            (None, _) => "yok",
            (Some(_), None) => "bayat",
            (Some(_), Some(c)) if ctx.now_ms - c > 24 * 3_600_000 && newer > 5 => "bayat",
            _ => continue,
        };
        let mut o = Obj::new();
        o.set("slug", Value::Str(slug.to_string()));
        o.set("state", Value::Str(state.into()));
        o.set("newer", Value::Int(newer.min(20) as i64));
        out.push(Value::Obj(o));
    }
    Ok(Value::Arr(out))
}

/// `{"count","byCode","at"[,"head"]}`
pub fn status_kb_lint(ctx: &Ctx) -> Result<Value, Defer> {
    let empty = || {
        let mut o = Obj::new();
        o.set("count", Value::Int(0));
        o.set("byCode", Value::Obj(Obj::new()));
        o.set("at", Value::Null);
        Value::Obj(o)
    };
    let file = ctx.kb.logs.join("kb-lint.json");
    if !crate::kb::exists(&file) {
        return Ok(empty());
    }
    let Some(Value::Obj(j)) = read_json(&file, "kb-lint.json")? else {
        return Ok(empty());
    };
    let (Some(Value::Int(count)), Some(Value::Str(at))) = (j.get("count"), j.get("at")) else {
        return Ok(empty());
    };
    let mut o = Obj::new();
    o.set("count", Value::Int(*count));
    o.set(
        "byCode",
        match j.get("byCode") {
            None | Some(Value::Null) => Value::Obj(Obj::new()),
            Some(v) => v.clone(),
        },
    );
    o.set("at", Value::Str(at.clone()));
    o.set(
        "head",
        match j.get("head") {
            Some(Value::Str(h)) => Value::Str(h.clone()),
            _ => Value::Null,
        },
    );
    Ok(Value::Obj(o))
}

/// node `path.posix.dirname`
fn posix_dirname(p: &str) -> String {
    let b = p.as_bytes();
    if b.is_empty() {
        return ".".into();
    }
    let has_root = b[0] == b'/';
    let mut end = None;
    let mut matched_slash = true;
    for i in (1..b.len()).rev() {
        if b[i] == b'/' {
            if !matched_slash {
                end = Some(i);
                break;
            }
        } else {
            matched_slash = false;
        }
    }
    match end {
        None => if has_root { "/" } else { "." }.into(),
        Some(1) if has_root => "//".into(),
        Some(e) => p[..e].into(),
    }
}

/// `diskWarning(cfg)`: boş alan eşiğin altındaysa (metin + temizlik taraması node'da) → `Defer::Disk`; `Ok(None)` = anahtar yok.
pub fn status_disk(ctx: &Ctx) -> Result<Option<Value>, Defer> {
    if !cfg!(unix) {
        return Err(Defer::Disk("unix dışı".into()));
    }
    let gb = match ctx.cfg.get("minFreeDiskGb") {
        None | Some(Value::Null) => 20,
        Some(Value::Int(n)) => *n,
        Some(_) => return Err(Defer::Config("minFreeDiskGb sayı değil".into())),
    };
    let wt = ctx
        .cfg
        .worktree_dir()
        .ok_or_else(|| Defer::Config("worktreeDir dizgi değil".into()))?
        .to_string();
    let mut roots: Vec<String> = Vec::new();
    for (_, data, _) in list_projects(&ctx.kb)? {
        let slug = data.str("slug").unwrap_or_default();
        let repo = crate::task::project_path(&ctx.kb, &ctx.cfg, slug)?;
        let root = posix_dirname(&crate::task::worktree_path(&wt, &repo, "T00000000-0"));
        if !roots.contains(&root) {
            roots.push(root);
        }
    }
    if roots.is_empty() && !wt.contains("{repo}") && wt.starts_with('/') {
        roots.push(wt);
    }
    let mut worst: Option<u128> = None;
    for root in roots.iter().filter(|r| !r.is_empty()) {
        let mut cur = root.clone();
        while !crate::kb::exists(Path::new(&cur)) {
            let up = posix_dirname(&cur);
            if up == cur {
                return Err(Defer::Disk(format!("var olan üst dizin yok: {root}")));
            }
            cur = up;
        }
        let b = crate::sys::free_bytes(Path::new(&cur))
            .ok_or_else(|| Defer::Disk(format!("statfs: {cur}")))?;
        worst = Some(worst.map_or(b, |w| w.min(b)));
    }
    match worst {
        Some(b) if (b as f64) < gb as f64 * 1024f64.powi(3) => {
            Err(Defer::Disk(format!("boş alan eşik altında ({gb} GB)")))
        }
        _ => Ok(None),
    }
}

/// `emulatorWarning`: `VLAD_NO_NATIVE=1` → süreç listesine bakılmaz (TS ile aynı); qemu adayı varsa ya da ps okunamazsa defer.
pub fn status_emulator(ctx: &Ctx, _active_ids: &[String]) -> Result<Option<Value>, Defer> {
    if ctx.env.no_native {
        return Ok(None);
    }
    let out = crate::sys::ps_output().ok_or_else(|| Defer::Emulator("ps okunamadı".into()))?;
    if out.contains("qemu-system-") {
        return Err(Defer::Emulator("emülatör adayı süreç var".into()));
    }
    Ok(None)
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

    use crate::env::{parse_iso_ms, Env};
    use crate::task::fixture::Home;

    const NOW: &str = "2026-11-28T12:00:00+03:00";
    fn ctx(h: &Home, cfg: &str) -> Ctx {
        let crate::json::Value::Obj(raw) = crate::json::parse(cfg).unwrap() else {
            panic!()
        };
        Ctx {
            env: Env::from_pairs(&[("VLAD_NO_NATIVE", "1")]),
            cfg: ConfigView { raw },
            kb: h.kb.clone(),
            now_ms: parse_iso_ms(NOW).unwrap(),
        }
    }
    fn args(state: Option<&str>, undigested: bool, limit: Option<usize>) -> TaskListArgs {
        TaskListArgs {
            state: state.map(|s| s.split(',').map(str::to_string).collect()),
            project: None,
            parent: None,
            undigested,
            limit,
        }
    }

    #[test]
    fn task_list_picks_short_fields() {
        let h = Home::new("cl");
        h.role(
            "developer",
            "slug: developer\ntitle: Dev\nkind: executor\nsummary: s\nmodel: sonnet",
        );
        h.task(
            "T20261128-01.md",
            "T20261128-01",
            "state: done\nrole: developer\nmodel_reason: x\ndigested: 2026-11-28T11:00:00+03:00",
            "",
        );
        h.task(
            "T20261128-02.md",
            "T20261128-02",
            "state: done\nbranch: vlad/T20261128-02",
            "",
        );
        h.task("T20261128-03.md", "T20261128-03", "", "");
        let c = ctx(&h, "{}");
        let row = |id: &str, state: &str, extra: &str, em: &str| {
            format!(
                r#"{{"id":"{id}","project":"vlad","title":"başlık {id}","kind":"dev","state":"{state}","autonomy":"commit"{extra},"created":"2026-11-28T10:00:00+03:00","updated":"2026-11-28T10:00:00+03:00","effective_model":{em}}}"#
            )
        };
        let r1 = row("T20261128-01", "done", "", r#""sonnet""#).replace(
            r#","effective_model"#,
            r#","role":"developer","effective_model"#,
        );
        let r2 = row(
            "T20261128-02",
            "done",
            r#","branch":"vlad/T20261128-02""#,
            "null",
        );
        let r3 = row("T20261128-03", "running", "", "null");
        assert_eq!(
            task_list(&args(None, false, None), &c).unwrap(),
            format!("{{\"tasks\":[{r1},{r2},{r3}],\"warnings\":[]}}\n")
        );
        assert_eq!(
            task_list(&args(Some("running"), true, None), &c).unwrap(),
            format!("{{\"tasks\":[{r2}],\"warnings\":[]}}\n")
        );
        assert_eq!(
            task_list(&args(None, false, Some(2)), &c).unwrap(),
            format!("{{\"tasks\":[{r2},{r3}],\"warnings\":[]}}\n")
        );
        assert_eq!(
            task_list(&args(Some("nope"), false, Some(9)), &c).unwrap(),
            "{\"tasks\":[],\"warnings\":[]}\n"
        );
    }

    #[test]
    fn task_idle_sorts_descending() {
        let h = Home::new("ci");
        h.task(
            "T20261128-01.md",
            "T20261128-01",
            "updated: 2026-11-28T11:40:00+03:00",
            "## İlerleme\n\n- a\n- son satır\n\n## Sonra\n",
        );
        h.task(
            "T20261128-02.md",
            "T20261128-02",
            "state: blocked\nbranch: b\nupdated: 2026-11-28T08:00:00Z",
            "",
        );
        h.task(
            "T20261128-03.md",
            "T20261128-03",
            "kind: pipeline\nupdated: 2026-11-27T00:00:00Z",
            "",
        );
        h.task(
            "T20261128-04.md",
            "T20261128-04",
            "state: done\nupdated: 2026-11-27T00:00:00Z",
            "",
        );
        h.task(
            "T20261128-05.md",
            "T20261128-05",
            "updated: 2026-11-28T12:30:00+03:00",
            "",
        );
        let c = ctx(&h, "{}");
        assert_eq!(
            task_idle(20, &c).unwrap(),
            "{\"minutes\":20,\"tasks\":[{\"id\":\"T20261128-02\",\"state\":\"blocked\",\"project\":\"vlad\",\"title\":\"başlık T20261128-02\",\"idle_minutes\":60,\"branch\":\"b\",\"last_log\":null},{\"id\":\"T20261128-01\",\"state\":\"running\",\"project\":\"vlad\",\"title\":\"başlık T20261128-01\",\"idle_minutes\":20,\"branch\":null,\"last_log\":\"- son satır\"}]}\n"
        );
        // gelecekteki updated: floor(-30) → -30, minutes 0'da elenir
        assert!(!task_idle(0, &c).unwrap().contains("T20261128-05"));
    }

    #[test]
    fn key_state_like_token_ts() {
        use std::os::unix::fs::PermissionsExt;
        let h = Home::new("ks");
        let s = h.dir.path().join("sec");
        assert_eq!(key_state(&s), KeyState::Off);
        h.dir.write("sec.active", "VLAD-MODE-ACTIVE1\n");
        assert_eq!(key_state(&s), KeyState::Dropped);
        h.dir.write("sec.active", "bozuk");
        assert_eq!(key_state(&s), KeyState::Broken);
        h.dir.write("sec.active", "VLAD-MODE-ACTIVE1\n");
        h.dir
            .write("sec/mode.key", &format!("{}\n", "ab".repeat(32)));
        let perm = |p: &std::path::Path, m: u32| {
            std::fs::set_permissions(p, std::fs::Permissions::from_mode(m)).unwrap()
        };
        perm(&s, 0o700);
        perm(&s.join("mode.key"), 0o600);
        assert_eq!(key_state(&s), KeyState::Ok);
        perm(&s.join("mode.key"), 0o644);
        assert_eq!(key_state(&s), KeyState::Broken);
        perm(&s.join("mode.key"), 0o600);
        perm(&s, 0o755);
        assert_eq!(key_state(&s), KeyState::Broken);
        perm(&s, 0o700);
        h.dir.write("sec/mode.key", "kısa\n");
        assert_eq!(key_state(&s), KeyState::Broken);
    }

    #[test]
    fn mode_line_like_mode_store() {
        let h = Home::new("ml");
        let kb = h.kb.kb.clone();
        assert_eq!(mode_line(&kb, KeyState::Off).unwrap(), Value::Null);
        assert!(
            matches!(mode_line(&kb, KeyState::Dropped).unwrap(), Value::Str(s) if s.contains("düşürülmüş"))
        );
        assert!(
            matches!(mode_line(&kb, KeyState::Broken).unwrap(), Value::Str(s) if s.contains("geçersiz ya da okunamıyor"))
        );
        h.dir
            .write("kb/mode.json", r#"{"night":null,"watch":true}"#);
        assert_eq!(
            mode_line(&kb, KeyState::Ok).unwrap(),
            Value::Str("bekçi modu açık".into())
        );
        h.dir.write("kb/mode.json", "null");
        assert_eq!(mode_line(&kb, KeyState::Off).unwrap(), Value::Null);
        h.dir
            .write("kb/mode.json", r#"{"night":{"until":"x"},"watch":true}"#);
        assert_eq!(mode_line(&kb, KeyState::Off).unwrap_err().code(), "mode");
        h.dir
            .write("kb/mode.json", r#"{"night":{"until":1},"watch":"true"}"#);
        assert_eq!(mode_line(&kb, KeyState::Off).unwrap(), Value::Null);
        // JSON.parse'ın reddettiği dosya TS'te "mod kapalı"; geçerli ama alt küme dışı (float) → defer
        h.dir.write("kb/mode.json", "{oops");
        assert_eq!(mode_line(&kb, KeyState::Off).unwrap(), Value::Null);
        h.dir.write("kb/mode.json", r#"{"watch":true,"x":1.5}"#);
        assert_eq!(mode_line(&kb, KeyState::Off).unwrap_err().code(), "kb");
    }

    #[test]
    fn small_status_fields() {
        let h = Home::new("sf");
        let c = ctx(&h, "{}");
        assert_eq!(status_inbox(&c).unwrap(), 0);
        assert_eq!(status_pending_digest(&c).unwrap(), 0);
        assert_eq!(
            crate::json::stringify(&status_kb_lint(&c).unwrap()),
            r#"{"count":0,"byCode":{},"at":null}"#
        );
        h.dir.write("kb/inbox/a.json", "{}");
        h.dir.write("kb/inbox/b.txt", "{}");
        std::fs::create_dir_all(h.dir.path().join("kb/inbox/c.json")).unwrap();
        assert_eq!(status_inbox(&c).unwrap(), 1);
        h.dir.write(
            "kb/digest-pending.json",
            r#"{"items":[{"state":"open"},{"state":"done"},3,{"state":"open"}]}"#,
        );
        assert_eq!(status_pending_digest(&c).unwrap(), 2);
        h.dir.write("kb/digest-pending.json", r#"{"items":[null]}"#);
        assert_eq!(status_pending_digest(&c).unwrap(), 0);
        h.dir.write("kb/digest-pending.json", r#"{"items":{}}"#);
        assert_eq!(status_pending_digest(&c).unwrap(), 0);
        h.dir.write(
            "kb/logs/kb-lint.json",
            r#"{"count":3,"at":"2026-11-28T10:00:00+03:00","x":1}"#,
        );
        assert_eq!(
            crate::json::stringify(&status_kb_lint(&c).unwrap()),
            r#"{"count":3,"byCode":{},"at":"2026-11-28T10:00:00+03:00","head":null}"#
        );
        h.dir.write(
            "kb/logs/kb-lint.json",
            r#"{"count":3,"byCode":{"a":3},"at":"t","head":"abc"}"#,
        );
        assert_eq!(
            crate::json::stringify(&status_kb_lint(&c).unwrap()),
            r#"{"count":3,"byCode":{"a":3},"at":"t","head":"abc"}"#
        );
        // V8 dizin anahtarlarını öne alır: sıra belirsiz → defer
        h.dir.write(
            "kb/logs/kb-lint.json",
            r#"{"count":3,"byCode":{"b":1,"1":2},"at":"t"}"#,
        );
        assert_eq!(status_kb_lint(&c).unwrap_err().code(), "record");
        h.dir
            .write("kb/logs/kb-lint.json", r#"{"count":"3","at":"t"}"#);
        assert_eq!(
            crate::json::stringify(&status_kb_lint(&c).unwrap()),
            r#"{"count":0,"byCode":{},"at":null}"#
        );
        assert_eq!(status_emulator(&c, &[]).unwrap(), None);
        assert_eq!(status_open_severe(&c).unwrap(), 0);
    }

    fn finding(h: &Home, id: &str, project: &str, state: &str, sev: &str, updated: &str) {
        h.dir.write(
            &format!("kb/findings/{id}.md"),
            &format!("---\nid: {id}\nproject: {project}\ntitle: t\nseverity: {sev}\nstate: {state}\nsource_task: T20261128-01\ncreated: 2026-11-20T10:00:00+03:00\nupdated: {updated}\n---\n\ngövde\n"),
        );
    }

    #[test]
    fn open_severe_and_stale_summaries() {
        let h = Home::new("ss");
        finding(
            &h,
            "F-vlad-001",
            "vlad",
            "open",
            "kritik",
            "2026-11-28T10:00:00+03:00",
        );
        finding(
            &h,
            "F-vlad-002",
            "vlad",
            "deferred",
            "yüksek",
            "2026-11-20T10:00:00+03:00",
        );
        finding(
            &h,
            "F-vlad-003",
            "vlad",
            "fixed",
            "kritik",
            "2026-11-28T10:00:00+03:00",
        );
        finding(
            &h,
            "F-app-001",
            "app",
            "open",
            "orta",
            "2026-11-28T10:00:00+03:00",
        );
        let c = ctx(&h, "{}");
        assert_eq!(status_open_severe(&c).unwrap(), 2);
        // şemaya kesin uymayan bulgu TS'te uyarıyla atlanır (sayılmaz); G dışı tarih belirsiz → time defer
        h.dir.write(
            "kb/findings/F-vlad-004.md",
            "---\nid: F-vlad-004\nproject: vlad\ntitle: t\nseverity: kritik\nstate: open\nsource_task: null\ncreated: 2026-11-20T10:00:00+03:00\nupdated: 2026-11-20T10:00:00+03:00\n---\n",
        );
        assert_eq!(status_open_severe(&c).unwrap(), 2);
        finding(
            &h,
            "F-vlad-005",
            "vlad",
            "open",
            "kritik",
            "2026-11-20t10:00:00z",
        );
        assert_eq!(status_open_severe(&c).unwrap_err().code(), "time");
        std::fs::remove_file(h.dir.path().join("kb/findings/F-vlad-005.md")).unwrap();
        // vlad: özet 2 gün önce, sonrasında 6 kayıt → bayat; app: bölüm yok → yok; old: özet taze → listede yok
        h.card("vlad", "/x/vlad");
        h.card("app", "/x/app");
        h.card("old", "/x/old");
        let summary = |slug: &str, stamp: &str| {
            let p = h.dir.path().join(format!("kb/projects/{slug}.md"));
            let t = std::fs::read_to_string(&p).unwrap().replace(
                "## Durum özeti\n",
                &format!("## Durum özeti\n\n_Güncel: {stamp}_\n\nmetin\n"),
            );
            std::fs::write(p, t).unwrap();
        };
        summary("vlad", "2026-11-26T10:00:00+03:00");
        summary("old", "2026-11-28T11:00:00+03:00");
        let p = h.dir.path().join("kb/projects/app.md");
        std::fs::write(
            &p,
            std::fs::read_to_string(&p)
                .unwrap()
                .replace("## Durum özeti\n", ""),
        )
        .unwrap();
        for i in 1..=3 {
            h.task(
                &format!("T20261127-0{i}.md"),
                &format!("T20261127-0{i}"),
                "updated: 2026-11-27T10:00:00+03:00",
                "",
            );
        }
        h.dir.write(
            "kb/decisions/vlad.md",
            "# vlad kararları\n\n### 2026-11-27 — vlad — a — b\n- **ID:** D-vlad-001\n\n### 2026-11-26 — vlad — aynı gün\n- **ID:** D-vlad-002\n\n### 2026-11-25 — vlad — c — d\n- **ID:** D-vlad-003\n",
        );
        // vlad yeni kayıtlar: 3 görev + F-vlad-001 + F-vlad-003 + D-vlad-001 = 6 > 5
        assert_eq!(
            crate::json::stringify(&status_stale_summaries(&c).unwrap()),
            r#"[{"slug":"app","state":"yok","newer":0},{"slug":"vlad","state":"bayat","newer":6}]"#
        );
    }

    #[test]
    fn status_assembles_keys() {
        let h = Home::new("st");
        h.task(
            "T20261128-01.md",
            "T20261128-01",
            "state: done\nupdated: 2026-11-28T09:00:00+03:00",
            "",
        );
        h.task(
            "T20261128-02.md",
            "T20261128-02",
            "state: queued\nerror: boom",
            "",
        );
        h.task("T20261128-03.md", "T20261128-03", "", "");
        let c = ctx(&h, r#"{"worktreeDir":"/","minFreeDiskGb":0}"#);
        let out = status(&c).unwrap();
        assert!(out.starts_with(r#"{"counts":{"queued":1,"running":1,"blocked":0,"stalled":0,"awaiting_approval":0,"done":1,"failed":0,"cancelled":0},"active":[{"id":"T20261128-03""#), "{out}");
        assert!(
            out.contains(
                r#""role_model":null,"effective_model":null}],"failed":[{"id":"T20261128-02""#
            ),
            "{out}"
        );
        assert!(out.ends_with("\"newlyStalled\":[],\"inbox\":0,\"undigested\":1,\"oldestUndigested\":\"2026-11-28\",\"openSevereFindings\":0,\"mode\":null,\"pendingDigest\":0,\"staleSummaries\":[],\"kbLint\":{\"count\":0,\"byCode\":{},\"at\":null}}\n"), "{out}");
        let low = ctx(&h, r#"{"worktreeDir":"/","minFreeDiskGb":100000000}"#);
        assert_eq!(status(&low).unwrap_err().code(), "disk");
    }
}
