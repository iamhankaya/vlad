//! Desteklenen argv alt kümesi — SÖZLEŞME (T20261128-20). argv `vlad` CLI ile aynıdır (eklentide yalnız önek değişir:
//! `node <home>/dist/cli.js` → `<home>/dist/bin/vlad-read`). Bu modül TAMDIR (uygulama fazı değiştirmez, yalnız genişletme
//! sözleşme değişikliğidir → `vlad task ask`).
//!
//! Desteklenen biçimler (sıra serbest, her bayrak `--ad değer` ya da `--ad=değer`; yinelenen değerli bayrakta son kazanır —
//! commander davranışı):
//! - `task list --json [--state a,b] [--project <slug>] [--parent <id>] [--undigested] [--limit <n>]`
//! - `task idle --json [--minutes <n>]` (varsayılan 30)
//! - `status --json --no-mark`
//!
//! Defer (`Defer::Argv`) — çıktıyı TS üretir:
//! - başka alt komut, konumsal argüman, `--`, kısa bayrak (`-h`), `--help`, bilinmeyen bayrak;
//! - `--json` yok; `--full`, `--fields`; status'ta `--summary`, `--hook` ya da `--no-mark` yok (işaretleme = yazma yolu);
//! - boolean bayrakta `=değer`; değerli bayrağın değeri eksik, boş ya da `-` ile başlıyor;
//! - `--limit` `^[1-9][0-9]{0,14}$` değil (ör. `0`, `05`, `1.5`; TS hata/sayı dönüşümü ona kalır);
//! - `--minutes` `^(0|[1-9][0-9]{0,14})$` değil;
//! - UTF-8 olmayan argv (main.rs).

use crate::defer::Defer;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TaskListArgs {
    /// `--state` virgülle bölünmüş, ham (TS `split(",")`: boş öğeler korunur). `--undigested` varsa yok sayılır.
    pub state: Option<Vec<String>>,
    pub project: Option<String>,
    pub parent: Option<String>,
    pub undigested: bool,
    /// en yeni n görev (`tasks.slice(-n)`)
    pub limit: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Invocation {
    TaskList(TaskListArgs),
    /// `minutes` JSON çıktısında sayı olarak yazılır (`{"minutes":30,...}`).
    TaskIdle {
        minutes: u64,
    },
    /// `status --json --no-mark`
    Status,
}

fn argv_err(s: impl Into<String>) -> Defer {
    Defer::Argv(s.into())
}

/// Bir bayrağı `(ad, satır içi değer)` olarak ayırır; `--` ile başlamayan her şey konumsaldır → defer.
fn split_flag(a: &str) -> Result<(&str, Option<&str>), Defer> {
    if a == "--" || !a.starts_with("--") {
        return Err(argv_err(format!("desteklenmeyen argüman: {a}")));
    }
    Ok(match a.find('=') {
        Some(i) => (&a[..i], Some(&a[i + 1..])),
        None => (a, None),
    })
}

/// Değerli bayrağın değeri: satır içi ya da sonraki argüman; eksik/boş/`-` ile başlayan → defer.
fn take_value<'a>(
    name: &str,
    inline: Option<&'a str>,
    rest: &mut std::slice::Iter<'a, String>,
) -> Result<&'a str, Defer> {
    let v = match inline {
        Some(v) => v,
        None => rest
            .next()
            .map(String::as_str)
            .ok_or_else(|| argv_err(format!("{name} değeri yok")))?,
    };
    if v.is_empty() || v.starts_with('-') {
        return Err(argv_err(format!("{name} değeri desteklenmiyor: {v:?}")));
    }
    Ok(v)
}

fn no_inline(name: &str, inline: Option<&str>) -> Result<(), Defer> {
    match inline {
        Some(_) => Err(argv_err(format!("{name}=… desteklenmiyor"))),
        None => Ok(()),
    }
}

fn is_digits(v: &str, max: usize) -> bool {
    !v.is_empty() && v.len() <= max && v.bytes().all(|b| b.is_ascii_digit())
}

