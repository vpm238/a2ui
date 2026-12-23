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

//! The compiled form of a library: a compact blob that a device can load without the text parser.

use std::collections::HashSet;
use std::fmt;

use crate::limits::{truncated, Limit, Limits};
use crate::map::{Map, Str};
use crate::model::{
    Call, Declaration, Kind, Library, LibraryName, Node, NodeRef, Part, Parts, Switch,
};
use crate::names::is_call_name;
use crate::value::Value;

/// The newest format version this engine reads, and the one it writes.
pub const FORMAT_VERSION: u16 = 1;

const DATA: Signature = Signature {
    current: [0xFE, 0x43, 0x52, 0x44],
    legacy: [0xFE, 0x52, 0x57, 0x44],
};
const LIBRARY: Signature = Signature {
    current: [0xFE, 0x43, 0x52, 0x46],
    legacy: [0xFE, 0x52, 0x46, 0x57],
};

struct Signature {
    current: [u8; 4],
    /// Remote Flutter Widgets' signature, read as format version 0.
    legacy: [u8; 4],
}

mod tag {
    pub const FALSE: u8 = 0x00;
    pub const TRUE: u8 = 0x01;
    pub const INT64: u8 = 0x02;
    pub const BINARY64: u8 = 0x03;
    pub const STRING: u8 = 0x04;
    pub const LIST: u8 = 0x05;
    pub const MAP: u8 = 0x07;
    pub const LOOP: u8 = 0x08;
    pub const WIDGET: u8 = 0x09;
    pub const ARGS: u8 = 0x0A;
    pub const DATA: u8 = 0x0B;
    pub const LOOP_VAR: u8 = 0x0C;
    pub const STATE: u8 = 0x0D;
    pub const EVENT: u8 = 0x0E;
    pub const SWITCH: u8 = 0x0F;
    pub const DEFAULT: u8 = 0x10;
    pub const SET_STATE: u8 = 0x11;
    pub const BUILDER: u8 = 0x12;
    pub const BUILDER_ARG: u8 = 0x13;
    pub const THEME: u8 = 0x14;
    pub const MEDIA: u8 = 0x15;
    pub const SYMBOL: u8 = 0x16;
    pub const EVENT_ARG: u8 = 0x17;

    pub fn is_assigned(tag: u8) -> bool {
        tag <= EVENT_ARG && tag != 0x06
    }

    /// Tags a decoder may skip, because their length follows.
    pub fn is_extension(tag: u8) -> bool {
        (0x80..=0xEF).contains(&tag)
    }
}

const EXPORTED: i64 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlobErrorKind {
    Signature,
    InvalidHeader,
    UnsupportedVersion,
    Truncated,
    InvalidLength,
    InvalidUtf8,
    UnknownTag,
    UnexpectedTag,
    DuplicateKey,
    TrailingBytes,
    InvalidName,
    LimitExceeded,
}

impl BlobErrorKind {
    pub fn name(self) -> &'static str {
        match self {
            BlobErrorKind::Signature => "signature",
            BlobErrorKind::InvalidHeader => "invalidHeader",
            BlobErrorKind::UnsupportedVersion => "unsupportedVersion",
            BlobErrorKind::Truncated => "truncated",
            BlobErrorKind::InvalidLength => "invalidLength",
            BlobErrorKind::InvalidUtf8 => "invalidUtf8",
            BlobErrorKind::UnknownTag => "unknownTag",
            BlobErrorKind::UnexpectedTag => "unexpectedTag",
            BlobErrorKind::DuplicateKey => "duplicateKey",
            BlobErrorKind::TrailingBytes => "trailingBytes",
            BlobErrorKind::InvalidName => "invalidName",
            BlobErrorKind::LimitExceeded => "limitExceeded",
        }
    }
}

/// A blob is malformed, or beyond a limit.
#[derive(Clone, Debug)]
pub struct BlobError {
    pub kind: BlobErrorKind,
    pub message: String,
    pub offset: usize,
    pub tag: Option<u8>,
    /// The blob's format version, once the header was read.
    pub version: Option<u16>,
    pub limit: Option<Limit>,
}

impl fmt::Display for BlobError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)?;
        if let Some(version) = self.version {
            write!(
                f,
                " (blob format version {version}; this decoder reads up to {FORMAT_VERSION})"
            )?;
        }
        Ok(())
    }
}

