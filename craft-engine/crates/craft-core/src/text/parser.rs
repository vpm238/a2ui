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

//! Builds the model from tokens, by recursive descent.
//!
//! The parser counts nodes and nesting as it goes, so that a source beyond a limit fails where it
//! goes beyond it, and so that recursion is never deeper than `max_depth`.

use std::collections::{HashMap, HashSet};
use std::mem;
use std::sync::Arc;

use super::display::Shown;
use super::lexer::{Lexer, Token, TokenKind};
use super::ParseError;
use crate::limits::{truncated, Limit, Limits};
use crate::map::{Map, Str};
use crate::model::{
    Call, Declaration, Kind, Library, LibraryName, Node, NodeRef, Part, Parts, Position, Switch,
};
use crate::names::{is_excluded_from_qualified_names, RESERVED_WORDS};

type Result<T> = std::result::Result<T, ParseError>;

pub(super) struct Parser<'a> {
    lexer: Lexer<'a>,
    current: Token<'a>,
    limits: &'a Limits,
    /// Whether only plain values are allowed: in a data file and in initial state.
    plain: bool,
    /// Whether this is the value of a setter or the arguments of an event or a `call`, which are
    /// evaluated when the handler fires. Only there is `event.x` allowed.
    in_payload: bool,
    /// The variables of the enclosing loops, outermost first. The loop that `...if` makes has a
    /// variable without a name.
    loops: Vec<Option<&'a str>>,
    /// The arguments of the enclosing builders.
    builder_arguments: Vec<&'a str>,
    /// The `let` bindings of this declaration.
    bindings: HashMap<&'a str, Binding>,
    /// How deep the node being read is, from 1.
    depth: usize,
    /// The deepest node since the start of the last `let` binding.
    deepest: usize,
    /// The nodes of this declaration or `let` binding so far.
    nodes: usize,
}

struct Binding {
    value: NodeRef,
    height: usize,
    nodes: usize,
}

/// What makes two keys of a `switch` the same key. Lists, maps, calls and references are the same
/// only if they are uses of one `let` binding.
#[derive(PartialEq, Eq, Hash)]
enum CaseKey {
    Bool(bool),
    Int(i64),
    /// A double that isn't equal to any integer, as its bits.
    Double(u64),
    Str(Str),
    Node(*const Node),
}

impl CaseKey {
    fn of(node: &NodeRef) -> Self {
        match &node.kind {
            Kind::Bool(b) => CaseKey::Bool(*b),
            Kind::Int(i) => CaseKey::Int(*i),
            Kind::Double(d) if *d as i64 as f64 == *d => CaseKey::Int(*d as i64),
            Kind::Double(d) => CaseKey::Double(d.to_bits()),
            Kind::Str(s) => CaseKey::Str(s.clone()),
            _ => CaseKey::Node(Arc::as_ptr(node)),
        }
    }
}

// Tokens.
impl<'a> Parser<'a> {
    pub fn new(source: &'a str, limits: &'a Limits) -> Result<Self> {
        let mut lexer = Lexer::new(source);
        Ok(Parser {
            current: lexer.next()?,
            lexer,
            limits,
            plain: false,
            in_payload: false,
            loops: Vec::new(),
            builder_arguments: Vec::new(),
            bindings: HashMap::new(),
            depth: 0,
            deepest: 0,
            nodes: 0,
        })
    }

