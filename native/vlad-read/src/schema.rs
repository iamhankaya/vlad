//! Görev şeması doğrulayıcı — SÖZLEŞME (T20261128-20).
//!
//! `schemas/task.schema.json` (ajv + ajv-formats, `allErrors`, `strict: false`) elle yazılmış eşdeğeri; `jsonschema`
//! crate'i alınmaz (16 GB Mac'te derleme yükü). Kural: `validate_task` `Ok` dönüyorsa ajv de geçirir; ajv'nin
//! reddedeceği ya da emin olunamayan her girdi `Defer::Schema` (uyarı metnini TS üretir).
//! Kapsam: `required`, `additionalProperties: false`, tür/enum, 5 `pattern` (JS regex, `u` bayraksız: `\d` = [0-9]),
//! `format: date-time` (ajv-formats tam/"full" kipi), `if model=opus then model_reason minLength 1`, iç içe
//! `experiment`/`last_green_gate`/`released_ops` nesneleri.
//!
//! Şema değişirse `TASK_SCHEMA_FNV1A64` testi kırılır: doğrulayıcı güncellenmeden şema değişemez
//! (`scripts/agent-scripts-sha.mjs` deseni). Sabiti güncellemek sözleşme değişikliğidir.

use crate::defer::Defer;
use crate::json::{Obj, Value};
use std::path::Path;

/// `schemas/task.schema.json` baytlarının FNV-1a 64 özeti.
pub const TASK_SCHEMA_FNV1A64: u64 = 0xa1bc8a14ecbb7cd9;

