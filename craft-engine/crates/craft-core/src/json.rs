// Copyright 2024 Google LLC
//
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//     https://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

//! JSON, which is how inputs and patches cross into Swift, Kotlin, Dart and JavaScript.

use std::fmt::Write;

use crate::map::Map;
use crate::value::Value;

/// Deeper input is refused. Craft's own `maxDepth` is lower.
const MAX_DEPTH: usize = 1200;

/// Parses JSON. `1` is an integer and `1.0` a double; `null` is `Missing`.
pub fn parse(text: &str) -> Result<Value, String> {
    let mut parser = Parser {
        text,
        bytes: text.as_bytes(),
        at: 0,
    };
    let value = parser.value(0)?;
    parser.space();
    if parser.at < parser.bytes.len() {
        return parser.fail("the end");
    }
    Ok(value)
}

struct Parser<'a> {
    text: &'a str,
    bytes: &'a [u8],
    at: usize,
}

impl Parser<'_> {
    fn fail<T>(&self, expected: &str) -> Result<T, String> {
        Err(format!(
            "Invalid JSON at byte {}: expected {expected}",
            self.at
        ))
    }

    fn peek(&self) -> u8 {
        self.bytes.get(self.at).copied().unwrap_or(0)
    }

    fn space(&mut self) {
        while matches!(self.peek(), b' ' | b'\n' | b'\r' | b'\t') {
            self.at += 1;
        }
    }

    fn accept(&mut self, byte: u8) -> bool {
        self.space();
        let found = self.peek() == byte;
        self.at += usize::from(found);
        found
    }

    fn word(&mut self, word: &str, value: Value) -> Result<Value, String> {
        if self.text[self.at..].starts_with(word) {
            self.at += word.len();
            Ok(value)
        } else {
            self.fail("a value")
        }
    }

    fn value(&mut self, depth: usize) -> Result<Value, String> {
        if depth > MAX_DEPTH {
            return self.fail("less nesting");
        }
        self.space();
        match self.peek() {
            b'{' => {
                self.at += 1;
                let mut map = Map::new();
                if self.accept(b'}') {
                    return Ok(Value::map(map));
                }
                loop {
                    self.space();
                    let key = self.string()?;
                    if !self.accept(b':') {
                        return self.fail("':'");
                    }
                    map.insert(key.into(), self.value(depth + 1)?);
                    if self.accept(b'}') {
                        return Ok(Value::map(map));
                    }
                    if !self.accept(b',') {
                        return self.fail("',' or '}'");
                    }
                }
            }
            b'[' => {
                self.at += 1;
                let mut list = Vec::new();
                if self.accept(b']') {
                    return Ok(Value::list(list));
                }
                loop {
                    list.push(self.value(depth + 1)?);
                    if self.accept(b']') {
                        return Ok(Value::list(list));
                    }
                    if !self.accept(b',') {
                        return self.fail("',' or ']'");
                    }
                }
            }
            b'"' => Ok(Value::str(self.string()?)),
            b't' => self.word("true", Value::Bool(true)),
            b'f' => self.word("false", Value::Bool(false)),
            b'n' => self.word("null", Value::Missing),
            _ => self.number(),
        }
    }

    fn number(&mut self) -> Result<Value, String> {
        let start = self.at;
        while matches!(self.peek(), b'0'..=b'9' | b'-' | b'+' | b'.' | b'e' | b'E') {
            self.at += 1;
        }
        let number = &self.text[start..self.at];
        if let Ok(int) = number.parse() {
            return Ok(Value::Int(int));
        }
        match number.parse::<f64>() {
            Ok(double) if double.is_finite() => Ok(Value::Double(double)),
            _ => {
                self.at = start;
                self.fail("a value")
            }
        }
    }

    fn string(&mut self) -> Result<String, String> {
        if self.peek() != b'"' {
            return self.fail("a string");
        }
        self.at += 1;
        let mut result = String::new();
        loop {
            let start = self.at;
            while !matches!(self.peek(), b'"' | b'\\' | 0..=0x1F) {
                self.at += 1;
            }
            result.push_str(&self.text[start..self.at]);
            match self.peek() {
                b'"' => {
                    self.at += 1;
                    return Ok(result);
                }
                b'\\' => {
                    self.at += 1;
                    let escape = self.peek();
                    self.at += 1;
                    result.push(match escape {
                        b'"' | b'\\' | b'/' => char::from(escape),
                        b'b' => '\u{8}',
                        b'f' => '\u{C}',
                        b'n' => '\n',
                        b'r' => '\r',
                        b't' => '\t',
                        b'u' => self.unicode_escape()?,
                        _ => return self.fail("an escape"),
                    });
                }
                _ => return self.fail("the end of the string"),
            }
        }
    }

    /// The character of `\uXXXX`, or of a pair of them. A lone surrogate becomes U+FFFD.
    fn unicode_escape(&mut self) -> Result<char, String> {
        let high = self.hex4()?;
        if (0xD800..0xDC00).contains(&high) && self.text[self.at..].starts_with("\\u") {
            let after = self.at;
            self.at += 2;
            let low = self.hex4()?;
            if (0xDC00..0xE000).contains(&low) {
                let code = 0x10000 + ((high - 0xD800) << 10) + (low - 0xDC00);
                return Ok(char::from_u32(code).unwrap_or('\u{FFFD}'));
            }
            self.at = after;
        }
        Ok(char::from_u32(high).unwrap_or('\u{FFFD}'))
    }

    fn hex4(&mut self) -> Result<u32, String> {
        let digits = self.text.get(self.at..self.at + 4);
        let digits = digits.filter(|d| d.bytes().all(|b| b.is_ascii_hexdigit()));
        match digits.and_then(|d| u32::from_str_radix(d, 16).ok()) {
            Some(code) => {
                self.at += 4;
                Ok(code)
            }
            None => self.fail("four hex digits"),
        }
    }
}