    /// Moves to the next token, and returns the one that was current.
    fn advance(&mut self) -> Result<Token<'a>> {
        let next = self.lexer.next()?;
        Ok(mem::replace(&mut self.current, next))
    }

    fn expected(&self, what: &str) -> ParseError {
        expected_but_found(what, &self.current)
    }

    fn unexpected(&self) -> ParseError {
        ParseError::new(format!("Unexpected {}", self.current), self.current.at)
    }

    fn found(&self, symbol: &str) -> bool {
        matches!(self.current.kind, TokenKind::Symbol(s) if s == symbol)
    }

    fn found_any_symbol(&self) -> bool {
        matches!(self.current.kind, TokenKind::Symbol(_))
    }

    fn found_word(&self, word: &str) -> bool {
        self.current_word() == Some(word)
    }

    fn current_word(&self) -> Option<&'a str> {
        match self.current.kind {
            TokenKind::Identifier(word) => Some(word),
            _ => None,
        }
    }

    fn accept(&mut self, symbol: &str) -> Result<bool> {
        let found = self.found(symbol);
        if found {
            self.advance()?;
        }
        Ok(found)
    }

    fn accept_word(&mut self, word: &str) -> Result<bool> {
        let found = self.found_word(word);
        if found {
            self.advance()?;
        }
        Ok(found)
    }

    fn expect(&mut self, symbol: &str) -> Result<()> {
        if self.accept(symbol)? {
            Ok(())
        } else {
            Err(self.expected(&format!("symbol \"{symbol}\"")))
        }
    }

    fn expect_word(&mut self, word: &str) -> Result<()> {
        if self.accept_word(word)? {
            Ok(())
        } else if self.current_word().is_some() {
            Err(self.expected(word))
        } else {
            Err(self.expected("identifier"))
        }
    }

    fn expect_end_of_file(&self, what: &str) -> Result<()> {
        match self.current.kind {
            TokenKind::EndOfFile => Ok(()),
            _ => Err(self.expected(what)),
        }
    }

    fn identifier(&mut self) -> Result<&'a str> {
        let name = self
            .current_word()
            .ok_or_else(|| self.expected("identifier"))?;
        self.check_name(name, self.current.at)?;
        self.advance()?;
        Ok(name)
    }

    /// An identifier for a loop variable or a builder's argument.
    fn new_name(&mut self) -> Result<&'a str> {
        let at = self.current.at;
        let name = self.identifier()?;
        if RESERVED_WORDS.contains(&name) {
            return Err(ParseError::new(format!("{name} is a reserved word"), at));
        }
        Ok(name)
    }

    fn string(&mut self) -> Result<Str> {
        let TokenKind::Str(text) = &self.current.kind else {
            return Err(self.expected("string"));
        };
        self.check_name(text, self.current.at)?;
        let text = Str::from(&**text);
        self.advance()?;
        Ok(text)
    }

    /// An identifier or a string.
    fn key(&mut self) -> Result<Str> {
        if self.current_word().is_some() {
            Ok(self.identifier()?.into())
        } else {
            self.string()
        }
    }
}

// Limits.
impl<'a> Parser<'a> {
    fn check_name(&self, name: &str, at: Position) -> Result<()> {
        let max = self.limits.max_string_bytes;
        if name.len() <= max {
            return Ok(());
        }
        Err(ParseError::beyond(
            Limit::MaxStringBytes,
            format!(
                "The name \"{}\" is longer than {max} bytes",
                truncated(name)
            ),
            at,
        ))
    }

    /// Counts `nodes` more nodes, the deepest of them at `depth`.
    fn count(&mut self, nodes: usize, depth: usize, at: Position) -> Result<()> {
        let Limits {
            max_depth,
            max_nodes,
            ..
        } = *self.limits;
        if depth > max_depth {
            return Err(ParseError::beyond(
                Limit::MaxDepth,
                format!("Nested deeper than {max_depth}"),
                at,
            ));
        }
        self.nodes += nodes;
        if self.nodes > max_nodes {
            return Err(ParseError::beyond(
                Limit::MaxNodes,
                format!("More than {max_nodes} nodes"),
                at,
            ));
        }
        self.deepest = self.deepest.max(depth);
        Ok(())
    }

    /// Reads a node that is one level deeper.
    fn nested<T>(&mut self, at: Position, read: impl FnOnce(&mut Self) -> Result<T>) -> Result<T> {
        self.depth += 1;
        self.count(1, self.depth, at)?;
        let result = read(self)?;
        self.depth -= 1;
        Ok(result)
    }
}

// Libraries and data files.
impl<'a> Parser<'a> {
    pub fn data(mut self) -> Result<NodeRef> {
        self.plain = true;
        let map = self.nested(self.current.at, Self::map)?;
        self.expect_end_of_file("end of file")?;
        Ok(Node::new(Kind::Map(map)))
    }

