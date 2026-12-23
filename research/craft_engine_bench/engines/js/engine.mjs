/**
 * Copyright 2024 Google LLC
 *
 * Licensed under the Apache License, Version 2.0 (the "License");
 * you may not use this file except in compliance with the License.
 * You may obtain a copy of the License at
 *
 *     http://www.apache.org/licenses/LICENSE-2.0
 *
 * Unless required by applicable law or agreed to in writing, software
 * distributed under the License is distributed on an "AS IS" BASIS,
 * WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
 * See the License for the specific language governing permissions and
 * limitations under the License.
 */

/**
 * Craft bench engine, JavaScript. Every port in this directory implements the
 * same algorithm and must emit byte-identical command buffers.
 */
const textDecoder = typeof TextDecoder === 'undefined' ? null : new TextDecoder();

class Reader {
  constructor(bytes) {
    this.b = bytes;
    this.p = 0;
    const n = this.varint();
    this.strings = new Array(n);
    for (let i = 0; i < n; i++) this.strings[i] = this.utf8(this.varint());
  }
  varint() {
    let r = 0;
    let m = 1;
    for (;;) {
      const x = this.b[this.p++];
      r += (x & 127) * m;
      if (x < 128) return r;
      m *= 128;
    }
  }
  utf8(n) {
    const start = this.p;
    this.p += n;
    if (textDecoder) return textDecoder.decode(this.b.subarray(start, this.p));
    let s = '';
    for (let i = start; i < this.p; i++) s += String.fromCharCode(this.b[i]);
    return s;
  }
  str() {
    return this.strings[this.varint()];
  }
  value(tag) {
    switch (tag) {
      case 0:
        return null;
      case 1:
        return false;
      case 2:
        return true;
      case 3: {
        const z = this.varint();
        return z % 2 === 0 ? z / 2 : -(z + 1) / 2;
      }
      case 4:
        return this.str();
      case 5: {
        const v = new DataView(this.b.buffer, this.b.byteOffset + this.p, 8).getFloat64(0, true);
        this.p += 8;
        return v;
      }
      case 13: {
        const n = this.varint();
        const a = new Array(n);
        for (let i = 0; i < n; i++) a[i] = this.value(this.b[this.p++]);
        return a;
      }
      case 14: {
        const n = this.varint();
        const m = new Map();
        for (let i = 0; i < n; i++) {
          const k = this.str();
          m.set(k, this.value(this.b[this.p++]));
        }
        return m;
      }
      default:
        throw new Error('bad value tag ' + tag);
    }
  }
  path() {
    const n = this.varint();
    const segs = new Array(n);
    for (let i = 0; i < n; i++) segs[i] = this.str();
    return segs;
  }
  expr() {
    const tag = this.b[this.p++];
    switch (tag) {
      case 6:
        return {k: 6, path: this.path()};
      case 7:
        return {k: 7, depth: this.varint(), path: this.path()};
      case 8:
        return {k: 8, f: this.b[this.p++]};
      case 9: {
        const op = this.b[this.p++];
        const l = this.expr();
        return {k: 9, op, l, r: this.expr()};
      }
      case 10: {
        const c = this.expr();
        const a = this.expr();
        return {k: 10, c, a, b: this.expr()};
      }
      case 11: {
        const n = this.varint();
        const parts = new Array(n);
        for (let i = 0; i < n; i++) parts[i] = this.expr();
        return {k: 11, parts};
      }
      case 12:
        return {k: 12, name: this.str()};
      default:
        return {k: 0, v: this.value(tag)};
    }
  }
  props() {
    const n = this.varint();
    const keys = new Array(n);
    const exprs = new Array(n);
    for (let i = 0; i < n; i++) {
      keys[i] = this.str();
      exprs[i] = this.expr();
    }
    return {keys, exprs};
  }
  node() {
    const tag = this.b[this.p++];
    switch (tag) {
      case 0: {
        const type = this.str();
        const {keys, exprs} = this.props();
        const n = this.varint();
        const children = new Array(n);
        for (let i = 0; i < n; i++) children[i] = this.node();
        return {t: 0, type, keys, exprs, children};
      }
      case 1: {
        const index = this.varint();
        const {keys, exprs} = this.props();
        return {t: 1, index, keys, exprs};
      }
      case 2: {
        const c = this.expr();
        const a = this.node();
        return {t: 2, c, a, b: this.b[this.p++] === 1 ? this.node() : null};
      }
      case 3: {
        const list = this.expr();
        return {t: 3, list, body: this.node()};
      }
      default:
        throw new Error('bad node tag ' + tag);
    }
  }
}

