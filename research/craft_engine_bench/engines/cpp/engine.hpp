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

// Craft bench engine, C++20 port of ../js/engine.mjs.
//
// Keys and atom types are interned to pointers, because C++ strings do not
// cache their hash the way Dart, Java and JavaScript strings do.
#pragma once
#include <charconv>
#include <cmath>
#include <cstdint>
#include <cstdlib>
#include <cstring>
#include <memory>
#include <stdexcept>
#include <string>
#include <string_view>
#include <unordered_set>
#include <utility>
#include <variant>
#include <vector>

namespace craft {

using Sym = const std::string*;
struct Value;
using List = std::vector<Value>;
using Map = std::vector<std::pair<Sym, Value>>;
using Str = std::shared_ptr<const std::string>;

using ValueBase =
    std::variant<std::monostate, bool, int64_t, double, Str, std::shared_ptr<List>, std::shared_ptr<Map>>;
struct Value : ValueBase {
  using ValueBase::ValueBase;
};

inline bool equal(const Value& a, const Value& b) {
  if (a.index() != b.index()) {
    const auto num = [](const Value& v, double& out) {
      if (auto i = std::get_if<int64_t>(&v)) return out = double(*i), true;
      if (auto d = std::get_if<double>(&v)) return out = *d, true;
      return false;
    };
    double x, y;
    return num(a, x) && num(b, y) && x == y;
  }
  if (auto s = std::get_if<Str>(&a)) {
    const Str& t = std::get<Str>(b);
    return *s == t || **s == *t;
  }
  return static_cast<const ValueBase&>(a) == static_cast<const ValueBase&>(b);
}

struct Interner {
  std::unordered_set<std::string> set;
  Sym get(std::string_view s) { return &*set.emplace(s).first; }
};

enum class ExprKind : uint8_t { lit, data, scope, media, bin, cond, concat, arg };

struct Expr {
  ExprKind kind = ExprKind::lit;
  uint8_t op = 0;
  uint32_t depth = 0;
  Sym name = nullptr;
  Value lit;
  std::vector<Sym> path;
  std::vector<Expr> kids;
};

enum class NodeKind : uint8_t { atom, use, when, each };

struct TNode {
  NodeKind kind = NodeKind::atom;
  uint32_t index = 0;
  Sym type = nullptr;
  std::vector<Sym> keys;
  std::vector<Expr> exprs;
  std::vector<TNode> children;
};

struct Node {
  uint32_t id = 0;
  const TNode* source = nullptr;
  std::vector<Value> values;
  std::vector<Node> children;
};

class Reader {
 public:
  Reader(const uint8_t* b, size_t n, Interner& in) : p_(b), end_(b + n) {
    const size_t count = varint();
    for (size_t i = 0; i < count; i++) {
      const size_t len = varint();
      if (len > size_t(end_ - p_)) fail();
      std::string_view s(reinterpret_cast<const char*>(p_), len);
      p_ += len;
      strings_.push_back(std::make_shared<const std::string>(s));
      syms_.push_back(in.get(s));
    }
  }
  uint8_t u8() {
    if (p_ == end_) fail();
    return *p_++;
  }
  uint64_t varint() {
    uint64_t r = 0;
    for (int shift = 0; shift < 64; shift += 7) {
      const uint8_t x = u8();
      r |= uint64_t(x & 127) << shift;
      if (x < 128) return r;
    }
    fail();
  }
  Sym sym() { return syms_.at(varint()); }

  Value value(uint8_t tag) {
    switch (tag) {
      case 0: return {};
      case 1: return false;
      case 2: return true;
      case 3: {
        const uint64_t z = varint();
        return z & 1 ? -int64_t((z + 1) / 2) : int64_t(z / 2);
      }
      case 4: return strings_.at(varint());
      case 5: {
        if (end_ - p_ < 8) fail();
        double d;
        std::memcpy(&d, p_, 8);
        p_ += 8;
        return d;
      }
      case 13: {
        auto l = std::make_shared<List>();
        for (size_t n = varint(); n > 0; n--) l->push_back(value(u8()));
        return l;
      }
      case 14: {
        auto m = std::make_shared<Map>();
        for (size_t n = varint(); n > 0; n--) {
          Sym k = sym();
          m->emplace_back(k, value(u8()));
        }
        return m;
      }
      default: fail();
    }
  }

