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

//! Splits a source into tokens, one at a time.

use std::borrow::Cow;
use std::mem;

use super::ParseError;
use crate::model::Position;

type Result<T> = std::result::Result<T, ParseError>;

#[derive(Clone, Debug, PartialEq)]
pub(super) enum TokenKind<'a> {
    Symbol(&'static str),
    Int(i64),
    Double(f64),
    Identifier(&'a str),
    Str(Cow<'a, str>),
    EndOfFile,
}

#[derive(Clone, Debug)]
pub(super) struct Token<'a> {
    pub kind: TokenKind<'a>,
    /// Where the token starts: the position of the nodes that start with it.
    pub start: Position,
    /// Where the lexer knew that the token was complete: the position errors about it report.
    pub at: Position,
}

/// The rest of the source, and the position of the last character read.
#[derive(Clone, Copy)]
struct Cursor<'a> {
    rest: &'a str,
    at: Position,
    /// Whether nothing has been read from this line yet. A line break is at column 1 of the line
    /// it starts, and so is the first character of that line.
    line_start: bool,
    after_cr: bool,
}

impl<'a> Cursor<'a> {
    fn peek(&self) -> Option<char> {
        self.rest.chars().next()
    }

    fn next(&mut self) -> Option<char> {
        let mut chars = self.rest.chars();
        let c = chars.next()?;
        self.rest = chars.as_str();
        match c {
            '\n' if self.after_cr => {}
            '\n' | '\r' => {
                self.at.line += 1;
                self.at.column = 1;
                self.line_start = true;
            }
            _ if self.line_start => self.line_start = false,
            _ => self.at.column += 1,
        }
        self.after_cr = c == '\r';
        Some(c)
    }

    /// The position of the next character, or of the last one at the end of the file.
    fn next_position(mut self) -> Position {
        self.next();
        self.at
    }

    fn eat(&mut self, c: char) -> bool {
        let found = self.peek() == Some(c);
        if found {
            self.next();
        }
        found
    }

    fn take_while(&mut self, accept: impl Fn(char) -> bool) -> &'a str {
        let source = self.rest;
        while self.peek().is_some_and(&accept) {
            self.next();
        }
        &source[..source.len() - self.rest.len()]
    }

    /// The error for a next character that doesn't belong, or for a missing one.
    fn unexpected(&self, after_character: &str, after_end: &str) -> ParseError {
        let message = match self.peek() {
            Some(c) => format!("Unexpected character {}{after_character}", describe(c)),
            None => format!("Unexpected end of file{after_end}"),
        };
        ParseError::new(message, self.next_position())
    }
}

fn describe(c: char) -> String {
    let code = u32::from(c);
    if c > ' ' {
        format!("U+{code:04X} (\"{c}\")")
    } else {
        format!("U+{code:04X}")
    }
}

fn is_blank(c: char) -> bool {
    matches!(c, ' ' | '\n' | '\r')
}

fn is_word(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

fn is_digit(c: char) -> bool {
    c.is_ascii_digit()
}

/// The symbols that can directly follow a name, a number or a string.
fn delimiter(c: char) -> Option<&'static str> {
    Some(match c {
        '(' => "(",
        ')' => ")",
        ',' => ",",
        ':' => ":",
        ';' => ";",
        '=' => "=",
        '[' => "[",
        ']' => "]",
        '{' => "{",
        '}' => "}",
        _ => return None,
    })
}

#[derive(Clone, Copy, Default, PartialEq)]
enum Previous {
    /// A string, which must be separated from a name, a number or a comment after it.
    Str,
    /// A `.`, after which digits are an index: `a.1.5` has two indexes, not a fraction.
    Dot,
    #[default]
    Other,
}

pub(super) struct Lexer<'a> {
    cursor: Cursor<'a>,
    previous: Previous,
    after_colon: Option<Token<'a>>,
}

