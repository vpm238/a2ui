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

//! A linear-time matcher for Craft's regex dialect, a subset of ECMAScript's `u`-flag patterns.
//!
//! The dialect leaves out what needs backtracking (lookaround, backreferences, repeating something
//! that can match nothing), so a Pike VM can run every pattern in time proportional to
//! `size * length`. The syntax it accepts and the size it reports are part of the language: every
//! engine rejects the same patterns and charges the same steps. See the `craft_functions`
//! blueprint, requirements 15 and 16.

use std::fmt;
use std::ops;

/// The longest pattern, in code points.
pub const MAX_PATTERN_LENGTH: usize = 256;

/// The largest pattern size. See [`Pattern::size`].
pub const MAX_SIZE: usize = 1000;

/// A pattern that is not in the dialect.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SyntaxError {
    pub message: String,
    /// Where the pattern is rejected, in code points.
    pub position: usize,
}

impl fmt::Display for SyntaxError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Invalid pattern at code point {}: {}",
            self.position, self.message
        )
    }
}

impl std::error::Error for SyntaxError {}

/// A parsed pattern. Parsing tells what compiling and searching will cost, so that a caller can
/// charge for them first.
#[derive(Debug)]
pub struct Pattern {
    root: Node,
    group_count: usize,
    class_ranges: usize,
}

impl Pattern {
    pub fn parse(pattern: &str) -> Result<Self, SyntaxError> {
        // A code point is at most 4 bytes, so this rejects a huge pattern without reading it.
        if pattern.len() > 4 * MAX_PATTERN_LENGTH || pattern.chars().count() > MAX_PATTERN_LENGTH {
            return Err(SyntaxError {
                message: format!("The pattern is longer than {MAX_PATTERN_LENGTH} code points."),
                position: MAX_PATTERN_LENGTH,
            });
        }
        let mut parser = Parser {
            source: pattern.chars().collect(),
            position: 0,
            groups: 0,
            class_ranges: 0,
        };
        let root = parser.pattern()?;
        if root.size > MAX_SIZE {
            return parser.fail_at(0, format!("The pattern has a size above {MAX_SIZE}."));
        }
        Ok(Pattern {
            root,
            group_count: parser.groups,
            class_ranges: parser.class_ranges,
        })
    }

    /// The size of the pattern, with repetitions counted as many times as they can occur: the work
    /// of a search is at most proportional to it times the length of the text.
    pub fn size(&self) -> usize {
        self.root.size
    }

    /// The number of capturing groups.
    pub fn group_count(&self) -> usize {
        self.group_count
    }

    /// How many ranges the character classes list beyond the first of each class.
    pub fn class_ranges(&self) -> usize {
        self.class_ranges
    }

    pub fn compile(&self) -> Regex<'_> {
        let mut compiler = Compiler {
            program: vec![Instruction::Save(0)],
        };
        compiler.node(&self.root);
        compiler.emit(Instruction::Save(1));
        compiler.emit(Instruction::Match);
        // The size rules charge each construct for what it emits.
        debug_assert!(compiler.program.len() <= 3 * self.size() + 3);
        Regex {
            program: compiler.program,
            group_count: self.group_count,
        }
    }
}

// --- Syntax ---------------------------------------------------------------------------------------

/// Inclusive bounds of code points. Class escapes are charged by the number of their ranges, so
/// these are not split around the surrogates, which no `char` can be.
type Range = (u32, u32);

const MAX_CODE_POINT: u32 = 0x10FFFF;

const DIGITS: &[Range] = &[(0x30, 0x39)];
const WORD_CHARS: &[Range] = &[(0x30, 0x39), (0x41, 0x5A), (0x5F, 0x5F), (0x61, 0x7A)];
/// ECMAScript's WhiteSpace and LineTerminator.
const SPACES: &[Range] = &[
    (0x09, 0x0D),
    (0x20, 0x20),
    (0xA0, 0xA0),
    (0x1680, 0x1680),
    (0x2000, 0x200A),
    (0x2028, 0x2029),
    (0x202F, 0x202F),
    (0x205F, 0x205F),
    (0x3000, 0x3000),
    (0xFEFF, 0xFEFF),
];
/// What `.` excludes.
const LINE_TERMINATORS: &[Range] = &[(0x0A, 0x0A), (0x0D, 0x0D), (0x2028, 0x2029)];

