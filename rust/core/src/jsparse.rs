//! `JSON.parse` with V8's (Node 22) error messages, which Express echoes on
//! its malformed-JSON page and the card registry reports as `card_errors`.
//! Port of the error paths of V8's `JsonParser` (src/json/json-parser.cc).

use serde_json::{Map, Number, Value};

struct P<'a> {
    src: &'a str,
    chars: Vec<char>,
    i: usize,
}

const MAX_CONTEXT: usize = 10;
const MIN_LEN_FOR_CONTEXT: usize = MAX_CONTEXT * 2 + 1;

/// Parse like `JSON.parse`; `Err` carries V8's message.
pub fn parse(src: &str) -> Result<Value, String> {
    let mut p = P { src, chars: src.chars().collect(), i: 0 };
    p.ws();
    let v = p.value()?;
    p.ws();
    if p.i < p.chars.len() {
        return Err(p.at("Unexpected non-whitespace character after JSON", p.i).replace("after JSON in JSON at", "after JSON at"));
    }
    Ok(v)
}

impl P<'_> {
    fn peek(&self) -> Option<char> {
        self.chars.get(self.i).copied()
    }

    fn ws(&mut self) {
        while matches!(self.peek(), Some(' ' | '\t' | '\n' | '\r')) {
            self.i += 1;
        }
    }

    /// UTF-16 offset of char index `i`.
    fn utf16(&self, i: usize) -> usize {
        self.chars[..i.min(self.chars.len())].iter().map(|c| c.len_utf16()).sum()
    }

    /// `<msg> in JSON at position N (line L column C)`.
    fn at(&self, msg: &str, i: usize) -> String {
        let line = self.chars[..i.min(self.chars.len())].iter().filter(|c| **c == '\n').count() + 1;
        let line_start = self.chars[..i.min(self.chars.len())].iter().rposition(|c| *c == '\n').map(|j| j + 1).unwrap_or(0);
        let column = self.utf16(i) - self.utf16(line_start) + 1;
        format!("{msg} in JSON at position {} (line {line} column {column})", self.utf16(i))
    }

    fn eos(&self) -> String {
        "Unexpected end of JSON input".to_string()
    }

    /// V8's ReportUnexpectedToken for an ordinary character.
    fn unexpected(&self, i: usize) -> String {
        let Some(c) = self.chars.get(i) else { return self.eos() };
        if matches!(self.src, "NaN" | "Infinity" | "undefined" | "[object Object]") {
            return format!("\"{}\" is not valid JSON", self.src);
        }
        let len = self.chars.len();
        let src = if len < MIN_LEN_FOR_CONTEXT {
            format!("\"{}\"", self.src)
        } else {
            let start = i.saturating_sub(MAX_CONTEXT);
            let end = (i + MAX_CONTEXT).min(len);
            let sub: String = self.chars[start..end].iter().collect();
            match (start == 0, end == len) {
                (true, _) => format!("\"{sub}\"..."),
                (false, true) => format!("...\"{sub}\""),
                (false, false) => format!("...\"{sub}\"..."),
            }
        };
        format!("Unexpected token '{c}', {src} is not valid JSON")
    }

    fn value(&mut self) -> Result<Value, String> {
        match self.peek() {
            None => Err(self.eos()),
            Some('{') => self.object(),
            Some('[') => self.array(),
            Some('"') => Ok(Value::String(self.string()?)),
            Some('-' | '0'..='9') => self.number(),
            Some('t') => self.literal("true", Value::Bool(true)),
            Some('f') => self.literal("false", Value::Bool(false)),
            Some('n') => self.literal("null", Value::Null),
            Some(_) => Err(self.unexpected(self.i)),
        }
    }

    fn literal(&mut self, word: &str, v: Value) -> Result<Value, String> {
        for expected in word.chars() {
            match self.peek() {
                None => return Err(self.eos()),
                Some(c) if c == expected => self.i += 1,
                Some(_) => return Err(self.unexpected(self.i)),
            }
        }
        Ok(v)
    }

    fn object(&mut self) -> Result<Value, String> {
        self.i += 1;
        let mut map = Map::new();
        self.ws();
        if self.peek() == Some('}') {
            self.i += 1;
            return Ok(Value::Object(map));
        }
        let mut first = true;
        loop {
            if self.peek() != Some('"') {
                let msg = if first { "Expected property name or '}'" } else { "Expected double-quoted property name" };
                return Err(self.at(msg, self.i));
            }
            let key = self.string()?;
            self.ws();
            if self.peek() != Some(':') {
                return Err(self.at("Expected ':' after property name", self.i));
            }
            self.i += 1;
            self.ws();
            let v = self.value()?;
            map.insert(key, v);
            self.ws();
            match self.peek() {
                Some(',') => {
                    self.i += 1;
                    self.ws();
                    first = false;
                }
                Some('}') => {
                    self.i += 1;
                    return Ok(Value::Object(map));
                }
                _ => return Err(self.at("Expected ',' or '}' after property value", self.i)),
            }
        }
    }

    fn array(&mut self) -> Result<Value, String> {
        self.i += 1;
        let mut out = Vec::new();
        self.ws();
        if self.peek() == Some(']') {
            self.i += 1;
            return Ok(Value::Array(out));
        }
        loop {
            out.push(self.value()?);
            self.ws();
            match self.peek() {
                Some(',') => {
                    self.i += 1;
                    self.ws();
                }
                Some(']') => {
                    self.i += 1;
                    return Ok(Value::Array(out));
                }
                _ => return Err(self.at("Expected ',' or ']' after array element", self.i)),
            }
        }
    }

    fn string(&mut self) -> Result<String, String> {
        self.i += 1;
        let mut out = String::new();
        let mut pending_high: Option<u16> = None;
        loop {
            let Some(c) = self.peek() else {
                return Err(self.at("Unterminated string", self.i));
            };
            match c {
                '"' => {
                    self.i += 1;
                    if pending_high.take().is_some() {
                        out.push('\u{FFFD}');
                    }
                    return Ok(out);
                }
                '\\' => {
                    self.i += 1;
                    let Some(e) = self.peek() else { return Err(self.at("Unterminated string", self.i)) };
                    let simple = match e {
                        '"' => Some('"'),
                        '\\' => Some('\\'),
                        '/' => Some('/'),
                        'b' => Some('\u{8}'),
                        'f' => Some('\u{c}'),
                        'n' => Some('\n'),
                        'r' => Some('\r'),
                        't' => Some('\t'),
                        'u' => None,
                        _ => return Err(self.at("Bad escaped character", self.i)),
                    };
                    self.i += 1;
                    if let Some(s) = simple {
                        if pending_high.take().is_some() {
                            out.push('\u{FFFD}');
                        }
                        out.push(s);
                        continue;
                    }
                    let mut code: u32 = 0;
                    for _ in 0..4 {
                        match self.peek().and_then(|h| h.to_digit(16)) {
                            Some(d) => {
                                code = code * 16 + d;
                                self.i += 1;
                            }
                            None if self.peek().is_none() => return Err(self.at("Unterminated string", self.i)),
                            None => return Err(self.at("Bad Unicode escape", self.i)),
                        }
                    }
                    let unit = code as u16;
                    match (pending_high.take(), unit) {
                        (Some(hi), 0xDC00..=0xDFFF) => {
                            let cp = 0x10000 + (((hi as u32) - 0xD800) << 10) + (unit as u32 - 0xDC00);
                            out.push(char::from_u32(cp).unwrap_or('\u{FFFD}'));
                        }
                        (hi, 0xD800..=0xDBFF) => {
                            if hi.is_some() {
                                out.push('\u{FFFD}');
                            }
                            pending_high = Some(unit);
                        }
                        (hi, _) => {
                            if hi.is_some() {
                                out.push('\u{FFFD}');
                            }
                            // shortcut: lone surrogates become U+FFFD; JS keeps them.
                            out.push(char::from_u32(code).unwrap_or('\u{FFFD}'));
                        }
                    }
                }
                c if (c as u32) < 0x20 => return Err(self.at("Bad control character in string literal", self.i)),
                c => {
                    if pending_high.take().is_some() {
                        out.push('\u{FFFD}');
                    }
                    out.push(c);
                    self.i += 1;
                }
            }
        }
    }

    fn digits(&mut self) -> usize {
        let start = self.i;
        while matches!(self.peek(), Some('0'..='9')) {
            self.i += 1;
        }
        self.i - start
    }

    fn number(&mut self) -> Result<Value, String> {
        let start = self.i;
        if self.peek() == Some('-') {
            self.i += 1;
            if !matches!(self.peek(), Some('0'..='9')) {
                return Err(self.at("No number after minus sign", self.i));
            }
        }
        if self.peek() == Some('0') {
            self.i += 1;
            if matches!(self.peek(), Some('0'..='9')) {
                return Err(self.at("Unexpected number", self.i));
            }
        } else {
            self.digits();
        }
        let mut integer = true;
        if self.peek() == Some('.') {
            integer = false;
            self.i += 1;
            if self.digits() == 0 {
                return Err(self.at("Unterminated fractional number", self.i));
            }
        }
        if matches!(self.peek(), Some('e' | 'E')) {
            integer = false;
            self.i += 1;
            if matches!(self.peek(), Some('+' | '-')) {
                self.i += 1;
            }
            if self.digits() == 0 {
                return Err(self.at("Exponent part is missing a number", self.i));
            }
        }
        let text: String = self.chars[start..self.i].iter().collect();
        let f: f64 = text.parse().unwrap_or(f64::NAN);
        if integer && f.abs() <= 9_007_199_254_740_992.0 {
            if let Ok(n) = text.parse::<i64>() {
                return Ok(Value::Number(n.into()));
            }
        }
        Ok(Number::from_f64(f).map(Value::Number).unwrap_or(Value::Null))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Messages recorded from Node 22 (`rust/vectors/v8-json-parse.json`).
    #[test]
    fn matches_v8_messages() {
        let text = include_str!("../../vectors/v8-json-parse.json");
        let doc: Value = serde_json::from_str(text).unwrap();
        let mut failures = Vec::new();
        for case in doc["cases"].as_array().unwrap() {
            let input = case["input"].as_str().unwrap();
            let got = parse(input).err();
            let want = case["error"].as_str().map(str::to_string);
            if got != want {
                failures.push(format!("{input:?}\n   want {want:?}\n    got {got:?}"));
            }
        }
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }

    #[test]
    fn values_parse() {
        assert_eq!(crate::json::stringify(&parse(r#"{"a":[1,2.50,-0,"\u00e9\ud83d\ude00"],"a":true}"#).unwrap()), r#"{"a":true}"#);
        assert_eq!(crate::json::stringify(&parse(r#"[1,2.50,-0,"\u00e9\ud83d\ude00"]"#).unwrap()), "[1,2.5,0,\"é😀\"]");
    }
}
