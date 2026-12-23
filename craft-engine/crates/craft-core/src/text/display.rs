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

//! How tokens and nodes read in error messages.

use std::fmt::{Display, Formatter, Result};

use super::lexer::{Token, TokenKind};
use crate::map::{Map, Str};
use crate::model::{Kind, Node, NodeRef, Part};

impl Display for Token<'_> {
    fn fmt(&self, f: &mut Formatter<'_>) -> Result {
        match &self.kind {
            TokenKind::Symbol("...") => f.write_str("…"),
            TokenKind::Symbol(symbol) => f.write_str(symbol),
            TokenKind::Int(i) => write!(f, "{i}"),
            TokenKind::Double(d) => write_double(f, *d),
            TokenKind::Identifier(name) => f.write_str(name),
            TokenKind::Str(text) => write!(f, "\"{text}\""),
            TokenKind::EndOfFile => f.write_str("<EOF>"),
        }
    }
}

/// Writes a double as Dart and JavaScript do, but always with a fraction or an exponent.
fn write_double(f: &mut Formatter<'_>, d: f64) -> Result {
    if d.is_infinite() {
        return f.write_str(if d > 0.0 { "Infinity" } else { "-Infinity" });
    }
    let magnitude = d.abs();
    if magnitude != 0.0 && !(1e-6..1e21).contains(&magnitude) {
        let text = format!("{d:e}");
        return f.write_str(&match text.contains("e-") {
            true => text,
            false => text.replace('e', "e+"),
        });
    }
    let text = d.to_string();
    f.write_str(&text)?;
    if text.contains('.') {
        Ok(())
    } else {
        f.write_str(".0")
    }
}

/// A node in the notation of the reference engine's messages, which is close to the source.
pub(super) struct Shown<'a>(pub &'a Node);

impl Display for Shown<'_> {
    fn fmt(&self, f: &mut Formatter<'_>) -> Result {
        match &self.0.kind {
            Kind::Missing => f.write_str("<missing>"),
            Kind::Bool(b) => write!(f, "{b}"),
            Kind::Int(i) => write!(f, "{i}"),
            Kind::Double(d) => write_double(f, *d),
            Kind::Str(s) => f.write_str(s),
            Kind::List(items) => {
                f.write_str("[")?;
                write_separated(f, ", ", items.iter().map(|item| Shown(item)))?;
                f.write_str("]")
            }
            Kind::Map(map) => ShownMap(map).fmt(f),
            Kind::Loop { input, output } => {
                write!(f, "...for loop in {}: {}", Shown(input), Shown(output))
            }
            Kind::Switch(switch) => {
                write!(f, "switch {} {{", Shown(&switch.input))?;
                let cases = switch.cases.iter().map(|(key, value)| Entry {
                    key: key.as_ref().map_or(Key::Default, |k| Key::Node(k)),
                    value,
                });
                write_separated(f, ", ", cases)?;
                f.write_str("}")
            }
            Kind::Call(call) => write!(f, "{}({})", call.name, ShownMap(&call.arguments)),
            Kind::Builder { argument, widget } => write!(f, "({argument}) => {}", Shown(widget)),
            Kind::Args(parts) => write_reference(f, "args", parts),
            Kind::Data(parts) => write_reference(f, "data", parts),
            Kind::Theme(parts) => write_reference(f, "theme", parts),
            Kind::Media(parts) => write_reference(f, "media", parts),
            Kind::Event(parts) => write_reference(f, "event", parts),
            Kind::State(parts) => write_reference(f, "state", parts),
            Kind::Symbol { symbol, parts } => write_reference(f, symbol, parts),
            Kind::BuilderArg { argument, parts } => write_reference(f, argument, parts),
            Kind::LoopVar { depth, parts } => write_reference(f, &format!("loop{depth}"), parts),
            Kind::EventHandler { name, arguments } => {
                write!(f, "event {name} {}", ShownMap(arguments))
            }
            Kind::SetState { parts, value } => {
                f.write_str("set ")?;
                write_reference(f, "state", parts)?;
                write!(f, " = {}", Shown(value))
            }
        }
    }
}

struct ShownMap<'a>(&'a Map<NodeRef>);

impl Display for ShownMap<'_> {
    fn fmt(&self, f: &mut Formatter<'_>) -> Result {
        f.write_str("{")?;
        let entries = self.0.iter().map(|(key, value)| Entry {
            key: Key::Name(key),
            value,
        });
        write_separated(f, ", ", entries)?;
        f.write_str("}")
    }
}

enum Key<'a> {
    Name(&'a Str),
    Node(&'a Node),
    Default,
}

struct Entry<'a> {
    key: Key<'a>,
    value: &'a Node,
}

impl Display for Entry<'_> {
    fn fmt(&self, f: &mut Formatter<'_>) -> Result {
        match self.key {
            Key::Name(name) => f.write_str(name)?,
            Key::Node(node) => Shown(node).fmt(f)?,
            Key::Default => f.write_str("null")?,
        }
        write!(f, ": {}", Shown(self.value))
    }
}

fn write_reference(f: &mut Formatter<'_>, root: &str, parts: &[Part]) -> Result {
    write!(f, "{root}.")?;
    write_separated(f, ".", parts)
}

fn write_separated(
    f: &mut Formatter<'_>,
    separator: &str,
    items: impl IntoIterator<Item = impl Display>,
) -> Result {
    for (i, item) in items.into_iter().enumerate() {
        if i > 0 {
            f.write_str(separator)?;
        }
        item.fmt(f)?;
    }
    Ok(())
}
