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

// ---------- 1. katman: frontmatter-fast.ts birebir ----------

/// `ODD_CHARS` (tek vekil Rust `str`'de olamaz).
fn is_odd(c: char) -> bool {
    matches!(c, '\0'..='\x08' | '\x0a'..='\x1f' | '\x7f'..='\u{9f}' | '\u{2028}' | '\u{2029}' | '\u{feff}')
}
/// Unicode satır/paragraf ayırıcı (yaml@2 için içerik karakteri; JS regex `.` için satır sonu).
const LINE_SEPS: [char; 2] = ['\u{2028}', '\u{2029}'];
fn has_odd(s: &str) -> bool {
    s.chars().any(is_odd)
}
/// Regex `.` satır sonlandırıcıyla eşleşmez (`\n` bölünmüş satırlarda yok).
fn dot_all(s: &str) -> bool {
    !s.contains(['\r', '\u{2028}', '\u{2029}'])
}
fn is_digit_run(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
}

/// `CORE_SPECIAL.some(re => re.test(v))`
fn core_special(v: &str) -> bool {
    if matches!(
        v,
        "~" | "null" | "Null" | "NULL" | "true" | "True" | "TRUE" | "false" | "False" | "FALSE"
    ) {
        return true;
    }
    if matches!(v, ".nan" | ".NaN" | ".NAN") {
        return true;
    }
    let unsigned = v.strip_prefix(['-', '+']).unwrap_or(v);
    if matches!(unsigned, ".inf" | ".Inf" | ".INF") {
        return true;
    }
    if let Some(o) = v.strip_prefix("0o") {
        if !o.is_empty() && o.bytes().all(|b| (b'0'..=b'7').contains(&b)) {
            return true;
        }
    }
    if let Some(h) = v.strip_prefix("0x") {
        if !h.is_empty() && h.bytes().all(|b| b.is_ascii_hexdigit()) {
            return true;
        }
    }
    // ^[-+]?(?:\.[0-9]+|[0-9]+(?:\.[0-9]*)?)(?:[eE][-+]?[0-9]+)?$
    let (mant, exp) = match unsigned.find(['e', 'E']) {
        Some(p) => (&unsigned[..p], Some(&unsigned[p + 1..])),
        None => (unsigned, None),
    };
    let mant_ok = match mant.split_once('.') {
        Some(("", f)) => is_digit_run(f),
        Some((i, f)) => is_digit_run(i) && (f.is_empty() || is_digit_run(f)),
        None => is_digit_run(mant),
    };
    let exp_ok = exp.is_none_or(|e| is_digit_run(e.strip_prefix(['-', '+']).unwrap_or(e)));
    mant_ok && exp_ok
}

fn is_safe_int_text(v: &str) -> bool {
    // ^(?:0|[1-9][0-9]{0,14})$
    v == "0" || (is_digit_run(v) && v.len() <= 15 && !v.starts_with('0'))
}

fn int_value(v: &str) -> Value {
    Value::Int(v.parse().expect("15 haneli tamsayı"))
}

const PLAIN_FIRST_BAD: &str = "-?:,[]{}#&*!|>'\"%@` \t";

fn plain_safe(v: &str) -> bool {
    let Some(c) = v.chars().next() else {
        return false;
    };
    if PLAIN_FIRST_BAD.contains(c) || has_odd(v) {
        return false;
    }
    if v.contains(": ")
        || v.contains(" #")
        || v.contains('\t')
        || v.ends_with(':')
        || v.ends_with(' ')
    {
        return false;
    }
    !core_special(v)
}

fn trim_ws(s: &str) -> &str {
    s.trim_matches([' ', '\t'])
}

/// `scalar(v)`; None = FAIL.
fn scalar(v: &str) -> Option<Value> {
    if v.is_empty() || has_odd(v) {
        return None;
    }
    match v {
        "null" => return Some(Value::Null),
        "true" => return Some(Value::Bool(true)),
        "false" => return Some(Value::Bool(false)),
        "[]" => return Some(Value::Arr(Vec::new())),
        _ => {}
    }
    if is_safe_int_text(v) {
        return Some(int_value(v));
    }
    for q in ['"', '\''] {
        if v.starts_with(q) {
            let bad: &[char] = if q == '"' { &['"', '\\'] } else { &['\''] };
            let inner = v.strip_prefix(q)?.strip_suffix(q)?;
            return (!inner.contains(bad)).then(|| Value::Str(inner.to_string()));
        }
    }
    plain_safe(v).then(|| Value::Str(v.to_string()))
}

