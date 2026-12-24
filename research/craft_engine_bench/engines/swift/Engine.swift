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

// Craft bench engine, Swift port of ../js/engine.mjs.
//
// Keys are interned to Int32 symbols: Swift strings do not cache their hash.
// Only the standard library is used, so the port also builds without Foundation.

enum Value {
  case null, bool(Bool), int(Int), double(Double), string(String)
  case list(ListBox), map(MapBox)
}

final class ListBox {
  var items: [Value]
  init(_ items: [Value]) { self.items = items }
}

final class MapBox {
  var keys: [Int32] = []
  var values: [Value] = []
  subscript(k: Int32) -> Value? {
    get {
      for i in keys.indices where keys[i] == k { return values[i] }
      return nil
    }
    set {
      if let i = keys.firstIndex(of: k) { values[i] = newValue! } else { keys.append(k); values.append(newValue!) }
    }
  }
}

func same(_ a: Value, _ b: Value) -> Bool {
  switch (a, b) {
  case (.null, .null): return true
  case let (.bool(x), .bool(y)): return x == y
  case let (.int(x), .int(y)): return x == y
  case let (.double(x), .double(y)): return x == y
  case let (.int(x), .double(y)), let (.double(y), .int(x)): return Double(x) == y
  case let (.string(x), .string(y)): return x == y
  case let (.list(x), .list(y)): return x === y
  case let (.map(x), .map(y)): return x === y
  default: return false
  }
}

indirect enum Expr {
  case lit(Value), data([Int32]), scope(Int, [Int32]), media(Int), bin(UInt8, Expr, Expr), cond(Expr, Expr, Expr)
  case concat([Expr]), arg(Int32)
}

final class AtomTemplate {
  let type: Int32, keys: [Int32], exprs: [Expr], children: [TNode]
  init(_ type: Int32, _ keys: [Int32], _ exprs: [Expr], _ children: [TNode]) {
    self.type = type; self.keys = keys; self.exprs = exprs; self.children = children
  }
}

indirect enum TNode {
  case atom(AtomTemplate), use(Int, [Int32], [Expr]), when(Expr, TNode, TNode?), each(Expr, TNode)
}

final class Node {
  var id = 0
  let source: AtomTemplate
  let values: [Value], children: [Node]
  init(_ source: AtomTemplate, _ values: [Value], _ children: [Node]) {
    self.source = source; self.values = values; self.children = children
  }
}

final class Symbols {
  var ids: [String: Int32] = [:]
  var names: [String] = []
  func get(_ s: String) -> Int32 {
    if let i = ids[s] { return i }
    ids[s] = Int32(names.count)
    names.append(s)
    return Int32(names.count - 1)
  }
}

struct Reader {
  let b: [UInt8]
  var p = 0
  var strings: [String] = []
  var syms: [Int32] = []

  init(_ b: [UInt8], _ symbols: Symbols) {
    self.b = b
    for _ in 0..<varint() {
      let n = varint()
      let s = String(decoding: b[p..<p + n], as: UTF8.self)
      p += n
      strings.append(s)
      syms.append(symbols.get(s))
    }
  }
  mutating func u8() -> UInt8 { defer { p += 1 }; return b[p] }
  mutating func varint() -> Int {
    var r = 0, shift = 0
    while true {
      let x = Int(u8())
      r |= (x & 127) << shift
      if x < 128 { return r }
      shift += 7
    }
  }
  mutating func sym() -> Int32 { syms[varint()] }
  mutating func many<T>(_ f: (inout Reader) -> T) -> [T] {
    let n = varint()
    var a: [T] = []
    a.reserveCapacity(n)
    for _ in 0..<n { a.append(f(&self)) }
    return a
  }
  mutating func value(_ tag: UInt8) -> Value {
    switch tag {
    case 0: return .null
    case 1: return .bool(false)
    case 2: return .bool(true)
    case 3:
      let z = varint()
      return .int(z & 1 == 0 ? z / 2 : -((z + 1) / 2))
    case 4: return .string(strings[varint()])
    case 5:
      var bits: UInt64 = 0
      for i in 0..<8 { bits |= UInt64(u8()) << UInt64(8 * i) }
      return .double(Double(bitPattern: bits))
    case 13: return .list(ListBox(many { r in let t = r.u8(); return r.value(t) }))
    case 14:
      let m = MapBox()
      for _ in 0..<varint() {
        let k = sym(), t = u8()
        m.keys.append(k)
        m.values.append(value(t))
      }
      return .map(m)
    default: fatalError("bad value tag \(tag)")
    }
  }
  mutating func expr() -> Expr {
    let tag = u8()
    switch tag {
    case 6: return .data(many { $0.sym() })
    case 7:
      let depth = varint()
      return .scope(depth, many { $0.sym() })
    case 8: return .media(Int(u8()))
    case 9:
      let op = u8(), l = expr()
      return .bin(op, l, expr())
    case 10:
      let c = expr(), a = expr()
      return .cond(c, a, expr())
    case 11: return .concat(many { $0.expr() })
    case 12: return .arg(sym())
    default: return .lit(value(tag))
    }
  }
  mutating func props() -> ([Int32], [Expr]) {
    var keys: [Int32] = [], exprs: [Expr] = []
    for _ in 0..<varint() {
      keys.append(sym())
      exprs.append(expr())
    }
    return (keys, exprs)
  }
  mutating func node() -> TNode {
    let tag = u8()
    switch tag {
    case 0:
      let type = sym(), (keys, exprs) = props()
      return .atom(AtomTemplate(type, keys, exprs, many { $0.node() }))
    case 1:
      let index = varint(), (keys, exprs) = props()
      return .use(index, keys, exprs)
    case 2:
      let c = expr(), a = node()
      return .when(c, a, u8() == 1 ? node() : nil)
    case 3:
      let list = expr()
      return .each(list, node())
    default: fatalError("bad node tag \(tag)")
    }
  }
}

