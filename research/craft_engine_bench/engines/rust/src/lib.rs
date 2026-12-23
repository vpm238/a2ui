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

//! Craft bench engine, Rust port of ../js/engine.mjs. No unsafe code outside
//! the C ABI at the end. Keys are interned to u32 symbols, as in the C++ port.
use std::collections::HashMap;
use std::rc::Rc;

type Sym = u32;

#[derive(Clone)]
pub enum Value {
    Null,
    Bool(bool),
    Int(i64),
    Double(f64),
    Str(Rc<str>),
    List(Rc<Vec<Value>>),
    Map(Rc<Vec<(Sym, Value)>>),
}
use Value::*;

fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Null, Null) => true,
        (Bool(x), Bool(y)) => x == y,
        (Int(x), Int(y)) => x == y,
        (Double(x), Double(y)) => x == y,
        (Int(x), Double(y)) | (Double(y), Int(x)) => *x as f64 == *y,
        (Str(x), Str(y)) => Rc::ptr_eq(x, y) || x == y,
        _ => false,
    }
}

enum Expr {
    Lit(Value),
    Data(Vec<Sym>),
    Scope(usize, Vec<Sym>),
    Media(usize),
    Bin(u8, Box<Expr>, Box<Expr>),
    Cond(Box<Expr>, Box<Expr>, Box<Expr>),
    Concat(Vec<Expr>),
    Arg(Sym),
}

struct Atom {
    kind: Sym,
    keys: Vec<Sym>,
    exprs: Vec<Expr>,
    children: Vec<TNode>,
}

enum TNode {
    Atom(Rc<Atom>),
    Use(usize, Vec<Sym>, Vec<Expr>),
    When(Expr, Box<TNode>, Option<Box<TNode>>),
    Each(Expr, Box<TNode>),
}

struct Node {
    id: u64,
    source: Rc<Atom>,
    values: Vec<Value>,
    children: Vec<Node>,
}

#[derive(Default)]
struct Symbols {
    ids: HashMap<Rc<str>, Sym>,
    names: Vec<Rc<str>>,
}

impl Symbols {
    fn get(&mut self, s: &str) -> Sym {
        if let Some(i) = self.ids.get(s) {
            return *i;
        }
        let (name, i): (Rc<str>, _) = (s.into(), self.names.len() as Sym);
        self.names.push(name.clone());
        self.ids.insert(name, i);
        i
    }
}

struct Reader<'a> {
    b: &'a [u8],
    p: usize,
    strings: Vec<Rc<str>>,
    syms: Vec<Sym>,
}

impl<'a> Reader<'a> {
    fn new(b: &'a [u8], symbols: &mut Symbols) -> Self {
        let mut r = Reader { b, p: 0, strings: vec![], syms: vec![] };
        for _ in 0..r.varint() {
            let n = r.varint();
            let s = std::str::from_utf8(&b[r.p..r.p + n]).expect("template strings are UTF-8");
            r.p += n;
            r.strings.push(s.into());
            r.syms.push(symbols.get(s));
        }
        r
    }
    fn u8(&mut self) -> u8 {
        self.p += 1;
        self.b[self.p - 1]
    }
    fn varint(&mut self) -> usize {
        let (mut r, mut shift) = (0, 0);
        loop {
            let x = self.u8() as usize;
            r |= (x & 127) << shift;
            if x < 128 {
                return r;
            }
            shift += 7;
        }
    }
    fn sym(&mut self) -> Sym {
        let i = self.varint();
        self.syms[i]
    }
    fn many<T>(&mut self, mut f: impl FnMut(&mut Self) -> T) -> Vec<T> {
        (0..self.varint()).map(|_| f(self)).collect()
    }
    fn next_value(&mut self) -> Value {
        let tag = self.u8();
        self.value(tag)
    }
    fn value(&mut self, tag: u8) -> Value {
        match tag {
            0 => Null,
            1 => Bool(false),
            2 => Bool(true),
            3 => {
                let z = self.varint() as i64;
                Int(if z & 1 == 0 { z / 2 } else { -((z + 1) / 2) })
            }
            4 => {
                let i = self.varint();
                Str(self.strings[i].clone())
            }
            5 => {
                self.p += 8;
                Double(f64::from_le_bytes(self.b[self.p - 8..self.p].try_into().unwrap()))
            }
            13 => List(Rc::new(self.many(Self::next_value))),
            14 => Map(Rc::new(self.many(|r| (r.sym(), r.next_value())))),
            _ => panic!("bad value tag {tag}"),
        }
    }
    fn boxed(&mut self) -> Box<Expr> {
        Box::new(self.expr())
    }
    fn expr(&mut self) -> Expr {
        match self.u8() {
            6 => Expr::Data(self.many(Self::sym)),
            7 => Expr::Scope(self.varint(), self.many(Self::sym)),
            8 => Expr::Media(self.u8() as usize),
            9 => Expr::Bin(self.u8(), self.boxed(), self.boxed()),
            10 => Expr::Cond(self.boxed(), self.boxed(), self.boxed()),
            11 => Expr::Concat(self.many(Self::expr)),
            12 => Expr::Arg(self.sym()),
            tag => Expr::Lit(self.value(tag)),
        }
    }
    fn props(&mut self) -> (Vec<Sym>, Vec<Expr>) {
        self.many(|r| (r.sym(), r.expr())).into_iter().unzip()
    }
    fn node(&mut self) -> TNode {
        match self.u8() {
            0 => {
                let kind = self.sym();
                let (keys, exprs) = self.props();
                TNode::Atom(Rc::new(Atom { kind, keys, exprs, children: self.many(Self::node) }))
            }
            1 => {
                let i = self.varint();
                let (keys, exprs) = self.props();
                TNode::Use(i, keys, exprs)
            }
            2 => {
                let (c, a) = (self.expr(), Box::new(self.node()));
                TNode::When(c, a, (self.u8() == 1).then(|| Box::new(self.node())))
            }
            3 => TNode::Each(self.expr(), Box::new(self.node())),
            tag => panic!("bad node tag {tag}"),
        }
    }
}