impl std::error::Error for BlobError {}

type Result<T> = std::result::Result<T, BlobError>;

pub fn decode_library(bytes: &[u8], limits: &Limits) -> Result<Library> {
    let mut decoder = Decoder::new(bytes, limits, &LIBRARY)?;
    let library = decoder.library()?;
    decoder.expect_finished("constructors")?;
    Ok(library)
}

/// Decodes a data blob: plain values only.
pub fn decode_data(bytes: &[u8], limits: &Limits) -> Result<Value> {
    let mut decoder = Decoder::new(bytes, limits, &DATA)?;
    let start = decoder.cursor;
    let root = decoder.node(Mode::Data)?;
    if matches!(root.kind, Kind::Missing) {
        let tag = bytes[start];
        return Err(BlobError {
            tag: Some(tag),
            ..decoder.error(
                BlobErrorKind::UnexpectedTag,
                start,
                format!(
                    "The root value at offset {start} is an extension value (tag 0x{tag:02X}), \
                     which cannot be skipped there."
                ),
            )
        });
    }
    decoder.expect_finished("value")?;
    Ok(plain_value(&root))
}

/// The value of a node that holds only plain values.
pub(crate) fn plain_value(node: &Node) -> Value {
    match &node.kind {
        Kind::Bool(b) => Value::Bool(*b),
        Kind::Int(i) => Value::Int(*i),
        Kind::Double(d) => Value::Double(*d),
        Kind::Str(s) => Value::Str(s.clone()),
        Kind::List(items) => Value::list(items.iter().map(|n| plain_value(n)).collect()),
        Kind::Map(map) => plain_map(map),
        _ => Value::Missing,
    }
}

pub(crate) fn plain_map(map: &Map<NodeRef>) -> Value {
    Value::map(
        map.iter()
            .map(|(k, n)| (k.clone(), plain_value(n)))
            .collect(),
    )
}

/// What may stand where a node is read.
#[derive(Clone, Copy, PartialEq)]
enum Mode {
    /// Plain values; skipped extensions are dropped from lists and maps.
    Data,
    /// Anything a template may contain.
    Argument,
}

struct Decoder<'a> {
    bytes: &'a [u8],
    limits: &'a Limits,
    cursor: usize,
    version: Option<u16>,
    depth: usize,
    nodes: usize,
}

impl<'a> Decoder<'a> {
    fn new(bytes: &'a [u8], limits: &'a Limits, signature: &Signature) -> Result<Self> {
        let mut decoder = Decoder {
            bytes,
            limits,
            cursor: 0,
            version: None,
            depth: 0,
            nodes: 0,
        };
        decoder.header(signature)?;
        Ok(decoder)
    }

    fn header(&mut self, signature: &Signature) -> Result<()> {
        let max = self.limits.max_source_bytes;
        if self.bytes.len() > max {
            return self.beyond(
                Limit::MaxSourceBytes,
                max,
                format!("The blob is longer than {max} bytes."),
            );
        }
        let mut found = [0; 4];
        for byte in &mut found {
            *byte = self.byte()?;
        }
        if found == signature.legacy {
            self.version = Some(0);
            return Ok(());
        }
        if found != signature.current {
            let hex = |b: &[u8; 4]| b.map(|b| format!("{b:02X}")).join(" ");
            return self.fail(
                BlobErrorKind::Signature,
                0,
                format!(
                    "File signature mismatch. Expected {} or {} but found {}.",
                    hex(&signature.current),
                    hex(&signature.legacy),
                    hex(&found)
                ),
            );
        }
        let version = u16::from_le_bytes(self.array("uint16")?);
        let minimum = u16::from_le_bytes(self.array("uint16")?);
        self.version = Some(version);
        if version == 0 || minimum == 0 || minimum > version {
            return self.fail(
                BlobErrorKind::InvalidHeader,
                4,
                format!(
                    "Invalid version header: version {version}, minimum reader version {minimum}."
                ),
            );
        }
        if minimum > FORMAT_VERSION {
            return self.fail(
                BlobErrorKind::UnsupportedVersion,
                6,
                format!("The blob needs a decoder for format version {minimum} or newer."),
            );
        }
        Ok(())
    }

