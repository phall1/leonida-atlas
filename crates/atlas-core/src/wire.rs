//! Serde helpers that let one set of types serve both the compact binary
//! bundle (postcard, positional) and the JSON API (keyed, sparse).
//!
//! JSON drops absent optional fields and writes whole numbers without a
//! fraction, as JavaScript does. Postcard is positional, so while encoding a
//! bundle nothing may be skipped: [`encoding_binary`] switches that off.

use serde::de::{self, Deserializer, MapAccess, SeqAccess, Visitor};
use serde::ser::{SerializeMap, Serializer};
use serde::{Deserialize, Serialize};
use std::cell::Cell;
use std::fmt;

thread_local! {
    static BINARY: Cell<bool> = const { Cell::new(false) };
}

/// Runs `f` with optional fields always written, for positional encoders.
pub fn encoding_binary<T>(f: impl FnOnce() -> T) -> T {
    BINARY.with(|b| b.set(true));
    let out = f();
    BINARY.with(|b| b.set(false));
    out
}

/// `skip_serializing_if` for optional fields: skip in JSON, never in the bundle.
pub fn skip_none<T>(value: &Option<T>) -> bool {
    value.is_none() && !BINARY.with(Cell::get)
}

/// A JSON number that prints like JavaScript: `5`, not `5.0`.
#[derive(Clone, Copy, Debug, Default, PartialEq, PartialOrd)]
pub struct Num(pub f64);

impl Num {
    pub fn get(self) -> f64 {
        self.0
    }
}

impl From<f64> for Num {
    fn from(v: f64) -> Self {
        Num(v)
    }
}

/// Writes a finite float the way `JSON.stringify` would.
pub fn serialize_js_number<S: Serializer>(v: f64, s: S) -> Result<S::Ok, S::Error> {
    if !s.is_human_readable() {
        return s.serialize_f64(v);
    }
    if v.fract() == 0.0 && v.abs() < 9.007_199_254_740_992e15 {
        if v == 0.0 {
            return s.serialize_i64(0);
        }
        return s.serialize_i64(v as i64);
    }
    if v.is_finite() {
        s.serialize_f64(v)
    } else {
        s.serialize_unit()
    }
}

impl Serialize for Num {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        serialize_js_number(self.0, s)
    }
}

impl<'de> Deserialize<'de> for Num {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        f64::deserialize(d).map(Num)
    }
}

/// A place attribute: text, number or flag.
#[derive(Clone, Debug, PartialEq)]
pub enum Scalar {
    Str(String),
    Num(f64),
    Bool(bool),
}

impl Scalar {
    /// `String(value)` in JavaScript.
    pub fn js_string(&self) -> String {
        match self {
            Scalar::Str(s) => s.clone(),
            Scalar::Num(n) => js_number_string(*n),
            Scalar::Bool(b) => b.to_string(),
        }
    }
}

/// `String(n)`: JavaScript's Number-to-string, from the shortest
/// round-trip digits. `NaN` and infinities print as JavaScript does.
pub fn js_number_string(n: f64) -> String {
    if n.is_nan() {
        return "NaN".into();
    }
    if n.is_infinite() {
        return if n > 0.0 {
            "Infinity".into()
        } else {
            "-Infinity".into()
        };
    }
    if n == 0.0 {
        return "0".into();
    }
    let sign = if n < 0.0 { "-" } else { "" };
    let (digits, point) = shortest_digits(n.abs());
    format!("{sign}{}", place_point(&digits, point))
}

/// The shortest round-trip digits of a positive finite number, and where the
/// decimal point goes (`value = 0.digits × 10^point`).
fn shortest_digits(n: f64) -> (String, i32) {
    let scientific = format!("{n:e}");
    let (mantissa, exponent) = scientific.split_once('e').unwrap_or((&scientific, "0"));
    let digits: String = mantissa.chars().filter(char::is_ascii_digit).collect();
    let digits = digits.trim_end_matches('0').to_owned();
    (
        if digits.is_empty() {
            "0".into()
        } else {
            digits
        },
        exponent.parse::<i32>().unwrap_or(0) + 1,
    )
}

/// ECMAScript Number::toString layout for digits `d` and point position `n`.
fn place_point(d: &str, n: i32) -> String {
    let k = d.len() as i32;
    if k <= n && n <= 21 {
        return format!("{d}{}", "0".repeat((n - k) as usize));
    }
    if 0 < n && n <= 21 {
        let (int, frac) = d.split_at(n as usize);
        return format!("{int}.{frac}");
    }
    if -6 < n && n <= 0 {
        return format!("0.{}{d}", "0".repeat((-n) as usize));
    }
    let e = n - 1;
    let exponent = if e >= 0 {
        format!("e+{e}")
    } else {
        format!("e-{}", -e)
    };
    match d.split_at(1) {
        (first, "") => format!("{first}{exponent}"),
        (first, rest) => format!("{first}.{rest}{exponent}"),
    }
}

