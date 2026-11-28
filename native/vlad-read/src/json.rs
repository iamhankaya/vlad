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
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JsonError {
    /// Sözdizimi hatası ya da alt küme dışı (float, tek vekil, derinlik)
    Unsupported(String),
    NotImplemented,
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
pub fn parse(_raw: &str) -> Result<Value, JsonError> {
    Err(JsonError::NotImplemented) // uygulama fazı (T20261128-22): push-guard json.rs'in yinelemeli ayrıştırıcısından ağaç kuran sürüm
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
}