    fn skips_extensions(&self) -> bool {
        self.version >= Some(1)
    }

    fn error(&self, kind: BlobErrorKind, offset: usize, message: String) -> BlobError {
        BlobError {
            kind,
            message,
            offset,
            tag: None,
            version: self.version,
            limit: None,
        }
    }

    fn fail<T>(&self, kind: BlobErrorKind, offset: usize, message: String) -> Result<T> {
        Err(self.error(kind, offset, message))
    }

    fn beyond<T>(&self, limit: Limit, offset: usize, message: String) -> Result<T> {
        Err(BlobError {
            limit: Some(limit),
            ..self.error(BlobErrorKind::LimitExceeded, offset, message)
        })
    }

    fn take(&mut self, length: usize, what: &str) -> Result<&'a [u8]> {
        match self.bytes[self.cursor..].get(..length) {
            Some(bytes) => {
                self.cursor += length;
                Ok(bytes)
            }
            None => self.fail(
                BlobErrorKind::Truncated,
                self.cursor,
                format!(
                    "Could not read {what} at offset {}: unexpected end of file.",
                    self.cursor
                ),
            ),
        }
    }

    fn array<const N: usize>(&mut self, what: &str) -> Result<[u8; N]> {
        let mut array = [0; N];
        array.copy_from_slice(self.take(N, what)?);
        Ok(array)
    }

    fn byte(&mut self) -> Result<u8> {
        Ok(self.array::<1>("byte")?[0])
    }

    fn int64(&mut self) -> Result<i64> {
        Ok(i64::from_le_bytes(self.array("int64")?))
    }

    /// A count of items or bytes. Each takes at least a byte, so more than what is left is an
    /// error, found before anything is allocated.
    fn length(&mut self, what: &str) -> Result<usize> {
        let offset = self.cursor;
        let length = self.int64()?;
        if length < 0 {
            return self.fail(
                BlobErrorKind::InvalidLength,
                offset,
                format!("Negative {what} length {length} at offset {offset}."),
            );
        }
        match usize::try_from(length) {
            Ok(length) if length <= self.bytes.len() - self.cursor => Ok(length),
            _ => self.fail(
                BlobErrorKind::Truncated,
                offset,
                format!(
                    "Could not read {what} of length {length} at offset {offset}: unexpected end \
                     of file."
                ),
            ),
        }
    }

    fn string(&mut self, value_offset: Option<usize>) -> Result<Str> {
        let offset = self.cursor;
        let length = self.length("string")?;
        let max = self.limits.max_string_bytes;
        if length > max {
            let (what, offset) = match value_offset {
                Some(offset) => ("string", offset),
                None => ("name", offset),
            };
            return self.beyond(
                Limit::MaxStringBytes,
                offset,
                format!("The {what} at offset {offset} is longer than {max} bytes."),
            );
        }
        let start = self.cursor;
        match std::str::from_utf8(self.take(length, "string")?) {
            Ok(text) => Ok(text.into()),
            Err(_) => self.fail(
                BlobErrorKind::InvalidUtf8,
                start,
                format!("Invalid UTF-8 in the string at offset {start}."),
            ),
        }
    }

    fn name(&mut self) -> Result<Str> {
        self.string(None)
    }

    fn call_name(&mut self) -> Result<Str> {
        let offset = self.cursor;
        let name = self.name()?;
        if !is_call_name(&name) {
            return self.fail(
                BlobErrorKind::InvalidName,
                offset,
                format!(
                    "The name \"{}\" at offset {offset} is no identifier or qualified name.",
                    truncated(&name)
                ),
            );
        }
        Ok(name)
    }

    fn reject<T>(&self, tag: u8, offset: usize, problem: &str, context: &str) -> Result<T> {
        let extension = tag::is_extension(tag);
        let (kind, why) = if tag::is_assigned(tag) {
            (BlobErrorKind::UnexpectedTag, "It is not allowed there.")
        } else if extension && self.skips_extensions() {
            (
                BlobErrorKind::UnexpectedTag,
                "Extension values cannot be skipped there.",
            )
        } else if tag < 0x80 {
            (
                BlobErrorKind::UnknownTag,
                "It is reserved for future core tags; the blob may need a newer decoder.",
            )
        } else if extension {
            (
                BlobErrorKind::UnknownTag,
                "Extension tags cannot be skipped in a version-0 blob.",
            )
        } else {
            (BlobErrorKind::UnknownTag, "It is reserved and never valid.")
        };
        Err(BlobError {
            tag: Some(tag),
            ..self.error(
                kind,
                offset,
                format!(
                    "{problem} 0x{tag:02X} while decoding {context}. The tag is at offset \
                     {offset}. {why}"
                ),
            )
        })
    }

    /// Runs `read` one level deeper, counting a node.
    fn nested<T>(&mut self, offset: usize, read: impl FnOnce(&mut Self) -> Result<T>) -> Result<T> {
        self.depth += 1;
        if self.depth > self.limits.max_depth {
            return self.beyond(
                Limit::MaxDepth,
                offset,
                format!(
                    "The value at offset {offset} is nested deeper than {}.",
                    self.limits.max_depth
                ),
            );
        }
        self.nodes += 1;
        if self.nodes > self.limits.max_nodes {
            return self.beyond(
                Limit::MaxNodes,
                offset,
                format!(
                    "The value at offset {offset} is beyond the limit of {} nodes.",
                    self.limits.max_nodes
                ),
            );
        }
        let result = read(self)?;
        self.depth -= 1;
        Ok(result)
    }

    fn node(&mut self, mode: Mode) -> Result<NodeRef> {
        let offset = self.cursor;
        let tag = self.byte()?;
        self.tagged_node(tag, offset, mode)
    }

    fn tagged_node(&mut self, tag: u8, offset: usize, mode: Mode) -> Result<NodeRef> {
        self.nested(offset, |d| {
            let kind = match mode {
                Mode::Argument => d.argument(tag, offset)?,
                Mode::Data => d.plain(tag, offset, mode)?,
            };
            Ok(Node::new(kind))
        })
    }

    fn plain(&mut self, tag: u8, offset: usize, mode: Mode) -> Result<Kind> {
        Ok(match tag {
            tag::FALSE => Kind::Bool(false),
            tag::TRUE => Kind::Bool(true),
            tag::INT64 => Kind::Int(self.int64()?),
            tag::BINARY64 => Kind::Double(f64::from_le_bytes(self.array("binary64")?)),
            tag::STRING => Kind::Str(self.string(Some(offset))?),
            tag::LIST => {
                let count = self.length("list")?;
                let mut list = Vec::new();
                for _ in 0..count {
                    let item = self.node(mode)?;
                    if mode == Mode::Argument || !matches!(item.kind, Kind::Missing) {
                        list.push(item);
                    }
                }
                Kind::List(list)
            }
            tag::MAP => Kind::Map(self.map(mode)?),
            _ if tag::is_extension(tag) && self.skips_extensions() => {
                let length = self.length("extension payload")?;
                self.take(length, "extension payload")?;
                Kind::Missing
            }
            _ => return self.reject(tag, offset, "Unrecognized data type", "blob"),
        })
    }

    fn argument(&mut self, tag: u8, offset: usize) -> Result<Kind> {
        Ok(match tag {
            tag::LOOP => Kind::Loop {
                input: self.node(Mode::Argument)?,
                output: self.node(Mode::Argument)?,
            },
            tag::WIDGET => self.call()?,
            tag::ARGS => Kind::Args(self.parts()?),
            tag::DATA => Kind::Data(self.parts()?),
            tag::THEME => Kind::Theme(self.parts()?),
            tag::MEDIA => Kind::Media(self.parts()?),
            tag::EVENT_ARG => Kind::Event(self.parts()?),
            tag::STATE => Kind::State(self.parts()?),
            tag::LOOP_VAR => Kind::LoopVar {
                depth: self.int64()?,
                parts: self.parts()?,
            },
            tag::EVENT => Kind::EventHandler {
                name: self.name()?,
                arguments: self.map(Mode::Argument)?,
            },
            tag::SWITCH => self.switch()?,
            tag::SET_STATE => Kind::SetState {
                parts: self.parts()?,
                value: self.node(Mode::Argument)?,
            },
            tag::BUILDER => Kind::Builder {
                argument: self.name()?,
                widget: self.widget_or_switch("widget builder blob")?,
            },
            tag::BUILDER_ARG => Kind::BuilderArg {
                argument: self.name()?,
                parts: self.parts()?,
            },
            tag::SYMBOL => Kind::Symbol {
                symbol: self.call_name()?,
                parts: self.parts()?,
            },
            _ => self.plain(tag, offset, Mode::Argument)?,
        })
    }

    fn parts(&mut self) -> Result<Parts> {
        let offset = self.cursor;
        let count = self.length("reference parts")?;
        let max = self.limits.max_depth;
        if count > max {
            return self.beyond(
                Limit::MaxDepth,
                offset,
                format!("The reference at offset {offset} has more than {max} parts."),
            );
        }
        (0..count)
            .map(|_| {
                let offset = self.cursor;
                match self.byte()? {
                    tag::STRING => Ok(Part::Key(self.name()?)),
                    tag::INT64 => Ok(Part::Index(self.int64()?)),
                    tag => self.reject(tag, offset, "Invalid reference type", "blob"),
                }
            })
            .collect()
    }

    fn map(&mut self, mode: Mode) -> Result<Map<NodeRef>> {
        let count = self.length("map")?;
        let mut map = Map::new();
        // Only a dropped extension value leaves its key out of `map`.
        let mut dropped = HashSet::new();
        for _ in 0..count {
            let offset = self.cursor;
            let key = self.name()?;
            if map.contains_key(&key) || dropped.contains(&key) {
                return self.fail(
                    BlobErrorKind::DuplicateKey,
                    offset,
                    format!(
                        "Duplicate map key \"{}\" at offset {offset}.",
                        truncated(&key)
                    ),
                );
            }
            let value = self.node(mode)?;
            if mode == Mode::Data && matches!(value.kind, Kind::Missing) {
                dropped.insert(key);
            } else {
                map.insert(key, value);
            }
        }
        Ok(map)
    }

    fn call(&mut self) -> Result<Kind> {
        Ok(Kind::Call(Call {
            name: self.call_name()?,
            arguments: self.map(Mode::Argument)?,
        }))
    }

    fn switch(&mut self) -> Result<Kind> {
        let input = self.node(Mode::Argument)?;
        let count = self.length("switch cases")?;
        let mut cases: Vec<(Option<NodeRef>, NodeRef)> = Vec::new();
        let mut keys = CaseKeys::default();
        for _ in 0..count {
            let offset = self.cursor;
            let tag = self.byte()?;
            let key = match tag {
                tag::DEFAULT => None,
                _ => Some(self.tagged_node(tag, offset, Mode::Argument)?),
            };
            if !keys.add(key.as_deref()) {
                return self.fail(
                    BlobErrorKind::DuplicateKey,
                    offset,
                    format!("Duplicate switch case at offset {offset}."),
                );
            }
            let value = self.node(Mode::Argument)?;
            if !matches!(
                key.as_deref(),
                Some(Node {
                    kind: Kind::Missing,
                    ..
                })
            ) {
                cases.push((key, value));
            }
        }
        Ok(Kind::Switch(Switch { input, cases }))
    }

    fn widget_or_switch(&mut self, context: &str) -> Result<NodeRef> {
        let offset = self.cursor;
        let tag = self.byte()?;
        self.nested(offset, |d| {
            Ok(Node::new(match tag {
                tag::WIDGET => d.call()?,
                tag::SWITCH => d.switch()?,
                _ => return d.reject(tag, offset, "Unrecognized data type", context),
            }))
        })
    }

    fn library(&mut self) -> Result<Library> {
        let mut imports = Vec::new();
        for _ in 0..self.length("imports")? {
            let count = self.length("import name")?;
            let parts = (0..count)
                .map(|_| self.name())
                .collect::<Result<Vec<_>>>()?;
            imports.push(LibraryName::new(parts.join(".")));
        }
        let offset = self.cursor;
        let count = self.length("declarations")?;
        let max = self.limits.max_declarations;
        if count > max {
            return self.beyond(
                Limit::MaxDeclarations,
                offset,
                format!("The library has {count} declarations; the limit is {max}."),
            );
        }
        let widgets = (0..count)
            .map(|_| self.declaration().map(Into::into))
            .collect::<Result<_>>()?;
        Ok(Library { imports, widgets })
    }

    fn declaration(&mut self) -> Result<Declaration> {
        let name = self.name()?;
        let flags = if self.version >= Some(1) {
            self.int64()?
        } else {
            0
        };
        self.nodes = 0;
        let offset = self.cursor;
        let is_empty = self.bytes[offset..].iter().take(8).all(|b| *b == 0);
        let state = self.nested(offset, |d| d.map(Mode::Data))?;
        let initial_state = if is_empty {
            // An empty map stands for no state, which is no node.
            self.nodes -= 1;
            None
        } else {
            Some(state)
        };
        Ok(Declaration {
            name,
            exported: flags & EXPORTED != 0,
            initial_state,
            root: self.widget_or_switch("widget declaration root")?,
        })
    }

    fn expect_finished(&self, what: &str) -> Result<()> {
        let left = self.bytes.len() - self.cursor;
        if left == 0 {
            return Ok(());
        }
        self.fail(
            BlobErrorKind::TrailingBytes,
            self.cursor,
            format!(
                "Unexpected trailing bytes after {what}. {left} bytes remain at offset {}.",
                self.cursor
            ),
        )
    }
}

