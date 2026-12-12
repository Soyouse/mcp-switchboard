//! The JavaScript semantics the sync needs, exactly as V8 (Node 22) has them, and nothing more:
//! `JSON.parse`, `JSON.stringify` (compact or indented), `String(v)`, truthiness, an object's own-key ORDER
//! (array-index keys first, ascending, then the others in insertion order), `Object.keys`/`entries` of any value,
//! `v.key` with V8's TypeError on null/undefined, `trimEnd`, and the `$` patterns of a string replacement.
//! WARNING: an output file must be BYTE-IDENTICAL to the Node script's: never "simplify" a rule here (key order,
//! number formatting, escapes) without its test, each one is a byte of a real file.
//! Declared divergences (no real configuration carries them): a lone UTF-16 surrogate in a JSON string reads as
//! U+FFFD (Rust strings are UTF-8); a string index (`"abc"[0]`) counts code points, not UTF-16 units.
#![forbid(unsafe_code)]

mod json;
mod number;

pub use json::{parse, quote, stringify};
pub use number::number_to_string;

/// A JavaScript value as JSON can produce it (plus `undefined`, which `JSON.stringify` drops).
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Undefined,
    Null,
    Bool(bool),
    Number(f64),
    String(String),
    Array(Vec<Value>),
    Object(Obj),
}

/// An ordinary object: own properties in V8's order (index keys ascending first, then insertion order).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Obj(Vec<(String, Value)>);

/// `key` as an array index (`"0"`..`"4294967294"`, canonical form only), as V8 orders it.
pub fn array_index(key: &str) -> Option<u32> {
    if key.is_empty() || key.len() > 10 || (key.len() > 1 && key.starts_with('0')) || !key.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    key.parse::<u64>().ok().filter(|n| *n < u64::from(u32::MAX)).map(|n| n as u32)
}

impl Obj {
    pub fn new() -> Self {
        Obj(Vec::new())
    }

    /// `o[key] = value` (a data property): an existing key keeps its place, a new one takes V8's place.
    pub fn insert(&mut self, key: String, value: Value) {
        if let Some(slot) = self.0.iter_mut().find(|(k, _)| *k == key) {
            slot.1 = value;
            return;
        }
        match array_index(&key) {
            Some(i) => {
                let at = self.0.iter().position(|(k, _)| array_index(k).is_none_or(|j| j > i)).unwrap_or(self.0.len());
                self.0.insert(at, (key, value));
            }
            None => self.0.push((key, value)),
        }
    }

    pub fn get(&self, key: &str) -> Option<&Value> {
        self.0.iter().find(|(k, _)| k == key).map(|(_, v)| v)
    }

