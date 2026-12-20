//! Canonical JSON and SHA-256, matching `canonicalJson` and `sha256` in `packages/receipts/src/index.ts`.
//!
//! Rules (same as TypeScript): object keys sorted by UTF-16 code units, no spaces, arrays in order,
//! strings written like `JSON.stringify`. Numbers are limited to whole numbers up to 2^53 - 1: that
//! is where JavaScript and Rust agree exactly. Anything else is an error, never a guess.

use serde_json::Value;
use sha2::{Digest, Sha256};
use std::fmt;

/// Largest whole number JavaScript holds exactly (`Number.MAX_SAFE_INTEGER`).
const MAX_SAFE: i64 = 9_007_199_254_740_991;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CanonicalError {
    /// A fraction, an exponent form that is not a whole number, or a number beyond 2^53 - 1.
    UnsupportedNumber(String),
}

impl fmt::Display for CanonicalError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CanonicalError::UnsupportedNumber(n) => {
                write!(f, "number {n} is not a whole number within 2^53 - 1")
            }
        }
    }
}

impl std::error::Error for CanonicalError {}

/// Lowercase hex SHA-256 of the bytes.
pub fn sha256_hex(data: &[u8]) -> String {
    Sha256::digest(data)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// Canonical JSON text of a value.
pub fn canonical_json(value: &Value) -> Result<String, CanonicalError> {
    let mut out = String::new();
    write_value(value, &mut out)?;
    Ok(out)
}

fn write_value(value: &Value, out: &mut String) -> Result<(), CanonicalError> {
    match value {
        Value::Null => out.push_str("null"),
        Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Value::Number(n) => out.push_str(&number_text(n)?),
        Value::String(s) => write_string(s, out),
        Value::Array(items) => {
            out.push('[');
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_value(item, out)?;
            }
            out.push(']');
        }
        Value::Object(map) => {
            // JavaScript sorts keys with `<`, which compares UTF-16 code units. Rust compares UTF-8
            // bytes, which differs for characters above U+FFFF versus U+E000 to U+FFFF.
            let mut entries: Vec<(&String, &Value)> = map.iter().collect();
            entries.sort_by(|a, b| a.0.encode_utf16().cmp(b.0.encode_utf16()));
            out.push('{');
            for (i, (key, item)) in entries.into_iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_string(key, out);
                out.push(':');
                write_value(item, out)?;
            }
            out.push('}');
        }
    }
    Ok(())
}

fn number_text(n: &serde_json::Number) -> Result<String, CanonicalError> {
    let bad = || CanonicalError::UnsupportedNumber(n.to_string());
    if let Some(i) = n.as_i64() {
        return if i.abs() <= MAX_SAFE {
            Ok(i.to_string())
        } else {
            Err(bad())
        };
    }
    if n.is_u64() {
        return Err(bad()); // above i64::MAX, so above 2^53 - 1
    }
    let f = n.as_f64().ok_or_else(bad)?;
    // `1.0` and `1e2` are whole numbers: JavaScript prints them as `1` and `100`. `-0` prints as `0`.
    if f.is_finite() && f.fract() == 0.0 && f.abs() <= MAX_SAFE as f64 {
        Ok((f as i64).to_string())
    } else {
        Err(bad())
    }
}

/// Same escapes as `JSON.stringify`: quote, backslash, `\b \t \n \f \r`, other controls as `\u00xx`.
/// Everything else (including non-ASCII, U+2028 and DEL) is written as is.
fn write_string(s: &str, out: &mut String) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{08}' => out.push_str("\\b"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\u{0c}' => out.push_str("\\f"),
            '\r' => out.push_str("\\r"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn sha256_known_answer() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn key_order_does_not_change_the_bytes() {
        assert_eq!(
            canonical_json(&json!({"b": 1, "a": {"d": 2, "c": 3}})).unwrap(),
            r#"{"a":{"c":3,"d":2},"b":1}"#
        );
    }

    #[test]
    fn keys_sort_by_utf16_units_not_utf8_bytes() {
        // U+FF5E (one UTF-16 unit 0xFF5E) versus U+1F600 (units 0xD83D 0xDE00): UTF-16 puts the emoji first.
        assert_eq!(
            canonical_json(&json!({"\u{ff5e}": 1, "\u{1f600}": 2})).unwrap(),
            "{\"\u{1f600}\":2,\"\u{ff5e}\":1}"
        );
    }

    #[test]
    fn whole_numbers_only() {
        assert_eq!(
            canonical_json(&json!([1, -0.0, 1.0, 1e2, 9007199254740991i64])).unwrap(),
            "[1,0,1,100,9007199254740991]"
        );
        for bad in ["1.5", "9007199254740992", "1e300", "18446744073709551615"] {
            let v: Value = serde_json::from_str(bad).unwrap();
            assert!(canonical_json(&v).is_err(), "{bad} should be refused");
        }
    }
}