  Expr expr() {
    Expr e;
    const uint8_t tag = u8();
    switch (tag) {
      case 6: e.kind = ExprKind::data; path(e); break;
      case 7: e.kind = ExprKind::scope; e.depth = uint32_t(varint()); path(e); break;
      case 8: e.kind = ExprKind::media; e.op = u8(); break;
      case 9: e.kind = ExprKind::bin; e.op = u8(); kids(e, 2); break;
      case 10: e.kind = ExprKind::cond; kids(e, 3); break;
      case 11: e.kind = ExprKind::concat; kids(e, varint()); break;
      case 12: e.kind = ExprKind::arg; e.name = sym(); break;
      default: e.lit = value(tag);
    }
    return e;
  }

  TNode node() {
    TNode n;
    const uint8_t tag = u8();
    switch (tag) {
      case 0:
        n.type = sym();
        props(n);
        for (size_t c = varint(); c > 0; c--) n.children.push_back(node());
        break;
      case 1:
        n.kind = NodeKind::use;
        n.index = uint32_t(varint());
        props(n);
        break;
      case 2:
        n.kind = NodeKind::when;
        n.exprs.push_back(expr());
        n.children.push_back(node());
        if (u8() == 1) n.children.push_back(node());
        break;
      case 3:
        n.kind = NodeKind::each;
        n.exprs.push_back(expr());
        n.children.push_back(node());
        break;
      default: fail();
    }
    return n;
  }

 private:
  [[noreturn]] static void fail() {
#if defined(__cpp_exceptions)
    throw std::runtime_error("malformed template");
#else
    std::abort();
#endif
  }
  void path(Expr& e) {
    for (size_t n = varint(); n > 0; n--) e.path.push_back(sym());
  }
  void kids(Expr& e, size_t n) {
    for (; n > 0; n--) e.kids.push_back(expr());
  }
  void props(TNode& t) {
    for (size_t n = varint(); n > 0; n--) {
      t.keys.push_back(sym());
      t.exprs.push_back(expr());
    }
  }
  const uint8_t* p_;
  const uint8_t* end_;
  std::vector<Str> strings_;
  std::vector<Sym> syms_;
};

class Commands {
 public:
  std::vector<uint8_t> b;
  uint32_t count = 0;
  Commands() { b.reserve(1 << 16); }
  void reset() { b.clear(), count = 0; }
  void u8(uint8_t v) { b.push_back(v); }
  void varint(uint64_t v) {
    for (; v > 127; v >>= 7) u8(uint8_t(v & 127) | 128);
    u8(uint8_t(v));
  }
  void str(const std::string& s) {
    varint(s.size());
    b.insert(b.end(), s.begin(), s.end());
  }
  void integer(int64_t i) {
    u8(3);
    varint(i >= 0 ? uint64_t(i) * 2 : uint64_t(-i) * 2 - 1);
  }
  void value(const Value& v) {
    if (auto i = std::get_if<int64_t>(&v)) return integer(*i);
    if (auto s = std::get_if<Str>(&v)) return u8(4), str(**s);
    if (auto x = std::get_if<bool>(&v)) return u8(*x ? 2 : 1);
    if (auto d = std::get_if<double>(&v)) {
      if (*d == std::trunc(*d)) return integer(int64_t(*d));
      u8(5);
      uint8_t raw[8];
      std::memcpy(raw, d, 8);
      b.insert(b.end(), raw, raw + 8);
      return;
    }
    u8(0);
  }
};

class Engine {
 public:
  Commands cmd;

