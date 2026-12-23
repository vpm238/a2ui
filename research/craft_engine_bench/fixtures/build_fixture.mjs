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
 * Encodes the benchmark template and its data into the Craft bench wire format.
 * The format is documented in ../README.md.
 */
import {writeFileSync} from 'node:fs';

const OP = {
  add: 0,
  sub: 1,
  mul: 2,
  div: 3,
  lt: 4,
  le: 5,
  gt: 6,
  ge: 7,
  eq: 8,
  ne: 9,
  and: 10,
  or: 11,
};
const MEDIA = {width: 0, height: 1, type: 2, density: 3, dark: 4};

class Writer {
  bytes = [];
  strings = new Map();
  u8(v) {
    this.bytes.push(v & 255);
  }
  varint(v) {
    while (v > 127) {
      this.u8((v & 127) | 128);
      v = Math.floor(v / 128);
    }
    this.u8(v);
  }
  str(s) {
    if (!this.strings.has(s)) this.strings.set(s, this.strings.size);
    this.varint(this.strings.get(s));
  }
  finish() {
    const body = this.bytes;
    this.bytes = [];
    this.varint(this.strings.size);
    for (const s of this.strings.keys()) {
      const b = Buffer.from(s, 'utf8');
      this.varint(b.length);
      for (const x of b) this.u8(x);
    }
    return Buffer.from([...this.bytes, ...body]);
  }
}

function value(w, v) {
  if (v === null) w.u8(0);
  else if (v === false) w.u8(1);
  else if (v === true) w.u8(2);
  else if (Number.isInteger(v)) {
    w.u8(3);
    w.varint(v >= 0 ? v * 2 : -v * 2 - 1);
  } else if (typeof v === 'number') {
    w.u8(5);
    const b = Buffer.alloc(8);
    b.writeDoubleLE(v);
    for (const x of b) w.u8(x);
  } else if (typeof v === 'string') {
    w.u8(4);
    w.str(v);
  } else if (Array.isArray(v)) {
    w.u8(13);
    w.varint(v.length);
    v.forEach(x => value(w, x));
  } else {
    w.u8(14);
    const entries = Object.entries(v);
    w.varint(entries.length);
    for (const [k, x] of entries) {
      w.str(k);
      value(w, x);
    }
  }
}

function expr(w, e) {
  if (e === null || typeof e !== 'object') return value(w, e);
  if (e.data) {
    w.u8(6);
    w.varint(e.data.length);
    e.data.forEach(s => w.str(s));
  } else if (e.item) {
    w.u8(7);
    w.varint(0);
    w.varint(e.item.length);
    e.item.forEach(s => w.str(s));
  } else if (e.media) {
    w.u8(8);
    w.u8(MEDIA[e.media]);
  } else if (e.op) {
    w.u8(9);
    w.u8(OP[e.op]);
    expr(w, e.l);
    expr(w, e.r);
  } else if (e.if) {
    w.u8(10);
    expr(w, e.if);
    expr(w, e.then);
    expr(w, e.else);
  } else if (e.concat) {
    w.u8(11);
    w.varint(e.concat.length);
    e.concat.forEach(x => expr(w, x));
  } else if (e.arg) {
    w.u8(12);
    w.str(e.arg);
  } else throw new Error(`Unknown expression ${JSON.stringify(e)}`);
}

function props(w, p) {
  const entries = Object.entries(p);
  w.varint(entries.length);
  for (const [k, e] of entries) {
    w.str(k);
    expr(w, e);
  }
}

function node(w, n, index) {
  if (n.atom) {
    w.u8(0);
    w.str(n.atom);
    props(w, n.props ?? {});
    w.varint((n.children ?? []).length);
    (n.children ?? []).forEach(c => node(w, c, index));
  } else if (n.use) {
    w.u8(1);
    w.varint(index.get(n.use));
    props(w, n.args ?? {});
  } else if (n.when) {
    w.u8(2);
    expr(w, n.when);
    node(w, n.then, index);
    w.u8(n.else ? 1 : 0);
    if (n.else) node(w, n.else, index);
  } else if (n.each) {
    w.u8(3);
    expr(w, n.each);
    node(w, n.body, index);
  } else throw new Error(`Unknown node ${JSON.stringify(n)}`);
}

const media = m => ({media: m});
const item = (...p) => ({item: p});
const arg = a => ({arg: a});
const op = (o, l, r) => ({op: o, l, r});
const wide = op('ge', media('width'), 600);
const atom = (type, p, ...children) => ({atom: type, props: p, children});