struct Commands {
  var b: [UInt8] = []
  var count = 0
  init() { b.reserveCapacity(1 << 16) }
  mutating func reset() { b.removeAll(keepingCapacity: true); count = 0 }
  mutating func u8(_ v: UInt8) { b.append(v) }
  mutating func varint(_ v: Int) {
    var v = v
    while v > 127 { b.append(UInt8(v & 127) | 128); v >>= 7 }
    b.append(UInt8(v))
  }
  mutating func str(_ s: String) {
    varint(s.utf8.count)
    b.append(contentsOf: s.utf8)
  }
  mutating func value(_ v: Value) {
    switch v {
    case .null: u8(0)
    case let .bool(x): u8(x ? 2 : 1)
    case let .int(i): u8(3); varint(i >= 0 ? i * 2 : -i * 2 - 1)
    case let .double(d) where d == d.rounded(.towardZero): value(.int(Int(d)))
    case let .double(d):
      u8(5)
      for i in 0..<8 { u8(UInt8(truncatingIfNeeded: d.bitPattern >> UInt64(8 * i))) }
    case let .string(s): u8(4); str(s)
    default: fatalError("not a property value")
    }
  }
}

struct Args {
  var keys: [Int32] = []
  var values: [Value] = []
}

final class CraftEngine {
  let symbols = Symbols()
  let templates: [TNode]
  let data: Value
  var media: [Value] = [.int(390), .int(844), .string("phone"), .int(3), .bool(false)]
  var cmd = Commands()
  var root: Node?
  var nextId = 1
  var scope: [Value] = []

  init(template: [UInt8], data bytes: [UInt8]) {
    var r = Reader(template, symbols)
    templates = r.many { r in _ = r.sym(); return r.node() }
    var d = Reader(bytes, symbols)
    let tag = d.u8()
    data = d.value(tag)
  }

  func setMedia(_ w: Int, _ h: Int, _ type: String, _ density: Int, _ dark: Bool) {
    media = [.int(w), .int(h), .string(type), .int(density), .bool(dark)]
  }

  func setItem(_ i: Int, _ key: String, _ value: Value) {
    guard case let .map(m) = data, case let .list(l)? = m[symbols.get("items")], case let .map(item) = l.items[i]
    else { return }
    item[symbols.get(key)] = value
  }

  func reset() { root = nil; nextId = 1 }

  @discardableResult func render() -> Int {
    cmd.reset()
    var out: [Node] = []
    expand(templates[0], Args(), &out)
    let next = out[0]
    if let root { patch(root, next) } else { create(next); insert(0, 0, next.id) }
    root = next
    return cmd.b.count
  }

  func truthy(_ v: Value) -> Bool {
    switch v {
    case .null: return false
    case let .bool(b): return b
    case let .int(i): return i != 0
    case let .double(d): return d != 0
    default: return true
    }
  }

  func lookup(_ root: Value, _ path: [Int32]) -> Value {
    var v = root
    for s in path {
      guard case let .map(m) = v, let n = m[s] else { return .null }
      v = n
    }
    return v
  }

