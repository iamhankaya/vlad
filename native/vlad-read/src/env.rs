//! Ortam ve saat — SÖZLEŞME (T20261128-20).
//!
//! İkilinin okuduğu ortam değişkenleri yalnız bunlardır (TS CLI ile aynı anlam):
//! - `VLAD_HOME`: VLAD kökü (`src/kb/home.ts` getVladHome). Yoksa ikili konumundan: `canonicalize(exe)` (symlink çözülür,
//!   node'un ana modülü gibi) `<home>/dist/bin/vlad-read` → `<home>`; `<home>/dist/cli.js` yoksa `Defer::Config`.
//! - `VLAD_KB_DIR`: kb dizini (home'a göre çözülür; `resolveKbDir`).
//! - `VLAD_MACHINE`: makine kimliği (`selfName`; yoksa `<home>/vlad.local.json` `self`). UTF-8 değilse TS kayıplı okur
//!   (kimlik eşleşmez) — ikili `worker_state`'te `Unknown` (forward defer) döner; `vlad.local.json`'a DÜŞMEZ.
//! - `VLAD_FORWARDED`: dolu → workerState "off" (iletilmiş çağrı yerel çalışır).
//! - `VLAD_TEST_NOW`: TEST dikişi — epoch ms, yalnız `^[0-9]{1,15}$` kabul; başka her değer yok sayılır (gerçek saat).
//!   TS tarafı aynı kuralı `src/kb/test-clock.ts` `readNow()` ile uygular (task idle, status). Eşlik testleri iki tarafı aynı
//!   ana sabitler; dakika sınırı kararsızlığı böyle kapanır (spec S10).
//! - `VLAD_READ_TRACE=1`: defer nedenini stderr'e yaz (defer.rs).
//! - `VLAD_READ_NODE`: node yürütücüsü (varsayılan `node`, PATH).

use std::ffi::OsString;
use std::path::PathBuf;

/// Okunan ortamın anlık görüntüsü; testler `Env::from_pairs` ile kurar (süreç ortamına dokunmaz).
#[derive(Debug, Clone, Default)]
pub struct Env {
    pub vlad_home: Option<OsString>,
    pub vlad_kb_dir: Option<OsString>,
    /// Ham değer: UTF-8 olmayan kimlik `worker_state`'te belirsiz sayılır (yukarı bkz.).
    pub vlad_machine: Option<OsString>,
    pub vlad_forwarded: bool,
    pub test_now: Option<String>,
    pub trace: bool,
    pub node: Option<OsString>,
    /// `canonicalize(current_exe())` (symlink çözülmüş; VLAD_HOME yokken kök ve defer hedefi için).
    pub exe: Option<PathBuf>,
}

impl Env {
    pub fn from_process() -> Env {
        let s = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty());
        Env {
            vlad_home: s("VLAD_HOME"),
            vlad_kb_dir: s("VLAD_KB_DIR"),
            vlad_machine: s("VLAD_MACHINE"),
            vlad_forwarded: s("VLAD_FORWARDED").is_some(),
            test_now: s("VLAD_TEST_NOW").and_then(|v| v.into_string().ok()),
            trace: std::env::var_os("VLAD_READ_TRACE").is_some_and(|v| v == "1"),
            node: s("VLAD_READ_NODE"),
            exe: std::env::current_exe()
                .ok()
                .map(|e| std::fs::canonicalize(&e).unwrap_or(e)),
        }
    }

    /// Test kurucusu: yalnız verilen anahtarlar.
    pub fn from_pairs(pairs: &[(&str, &str)]) -> Env {
        let mut e = Env::default();
        for (k, v) in pairs {
            match *k {
                "VLAD_HOME" => e.vlad_home = Some(v.into()),
                "VLAD_KB_DIR" => e.vlad_kb_dir = Some(v.into()),
                "VLAD_MACHINE" => e.vlad_machine = Some(v.into()),
                "VLAD_FORWARDED" => e.vlad_forwarded = !v.is_empty(),
                "VLAD_TEST_NOW" => e.test_now = Some((*v).into()),
                "VLAD_READ_TRACE" => e.trace = *v == "1",
                "VLAD_READ_NODE" => e.node = Some(v.into()),
                _ => panic!("Env::from_pairs: bilinmeyen anahtar {k}"),
            }
        }
        e
    }

    /// Şimdiki zaman (epoch ms): geçerli `VLAD_TEST_NOW` ?? sistem saati.
    pub fn now_ms(&self) -> i64 {
        if let Some(ms) = self.test_now.as_deref().and_then(parse_test_now) {
            return ms;
        }
        let d = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default();
        d.as_millis() as i64
    }
}

/// `VLAD_TEST_NOW` kuralı: `^[0-9]{1,15}$` → Some(ms), başka her şey None. TS `readNow` ile aynı.
pub fn parse_test_now(v: &str) -> Option<i64> {
    if v.is_empty() || v.len() > 15 || !v.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    v.parse().ok()
}

/// `Date.parse` alt kümesi: `YYYY-MM-DDTHH:MM:SS(.f{1,3})?(Z|±HH:MM)` → epoch ms; başka biçim None (çağıran `Defer::Time`).
/// Sözleşme: kabul ettiği her girdide V8 `Date.parse` ile aynı sonucu verir; emin olmadığı girdiyi kabul etmez.
pub fn parse_iso_ms(_s: &str) -> Option<i64> {
    None // uygulama fazı (T20261128-22)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_now_accepts_only_digits() {
        assert_eq!(parse_test_now("1764338400000"), Some(1_764_338_400_000));
        assert_eq!(parse_test_now("0"), Some(0));
        for bad in [
            "",
            " 1",
            "1 ",
            "-1",
            "1e3",
            "0x10",
            "1.5",
            "1234567890123456",
            "１",
        ] {
            assert_eq!(parse_test_now(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn now_uses_test_clock_when_valid() {
        assert_eq!(Env::from_pairs(&[("VLAD_TEST_NOW", "42")]).now_ms(), 42);
        assert!(Env::from_pairs(&[("VLAD_TEST_NOW", "abc")]).now_ms() > 1_700_000_000_000);
    }
}
