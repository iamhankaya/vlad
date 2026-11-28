//! kb dosya okuma — SÖZLEŞME (T20261128-20). TS kaynakları birebir:
//! - `list_md_files`: `src/kb/archive.ts` scanMdFiles — `<dir>/*.md` (yalnız dosya; TS symlink `.md`'yi ve symlink ay
//!   dizinini sessizce atlar, ikili spec T20261128-19 gereği `Defer::Symlink` ile node'a bırakır — T20261128-22),
//!   ayrıca `<dir>/archive/<ay>/*.md` (ay yalnız dizin; ay içindeki ad `.md` ile bitiyorsa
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

/// Bir dizin girdisi: ad (UTF-8 değilse defer — Node adı kayıplı çözer) ve `withFileTypes` türü (symlink izlenmez).
pub struct Entry {
    pub name: String,
    pub is_file: bool,
    pub is_dir: bool,
    pub is_symlink: bool,
}

/// `readdirSync(dir, { withFileTypes: true })` eşi. libuv `scandir` adları `strcmp` ile sıralar; aynı sıra burada kurulur.
pub fn read_dir_sorted(dir: &Path) -> Result<Vec<Entry>, Defer> {
    let io = |e: std::io::Error| Defer::Io(format!("{}: {e}", dir.display()));
    let mut out = Vec::new();
    for e in std::fs::read_dir(dir).map_err(io)? {
        let e = e.map_err(io)?;
        let name = e
            .file_name()
            .into_string()
            .map_err(|n| Defer::Utf8(format!("dosya adı: {}", n.to_string_lossy())))?;
        let ft = e.file_type().map_err(io)?;
        out.push(Entry {
            name,
            is_file: ft.is_file(),
            is_dir: ft.is_dir(),
            is_symlink: ft.is_symlink(),
        });
    }
    out.sort_by(|a, b| a.name.as_bytes().cmp(b.name.as_bytes()));
    Ok(out)
}

/// JS `a < b` (UTF-16 kod birimi) sırası.
pub fn utf16_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    a.encode_utf16().cmp(b.encode_utf16())
}

/// `existsSync` eşi (symlink izlenir; her hata = yok).
pub fn exists(p: &Path) -> bool {
    std::fs::metadata(p).is_ok()
}

pub fn list_md_files(dir: &Path) -> Result<Vec<PathBuf>, Defer> {
    let mut files: Vec<(PathBuf, String)> = Vec::new();
    if !exists(dir) {
        return Ok(Vec::new());
    }
    let symlink = |p: &Path| Err(Defer::Symlink(p.display().to_string()));
    for e in read_dir_sorted(dir)? {
        if e.is_symlink && e.name.ends_with(".md") {
            return symlink(&dir.join(&e.name));
        }
        if e.is_file && e.name.ends_with(".md") {
            files.push((dir.join(&e.name), e.name));
        }
    }
    let arch = dir.join("archive");
    if exists(&arch) {
        for m in read_dir_sorted(&arch)? {
            if m.is_symlink {
                return symlink(&arch.join(&m.name));
            }
            if !m.is_dir {
                continue;
            }
            let md = arch.join(&m.name);
            for f in read_dir_sorted(&md)? {
                if f.name.ends_with(".md") {
                    files.push((md.join(&f.name), f.name));
                }
            }
        }
    }
    files.sort_by(|a, b| utf16_cmp(&a.1, &b.1)); // kararlı: eşit adlarda okuma sırası
    Ok(files.into_iter().map(|(p, _)| p).collect())
}

pub fn read_text(file: &Path) -> Result<String, Defer> {
    let meta = std::fs::symlink_metadata(file)
        .map_err(|e| Defer::Io(format!("{}: {e}", file.display())))?;
    if meta.file_type().is_symlink() {
        return Err(Defer::Symlink(file.display().to_string()));
    }
    let raw = std::fs::read(file).map_err(|e| Defer::Io(format!("{}: {e}", file.display())))?;
    String::from_utf8(raw).map_err(|_| Defer::Utf8(file.display().to_string()))
}