impl<'a> Lexer<'a> {
    pub fn new(source: &'a str) -> Self {
        Lexer {
            cursor: Cursor {
                rest: source,
                at: Position { line: 1, column: 1 },
                line_start: true,
                after_cr: false,
            },
            previous: Previous::Other,
            after_colon: None,
        }
    }

    pub fn next(&mut self) -> Result<Token<'a>> {
        let token = match self.after_colon.take() {
            Some(token) => token,
            None => self.read()?,
        };
        if token.kind == TokenKind::Symbol(":") {
            // The reference engine looks past a colon for a second one, so an error there wins
            // over what the parser thinks of the colon.
            self.after_colon = Some(self.read()?);
        }
        Ok(token)
    }

    fn read(&mut self) -> Result<Token<'a>> {
        let next = self.cursor.peek();
        match mem::take(&mut self.previous) {
            Previous::Str if !self.at_token_end() && next != Some('.') => {
                return Err(self.cursor.unexpected(" after end quote", ""));
            }
            Previous::Dot if next.is_some_and(is_digit) => return self.index(),
            _ => self.skip_blanks_and_comments()?,
        }
        match self.cursor.peek() {
            None => Ok(self.token_from(self.cursor, TokenKind::EndOfFile)),
            Some('"' | '\'') => self.string(),
            Some('.') => self.dots(),
            Some('-' | '0'..='9') => self.number(),
            Some(c) if is_word(c) => self.identifier(),
            Some(c) => self.symbol(c),
        }
    }

    /// A token that starts at `start` and ends before the next character.
    fn token_from(&self, start: Cursor, kind: TokenKind<'a>) -> Token<'a> {
        Token {
            kind,
            start: start.next_position(),
            at: self.cursor.next_position(),
        }
    }

    fn at_token_end(&self) -> bool {
        self.cursor
            .peek()
            .is_none_or(|c| is_blank(c) || delimiter(c).is_some())
    }

    fn skip_blanks_and_comments(&mut self) -> Result<()> {
        loop {
            self.cursor.take_while(is_blank);
            if !self.cursor.eat('/') {
                return Ok(());
            }
            if self.cursor.eat('/') {
                self.cursor.take_while(|c| c != '\n' && c != '\r');
            } else if self.cursor.eat('*') {
                self.finish_block_comment()?;
            } else {
                return Err(self
                    .cursor
                    .unexpected(" inside comment delimiter", " inside comment delimiter"));
            }
        }
    }

    fn finish_block_comment(&mut self) -> Result<()> {
        loop {
            self.cursor.take_while(|c| c != '*');
            self.cursor.next();
            // As in RFW, the character after a `*` is used up whatever it is, so `**/` doesn't end
            // a comment, but `***/` does.
            match self.cursor.peek() {
                None => return Err(self.cursor.unexpected("", " in block comment")),
                Some(c) => {
                    self.cursor.next();
                    if c == '/' {
                        return Ok(());
                    }
                }
            }
        }
    }

    fn symbol(&mut self, c: char) -> Result<Token<'a>> {
        let mut symbol = match c {
            '>' => ">",
            _ => delimiter(c).ok_or_else(|| self.cursor.unexpected("", ""))?,
        };
        self.cursor.next();
        let at = self.cursor.at;
        if symbol == ":" && self.cursor.eat(':') {
            symbol = "::";
        }
        Ok(Token {
            kind: TokenKind::Symbol(symbol),
            start: at,
            at,
        })
    }

    /// `.` or `...`.
    fn dots(&mut self) -> Result<Token<'a>> {
        let start = self.cursor;
        self.cursor.next();
        if self.cursor.eat('.') {
            if !self.cursor.eat('.') {
                let context = " inside \"...\" symbol";
                return Err(self.cursor.unexpected(context, context));
            }
            return Ok(Token {
                kind: TokenKind::Symbol("..."),
                start: start.next_position(),
                at: self.cursor.at,
            });
        }
        let part_follows = |c| is_word(c) || c == '"' || c == '\'';
        if !self.at_token_end() && !self.cursor.peek().is_some_and(part_follows) {
            return Err(self.cursor.unexpected(" after period", ""));
        }
        self.previous = Previous::Dot;
        Ok(self.token_from(start, TokenKind::Symbol(".")))
    }

    fn identifier(&mut self) -> Result<Token<'a>> {
        let start = self.cursor;
        let name = self.cursor.take_while(is_word);
        if !self.at_token_end() && self.cursor.peek() != Some('.') {
            return Err(self.cursor.unexpected(" inside identifier", ""));
        }
        Ok(self.token_from(start, TokenKind::Identifier(name)))
    }

    /// The digits after a `.`.
    fn index(&mut self) -> Result<Token<'a>> {
        let start = self.cursor;
        let digits = self.cursor.take_while(is_digit);
        if !self.at_token_end() && self.cursor.peek() != Some('.') {
            return Err(self.cursor.unexpected(" in integer", ""));
        }
        self.integer(start, false, digits, 10)
    }

    fn number(&mut self) -> Result<Token<'a>> {
        let start = self.cursor;
        let negative = self.cursor.eat('-');
        if negative {
            self.expect_digit(" after minus sign (expected digit)", " after minus sign")?;
        } else if start.rest.starts_with("0x") || start.rest.starts_with("0X") {
            return self.hexadecimal();
        }
        let digits = self.cursor.take_while(is_digit);
        match self.cursor.peek() {
            Some('.') => {
                self.cursor.next();
                self.expect_digit(" in fraction component", " after decimal point")?;
                self.cursor.take_while(is_digit);
                match self.cursor.peek() {
                    Some('e' | 'E') => self.exponent()?,
                    _ => self.expect_token_end(" in fraction component")?,
                }
            }
            Some('e' | 'E') => self.exponent()?,
            _ => {
                self.expect_token_end(match (negative, digits) {
                    (true, _) if digits.len() == 1 => " after negative zero",
                    (false, "0") => " after zero",
                    _ => "",
                })?;
                return self.integer(start, negative, digits, 10);
            }
        }
        let text = &start.rest[..start.rest.len() - self.cursor.rest.len()];
        let value = text
            .parse()
            .map_err(|_| ParseError::new(format!("Malformed number {text}"), self.cursor.at))?;
        Ok(self.token_from(start, TokenKind::Double(value)))
    }

    fn exponent(&mut self) -> Result<()> {
        self.cursor.next();
        if self.cursor.eat('-') {
            self.expect_digit(" in exponent", " after exponent separator and minus sign")?;
        } else {
            self.expect_digit(" after exponent separator", " after exponent separator")?;
        }
        self.cursor.take_while(is_digit);
        self.expect_token_end(" in exponent")
    }

    fn hexadecimal(&mut self) -> Result<Token<'a>> {
        let start = self.cursor;
        self.cursor.next();
        self.cursor.next();
        let digits = self.cursor.take_while(|c| c.is_ascii_hexdigit());
        if digits.is_empty() {
            return Err(self
                .cursor
                .unexpected(" after 0x prefix", " after 0x prefix"));
        }
        self.expect_token_end(" in hex literal")?;
        self.integer(start, false, digits, 16)
    }

    fn expect_digit(&self, after_character: &str, after_end: &str) -> Result<()> {
        match self.cursor.peek() {
            Some(c) if is_digit(c) => Ok(()),
            _ => Err(self.cursor.unexpected(after_character, after_end)),
        }
    }

    fn expect_token_end(&self, context: &str) -> Result<()> {
        if self.at_token_end() {
            Ok(())
        } else {
            Err(self.cursor.unexpected(context, ""))
        }
    }

    fn integer(
        &self,
        start: Cursor,
        negative: bool,
        digits: &str,
        radix: u32,
    ) -> Result<Token<'a>> {
        const SHOWN: usize = 20;
        let significant = match digits.trim_start_matches('0') {
            "" => "0",
            trimmed => trimmed,
        };
        // Any more digits than are shown are out of range too.
        let shown = &significant[..significant.len().min(SHOWN)];
        let signed = format!("{}{shown}", if negative { "-" } else { "" });
        if significant.len() <= SHOWN {
            if let Ok(value) = i64::from_str_radix(&signed, radix) {
                return Ok(self.token_from(start, TokenKind::Int(value)));
            }
        }
        let prefix = if radix == 16 { "0x" } else { "" };
        let rest = match significant.len() {
            n if n > SHOWN => format!("... ({n} digits)"),
            _ => String::new(),
        };
        Err(ParseError::new(
            format!("The integer {prefix}{signed}{rest} is outside the range of 64-bit integers"),
            self.cursor.next_position(),
        ))
    }

    fn string(&mut self) -> Result<Token<'a>> {
        let start = self.cursor;
        let quote = self.cursor.next();
        let mut text = Cow::Borrowed("");
        loop {
            text += self
                .cursor
                .take_while(|c| Some(c) != quote && !matches!(c, '\\' | '\n' | '\r'));
            match self.cursor.peek() {
                Some('\\') => {
                    self.cursor.next();
                    text.to_mut().push(self.escape()?);
                }
                Some('\n' | '\r') => {
                    return Err(ParseError::new(
                        "Unexpected end of line inside string",
                        self.cursor.next_position(),
                    ));
                }
                None => return Err(self.cursor.unexpected("", " inside string")),
                Some(_) => break,
            }
        }
        self.cursor.next();
        self.previous = Previous::Str;
        Ok(Token {
            kind: TokenKind::Str(text),
            start: start.next_position(),
            at: self.cursor.at,
        })
    }

    /// What follows a backslash.
    fn escape(&mut self) -> Result<char> {
        let c = match self.cursor.peek() {
            Some(c @ ('"' | '\'' | '\\' | '/')) => c,
            Some('b') => '\u{8}',
            Some('f') => '\u{C}',
            Some('n') => '\n',
            Some('r') => '\r',
            Some('t') => '\t',
            Some('u') => {
                self.cursor.next();
                return self.unicode_escape();
            }
            _ => {
                return Err(self
                    .cursor
                    .unexpected(" after backslash in string", " inside string"));
            }
        };
        self.cursor.next();
        Ok(c)
    }

    /// The character that `XXXX` or `XXXX\uYYYY` stands for.
    ///
    /// The reference engine's strings are UTF-16, so there half a surrogate pair is a character.
    /// Here it is an error: these strings are Unicode text, which has no such character.
    fn unicode_escape(&mut self) -> Result<char> {
        let first = self.four_hex_digits()?;
        let at = self.cursor.at;
        if let Some(c) = char::from_u32(first) {
            return Ok(c);
        }
        if first < 0xDC00 && self.cursor.rest.starts_with("\\u") {
            self.cursor.next();
            self.cursor.next();
            let second = self.four_hex_digits()?;
            if (0xDC00..0xE000).contains(&second) {
                let code = 0x10000 + ((first - 0xD800) << 10) + (second - 0xDC00);
                if let Some(c) = char::from_u32(code) {
                    return Ok(c);
                }
            }
        }
        Err(ParseError::new(
            format!("Unpaired surrogate U+{first:04X} in Unicode escape"),
            at,
        ))
    }

    fn four_hex_digits(&mut self) -> Result<u32> {
        let mut value = 0;
        for _ in 0..4 {
            let Some(digit) = self.cursor.peek().and_then(|c| c.to_digit(16)) else {
                return Err(self
                    .cursor
                    .unexpected(" in Unicode escape", " inside Unicode escape"));
            };
            value = value * 16 + digit;
            self.cursor.next();
        }
        Ok(value)
    }
}