    pub fn library(mut self) -> Result<Library> {
        let mut imports = Vec::new();
        while self.accept_word("import")? {
            imports.push(self.import()?);
        }
        let mut widgets = Vec::new();
        while self.found_word("widget") || self.found_word("export") {
            let max = self.limits.max_declarations;
            if widgets.len() == max {
                return Err(ParseError::beyond(
                    Limit::MaxDeclarations,
                    format!("More than {max} declarations"),
                    self.current.at,
                ));
            }
            widgets.push(Arc::new(self.declaration()?));
        }
        self.expect_end_of_file(if widgets.is_empty() {
            "keywords \"import\" or \"widget\", or end of file"
        } else {
            "keyword \"widget\" or end of file"
        })?;
        Ok(Library { imports, widgets })
    }

    fn import(&mut self) -> Result<LibraryName> {
        let mut name = self.key()?.to_string();
        while self.accept(".")? {
            name.push('.');
            name.push_str(&self.key()?);
        }
        self.expect(";")?;
        Ok(LibraryName::new(name))
    }

    fn declaration(&mut self) -> Result<Declaration> {
        let exported = self.accept_word("export")?;
        self.expect_word("widget")?;
        let name = self.identifier()?.into();
        self.nodes = 0;
        let mut initial_state = None;
        if self.found("{") {
            self.plain = true;
            initial_state = Some(self.nested(self.current.at, Self::map)?);
            self.plain = false;
        }
        self.expect("=")?;
        let root = self.root()?;
        self.expect(";")?;
        self.bindings.clear();
        Ok(Declaration {
            name,
            exported,
            initial_state,
            root,
        })
    }

    /// The body of a declaration: `let` bindings, then a call or a `switch`.
    fn root(&mut self) -> Result<NodeRef> {
        if self.found_word("let") {
            let word = self.advance()?;
            if self.current_word().is_none() {
                return self.nested(word.at, |p| p.root_call(word));
            }
            self.let_bindings()?;
        }
        let at = self.current.at;
        match self.current_word() {
            Some("switch") => self.nested(at, |p| {
                let start = p.advance()?.start;
                Ok(Node::at(p.switch()?, start))
            }),
            Some(name) if self.bindings.contains_key(name) => {
                let value = self.nested(at, |p| p.binding_use(name))?;
                match value.kind {
                    Kind::Call(_) | Kind::Switch(_) => Ok(value),
                    _ => Err(ParseError::new(
                        "The root of a widget declaration must be a widget call or a switch",
                        at,
                    )),
                }
            }
            _ => self.nested(at, |p| {
                p.identifier_token().and_then(|first| p.root_call(first))
            }),
        }
    }

    fn identifier_token(&mut self) -> Result<Token<'a>> {
        let token = self.current.clone();
        self.identifier()?;
        Ok(token)
    }

    /// The rest of a call that must be one: unlike in a value, `a.b` can only start `a.b::Name`.
    fn root_call(&mut self, first: Token<'a>) -> Result<NodeRef> {
        let (start, at) = (first.start, first.at);
        let after_first = self.current.clone();
        let mut parts = vec![first];
        while self.accept(".")? {
            if self.current_word().is_none() {
                return Err(expected_but_found("symbol \"(\"", &after_first));
            }
            parts.push(self.advance()?);
        }
        let name = if self.accept("::")? {
            self.qualified_name(&parts)?
        } else if parts.len() > 1 {
            return Err(expected_but_found("symbol \"(\"", &after_first));
        } else {
            parts[0].to_string().into()
        };
        Ok(Node::at(self.call(name, at)?, start))
    }

    /// `a = 1, b = 2 in`, after `let`.
    fn let_bindings(&mut self) -> Result<()> {
        loop {
            let at = self.current.at;
            let name = self.identifier()?;
            if is_excluded_from_qualified_names(name) {
                return Err(ParseError::new(
                    format!("{name} cannot name a let binding"),
                    at,
                ));
            }
            if self.bindings.contains_key(name) {
                return Err(ParseError::new(
                    format!("Duplicate let binding \"{name}\""),
                    at,
                ));
            }
            self.expect("=")?;
            // A binding's nodes count where it is used.
            let nodes_before = mem::take(&mut self.nodes);
            self.deepest = 0;
            let value = self.value()?;
            let binding = Binding {
                value,
                height: self.deepest,
                nodes: mem::replace(&mut self.nodes, nodes_before),
            };
            self.bindings.insert(name, binding);
            if !self.accept(",")? {
                return self.expect_word("in");
            }
        }
    }

    /// The value of the binding `name`, which is the current token and already counted as a node.
    fn binding_use(&mut self, name: &str) -> Result<NodeRef> {
        let at = self.advance()?.at;
        let Binding {
            ref value,
            height,
            nodes,
        } = self.bindings[name];
        let value = value.clone();
        self.count(nodes - 1, self.depth + height - 1, at)?;
        if self.found(".") || self.found("(") || self.found("::") {
            return Err(ParseError::new(
                "A let binding is used whole, without \".\", \"(\" or \"::\"",
                self.current.at,
            ));
        }
        Ok(value)
    }
}