/// Writes a plain value. `Missing` and special values become `null`.
pub fn write(value: &Value, out: &mut String) {
    match value {
        Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Value::Int(i) => {
            let _ = write!(out, "{i}");
        }
        Value::Double(d) if d.is_finite() => {
            let _ = write!(out, "{d:?}");
        }
        Value::Str(text) => write_string(text, out),
        Value::List(items) => write_list(items.iter(), out, write),
        Value::Map(map) => write_map(map.iter(), out, write),
        Value::Missing | Value::Double(_) | Value::Special(_) => out.push_str("null"),
    }
}

pub fn write_list<T>(
    items: impl Iterator<Item = T>,
    out: &mut String,
    mut write: impl FnMut(T, &mut String),
) {
    out.push('[');
    for (i, item) in items.enumerate() {
        if i > 0 {
            out.push(',');
        }
        write(item, out);
    }
    out.push(']');
}

pub fn write_map<K: AsRef<str>, T>(
    entries: impl Iterator<Item = (K, T)>,
    out: &mut String,
    mut write: impl FnMut(T, &mut String),
) {
    out.push('{');
    for (i, (key, value)) in entries.enumerate() {
        if i > 0 {
            out.push(',');
        }
        write_string(key.as_ref(), out);
        out.push(':');
        write(value, out);
    }
    out.push('}');
}

pub fn write_string(text: &str, out: &mut String) {
    out.push('"');
    let mut start = 0;
    for (i, byte) in text.bytes().enumerate() {
        let escape = match byte {
            b'"' => "\\\"",
            b'\\' => "\\\\",
            b'\n' => "\\n",
            b'\r' => "\\r",
            b'\t' => "\\t",
            0..=0x1F => "",
            _ => continue,
        };
        out.push_str(&text[start..i]);
        if escape.is_empty() {
            let _ = write!(out, "\\u{byte:04x}");
        } else {
            out.push_str(escape);
        }
        start = i + 1;
    }
    out.push_str(&text[start..]);
    out.push('"');
}

#[cfg(test)]
mod tests {
    use super::*;

    fn round_trip(text: &str) -> String {
        let mut out = String::new();
        write(&parse(text).unwrap(), &mut out);
        out
    }

    #[test]
    fn round_trips() {
        for text in [
            r#"{"a":[1,-2.5,1.0,true,false,null],"b":{"c":"x\ny \"q\" \\ é 😀"}}"#,
            r#"[]"#,
            r#"{}"#,
            r#""\u0001""#,
            r#"1e300"#,
        ] {
            assert_eq!(round_trip(text), text);
        }
        assert_eq!(round_trip(r#" "\ud83d\ude00" "#), r#""😀""#);
        assert_eq!(round_trip(r#""\ud83dx""#), "\"\u{FFFD}x\"");
    }

    #[test]
    fn rejects_malformed_json() {
        for text in [
            "",
            "{",
            "[1,",
            "[1 2]",
            "{\"a\"}",
            "tru",
            "\"a",
            "1 2",
            "--1",
            "\"\\x\"",
            "\"\\u12\"",
            "nul",
            "{a:1}",
            "1e999",
            "\"\\ud83d\\u12\"",
        ] {
            assert!(parse(text).is_err(), "{text}");
        }
        assert!(parse(&"[".repeat(100_000)).is_err());
    }
}
