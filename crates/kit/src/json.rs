//! JSON in one fixed form: keys sorted by their bytes, slashes left alone, numbers the way Swift's `JSONEncoder` prints them.
//! Drawings on disk are named by a hash of it, so the form stays as it is.

use crate::Date;
use serde::{Deserialize, Deserializer, Serialize, Serializer, de::DeserializeOwned};
use serde_json::{Value, ser::Formatter};
use std::io::{self, Write};

pub type Error = serde_json::Error;

/// The document's bytes. Any `Serialize` type works; its keys come out sorted.
pub fn to_vec<T: Serialize + ?Sized>(value: &T) -> Result<Vec<u8>, Error> {
    let mut out = Vec::new();
    value.serialize(&mut serde_json::Serializer::with_formatter(&mut out, SwiftNumbers))?;
    let mut sorted = Vec::with_capacity(out.len());
    Sorter { text: &out, at: 0 }.value(&mut sorted);
    Ok(sorted)
}

pub fn to_string<T: Serialize + ?Sized>(value: &T) -> Result<String, Error> {
    to_vec(value).map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
}

pub fn from_slice<T: DeserializeOwned>(bytes: &[u8]) -> Result<T, Error> {
    serde_json::from_slice(bytes)
}

struct SwiftNumbers;

impl Formatter for SwiftNumbers {
    fn write_f32<W: ?Sized + Write>(&mut self, writer: &mut W, value: f32) -> io::Result<()> {
        writer.write_all(number(value.into(), 0.0001f32.into(), 16_777_216.0, format!("{value}"), format!("{value:e}")).as_bytes())
    }

    fn write_f64<W: ?Sized + Write>(&mut self, writer: &mut W, value: f64) -> io::Result<()> {
        writer.write_all(number(value, 0.0001, 9_007_199_254_740_992.0, format!("{value}"), format!("{value:e}")).as_bytes())
    }
}

/// Swift turns to exponents below 0.0001 and above the last whole number the type holds exactly, and pads them to two digits.
fn number(value: f64, smallest: f64, largest: f64, plain: String, scientific: String) -> String {
    let size = value.abs();
    if size == 0.0 || (smallest..=largest).contains(&size) {
        return plain;
    }
    let Some((digits, exponent)) = scientific.split_once('e') else { return plain };
    let (sign, exponent) = match exponent.strip_prefix('-') {
        Some(rest) => ('-', rest),
        None => ('+', exponent),
    };
    format!("{digits}e{sign}{exponent:0>2}")
}

/// Sorts the keys of compact, valid JSON.
struct Sorter<'a> {
    text: &'a [u8],
    at: usize,
}

impl<'a> Sorter<'a> {
    fn peek(&self) -> u8 {
        self.text.get(self.at).copied().unwrap_or(0)
    }

    fn string(&mut self) -> &'a [u8] {
        let start = self.at;
        self.at += 1;
        while self.at < self.text.len() && self.peek() != b'"' {
            self.at += if self.peek() == b'\\' { 2 } else { 1 };
        }
        self.at = (self.at + 1).min(self.text.len());
        &self.text[start..self.at]
    }

    fn value(&mut self, out: &mut Vec<u8>) {
        match self.peek() {
            b'"' => out.extend_from_slice(self.string()),
            b'[' => {
                out.push(b'[');
                self.at += 1;
                while self.at < self.text.len() && self.peek() != b']' {
                    if self.peek() == b',' {
                        out.push(b',');
                        self.at += 1;
                    }
                    self.value(out);
                }
                out.push(b']');
                self.at += 1;
            }
            b'{' => {
                self.at += 1;
                let mut fields: Vec<(Vec<u8>, &[u8], Vec<u8>)> = Vec::new();
                while self.at < self.text.len() && self.peek() != b'}' {
                    if self.peek() == b',' {
                        self.at += 1;
                    }
                    let key = self.string();
                    self.at += 1;
                    let mut value = Vec::new();
                    self.value(&mut value);
                    fields.push((plain(key), key, value));
                }
                self.at += 1;
                fields.sort_by(|a, b| a.0.cmp(&b.0));
                out.push(b'{');
                for (index, (_, key, value)) in fields.iter().enumerate() {
                    if index > 0 {
                        out.push(b',');
                    }
                    out.extend_from_slice(key);
                    out.push(b':');
                    out.extend_from_slice(value);
                }
                out.push(b'}');
            }
            _ => {
                let start = self.at;
                while self.at < self.text.len() && !matches!(self.peek(), b',' | b']' | b'}') {
                    self.at += 1;
                }
                out.extend_from_slice(&self.text[start..self.at]);
            }
        }
    }
}

