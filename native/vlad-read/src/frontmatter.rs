//! Frontmatter ayrıştırma — SÖZLEŞME (T20261128-20).
//!
//! İki katman; ikisi de "ya TS ile aynı ağaç ya da hiç" kuralına uyar:
//! 1. `fast`: `src/kb/frontmatter-fast.ts` fastFrontmatter'ın BİREBİR portu (aynı dilbilgisi, aynı FAIL koşulları,
//!    `ODD_CHARS`/`CORE_SPECIAL`/`PLAIN_FIRST_BAD`/`KEY_LINE`/`ITEM_LINE`). `None` = TS de hızlı yoldan düşer.
//!    Hızlı yolun ürettiği sayı yalnız `^(?:0|[1-9][0-9]{0,14})$` tamsayıdır (Int).
//! 2. `narrow`: hızlı yolun düştüğü, `yaml` (core schema) ile ayrıştırılan girdilerin DAR alt kümesi. Gerçek kb'de 1796
//!    görevin 3'ü (T20261128-19): `\\` kaçışlı çift tırnaklı değer (`tasks/T20261120-13.md`), tek düzey iç içe map
//!    (`experiment:`, `archive/2026-11/T20261103-23.md`), skalar map listesi (`released_ops:`,
//!    `archive/2026-11/T20261105-32.md`). Kabul: YAML 1.2 çift tırnak kaçış kümesi, tek düzey blok map, skalar
//!    map'lerden oluşan blok liste; skalarlar core schema. Anchor/alias, tag, flow koleksiyonu (`[]` hariç), block scalar
//!    (`|`/`>`), çoklu belge, yorum, float/hex/oktal/inf/nan → `Defer::Yaml`.
//!
//! `parse(src)`: `fast(src)` ?? `narrow(src)`; boş kaynak (`m[1] ?? ""` boş) TS'te `parse("") ?? {}` → boş nesne.

use crate::defer::Defer;
use crate::json::{Obj, Value};

/// 1. katman. `None` → TS `yaml`'a düşer (biz 2. katmana).
pub fn fast(_src: &str) -> Option<Obj> {
    None // uygulama fazı (T20261128-22)
}

/// 2. katman (yalnız `fast` None verdiğinde çağrılır).
pub fn narrow(_src: &str) -> Result<Obj, Defer> {
    Err(Defer::NotImplemented("frontmatter::narrow"))
}

/// Görev/kart/bulgu frontmatter'ı → sıralı nesne (YAML'daki anahtar sırası; JS nesne sırası da budur çünkü anahtarlar
/// tamsayı biçimli değildir — tamsayı biçimli anahtar görülürse `Defer::Yaml`).
pub fn parse(src: &str) -> Result<Obj, Defer> {
    if src.is_empty() {
        return Ok(Obj::new());
    }
    match fast(src) {
        Some(o) => Ok(o),
        None => narrow(src),
    }
}

/// Yardımcı: `Value::Obj` sarmalayıcı.
pub fn as_value(o: Obj) -> Value {
    Value::Obj(o)
}
