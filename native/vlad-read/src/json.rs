//! JSON değeri ve `JSON.stringify` eşdeğeri yazıcı — SÖZLEŞME (T20261128-20).
//!
//! Değişmez noktalar (TS `out()` → `JSON.stringify(data) + "\n"`):
//! - Nesne anahtar sırası ekleme sırasıdır (`Obj` bir `Vec`; aynı anahtar iki kez eklenmez — çağıran JS spread
//!   anlamını kendisi kurar: var olan anahtarın değeri yerinde değişir, yeni anahtar sona eklenir → `Obj::set`).
//! - Kaçışlar: `"` `\\` `\b` `\f` `\n` `\r` `\t`; diğer < 0x20 `\u00xx` (küçük hex); `/`, U+2028/2029 ve ASCII dışı
//!   karakterler kaçışsız. Boşluk yok.
//!   İSTİSNA (V8): dizin biçimli anahtarlar (`^(0|[1-9][0-9]*)$`, < 2^32−1) JS nesnesinde önce, sayısal artan sırada
//!   gelir. `Obj` bunu kurmaz: böyle anahtar taşıyan her nesne (kb'den ya da JSON dosyasından gelen: `byCode`,
//!   frontmatter, mode.json) üretilmeden önce `Defer::Record` olur. Çıktı şemasındaki sabit anahtarlar zaten dizin değildir.
//! - Sayılar yalnız tamsayı (`Int`) ve |n| ≤ 2^53−1 (`Number.MAX_SAFE_INTEGER`): kb'den gelen float/üstel sayı ya da bu
//!   aralığın dışındaki tamsayı ayrıştırmada `Defer::Yaml`/`Record` olur, buraya ulaşmaz.
//! - `parse` `JSON.parse` kabul kümesinin alt kümesidir: tamsayı dışı sayı, tek vekil kaçışı (`\ud800`), derinlik > 64
//!   → `Err` (çağıran defer eder). Kabul ettiği girdide `JSON.parse` ile aynı ağacı verir (yinelenen anahtar: son kazanır,
//!   ilk konumda kalır — V8 davranışı).

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Value {
    Null,
    Bool(bool),
    Int(i64),
    Str(String),
    Arr(Vec<Value>),
    Obj(Obj),
}

/// Sıralı nesne.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Obj(pub Vec<(String, Value)>);