/// The characters that a backslash turns into themselves.
const SYNTAX_CHARACTERS: &str = r"^$\.*+?()[]{}|/";

/// Sorts ranges and merges those that touch.
fn normalize(mut ranges: Vec<Range>) -> Vec<Range> {
    ranges.sort_unstable();
    let mut merged: Vec<Range> = Vec::with_capacity(ranges.len());
    for (low, high) in ranges {
        match merged.last_mut() {
            Some(last) if low <= last.1 + 1 => last.1 = last.1.max(high),
            _ => merged.push((low, high)),
        }
    }
    merged
}

/// Every code point outside `ranges`, which must be normalized.
fn complement(ranges: &[Range]) -> Vec<Range> {
    let mut outside = Vec::with_capacity(ranges.len() + 1);
    let mut next = 0;
    for &(low, high) in ranges {
        if low > next {
            outside.push((next, low - 1));
        }
        next = high + 1;
    }
    if next <= MAX_CODE_POINT {
        outside.push((next, MAX_CODE_POINT));
    }
    outside
}

/// Whether `c` is in `ranges`, which must be normalized.
fn contains(ranges: &[Range], c: char) -> bool {
    let c = u32::from(c);
    let i = ranges.partition_point(|&(_, high)| high < c);
    ranges.get(i).is_some_and(|&(low, _)| low <= c)
}

fn single(c: char) -> Vec<Range> {
    vec![(c.into(), c.into())]
}

/// The one code point in `ranges`, or `None` for a class escape such as `\d`.
fn as_single(ranges: &[Range]) -> Option<u32> {
    match ranges {
        &[(low, high)] if low == high => Some(low),
        _ => None,
    }
}

#[derive(Clone, Copy, Debug)]
enum Assertion {
    Start,
    End,
    WordBoundary,
    NotWordBoundary,
}

#[derive(Debug)]
struct Node {
    kind: Kind,
    /// Capped just above `MAX_SIZE`, so that it cannot overflow.
    size: usize,
    /// Whether it can match the empty string.
    nullable: bool,
}

#[derive(Debug)]
enum Kind {
    Set(Vec<Range>),
    Assertion(Assertion),
    Sequence(Vec<Node>),
    Alternatives(Vec<Node>),
    Group {
        child: Box<Node>,
        /// The group's number, or `None` for `(?:`.
        index: Option<usize>,
    },
    Repeat {
        child: Box<Node>,
        min: usize,
        max: Option<usize>,
        greedy: bool,
        /// The numbers of the capturing groups inside `child`.
        groups: ops::Range<usize>,
    },
}

impl Node {
    fn new(kind: Kind) -> Self {
        let (size, nullable) = match &kind {
            Kind::Set(_) => (1, false),
            Kind::Assertion(_) => (1, true),
            Kind::Sequence(items) => (
                items.iter().map(|n| n.size).sum(),
                items.iter().all(|n| n.nullable),
            ),
            Kind::Alternatives(branches) => (
                branches.iter().map(|n| n.size).sum::<usize>() + branches.len() - 1,
                branches.iter().any(|n| n.nullable),
            ),
            Kind::Group { child, .. } => (child.size + 1, child.nullable),
            Kind::Repeat {
                child, min, max, ..
            } => {
                let copies = max.unwrap_or(min + 1).clamp(1, MAX_SIZE + 1);
                (child.size * copies + 1, *min == 0 || child.nullable)
            }
        };
        Node {
            kind,
            size: size.min(MAX_SIZE + 1),
            nullable,
        }
    }
}

/// What is read so far of the whole pattern, or of a group whose `)` is still to come.
#[derive(Default)]
struct Level {
    /// Where its `(` is.
    start: usize,
    /// The group's number, or `None` for `(?:`.
    index: Option<usize>,
    /// The number of the first capturing group from its `(` on.
    first_group: usize,
    /// The alternatives before the one being read.
    alternatives: Vec<Node>,
    /// The terms of the alternative being read.
    terms: Vec<Node>,
}

impl Level {
    fn end_alternative(&mut self) {
        let terms = std::mem::take(&mut self.terms);
        self.alternatives.push(combine(terms, Kind::Sequence));
    }

    fn finish(mut self) -> Node {
        self.end_alternative();
        combine(self.alternatives, Kind::Alternatives)
    }
}