/// (frontmatter metni — `m[1] ?? ""`, gövde)
pub fn split_doc(text: &str) -> Result<(String, String), DocError> {
    let src = text
        .strip_prefix('\u{feff}')
        .unwrap_or(text)
        .replace("\r\n", "\n");
    let s = src.as_bytes();
    if !src.starts_with("---\n") {
        return Err(DocError::NoFrontmatter);
    }
    // `---[ \t]*(?:\n|$)` at `at` → match end
    let closing = |at: usize| -> Option<usize> {
        if !s.get(at..)?.starts_with(b"---") {
            return None;
        }
        let mut j = at + 3;
        while j < s.len() && (s[j] == b' ' || s[j] == b'\t') {
            j += 1;
        }
        match s.get(j) {
            None => Some(j),
            Some(b'\n') => Some(j + 1),
            Some(_) => None,
        }
    };
    // `(?:([\s\S]*?)\n)?` açgözlü opsiyonel, içi tembel: önce grup her bitiş noktasında denenir, sonra grupsuz yol
    let found = (4..s.len())
        .filter(|&p| s[p] == b'\n')
        .find_map(|p| closing(p + 1).map(|end| (src[4..p].to_string(), end)))
        .or_else(|| closing(4).map(|end| (String::new(), end)));
    let (front, end) = found.ok_or(DocError::NoFrontmatter)?;
    let rest = &src[end..];
    Ok((front, rest.strip_prefix('\n').unwrap_or(rest).to_string()))
}

/// JS `String.prototype.trim` boşluk kümesi (WhiteSpace + LineTerminator).
pub fn js_ws(c: char) -> bool {
    matches!(
        c,
        '\t' | '\n' | '\u{b}' | '\u{c}' | '\r' | ' ' | '\u{a0}' | '\u{1680}' | '\u{2000}'
            ..='\u{200a}'
                | '\u{2028}'
                | '\u{2029}'
                | '\u{202f}'
                | '\u{205f}'
                | '\u{3000}'
                | '\u{feff}'
    )
}

pub fn js_trim(s: &str) -> &str {
    s.trim_matches(js_ws)
}

/// `/^ {0,3}(`{3,}|~{3,})(.*)$/` → (çit karakteri, uzunluk, kalan). `.` satır sonlandırıcıyla eşleşmez.
fn fence(l: &str) -> Option<(char, usize, &str)> {
    let lead = l.len() - l.trim_start_matches(' ').len();
    if lead > 3 {
        return None;
    }
    let rest = &l[lead..];
    let ch = rest.chars().next().filter(|c| *c == '`' || *c == '~')?;
    let n = rest.len() - rest.trim_start_matches(ch).len();
    if n < 3 {
        return None;
    }
    let tail = &rest[n..];
    if tail.contains(['\n', '\r', '\u{2028}', '\u{2029}']) {
        return None;
    }
    Some((ch, n, tail))
}

/// `fencedLines` birebir: kapanmamış çit hiçbir satırı işaretlemez (F-vlad-075).
fn fenced_lines(lines: &[&str]) -> Vec<bool> {
    let mut marks = vec![false; lines.len()];
    let mut open: Option<(char, usize)> = None;
    let mut from = 0;
    for (i, l) in lines.iter().enumerate() {
        let m = fence(l);
        match open {
            None => {
                if let Some((ch, n, tail)) = m {
                    if !(ch == '`' && tail.contains('`')) {
                        open = Some((ch, n));
                        from = i;
                    }
                }
            }
            Some((och, olen)) => {
                if let Some((ch, n, tail)) = m {
                    if ch == och && n >= olen && js_trim(tail).is_empty() {
                        marks[from..=i].fill(true);
                        open = None;
                    }
                }
            }
        }
    }
    marks
}