/// argv (program adı hariç) → desteklenen çağrı ya da defer.
pub fn parse(args: &[String]) -> Result<Invocation, Defer> {
    let (head, tail): (&[String], &[String]) = match args {
        [a, b, ..] if a == "task" && (b == "list" || b == "idle") => (&args[..2], &args[2..]),
        [a, ..] if a == "status" => (&args[..1], &args[1..]),
        _ => {
            return Err(argv_err(format!(
                "desteklenmeyen komut: {}",
                args.join(" ")
            )))
        }
    };
    let mut json = false;
    let mut it = tail.iter();
    match head.last().map(String::as_str) {
        Some("list") => {
            let mut o = TaskListArgs::default();
            while let Some(a) = it.next() {
                let (name, inline) = split_flag(a)?;
                match name {
                    "--json" => {
                        no_inline(name, inline)?;
                        json = true;
                    }
                    "--undigested" => {
                        no_inline(name, inline)?;
                        o.undigested = true;
                    }
                    "--state" => {
                        o.state = Some(
                            take_value(name, inline, &mut it)?
                                .split(',')
                                .map(String::from)
                                .collect(),
                        )
                    }
                    "--project" => o.project = Some(take_value(name, inline, &mut it)?.to_string()),
                    "--parent" => o.parent = Some(take_value(name, inline, &mut it)?.to_string()),
                    "--limit" => {
                        let v = take_value(name, inline, &mut it)?;
                        if !is_digits(v, 15) || v.starts_with('0') {
                            return Err(argv_err(format!("--limit desteklenmiyor: {v}")));
                        }
                        o.limit = Some(
                            v.parse()
                                .map_err(|_| argv_err(format!("--limit desteklenmiyor: {v}")))?,
                        );
                    }
                    _ => return Err(argv_err(format!("desteklenmeyen bayrak: {name}"))),
                }
            }
            if !json {
                return Err(argv_err("--json yok"));
            }
            Ok(Invocation::TaskList(o))
        }
        Some("idle") => {
            let mut minutes: u64 = 30;
            while let Some(a) = it.next() {
                let (name, inline) = split_flag(a)?;
                match name {
                    "--json" => {
                        no_inline(name, inline)?;
                        json = true;
                    }
                    "--minutes" => {
                        let v = take_value(name, inline, &mut it)?;
                        if !is_digits(v, 15) || (v.len() > 1 && v.starts_with('0')) {
                            return Err(argv_err(format!("--minutes desteklenmiyor: {v}")));
                        }
                        minutes = v
                            .parse()
                            .map_err(|_| argv_err(format!("--minutes desteklenmiyor: {v}")))?;
                    }
                    _ => return Err(argv_err(format!("desteklenmeyen bayrak: {name}"))),
                }
            }
            if !json {
                return Err(argv_err("--json yok"));
            }
            Ok(Invocation::TaskIdle { minutes })
        }
        _ => {
            let mut no_mark = false;
            for a in it {
                let (name, inline) = split_flag(a)?;
                match name {
                    "--json" => {
                        no_inline(name, inline)?;
                        json = true;
                    }
                    "--no-mark" => {
                        no_inline(name, inline)?;
                        no_mark = true;
                    }
                    _ => return Err(argv_err(format!("desteklenmeyen bayrak: {name}"))),
                }
            }
            if !json {
                return Err(argv_err("--json yok"));
            }
            if !no_mark {
                return Err(argv_err(
                    "--no-mark yok (işaretlemeli status yazma yoludur)",
                ));
            }
            Ok(Invocation::Status)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(s: &str) -> Result<Invocation, Defer> {
        let v: Vec<String> = s
            .split(' ')
            .filter(|x| !x.is_empty())
            .map(String::from)
            .collect();
        parse(&v)
    }
    fn deferred(s: &str) {
        match p(s) {
            Err(Defer::Argv(_)) => {}
            other => panic!("{s:?} defer etmeliydi: {other:?}"),
        }
    }

    #[test]
    fn task_list_supported_shapes() {
        assert_eq!(
            p("task list --json"),
            Ok(Invocation::TaskList(TaskListArgs::default()))
        );
        assert_eq!(
            p("task list --parent T20261128-18 --json"),
            Ok(Invocation::TaskList(TaskListArgs {
                parent: Some("T20261128-18".into()),
                ..Default::default()
            }))
        );
        assert_eq!(
            p("task list --json --state=running,,blocked --project vlad --undigested --limit 5"),
            Ok(Invocation::TaskList(TaskListArgs {
                state: Some(vec!["running".into(), "".into(), "blocked".into()]),
                project: Some("vlad".into()),
                parent: None,
                undigested: true,
                limit: Some(5),
            }))
        );
        // yinelenen değerli bayrak: son kazanır (commander)
        assert_eq!(
            p("task list --json --project a --project b"),
            Ok(Invocation::TaskList(TaskListArgs {
                project: Some("b".into()),
                ..Default::default()
            }))
        );
    }

    #[test]
    fn task_idle_supported_shapes() {
        assert_eq!(
            p("task idle --json"),
            Ok(Invocation::TaskIdle { minutes: 30 })
        );
        assert_eq!(
            p("task idle --minutes 0 --json"),
            Ok(Invocation::TaskIdle { minutes: 0 })
        );
        assert_eq!(
            p("task idle --json --minutes=45"),
            Ok(Invocation::TaskIdle { minutes: 45 })
        );
    }

    #[test]
    fn status_supported_shape() {
        assert_eq!(p("status --json --no-mark"), Ok(Invocation::Status));
        assert_eq!(p("status --no-mark --json"), Ok(Invocation::Status));
    }

    #[test]
    fn everything_else_defers() {
        for s in [
            "",
            "task",
            "task get T1 --json",
            "decision list --all --json",
            "--json status --no-mark",
            "task list",
            "task list --json --full",
            "task list --json --fields id,state",
            "task list --json --limit 0",
            "task list --json --limit 05",
            "task list --json --limit 1.5",
            "task list --json --limit",
            "task list --json --state",
            "task list --json --state --json",
            "task list --json --project=",
            "task list --json=1",
            "task list --json extra",
            "task list --json -h",
            "task list --json --help",
            "task list --json --",
            "task list --json --undigested=yes",
            "task idle",
            "task idle --json --minutes 2.5",
            "task idle --json --minutes -1",
            "task idle --json --minutes 07",
            "task idle --json --parent X",
            "status",
            "status --json",
            "status --no-mark",
            "status --json --no-mark --summary",
            "status --json --no-mark --hook",
            "status --json --no-mark=1",
            "status --json --mark",
        ] {
            deferred(s);
        }
    }
}
