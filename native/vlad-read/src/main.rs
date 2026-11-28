//! vlad-read — VLAD salt okuma sıcak yolları (D-vlad-094). Sözleşme: `native/vlad-read/contract.json` +
//! `docs/superpowers/specs/2026-11-28-vlad-read-contract.md` (T20261128-20).
//!
//! Akış: argv → `cli::parse` → ortam/config/kb çözümü → `cmd::run` → stdout'a tek yazım, çıkış 0.
//! Herhangi bir adım `Defer` dönerse ya da panik olursa (catch_unwind) stdout'a hiçbir şey yazılmadan
//! `node <ikilinin dist'i>/cli.js <aynı argv>` çalışır (defer.rs). İkili kb'ye yazmaz, kilit almaz, ağa çıkmaz.

mod cli;
mod cmd;
// sözleşme dosyası (T20261128-20, değişmez): `NotImplemented` ve `CODES` yalnız testlerde kullanılır
#[cfg_attr(not(test), allow(dead_code))]
mod defer;
mod env;
mod frontmatter;
mod json;
mod kb;
mod paths;
mod schema;
mod sys;
mod task;

use defer::Defer;
use env::Env;
use std::ffi::OsString;
use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;

/// Defer'de node'a verilecek `cli.js`: İKİLİNİN YANINDAKİ derleme (`<kod>/dist/bin/vlad-read` → `<kod>/dist/cli.js`),
/// `VLAD_HOME` değil — `VLAD_HOME` veri kökü olabilir (testler, gömülü kullanım) ve TS CLI de kendi konumundan çalışır.
/// `env.exe` symlink çözülmüştür (env.rs); aday dosya yoksa son çare `VLAD_HOME/dist/cli.js`.
fn cli_js(env: &Env) -> PathBuf {
    if let Some(js) = env
        .exe
        .as_deref()
        .and_then(|e| e.parent())
        .and_then(|b| b.parent())
        .map(|dist| dist.join("cli.js"))
        .filter(|js| js.is_file())
    {
        return js;
    }
    match &env.vlad_home {
        Some(h) => PathBuf::from(h).join("dist").join("cli.js"),
        None => PathBuf::from("dist").join("cli.js"),
    }
}

/// Saf çekirdek: stdout metni ya da defer nedeni.
fn run(args: &[String], env: &Env) -> Result<String, Defer> {
    let inv = cli::parse(args)?;
    let home = paths::vlad_home(env)?;
    let cfg = paths::read_config_layers(&home)?;
    match paths::worker_state(&home, env, &cfg)? {
        paths::WorkerKind::Off | paths::WorkerKind::Brain => {}
        k => return Err(Defer::Forward(format!("{k:?}"))),
    }
    paths::check_config(&home, &cfg)?;
    let kb = paths::kb_paths(&home, env, &cfg)?;
    let ctx = cmd::Ctx {
        env: env.clone(),
        cfg,
        kb,
        now_ms: env.now_ms(),
    };
    cmd::run(&inv, &ctx)
}

fn main() -> ExitCode {
    let env = Env::from_process();
    let raw: Vec<OsString> = std::env::args_os().skip(1).collect();
    let outcome = match raw
        .iter()
        .map(|a| a.clone().into_string())
        .collect::<Result<Vec<String>, _>>()
    {
        Err(_) => Err(Defer::Argv("UTF-8 olmayan argüman".into())),
        Ok(args) => {
            let prev = std::panic::take_hook();
            std::panic::set_hook(Box::new(|_| {})); // panik iletisi stderr'e düşmesin (TS stderr'i ile karışmasın)
            let r = std::panic::catch_unwind(|| run(&args, &env));
            std::panic::set_hook(prev);
            r.unwrap_or_else(|p| {
                let msg = p
                    .downcast_ref::<&str>()
                    .map(|s| s.to_string())
                    .or_else(|| p.downcast_ref::<String>().cloned());
                Err(Defer::Panic(msg.unwrap_or_default()))
            })
        }
    };
    match outcome {
        Ok(text) => {
            let mut out = std::io::stdout().lock();
            // EPIPE vb.: TS gibi sessiz çıkış (stdout kapandıysa okuyucu yok)
            let _ = out.write_all(text.as_bytes()).and_then(|_| out.flush());
            ExitCode::SUCCESS
        }
        Err(d) => {
            if env.trace {
                eprintln!("{}", d.trace_line());
            }
            let node = env.node.clone().unwrap_or_else(|| OsString::from("node"));
            let code = defer::exec_node(&node, &cli_js(&env), &raw);
            // kırpma yok: Windows'ta negatif NTSTATUS (node çökmesi) 0'a inmesin; çocuğun kodu olduğu gibi
            std::process::exit(code)
        }
    }
}
