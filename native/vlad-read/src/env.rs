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
//! - `VLAD_LOCAL_FILE`: yerel ayar dosyası (`src/fleet/state.ts` localFile; yalnız `self` okunur, anahtarlar okunmaz).
//! - `VLAD_NO_NATIVE=1`: TS `emulatorWarning` süreç listesine bakmaz (`src/tasks/emulators.ts`); ikili de bakmaz.
//! - `NODE_OPTIONS` `no-secret-shim.mjs` içeriyorsa (yalnız vitest çocukları, `test/support/no-secret-shim.mjs`): node'un
//!   göreceği gizli mod dizini `VLAD_TEST_SECRET_DIR || <tmpdir>/vlad-test-nosecret-child-<ppid>` olur; ikili aynı yola bakar
//!   (gerçek dizine dokunmaz, çıktı TS ile aynı kalır). Yeni yetki değil: aynı `NODE_OPTIONS` TS'i de böyle yönlendirir.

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
    pub vlad_local_file: Option<OsString>,
    pub no_native: bool,
    /// Test shim'inin node'a verdiği gizli dizin (yukarı bkz.); None = passwd ev dizini.
    pub secret_dir: Option<PathBuf>,
}

/// node `os.tmpdir()` (POSIX): TMPDIR || TMP || TEMP || "/tmp", sondaki tek `/` atılır.
fn node_tmpdir(get: &dyn Fn(&str) -> Option<OsString>) -> PathBuf {
    let t = ["TMPDIR", "TMP", "TEMP"]
        .iter()
        .find_map(|k| get(k))
        .unwrap_or_else(|| "/tmp".into());
    let s = t.to_string_lossy();
    let s = if s.len() > 1 {
        s.strip_suffix('/').unwrap_or(&s)
    } else {
        &s
    };
    PathBuf::from(s.to_string())
}

/// `no-secret-shim.mjs` kuralı (bkz. modül başlığı).
pub fn shim_secret_dir(get: &dyn Fn(&str) -> Option<OsString>, ppid: u32) -> Option<PathBuf> {
    let opts = get("NODE_OPTIONS")?;
    if !opts.to_string_lossy().contains("no-secret-shim.mjs") {
        return None;
    }
    Some(match get("VLAD_TEST_SECRET_DIR") {
        Some(d) => PathBuf::from(d),
        None => node_tmpdir(get).join(format!("vlad-test-nosecret-child-{ppid}")),
    })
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
            vlad_local_file: s("VLAD_LOCAL_FILE"),
            no_native: std::env::var_os("VLAD_NO_NATIVE").is_some_and(|v| v == "1"),
            secret_dir: shim_secret_dir(&|k| s(k), ppid()),
        }
    }

    /// Test kurucusu: yalnız verilen anahtarlar.
    #[cfg(test)]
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
                "VLAD_LOCAL_FILE" => e.vlad_local_file = Some(v.into()),
                "VLAD_NO_NATIVE" => e.no_native = *v == "1",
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