    pub fn remove(&mut self, key: &str) -> Option<Value> {
        let at = self.0.iter().position(|(k, _)| k == key)?;
        Some(self.0.remove(at).1)
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = (&String, &Value)> {
        self.0.iter().map(|(k, v)| (k, v))
    }
}

/// An object built from fields in order (each through `insert`).
pub fn object(fields: Vec<(&str, Value)>) -> Value {
    let mut o = Obj::new();
    for (k, v) in fields {
        o.insert(k.to_string(), v);
    }
    Value::Object(o)
}

/// The names `Object.prototype` carries: `({})[name]` is truthy for each.
pub const OBJECT_PROTO: [&str; 12] = [
    "__defineGetter__",
    "__defineSetter__",
    "__lookupGetter__",
    "__lookupSetter__",
    "__proto__",
    "constructor",
    "hasOwnProperty",
    "isPrototypeOf",
    "propertyIsEnumerable",
    "toLocaleString",
    "toString",
    "valueOf",
];

/// `Boolean(v)`.
pub fn truthy(v: &Value) -> bool {
    match v {
        Value::Undefined | Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => *n != 0.0 && !n.is_nan(),
        Value::String(s) => !s.is_empty(),
        Value::Array(_) | Value::Object(_) => true,
    }
}

/// `String(v)` (also a template literal's `${v}`).
pub fn to_string(v: &Value) -> String {
    match v {
        Value::Undefined => "undefined".into(),
        Value::Null => "null".into(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => number_to_string(*n),
        Value::String(s) => s.clone(),
        Value::Array(items) => items
            .iter()
            .map(|x| match x {
                Value::Undefined | Value::Null => String::new(),
                other => to_string(other),
            })
            .collect::<Vec<_>>()
            .join(","),
        Value::Object(_) => "[object Object]".into(),
    }
}

/// `Object.entries(v)` (also what `{...v}` and `Object.assign(o, v)` copy): an object's own properties, an
/// array's or a string's indexes; nothing for a number, a boolean, null or undefined.
pub fn own_entries(v: &Value) -> Vec<(String, Value)> {
    match v {
        Value::Object(o) => o.0.clone(),
        Value::Array(items) => items.iter().enumerate().map(|(i, x)| (i.to_string(), x.clone())).collect(),
        Value::String(s) => s.chars().enumerate().map(|(i, c)| (i.to_string(), Value::String(c.to_string()))).collect(),
        _ => Vec::new(),
    }
}

/// `Object.keys(v).length` for a value `Object.keys` accepts (null and undefined are guarded by the callers).
pub fn key_count(v: &Value) -> usize {
    match v {
        Value::Object(o) => o.len(),
        Value::Array(items) => items.len(),
        Value::String(s) => s.chars().count(),
        _ => 0,
    }
}

/// `v.key` for a data key no prototype names (`url`, `args`, `0`...): `Err` is V8's TypeError on null/undefined.
pub fn member(v: &Value, key: &str) -> Result<Value, String> {
    match v {
        Value::Null => Err(format!("Cannot read properties of null (reading '{key}')")),
        Value::Undefined => Err(format!("Cannot read properties of undefined (reading '{key}')")),
        Value::Object(o) => Ok(o.get(key).cloned().unwrap_or(Value::Undefined)),
        Value::Array(items) => Ok(array_index(key).and_then(|i| items.get(i as usize)).cloned().unwrap_or(Value::Undefined)),
        Value::String(s) => Ok(array_index(key).and_then(|i| s.chars().nth(i as usize)).map_or(Value::Undefined, |c| Value::String(c.to_string()))),
        _ => Ok(Value::Undefined),
    }
}

/// `v.key` on a value that cannot be null (the caller proved it).
pub fn get(v: &Value, key: &str) -> Value {
    member(v, key).unwrap_or(Value::Undefined)
}

/// JavaScript's WhiteSpace and LineTerminator code points (what `trim` removes; NOT Rust's `is_whitespace`).
pub fn is_js_space(c: char) -> bool {
    matches!(c, '\t' | '\n' | '\u{b}' | '\u{c}' | '\r' | ' ' | '\u{a0}' | '\u{1680}' | '\u{2000}'..='\u{200a}' | '\u{2028}' | '\u{2029}' | '\u{202f}' | '\u{205f}' | '\u{3000}' | '\u{feff}')
}

/// A regular expression's LineTerminator (what `.` never matches, what `^` follows in multiline mode).
pub fn is_line_terminator(c: char) -> bool {
    matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}')
}

/// `s.trimEnd()`.
pub fn trim_end(s: &str) -> &str {
    s.trim_end_matches(is_js_space)
}

/// The text a `$` pattern of a STRING replacement inserts, for a regular expression with no capture group:
/// `$$` `$&` `` $` `` `$'`; anything else after `$` (`$1`, `$<`, ...) stays literal.
pub fn substitution(replacement: &str, matched: &str, before: &str, after: &str) -> String {
    let mut out = String::with_capacity(replacement.len());
    let mut chars = replacement.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '$' {
            out.push(c);
            continue;
        }
        match chars.peek() {
            Some('$') => {
                out.push('$');
                chars.next();
            }
            Some('&') => {
                out.push_str(matched);
                chars.next();
            }
            Some('`') => {
                out.push_str(before);
                chars.next();
            }
            Some('\'') => {
                out.push_str(after);
                chars.next();
            }
            _ => out.push('$'),
        }
    }
    out
}

#[cfg(test)]
mod tests;