/// `nodes` as one node of the given kind, or as itself if there is only one.
fn combine(mut nodes: Vec<Node>, kind: fn(Vec<Node>) -> Kind) -> Node {
    if nodes.len() == 1 {
        nodes.remove(0)
    } else {
        Node::new(kind(nodes))
    }
}

/// Groups nest on a `Vec` of levels rather than by recursion, so parsing needs little stack.
struct Parser {
    source: Vec<char>,
    position: usize,
    groups: usize,
    class_ranges: usize,
}

impl Parser {
    fn fail<T>(&self, message: impl Into<String>) -> Result<T, SyntaxError> {
        self.fail_at(self.position, message)
    }

    fn fail_at<T>(&self, position: usize, message: impl Into<String>) -> Result<T, SyntaxError> {
        Err(SyntaxError {
            message: message.into(),
            position,
        })
    }

    fn peek(&self) -> Option<char> {
        self.source.get(self.position).copied()
    }

    fn accept(&mut self, c: char) -> bool {
        let accepted = self.peek() == Some(c);
        if accepted {
            self.position += 1;
        }
        accepted
    }

    fn at_quantifier(&self) -> bool {
        matches!(self.peek(), Some('*' | '+' | '?' | '{'))
    }

    fn pattern(&mut self) -> Result<Node, SyntaxError> {
        let mut level = Level::default();
        let mut enclosing = Vec::new();
        while let Some(c) = self.peek() {
            match c {
                '(' => {
                    let group = self.open_group()?;
                    enclosing.push(std::mem::replace(&mut level, group));
                }
                ')' => {
                    let Some(outer) = enclosing.pop() else {
                        return self.fail("Unmatched \")\".");
                    };
                    self.position += 1;
                    let group = std::mem::replace(&mut level, outer);
                    let (start, first_group) = (group.start, group.first_group);
                    let group = Node::new(Kind::Group {
                        index: group.index,
                        child: Box::new(group.finish()),
                    });
                    let term = self.quantified(group, start, first_group)?;
                    level.terms.push(term);
                }
                '|' => {
                    self.position += 1;
                    level.end_alternative();
                }
                _ => {
                    let term = self.term()?;
                    level.terms.push(term);
                }
            }
        }
        if !enclosing.is_empty() {
            return self.fail_at(level.start, "Unterminated group.");
        }
        Ok(level.finish())
    }

    fn open_group(&mut self) -> Result<Level, SyntaxError> {
        let start = self.position;
        let first_group = self.groups + 1;
        self.position += 1;
        let index = if !self.accept('?') {
            self.groups += 1;
            Some(self.groups)
        } else if self.accept(':') {
            None
        } else {
            return self.fail_at(
                start,
                "Only (?: groups are allowed: no lookaround, names or flags.",
            );
        };
        Ok(Level {
            start,
            index,
            first_group,
            ..Level::default()
        })
    }

    /// Anything but a group.
    fn term(&mut self) -> Result<Node, SyntaxError> {
        let start = self.position;
        if let Some(assertion) = self.assertion() {
            if self.at_quantifier() {
                return self.fail("An assertion cannot be repeated.");
            }
            return Ok(Node::new(Kind::Assertion(assertion)));
        }
        let atom = Node::new(Kind::Set(self.atom()?));
        self.quantified(atom, start, self.groups + 1)
    }

    /// `atom`, which starts at `start`, with the quantifier that follows it, if any. The groups
    /// inside it are numbered from `first_group`.
    fn quantified(
        &mut self,
        atom: Node,
        start: usize,
        first_group: usize,
    ) -> Result<Node, SyntaxError> {
        let quantifier_at = self.position;
        let Some((min, max)) = self.quantifier()? else {
            return Ok(atom);
        };
        let greedy = !self.accept('?');
        if self.at_quantifier() {
            return self.fail("Nothing to repeat.");
        }
        if max.is_some_and(|max| max < min) {
            return self.fail_at(
                quantifier_at,
                "The bounds of a quantifier are out of order.",
            );
        }
        // ECMAScript stops such a repetition by rules that an automaton does not follow.
        if atom.nullable {
            return self.fail_at(
                start,
                "A repeated expression must not match the empty string.",
            );
        }
        Ok(Node::new(Kind::Repeat {
            child: Box::new(atom),
            min,
            max,
            greedy,
            groups: first_group..self.groups + 1,
        }))
    }