impl Obj {
    pub fn new() -> Obj {
        Obj(Vec::new())
    }
    pub fn get(&self, k: &str) -> Option<&Value> {
        self.0.iter().find(|(x, _)| x == k).map(|(_, v)| v)
    }
    /// JS `o[k] = v` / spread: var olan anahtar yerinde güncellenir, yoksa sona eklenir.
    pub fn set(&mut self, k: &str, v: Value) {
        match self.0.iter_mut().find(|(x, _)| x == k) {
            Some(slot) => slot.1 = v,
            None => self.0.push((k.to_string(), v)),
        }
    }
    pub fn has(&self, k: &str) -> bool {
        self.0.iter().any(|(x, _)| x == k)
    }
    /// JS `delete o[k]`
    pub fn remove(&mut self, k: &str) {
        self.0.retain(|(x, _)| x != k);
    }
    pub fn str(&self, k: &str) -> Option<&str> {
        match self.get(k) {
            Some(Value::Str(s)) => Some(s),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JsonError {
    /// Sözdizimi hatası ya da alt küme dışı (float, tek vekil, derinlik)
    Unsupported(String),
}

/// `JSON.stringify(v)` ile bayt bayt aynı (sonda `\n` yok).
pub fn stringify(v: &Value) -> String {
    let mut out = String::new();
    write(&mut out, v);
    out
}

fn write(out: &mut String, v: &Value) {
    match v {
        Value::Null => out.push_str("null"),
        Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Value::Int(n) => out.push_str(&n.to_string()),
        Value::Str(s) => write_str(out, s),
        Value::Arr(a) => {
            out.push('[');
            for (i, x) in a.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write(out, x);
            }
            out.push(']');
        }
        Value::Obj(o) => {
            out.push('{');
            for (i, (k, x)) in o.0.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_str(out, k);
                out.push(':');
                write(out, x);
            }
            out.push('}');
        }
    }
}

fn write_str(out: &mut String, s: &str) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{08}' => out.push_str("\\b"),
            '\u{0c}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}

/// `JSON.parse` alt kümesi (config katmanları, mode.json, lint önbelleği, inbox kayıtları, digest pending).
/// Ek kısıt: `__proto__` anahtarı reddedilir (JS'te spread/atama prototipi değiştirebilir; eşlik garanti edilemez).
pub fn parse(raw: &str) -> Result<Value, JsonError> {
    let mut p = Parser {
        b: raw.as_bytes(),
        i: 0,
    };
    p.ws();
    let v = p.value(0)?;
    p.ws();
    if p.i != p.b.len() {
        return Err(p.err("fazla içerik"));
    }
    Ok(v)
}

/// V8'in öne aldığı dizin biçimli anahtar (`^(0|[1-9][0-9]*)$`, < 2^32−1) taşıyan nesne var mı (yinelemeli).
pub fn has_index_key(v: &Value) -> bool {
    match v {
        Value::Arr(a) => a.iter().any(has_index_key),
        Value::Obj(o) => o.0.iter().any(|(k, x)| is_index_key(k) || has_index_key(x)),
        _ => false,
    }
}

pub fn is_index_key(k: &str) -> bool {
    let b = k.as_bytes();
    if b.is_empty() || !b.iter().all(u8::is_ascii_digit) || (b.len() > 1 && b[0] == b'0') {
        return false;
    }
    k.parse::<u64>().is_ok_and(|n| n < 4_294_967_295)
}

const MAX_DEPTH: usize = 64;
const MAX_SAFE: i64 = 9_007_199_254_740_991;

struct Parser<'a> {
    b: &'a [u8],
    i: usize,
}

