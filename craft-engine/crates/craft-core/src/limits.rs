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

//! Limits that keep an untrusted template from hanging or crashing the app.

use std::collections::HashMap;
use std::fmt;
use std::sync::Arc;

use crate::map::Map;
use crate::model::{Kind, Library, Node, NodeRef, Part};
use crate::names::is_call_name;
use crate::value::{utf16_len, Value};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Limit {
    MaxSourceBytes,
    MaxStringBytes,
    MaxDeclarations,
    MaxDepth,
    MaxNodes,
    MaxSteps,
}

impl Limit {
    pub const ALL: [Limit; 6] = [
        Limit::MaxSourceBytes,
        Limit::MaxStringBytes,
        Limit::MaxDeclarations,
        Limit::MaxDepth,
        Limit::MaxNodes,
        Limit::MaxSteps,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Limit::MaxSourceBytes => "maxSourceBytes",
            Limit::MaxStringBytes => "maxStringBytes",
            Limit::MaxDeclarations => "maxDeclarations",
            Limit::MaxDepth => "maxDepth",
            Limit::MaxNodes => "maxNodes",
            Limit::MaxSteps => "maxSteps",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Limits {
    pub max_source_bytes: usize,
    pub max_string_bytes: usize,
    pub max_declarations: usize,
    pub max_depth: usize,
    pub max_nodes: usize,
    pub max_steps: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Limits {
            max_source_bytes: 1_048_576,
            max_string_bytes: 65_536,
            max_declarations: 1000,
            max_depth: 100,
            max_nodes: 100_000,
            max_steps: 100_000,
        }
    }
}

impl Limits {
    /// The deepest nesting the engine supports, whatever the host asks for.
    pub const MAX_DEPTH_CEILING: usize = 1000;

    pub fn get(&self, limit: Limit) -> usize {
        match limit {
            Limit::MaxSourceBytes => self.max_source_bytes,
            Limit::MaxStringBytes => self.max_string_bytes,
            Limit::MaxDeclarations => self.max_declarations,
            Limit::MaxDepth => self.max_depth,
            Limit::MaxNodes => self.max_nodes,
            Limit::MaxSteps => self.max_steps,
        }
    }

    /// Changes one limit, by its camel-case name.
    pub fn set(&mut self, name: &str, value: i64) -> Result<(), String> {
        let limit = Limit::ALL
            .into_iter()
            .find(|l| l.name() == name)
            .ok_or_else(|| format!("{name} is not a limit"))?;
        let value = usize::try_from(value)
            .ok()
            .filter(|v| *v > 0)
            .ok_or_else(|| format!("{name} must be positive"))?;
        if limit == Limit::MaxDepth && value > Self::MAX_DEPTH_CEILING {
            return Err(format!(
                "This engine supports a maxDepth of at most {}",
                Self::MAX_DEPTH_CEILING
            ));
        }
        *match limit {
            Limit::MaxSourceBytes => &mut self.max_source_bytes,
            Limit::MaxStringBytes => &mut self.max_string_bytes,
            Limit::MaxDeclarations => &mut self.max_declarations,
            Limit::MaxDepth => &mut self.max_depth,
            Limit::MaxNodes => &mut self.max_nodes,
            Limit::MaxSteps => &mut self.max_steps,
        } = value;
        Ok(())
    }
}

/// An input was beyond a limit.
#[derive(Clone, Debug)]
pub struct LimitError {
    pub limit: Limit,
    pub message: String,
}

impl fmt::Display for LimitError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.limit.name(), self.message)
    }
}

impl std::error::Error for LimitError {}

/// Shortens a string for an error message.
pub fn truncated(text: &str) -> String {
    truncated_to(text, 40)
}

pub fn truncated_to(text: &str, max: usize) -> String {
    let length = utf16_len(text);
    if length <= max {
        return text.to_owned();
    }
    let mut units = 0;
    let head: String = text
        .chars()
        .take_while(|c| {
            units += c.len_utf16();
            units <= max
        })
        .collect();
    format!("{head}… ({length} code units)")
}

/// Checks a value from the host or from a function: strings and nesting within the limits, and no
/// special values except the ones `keep` accepts.
pub fn check_value(
    value: &Value,
    limits: &Limits,
    charge: &mut dyn FnMut(usize),
) -> Result<(), LimitError> {
    check_at(value, limits, charge, 1)
}

fn check_at(
    value: &Value,
    limits: &Limits,
    charge: &mut dyn FnMut(usize),
    depth: usize,
) -> Result<(), LimitError> {
    if depth > limits.max_depth {
        return Err(LimitError {
            limit: Limit::MaxDepth,
            message: format!("A value is nested deeper than {}.", limits.max_depth),
        });
    }
    match value {
        Value::Str(text) => {
            // Within a third of the limit, the reference engine doesn't measure; charge as it does.
            let units = utf16_len(text);
            if units * 3 > limits.max_string_bytes && units <= limits.max_string_bytes {
                charge(units >> 4);
            }
            if text.len() > limits.max_string_bytes {
                return Err(LimitError {
                    limit: Limit::MaxStringBytes,
                    message: format!("A string is longer than {} bytes.", limits.max_string_bytes),
                });
            }
        }
        Value::List(items) => {
            for item in items.iter() {
                check_at(item, limits, charge, depth + 1)?;
            }
        }
        Value::Map(map) => {
            for item in map.values() {
                check_at(item, limits, charge, depth + 1)?;
            }
        }
        _ => {}
    }
    Ok(())
}

/// Why a library cannot be registered.
#[derive(Clone, Debug)]
pub enum LibraryError {
    Limit(LimitError),
    /// A name that no source can write, or a requirement that makes no sense.
    Invalid(String),
}