  Engine(const uint8_t* t, size_t tn, const uint8_t* d, size_t dn) {
    Reader r(t, tn, in_);
    for (size_t n = r.varint(); n > 0; n--) {
      r.sym();
      templates_.push_back(r.node());
    }
    Reader dr(d, dn, in_);
    data_ = dr.value(dr.u8());
    items_ = in_.get("items");
    setMedia(390, 844, "phone", 3, false);
  }

  void setMedia(double w, double h, const char* type, double density, bool dark) {
    media_[0] = w, media_[1] = h, media_[3] = density, media_[4] = dark;
    media_[2] = std::make_shared<const std::string>(type);
  }

  void setItem(size_t i, const char* key, Value v) {
    const Value* items = find(data_, items_);
    Map& m = *std::get<std::shared_ptr<Map>>(std::get<std::shared_ptr<List>>(*items)->at(i));
    const Sym k = in_.get(key);
    for (auto& e : m)
      if (e.first == k) return void(e.second = std::move(v));
    m.emplace_back(k, std::move(v));
  }

  void reset() { mounted_ = false, nextId_ = 1; }

  size_t render() {
    cmd.reset();
    std::vector<Node> out;
    expand(templates_.at(0), {}, out);
    Node next = std::move(out.at(0));
    if (!mounted_) {
      create(next);
      insert(0, 0, next.id);
    } else {
      patch(root_, next);
    }
    root_ = std::move(next);
    mounted_ = true;
    return cmd.b.size();
  }

  uint32_t hash() const {
    uint32_t h = 0x811c9dc5;
    for (uint8_t x : cmd.b) h = (h ^ x) * 0x01000193u;
    return h;
  }

 private:
  static bool truthy(const Value& v) {
    if (auto b = std::get_if<bool>(&v)) return *b;
    if (auto i = std::get_if<int64_t>(&v)) return *i != 0;
    if (auto d = std::get_if<double>(&v)) return *d != 0;
    return v.index() != 0;
  }
  static const Value* find(const Value& v, Sym k) {
    auto m = std::get_if<std::shared_ptr<Map>>(&v);
    if (!m) return nullptr;
    for (auto& e : **m)
      if (e.first == k) return &e.second;
    return nullptr;
  }
  static Value lookup(const Value& root, const std::vector<Sym>& path) {
    const Value* v = &root;
    for (Sym s : path)
      if (!(v = find(*v, s))) return {};
    return *v;
  }
  static double num(const Value& v) {
    if (auto i = std::get_if<int64_t>(&v)) return double(*i);
    return std::get<double>(v);
  }
  static void append(std::string& s, const Value& v) {
    if (auto t = std::get_if<Str>(&v)) s += **t;
    else if (auto b = std::get_if<bool>(&v)) s += *b ? "true" : "false";
    else if (v.index() == 0) s += "null";
    else {
      const double d = num(v);
      char buf[32];
      const auto r = d == std::trunc(d) ? std::to_chars(buf, buf + 32, int64_t(d)) : std::to_chars(buf, buf + 32, d);
      s.append(buf, r.ptr);
    }
  }

  Value eval(const Expr& e, const Map& args) {
    switch (e.kind) {
      case ExprKind::lit: return e.lit;
      case ExprKind::data: return lookup(data_, e.path);
      case ExprKind::scope: return lookup(*scope_.at(scope_.size() - 1 - e.depth), e.path);
      case ExprKind::media: return media_[e.op];
      case ExprKind::bin: return binary(e, args);
      case ExprKind::cond: return eval(e.kids[truthy(eval(e.kids[0], args)) ? 1 : 2], args);
      case ExprKind::concat: {
        std::string s;
        for (auto& k : e.kids) append(s, eval(k, args));
        return std::make_shared<const std::string>(std::move(s));
      }
      case ExprKind::arg:
        for (auto& a : args)
          if (a.first == e.name) return a.second;
        return {};
    }
    return {};
  }