/// The key as it reads, for comparing.
fn plain(key: &[u8]) -> Vec<u8> {
    if key.contains(&b'\\')
        && let Ok(text) = serde_json::from_slice::<String>(key)
    {
        return text.into_bytes();
    }
    key[1..key.len().max(2) - 1].to_vec()
}

/// Every number as a `Double`, for the parts of a document this version can't read.
pub(crate) fn doubles(value: Value) -> Value {
    match value {
        Value::Number(number) => number.as_f64().and_then(serde_json::Number::from_f64).map_or(Value::Number(number), Value::Number),
        Value::Array(items) => Value::Array(items.into_iter().map(doubles).collect()),
        Value::Object(fields) => Value::Object(fields.into_iter().map(|(key, value)| (key, doubles(value))).collect()),
        other => other,
    }
}

/// What a float is compared and hashed by: 0 and -0 are the same.
pub(crate) fn bits(value: f32) -> u32 {
    (value + 0.0).to_bits()
}

/// Whole numbers, also when another tool wrote them as `120.0`.
pub(crate) fn whole<'de, D: Deserializer<'de>>(deserializer: D) -> Result<i64, D::Error> {
    let number = serde_json::Number::deserialize(deserializer)?;
    number
        .as_i64()
        .or_else(|| number.as_f64().filter(|v| v.fract() == 0.0 && v.abs() <= 9_007_199_254_740_992.0).map(|v| v as i64))
        .ok_or_else(|| serde::de::Error::custom(format!("Not a whole number: {number}")))
}

/// For `serde(with)`: "2026-12-23T16:27:03.412Z". Sorts as text.
pub mod date {
    use super::*;

    /// Cut to the millisecond, not rounded.
    pub fn text(date: Date) -> String {
        let cut = Date::from_millisecond(date.as_nanosecond().div_euclid(1_000_000) as i64).unwrap_or(date);
        format!("{cut:.3}")
    }

    pub fn parse(text: &str) -> Option<Date> {
        // jiff also reads a space for the T, which no document has.
        if text.as_bytes().get(10) != Some(&b'T') { None } else { text.parse().ok() }
    }

    pub fn serialize<S: Serializer>(date: &Date, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&text(*date))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Date, D::Error> {
        let text = String::deserialize(deserializer)?;
        parse(&text).ok_or_else(|| serde::de::Error::custom(format!("Not a date: {text}")))
    }
}

/// The same for a date that can be missing. Needs `default` and `skip_serializing_if = "Option::is_none"`.
pub mod date_option {
    use super::*;