fn starts_ws(l: &str) -> bool {
    l.starts_with([' ', '\t'])
}
/// `/^ +[^ \t]/`
fn space_indented(l: &str) -> bool {
    let t = l.trim_start_matches(' ');
    t.len() < l.len() && !t.is_empty() && !t.starts_with('\t')
}
fn key_chars(s: &str) -> usize {
    let b = s.as_bytes();
    if b.is_empty() || !(b[0].is_ascii_lowercase() || b[0] == b'_') {
        return 0;
    }
    1 + b[1..]
        .iter()
        .take_while(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || **c == b'_')
        .count()
}
/// `/^([a-z_][a-z0-9_]*):(?: (.*))?$/` → (anahtar, değer)
fn key_line(l: &str) -> Option<(&str, Option<&str>)> {
    let n = key_chars(l);
    if n == 0 || l.as_bytes().get(n) != Some(&b':') {
        return None;
    }
    let rest = &l[n + 1..];
    if rest.is_empty() {
        return Some((&l[..n], None));
    }
    let r = rest.strip_prefix(' ')?;
    dot_all(r).then_some((&l[..n], Some(r)))
}
/// `/^ +[a-z_][a-z0-9_]*:/`
fn nested_key_ahead(l: &str) -> bool {
    let t = l.trim_start_matches(' ');
    let n = key_chars(t);
    t.len() < l.len() && n > 0 && t.as_bytes().get(n) == Some(&b':')
}
/// `/^( *)- (.*)$/`
fn item_line(l: &str) -> Option<(&str, &str)> {
    let t = l.trim_start_matches(' ');
    let r = t.strip_prefix("- ")?;
    dot_all(r).then_some((&l[..l.len() - t.len()], r))
}

fn fold_plain(first: &str, lines: &[&str], mut i: usize) -> Option<(String, usize)> {
    let mut parts = vec![first.to_string()];
    while i + 1 < lines.len() && starts_ws(lines[i + 1]) {
        if !space_indented(lines[i + 1]) {
            return None;
        }
        let piece = trim_ws(lines[i + 1]);
        if !plain_safe(piece) {
            return None;
        }
        parts.push(piece.to_string());
        i += 1;
    }
    let value = parts.join(" ");
    plain_safe(&value).then_some((value, i))
}

fn nested_map(lines: &[&str], mut i: usize) -> Option<(Obj, usize)> {
    let mut out = Obj::new();
    let mut indent: Option<&str> = None;
    while i + 1 < lines.len() && lines[i + 1].starts_with(' ') {
        let l = lines[i + 1];
        let t = l.trim_start_matches(' ');
        let ind = &l[..l.len() - t.len()];
        let (k, v) = key_line(t)?;
        let v = v?;
        if indent.is_some_and(|x| x != ind) {
            return None;
        }
        indent = Some(ind);
        if k == "__proto__" || k == "null" || out.has(k) {
            return None;
        }
        out.set(k, scalar(v)?);
        i += 1;
    }
    Some((out, i))
}