// Values.
impl<'a> Parser<'a> {
    fn value(&mut self) -> Result<NodeRef> {
        self.nested(self.current.at, Self::node)
    }

    fn node(&mut self) -> Result<NodeRef> {
        let kind = match &self.current.kind {
            TokenKind::Symbol("[") => return self.list(),
            TokenKind::Symbol("{") => return Ok(Node::new(Kind::Map(self.map()?))),
            // The reference engine accepts a builder among plain values too, where it has no use.
            TokenKind::Symbol("(") if !self.plain => return self.builder(),
            TokenKind::Int(i) => Kind::Int(*i),
            TokenKind::Double(d) => Kind::Double(*d),
            TokenKind::Str(text) => {
                let max = self.limits.max_string_bytes;
                if text.len() > max {
                    return Err(ParseError::beyond(
                        Limit::MaxStringBytes,
                        format!("A string longer than {max} bytes"),
                        self.current.at,
                    ));
                }
                Kind::Str(Str::from(&**text))
            }
            TokenKind::Identifier("true") => Kind::Bool(true),
            TokenKind::Identifier("false") => Kind::Bool(false),
            TokenKind::Identifier(name) if !self.plain => {
                let name = *name;
                return self.named(name);
            }
            _ => return Err(self.unexpected()),
        };
        self.advance()?;
        Ok(Node::new(kind))
    }

    fn list(&mut self) -> Result<NodeRef> {
        self.expect("[")?;
        let mut items = Vec::new();
        while !self.found("]") {
            items.push(if self.plain {
                self.value()?
            } else {
                self.element()?
            });
            if !self.accept(",")? && !self.found("]") {
                return Err(self.expected("comma"));
            }
        }
        self.expect("]")?;
        Ok(Node::new(Kind::List(items)))
    }

    fn map(&mut self) -> Result<Map<NodeRef>> {
        self.expect("{")?;
        let map = self.map_entries()?;
        self.expect("}")?;
        Ok(map)
    }

    /// The entries of a map or the arguments of a call. One that is `null` is left out.
    fn map_entries(&mut self) -> Result<Map<NodeRef>> {
        let mut map = Map::new();
        while !self.found_any_symbol() {
            let key = self.key()?;
            if map.contains_key(&key) {
                return Err(ParseError::new(
                    format!("Duplicate key \"{}\" in map", truncated(&key)),
                    self.current.at,
                ));
            }
            self.expect(":")?;
            if self.found_word("null") {
                let null = self.advance()?;
                if !self.plain && self.found(".") {
                    return Err(ParseError::new(
                        "null cannot be used as a symbol name",
                        null.at,
                    ));
                }
            } else {
                map.insert(key, self.value()?);
            }
            if !self.accept(",")? {
                break;
            }
        }
        Ok(map)
    }