    fn assertion(&mut self) -> Option<Assertion> {
        let next = self.source.get(self.position + 1);
        let (assertion, length) = match (self.peek()?, next) {
            ('^', _) => (Assertion::Start, 1),
            ('$', _) => (Assertion::End, 1),
            ('\\', Some('b')) => (Assertion::WordBoundary, 2),
            ('\\', Some('B')) => (Assertion::NotWordBoundary, 2),
            _ => return None,
        };
        self.position += length;
        Some(assertion)
    }

    /// The bounds of a quantifier, if there is one here.
    fn quantifier(&mut self) -> Result<Option<(usize, Option<usize>)>, SyntaxError> {
        let open = self.position;
        if self.accept('*') {
            return Ok(Some((0, None)));
        }
        if self.accept('+') {
            return Ok(Some((1, None)));
        }
        if self.accept('?') {
            return Ok(Some((0, Some(1))));
        }
        if !self.accept('{') {
            return Ok(None);
        }
        let min = self.number(open)?;
        let max = if !self.accept(',') {
            Some(min)
        } else if self.peek() == Some('}') {
            None
        } else {
            Some(self.number(open)?)
        };
        if !self.accept('}') {
            return self.fail_at(open, "Invalid quantifier.");
        }
        Ok(Some((min, max)))
    }

    /// Decimal digits, clamped far above any bound that `MAX_SIZE` allows.
    fn number(&mut self, quantifier_at: usize) -> Result<usize, SyntaxError> {
        let start = self.position;
        let mut value = 0;
        while let Some(digit) = self.peek().and_then(|c| c.to_digit(10)) {
            value = (value * 10 + digit).min(100_000);
            self.position += 1;
        }
        if self.position == start {
            return self.fail_at(quantifier_at, "Invalid quantifier.");
        }
        Ok(value as usize)
    }

    fn atom(&mut self) -> Result<Vec<Range>, SyntaxError> {
        let Some(c) = self.peek() else {
            return self.fail("An expression is missing.");
        };
        match c {
            '[' => return self.character_class(),
            '*' | '+' | '?' => return self.fail("Nothing to repeat."),
            ']' | '{' | '}' => return self.fail(format!("\"{c}\" must be escaped.")),
            _ => self.position += 1,
        }
        match c {
            '.' => Ok(complement(LINE_TERMINATORS)),
            '\\' => self.escape(false),
            _ => Ok(single(c)),
        }
    }

    fn character_class(&mut self) -> Result<Vec<Range>, SyntaxError> {
        let open = self.position;
        self.position += 1;
        let negated = self.accept('^');
        let mut ranges = Vec::new();
        while !self.accept(']') {
            let low_at = self.position;
            let low = self.class_atom(open)?;
            let is_range = self.peek() == Some('-')
                && !matches!(self.source.get(self.position + 1), None | Some(']'));
            if !is_range {
                ranges.extend(low);
                continue;
            }
            self.position += 1;
            let high_at = self.position;
            let high = self.class_atom(open)?;
            let (Some(low), Some(high)) = (as_single(&low), as_single(&high)) else {
                return self.fail_at(low_at, "A class escape cannot bound a range.");
            };
            if low > high {
                return self.fail_at(high_at, "A range is out of order.");
            }
            ranges.push((low, high));
        }
        self.class_ranges += ranges.len().saturating_sub(1);
        let set = normalize(ranges);
        Ok(if negated { complement(&set) } else { set })
    }

    fn class_atom(&mut self, open: usize) -> Result<Vec<Range>, SyntaxError> {
        let Some(c) = self.peek() else {
            return self.fail_at(open, "Unterminated character class.");
        };
        self.position += 1;
        if c == '\\' {
            self.escape(true)
        } else {
            Ok(single(c))
        }
    }