/// The keys a switch has had: literal keys must differ, computed ones can't be compared.
#[derive(Default)]
struct CaseKeys {
    default: bool,
    literals: HashSet<Vec<u8>>,
}

impl CaseKeys {
    /// Adds a key (`None` for the default); false if it was there.
    fn add(&mut self, key: Option<&Node>) -> bool {
        let Some(key) = key else {
            return !std::mem::replace(&mut self.default, true);
        };
        let literal = match &key.kind {
            Kind::Bool(b) => vec![0, u8::from(*b)],
            Kind::Str(s) => [&[1], s.as_bytes()].concat(),
            Kind::Int(i) => int_key(*i),
            // A double equal to an integer is the same case as that integer; NaN equals nothing.
            Kind::Double(d) if d.is_nan() => return true,
            Kind::Double(d) if is_integer(*d) => int_key(*d as i64),
            Kind::Double(d) => [&[3][..], &d.to_le_bytes()].concat(),
            _ => return true,
        };
        self.literals.insert(literal)
    }
}

fn int_key(i: i64) -> Vec<u8> {
    [&[2][..], &i.to_le_bytes()].concat()
}

fn is_integer(d: f64) -> bool {
    d == d.trunc() && (-9_223_372_036_854_775_808.0..9_223_372_036_854_775_808.0).contains(&d)
}