/// `getSection(body, heading)`: bölüm yoksa None.
pub fn get_section(body: &str, heading: &str) -> Option<String> {
    let lines: Vec<&str> = body.split('\n').collect();
    let fenced = fenced_lines(&lines);
    let start =
        (0..lines.len()).find(|&i| !fenced[i] && lines[i].trim_end_matches(js_ws) == heading)?;
    let end = (start + 1..lines.len())
        .find(|&i| !fenced[i] && lines[i].starts_with("## "))
        .unwrap_or(lines.len());
    Some(js_trim(&lines[start + 1..end].join("\n")).to_string())
}

#[cfg(test)]
pub mod testutil {
    use std::fs;
    use std::path::{Path, PathBuf};

    /// Testin kendi geçici dizini (sistem geçici dizini altında süreç + ad; bitince silinir).
    pub struct TempDir(pub PathBuf);
    impl TempDir {
        pub fn new(tag: &str) -> TempDir {
            let base = fs::canonicalize(std::env::temp_dir()).unwrap();
            let d = base.join(format!("vlad-read-{tag}-{}", std::process::id()));
            assert!(d.starts_with(&base));
            let _ = fs::remove_dir_all(&d);
            fs::create_dir_all(&d).unwrap();
            TempDir(d)
        }
        /// `rel` dosyasını (ara dizinleriyle) yazar.
        pub fn write(&self, rel: &str, text: &str) -> PathBuf {
            let p = self.0.join(rel);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(&p, text).unwrap();
            p
        }
        pub fn path(&self) -> &Path {
            &self.0
        }
    }
    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::testutil::TempDir;
    use super::*;
    use std::fs;

    #[test]
    fn list_md_files_scans_live_and_archive_sorted_by_name() {
        let t = TempDir::new("list");
        let d = t.0.join("tasks");
        fs::create_dir_all(d.join("archive/2026-11")).unwrap();
        fs::create_dir_all(d.join("archive/2026-10")).unwrap();
        fs::create_dir_all(d.join("sub.md")).unwrap(); // dizin: canlıda listelenmez
        for f in [
            "T2.md",
            "T1.md",
            "x.txt",
            "archive/2026-11/T0.md",
            "archive/2026-10/T3.md",
            "archive/2026-11/T2.md",
            "archive/note.md",
        ] {
            fs::write(d.join(f), "x").unwrap();
        }
        let got: Vec<String> = list_md_files(&d)
            .unwrap()
            .iter()
            .map(|p| p.strip_prefix(&d).unwrap().to_string_lossy().into_owned())
            .collect();
        // eşit adlar (T2) okuma sırasını korur: canlı önce
        assert_eq!(
            got,
            [
                "archive/2026-11/T0.md",
                "T1.md",
                "T2.md",
                "archive/2026-11/T2.md",
                "archive/2026-10/T3.md"
            ]
        );
        assert!(list_md_files(&t.0.join("yok")).unwrap().is_empty());
        // spec T20261128-19: symlink → defer (TS sessizce atlar; ikili emin olmak için node'a bırakır)
        #[cfg(unix)]
        {
            let link = d.join("L.md");
            std::os::unix::fs::symlink(d.join("T1.md"), &link).unwrap();
            assert_eq!(list_md_files(&d).unwrap_err().code(), "symlink");
            fs::remove_file(&link).unwrap();
            let month = d.join("archive/2026-09");
            std::os::unix::fs::symlink(d.join("archive/2026-10"), &month).unwrap();
            assert_eq!(list_md_files(&d).unwrap_err().code(), "symlink");
            fs::remove_file(&month).unwrap();
            assert!(list_md_files(&d).is_ok());
        }
    }

    #[test]
    fn utf16_order_differs_from_bytes_outside_bmp() {
        let mut v = vec!["\u{ffff}".to_string(), "\u{10000}".to_string()];
        v.sort_by(|a, b| utf16_cmp(a, b));
        assert_eq!(v, ["\u{10000}", "\u{ffff}"]); // JS: "𐀀" < "￿"
    }