impl Parser<'_> {
    fn err(&self, what: &str) -> JsonError {
        JsonError::Unsupported(format!("{what} (konum {})", self.i))
    }
    fn ws(&mut self) {
        while self.i < self.b.len() && matches!(self.b[self.i], b' ' | b'\t' | b'\n' | b'\r') {
            self.i += 1;
        }
    }
    fn eat(&mut self, c: u8) -> Result<(), JsonError> {
        if self.b.get(self.i) == Some(&c) {
            self.i += 1;
            Ok(())
        } else {
            Err(self.err(&format!("beklenen {:?}", c as char)))
        }
    }
    fn lit(&mut self, s: &str, v: Value) -> Result<Value, JsonError> {
        if self.b[self.i..].starts_with(s.as_bytes()) {
            self.i += s.len();
            Ok(v)
        } else {
            Err(self.err("geçersiz değer"))
        }
    }
    fn value(&mut self, depth: usize) -> Result<Value, JsonError> {
        match self.b.get(self.i) {
            None => Err(self.err("beklenmeyen son")),
            Some(b'{') => {
                if depth >= MAX_DEPTH {
                    return Err(self.err("derinlik"));
                }
                self.i += 1;
                let mut o = Obj::new();
                self.ws();
                if self.b.get(self.i) == Some(&b'}') {
                    self.i += 1;
                    return Ok(Value::Obj(o));
                }
                loop {
                    self.ws();
                    let k = self.string()?;
                    if k == "__proto__" {
                        return Err(self.err("__proto__ anahtarı"));
                    }
                    self.ws();
                    self.eat(b':')?;
                    self.ws();
                    let v = self.value(depth + 1)?;
                    o.set(&k, v);
                    self.ws();
                    match self.b.get(self.i) {
                        Some(b',') => self.i += 1,
                        Some(b'}') => {
                            self.i += 1;
                            return Ok(Value::Obj(o));
                        }
                        _ => return Err(self.err("nesne")),
                    }
                }
            }
            Some(b'[') => {
                if depth >= MAX_DEPTH {
                    return Err(self.err("derinlik"));
                }
                self.i += 1;
                let mut a = Vec::new();
                self.ws();
                if self.b.get(self.i) == Some(&b']') {
                    self.i += 1;
                    return Ok(Value::Arr(a));
                }
                loop {
                    self.ws();
                    a.push(self.value(depth + 1)?);
                    self.ws();
                    match self.b.get(self.i) {
                        Some(b',') => self.i += 1,
                        Some(b']') => {
                            self.i += 1;
                            return Ok(Value::Arr(a));
                        }
                        _ => return Err(self.err("dizi")),
                    }
                }
            }
            Some(b'"') => Ok(Value::Str(self.string()?)),
            Some(b't') => self.lit("true", Value::Bool(true)),
            Some(b'f') => self.lit("false", Value::Bool(false)),
            Some(b'n') => self.lit("null", Value::Null),
            Some(b'-' | b'0'..=b'9') => self.number(),
            Some(_) => Err(self.err("geçersiz değer")),
        }
    }
    fn number(&mut self) -> Result<Value, JsonError> {
        let start = self.i;
        if self.b[self.i] == b'-' {
            self.i += 1;
        }
        let digits = self.i;
        while self.i < self.b.len() && self.b[self.i].is_ascii_digit() {
            self.i += 1;
        }
        let n = self.i - digits;
        if n == 0 || (n > 1 && self.b[digits] == b'0') {
            return Err(self.err("sayı"));
        }
        if matches!(self.b.get(self.i), Some(b'.' | b'e' | b'E')) {
            return Err(self.err("tamsayı dışı sayı"));
        }
        let text = std::str::from_utf8(&self.b[start..self.i]).map_err(|_| self.err("sayı"))?;
        if text == "-0" || n > 16 {
            return Err(self.err("sayı aralığı"));
        }
        let v: i64 = text.parse().map_err(|_| self.err("sayı"))?;
        if !(-MAX_SAFE..=MAX_SAFE).contains(&v) {
            return Err(self.err("sayı aralığı"));
        }
        Ok(Value::Int(v))
    }
    fn hex4(&mut self) -> Result<u32, JsonError> {
        let h = self
            .b
            .get(self.i..self.i + 4)
            .filter(|h| h.iter().all(u8::is_ascii_hexdigit))
            .ok_or_else(|| self.err("\\u"))?;
        let s = std::str::from_utf8(h).map_err(|_| self.err("\\u"))?;
        self.i += 4;
        u32::from_str_radix(s, 16).map_err(|_| self.err("\\u"))
    }
    fn string(&mut self) -> Result<String, JsonError> {
        self.eat(b'"')?;
        let mut out = String::new();
        loop {
            let start = self.i;
            while self.i < self.b.len()
                && !matches!(self.b[self.i], b'"' | b'\\')
                && self.b[self.i] >= 0x20
            {
                self.i += 1;
            }
            // girdi &str: sınırlar ASCII baytlarda olduğundan dilim geçerli UTF-8
            out.push_str(
                std::str::from_utf8(&self.b[start..self.i]).map_err(|_| self.err("utf8"))?,
            );
            match self.b.get(self.i) {
                Some(b'"') => {
                    self.i += 1;
                    return Ok(out);
                }
                Some(b'\\') => {
                    self.i += 1;
                    let c = *self.b.get(self.i).ok_or_else(|| self.err("kaçış"))?;
                    self.i += 1;
                    match c {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'/' => out.push('/'),
                        b'b' => out.push('\u{8}'),
                        b'f' => out.push('\u{c}'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        b'u' => {
                            let hi = self.hex4()?;
                            let cp = if (0xD800..0xDC00).contains(&hi) {
                                if self.b.get(self.i..self.i + 2) != Some(b"\\u") {
                                    return Err(self.err("tek vekil"));
                                }
                                self.i += 2;
                                let lo = self.hex4()?;
                                if !(0xDC00..0xE000).contains(&lo) {
                                    return Err(self.err("tek vekil"));
                                }
                                0x10000 + ((hi - 0xD800) << 10) + (lo - 0xDC00)
                            } else if (0xDC00..0xE000).contains(&hi) {
                                return Err(self.err("tek vekil"));
                            } else {
                                hi
                            };
                            out.push(char::from_u32(cp).ok_or_else(|| self.err("\\u"))?);
                        }
                        _ => return Err(self.err("kaçış")),
                    }
                }
                _ => return Err(self.err("dizgi")),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stringify_matches_json_stringify_vectors() {
        // beklenenler node -e 'console.log(JSON.stringify(...))' çıktısıdır
        let s = |x: &str| Value::Str(x.into());
        assert_eq!(stringify(&s("a\"b\\c/d")), r#""a\"b\\c/d""#);
        assert_eq!(
            stringify(&s("\u{8}\u{c}\n\r\t\u{1}\u{1f}\u{7f}")),
            "\"\\b\\f\\n\\r\\t\\u0001\\u001f\u{7f}\""
        );
        assert_eq!(
            stringify(&s("ğüşİı ✓ \u{2028}\u{2029} 😀")),
            "\"ğüşİı ✓ \u{2028}\u{2029} 😀\""
        );
        let mut o = Obj::new();
        o.set("b", Value::Int(1));
        o.set(
            "a",
            Value::Arr(vec![Value::Null, Value::Bool(true), Value::Int(-3)]),
        );
        o.set("b", Value::Int(2)); // yerinde güncelleme: sıra korunur
        assert_eq!(stringify(&Value::Obj(o)), r#"{"b":2,"a":[null,true,-3]}"#);
        assert_eq!(stringify(&Value::Obj(Obj::new())), "{}");
        assert_eq!(stringify(&Value::Arr(vec![])), "[]");
    }

    #[test]
    fn parse_round_trips_supported_subset() {
        // girdi → JSON.stringify(JSON.parse(girdi)) (node ile aynı)
        for (src, want) in [
            (
                r#" { "a" : [1, -2, true, false, null, "x"] , "b": {} } "#,
                r#"{"a":[1,-2,true,false,null,"x"],"b":{}}"#,
            ),
            (r#"{"a":1,"b":2,"a":3}"#, r#"{"a":3,"b":2}"#),
            (
                r#""\u00e7\ud83d\ude00\n\"\\\/\b\f\r\t""#,
                "\"ç😀\\n\\\"\\\\/\\b\\f\\r\\t\"",
            ),
            ("9007199254740991", "9007199254740991"),
            ("-9007199254740991", "-9007199254740991"),
            ("[]", "[]"),
            ("\t\r\n0\n", "0"),
        ] {
            let v = parse(src).unwrap_or_else(|e| panic!("{src}: {e:?}"));
            assert_eq!(stringify(&v), want, "{src}");
        }
    }

    #[test]
    fn parse_rejects_outside_subset() {
        let deep = format!("{}{}", "[".repeat(65), "]".repeat(65));
        for bad in [
            "",
            "1.5",
            "1e3",
            "-0",
            "01",
            "9007199254740992",
            "-9007199254740992",
            "\"\\ud800\"",
            "\"\\udc00x\"",
            "\"a\nb\"",
            "\u{feff}{}",
            "{\"a\":1,}",
            "[1,]",
            "{'a':1}",
            "nul",
            "\"\\x41\"",
            "{} x",
            "{\"__proto__\":1}",
            "\u{a0}1",
            deep.as_str(),
        ] {
            assert!(parse(bad).is_err(), "{bad:?}");
        }
        let ok_deep = format!("{}{}", "[".repeat(64), "]".repeat(64));
        assert!(parse(&ok_deep).is_ok());
    }

    #[test]
    fn index_like_keys_are_detected() {
        assert!(has_index_key(&parse(r#"{"a":{"10":1}}"#).unwrap()));
        assert!(has_index_key(&parse(r#"[{"0":1}]"#).unwrap()));
        assert!(!has_index_key(
            &parse(r#"{"a":{"01":1,"-1":2,"1.5":3,"4294967295":4}}"#).unwrap()
        ));
        assert!(has_index_key(&parse(r#"{"4294967294":1}"#).unwrap()));
    }
}
