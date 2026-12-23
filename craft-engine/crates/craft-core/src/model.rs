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

//! The parsed form of a template library.
//!
//! Nodes are shared (`Arc`): a `let` binding used five times is one node with five parents, so a
//! small source cannot blow up into a huge tree.

use std::fmt;
use std::sync::Arc;

use crate::map::{Map, Str};

/// A part of a reference: a key of a map or an index of a list.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Part {
    Key(Str),
    Index(i64),
}

impl fmt::Display for Part {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Part::Key(k) => f.write_str(k),
            Part::Index(i) => write!(f, "{i}"),
        }
    }
}

pub type Parts = Arc<[Part]>;
pub type NodeRef = Arc<Node>;

/// Where a node starts in its source. Libraries decoded from a blob have no positions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Position {
    /// 1-based.
    pub line: u32,
    /// 1-based, in code points.
    pub column: u32,
}

/// A node and its position in the source, if known.
#[derive(Debug)]
pub struct Node {
    pub kind: Kind,
    pub position: Option<Position>,
}

impl Node {
    pub fn new(kind: Kind) -> NodeRef {
        Arc::new(Node {
            kind,
            position: None,
        })
    }

    pub fn at(kind: Kind, position: Position) -> NodeRef {
        Arc::new(Node {
            kind,
            position: Some(position),
        })
    }
}

#[derive(Debug)]
pub enum Kind {
    /// A value that isn't there: what a skipped extension tag decodes to.
    Missing,
    Bool(bool),
    Int(i64),
    Double(f64),
    Str(Str),
    List(Vec<NodeRef>),
    Map(Map<NodeRef>),
    /// `...for item in input: output`, only inside a list. `...if` parses to a `Loop` too.
    Loop {
        input: NodeRef,
        output: NodeRef,
    },
    Switch(Switch),
    /// A widget, a function, `absent` or `call`: which one depends on the registered libraries.
    Call(Call),
    /// `(argument) => widget`.
    Builder {
        argument: Str,
        widget: NodeRef,
    },
    Args(Parts),
    Data(Parts),
    Theme(Parts),
    Media(Parts),
    Event(Parts),
    State(Parts),
    Symbol {
        symbol: Str,
        parts: Parts,
    },
    BuilderArg {
        argument: Str,
        parts: Parts,
    },
    /// A loop variable. `depth` counts enclosing loops outwards from 0.
    LoopVar {
        depth: i64,
        parts: Parts,
    },
    EventHandler {
        name: Str,
        arguments: Map<NodeRef>,
    },
    SetState {
        parts: Parts,
        value: NodeRef,
    },
}

#[derive(Debug)]
pub struct Switch {
    pub input: NodeRef,
    /// The cases in source order. The one with no key is the default.
    pub cases: Vec<(Option<NodeRef>, NodeRef)>,
}

#[derive(Debug)]
pub struct Call {
    pub name: Str,
    pub arguments: Map<NodeRef>,
}

impl Kind {
    /// The nodes directly inside this one.
    pub fn for_each_child<'a>(&'a self, mut f: impl FnMut(&'a NodeRef)) {
        match self {
            Kind::List(items) => items.iter().for_each(f),
            Kind::Map(map) => map.values().for_each(f),
            Kind::Loop { input, output } => {
                f(input);
                f(output);
            }
            Kind::Switch(switch) => {
                f(&switch.input);
                for (key, value) in &switch.cases {
                    if let Some(key) = key {
                        f(key);
                    }
                    f(value);
                }
            }
            Kind::Call(call) => call.arguments.values().for_each(f),
            Kind::EventHandler { arguments, .. } => arguments.values().for_each(f),
            Kind::SetState { value, .. } => f(value),
            Kind::Builder { widget, .. } => f(widget),
            _ => {}
        }
    }

    /// The parts of a reference (or of a setter's target), if this is one.
    pub fn parts(&self) -> Option<&Parts> {
        match self {
            Kind::Args(p)
            | Kind::Data(p)
            | Kind::Theme(p)
            | Kind::Media(p)
            | Kind::Event(p)
            | Kind::State(p)
            | Kind::Symbol { parts: p, .. }
            | Kind::BuilderArg { parts: p, .. }
            | Kind::LoopVar { parts: p, .. }
            | Kind::SetState { parts: p, .. } => Some(p),
            _ => None,
        }
    }
}

/// The name of a library: `core`, or dotted such as `com.example.ui`.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct LibraryName(pub Str);

impl LibraryName {
    pub fn new(dotted: impl Into<Str>) -> Self {
        LibraryName(dotted.into())
    }

    pub fn core() -> Self {
        LibraryName("core".into())
    }

    pub fn parts(&self) -> impl Iterator<Item = &str> {
        self.0.split('.')
    }
}

impl fmt::Display for LibraryName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// `library::widget`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct WidgetName {
    pub library: LibraryName,
    pub widget: Str,
}

impl fmt::Display for WidgetName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}::{}", self.library, self.widget)
    }
}

/// `widget Name { state } = root;`
#[derive(Debug)]
pub struct Declaration {
    pub name: Str,
    pub exported: bool,
    /// Only plain values: null, booleans, numbers, strings, lists and maps.
    pub initial_state: Option<Map<NodeRef>>,
    /// A `Call` or a `Switch`.
    pub root: NodeRef,
}

/// A `.craft` file.
#[derive(Clone, Debug)]
pub struct Library {
    pub imports: Vec<LibraryName>,
    pub widgets: Vec<Arc<Declaration>>,
}