  func eval(_ e: Expr, _ args: Args) -> Value {
    switch e {
    case let .lit(v): return v
    case let .data(path): return lookup(data, path)
    case let .scope(depth, path): return lookup(scope[scope.count - 1 - depth], path)
    case let .media(f): return media[f]
    case let .bin(op, l, r): return binary(op, l, r, args)
    case let .cond(c, a, b): return truthy(eval(c, args)) ? eval(a, args) : eval(b, args)
    case let .concat(parts):
      var s = ""
      for p in parts {
        switch eval(p, args) {
        case .null: s += "null"
        case let .bool(b): s += b ? "true" : "false"
        case let .int(i): s += String(i)
        case let .double(d): s += d == d.rounded() ? String(Int(d)) : String(d)
        case let .string(t): s += t
        default: break
        }
      }
      return .string(s)
    case let .arg(name):
      for i in args.keys.indices where args.keys[i] == name { return args.values[i] }
      return .null
    }
  }

  func number(_ v: Value) -> Double {
    switch v {
    case let .int(i): return Double(i)
    case let .double(d): return d
    default: fatalError("not a number")
    }
  }

  func binary(_ op: UInt8, _ le: Expr, _ re: Expr, _ args: Args) -> Value {
    let l = eval(le, args)
    if op == 10 { return .bool(truthy(l) && truthy(eval(re, args))) }
    if op == 11 { return .bool(truthy(l) || truthy(eval(re, args))) }
    let r = eval(re, args)
    if op == 8 { return .bool(same(l, r)) }
    if op == 9 { return .bool(!same(l, r)) }
    let a = number(l), b = number(r)
    switch op {
    case 0: return .double(a + b)
    case 1: return .double(a - b)
    case 2: return .double(a * b)
    case 3: return .double(a / b)
    case 4: return .bool(a < b)
    case 5: return .bool(a <= b)
    case 6: return .bool(a > b)
    default: return .bool(a >= b)
    }
  }

  func expand(_ n: TNode, _ args: Args, _ out: inout [Node]) {
    switch n {
    case let .atom(t):
      var values: [Value] = []
      values.reserveCapacity(t.exprs.count)
      for e in t.exprs { values.append(eval(e, args)) }
      var children: [Node] = []
      children.reserveCapacity(t.children.count)
      for c in t.children { expand(c, args, &children) }
      out.append(Node(t, values, children))
    case let .use(index, keys, exprs):
      var inner = Args(keys: keys)
      inner.values.reserveCapacity(keys.count)
      for e in exprs { inner.values.append(eval(e, args)) }
      expand(templates[index], inner, &out)
    case let .when(c, a, b):
      if truthy(eval(c, args)) { expand(a, args, &out) } else if let b { expand(b, args, &out) }
    case let .each(list, body):
      guard case let .list(l) = eval(list, args) else { return }
      for item in l.items {
        scope.append(item)
        expand(body, args, &out)
        scope.removeLast()
      }
    }
  }

  func create(_ n: Node) {
    n.id = nextId
    nextId += 1
    cmd.u8(1); cmd.varint(n.id); cmd.str(symbols.names[Int(n.source.type)]); cmd.count += 1
    for i in n.values.indices { set(n.id, n.source.keys[i], n.values[i]) }
    for i in n.children.indices {
      create(n.children[i])
      insert(n.id, i, n.children[i].id)
    }
  }
  func set(_ id: Int, _ key: Int32, _ v: Value) {
    cmd.u8(2); cmd.varint(id); cmd.str(symbols.names[Int(key)]); cmd.value(v); cmd.count += 1
  }
  func insert(_ parent: Int, _ index: Int, _ id: Int) {
    cmd.u8(3); cmd.varint(parent); cmd.varint(index); cmd.varint(id); cmd.count += 1
  }
  func remove(_ parent: Int, _ index: Int) { cmd.u8(4); cmd.varint(parent); cmd.varint(index); cmd.count += 1 }

  func patch(_ prev: Node, _ next: Node) {
    next.id = prev.id
    let identical = prev.source === next.source
    for i in next.values.indices where !identical || !same(prev.values[i], next.values[i]) {
      set(next.id, next.source.keys[i], next.values[i])
    }
    let a = prev.children, b = next.children, common = min(a.count, b.count)
    for i in 0..<common {
      if a[i].source.type == b[i].source.type {
        patch(a[i], b[i])
      } else {
        remove(next.id, i)
        create(b[i])
        insert(next.id, i, b[i].id)
      }
    }
    for i in stride(from: a.count - 1, through: common, by: -1) { remove(next.id, i) }
    for i in common..<b.count {
      create(b[i])
      insert(next.id, i, b[i].id)
    }
  }

  func hash() -> UInt32 {
    var h: UInt32 = 0x811c_9dc5
    for x in cmd.b { h = (h ^ UInt32(x)) &* 0x0100_0193 }
    return h
  }
}