    /// An element of a list, or the output of a loop.
    fn element(&mut self) -> Result<NodeRef> {
        if self.found("...") {
            self.spread()
        } else {
            self.value()
        }
    }

    /// `...for x in list: element` or `...if condition: element`.
    fn spread(&mut self) -> Result<NodeRef> {
        let (start, at) = (self.current.start, self.current.at);
        self.expect("...")?;
        let kind = if self.accept_word("if")? {
            // The nodes it expands to, apart from the condition and the element. The deepest is
            // the `true` of `[true]`.
            self.count(6, self.depth + 4, at)?;
            self.conditional()?
        } else {
            self.expect_word("for")?;
            self.nested(at, |p| {
                let variable = p.new_name()?;
                p.expect_word("in")?;
                let input = p.value()?;
                p.expect(":")?;
                let output = p.loop_output(Some(variable))?;
                Ok(Kind::Loop { input, output })
            })?
        };
        Ok(Node::at(kind, start))
    }

    /// `...if condition: element` is
    /// `...for _ in switch condition { true: [true], default: [] }: element`.
    fn conditional(&mut self) -> Result<Kind> {
        let start = self.current.start;
        self.depth += 2;
        let condition = self.value()?;
        self.depth -= 1;
        self.expect(":")?;
        let output = self.loop_output(None)?;
        self.depth -= 1;
        let bool_true = || Node::new(Kind::Bool(true));
        let list = |items| Node::new(Kind::List(items));
        let input = Kind::Switch(Switch {
            input: condition,
            cases: vec![
                (Some(bool_true()), list(vec![bool_true()])),
                (None, list(Vec::new())),
            ],
        });
        Ok(Kind::Loop {
            input: Node::at(input, start),
            output,
        })
    }

    fn loop_output(&mut self, variable: Option<&'a str>) -> Result<NodeRef> {
        self.loops.push(variable);
        let output = self.element()?;
        self.loops.pop();
        Ok(output)
    }

    /// `(argument) => widget`.
    fn builder(&mut self) -> Result<NodeRef> {
        self.expect("(")?;
        let argument = self.new_name()?;
        self.expect(")")?;
        self.expect("=")?;
        self.expect(">")?;
        let at = self.current.at;
        self.builder_arguments.push(argument);
        let widget = self.value()?;
        self.builder_arguments.pop();
        if !matches!(widget.kind, Kind::Call(_) | Kind::Switch(_)) {
            return Err(ParseError::new(
                format!(
                    "Expecting a switch or constructor call got {}",
                    Shown(&widget)
                ),
                at,
            ));
        }
        Ok(Node::new(Kind::Builder {
            argument: argument.into(),
            widget,
        }))
    }

    /// A value that starts with the identifier `name`, the current token.
    fn named(&mut self, name: &'a str) -> Result<NodeRef> {
        let Token { start, at, .. } = self.current;
        let kind = match name {
            "absent" => self.absent()?,
            "call" => self.handler_call()?,
            "event" => self.event()?,
            "set" => self.setter()?,
            "switch" => {
                self.advance()?;
                self.switch()?
            }
            "args" => Kind::Args(self.reference()?),
            "data" => Kind::Data(self.reference()?),
            "state" => Kind::State(self.reference()?),
            "theme" => Kind::Theme(self.reference()?),
            "media" => Kind::Media(self.reference()?),
            _ => {
                if self.builder_arguments.contains(&name) {
                    self.builder_reference(name)?
                } else if let Some(depth) = self.loops.iter().rev().position(|v| *v == Some(name)) {
                    self.loop_reference(depth)?
                } else if self.bindings.contains_key(name) {
                    return self.binding_use(name);
                } else {
                    self.check_name(name, at)?;
                    self.call_or_symbol()?
                }
            }
        };
        Ok(Node::at(kind, start))
    }

    /// `absent` or `absent()`.
    fn absent(&mut self) -> Result<Kind> {
        self.advance()?;
        if self.accept("(")? {
            self.expect(")")?;
        }
        Ok(Kind::Call(Call {
            name: "absent".into(),
            arguments: Map::new(),
        }))
    }