/// A library or value holds something the format cannot write.
#[derive(Clone, Debug)]
pub struct EncodeError(pub String);

impl fmt::Display for EncodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for EncodeError {}

type Encoded = std::result::Result<(), EncodeError>;

pub fn encode_library(library: &Library) -> std::result::Result<Vec<u8>, EncodeError> {
    let mut e = Encoder::new(&LIBRARY);
    e.length(library.imports.len());
    for import in &library.imports {
        e.length(import.parts().count());
        import.parts().for_each(|p| e.string(p));
    }
    e.length(library.widgets.len());
    for declaration in &library.widgets {
        e.string(&declaration.name);
        e.int64(if declaration.exported { EXPORTED } else { 0 });
        match &declaration.initial_state {
            Some(state) => e.map(state)?,
            None => e.length(0),
        }
        e.node(&declaration.root)?;
    }
    Ok(e.bytes)
}

pub fn encode_data(value: &Value) -> std::result::Result<Vec<u8>, EncodeError> {
    let mut e = Encoder::new(&DATA);
    e.value(value)?;
    Ok(e.bytes)
}

struct Encoder {
    bytes: Vec<u8>,
}

impl Encoder {
    fn new(signature: &Signature) -> Self {
        let mut bytes = signature.current.to_vec();
        bytes.extend(FORMAT_VERSION.to_le_bytes());
        bytes.extend(FORMAT_VERSION.to_le_bytes());
        Encoder { bytes }
    }

