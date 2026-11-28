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
use crate::json::Obj;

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

/// Ajv'nin geçirdiği görev → Ok; diğer her şey `Defer::Schema(<dosya adı ya da alan>)`.
pub fn validate_task(_data: &Obj) -> Result<(), Defer> {
    Err(Defer::NotImplemented("schema::validate_task"))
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
    fn fnv_known_vectors() {
        assert_eq!(fnv1a64(b""), 0xcbf29ce484222325);
        assert_eq!(fnv1a64(b"a"), 0xaf63dc4c8601ec8c);
    }
}