  Value binary(const Expr& e, const Map& args) {
    const Value l = eval(e.kids[0], args);
    if (e.op == 10) return truthy(l) && truthy(eval(e.kids[1], args));
    if (e.op == 11) return truthy(l) || truthy(eval(e.kids[1], args));
    const Value r = eval(e.kids[1], args);
    if (e.op == 8) return equal(l, r);
    if (e.op == 9) return !equal(l, r);
    const double a = num(l), b = num(r);
    switch (e.op) {
      case 0: return a + b;
      case 1: return a - b;
      case 2: return a * b;
      case 3: return a / b;
      case 4: return a < b;
      case 5: return a <= b;
      case 6: return a > b;
      default: return a >= b;
    }
  }

  void expand(const TNode& n, const Map& args, std::vector<Node>& out) {
    switch (n.kind) {
      case NodeKind::atom: {
        Node r;
        r.source = &n;
        r.values.reserve(n.exprs.size());
        for (auto& e : n.exprs) r.values.push_back(eval(e, args));
        r.children.reserve(n.children.size());
        for (auto& c : n.children) expand(c, args, r.children);
        out.push_back(std::move(r));
        break;
      }
      case NodeKind::use: {
        Map inner;
        inner.reserve(n.keys.size());
        for (size_t i = 0; i < n.keys.size(); i++) inner.emplace_back(n.keys[i], eval(n.exprs[i], args));
        expand(templates_.at(n.index), inner, out);
        break;
      }
      case NodeKind::when:
        if (truthy(eval(n.exprs[0], args))) expand(n.children[0], args, out);
        else if (n.children.size() > 1) expand(n.children[1], args, out);
        break;
      case NodeKind::each: {
        const Value list = eval(n.exprs[0], args);
        if (auto l = std::get_if<std::shared_ptr<List>>(&list))
          for (auto& item : **l) {
            scope_.push_back(&item);
            expand(n.children[0], args, out);
            scope_.pop_back();
          }
      }
    }
  }

  void create(Node& n) {
    n.id = nextId_++;
    cmd.u8(1), cmd.varint(n.id), cmd.str(*n.source->type), cmd.count++;
    for (size_t i = 0; i < n.values.size(); i++) set(n.id, n.source->keys[i], n.values[i]);
    for (size_t i = 0; i < n.children.size(); i++) {
      create(n.children[i]);
      insert(n.id, i, n.children[i].id);
    }
  }
  void set(uint32_t id, Sym key, const Value& v) {
    cmd.u8(2), cmd.varint(id), cmd.str(*key), cmd.value(v), cmd.count++;
  }
  void insert(uint32_t parent, size_t index, uint32_t id) {
    cmd.u8(3), cmd.varint(parent), cmd.varint(index), cmd.varint(id), cmd.count++;
  }
  void remove(uint32_t parent, size_t index) { cmd.u8(4), cmd.varint(parent), cmd.varint(index), cmd.count++; }

  void patch(const Node& prev, Node& next) {
    next.id = prev.id;
    const bool same = prev.source == next.source;
    for (size_t i = 0; i < next.values.size(); i++)
      if (!same || !equal(prev.values[i], next.values[i])) set(next.id, next.source->keys[i], next.values[i]);
    const auto& a = prev.children;
    auto& b = next.children;
    const size_t common = std::min(a.size(), b.size());
    for (size_t i = 0; i < common; i++) {
      if (a[i].source->type == b[i].source->type) {
        patch(a[i], b[i]);
      } else {
        remove(next.id, i);
        create(b[i]);
        insert(next.id, i, b[i].id);
      }
    }
    for (size_t i = a.size(); i > common; i--) remove(next.id, i - 1);
    for (size_t i = common; i < b.size(); i++) {
      create(b[i]);
      insert(next.id, i, b[i].id);
    }
  }

  Interner in_;
  std::vector<TNode> templates_;
  Value data_;
  Sym items_;
  Value media_[5];
  std::vector<const Value*> scope_;
  Node root_;
  bool mounted_ = false;
  uint32_t nextId_ = 1;
};

}  // namespace craft
