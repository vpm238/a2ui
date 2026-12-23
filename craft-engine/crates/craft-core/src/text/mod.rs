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

//! The text format: parses `.craft` libraries and data files.

mod display;
mod lexer;
mod parser;

use std::fmt;

use crate::limits::{Limit, Limits};
use crate::model::{Kind, Library, Node, Position};
use crate::value::Value;
use parser::Parser;

/// The source is malformed, or beyond a limit.
#[derive(Clone, Debug)]
pub struct ParseError {
    pub message: String,
    /// 1-based.
    pub line: u32,
    /// 1-based, in code points. For a token such as a name or a number, which ends only where the
    /// next character isn't part of it, this is the column of that next character.
    pub column: u32,
    /// The limit that the source is beyond, if that is what is wrong with it.
    pub limit: Option<Limit>,
}

impl ParseError {
    #[cold]
    fn new(message: impl Into<String>, position: Position) -> Self {
        ParseError {
            message: message.into(),
            line: position.line,
            column: position.column,
            limit: None,
        }
    }

    #[cold]
    fn beyond(limit: Limit, message: String, position: Position) -> Self {
        ParseError {
            limit: Some(limit),
            ..Self::new(message, position)
        }
    }
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} at line {} column {}.",
            self.message, self.line, self.column
        )
    }
}

impl std::error::Error for ParseError {}

/// Parses a template library.
pub fn parse_library(source: &str, limits: &Limits) -> Result<Library, ParseError> {
    check_source_size(source, limits)?;
    Parser::new(source, limits)?.library()
}

/// Parses a data file: a map of plain values.
pub fn parse_data(source: &str, limits: &Limits) -> Result<Value, ParseError> {
    check_source_size(source, limits)?;
    Ok(plain_value(&*Parser::new(source, limits)?.data()?))
}

fn plain_value(node: &Node) -> Value {
    match &node.kind {
        Kind::Bool(b) => Value::Bool(*b),
        Kind::Int(i) => Value::Int(*i),
        Kind::Double(d) => Value::Double(*d),
        Kind::Str(s) => Value::Str(s.clone()),
        Kind::List(items) => Value::list(items.iter().map(|i| plain_value(i)).collect()),
        Kind::Map(map) => Value::map(
            map.iter()
                .map(|(key, value)| (key.clone(), plain_value(value)))
                .collect(),
        ),
        // A data file has no other nodes.
        _ => Value::Missing,
    }
}

/// Fails at the first character beyond the limit.
fn check_source_size(source: &str, limits: &Limits) -> Result<(), ParseError> {
    let max = limits.max_source_bytes;
    if source.len() <= max {
        return Ok(());
    }
    let mut position = Position { line: 1, column: 0 };
    let mut previous = None;
    for (offset, c) in source.char_indices() {
        match previous {
            // The LF of a CR LF is where the CR is.
            Some('\r') if c == '\n' => {}
            Some('\r' | '\n') => {
                position.line += 1;
                position.column = 1;
            }
            _ => position.column += 1,
        }
        if offset + c.len_utf8() > max {
            break;
        }
        previous = Some(c);
    }
    Err(ParseError::beyond(
        Limit::MaxSourceBytes,
        format!("The source is longer than {max} bytes"),
        position,
    ))
}