#[derive(Default)]
pub struct Commands {
    pub b: Vec<u8>,
    pub count: u32,
}

impl Commands {
    fn u8(&mut self, v: u8) {
        self.b.push(v)
    }
    fn varint(&mut self, mut v: u64) {
        while v > 127 {
            self.b.push((v & 127) as u8 | 128);
            v >>= 7;
        }
        self.b.push(v as u8);
    }
    fn str(&mut self, s: &str) {
        self.varint(s.len() as u64);
        self.b.extend_from_slice(s.as_bytes());
    }
    fn value(&mut self, v: &Value) {
        match v {
            Null => self.u8(0),
            Bool(x) => self.u8(if *x { 2 } else { 1 }),
            Int(i) => {
                self.u8(3);
                self.varint(if *i >= 0 { *i as u64 * 2 } else { i.unsigned_abs() * 2 - 1 });
            }
            Double(d) if d.trunc() == *d => self.value(&Int(*d as i64)),
            Double(d) => {
                self.u8(5);
                self.b.extend_from_slice(&d.to_le_bytes());
            }
            Str(s) => {
                self.u8(4);
                self.str(s);
            }
            _ => panic!("not a property value"),
        }
    }
}

fn truthy(v: &Value) -> bool {
    match v {
        Null => false,
        Bool(b) => *b,
        Int(i) => *i != 0,
        Double(d) => *d != 0.0,
        _ => true,
    }
}

fn find(map: &[(Sym, Value)], k: Sym) -> Option<&Value> {
    map.iter().find(|e| e.0 == k).map(|e| &e.1)
}

fn lookup(root: &Value, path: &[Sym]) -> Value {
    let mut v = root;
    for s in path {
        match v {
            Map(m) => match find(m, *s) {
                Some(n) => v = n,
                None => return Null,
            },
            _ => return Null,
        }
    }
    v.clone()
}

fn number(v: &Value) -> f64 {
    match v {
        Int(i) => *i as f64,
        Double(d) => *d,
        _ => panic!("not a number"),
    }
}

/// What one expansion reads; separate from the tree and the command buffer it writes.
struct Env<'a> {
    templates: &'a [TNode],
    data: &'a Value,
    media: &'a [Value; 5],
}

type Args = [(Sym, Value)];