/// 1. katman. `None` → TS `yaml`'a düşer (biz 2. katmana).
pub fn fast(src: &str) -> Option<Obj> {
    if src.is_empty() {
        return None;
    }
    let lines: Vec<&str> = src.split('\n').collect();
    let mut out = Obj::new();
    let mut i = 0;
    while i < lines.len() {
        let (key, raw) = key_line(lines[i])?;
        if key == "__proto__" || key == "null" || out.has(key) {
            return None;
        }
        let next_ws_or_dash = |j: usize| j < lines.len() && lines[j].starts_with([' ', '\t', '-']);
        match raw {
            None if i + 1 < lines.len() && nested_key_ahead(lines[i + 1]) => {
                let (map, next) = nested_map(&lines, i)?;
                if next_ws_or_dash(next + 1) {
                    return None;
                }
                out.set(key, Value::Obj(map));
                i = next;
            }
            None => {
                let mut items = Vec::new();
                let mut indent: Option<&str> = None;
                while i + 1 < lines.len() {
                    let Some((ind, it)) = item_line(lines[i + 1]) else {
                        break;
                    };
                    if indent.is_some_and(|x| x != ind) {
                        return None;
                    }
                    indent = Some(ind);
                    let v = scalar(it)?;
                    if matches!(v, Value::Arr(_)) {
                        return None;
                    }
                    items.push(v);
                    i += 1;
                }
                if next_ws_or_dash(i + 1) {
                    return None;
                }
                out.set(
                    key,
                    if items.is_empty() {
                        Value::Null
                    } else {
                        Value::Arr(items)
                    },
                );
            }
            Some(raw) => {
                if let Some(v) = scalar(raw) {
                    if i + 1 < lines.len() && starts_ws(lines[i + 1]) {
                        let plain = matches!(&v, Value::Str(s) if s == raw)
                            && !raw.starts_with(['"', '\'']);
                        if !plain {
                            return None;
                        }
                        let (value, next) = fold_plain(raw, &lines, i)?;
                        out.set(key, Value::Str(value));
                        i = next;
                    } else {
                        out.set(key, v);
                    }
                } else {
                    // serileştiricinin katlanmış çift tırnaklı dizgisi
                    if !raw.starts_with('"')
                        || raw.len() < 2
                        || raw.contains('\\')
                        || raw[1..].contains('"')
                        || has_odd(raw)
                    {
                        return None;
                    }
                    let first = raw[1..].trim_end_matches([' ', '\t']);
                    if first.is_empty() {
                        return None;
                    }
                    let mut parts = vec![first.to_string()];
                    loop {
                        i += 1;
                        let line = *lines.get(i)?;
                        if !space_indented(line) || line.contains('\\') || has_odd(line) {
                            return None;
                        }
                        let q = line.find('"');
                        if q.is_some_and(|q| q != line.len() - 1) {
                            return None;
                        }
                        let mut piece = line.trim_start_matches([' ', '\t']);
                        let closed = q.is_some();
                        piece = if closed {
                            &piece[..piece.len() - 1]
                        } else {
                            piece.trim_end_matches([' ', '\t'])
                        };
                        if piece.is_empty() {
                            return None;
                        }
                        parts.push(piece.to_string());
                        if closed {
                            break;
                        }
                    }
                    out.set(key, Value::Str(parts.join(" ")));
                }
            }
        }
        i += 1;
    }
    Some(out)
}

// ---------- 2. katman: dar YAML alt kümesi ----------

const MAX_DEPTH: usize = 8;

fn yaml_defer(why: &str, line: usize) -> Defer {
    Defer::Yaml(format!("{why} (frontmatter satır {})", line + 1))
}

struct Narrow<'a> {
    lines: Vec<&'a str>,
}

fn indent_of(l: &str) -> usize {
    l.len() - l.trim_start_matches(' ').len()
}

impl<'a> Narrow<'a> {
    fn indent(&self, i: usize) -> Option<usize> {
        self.lines.get(i).map(|l| indent_of(l))
    }

    /// `indent` girintili blok map'in girdileri (`first` verildiyse ilk girdi o metinden: `- k: v` liste öğesi).
    fn map(
        &self,
        mut i: usize,
        indent: usize,
        first: Option<&'a str>,
        depth: usize,
    ) -> Result<(Obj, usize), Defer> {
        if depth > MAX_DEPTH {
            return Err(yaml_defer("derinlik", i));
        }
        let mut out = Obj::new();
        if let Some(t) = first {
            i = self.entry(t, i, indent, &mut out, depth)?;
        }
        while let Some(ind) = self.indent(i) {
            if ind < indent {
                break;
            }
            if ind > indent {
                return Err(yaml_defer("beklenmeyen girinti", i));
            }
            i = self.entry(&self.lines[i][indent..], i, indent, &mut out, depth)?;
        }
        Ok((out, i))
    }

