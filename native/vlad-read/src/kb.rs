//! kb dosya okuma — SÖZLEŞME (T20261128-20). TS kaynakları birebir:
//! - `list_md_files`: `src/kb/archive.ts` scanMdFiles — `<dir>/*.md` (yalnız dosya; `withFileTypes` isFile: symlink
//!   dosya DEĞİLDİR → listelenmez) + `<dir>/archive/<ay>/*.md` (ay yalnız dizin; ay içindeki ad `.md` ile bitiyorsa
//!   türüne bakılmadan eklenir). Sıralama TAM YOLA değil `basename`'e göre, JS `<` (UTF-16 kod birimi) karşılaştırması,
//!   kararlı (eşit adlarda okuma sırası korunur). Dizin yoksa boş liste; readdir hatası → `Defer::Io`.
//! - `read_text`: `src/kb/doc.ts` readText — symlink → `Defer::Symlink`; okuma hatası → `Defer::Io`; geçersiz UTF-8 →
//!   `Defer::Utf8`.
//! - `split_doc`: `parseDoc` ön işleme — baştaki BOM (U+FEFF) kırpılır, `\r\n` → `\n`, `FRONT` regex'i
//!   `^---\n(?:([\s\S]*?)\n)?---[ \t]*(?:\n|$)`; eşleşmezse `DocError::NoFrontmatter` (TS iletisi "frontmatter yok" →
//!   task list'te `warnings` satırı: `<ad>: frontmatter yok`). Gövde: eşleşmeden sonrası, baştaki tek `\n` kırpılır.
//! - `get_section`: `src/kb/sections.ts` getSection birebir.

use crate::defer::Defer;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DocError {
    /// TS iletisi: "frontmatter yok"
    NoFrontmatter,
}

pub fn list_md_files(_dir: &Path) -> Result<Vec<PathBuf>, Defer> {
    Err(Defer::NotImplemented("kb::list_md_files"))
}

pub fn read_text(_file: &Path) -> Result<String, Defer> {
    Err(Defer::NotImplemented("kb::read_text"))
}

/// (frontmatter metni — `m[1] ?? ""`, gövde)
pub fn split_doc(_text: &str) -> Result<(String, String), DocError> {
    Err(DocError::NoFrontmatter) // uygulama fazı (T20261128-22)
}

/// `getSection(body, heading)`: bölüm yoksa None.
pub fn get_section(_body: &str, _heading: &str) -> Option<String> {
    None // uygulama fazı (T20261128-22)
}