const templates = {
  Root: atom(
    'Scaffold',
    {background: {if: media('dark'), then: '#101014', else: '#FFFFFF'}},
    atom('AppBar', {title: {concat: ['Hello, ', {data: ['user', 'name']}]}, elevation: 2}),
    {
      when: op('eq', media('type'), 'watch'),
      then: {use: 'Feed', args: {gap: 4}},
      else: {
        when: wide,
        then: atom('Row', {gap: 24}, {use: 'NavRail'}, {use: 'Feed', args: {gap: 16}}),
        else: atom('Column', {gap: 8}, {use: 'Feed', args: {gap: 8}}, {use: 'NavBar'}),
      },
    },
  ),
  NavRail: atom(
    'NavigationRail',
    {width: 72},
    {each: {data: ['tabs']}, body: {use: 'Tab', args: {vertical: true}}},
  ),
  NavBar: atom(
    'NavigationBar',
    {height: 56},
    {each: {data: ['tabs']}, body: {use: 'Tab', args: {vertical: false}}},
  ),
  Tab: atom('TabItem', {
    label: item('label'),
    vertical: arg('vertical'),
    selected: op('eq', item('id'), {data: ['activeTab']}),
  }),
  Feed: atom(
    'LazyList',
    {gap: arg('gap'), columns: {if: wide, then: 2, else: 1}},
    {
      each: {data: ['items']},
      body: {use: 'Card', args: {pad: op('mul', arg('gap'), 2)}},
    },
  ),
  Card: atom(
    'Card',
    {
      padding: arg('pad'),
      radius: op('add', 8, op('div', arg('pad'), 4)),
      elevated: item('featured'),
    },
    atom(
      'Row',
      {gap: 8, align: 'center'},
      atom('Avatar', {url: item('author', 'avatar'), size: {if: wide, then: 48, else: 32}}),
      atom(
        'Column',
        {gap: 2},
        atom('Text', {text: item('author', 'name'), style: 'titleSmall', maxLines: 1}),
        atom('Text', {
          text: {concat: ['@', item('author', 'handle'), ' - ', item('age'), 'h']},
          style: 'labelSmall',
        }),
      ),
      {
        when: item('featured'),
        then: atom('Badge', {
          label: 'Featured',
          color: {if: media('dark'), then: '#8AB4F8', else: '#1A73E8'},
        }),
      },
    ),
    atom('Text', {text: item('body'), style: 'bodyMedium', maxLines: {if: wide, then: 6, else: 3}}),
    {
      when: op('and', op('ne', item('image'), null), op('ne', media('type'), 'watch')),
      then: atom('Image', {
        url: item('image'),
        ratio: 1.78,
        width: op('sub', media('width'), op('mul', arg('pad'), 2)),
      }),
    },
    atom(
      'Row',
      {gap: 12, align: 'spaceBetween'},
      {
        use: 'Action',
        args: {
          icon: {if: item('liked'), then: 'heart_filled', else: 'heart'},
          count: item('likes'),
        },
      },
      {use: 'Action', args: {icon: 'comment', count: item('comments')}},
      {use: 'Action', args: {icon: 'share', count: item('shares')}},
    ),
  ),
  Action: atom(
    'Button',
    {event: 'tap', enabled: op('ge', arg('count'), 0)},
    atom('Icon', {name: arg('icon'), size: 20}),
    atom('Text', {text: {concat: [arg('count'), '']}, style: 'labelMedium'}),
  ),
};

const names = Object.keys(templates);
const index = new Map(names.map((n, i) => [n, i]));
const tw = new Writer();
tw.varint(names.length);
for (const n of names) {
  tw.str(n);
  node(tw, templates[n], index);
}
const templateBytes = tw.finish();

const dataset = count => ({
  user: {name: 'Ada'},
  activeTab: 1,
  tabs: ['Home', 'Search', 'Alerts', 'Profile'].map((label, id) => ({id, label})),
  items: Array.from({length: count}, (_, i) => ({
    author: {
      name: `Author ${i % 17}`,
      handle: `author_${i % 17}`,
      avatar: `https://img.example/a/${i % 17}.png`,
    },
    age: (i * 7) % 48,
    featured: i % 5 === 0,
    body: `Post number ${i}. The quick brown fox jumps over the lazy dog while the engine expands templates.`,
    image: i % 3 === 0 ? null : `https://img.example/p/${i}.jpg`,
    liked: i % 2 === 0,
    likes: i * 13,
    comments: i * 3,
    shares: i,
  })),
});

const out = new URL('.', import.meta.url);
writeFileSync(new URL('template.bin', out), templateBytes);
for (const [name, count] of [
  ['small', 10],
  ['large', 100],
]) {
  const w = new Writer();
  value(w, dataset(count));
  writeFileSync(new URL(`data_${name}.bin`, out), w.finish());
}