    #[test]
    fn read_text_refuses_symlink_and_bad_utf8() {
        let t = TempDir::new("read");
        fs::write(t.0.join("a.md"), "ok ç").unwrap();
        fs::write(t.0.join("b.md"), [0xff, 0xfe]).unwrap();
        assert_eq!(read_text(&t.0.join("a.md")).unwrap(), "ok ç");
        assert_eq!(read_text(&t.0.join("b.md")).unwrap_err().code(), "utf8");
        assert_eq!(read_text(&t.0.join("yok.md")).unwrap_err().code(), "io");
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(t.0.join("a.md"), t.0.join("l.md")).unwrap();
            assert_eq!(read_text(&t.0.join("l.md")).unwrap_err().code(), "symlink");
        }
    }

    #[test]
    fn split_doc_matches_front_regex() {
        let ok = |s: &str| split_doc(s).unwrap();
        assert_eq!(
            ok("---\na: 1\n---\n\nbody\n"),
            ("a: 1".into(), "body\n".into())
        );
        assert_eq!(
            ok("\u{feff}---\r\na: 1\r\n---  \r\nbody"),
            ("a: 1".into(), "body".into())
        );
        assert_eq!(ok("---\n---\n\n\nb"), (String::new(), "\nb".into()));
        assert_eq!(ok("---\n---"), (String::new(), String::new()));
        assert_eq!(ok("---\n\n---\nb"), (String::new(), "b".into()));
        // tembel grup önce denenir: ikinci `---` satırı kazanır
        assert_eq!(ok("---\n---\nfoo\n---\nb"), ("---\nfoo".into(), "b".into()));
        assert_eq!(
            ok("---\na\n---x\nb\n---\n"),
            ("a\n---x\nb".into(), String::new())
        );
        for bad in [
            "",
            "--\n---\n",
            "---a\n---\n",
            "---\na: 1\n",
            " ---\n---\n",
            "---\na\n--- x\n",
        ] {
            assert_eq!(split_doc(bad), Err(DocError::NoFrontmatter), "{bad:?}");
        }
    }

    #[test]
    fn get_section_matches_ts() {
        let body = "## Tanım\nx\n\n## İlerleme  \n- a\n```\n## Not\n```\n- b\n\n## Sorular\nq";
        assert_eq!(
            get_section(body, "## İlerleme").as_deref(),
            Some("- a\n```\n## Not\n```\n- b")
        );
        assert_eq!(get_section(body, "## Sorular").as_deref(), Some("q"));
        assert_eq!(get_section(body, "## Yok"), None);
        // kapanmamış çit hiçbir şeyi gizlemez
        assert_eq!(
            get_section("## A\n```\n## B\nz", "## B").as_deref(),
            Some("z")
        );
        // ``` satırında ` geçen bilgi dizgisi çit açmaz; ~~~ ile ``` kapanmaz
        assert_eq!(
            get_section("## A\n```a`b\n## B\nz", "## B").as_deref(),
            Some("z")
        );
        assert_eq!(
            get_section("~~~\n## B\n```\n~~~\n## B\nz", "## B").as_deref(),
            Some("z")
        );
        // kapanış satırında boşluk dışı içerik kapatmaz; \u{a0} JS trim'de boşluktur
        assert_eq!(
            get_section("```\n## B\n``` x\n```\u{a0}\n## B\nz", "## B").as_deref(),
            Some("z")
        );
        // \r içeren satırda `.*` eşleşmez: çit değildir
        assert_eq!(get_section("```\r\n## B\nz", "## B").as_deref(), Some("z"));
        assert_eq!(
            get_section("## B\n \u{3000}a\u{2028} ", "## B").as_deref(),
            Some("a")
        );
    }
}