impl Env<'_> {
    fn eval(&self, e: &Expr, args: &Args, scope: &[Value]) -> Value {
        match e {
            Expr::Lit(v) => v.clone(),
            Expr::Data(path) => lookup(self.data, path),
            Expr::Scope(depth, path) => lookup(&scope[scope.len() - 1 - depth], path),
            Expr::Media(f) => self.media[*f].clone(),
            Expr::Bin(op, l, r) => self.binary(*op, l, r, args, scope),
            Expr::Cond(c, a, b) => {
                self.eval(if truthy(&self.eval(c, args, scope)) { a } else { b }, args, scope)
            }
            Expr::Concat(parts) => {
                use std::fmt::Write;
                let mut s = String::new();
                for p in parts {
                    match self.eval(p, args, scope) {
                        Str(t) => s.push_str(&t),
                        Int(i) => write!(s, "{i}").unwrap(),
                        Double(d) => write!(s, "{d}").unwrap(),
                        Bool(b) => write!(s, "{b}").unwrap(),
                        _ => s.push_str("null"),
                    }
                }
                Str(s.into())
            }
            Expr::Arg(name) => find(args, *name).cloned().unwrap_or(Null),
        }
    }

    fn binary(&self, op: u8, l: &Expr, r: &Expr, args: &Args, scope: &[Value]) -> Value {
        let l = self.eval(l, args, scope);
        match op {
            10 => return Bool(truthy(&l) && truthy(&self.eval(r, args, scope))),
            11 => return Bool(truthy(&l) || truthy(&self.eval(r, args, scope))),
            _ => {}
        }
        let r = self.eval(r, args, scope);
        match op {
            8 => return Bool(same(&l, &r)),
            9 => return Bool(!same(&l, &r)),
            _ => {}
        }
        let (a, b) = (number(&l), number(&r));
        match op {
            0 => Double(a + b),
            1 => Double(a - b),
            2 => Double(a * b),
            3 => Double(a / b),
            4 => Bool(a < b),
            5 => Bool(a <= b),
            6 => Bool(a > b),
            _ => Bool(a >= b),
        }
    }

    fn expand(&self, n: &TNode, args: &Args, scope: &mut Vec<Value>, out: &mut Vec<Node>) {
        match n {
            TNode::Atom(t) => {
                let values = t.exprs.iter().map(|e| self.eval(e, args, scope)).collect();
                let mut children = Vec::with_capacity(t.children.len());
                for c in &t.children {
                    self.expand(c, args, scope, &mut children);
                }
                out.push(Node { id: 0, source: t.clone(), values, children });
            }
            TNode::Use(index, keys, exprs) => {
                let inner: Vec<_> = keys.iter().zip(exprs).map(|(k, e)| (*k, self.eval(e, args, scope))).collect();
                self.expand(&self.templates[*index], &inner, scope, out);
            }
            TNode::When(c, a, b) => {
                if truthy(&self.eval(c, args, scope)) {
                    self.expand(a, args, scope, out)
                } else if let Some(b) = b {
                    self.expand(b, args, scope, out)
                }
            }
            TNode::Each(list, body) => {
                if let List(l) = self.eval(list, args, scope) {
                    for item in l.iter() {
                        scope.push(item.clone());
                        self.expand(body, args, scope, out);
                        scope.pop();
                    }
                }
            }
        }
    }
}

pub struct Engine {
    symbols: Symbols,
    templates: Vec<TNode>,
    data: Value,
    media: [Value; 5],
    pub cmd: Commands,
    root: Option<Node>,
    next_id: u64,
}

impl Engine {
    pub fn new(template: &[u8], data: &[u8]) -> Self {
        let mut symbols = Symbols::default();
        let templates = Reader::new(template, &mut symbols).many(|r| {
            r.sym();
            r.node()
        });
        let data = Reader::new(data, &mut symbols).next_value();
        let media = [Int(390), Int(844), Str("phone".into()), Int(3), Bool(false)];
        Engine { symbols, templates, data, media, cmd: Commands::default(), root: None, next_id: 1 }
    }

    pub fn set_media(&mut self, w: f64, h: f64, kind: &str, density: f64, dark: bool) {
        self.media = [Double(w), Double(h), Str(kind.into()), Double(density), Bool(dark)];
    }

    pub fn set_item(&mut self, i: usize, key: &str, value: Value) {
        let (items, key) = (self.symbols.get("items"), self.symbols.get(key));
        let Map(m) = &mut self.data else { return };
        let Some((_, List(l))) = Rc::make_mut(m).iter_mut().find(|e| e.0 == items) else { return };
        let Map(item) = &mut Rc::make_mut(l)[i] else { return };
        let item = Rc::make_mut(item);
        match item.iter_mut().find(|e| e.0 == key) {
            Some(e) => e.1 = value,
            None => item.push((key, value)),
        }
    }

    pub fn reset(&mut self) {
        self.root = None;
        self.next_id = 1;
    }

    pub fn render(&mut self) -> usize {
        self.cmd.b.clear();
        self.cmd.count = 0;
        let env = Env { templates: &self.templates, data: &self.data, media: &self.media };
        let mut out = Vec::with_capacity(1);
        env.expand(&self.templates[0], &[], &mut Vec::new(), &mut out);
        let mut next = out.pop().expect("the root template gives a node");
        match self.root.take() {
            None => {
                self.create(&mut next);
                self.insert(0, 0, next.id);
            }
            Some(prev) => self.patch(&prev, &mut next),
        }
        self.root = Some(next);
        self.cmd.b.len()
    }

