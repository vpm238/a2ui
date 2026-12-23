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

// Craft bench engine, Dart port of ../js/engine.mjs.
import 'dart:convert';
import 'dart:typed_data';

sealed class Expr {}

final class Lit extends Expr {
  Lit(this.v);
  final Object? v;
}

final class DataPath extends Expr {
  DataPath(this.path);
  final List<String> path;
}

final class ScopePath extends Expr {
  ScopePath(this.depth, this.path);
  final int depth;
  final List<String> path;
}

final class Media extends Expr {
  Media(this.f);
  final int f;
}

final class Bin extends Expr {
  Bin(this.op, this.l, this.r);
  final int op;
  final Expr l, r;
}

final class Cond extends Expr {
  Cond(this.c, this.a, this.b);
  final Expr c, a, b;
}

final class Concat extends Expr {
  Concat(this.parts);
  final List<Expr> parts;
}

final class Arg extends Expr {
  Arg(this.name);
  final String name;
}

sealed class TNode {}

final class Atom extends TNode {
  Atom(this.type, this.keys, this.exprs, this.children);
  final String type;
  final List<String> keys;
  final List<Expr> exprs;
  final List<TNode> children;
}

final class Use extends TNode {
  Use(this.index, this.keys, this.exprs);
  final int index;
  final List<String> keys;
  final List<Expr> exprs;
}

final class When extends TNode {
  When(this.c, this.a, this.b);
  final Expr c;
  final TNode a;
  final TNode? b;
}

final class Each extends TNode {
  Each(this.list, this.body);
  final Expr list;
  final TNode body;
}

final class Node {
  Node(this.type, this.keys, this.values, this.children);
  int id = 0;
  final String type;
  final List<String> keys;
  final List<Object?> values;
  final List<Node> children;
}

final class Reader {
  Reader(this.b) {
    strings = List.generate(varint(), (_) {
      final n = varint();
      final s = utf8.decode(Uint8List.sublistView(b, p, p + n));
      p += n;
      return s;
    }, growable: false);
  }
  final Uint8List b;
  int p = 0;
  late final List<String> strings;

  int u8() => b[p++];

  int varint() {
    var r = 0, shift = 0;
    for (;;) {
      final x = b[p++];
      r |= (x & 127) << shift;
      if (x < 128) return r;
      shift += 7;
    }
  }

  String str() => strings[varint()];

  Object? value(int tag) {
    switch (tag) {
      case 0:
        return null;
      case 1:
        return false;
      case 2:
        return true;
      case 3:
        final z = varint();
        return z.isEven ? z ~/ 2 : -((z + 1) ~/ 2);
      case 4:
        return str();
      case 5:
        final v = ByteData.sublistView(
          b,
          p,
          p + 8,
        ).getFloat64(0, Endian.little);
        p += 8;
        return v;
      case 13:
        return List<Object?>.generate(
          varint(),
          (_) => value(u8()),
          growable: false,
        );
      case 14:
        final n = varint();
        final m = <String, Object?>{};
        for (var i = 0; i < n; i++) {
          final k = str();
          m[k] = value(u8());
        }
        return m;
      default:
        throw FormatException('bad value tag $tag');
    }
  }

  List<String> path() => List.generate(varint(), (_) => str(), growable: false);

  Expr expr() {
    final tag = u8();
    switch (tag) {
      case 6:
        return DataPath(path());
      case 7:
        final depth = varint();
        return ScopePath(depth, path());
      case 8:
        return Media(u8());
      case 9:
        final op = u8();
        final l = expr();
        return Bin(op, l, expr());
      case 10:
        final c = expr();
        final a = expr();
        return Cond(c, a, expr());
      case 11:
        return Concat(List.generate(varint(), (_) => expr(), growable: false));
      case 12:
        return Arg(str());
      default:
        return Lit(value(tag));
    }
  }

  (List<String>, List<Expr>) props() {
    final n = varint();
    final keys = List.filled(n, '');
    final exprs = List<Expr>.generate(n, (i) {
      keys[i] = str();
      return expr();
    }, growable: false);
    return (keys, exprs);
  }

