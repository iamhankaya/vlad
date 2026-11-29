//! Defer (fail-safe) protokolü — SÖZLEŞME (T20261128-20). Değişmez noktalar:
//!
//! 1. İkili desteklenen alt kümenin dışındaki HER durumda kendi argv'siyle `node <kod>/dist/cli.js <argv…>` çalıştırır
//!    (`<kod>` = ikilinin `<kod>/dist/bin/` konumu; `VLAD_HOME` veri kökü olabilir, cli.js'i belirlemez);
//!    çıktı tanım gereği TS'inkidir. Ortam olduğu gibi devredilir. Unix'te `exec` (süreç yerini node'a bırakır), Windows'ta spawn + stdio miras +
//!    çocuğun çıkış kodu. node yolu: `VLAD_READ_NODE` ?? `node` (PATH).
//! 2. `VLAD_READ_TRACE=1` → defer'den hemen önce stderr'e TEK satır: `vlad-read defer: <code>` ya da
//!    `vlad-read defer: <code>: <ayrıntı>`. Başka hiçbir durumda stderr'e yazılmaz (TS stderr'i ile karışmasın).
//! 3. `<code>` kümesi `Defer::CODES` ile `native/vlad-read/contract.json` `defer.codes` aynıdır (iki yönlü test:
//!    cargo `codes_match_contract_json`, vitest `test/vlad-read/contract.test.ts`). Kod eklemek sözleşme değişikliğidir.
//! 4. node çalıştırılamazsa (ENOENT vb.) stderr'e `vlad-read: node çalıştırılamadı: <hata>` ve çıkış 127; eklenti bu
//!    durumda kendi node yoluna düşer (claude-mods görevi).
//! 5. Defer kararı stdout'a tek bayt yazılmadan verilir: komutlar çıktıyı bellekte kurar, yalnız başarılı sonuç
//!    yazdırılır. Yarım çıktı + defer olamaz.

use std::ffi::OsString;
use std::path::Path;

/// Neden node yoluna düşüldü. `code()` dizgileri sözleşmedir (trace satırı, testler).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Defer {
    /// Bilinmeyen alt komut/seçenek, `--json` yok, `--full`/`--fields`, `--summary`/`--hook`, işaretlemeli status,
    /// desteklenmeyen değer biçimi (`--limit 0`, `--minutes 2.5`, `-` ile başlayan değer), UTF-8 olmayan argv.
    Argv(String),
    /// Çok makine: config'te `machines` var ve bu makine beyin değil ya da kimlik belirsiz (TS `forwardIfWorker` /
    /// `workerState` yolu korunur).
    Forward(String),
    /// Config katmanları (vlad.config.json + vlad.config.local.json) okunamadı/ayrıştırılamadı ya da desteklenmeyen biçim.
    Config(String),
    /// Açık kb dizini (VLAD_KB_DIR / kbDir) yok: TS `kbPaths` hata verir.
    Kb(String),
    /// Okuma hatası (ENOENT yarışı, EACCES, EISDIR…): TS bunları `warnings`'e ya da hataya çevirir.
    Io(String),
    /// Geçersiz UTF-8 (TS U+FFFD ile okur; eşlik garanti edilemez).
    Utf8(String),
    /// Kayıt yolunda sembolik bağ (TS `readText` reddeder → uyarı).
    Symlink(String),
    /// Frontmatter 1. ve 2. katmanın dışında (anchor, tag, flow koleksiyonu, block scalar, float/hex/oktal…).
    Yaml(String),
    /// Görev şemaya uymuyor (TS ajv iletisini `warnings`'e yazar; metni TS üretir).
    Schema(String),
    /// `Date.parse` alt kümesi dışında tarih (`updated`, mode/lint zaman damgaları).
    Time(String),
    /// Rol dosyası okunamıyor/belirsiz (`modelInfo` TS davranışı birebir taşınamıyor).
    Role(String),
    /// Mode: imzalı gece penceresi var ya da belirteç durumu (keyState) kesin belirlenemedi.
    Mode(String),
    /// diskWarning: boş alan eşiğin altında (TS git taraması yapar) ya da ölçülemedi ama TS ölçebilir.
    Disk(String),
    /// emulatorWarning: süreç listesinde emülatör adayı var ya da `ps` okunamadı.
    Emulator(String),
    /// inbox/findings/pending/lint önbelleği/proje kartı gibi yan kayıtlarda eşliği garanti edilemeyen içerik.
    Record(String),
    /// catch_unwind ile yakalanan panik.
    Panic(String),
    /// Sözleşme fazı iskeleti: gövde henüz yazılmadı (uygulama fazı T20261128-22 kaldırır).
    NotImplemented(&'static str),
}

impl Defer {
    /// Sözleşmedeki tüm kodlar (sıra önemsiz; küme `contract.json` `defer.codes` ile aynı).
    pub const CODES: [&'static str; 18] = [
        "argv",
        "forward",
        "config",
        "kb",
        "io",
        "utf8",
        "symlink",
        "yaml",
        "schema",
        "time",
        "role",
        "mode",
        "disk",
        "emulator",
        "record",
        "panic",
        "not_implemented",
        "node",
    ];