    /// The set that the escape after a backslash stands for.
    fn escape(&mut self, in_class: bool) -> Result<Vec<Range>, SyntaxError> {
        let at = self.position - 1;
        let Some(c) = self.peek() else {
            return self.fail_at(at, "A pattern cannot end with \"\\\".");
        };
        self.position += 1;
        Ok(match c {
            'd' => DIGITS.to_vec(),
            'D' => complement(DIGITS),
            'w' => WORD_CHARS.to_vec(),
            'W' => complement(WORD_CHARS),
            's' => SPACES.to_vec(),
            'S' => complement(SPACES),
            't' => single('\t'),
            'n' => single('\n'),
            'v' => single('\u{B}'),
            'f' => single('\u{C}'),
            'r' => single('\r'),
            '0' => {
                if self.peek().is_some_and(|c| c.is_ascii_digit()) {
                    return self.fail_at(at, "Octal escapes are not allowed.");
                }
                single('\0')
            }
            'x' => single(self.hex(2, at)?),
            'u' if self.accept('{') => single(self.braced_hex(at)?),
            'u' => single(self.hex(4, at)?),
            '-' if in_class => single(c),
            _ if SYNTAX_CHARACTERS.contains(c) => single(c),
            _ => return self.fail_at(at, format!("The escape of \"{c}\" is not allowed.")),
        })
    }

    fn hex_digit(&mut self) -> Option<u32> {
        let digit = self.peek()?.to_digit(16)?;
        self.position += 1;
        Some(digit)
    }

    /// Exactly `digits` hexadecimal digits.
    fn hex(&mut self, digits: usize, at: usize) -> Result<char, SyntaxError> {
        let mut value = 0;
        for _ in 0..digits {
            let Some(digit) = self.hex_digit() else {
                return self.fail_at(at, "Invalid hex escape.");
            };
            value = value * 16 + digit;
        }
        self.code_point(value, at)
    }

    /// The rest of `\u{...}`, after the brace.
    fn braced_hex(&mut self, at: usize) -> Result<char, SyntaxError> {
        let start = self.position;
        let mut value = 0;
        while let Some(digit) = self.hex_digit() {
            value = value * 16 + digit;
            if value > MAX_CODE_POINT {
                return self.fail_at(at, "A code point is too large.");
            }
        }
        if self.position == start || !self.accept('}') {
            return self.fail_at(at, "Invalid \\u{...} escape.");
        }
        self.code_point(value, at)
    }

    fn code_point(&self, value: u32, at: usize) -> Result<char, SyntaxError> {
        match char::from_u32(value) {
            Some(c) => Ok(c),
            None => self.fail_at(at, "Surrogate code points are not allowed."),
        }
    }
}

// --- Compiler -------------------------------------------------------------------------------------

/// One instruction of the matcher. A slot holds where a group starts (`2 * index`) or ends
/// (`2 * index + 1`); group 0 is the whole match.
#[derive(Clone, Copy, Debug)]
enum Instruction<'p> {
    /// Reads one character of the set, and goes on to the next instruction.
    Read(&'p [Range]),
    Assert(Assertion),
    /// Goes on to both, preferring the first.
    Split(usize, usize),
    Jump(usize),
    Save(usize),
    /// Clears the slots from the first up to the second.
    Clear(usize, usize),
    Match,
}

struct Compiler<'p> {
    program: Vec<Instruction<'p>>,
}

impl<'p> Compiler<'p> {
    fn next(&self) -> usize {
        self.program.len()
    }

    fn emit(&mut self, instruction: Instruction<'p>) -> usize {
        self.program.push(instruction);
        self.program.len() - 1
    }

    fn node(&mut self, node: &'p Node) {
        match &node.kind {
            Kind::Set(ranges) => {
                self.emit(Instruction::Read(ranges));
            }
            Kind::Assertion(assertion) => {
                self.emit(Instruction::Assert(*assertion));
            }
            Kind::Sequence(items) => items.iter().for_each(|item| self.node(item)),
            Kind::Alternatives(branches) => self.alternatives(branches),
            Kind::Group { child, index } => {
                if let Some(index) = index {
                    self.emit(Instruction::Save(2 * index));
                }
                self.node(child);
                if let Some(index) = index {
                    self.emit(Instruction::Save(2 * index + 1));
                }
            }
            Kind::Repeat {
                child,
                min,
                max,
                greedy,
                groups,
            } => self.repeat(child, *min, *max, *greedy, groups),
        }
    }

    fn alternatives(&mut self, branches: &'p [Node]) {
        let mut jumps = Vec::with_capacity(branches.len());
        for (i, branch) in branches.iter().enumerate() {
            if i + 1 == branches.len() {
                self.node(branch);
                break;
            }
            let split = self.emit(Instruction::Split(0, 0));
            self.node(branch);
            jumps.push(self.emit(Instruction::Jump(0)));
            self.program[split] = Instruction::Split(split + 1, self.next());
        }
        for jump in jumps {
            self.program[jump] = Instruction::Jump(self.next());
        }
    }