    /// `call handler { arguments }`.
    fn handler_call(&mut self) -> Result<Kind> {
        self.advance()?;
        let handler = self.value()?;
        let arguments = self.payload(|p| p.nested(p.current.at, Self::map))?;
        let mut map = Map::with_capacity(2);
        map.insert("handler".into(), handler);
        map.insert("arguments".into(), Node::new(Kind::Map(arguments)));
        Ok(Kind::Call(Call {
            name: "call".into(),
            arguments: map,
        }))
    }

    /// `event "name" { arguments }`, or the reference `event.x`.
    fn event(&mut self) -> Result<Kind> {
        let at = self.advance()?.at;
        if self.found(".") {
            if !self.in_payload {
                return Err(ParseError::new(
                    "event.<parts> can only be read in the value of a setter or the arguments of \
                     call or event, which are evaluated when the handler fires",
                    at,
                ));
            }
            return Ok(Kind::Event(self.parts()?));
        }
        Ok(Kind::EventHandler {
            name: self.string()?,
            arguments: self.payload(Self::map)?,
        })
    }

    /// `set state.x = value`.
    fn setter(&mut self) -> Result<Kind> {
        self.advance()?;
        self.expect_word("state")?;
        let parts = self.parts()?;
        self.expect("=")?;
        let value = self.payload(Self::value)?;
        Ok(Kind::SetState { parts, value })
    }

    fn payload<T>(&mut self, read: impl FnOnce(&mut Self) -> Result<T>) -> Result<T> {
        let outer = mem::replace(&mut self.in_payload, true);
        let result = read(self)?;
        self.in_payload = outer;
        Ok(result)
    }

    /// `input { key: value, default: value }`, after `switch`.
    fn switch(&mut self) -> Result<Kind> {
        let input = self.value()?;
        let mut cases = Vec::new();
        let mut keys = HashSet::new();
        let mut has_default = false;
        self.expect("{")?;
        while !self.found_any_symbol() {
            let key = if self.found_word("default") {
                if mem::replace(&mut has_default, true) {
                    return Err(ParseError::new(
                        "Switch has multiple default cases",
                        self.current.at,
                    ));
                }
                self.advance()?;
                None
            } else {
                let key = self.value()?;
                if !keys.insert(CaseKey::of(&key)) {
                    return Err(ParseError::new(
                        format!("Switch has duplicate cases for key {}", Shown(&key)),
                        self.current.at,
                    ));
                }
                Some(key)
            };
            self.expect(":")?;
            cases.push((key, self.value()?));
            if !self.accept(",")? {
                break;
            }
        }
        self.expect("}")?;
        Ok(Kind::Switch(Switch { input, cases }))
    }
}

// References and calls.
impl<'a> Parser<'a> {
    /// The parts of a reference whose root is the current token.
    fn reference(&mut self) -> Result<Parts> {
        self.advance()?;
        self.parts()
    }

    fn builder_reference(&mut self, argument: &str) -> Result<Kind> {
        self.advance()?;
        if !self.found(".") {
            return Err(ParseError::new(
                format!(
                    "The builder argument {argument} must be read with parts, as in \
                     {argument}.name; unlike a loop variable it cannot be used whole"
                ),
                self.current.at,
            ));
        }
        Ok(Kind::BuilderArg {
            argument: argument.into(),
            parts: self.parts()?,
        })
    }

    fn loop_reference(&mut self, depth: usize) -> Result<Kind> {
        self.advance()?;
        let parts = if self.found(".") {
            self.parts()?
        } else {
            Parts::from([])
        };
        Ok(Kind::LoopVar {
            depth: depth as i64,
            parts,
        })
    }

    fn parts(&mut self) -> Result<Parts> {
        Ok(to_parts(&self.part_tokens()?))
    }