    pub fn code(&self) -> &'static str {
        match self {
            Defer::Argv(_) => "argv",
            Defer::Forward(_) => "forward",
            Defer::Config(_) => "config",
            Defer::Kb(_) => "kb",
            Defer::Io(_) => "io",
            Defer::Utf8(_) => "utf8",
            Defer::Symlink(_) => "symlink",
            Defer::Yaml(_) => "yaml",
            Defer::Schema(_) => "schema",
            Defer::Time(_) => "time",
            Defer::Role(_) => "role",
            Defer::Mode(_) => "mode",
            Defer::Disk(_) => "disk",
            Defer::Emulator(_) => "emulator",
            Defer::Record(_) => "record",
            Defer::Panic(_) => "panic",
            Defer::NotImplemented(_) => "not_implemented",
        }
    }

    pub fn detail(&self) -> &str {
        match self {
            Defer::NotImplemented(s) => s,
            Defer::Argv(s)
            | Defer::Forward(s)
            | Defer::Config(s)
            | Defer::Kb(s)
            | Defer::Io(s)
            | Defer::Utf8(s)
            | Defer::Symlink(s)
            | Defer::Yaml(s)
            | Defer::Schema(s)
            | Defer::Time(s)
            | Defer::Role(s)
            | Defer::Mode(s)
            | Defer::Disk(s)
            | Defer::Emulator(s)
            | Defer::Record(s)
            | Defer::Panic(s) => s,
        }
    }

    /// Trace satırı (sonda `\n` yok): `vlad-read defer: <code>[: <ayrıntı>]`.
    /// Tek satır garantisi: ayrıntıdaki denetim karakterleri (argv'deki `\n`, panik iletisi) `\u{..}` kaçışına döner.
    pub fn trace_line(&self) -> String {
        let d: String = self
            .detail()
            .chars()
            .flat_map(|c| -> Box<dyn Iterator<Item = char>> {
                if c.is_control() {
                    Box::new(c.escape_unicode())
                } else {
                    Box::new(std::iter::once(c))
                }
            })
            .collect();
        if d.is_empty() {
            format!("vlad-read defer: {}", self.code())
        } else {
            format!("vlad-read defer: {}: {}", self.code(), d)
        }
    }
}

/// `node` çalıştırılamadığında (kod "node" yalnız bu iletinin ve 127 çıkışının adıdır; `Defer` varyantı değildir).
pub const NODE_FAIL_EXIT: i32 = 127;

/// node yoluna düşer. Unix'te dönmez (exec); Windows'ta ya da exec hatasında çıkış kodunu döndürür.
/// `node`: `VLAD_READ_NODE` ?? "node"; `cli`: `<home>/dist/cli.js`; `args`: ikiliye gelen argv (program adı hariç), aynen.
pub fn exec_node(node: &OsString, cli: &Path, args: &[OsString]) -> i32 {
    let mut cmd = std::process::Command::new(node);
    cmd.arg(cli).args(args);
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        let e = cmd.exec(); // yalnız hata durumunda döner
        eprintln!("vlad-read: node çalıştırılamadı: {e}");
        NODE_FAIL_EXIT
    }
    #[cfg(not(unix))]
    {
        match cmd.status() {
            Ok(s) => s.code().unwrap_or(1),
            Err(e) => {
                eprintln!("vlad-read: node çalıştırılamadı: {e}");
                NODE_FAIL_EXIT
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_are_unique_and_cover_variants() {
        let mut c = Defer::CODES.to_vec();
        c.sort();
        c.dedup();
        assert_eq!(c.len(), Defer::CODES.len());
        let all = [
            Defer::Argv(String::new()),
            Defer::Forward(String::new()),
            Defer::Config(String::new()),
            Defer::Kb(String::new()),
            Defer::Io(String::new()),
            Defer::Utf8(String::new()),
            Defer::Symlink(String::new()),
            Defer::Yaml(String::new()),
            Defer::Schema(String::new()),
            Defer::Time(String::new()),
            Defer::Role(String::new()),
            Defer::Mode(String::new()),
            Defer::Disk(String::new()),
            Defer::Emulator(String::new()),
            Defer::Record(String::new()),
            Defer::Panic(String::new()),
            Defer::NotImplemented(""),
        ];
        for d in &all {
            assert!(Defer::CODES.contains(&d.code()), "{}", d.code());
        }
        // "node" varyant değil: exec hatasının adı (contract.json'da da listelenir)
        assert_eq!(all.len() + 1, Defer::CODES.len());
    }

    #[test]
    fn codes_match_contract_json() {
        let contract = include_str!("../contract.json");
        for c in Defer::CODES {
            assert!(
                contract.contains(&format!("\"{c}\"")),
                "contract.json defer.codes içinde yok: {c}"
            );
        }
    }

    #[test]
    fn trace_line_shape() {
        assert_eq!(
            Defer::Argv("--full".into()).trace_line(),
            "vlad-read defer: argv: --full"
        );
        assert_eq!(
            Defer::Panic(String::new()).trace_line(),
            "vlad-read defer: panic"
        );
        assert_eq!(
            Defer::Argv("a\nb\r".into()).trace_line(),
            "vlad-read defer: argv: a\\u{a}b\\u{d}"
        );
        assert_eq!(
            Defer::NotImplemented("task list").trace_line(),
            "vlad-read defer: not_implemented: task list"
        );
    }
}