    fn repeat(
        &mut self,
        child: &'p Node,
        min: usize,
        max: Option<usize>,
        greedy: bool,
        groups: &ops::Range<usize>,
    ) {
        // As in ECMAScript, each iteration first clears the groups inside.
        let iteration = |compiler: &mut Self| {
            if !groups.is_empty() {
                compiler.emit(Instruction::Clear(2 * groups.start, 2 * groups.end));
            }
            compiler.node(child);
        };
        for _ in 0..min {
            iteration(self);
        }
        let mut splits = Vec::new();
        match max {
            None => {
                let split = self.emit(Instruction::Split(0, 0));
                iteration(self);
                self.emit(Instruction::Jump(split));
                splits.push(split);
            }
            Some(max) => {
                for _ in min..max {
                    splits.push(self.emit(Instruction::Split(0, 0)));
                    iteration(self);
                }
            }
        }
        let after = self.next();
        for split in splits {
            self.program[split] = if greedy {
                Instruction::Split(split + 1, after)
            } else {
                Instruction::Split(after, split + 1)
            };
        }
    }
}

// --- Matcher --------------------------------------------------------------------------------------

/// A compiled pattern.
///
/// A search finds the leftmost match that starts at byte `start` or later; assertions also see the
/// text before it. Every position it takes or gives is a byte offset at a character boundary.
#[derive(Debug)]
pub struct Regex<'p> {
    program: Vec<Instruction<'p>>,
    group_count: usize,
}

impl Regex<'_> {
    pub fn is_match(&self, text: &str, start: usize) -> bool {
        self.search(text, start, 0).is_some()
    }

    /// The bounds of the match.
    pub fn find(&self, text: &str, start: usize) -> Option<ops::Range<usize>> {
        let slots = self.search(text, start, 2)?;
        Some(slots[0]..slots[1])
    }

    /// The bounds of the match and then of each capturing group: `None` for one that took no part.
    pub fn captures(&self, text: &str, start: usize) -> Option<Vec<Option<ops::Range<usize>>>> {
        let slots = self.search(text, start, 2 * (self.group_count + 1))?;
        let bounds = slots.chunks_exact(2).map(|slot| match slot {
            &[start, end] if start != UNSET && end != UNSET => Some(start..end),
            _ => None,
        });
        Some(bounds.collect())
    }

    /// The first `slot_count` slots of the match. With fewer slots, a search copies less, and with
    /// none it stops at the first match it sees.
    fn search(&self, text: &str, start: usize, slot_count: usize) -> Option<Vec<usize>> {
        let mut rest = text.get(start..)?.chars();
        let mut next_char = rest.next();
        let mut position = Position {
            offset: start,
            before: text[..start].chars().next_back(),
            after: next_char,
        };

        let unset = vec![UNSET; slot_count];
        let mut found: Option<Vec<usize>> = None;
        let mut explorer = Explorer::new(&self.program);
        let mut current = Threads::new(slot_count);
        let mut next = Threads::new(slot_count);
        explorer.explore(0, &unset, position, &mut current);
        loop {
            let read = next_char;
            if let Some(c) = read {
                next_char = rest.next();
                position = Position {
                    offset: position.offset + c.len_utf8(),
                    before: read,
                    after: next_char,
                };
            }
            next.clear();
            explorer.next_position();
            for (pc, slots) in current.iter() {
                match (self.program[pc], read) {
                    (Instruction::Match, _) => {
                        if slot_count == 0 {
                            return Some(Vec::new());
                        }
                        let found = found.get_or_insert_default();
                        found.clear();
                        found.extend_from_slice(slots);
                        // The threads after this one have a lower priority.
                        break;
                    }
                    (Instruction::Read(set), Some(c)) if contains(set, c) => {
                        explorer.explore(pc + 1, slots, position, &mut next);
                    }
                    _ => {}
                }
            }
            if found.is_none() && read.is_some() {
                explorer.explore(0, &unset, position, &mut next);
            }
            std::mem::swap(&mut current, &mut next);
            if read.is_none() || (current.is_empty() && found.is_some()) {
                return found;
            }
        }
    }
}

/// The value of a slot that no group has set.
const UNSET: usize = usize::MAX;