    /// Bir `key: değer` girdisi (`text` satırın girinti sonrası); sonraki satır dizinini döner.
    fn entry(
        &self,
        text: &'a str,
        i: usize,
        indent: usize,
        out: &mut Obj,
        depth: usize,
    ) -> Result<usize, Defer> {
        let n = key_chars(text);
        if n == 0 || text.as_bytes().get(n) != Some(&b':') {
            return Err(yaml_defer("anahtar satırı değil", i));
        }
        let key = &text[..n];
        if matches!(key, "__proto__" | "null" | "true" | "false") || out.has(key) {
            return Err(yaml_defer("ayrılmış ya da yinelenen anahtar", i));
        }
        let rest = &text[n + 1..];
        // `key:` ve `key:   ` aynı (yaml: değer yok → iç içe yapı ya da null; S3 `worktree: `)
        let (value, next) = if rest.trim_end_matches(' ').is_empty() {
            self.block_value(i + 1, indent, depth)?
        } else {
            let r = rest
                .strip_prefix(' ')
                .ok_or_else(|| yaml_defer("anahtar sonrası", i))?;
            self.inline(r, i, indent)?
        };
        out.set(key, value);
        Ok(next)
    }

    /// `key:` sonrası: iç içe map, blok liste ya da null.
    fn block_value(&self, j: usize, indent: usize, depth: usize) -> Result<(Value, usize), Defer> {
        let Some(m) = self.indent(j) else {
            return Ok((Value::Null, j));
        };
        let t = &self.lines[j][m..];
        let is_item = t.starts_with("- ") || t == "-";
        if m > indent && !is_item {
            let (o, next) = self.map(j, m, None, depth + 1)?;
            return Ok((Value::Obj(o), next));
        }
        if is_item && m >= indent {
            return self.seq(j, m, depth + 1);
        }
        Ok((Value::Null, j))
    }

    fn seq(&self, mut i: usize, m: usize, depth: usize) -> Result<(Value, usize), Defer> {
        if depth > MAX_DEPTH {
            return Err(yaml_defer("derinlik", i));
        }
        let mut items = Vec::new();
        while self.indent(i) == Some(m) {
            let t = &self.lines[i][m..];
            let Some(item) = t.strip_prefix("- ") else {
                if t == "-" {
                    return Err(yaml_defer("boş liste öğesi", i));
                }
                break; // aynı girintide sonraki anahtar (üst map'e döner)
            };
            if item.is_empty() || item.starts_with(' ') {
                return Err(yaml_defer("liste öğesi biçimi", i));
            }
            let n = key_chars(item);
            let map_item = n > 0
                && matches!(item.as_bytes().get(n), Some(b':'))
                && matches!(item.as_bytes().get(n + 1), None | Some(b' '));
            let (v, next) = if map_item {
                let (o, next) = self.map(i, m + 2, Some(item), depth + 1)?;
                (Value::Obj(o), next)
            } else {
                self.inline(item, i, m)?
            };
            items.push(v);
            i = next;
        }
        if self.indent(i).is_some_and(|x| x > m) {
            return Err(yaml_defer("liste sonrası girinti", i));
        }
        Ok((Value::Arr(items), i))
    }