    /// `.a.0."b"`: at least one part, each an identifier, an integer or a string.
    fn part_tokens(&mut self) -> Result<Vec<Token<'a>>> {
        let mut tokens = Vec::new();
        loop {
            self.expect(".")?;
            let max = self.limits.max_depth;
            if tokens.len() == max {
                return Err(ParseError::beyond(
                    Limit::MaxDepth,
                    format!("A reference with more than {max} parts"),
                    self.current.at,
                ));
            }
            match &self.current.kind {
                TokenKind::Int(_) => {}
                TokenKind::Identifier(name) => self.check_name(name, self.current.at)?,
                TokenKind::Str(name) => self.check_name(name, self.current.at)?,
                _ => return Err(self.unexpected()),
            }
            tokens.push(self.advance()?);
            if !self.found(".") {
                return Ok(tokens);
            }
        }
    }

    /// `Name(arguments)` or `symbol.parts`; either name can be qualified, as in `a.b::Name`.
    fn call_or_symbol(&mut self) -> Result<Kind> {
        let at = self.current.at;
        match self.call_or_symbol_name()? {
            (name, None) => self.call(name, at),
            (symbol, Some(parts)) => Ok(Kind::Symbol { symbol, parts }),
        }
    }

    /// The name of a call, or the name and the parts of a symbol.
    #[inline(never)] // Keeps what it needs off the stack while a call's arguments are read.
    fn call_or_symbol_name(&mut self) -> Result<(Str, Option<Parts>)> {
        let mut tokens = vec![self.advance()?];
        let name = tokens[0].to_string();
        if self.found(".") {
            if is_excluded_from_qualified_names(&name) {
                return Err(ParseError::new(
                    format!("{name} cannot be used as a symbol name"),
                    tokens[0].at,
                ));
            }
            let parts = self.part_tokens()?;
            if !self.found("::") {
                return Ok((name.into(), Some(to_parts(&parts))));
            }
            tokens.extend(parts);
        }
        if !self.found("::") {
            return Ok((name.into(), None));
        }
        // Checked before reading on, so that the first thing wrong is what is reported.
        tokens
            .iter()
            .try_for_each(|t| qualified_part(t).map(drop))?;
        self.advance()?;
        let name = self.qualified_name(&tokens)?;
        let parts = match self.found(".") {
            true => Some(self.parts()?),
            false => None,
        };
        Ok((name, parts))
    }

    /// The name that `qualifier::` and the current token make.
    fn qualified_name(&mut self, qualifier: &[Token<'a>]) -> Result<Str> {
        let mut name = String::new();
        for (i, part) in qualifier.iter().enumerate() {
            if i > 0 {
                name.push('.');
            }
            name.push_str(qualified_part(part)?);
        }
        name.push_str("::");
        name.push_str(qualified_part(&self.current)?);
        self.advance()?;
        self.check_name(&name, qualifier[0].at)?;
        Ok(name.into())
    }

    /// The arguments of a call to `name`, which is at `at`.
    fn call(&mut self, name: Str, at: Position) -> Result<Kind> {
        if &*name == "let" && self.current_word().is_some() {
            return Err(ParseError::new(
                "let can only start the body of a widget declaration, once, with its bindings \
                 separated by commas: let a = 1, b = 2 in ...",
                at,
            ));
        }
        self.expect("(")?;
        let arguments = self.map_entries()?;
        self.expect(")")?;
        Ok(Kind::Call(Call { name, arguments }))
    }
}

fn expected_but_found(what: &str, found: &Token) -> ParseError {
    ParseError::new(format!("Expected {what} but found {found}"), found.at)
}

fn qualified_part<'a>(token: &Token<'a>) -> Result<&'a str> {
    match token.kind {
        TokenKind::Identifier(name) if !is_excluded_from_qualified_names(name) => Ok(name),
        _ => Err(ParseError::new(
            "A qualified name may only contain identifiers that are not reserved words",
            token.at,
        )),
    }
}

fn to_parts(tokens: &[Token]) -> Parts {
    tokens
        .iter()
        .filter_map(|token| match &token.kind {
            TokenKind::Int(i) => Some(Part::Index(*i)),
            TokenKind::Identifier(name) => Some(Part::Key((*name).into())),
            TokenKind::Str(name) => Some(Part::Key(Str::from(&**name))),
            _ => None,
        })
        .collect()
}
