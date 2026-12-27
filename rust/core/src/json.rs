//! `JSON.stringify` output for `serde_json::Value` (with `preserve_order`):
//! numbers as ECMAScript `Number.prototype.toString` prints them, strings
//! escaped as V8 does, keys in insertion order.

use serde_json::Value;
use std::fmt::Write;

/// JS `Math.round`: halves round up (toward +infinity).
pub fn js_round(x: f64) -> f64 {
    (x + 0.5).floor()
}

/// A JS number as a JSON value: integers stay integers, NaN and the
/// infinities become null (as `JSON.stringify` writes them).
pub fn num(f: f64) -> Value {
    if !f.is_finite() {
        Value::Null
    } else if f == f.trunc() && f.abs() < 9.007_199_254_740_992e15 {
        Value::from(f as i64)
    } else {
        Value::from(f)
    }
}

/// Compact `JSON.stringify(v)`.
pub fn stringify(v: &Value) -> String {
    let mut out = String::new();
    write_value(&mut out, v, None, 0);
    out
}

/// `JSON.stringify(v, null, indent)`.
pub fn stringify_pretty(v: &Value, indent: usize) -> String {
    let mut out = String::new();
    write_value(&mut out, v, Some(indent), 0);
    out
}

/// ECMAScript Number-to-String.
pub fn number(f: f64) -> String {
    if !f.is_finite() {
        return "null".into(); // JSON.stringify(NaN/Infinity)
    }
    if f == 0.0 {
        return "0".into(); // also -0
    }
    ryu_js::Buffer::new().format_finite(f).to_string()
}

fn write_str(out: &mut String, s: &str) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

fn newline(out: &mut String, indent: Option<usize>, depth: usize) {
    if let Some(n) = indent {
        out.push('\n');
        out.push_str(&" ".repeat(n * depth));
    }
}

fn write_value(out: &mut String, v: &Value, indent: Option<usize>, depth: usize) {
    match v {
        Value::Null => out.push_str("null"),
        Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Value::Number(n) => match (n.as_i64(), n.as_u64()) {
            (Some(i), _) => out.push_str(&i.to_string()),
            (_, Some(u)) => out.push_str(&number(u as f64)),
            _ => out.push_str(&number(n.as_f64().unwrap_or(f64::NAN))),
        },
        Value::String(s) => write_str(out, s),
        Value::Array(a) => {
            if a.is_empty() {
                out.push_str("[]");
                return;
            }
            out.push('[');
            for (i, item) in a.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                newline(out, indent, depth + 1);
                write_value(out, item, indent, depth + 1);
            }
            newline(out, indent, depth);
            out.push(']');
        }
        Value::Object(m) => {
            if m.is_empty() {
                out.push_str("{}");
                return;
            }
            out.push('{');
            for (i, (k, item)) in m.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                newline(out, indent, depth + 1);
                write_str(out, k);
                out.push(':');
                if indent.is_some() {
                    out.push(' ');
                }
                write_value(out, item, indent, depth + 1);
            }
            newline(out, indent, depth);
            out.push('}');
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn numbers_print_like_javascript() {
        let v: Value = serde_json::from_str(r#"[100.0, 0.1, 1e21, 1.5e-7, -0.0, 123456789012, 0.000001]"#).unwrap();
        assert_eq!(stringify(&v), "[100,0.1,1e+21,1.5e-7,0,123456789012,0.000001]");
    }

    #[test]
    fn keys_keep_insertion_order_and_pretty_matches() {
        let v = json!({"b": 1, "a": [true, null], "e": {}, "s": "q\"\u{1}"});
        assert_eq!(stringify(&v), r#"{"b":1,"a":[true,null],"e":{},"s":"q\"\u0001"}"#);
        assert_eq!(stringify_pretty(&json!({"a": [1]}), 2), "{\n  \"a\": [\n    1\n  ]\n}");
    }
}