/// `JSON.stringify(value)`: compact JSON with numbers written as JavaScript
/// writes them (`0.0000051`, not `5.1e-6`), for byte-identical responses.
pub fn to_js_json(value: &serde_json::Value) -> String {
    let mut out = String::new();
    write_js_json(value, &mut out);
    out
}

fn write_js_json(value: &serde_json::Value, out: &mut String) {
    use serde_json::Value;
    match value {
        Value::Number(n) => out.push_str(&json_number(n)),
        Value::Array(items) => {
            out.push('[');
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_js_json(item, out);
            }
            out.push(']');
        }
        Value::Object(map) => {
            out.push('{');
            for (i, (key, item)) in map.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                out.push_str(&serde_json::to_string(key).unwrap_or_default());
                out.push(':');
                write_js_json(item, out);
            }
            out.push('}');
        }
        other => out.push_str(&serde_json::to_string(other).unwrap_or_default()),
    }
}

fn json_number(n: &serde_json::Number) -> String {
    if n.is_f64() {
        return n.as_f64().map_or_else(|| "null".into(), js_number_string);
    }
    n.to_string()
}

#[derive(Serialize, Deserialize)]
enum ScalarBin {
    Str(String),
    Num(f64),
    Bool(bool),
}

impl Serialize for Scalar {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        if !s.is_human_readable() {
            let bin = match self {
                Scalar::Str(v) => ScalarBin::Str(v.clone()),
                Scalar::Num(v) => ScalarBin::Num(*v),
                Scalar::Bool(v) => ScalarBin::Bool(*v),
            };
            return bin.serialize(s);
        }
        match self {
            Scalar::Str(v) => s.serialize_str(v),
            Scalar::Num(v) => serialize_js_number(*v, s),
            Scalar::Bool(v) => s.serialize_bool(*v),
        }
    }
}

impl<'de> Deserialize<'de> for Scalar {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        if !d.is_human_readable() {
            return Ok(match ScalarBin::deserialize(d)? {
                ScalarBin::Str(v) => Scalar::Str(v),
                ScalarBin::Num(v) => Scalar::Num(v),
                ScalarBin::Bool(v) => Scalar::Bool(v),
            });
        }
        match serde_json::Value::deserialize(d)? {
            serde_json::Value::String(v) => Ok(Scalar::Str(v)),
            serde_json::Value::Bool(v) => Ok(Scalar::Bool(v)),
            serde_json::Value::Number(v) => Ok(Scalar::Num(v.as_f64().unwrap_or(0.0))),
            other => Err(de::Error::custom(format!(
                "expected a string, number or boolean, got {other}"
            ))),
        }
    }
}

/// A JSON object whose key order is kept, as JavaScript keeps it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct OrderedMap<V>(pub Vec<(String, V)>);

impl<V> OrderedMap<V> {
    pub fn get(&self, key: &str) -> Option<&V> {
        self.0.iter().find(|(k, _)| k == key).map(|(_, v)| v)
    }
    pub fn values(&self) -> impl Iterator<Item = &V> {
        self.0.iter().map(|(_, v)| v)
    }
}

impl<V: Serialize> Serialize for OrderedMap<V> {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let mut map = s.serialize_map(Some(self.0.len()))?;
        for (k, v) in &self.0 {
            map.serialize_entry(k, v)?;
        }
        map.end()
    }
}

impl<'de, V: Deserialize<'de>> Deserialize<'de> for OrderedMap<V> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct MapVisitor<V>(std::marker::PhantomData<V>);
        impl<'de, V: Deserialize<'de>> Visitor<'de> for MapVisitor<V> {
            type Value = OrderedMap<V>;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("a map")
            }
            fn visit_map<A: MapAccess<'de>>(self, mut access: A) -> Result<Self::Value, A::Error> {
                let mut out = Vec::with_capacity(access.size_hint().unwrap_or(0));
                while let Some(entry) = access.next_entry()? {
                    out.push(entry);
                }
                Ok(OrderedMap(out))
            }
        }
        d.deserialize_map(MapVisitor(std::marker::PhantomData))
    }
}

/// A fact value: null, text, number, flag or a list of text.
#[derive(Clone, Debug, PartialEq)]
pub enum FactValue {
    Null,
    Str(String),
    Num(f64),
    Bool(bool),
    List(Vec<String>),
}

#[derive(Serialize, Deserialize)]
enum FactValueBin {
    Null,
    Str(String),
    Num(f64),
    Bool(bool),
    List(Vec<String>),
}