pub fn fnv1a64(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in bytes {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

/// Diğer şemaların özetleri (aynı kural: değişince test kırılır, çalışma anında `check_pin` defer eder).
pub const PINS: &[(&str, u64)] = &[
    ("task", TASK_SCHEMA_FNV1A64),
    ("finding", 0x11ca7eeb305654a6),
    ("project", 0xa83c69707ddf2b86),
    ("role", 0x17dee9e9faf4fc97),
    ("config", 0xb9ff08065bcf0bb6),
];

/// TS şemayı `<home>/schemas/<kind>.schema.json`'dan okur: dosya sabitlenen sürüm değilse doğrulayıcı eşdeğer değildir.
pub fn check_pin(schemas: &Path, kind: &str) -> Result<(), Defer> {
    let pin = PINS.iter().find(|(k, _)| *k == kind).map(|(_, p)| *p);
    let raw = std::fs::read(schemas.join(format!("{kind}.schema.json")));
    match (pin, raw) {
        (Some(p), Ok(raw)) if fnv1a64(&raw) == p => Ok(()),
        _ => Err(Defer::Schema(format!(
            "{kind}.schema.json sabitlenen sürüm değil"
        ))),
    }
}

fn fail(what: &str) -> Defer {
    Defer::Schema(what.to_string())
}

type Check = fn(&Value) -> bool;

/// Ortak çerçeve: `additionalProperties: false` + `required` + alan denetimleri.
fn object(data: &Obj, kind: &str, required: &[&str], props: &[(&str, Check)]) -> Result<(), Defer> {
    for (k, v) in &data.0 {
        let Some((_, check)) = props.iter().find(|(p, _)| p == k) else {
            return Err(fail(&format!("{kind}: ek alan {k}")));
        };
        if !check(v) {
            return Err(fail(&format!("{kind}: {k}")));
        }
    }
    match required.iter().find(|r| !data.has(r)) {
        Some(r) => Err(fail(&format!("{kind}: eksik {r}"))),
        None => Ok(()),
    }
}

fn s(v: &Value) -> Option<&str> {
    match v {
        Value::Str(s) => Some(s),
        _ => None,
    }
}
fn is_str(v: &Value) -> bool {
    s(v).is_some()
}
fn nonempty(v: &Value) -> bool {
    s(v).is_some_and(|s| !s.is_empty())
}
fn null_or(v: &Value, f: fn(&str) -> bool) -> bool {
    matches!(v, Value::Null) || s(v).is_some_and(f)
}
fn str_is(v: &Value, f: fn(&str) -> bool) -> bool {
    s(v).is_some_and(f)
}
fn one_of(v: &Value, set: &[&str]) -> bool {
    s(v).is_some_and(|s| set.contains(&s))
}
fn str_array(v: &Value, f: fn(&str) -> bool) -> bool {
    matches!(v, Value::Arr(a) if a.iter().all(|x| str_is(x, f)))
}
fn any(_: &str) -> bool {
    true
}
/// ajv-formats `date-time` (full): yalnız G alt kümesi kabul (dışı → defer; geçerli olabilir).
fn date_time(s: &str) -> bool {
    crate::env::parse_iso_ms(s).is_some()
}

/// G dışı ama `YYYY-MM-DD` ile başlayan değer: ajv kabul edebilir (ayıraç JS `\s` dahil her boşluk olabilir) → kesin
/// ret değil, `Defer::Time`. Bilerek geniş: yanlış "belirsiz" yalnız gereksiz defer'dir, yanlış "kesin ret" fark üretir.
fn unsure_date(s: &str) -> bool {
    let b = s.as_bytes();
    !date_time(s)
        && b.len() > 10
        && b.iter().take(10).enumerate().all(|(i, c)| match i {
            4 | 7 => *c == b'-',
            _ => c.is_ascii_digit(),
        })
}
/// Tarih alanlarından biri belirsizse doğrulama sonucu ne olursa olsun `Defer::Time` (çağıran atlamasın, defer etsin).
fn check_dates(data: &Obj, kind: &str, fields: &[&str]) -> Result<(), Defer> {
    match fields
        .iter()
        .find(|f| matches!(data.get(f), Some(Value::Str(s)) if unsure_date(s)))
    {
        Some(f) => Err(Defer::Time(format!("{kind}: {f} G dışı tarih"))),
        None => Ok(()),
    }
}

fn digits(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
}
/// `^T\d{8}-\d{2,}$`
fn task_id(s: &str) -> bool {
    s.strip_prefix('T')
        .and_then(|r| r.split_once('-'))
        .is_some_and(|(d, n)| d.len() == 8 && digits(d) && n.len() >= 2 && digits(n))
}
/// `^[a-z][a-z0-9-]*$`
pub fn slug_lower(s: &str) -> bool {
    s.as_bytes().first().is_some_and(u8::is_ascii_lowercase)
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}
/// `^[a-z0-9][a-z0-9-]*$` / `^[a-z0-9-]+$`
fn lower_dash(s: &str) -> bool {
    !s.is_empty()
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}
pub fn project_slug(s: &str) -> bool {
    lower_dash(s) && !s.starts_with('-')
}
/// `^F-[a-z0-9-]+-\d{3,}$`
fn finding_id(s: &str) -> bool {
    s.strip_prefix("F-")
        .and_then(|r| r.rsplit_once('-'))
        .is_some_and(|(a, n)| lower_dash(a) && n.len() >= 3 && digits(n))
}
/// `^[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+$`
fn repo(s: &str) -> bool {
    let part = |p: &str| {
        !p.is_empty()
            && p.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"_.-".contains(&b))
    };
    s.split_once('/').is_some_and(|(a, b)| part(a) && part(b))
}

const TASK_REQUIRED: &[&str] = &[
    "id", "project", "title", "kind", "state", "autonomy", "created", "updated",
];
const TASK_PROPS: &[(&str, Check)] = &[
    ("id", |v| str_is(v, task_id)),
    ("project", is_str),
    ("title", is_str),
    ("kind", |v| one_of(v, &["dev", "research", "pipeline"])),
    ("state", |v| {
        one_of(
            v,
            &[
                "queued",
                "running",
                "blocked",
                "stalled",
                "awaiting_approval",
                "done",
                "failed",
                "cancelled",
            ],
        )
    }),
    ("autonomy", |v| one_of(v, &["plan", "commit", "pr"])),
    ("branch", |v| null_or(v, any)),
    ("worktree", |v| null_or(v, any)),
    ("session_id", |v| null_or(v, any)),
    ("created", |v| str_is(v, date_time)),
    ("updated", |v| str_is(v, date_time)),
    ("error", |v| null_or(v, any)),
    ("digested", |v| null_or(v, date_time)),
    ("role", |v| null_or(v, any)),
    ("parent", |v| null_or(v, task_id)),
    ("depends_on", |v| str_array(v, task_id)),
    ("phase", |v| null_or(v, any)),
    ("report_file", |v| null_or(v, any)),
    ("model", |v| {
        null_or(v, |s| ["haiku", "sonnet", "opus"].contains(&s))
    }),
    ("model_reason", |v| null_or(v, any)),
    ("machine", |v| null_or(v, slug_lower)),
    ("machine_reserved", |v| null_or(v, date_time)),
    ("launch_op", |v| null_or(v, |s| !s.is_empty())),
    ("experiment", |v| match v {
        Value::Null => true,
        Value::Obj(o) => object(
            o,
            "experiment",
            &["ponytail"],
            &[("ponytail", |v| one_of(v, &["on", "off"]))],
        )
        .is_ok(),
        _ => false,
    }),
    ("last_green_gate", |v| match v {
        Value::Null => true,
        Value::Obj(o) => object(
            o,
            "last_green_gate",
            &["head", "target", "at"],
            &[
                ("head", |v| {
                    str_is(v, |s| {
                        s.len() == 40
                            && s.bytes()
                                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
                    })
                }),
                ("target", |v| one_of(v, &["task", "integration"])),
                ("at", is_str),
            ],
        )
        .is_ok(),
        _ => false,
    }),
    ("released_ops", |v| {
        match v {
        Value::Null => true,
        Value::Arr(a) => a.iter().all(|x| {
            matches!(x, Value::Obj(o) if object(o, "released_ops", &["machine", "op"], &[("machine", nonempty), ("op", nonempty)]).is_ok())
        }),
        _ => false,
    }
    }),
];

/// Ajv'nin geçirdiği görev → Ok; diğer her şey `Defer::Schema(<dosya adı ya da alan>)`.
pub fn validate_task(data: &Obj) -> Result<(), Defer> {
    check_dates(
        data,
        "task",
        &["created", "updated", "digested", "machine_reserved"],
    )?;
    object(data, "task", TASK_REQUIRED, TASK_PROPS)?;
    // if model === "opus" then model_reason: string, minLength 1 (ajv ucs2length: boş değil yeter)
    if matches!(data.get("model"), Some(Value::Str(m)) if m == "opus")
        && !data.get("model_reason").is_some_and(nonempty)
    {
        return Err(fail("task: opus için model_reason"));
    }
    Ok(())
}

pub fn validate_finding(data: &Obj) -> Result<(), Defer> {
    check_dates(data, "finding", &["created", "updated", "fixed"])?;
    object(
        data,
        "finding",
        &[
            "id",
            "project",
            "severity",
            "state",
            "source_task",
            "title",
            "created",
            "updated",
        ],
        &[
            ("id", |v| str_is(v, finding_id)),
            ("project", |v| str_is(v, lower_dash)),
            ("severity", |v| {
                one_of(v, &["kritik", "yüksek", "orta", "düşük", "bilgi"])
            }),
            ("state", |v| {
                one_of(v, &["open", "deferred", "fixed", "wontfix"])
            }),
            ("source_task", |v| str_is(v, task_id)),
            ("title", nonempty),
            ("fixed_by", |v| null_or(v, task_id)),
            ("created", |v| str_is(v, date_time)),
            ("updated", |v| str_is(v, date_time)),
            ("fixed", |v| null_or(v, date_time)),
        ],
    )
}

pub fn validate_project(data: &Obj) -> Result<(), Defer> {
    check_dates(data, "project", &["last_activity", "last_scanned"])?;
    object(
        data,
        "project",
        &[
            "slug",
            "name",
            "path",
            "stack",
            "status",
            "autonomy",
            "last_activity",
            "last_scanned",
        ],
        &[
            ("slug", |v| str_is(v, project_slug)),
            ("name", is_str),
            ("path", is_str),
            ("stack", |v| str_array(v, any)),
            ("status", |v| one_of(v, &["active", "paused", "archived"])),
            ("autonomy", |v| one_of(v, &["plan", "commit", "pr"])),
            ("repo", |v| str_is(v, repo)),
            ("default_branch", nonempty),
            ("exposure", |v| one_of(v, &["local", "network", "internet"])),
            ("gate", nonempty),
            ("skills", |v| str_array(v, |s| !s.is_empty())),
            ("machines", |v| match v {
                Value::Arr(a) => {
                    !a.is_empty()
                        && a.iter().all(|x| str_is(x, slug_lower))
                        && a.iter().enumerate().all(|(i, x)| !a[..i].contains(x))
                }
                _ => false,
            }),
            ("local_only", |v| matches!(v, Value::Bool(_))),
            ("local_only_reason", is_str),
            ("last_activity", |v| null_or(v, date_time)),
            ("last_scanned", |v| null_or(v, date_time)),
        ],
    )
}

pub fn validate_role(data: &Obj) -> Result<(), Defer> {
    object(
        data,
        "role",
        &["slug", "title", "kind", "summary"],
        &[
            ("slug", |v| str_is(v, slug_lower)),
            ("title", |v| {
                str_is(v, |s| !s.is_empty() && !s.contains('"'))
            }),
            ("kind", |v| one_of(v, &["advisory", "executor"])),
            ("summary", nonempty),
            ("skills", |v| {
                str_array(v, |s| !s.is_empty() && !s.contains(['"', '`']))
            }),
            ("model", |v| {
                str_is(v, |s| {
                    s.as_bytes().first().is_some_and(u8::is_ascii_alphanumeric)
                        && s.bytes()
                            .all(|b| b.is_ascii_alphanumeric() || b"._[]-".contains(&b))
                })
            }),
        ],
    )
}

/// İç içe `additionalProperties: false` nesnesi.
fn sub(v: &Value, required: &[&str], props: &[(&str, Check)]) -> bool {
    matches!(v, Value::Obj(o) if object(o, "config", required, props).is_ok())
}
/// `type: number, exclusiveMinimum: 0` (kayan nokta JSON alt kümesinde yok → parse defer eder)
fn positive(v: &Value) -> bool {
    matches!(v, Value::Int(n) if *n > 0)
}
fn arr_of(v: &Value, f: fn(&Value) -> bool) -> bool {
    matches!(v, Value::Arr(a) if a.iter().all(f))
}
/// `^([0-9]+(\.[0-9]+)?[kKmM]?)?$`
fn auto_compact(s: &str) -> bool {
    let body = s.strip_suffix(['k', 'K', 'm', 'M']).unwrap_or(s);
    let (int, frac) = match body.split_once('.') {
        Some((i, f)) => (i, Some(f)),
        None => (body, None),
    };
    s.is_empty() || (digits(int) && frac.is_none_or(digits))
}
/// `^https?://\S+$` — ASCII dışı her şey ret (ajv `\S` Unicode boşluklarını da dışlar; emin olunamayan → defer)
fn agent_url(s: &str) -> bool {
    s.strip_prefix("https://")
        .or_else(|| s.strip_prefix("http://"))
        .is_some_and(|r| {
            !r.is_empty()
                && r.bytes()
                    .all(|b| b.is_ascii() && !b" \t\n\r\x0b\x0c".contains(&b))
        })
}
/// `^[A-Za-z0-9][A-Za-z0-9.-]*$`
fn host(s: &str) -> bool {
    s.as_bytes().first().is_some_and(u8::is_ascii_alphanumeric)
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-')
}
/// `^[A-Za-z_][A-Za-z0-9_]*$`
fn env_name(s: &str) -> bool {
    s.as_bytes()
        .first()
        .is_some_and(|b| b.is_ascii_alphabetic() || *b == b'_')
        && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}
fn server(v: &Value) -> bool {
    sub(
        v,
        &["id", "agent_url", "project"],
        &[
            ("id", |v| str_is(v, project_slug)),
            ("agent_url", |v| str_is(v, agent_url)),
            ("project", nonempty),
            ("capacity_file", nonempty),
        ],
    )
}
fn machine(v: &Value) -> bool {
    sub(
        v,
        &["name", "os", "agent"],
        &[
            ("name", |v| str_is(v, slug_lower)),
            ("os", |v| one_of(v, &["win32", "darwin", "linux"])),
            ("agent", |v| {
                sub(
                    v,
                    &["port"],
                    &[
                        ("host", |v| str_is(v, host)),
                        (
                            "port",
                            |v| matches!(v, Value::Int(p) if (1024..=65535).contains(p)),
                        ),
                        ("bind", |v| str_is(v, host)),
                    ],
                )
            }),
            ("maxParallel", |v| matches!(v, Value::Int(n) if *n >= 1)),
            ("worktreeDir", nonempty),
            ("roots", |v| str_array(v, |s| !s.is_empty())),
            ("kbDir", nonempty),
            ("gateEnv", |v| {
                matches!(v, Value::Obj(o) if o.0.iter().all(|(_, e)| matches!(e,
                    Value::Obj(vars) if vars.0.iter().all(|(k, x)| env_name(k) && is_str(x)))))
            }),
        ],
    )
}

/// `schemas/config.schema.json`; `data` = `{...defaultConfig(), ...katmanlar}` (çağıran birleştirir).
pub fn validate_config(data: &Obj) -> Result<(), Defer> {
    object(
        data,
        "config",
        &[
            "roots",
            "ignore",
            "defaultAutonomy",
            "staleAfterHours",
            "launcher",
            "worktreeDir",
            "projects",
        ],
        &[
            ("roots", |v| str_array(v, any)),
            ("ignore", |v| str_array(v, any)),
            ("defaultAutonomy", |v| one_of(v, &["plan", "commit", "pr"])),
            ("staleAfterHours", positive),
            ("workerSilentMinutes", positive),
            ("minFreeDiskGb", positive),
            ("hunterPath", nonempty),
            ("maxParallel", |v| matches!(v, Value::Int(n) if *n >= 1)),
            ("launcher", |v| {
                one_of(
                    v,
                    &["auto", "wt", "powershell", "cloud", "tmux", "terminal"],
                )
            }),
            ("worktreeDir", is_str),
            ("cloudKb", |v| one_of(v, &["readonly", "inline"])),
            ("experiments", |v| {
                sub(v, &[], &[("ponytail", |v| one_of(v, &["ab"]))])
            }),
            ("workerAutoCompact", |v| str_is(v, auto_compact)),
            ("memoryDirs", |v| str_array(v, |s| !s.is_empty())),
            ("kbDir", nonempty),
            ("kbRepo", |v| str_is(v, repo)),
            ("monitor", |v| {
                sub(v, &["servers"], &[("servers", |v| arr_of(v, server))])
            }),
            ("brain", |v| str_is(v, slug_lower)),
            ("consoles", |v| {
                arr_of(v, |c| {
                    sub(c, &["name"], &[("name", |v| str_is(v, slug_lower))])
                })
            }),
            ("machines", |v| {
                matches!(v, Value::Arr(a) if !a.is_empty()) && arr_of(v, machine)
            }),
            ("projects", |v| {
                matches!(v, Value::Obj(o) if o.0.iter().all(|(_, p)|
                    sub(p, &[], &[("autonomy", |v| one_of(v, &["plan", "commit", "pr"]))])))
            }),
        ],
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn task_schema_is_pinned() {
        let raw = std::fs::read(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../schemas/task.schema.json"
        ))
        .expect("şema okunamadı");
        assert_eq!(
            fnv1a64(&raw),
            TASK_SCHEMA_FNV1A64,
            "schemas/task.schema.json değişti: schema.rs doğrulayıcısını güncelle, sonra sabiti (sözleşme değişikliği)"
        );
    }

    #[test]
    fn other_schemas_are_pinned() {
        for (kind, pin) in PINS {
            let raw = std::fs::read(format!(
                "{}/../../schemas/{kind}.schema.json",
                env!("CARGO_MANIFEST_DIR")
            ))
            .unwrap();
            assert_eq!(
                fnv1a64(&raw),
                *pin,
                "schemas/{kind}.schema.json değişti: doğrulayıcıyı güncelle, sonra sabiti"
            );
        }
    }

    #[test]
    fn check_pin_defers_on_changed_or_missing_schema() {
        let dir = std::env::temp_dir().join(format!("vlad-read-schema-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("task.schema.json"), "{}").unwrap();
        assert_eq!(check_pin(&dir, "task").unwrap_err().code(), "schema");
        assert_eq!(check_pin(&dir, "role").unwrap_err().code(), "schema");
        let real = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../schemas");
        for (kind, _) in PINS {
            check_pin(&real, kind).unwrap();
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// ajv-formats date-time tarihi `/t|\s/i` ile böler: JS `\s` (sekme, NBSP, U+2003, U+3000, U+FEFF…) ayıraç olabilir.
    /// Tarih biçimiyle başlayan G dışı her değer belirsizdir (review T20261128-22: bulgu sessizce atlanıyordu).
    #[test]
    fn unsure_date_covers_unicode_space_separator() {
        for s in [
            "2026-11-28\u{a0}10:00:00+03:00",
            "2026-11-28\t10:00:00+03:00",
            "2026-11-28\u{2003}10:00:00+03:00",
            "2026-11-28\u{3000}10:00:00Z",
            "2026-11-28\u{feff}10:00:00Z",
            "2026-11-28 15:15:26Z",
        ] {
            assert!(unsure_date(s), "{s:?}");
        }
        for s in ["2026-11-28T10:00:00+03:00", "dün", "2026/11/28 10:00:00"] {
            assert!(!unsure_date(s), "{s:?}");
        }
    }

    /// ajv (+ajv-formats) sonuçları: test/vlad-read/gen-schema-vectors.mjs. Rust Ok ⇒ ajv geçerli; ajv geçerli ama Rust Err
    /// yalnız G dışı (ajv'nin kabul ettiği) tarih içeren veride serbest.
    #[test]
    fn vectors_agree_with_ajv() {
        use crate::json::{parse, stringify, Value};
        const OUT_OF_G: [&str; 6] = [
            "2026-11-28t15:15:26z",
            "2026-11-28 15:15:26Z",
            "2016-12-31T23:59:60Z",
            "2026-11-28T15:15:26.1234Z",
            "2026-11-28T15:15:26+0300",
            "2026-11-28T15:15:26+03\"",
        ];
        let Value::Arr(cases) = parse(include_str!("../testdata/schema-vectors.json")).unwrap()
        else {
            panic!()
        };
        let mut agree_ok = 0;
        let mut agree_config = 0;
        let mut unsure = 0;
        for c in &cases {
            let Value::Obj(c) = c else { panic!() };
            let (Some(Value::Str(kind)), Some(Value::Obj(data)), Some(Value::Bool(ok))) =
                (c.get("kind"), c.get("data"), c.get("ok"))
            else {
                panic!()
            };
            let got = match kind.as_str() {
                "task" => validate_task(data),
                "finding" => validate_finding(data),
                "project" => validate_project(data),
                "role" => validate_role(data),
                "config" => {
                    if *ok {
                        agree_config += 1;
                    }
                    validate_config(data)
                }
                _ => panic!("{kind}"),
            };
            let shown = stringify(&Value::Obj(data.clone()));
            match (got, ok) {
                (Ok(()), true) => agree_ok += 1,
                (Ok(()), false) => panic!("Rust geçirdi, ajv reddetti: {kind} {shown}"),
                // `schema` = kesin ret (çağıran TS gibi atlayabilir); ajv'nin geçirdiği G dışı tarih yalnız `time` olabilir
                (Err(e), true) => {
                    assert_eq!(
                        e.code(),
                        "time",
                        "ajv geçirdi, Rust kesin reddetti: {kind} {shown}"
                    );
                    assert!(
                        OUT_OF_G.iter().any(|d| shown.contains(d)),
                        "ajv geçirdi, Rust reddetti: {kind} {shown}"
                    );
                    unsure += 1;
                }
                (Err(e), false) => {
                    assert!(matches!(e.code(), "schema" | "time"), "{kind} {shown}");
                }
            }
        }
        assert!(unsure > 0, "G dışı tarih vektörü time ile defer etmeli");
        assert!(agree_ok > 750, "geçerli eşleşme {agree_ok}");
        assert!(agree_config > 150, "config geçerli vektör {agree_config}");
    }

    #[test]
    fn fnv_known_vectors() {
        assert_eq!(fnv1a64(b""), 0xcbf29ce484222325);
        assert_eq!(fnv1a64(b"a"), 0xaf63dc4c8601ec8c);
    }
}