    /// Satır içi değer (`parent` = devam satırlarının aşması gereken girinti).
    fn inline(&self, r: &'a str, i: usize, parent: usize) -> Result<(Value, usize), Defer> {
        let continues = |j: usize| self.indent(j).is_some_and(|x| x > parent);
        if r == "[]" {
            return if continues(i + 1) {
                Err(yaml_defer("[] sonrası devam", i))
            } else {
                Ok((Value::Arr(Vec::new()), i + 1))
            };
        }
        if r.starts_with('"') || r.starts_with('\'') {
            let (s, next) = self.quoted(r, i, parent)?;
            if continues(next) {
                return Err(yaml_defer("tırnak sonrası devam", next));
            }
            // U+2028/9: yaml@2 tek satırlık tırnaklı skalerde sıradan içerik; katlanan çok satırlıda emin değiliz
            if next > i + 1 && self.lines[i..next].iter().any(|l| l.contains(LINE_SEPS)) {
                return Err(yaml_defer("çok satırlı tırnakta U+2028/9", i));
            }
            return Ok((Value::Str(s), next));
        }
        if self.lines[i].contains(LINE_SEPS)
            || (i + 1..self.lines.len())
                .take_while(|j| continues(*j))
                .any(|j| self.lines[j].contains(LINE_SEPS))
        {
            return Err(yaml_defer("tırnaksız değerde U+2028/9", i));
        }
        let first = r.chars().next().unwrap_or(' ');
        let second = r.chars().nth(1);
        if " ,[]{}#&*!|>%@`".contains(first)
            || ("-?:".contains(first) && matches!(second, None | Some(' ')))
        {
            return Err(yaml_defer("göstergeyle başlayan değer", i));
        }
        let piece_ok = |p: &str| !p.contains(": ") && !p.contains(" #") && !p.ends_with(':');
        let first_piece = r.trim_end_matches(' ');
        if first_piece.is_empty() || !piece_ok(first_piece) {
            return Err(yaml_defer("plain değer", i));
        }
        let mut parts = vec![first_piece];
        let mut j = i + 1;
        while continues(j) {
            let p = self.lines[j].trim_matches(' ');
            let starts_indicator = p.starts_with('#')
                || ["- ", "? ", ": "].iter().any(|x| p.starts_with(x))
                || matches!(p, "-" | "?" | ":");
            if starts_indicator || !piece_ok(p) {
                return Err(yaml_defer("plain devam satırı", j));
            }
            parts.push(p);
            j += 1;
        }
        let v = parts.join(" ");
        let value = match v.as_str() {
            // yaml@2 core şeması: null = ~|null|Null|NULL, bool = true|True|TRUE|false|False|FALSE (S3: `~` null)
            "null" | "~" | "Null" | "NULL" => Value::Null,
            "true" | "True" | "TRUE" => Value::Bool(true),
            "false" | "False" | "FALSE" => Value::Bool(false),
            s if is_safe_int_text(s) => int_value(s),
            s if core_special(s) => return Err(yaml_defer("core schema özel değeri", i)),
            _ => Value::Str(v),
        };
        Ok((value, j))
    }

    /// Çift/tek tırnaklı (çok satırlı olabilir) dizgi → (değer, kapanıştan sonraki satır).
    fn quoted(&self, r: &str, mut i: usize, parent: usize) -> Result<(String, usize), Defer> {
        let q = r.chars().next().expect("tırnak");
        let mut out = String::new();
        let mut ws_mark: Option<usize> = None; // satır sonunda kırpılacak kaçışsız boşluğun başlangıcı
        let mut line: &str = &r[1..];
        loop {
            let mut chars = line.char_indices().peekable();
            let mut escaped_break = false;
            while let Some((p, c)) = chars.next() {
                if c == q {
                    if q == '\'' && matches!(chars.peek(), Some((_, '\''))) {
                        chars.next();
                        out.push('\'');
                        ws_mark = None;
                        continue;
                    }
                    if !line[p + 1..].trim_end_matches(' ').is_empty() {
                        return Err(yaml_defer("kapanış tırnağından sonra içerik", i));
                    }
                    return Ok((out, i + 1));
                }
                if c == '\\' && q == '"' {
                    let Some((_, e)) = chars.next() else {
                        escaped_break = true;
                        break;
                    };
                    let mut hex = |n: usize| -> Result<u32, Defer> {
                        let mut v = 0u32;
                        for _ in 0..n {
                            let d = chars
                                .next()
                                .and_then(|(_, h)| h.to_digit(16))
                                .ok_or_else(|| yaml_defer("kaçış", i))?;
                            v = v * 16 + d;
                        }
                        Ok(v)
                    };
                    let ch = match e {
                        '0' => '\0',
                        'a' => '\x07',
                        'b' => '\x08',
                        't' => '\t',
                        'n' => '\n',
                        'v' => '\x0b',
                        'f' => '\x0c',
                        'r' => '\r',
                        'e' => '\x1b',
                        ' ' => ' ',
                        '"' => '"',
                        '/' => '/',
                        '\\' => '\\',
                        'N' => '\u{85}',
                        '_' => '\u{a0}',
                        'L' => '\u{2028}',
                        'P' => '\u{2029}',
                        'x' => char::from_u32(hex(2)?).ok_or_else(|| yaml_defer("kaçış", i))?,
                        'u' => {
                            char::from_u32(hex(4)?).ok_or_else(|| yaml_defer("kaçış (vekil)", i))?
                        }
                        'U' => char::from_u32(hex(8)?).ok_or_else(|| yaml_defer("kaçış", i))?,
                        _ => return Err(yaml_defer("bilinmeyen kaçış", i)),
                    };
                    out.push(ch);
                    ws_mark = None;
                    continue;
                }
                if c == ' ' {
                    ws_mark.get_or_insert(out.len());
                } else {
                    ws_mark = None;
                }
                out.push(c);
            }
            // satır bitti, tırnak kapanmadı: katla
            i += 1;
            let next = self
                .lines
                .get(i)
                .ok_or_else(|| yaml_defer("kapanmamış tırnak", i))?;
            if indent_of(next) <= parent {
                return Err(yaml_defer("tırnak devamı girintisiz", i));
            }
            if escaped_break {
                ws_mark = None;
            } else {
                if let Some(m) = ws_mark.take() {
                    out.truncate(m);
                }
                out.push(' ');
            }
            line = next.trim_start_matches(' ');
        }
    }
}