    pub fn serialize<S: Serializer>(date: &Option<Date>, serializer: S) -> Result<S::Ok, S::Error> {
        match date {
            Some(date) => super::date::serialize(date, serializer),
            None => serializer.serialize_none(),
        }
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<Date>, D::Error> {
        let Some(text) = Option::<String>::deserialize(deserializer)? else { return Ok(None) };
        super::date::parse(&text).map(Some).ok_or_else(|| serde::de::Error::custom(format!("Not a date: {text}")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    /// Right-hand sides printed by Swift's `JSONEncoder`.
    #[test]
    fn numbers_look_as_in_swift() {
        let floats: [f32; 30] = [
            0.0,
            -0.0,
            1.0,
            -1.0,
            0.1,
            0.33333334,
            0.0001,
            0.00011,
            0.00009,
            0.000099,
            1e-5,
            1.5e-7,
            123456.7,
            1e6,
            16777215.0,
            16777216.0,
            16777218.0,
            33554432.0,
            1e8,
            1e10,
            1.234e12,
            3.4028235e38,
            1e-45,
            0.001,
            8388607.5,
            4194303.8,
            1.1754944e-38,
            9999999.0,
            1e7,
            123456790.0,
        ];
        assert_eq!(
            to_string(&floats[..]).unwrap(),
            "[0,-0,1,-1,0.1,0.33333334,0.0001,0.00011,9e-05,9.9e-05,1e-05,1.5e-07,123456.7,1000000,16777215,16777216,1.6777218e+07,\
             3.3554432e+07,1e+08,1e+10,1.234e+12,3.4028235e+38,1e-45,0.001,8388607.5,4194303.8,1.1754944e-38,9999999,10000000,1.2345679e+08]"
        );
        let doubles: [f64; 14] = [
            0.0,
            1.0,
            0.1,
            0.0001,
            0.00009999,
            1e10,
            1e15,
            9007199254740992.0,
            9007199254740994.0,
            1e16,
            1.5e300,
            5e-324,
            123456789.125,
            1.7976931348623157e308,
        ];
        assert_eq!(
            to_string(&doubles).unwrap(),
            "[0,1,0.1,0.0001,9.999e-05,10000000000,1000000000000000,9007199254740992,9.007199254740994e+15,1e+16,1.5e+300,5e-324,\
             123456789.125,1.7976931348623157e+308]"
        );
    }

    #[test]
    fn text_and_keys_look_as_in_swift() {
        assert_eq!(
            to_string("a/b\"\\\u{8}\u{c}\n\r\t\u{0}\u{1f}\u{7f}é\u{2028}光😀").unwrap(),
            "\"a/b\\\"\\\\\\b\\f\\n\\r\\t\\u0000\\u001f\u{7f}é\u{2028}光😀\""
        );
        let keys = ["b", "a", "B", "a10", "a9", "é", "_", "ab", "a b", "\u{ffff}", "😀", "", "\"", "\n"];
        let written = to_string(&serde_json::Value::Object(keys.iter().map(|key| ((*key).to_owned(), 1.into())).collect())).unwrap();
        assert_eq!(
            written,
            "{\"\":1,\"\\n\":1,\"\\\"\":1,\"B\":1,\"_\":1,\"a\":1,\"a b\":1,\"a10\":1,\"a9\":1,\"ab\":1,\"b\":1,\"é\":1,\"\u{ffff}\":1,\"😀\":1}"
        );
        let nested: BTreeMap<&str, serde_json::Value> =
            [("z", serde_json::json!([{"b": [], "a": {}}, "x,]}", null])), ("a", true.into())].into();
        assert_eq!(to_string(&nested).unwrap(), r#"{"a":true,"z":[{"a":{},"b":[]},"x,]}",null]}"#);
    }

    #[test]
    fn dates_are_cut_to_the_millisecond_and_stay_there() {
        let date: Date = "2026-12-23T16:27:03.4129Z".parse().unwrap();
        assert_eq!(date::text(date), "2026-12-23T16:27:03.412Z");
        for millisecond in 0..1000 {
            let text = format!("2026-12-23T16:27:03.{millisecond:03}Z");
            assert_eq!(date::parse(&text).map(date::text), Some(text));
        }
        assert_eq!(date::parse("2026-12-23T16:27:03+01:00"), date::parse("2026-12-23T15:27:03Z"));
        assert!(date::parse("2026-12-23 16:27:03Z").is_none() && date::parse("2026-12-23").is_none() && date::parse("é").is_none());
    }
}