#[cfg(unix)]
fn ppid() -> u32 {
    std::os::unix::process::parent_id()
}
#[cfg(not(unix))]
fn ppid() -> u32 {
    0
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
/// Kabul edilen dilbilgisi (G): `^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}(\.\d{1,3})?(Z|[+-]\d{2}:\d{2})$`, geçerli takvim günü,
/// saat ≤ 23, dakika/saniye ≤ 59 (artık saniye yok), ofset saati ≤ 14. G'deki her girdi ajv-formats `date-time` (full) de
/// geçerlidir; şema doğrulayıcı (schema.rs) aynı fonksiyonu kullanır, G dışı tarih → defer.
pub fn parse_iso_ms(s: &str) -> Option<i64> {
    let b = s.as_bytes();
    let num = |from: usize, len: usize| -> Option<i64> {
        let part = b.get(from..from + len)?;
        if !part.iter().all(u8::is_ascii_digit) {
            return None;
        }
        Some(part.iter().fold(0i64, |n, d| n * 10 + i64::from(d - b'0')))
    };
    if b.len() < 20
        || b[4] != b'-'
        || b[7] != b'-'
        || b[10] != b'T'
        || b[13] != b':'
        || b[16] != b':'
    {
        return None;
    }
    let (y, mo, d) = (num(0, 4)?, num(5, 2)?, num(8, 2)?);
    let (h, mi, sec) = (num(11, 2)?, num(14, 2)?, num(17, 2)?);
    let mut i = 19;
    let mut ms = 0i64;
    if b[i] == b'.' {
        let start = i + 1;
        let mut end = start;
        while end < b.len() && b[end].is_ascii_digit() {
            end += 1;
        }
        let digits = end - start;
        if !(1..=3).contains(&digits) {
            return None;
        }
        ms = num(start, digits)? * [100, 10, 1][digits - 1];
        i = end;
    }
    let offset_min = match &b[i..] {
        [b'Z'] => 0,
        [sign @ (b'+' | b'-'), _, _, b':', _, _] => {
            let (oh, om) = (num(i + 1, 2)?, num(i + 4, 2)?);
            if oh > 14 || om > 59 {
                return None;
            }
            let m = oh * 60 + om;
            if *sign == b'-' {
                -m
            } else {
                m
            }
        }
        _ => return None,
    };
    if !(1..=12).contains(&mo) || d < 1 || d > days_in_month(y, mo) || h > 23 || mi > 59 || sec > 59
    {
        return None;
    }
    let days = days_from_civil(y, mo, d);
    Some((((days * 24 + h) * 60 + mi - offset_min) * 60 + sec) * 1000 + ms)
}

fn days_in_month(y: i64, m: i64) -> i64 {
    match m {
        2 if y % 4 == 0 && (y % 100 != 0 || y % 400 == 0) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// 1970-01-01'den gün sayısı (proleptik Gregoryen; H. Hinnant algoritması).
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shim_secret_dir_mirrors_node_shim() {
        let env = |pairs: &'static [(&'static str, &'static str)]| {
            move |k: &str| {
                pairs
                    .iter()
                    .find(|(a, _)| *a == k)
                    .map(|(_, v)| OsString::from(*v))
            }
        };
        assert_eq!(shim_secret_dir(&env(&[("TMPDIR", "/t/")]), 7), None);
        assert_eq!(
            shim_secret_dir(&env(&[("NODE_OPTIONS", "--max-old-space-size=99")]), 7),
            None
        );
        const SHIM: &str = "--import=file:///x/test/support/no-secret-shim.mjs";
        assert_eq!(
            shim_secret_dir(&env(&[("NODE_OPTIONS", SHIM), ("TMPDIR", "/t/")]), 7),
            Some(PathBuf::from("/t/vlad-test-nosecret-child-7"))
        );
        assert_eq!(
            shim_secret_dir(&env(&[("NODE_OPTIONS", SHIM), ("TMP", "/u")]), 7),
            Some(PathBuf::from("/u/vlad-test-nosecret-child-7"))
        );
        assert_eq!(
            shim_secret_dir(&env(&[("NODE_OPTIONS", SHIM)]), 7),
            Some(PathBuf::from("/tmp/vlad-test-nosecret-child-7"))
        );
        assert_eq!(
            shim_secret_dir(
                &env(&[("NODE_OPTIONS", SHIM), ("VLAD_TEST_SECRET_DIR", "/s")]),
                7
            ),
            Some(PathBuf::from("/s"))
        );
    }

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
    fn iso_matches_date_parse_vectors() {
        // beklenenler node `Date.parse` çıktısıdır
        for (s, ms) in [
            ("2026-11-28T18:15:26+03:00", 1_795_878_926_000),
            ("2024-02-29T00:00:00Z", 1_709_164_800_000),
            ("1970-01-01T00:00:00.5Z", 500),
            ("2026-11-28T18:15:26.123-05:30", 1_795_909_526_123),
            ("0001-01-01T00:00:00Z", -62_135_596_800_000),
            ("1969-12-31T23:59:59.999Z", -1),
        ] {
            assert_eq!(parse_iso_ms(s), Some(ms), "{s}");
        }
    }

    #[test]
    fn iso_rejects_outside_subset() {
        for bad in [
            "",
            "2026-11-28",
            "2026-11-28 18:15:26+03:00",
            "2026-11-28t18:15:26Z",
            "2026-11-28T18:15:26z",
            "2026-11-28T18:15:26",
            "2026-11-28T18:15+03:00",
            "2026-11-28T18:15:26.1234Z",
            "2026-11-28T18:15:26+0300",
            "2026-11-28T18:15:26+03",
            "2026-13-01T00:00:00Z",
            "2026-02-29T00:00:00Z",
            "2026-04-31T00:00:00Z",
            "2026-00-10T00:00:00Z",
            "2026-01-00T00:00:00Z",
            "2026-01-01T24:00:00Z",
            "2026-01-01T23:60:00Z",
            "2026-01-01T23:59:60Z",
            "2026-01-01T00:00:00+15:00",
            "2026-01-01T00:00:00+03:60",
            "+02026-01-01T00:00:00Z",
            "２026-01-01T00:00:00Z",
            " 2026-01-01T00:00:00Z",
        ] {
            assert_eq!(parse_iso_ms(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn now_uses_test_clock_when_valid() {
        assert_eq!(Env::from_pairs(&[("VLAD_TEST_NOW", "42")]).now_ms(), 42);
        assert!(Env::from_pairs(&[("VLAD_TEST_NOW", "abc")]).now_ms() > 1_700_000_000_000);
    }
}