/// A place between two characters.
#[derive(Clone, Copy)]
struct Position {
    offset: usize,
    before: Option<char>,
    after: Option<char>,
}

impl Position {
    fn satisfies(self, assertion: Assertion) -> bool {
        let is_word = |c: Option<char>| c.is_some_and(|c| contains(WORD_CHARS, c));
        match assertion {
            Assertion::Start => self.before.is_none(),
            Assertion::End => self.after.is_none(),
            Assertion::WordBoundary => is_word(self.before) != is_word(self.after),
            Assertion::NotWordBoundary => is_word(self.before) == is_word(self.after),
        }
    }
}

/// The threads waiting to read the same character, in priority order, at most one per instruction.
struct Threads {
    instructions: Vec<usize>,
    /// The slots of each thread, one thread after another.
    slots: Vec<usize>,
    slot_count: usize,
}

impl Threads {
    fn new(slot_count: usize) -> Self {
        Threads {
            instructions: Vec::new(),
            slots: Vec::new(),
            slot_count,
        }
    }

    fn is_empty(&self) -> bool {
        self.instructions.is_empty()
    }

    fn clear(&mut self) {
        self.instructions.clear();
        self.slots.clear();
    }

    fn push(&mut self, instruction: usize, slots: &[usize]) {
        self.instructions.push(instruction);
        self.slots.extend_from_slice(slots);
    }

    fn iter(&self) -> impl Iterator<Item = (usize, &[usize])> {
        self.instructions.iter().enumerate().map(|(i, &pc)| {
            let start = i * self.slot_count;
            (pc, &self.slots[start..start + self.slot_count])
        })
    }
}

/// Follows the instructions that read nothing. It visits each at most once per position: the first
/// visit has the highest priority, and any later one would find the same matches.
struct Explorer<'r, 'p> {
    program: &'r [Instruction<'p>],
    /// For each instruction, the last position it was visited at.
    visited: Vec<usize>,
    /// Counts positions, from 1.
    position: usize,
    slots: Vec<usize>,
    stack: Vec<Task>,
}

enum Task {
    Visit(usize),
    /// Undoes a change to `slots`, once everything after the change is visited.
    Restore {
        slot: usize,
        value: usize,
    },
}

impl<'r, 'p> Explorer<'r, 'p> {
    fn new(program: &'r [Instruction<'p>]) -> Self {
        Explorer {
            program,
            visited: vec![0; program.len()],
            position: 1,
            slots: Vec::new(),
            stack: Vec::new(),
        }
    }

    fn next_position(&mut self) {
        self.position += 1;
    }

    fn set_slot(&mut self, slot: usize, value: usize) {
        if let Some(current) = self.slots.get_mut(slot) {
            let value = std::mem::replace(current, value);
            self.stack.push(Task::Restore { slot, value });
        }
    }

    /// Adds to `threads`, in priority order, what is reached from `start` without reading.
    fn explore(&mut self, start: usize, slots: &[usize], at: Position, threads: &mut Threads) {
        self.slots.clear();
        self.slots.extend_from_slice(slots);
        self.stack.push(Task::Visit(start));
        while let Some(task) = self.stack.pop() {
            let pc = match task {
                Task::Visit(pc) => pc,
                Task::Restore { slot, value } => {
                    self.slots[slot] = value;
                    continue;
                }
            };
            if self.visited[pc] == self.position {
                continue;
            }
            self.visited[pc] = self.position;
            match self.program[pc] {
                Instruction::Jump(target) => self.stack.push(Task::Visit(target)),
                Instruction::Split(first, second) => {
                    self.stack.push(Task::Visit(second));
                    self.stack.push(Task::Visit(first));
                }
                Instruction::Save(slot) => {
                    self.set_slot(slot, at.offset);
                    self.stack.push(Task::Visit(pc + 1));
                }
                Instruction::Clear(from, to) => {
                    for slot in from..to.min(self.slots.len()) {
                        self.set_slot(slot, UNSET);
                    }
                    self.stack.push(Task::Visit(pc + 1));
                }
                Instruction::Assert(assertion) => {
                    if at.satisfies(assertion) {
                        self.stack.push(Task::Visit(pc + 1));
                    }
                }
                Instruction::Read(_) | Instruction::Match => threads.push(pc, &self.slots),
            }
        }
    }
}