impl FactValue {
    pub fn is_null(&self) -> bool {
        matches!(self, FactValue::Null)
    }
    pub fn as_num(&self) -> Option<f64> {
        match self {
            FactValue::Num(n) => Some(*n),
            _ => None,
        }
    }
    /// JavaScript truthiness.
    pub fn truthy(&self) -> bool {
        match self {
            FactValue::Null => false,
            FactValue::Str(s) => !s.is_empty(),
            FactValue::Num(n) => *n != 0.0 && !n.is_nan(),
            FactValue::Bool(b) => *b,
            FactValue::List(_) => true,
        }
    }
    /// `String(value)` in JavaScript.
    pub fn js_string(&self) -> String {
        match self {
            FactValue::Null => "null".into(),
            FactValue::Str(s) => s.clone(),
            FactValue::Num(n) => js_number_string(*n),
            FactValue::Bool(b) => b.to_string(),
            FactValue::List(items) => items.join(","),
        }
    }
}

impl Serialize for FactValue {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        if !s.is_human_readable() {
            let bin = match self {
                FactValue::Null => FactValueBin::Null,
                FactValue::Str(v) => FactValueBin::Str(v.clone()),
                FactValue::Num(v) => FactValueBin::Num(*v),
                FactValue::Bool(v) => FactValueBin::Bool(*v),
                FactValue::List(v) => FactValueBin::List(v.clone()),
            };
            return bin.serialize(s);
        }
        match self {
            FactValue::Null => s.serialize_unit(),
            FactValue::Str(v) => s.serialize_str(v),
            FactValue::Num(v) => serialize_js_number(*v, s),
            FactValue::Bool(v) => s.serialize_bool(*v),
            FactValue::List(v) => v.serialize(s),
        }
    }
}

impl<'de> Deserialize<'de> for FactValue {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        if !d.is_human_readable() {
            return Ok(match FactValueBin::deserialize(d)? {
                FactValueBin::Null => FactValue::Null,
                FactValueBin::Str(v) => FactValue::Str(v),
                FactValueBin::Num(v) => FactValue::Num(v),
                FactValueBin::Bool(v) => FactValue::Bool(v),
                FactValueBin::List(v) => FactValue::List(v),
            });
        }
        d.deserialize_any(FactValueVisitor)
    }
}

struct FactValueVisitor;

impl<'de> Visitor<'de> for FactValueVisitor {
    type Value = FactValue;
    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("null, a string, a number, a boolean or a list of strings")
    }
    fn visit_unit<E>(self) -> Result<FactValue, E> {
        Ok(FactValue::Null)
    }
    fn visit_none<E>(self) -> Result<FactValue, E> {
        Ok(FactValue::Null)
    }
    fn visit_str<E>(self, v: &str) -> Result<FactValue, E> {
        Ok(FactValue::Str(v.to_owned()))
    }
    fn visit_string<E>(self, v: String) -> Result<FactValue, E> {
        Ok(FactValue::Str(v))
    }
    fn visit_bool<E>(self, v: bool) -> Result<FactValue, E> {
        Ok(FactValue::Bool(v))
    }
    fn visit_f64<E>(self, v: f64) -> Result<FactValue, E> {
        Ok(FactValue::Num(v))
    }
    fn visit_i64<E>(self, v: i64) -> Result<FactValue, E> {
        Ok(FactValue::Num(v as f64))
    }
    fn visit_u64<E>(self, v: u64) -> Result<FactValue, E> {
        Ok(FactValue::Num(v as f64))
    }
    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<FactValue, A::Error> {
        let mut items = Vec::new();
        while let Some(item) = seq.next_element::<String>()? {
            items.push(item);
        }
        Ok(FactValue::List(items))
    }
}

/// JavaScript `Math.round`: halves round up.
pub fn js_round(v: f64) -> f64 {
    (v + 0.5).floor()
}

/// `Number.prototype.toFixed(1)`.
pub fn to_fixed1(v: f64) -> String {
    format!("{:.1}", js_round(v * 10.0) / 10.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_print_as_javascript_does() {
        for (n, want) in [
            (5.0, "5"),
            (-0.5, "-0.5"),
            (0.0000051, "0.0000051"),
            (1e-7, "1e-7"),
            (1.5e-7, "1.5e-7"),
            (123456789012345680000.0, "123456789012345680000"),
            (1e21, "1e+21"),
            (2.5e22, "2.5e+22"),
            (0.1, "0.1"),
            (8.7, "8.7"),
            (-25.123, "-25.123"),
            (1e16, "10000000000000000"),
        ] {
            assert_eq!(js_number_string(n), want, "{n}");
        }
    }

    #[test]
    fn json_is_written_as_json_stringify_writes_it() {
        let value = serde_json::json!({ "a": [0.0000051, 2, "x\u{2028}\""], "b": null, "c": 1.5 });
        assert_eq!(
            to_js_json(&value),
            "{\"a\":[0.0000051,2,\"x\u{2028}\\\"\"],\"b\":null,\"c\":1.5}"
        );
    }
}