class Commands {
  constructor() {
    this.b = new Uint8Array(1 << 16);
    this.n = 0;
    this.count = 0;
    this.f64 = new DataView(new ArrayBuffer(8));
  }
  reset() {
    this.n = 0;
    this.count = 0;
  }
  room(k) {
    if (this.n + k > this.b.length) {
      const g = new Uint8Array(Math.max(this.b.length * 2, this.n + k));
      g.set(this.b);
      this.b = g;
    }
  }
  u8(v) {
    this.room(1);
    this.b[this.n++] = v;
  }
  varint(v) {
    this.room(10);
    while (v > 127) {
      this.b[this.n++] = (v % 128) | 128;
      v = Math.floor(v / 128);
    }
    this.b[this.n++] = v;
  }
  str(s) {
    const len = s.length;
    this.varint(len);
    this.room(len);
    const b = this.b;
    let n = this.n;
    for (let i = 0; i < len; i++) b[n++] = s.charCodeAt(i);
    this.n = n;
  }
  value(v) {
    if (v === null) this.u8(0);
    else if (v === false) this.u8(1);
    else if (v === true) this.u8(2);
    else if (typeof v === 'string') {
      this.u8(4);
      this.str(v);
    } else if (Number.isInteger(v)) {
      this.u8(3);
      this.varint(v >= 0 ? v * 2 : -v * 2 - 1);
    } else {
      this.u8(5);
      this.f64.setFloat64(0, v, true);
      for (let i = 0; i < 8; i++) this.u8(this.f64.getUint8(i));
    }
  }
}

const EMPTY_ARGS = new Map();

function truthy(v) {
  return v !== null && v !== false && v !== 0;
}

function lookup(root, path) {
  let v = root;
  for (let i = 0; i < path.length; i++) {
    if (!(v instanceof Map)) return null;
    v = v.get(path[i]);
    if (v === undefined) return null;
  }
  return v;
}

export class CraftEngine {
  constructor(templateBytes, dataBytes) {
    const r = new Reader(templateBytes);
    const n = r.varint();
    this.templates = new Array(n);
    for (let i = 0; i < n; i++) {
      r.str();
      this.templates[i] = r.node();
    }
    const d = new Reader(dataBytes);
    this.data = d.value(d.b[d.p++]);
    this.media = [390, 844, 'phone', 3, false];
    this.cmd = new Commands();
    this.root = null;
    this.nextId = 1;
    this.scope = [];
  }

  setMedia(width, height, type, density, dark) {
    this.media = [width, height, type, density, dark];
  }

  setItem(i, key, value) {
    this.data.get('items')[i].set(key, value);
  }

  reset() {
    this.root = null;
    this.nextId = 1;
  }

  /** Expands the templates, diffs against the previous tree and returns the command byte count. */
  render() {
    this.cmd.reset();
    const out = [];
    this.expand(this.templates[0], EMPTY_ARGS, out);
    const next = out[0];
    if (this.root === null) {
      this.create(next);
      this.insert(0, 0, next.id);
    } else {
      this.patch(this.root, next);
    }
    this.root = next;
    return this.cmd.n;
  }

  eval(e, args) {
    switch (e.k) {
      case 0:
        return e.v;
      case 6:
        return lookup(this.data, e.path);
      case 7:
        return lookup(this.scope[this.scope.length - 1 - e.depth], e.path);
      case 8:
        return this.media[e.f];
      case 9:
        return this.binary(e, args);
      case 10:
        return truthy(this.eval(e.c, args)) ? this.eval(e.a, args) : this.eval(e.b, args);
      case 11: {
        let s = '';
        for (const p of e.parts) s += this.eval(p, args);
        return s;
      }
      default: {
        const v = args.get(e.name);
        return v === undefined ? null : v;
      }
    }
  }