  TNode node() {
    final tag = u8();
    switch (tag) {
      case 0:
        final type = str();
        final (keys, exprs) = props();
        return Atom(
          type,
          keys,
          exprs,
          List.generate(varint(), (_) => node(), growable: false),
        );
      case 1:
        final index = varint();
        final (keys, exprs) = props();
        return Use(index, keys, exprs);
      case 2:
        final c = expr();
        final a = node();
        return When(c, a, u8() == 1 ? node() : null);
      case 3:
        final list = expr();
        return Each(list, node());
      default:
        throw FormatException('bad node tag $tag');
    }
  }
}

final class Commands {
  Uint8List b = Uint8List(1 << 16);
  int n = 0;
  int count = 0;
  final ByteData _f64 = ByteData(8);

  void reset() {
    n = 0;
    count = 0;
  }

  void room(int k) {
    if (n + k > b.length) {
      final g = Uint8List(b.length * 2 > n + k ? b.length * 2 : n + k);
      g.setRange(0, n, b);
      b = g;
    }
  }

  void u8(int v) {
    room(1);
    b[n++] = v;
  }

  void varint(int v) {
    room(10);
    while (v > 127) {
      b[n++] = (v & 127) | 128;
      v >>= 7;
    }
    b[n++] = v;
  }

  void str(String s) {
    final len = s.length;
    varint(len);
    room(len);
    for (var i = 0; i < len; i++) {
      b[n++] = s.codeUnitAt(i);
    }
  }

  void value(Object? v) {
    switch (v) {
      case null:
        u8(0);
      case bool():
        u8(v ? 2 : 1);
      case String():
        u8(4);
        str(v);
      case num() when v == v.truncateToDouble():
        final i = v.toInt();
        u8(3);
        varint(i >= 0 ? i * 2 : -i * 2 - 1);
      case num():
        u8(5);
        _f64.setFloat64(0, v.toDouble(), Endian.little);
        for (var i = 0; i < 8; i++) {
          u8(_f64.getUint8(i));
        }
      default:
        throw ArgumentError.value(v);
    }
  }
}

bool _truthy(Object? v) => v != null && v != false && v != 0;

Object? _lookup(Object? root, List<String> path) {
  var v = root;
  for (var i = 0; i < path.length; i++) {
    if (v is! Map<String, Object?>) return null;
    v = v[path[i]];
  }
  return v;
}

const _noArgs = <String, Object?>{};

final class CraftEngine {
  CraftEngine(Uint8List templateBytes, Uint8List dataBytes) {
    final r = Reader(templateBytes);
    templates = List.generate(r.varint(), (_) {
      r.str();
      return r.node();
    }, growable: false);
    final d = Reader(dataBytes);
    data = d.value(d.u8()) as Map<String, Object?>;
  }

  late final List<TNode> templates;
  late final Map<String, Object?> data;
  List<Object?> media = [390, 844, 'phone', 3, false];
  final Commands cmd = Commands();
  Node? root;
  int nextId = 1;
  final List<Object?> scope = [];

  void setMedia(num width, num height, String type, num density, bool dark) {
    media = [width, height, type, density, dark];
  }

  void setItem(int i, String key, Object? value) {
    ((data['items'] as List<Object?>)[i] as Map<String, Object?>)[key] = value;
  }

  void reset() {
    root = null;
    nextId = 1;
  }

  int render() {
    cmd.reset();
    final out = <Node>[];
    expand(templates[0], _noArgs, out);
    final next = out[0];
    final prev = root;
    if (prev == null) {
      create(next);
      insert(0, 0, next.id);
    } else {
      patch(prev, next);
    }
    root = next;
    return cmd.n;
  }

  Object? eval(Expr e, Map<String, Object?> args) {
    switch (e) {
      case Lit():
        return e.v;
      case DataPath():
        return _lookup(data, e.path);
      case ScopePath():
        return _lookup(scope[scope.length - 1 - e.depth], e.path);
      case Media():
        return media[e.f];
      case Bin():
        return binary(e, args);
      case Cond():
        return _truthy(eval(e.c, args)) ? eval(e.a, args) : eval(e.b, args);
      case Concat():
        final s = StringBuffer();
        for (final p in e.parts) {
          s.write(eval(p, args));
        }
        return s.toString();
      case Arg():
        return args[e.name];
    }
  }