    fn tag(&mut self, tag: u8) {
        self.bytes.push(tag);
    }

    fn int64(&mut self, value: i64) {
        self.bytes.extend(value.to_le_bytes());
    }

    fn length(&mut self, length: usize) {
        self.int64(length as i64);
    }

    fn string(&mut self, text: &str) {
        self.length(text.len());
        self.bytes.extend(text.as_bytes());
    }

    fn scalar(&mut self, value: &Value) -> Encoded {
        match value {
            Value::Bool(false) => self.tag(tag::FALSE),
            Value::Bool(true) => self.tag(tag::TRUE),
            Value::Int(i) => {
                self.tag(tag::INT64);
                self.int64(*i);
            }
            Value::Double(d) => {
                self.tag(tag::BINARY64);
                self.bytes.extend(d.to_le_bytes());
            }
            Value::Str(s) => {
                self.tag(tag::STRING);
                self.string(s);
            }
            _ => {
                return Err(EncodeError(
                    "A missing or special value has no encoding.".into(),
                ))
            }
        }
        Ok(())
    }

    fn value(&mut self, value: &Value) -> Encoded {
        match value {
            Value::List(items) => {
                self.tag(tag::LIST);
                self.length(items.len());
                items.iter().try_for_each(|v| self.value(v))
            }
            Value::Map(map) => {
                self.tag(tag::MAP);
                self.length(map.len());
                map.iter().try_for_each(|(k, v)| {
                    self.string(k);
                    self.value(v)
                })
            }
            _ => self.scalar(value),
        }
    }