  binary(e, args) {
    const l = this.eval(e.l, args);
    if (e.op === 10) return truthy(l) && truthy(this.eval(e.r, args));
    if (e.op === 11) return truthy(l) || truthy(this.eval(e.r, args));
    const r = this.eval(e.r, args);
    switch (e.op) {
      case 0:
        return l + r;
      case 1:
        return l - r;
      case 2:
        return l * r;
      case 3:
        return l / r;
      case 4:
        return l < r;
      case 5:
        return l <= r;
      case 6:
        return l > r;
      case 7:
        return l >= r;
      case 8:
        return l === r;
      default:
        return l !== r;
    }
  }

  expand(n, args, out) {
    switch (n.t) {
      case 0: {
        const count = n.exprs.length;
        const values = new Array(count);
        for (let i = 0; i < count; i++) values[i] = this.eval(n.exprs[i], args);
        const children = [];
        for (const c of n.children) this.expand(c, args, children);
        out.push({id: 0, type: n.type, keys: n.keys, values, children});
        break;
      }
      case 1: {
        const inner = new Map();
        for (let i = 0; i < n.keys.length; i++) inner.set(n.keys[i], this.eval(n.exprs[i], args));
        this.expand(this.templates[n.index], inner, out);
        break;
      }
      case 2:
        if (truthy(this.eval(n.c, args))) this.expand(n.a, args, out);
        else if (n.b !== null) this.expand(n.b, args, out);
        break;
      default: {
        const list = this.eval(n.list, args);
        if (Array.isArray(list)) {
          for (const item of list) {
            this.scope.push(item);
            this.expand(n.body, args, out);
            this.scope.pop();
          }
        }
      }
    }
  }

  create(n) {
    const cmd = this.cmd;
    n.id = this.nextId++;
    cmd.u8(1);
    cmd.varint(n.id);
    cmd.str(n.type);
    cmd.count++;
    for (let i = 0; i < n.keys.length; i++) this.set(n.id, n.keys[i], n.values[i]);
    for (let i = 0; i < n.children.length; i++) {
      this.create(n.children[i]);
      this.insert(n.id, i, n.children[i].id);
    }
  }

  set(id, key, value) {
    const cmd = this.cmd;
    cmd.u8(2);
    cmd.varint(id);
    cmd.str(key);
    cmd.value(value);
    cmd.count++;
  }

  insert(parent, index, id) {
    const cmd = this.cmd;
    cmd.u8(3);
    cmd.varint(parent);
    cmd.varint(index);
    cmd.varint(id);
    cmd.count++;
  }

  remove(parent, index) {
    const cmd = this.cmd;
    cmd.u8(4);
    cmd.varint(parent);
    cmd.varint(index);
    cmd.count++;
  }

  patch(prev, next) {
    next.id = prev.id;
    // Nodes from the same template node share one key list, so identity is enough.
    if (prev.keys === next.keys) {
      for (let i = 0; i < next.values.length; i++) {
        if (prev.values[i] !== next.values[i]) this.set(next.id, next.keys[i], next.values[i]);
      }
    } else {
      for (let i = 0; i < next.values.length; i++) this.set(next.id, next.keys[i], next.values[i]);
    }
    const a = prev.children;
    const b = next.children;
    const common = Math.min(a.length, b.length);
    for (let i = 0; i < common; i++) {
      if (a[i].type === b[i].type) {
        this.patch(a[i], b[i]);
      } else {
        this.remove(next.id, i);
        this.create(b[i]);
        this.insert(next.id, i, b[i].id);
      }
    }
    for (let i = a.length - 1; i >= common; i--) this.remove(next.id, i);
    for (let i = common; i < b.length; i++) {
      this.create(b[i]);
      this.insert(next.id, i, b[i].id);
    }
  }

  /** FNV-1a over the command buffer, used to prove that the ports agree. */
  hash() {
    let h = 0x811c9dc5;
    for (let i = 0; i < this.cmd.n; i++) h = Math.imul(h ^ this.cmd.b[i], 0x01000193);
    return h >>> 0;
  }
}