    fn create(&mut self, n: &mut Node) {
        n.id = self.next_id;
        self.next_id += 1;
        self.cmd.u8(1);
        self.cmd.varint(n.id);
        self.cmd.str(&self.symbols.names[n.source.kind as usize]);
        self.cmd.count += 1;
        for (k, v) in n.source.keys.iter().zip(&n.values) {
            self.set(n.id, *k, v);
        }
        for (i, c) in n.children.iter_mut().enumerate() {
            self.create(c);
            self.insert(n.id, i, c.id);
        }
    }

    fn set(&mut self, id: u64, key: Sym, v: &Value) {
        self.cmd.u8(2);
        self.cmd.varint(id);
        self.cmd.str(&self.symbols.names[key as usize]);
        self.cmd.value(v);
        self.cmd.count += 1;
    }

    fn insert(&mut self, parent: u64, index: usize, id: u64) {
        self.cmd.u8(3);
        self.cmd.varint(parent);
        self.cmd.varint(index as u64);
        self.cmd.varint(id);
        self.cmd.count += 1;
    }

    fn remove(&mut self, parent: u64, index: usize) {
        self.cmd.u8(4);
        self.cmd.varint(parent);
        self.cmd.varint(index as u64);
        self.cmd.count += 1;
    }

    fn patch(&mut self, prev: &Node, next: &mut Node) {
        next.id = prev.id;
        let identical = Rc::ptr_eq(&prev.source, &next.source);
        for (i, v) in next.values.iter().enumerate() {
            if !identical || !same(&prev.values[i], v) {
                self.set(next.id, next.source.keys[i], v);
            }
        }
        let common = prev.children.len().min(next.children.len());
        for i in 0..common {
            let (a, b) = (&prev.children[i], &mut next.children[i]);
            if a.source.kind == b.source.kind {
                self.patch(a, b);
            } else {
                self.remove(next.id, i);
                self.create(b);
                self.insert(next.id, i, b.id);
            }
        }
        for i in (common..prev.children.len()).rev() {
            self.remove(next.id, i);
        }
        for i in common..next.children.len() {
            self.create(&mut next.children[i]);
            self.insert(next.id, i, next.children[i].id);
        }
    }

    pub fn hash(&self) -> u32 {
        self.cmd.b.iter().fold(0x811c9dc5, |h, x| (h ^ *x as u32).wrapping_mul(0x01000193))
    }
}

/// The same C ABI as the C++ port.
mod ffi {
    use super::*;

    /// # Safety
    /// `t` and `d` must point to `tn` and `dn` readable bytes.
    #[no_mangle]
    pub unsafe extern "C" fn craft_new(t: *const u8, tn: usize, d: *const u8, dn: usize) -> *mut Engine {
        let (t, d) = (std::slice::from_raw_parts(t, tn), std::slice::from_raw_parts(d, dn));
        Box::into_raw(Box::new(Engine::new(t, d)))
    }
    /// # Safety
    /// `e` must come from `craft_new` and not be used again.
    #[no_mangle]
    pub unsafe extern "C" fn craft_free(e: *mut Engine) {
        drop(Box::from_raw(e))
    }
    #[no_mangle]
    pub extern "C" fn craft_reset(e: &mut Engine) {
        e.reset()
    }
    #[no_mangle]
    pub extern "C" fn craft_render(e: &mut Engine) -> usize {
        e.render()
    }
    #[no_mangle]
    pub extern "C" fn craft_commands(e: &Engine) -> *const u8 {
        e.cmd.b.as_ptr()
    }
    #[no_mangle]
    pub extern "C" fn craft_count(e: &Engine) -> u32 {
        e.cmd.count
    }
    #[no_mangle]
    pub extern "C" fn craft_hash(e: &Engine) -> u32 {
        e.hash()
    }
    #[no_mangle]
    pub extern "C" fn craft_set_likes(e: &mut Engine, i: usize, v: f64) {
        e.set_item(i, "likes", Value::Double(v))
    }
    #[no_mangle]
    pub extern "C" fn craft_set_media(e: &mut Engine, w: f64, h: f64, kind: usize, density: f64, dark: i32) {
        e.set_media(w, h, ["phone", "tablet", "watch", "tv", "xr"][kind], density, dark != 0)
    }
    /// Allocates input buffers for hosts without an allocator (Wasm).
    #[no_mangle]
    pub extern "C" fn malloc_input(n: usize) -> *mut u8 {
        Box::leak(vec![0u8; n].into_boxed_slice()).as_mut_ptr()
    }
}