    fn map(&mut self, map: &Map<NodeRef>) -> Encoded {
        self.length(map.len());
        map.iter().try_for_each(|(k, n)| {
            self.string(k);
            self.node(n)
        })
    }

    fn parts(&mut self, parts: &Parts) {
        self.length(parts.len());
        for part in parts.iter() {
            match part {
                Part::Key(key) => {
                    self.tag(tag::STRING);
                    self.string(key);
                }
                Part::Index(i) => {
                    self.tag(tag::INT64);
                    self.int64(*i);
                }
            }
        }
    }

    fn reference(&mut self, tag: u8, parts: &Parts) {
        self.tag(tag);
        self.parts(parts);
    }

    fn node(&mut self, node: &Node) -> Encoded {
        match &node.kind {
            Kind::Missing | Kind::Bool(_) | Kind::Int(_) | Kind::Double(_) | Kind::Str(_) => {
                return self.scalar(&plain_value(node))
            }
            Kind::List(items) => {
                self.tag(tag::LIST);
                self.length(items.len());
                items.iter().try_for_each(|n| self.node(n))?;
            }
            Kind::Map(map) => {
                self.tag(tag::MAP);
                self.map(map)?;
            }
            Kind::Loop { input, output } => {
                self.tag(tag::LOOP);
                self.node(input)?;
                self.node(output)?;
            }
            Kind::Switch(switch) => {
                self.tag(tag::SWITCH);
                self.node(&switch.input)?;
                self.length(switch.cases.len());
                for (key, value) in &switch.cases {
                    match key {
                        Some(key) => self.node(key)?,
                        None => self.tag(tag::DEFAULT),
                    }
                    self.node(value)?;
                }
            }
            Kind::Call(call) => {
                self.tag(tag::WIDGET);
                self.string(&call.name);
                self.map(&call.arguments)?;
            }
            Kind::Builder { argument, widget } => {
                self.tag(tag::BUILDER);
                self.string(argument);
                self.node(widget)?;
            }
            Kind::Args(parts) => self.reference(tag::ARGS, parts),
            Kind::Data(parts) => self.reference(tag::DATA, parts),
            Kind::Theme(parts) => self.reference(tag::THEME, parts),
            Kind::Media(parts) => self.reference(tag::MEDIA, parts),
            Kind::Event(parts) => self.reference(tag::EVENT_ARG, parts),
            Kind::State(parts) => self.reference(tag::STATE, parts),
            Kind::Symbol { symbol, parts } => {
                self.tag(tag::SYMBOL);
                self.string(symbol);
                self.parts(parts);
            }
            Kind::BuilderArg { argument, parts } => {
                self.tag(tag::BUILDER_ARG);
                self.string(argument);
                self.parts(parts);
            }
            Kind::LoopVar { depth, parts } => {
                self.tag(tag::LOOP_VAR);
                self.int64(*depth);
                self.parts(parts);
            }
            Kind::EventHandler { name, arguments } => {
                self.tag(tag::EVENT);
                self.string(name);
                self.map(arguments)?;
            }
            Kind::SetState { parts, value } => {
                self.reference(tag::SET_STATE, parts);
                self.node(value)?;
            }
        }
        Ok(())
    }
}