  Object? binary(Bin e, Map<String, Object?> args) {
    final l = eval(e.l, args);
    if (e.op == 10) return _truthy(l) && _truthy(eval(e.r, args));
    if (e.op == 11) return _truthy(l) || _truthy(eval(e.r, args));
    final r = eval(e.r, args);
    switch (e.op) {
      case 8:
        return l == r;
      case 9:
        return l != r;
    }
    final a = l as num, b = r as num;
    switch (e.op) {
      case 0:
        return a + b;
      case 1:
        return a - b;
      case 2:
        return a * b;
      case 3:
        return a / b;
      case 4:
        return a < b;
      case 5:
        return a <= b;
      case 6:
        return a > b;
      default:
        return a >= b;
    }
  }

  void expand(TNode n, Map<String, Object?> args, List<Node> out) {
    switch (n) {
      case Atom():
        final exprs = n.exprs;
        final values = List<Object?>.filled(exprs.length, null);
        for (var i = 0; i < exprs.length; i++) {
          values[i] = eval(exprs[i], args);
        }
        final children = <Node>[];
        for (final c in n.children) {
          expand(c, args, children);
        }
        out.add(Node(n.type, n.keys, values, children));
      case Use():
        final inner = <String, Object?>{};
        for (var i = 0; i < n.keys.length; i++) {
          inner[n.keys[i]] = eval(n.exprs[i], args);
        }
        expand(templates[n.index], inner, out);
      case When():
        if (_truthy(eval(n.c, args))) {
          expand(n.a, args, out);
        } else if (n.b case final b?) {
          expand(b, args, out);
        }
      case Each():
        final list = eval(n.list, args);
        if (list is List<Object?>) {
          for (final item in list) {
            scope.add(item);
            expand(n.body, args, out);
            scope.removeLast();
          }
        }
    }
  }

  void create(Node n) {
    n.id = nextId++;
    cmd.u8(1);
    cmd.varint(n.id);
    cmd.str(n.type);
    cmd.count++;
    for (var i = 0; i < n.keys.length; i++) {
      set(n.id, n.keys[i], n.values[i]);
    }
    for (var i = 0; i < n.children.length; i++) {
      create(n.children[i]);
      insert(n.id, i, n.children[i].id);
    }
  }

  void set(int id, String key, Object? value) {
    cmd.u8(2);
    cmd.varint(id);
    cmd.str(key);
    cmd.value(value);
    cmd.count++;
  }

  void insert(int parent, int index, int id) {
    cmd.u8(3);
    cmd.varint(parent);
    cmd.varint(index);
    cmd.varint(id);
    cmd.count++;
  }

  void remove(int parent, int index) {
    cmd.u8(4);
    cmd.varint(parent);
    cmd.varint(index);
    cmd.count++;
  }

  void patch(Node prev, Node next) {
    next.id = prev.id;
    final same = identical(prev.keys, next.keys);
    for (var i = 0; i < next.values.length; i++) {
      if (!same || prev.values[i] != next.values[i]) {
        set(next.id, next.keys[i], next.values[i]);
      }
    }
    final a = prev.children, b = next.children;
    final common = a.length < b.length ? a.length : b.length;
    for (var i = 0; i < common; i++) {
      if (a[i].type == b[i].type) {
        patch(a[i], b[i]);
      } else {
        remove(next.id, i);
        create(b[i]);
        insert(next.id, i, b[i].id);
      }
    }
    for (var i = a.length - 1; i >= common; i--) {
      remove(next.id, i);
    }
    for (var i = common; i < b.length; i++) {
      create(b[i]);
      insert(next.id, i, b[i].id);
    }
  }

  int hash() {
    var h = 0x811c9dc5;
    for (var i = 0; i < cmd.n; i++) {
      h ^= cmd.b[i];
      // Split multiply, so the result is also exact when compiled to JavaScript.
      h =
          ((h & 0xffff) * 0x01000193 +
              ((((h >> 16) * 0x01000193) & 0xffff) << 16)) &
          0xffffffff;
    }
    return h;
  }
}