/// 2. katman (yalnız `fast` None verdiğinde çağrılır).
pub fn narrow(src: &str) -> Result<Obj, Defer> {
    // U+2028/9 burada geçer; yalnız tek satırlık tırnaklı skalerde kabul edilir (`inline`), başka her yerde defer
    if let Some(c) = src
        .chars()
        .find(|c| (*c != '\n' && !LINE_SEPS.contains(c) && is_odd(*c)) || *c == '\t')
    {
        return Err(Defer::Yaml(format!(
            "desteklenmeyen karakter U+{:04X}",
            c as u32
        )));
    }
    let lines: Vec<&str> = src.split('\n').collect();
    for (i, l) in lines.iter().enumerate() {
        let t = l.trim_start_matches(' ');
        if t.trim_end_matches(' ').is_empty()
            || t.starts_with('#')
            || l.starts_with("---")
            || l.starts_with("...")
        {
            return Err(yaml_defer("boş/yorum/belge satırı", i));
        }
    }
    let p = Narrow { lines };
    if p.indent(0) != Some(0) {
        return Err(yaml_defer("ilk satır girintili", 0));
    }
    let (o, next) = p.map(0, 0, None, 0)?;
    if next != p.lines.len() {
        return Err(yaml_defer("artık satır", next));
    }
    Ok(o)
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::json::{parse as jparse, stringify};

    fn fast_json(src: &str) -> Option<String> {
        fast(src).map(|o| stringify(&Value::Obj(o)))
    }

    #[test]
    fn fast_handles_kb_shapes() {
        let src = [
            "id: T20261126-25", "project: vlad", "session_id: null", "error: null", "depends_on: []", "digested: true",
            "fixed: false", "count: 12", "zero: 0",
            "title: \"VLAD CLI hızlandırma (TS): status --summary tek geçiş, kb search\n  normalize, tembel import\"",
            "path: C:\\dev\\vlad", "q: 'tek tırnak'", "stack:", "  - typescript", "  - \"node: 22\"", "roots:", "- /a", "- b c",
        ]
        .join("\n");
        let want = r#"{"id":"T20261126-25","project":"vlad","session_id":null,"error":null,"depends_on":[],"digested":true,"fixed":false,"count":12,"zero":0,"title":"VLAD CLI hızlandırma (TS): status --summary tek geçiş, kb search normalize, tembel import","path":"C:\\dev\\vlad","q":"tek tırnak","stack":["typescript","node: 22"],"roots":["/a","b c"]}"#;
        assert_eq!(fast_json(&src).as_deref(), Some(want));
    }

    #[test]
    fn fast_folds_plain_and_one_level_maps() {
        let src = "title: Agent journal sonuç (3 MiB'a kadar);\n  ~64 KiB kırpılmalı\nexperiment:\n  ponytail: off\n  n: 2\n  note: \"a b\"\nfixed_by: T1\nq: \"x \n  y \"";
        let want = r#"{"title":"Agent journal sonuç (3 MiB'a kadar); ~64 KiB kırpılmalı","experiment":{"ponytail":"off","n":2,"note":"a b"},"fixed_by":"T1","q":"x y "}"#;
        assert_eq!(fast_json(src).as_deref(), Some(want));
    }

    #[test]
    fn fast_steps_aside_like_ts() {
        for src in [
            "",
            "a: 1\na: 2",
            "a: ~",
            "a: Null",
            "a: TRUE",
            "a: 1.5",
            "a: 0x1f",
            "a: 007",
            "a: .inf",
            "a: -3",
            "a: +3",
            "a: 12345678901234567",
            "a: b: c",
            "a: x # c",
            "# c\na: 1",
            "a: |\n  x",
            "a: >\n  x",
            "a: \"x\\ny\"",
            "a: 'it''s'",
            "a: [x, y]",
            "a: {}",
            "a: &x 1",
            "a: *x",
            "a: !t x",
            "a: x\n  y: z",
            "\"a\": 1",
            "a:  x\t",
            "a: \"x\n\n  y\"",
            "a: 'x\n  y'",
            "a:\n  -",
            "a:\n  - [x]",
            "__proto__: x",
            "a: @x",
            "a: `x`",
            "a: %x",
            "a: -",
            "a: ? x",
            "a: \"unterminated",
            "a: x\n\nb: y",
            "a: \"x\" y",
            "a: x\n  b: c",
            "a: x\n  # c",
            "a: x\n  - y",
            "a: 1\n  2",
            "a: null\n  x",
            "a: x\n\ty",
            "a:\n  b: 1\n   c: 2",
            "a:\n  b: 1\n  b: 2",
            "a:\n  b:\n    c: 1",
            "a:\n  b: 1\n  - c",
            "a:\n  __proto__: 1",
            "a:\n  b: x\n    y",
            "null: x",
            "a:\n  null: 1",
            "a: x\r",
            "a: x\u{2028}y",
            "a: .5",
            "a: 1e3",
            "a: 0o7",
        ] {
            assert_eq!(fast_json(src), None, "{src:?}");
        }
    }

    /// node `yaml` + `fastFrontmatter` ile üretilen vektörler (test/vlad-read/gen-frontmatter-vectors.mjs; tazeliği
    /// test/vlad-read/frontmatter-vectors.test.ts denetler). Her vektör: `fast` TS hızlı yol sonucu (null = düştü),
    /// `yaml` core schema sonucu (null = yaml reddetti ya da JSON alt kümemiz dışında).
    #[test]
    fn vectors_agree_with_ts() {
        let raw = include_str!("../testdata/frontmatter-vectors.json");
        let Value::Arr(cases) = jparse(raw).expect("vektör dosyası") else {
            panic!("dizi değil")
        };
        assert!(cases.len() > 1000, "vektör sayısı {}", cases.len());
        let (mut fast_hits, mut narrow_hits) = (0, 0);
        for c in &cases {
            let Value::Obj(c) = c else { panic!() };
            let Some(Value::Str(src)) = c.get("src") else {
                panic!()
            };
            let ts_fast = c.get("fast").filter(|v| **v != Value::Null).map(stringify);
            assert_eq!(fast_json(src), ts_fast, "fast {src:?}");
            if ts_fast.is_some() {
                fast_hits += 1;
                continue;
            }
            match (narrow(src), c.get("yaml")) {
                (Ok(o), Some(want)) if *want != Value::Null => {
                    assert_eq!(stringify(&Value::Obj(o)), stringify(want), "narrow {src:?}");
                    narrow_hits += 1;
                }
                (Ok(o), _) => panic!(
                    "narrow kabul etti ama yaml etmedi {src:?}: {}",
                    stringify(&Value::Obj(o))
                ),
                (Err(e), _) => assert!(
                    matches!(e.code(), "yaml" | "record"),
                    "{src:?}: {}",
                    e.code()
                ),
            }
        }
        assert!(
            fast_hits > 300 && narrow_hits > 300,
            "fast {fast_hits} narrow {narrow_hits}"
        );
    }
}