impl fmt::Display for LibraryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LibraryError::Limit(e) => e.fmt(f),
            LibraryError::Invalid(m) => f.write_str(m),
        }
    }
}

impl std::error::Error for LibraryError {}

/// Checks a library against the limits when it is registered.
pub fn check_library(library: &Library, limits: &Limits) -> Result<(), LibraryError> {
    let limit = |limit, message| Err(LibraryError::Limit(LimitError { limit, message }));
    if library.widgets.len() > limits.max_declarations {
        return limit(
            Limit::MaxDeclarations,
            format!(
                "The library has {} declarations; the limit is {}.",
                library.widgets.len(),
                limits.max_declarations
            ),
        );
    }
    for part in library.imports.iter().flat_map(|i| i.parts()) {
        if part.len() > limits.max_string_bytes {
            return limit(
                Limit::MaxStringBytes,
                format!(
                    "The library imports a name longer than {} bytes: \"{}\".",
                    limits.max_string_bytes,
                    truncated(part)
                ),
            );
        }
    }
    let mut measured = HashMap::new();
    for declaration in &library.widgets {
        let mut check = DeclarationCheck {
            limits,
            declaration: &declaration.name,
            measured: &mut measured,
            nodes: 0,
        };
        check.name(&declaration.name)?;
        if let Some(state) = &declaration.initial_state {
            check.count(1, 1)?;
            check.map(state, 1)?;
        }
        check.visit(&declaration.root, 1)?;
    }
    Ok(())
}

struct DeclarationCheck<'a> {
    limits: &'a Limits,
    declaration: &'a str,
    /// The size and height of each node visited, by address: shared nodes are measured once.
    measured: &'a mut HashMap<*const Node, (usize, usize)>,
    nodes: usize,
}

impl DeclarationCheck<'_> {
    fn fail<T>(&self, limit: Limit, what: String) -> Result<T, LibraryError> {
        Err(LibraryError::Limit(LimitError {
            limit,
            message: format!("The declaration {} {what}.", truncated(self.declaration)),
        }))
    }

    fn name(&self, name: &str) -> Result<(), LibraryError> {
        if name.len() > self.limits.max_string_bytes {
            return self.fail(
                Limit::MaxStringBytes,
                format!(
                    "has a name longer than {} bytes: \"{}\"",
                    self.limits.max_string_bytes,
                    truncated(name)
                ),
            );
        }
        Ok(())
    }

    fn call_name(&self, name: &str) -> Result<(), LibraryError> {
        self.name(name)?;
        if !is_call_name(name) {
            return Err(LibraryError::Invalid(format!(
                "The declaration {} calls a name that no source can write: {}",
                truncated(self.declaration),
                truncated(name)
            )));
        }
        Ok(())
    }

    fn names(&self, node: &Node) -> Result<(), LibraryError> {
        let keys = |map: &Map<NodeRef>| map.keys().try_for_each(|k| self.name(k));
        match &node.kind {
            Kind::Map(map) => keys(map)?,
            Kind::Call(call) => {
                self.call_name(&call.name)?;
                keys(&call.arguments)?;
            }
            Kind::EventHandler { name, arguments } => {
                self.name(name)?;
                keys(arguments)?;
            }
            Kind::Builder { argument, .. } | Kind::BuilderArg { argument, .. } => {
                self.name(argument)?
            }
            Kind::Symbol { symbol, .. } => self.call_name(symbol)?,
            _ => {}
        }
        if let Some(parts) = node.kind.parts() {
            if parts.len() > self.limits.max_depth {
                return self.fail(
                    Limit::MaxDepth,
                    format!(
                        "has a reference of more than {} parts",
                        self.limits.max_depth
                    ),
                );
            }
            for part in parts.iter() {
                if let Part::Key(key) = part {
                    self.name(key)?;
                }
            }
        }
        Ok(())
    }

    fn count(&mut self, more: usize, deepest: usize) -> Result<(), LibraryError> {
        if deepest > self.limits.max_depth {
            return self.fail(
                Limit::MaxDepth,
                format!("is nested deeper than {}", self.limits.max_depth),
            );
        }
        self.nodes = self.nodes.saturating_add(more);
        if self.nodes > self.limits.max_nodes {
            return self.fail(
                Limit::MaxNodes,
                format!("has more than {} nodes", self.limits.max_nodes),
            );
        }
        Ok(())
    }

    fn map(&mut self, map: &Map<NodeRef>, depth: usize) -> Result<usize, LibraryError> {
        let mut height = 1;
        for (key, value) in map.iter() {
            self.name(key)?;
            height = height.max(1 + self.visit(value, depth + 1)?);
        }
        Ok(height)
    }

    /// Visits `node`, and returns the height of its tree.
    fn visit(&mut self, node: &NodeRef, depth: usize) -> Result<usize, LibraryError> {
        if let Some(&(nodes, height)) = self.measured.get(&Arc::as_ptr(node)) {
            self.count(nodes, depth + height - 1)?;
            return Ok(height);
        }
        let before = self.nodes;
        self.count(1, depth)?;
        if let Kind::Str(text) = &node.kind {
            if text.len() > self.limits.max_string_bytes {
                return self.fail(
                    Limit::MaxStringBytes,
                    format!(
                        "has a string longer than {} bytes",
                        self.limits.max_string_bytes
                    ),
                );
            }
        }
        self.names(node)?;
        let mut children = Vec::new();
        node.kind.for_each_child(|c| children.push(c));
        let mut height = 1;
        for child in children {
            height = height.max(1 + self.visit(child, depth + 1)?);
        }
        self.measured
            .insert(Arc::as_ptr(node), (self.nodes - before, height));
        Ok(height)
    }
}
