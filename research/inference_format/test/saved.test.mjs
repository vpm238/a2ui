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

import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {test} from 'node:test';

import {compilePlain, NeedsCode} from '../compile_plain.mjs';
import {CATALOG, openScreen} from '../host.mjs';
import {dataInside, savedScreens} from '../saved_screens.mjs';

const read = name => readFileSync(new URL(`../examples/no_logic/${name}.page`, import.meta.url), 'utf8'); // prettier-ignore
const plain = (page, properties) => compilePlain(page, {surfaceId: 's', catalogId: CATALOG.catalogId, properties}); // prettier-ignore
const FLIGHT = {number: 'NA 214', from: 'Newark', to: 'Lisbon', leaves: '23:15', lands: '11:20', gate: 'C71', late: 25}; // prettier-ignore
const ana = {person: 'ana', session: 1};
const asks = (saved, who) => saved.choices(who).map(c => c.ask);

async function open(what, options) {
  const events = [];
  const screen = openScreen(what, {onEvent: (...e) => events.push(e), ...options});
  await screen.settled();
  const items = () => screen.surface.shown();
  const texts = () => items().map(i => [i.props.title, i.props.text, i.props.leadingText].filter(Boolean).join(' ')).filter(Boolean); // prettier-ignore
  return Object.assign(screen, {events, items, texts});
}

test('a page without logic of its own gives the same screen as plain A2UI and as code', async () => {
  const page = read('hotel');
  const [a, b] = [await open({messages: plain(page)}), await open({page})];
  for (const screen of [a, b]) {
    assert.ok(screen.texts().includes('$240.00'), screen.texts().join('|'));
    screen.items().filter(i => i.type === 'Slider')[1].change(4); // prettier-ignore
    await screen.settled();
    assert.ok(screen.texts().includes('$180.00'));
    screen.items().find(i => i.type === 'Button').tap(); // prettier-ignore
    await screen.settled();
    assert.deepEqual(screen.events, [['book', {nights: 4, people: 4}]]);
  }
  assert.deepEqual(a.texts(), b.texts());
});

test('logic that the catalog cannot do is refused, not guessed', () => {
  const page = script => `<script>\n${script}\n</script>\n<Text>{x}</Text>`;
  const state = 'const [n, setN] = useState(4)\nconst clear = () => setN(0)\n';
  for (const [script, why] of [
    ['const x = 100 / n', /divide by zero/],
    ['const x = [3, 1].sort()', /\.sort/],
    ['const x = 1\nuseEffect(() => {}, [])', /runs when the screen opens/],
    ['const x = globalThis.process', /not a catalog function/],
    ['const x = ({}).constructor', /not in the data/],
  ])
    assert.throws(
      () => plain(page(state + script)),
      e => e instanceof NeedsCode && why.test(e.message),
    );
});

test('a saved screen is used again with new data, and nothing is written', async () => {
  const saved = savedScreens();
  saved.wrote({ask: 'Is my flight on time?', page: read('flight'), given: {props: {flight: FLIGHT}}, ...ana}); // prettier-ignore
  const [choice] = saved.choices(ana);
  assert.deepEqual(choice.needs, ['flight']);
  const flight = {...FLIGHT, number: 'NA 9', gate: 'D2', late: 0};
  const screen = await open({messages: plain(saved.page(choice.id), {flight})});
  assert.match(screen.texts().join('|'), /D2/);
  assert.doesNotMatch(screen.texts().join('|'), /C71|minutes late/);
});

test('a screen is kept for the session at once, and for later sessions once it was used', () => {
  const saved = savedScreens();
  const id = saved.wrote({ask: 'hotel', page: read('hotel'), ...ana});
  assert.deepEqual(asks(saved, ana), ['hotel']);
  assert.deepEqual(asks(saved, {person: 'ana', session: 2}), []);
  saved.used(id, ana);
  assert.deepEqual(asks(saved, {person: 'ana', session: 2}), ['hotel']);
  assert.deepEqual(asks(saved, {person: 'bo', session: 1}), []);
});

test('a screen that a person turned down is not offered again, and a changed one replaces it', () => {
  const saved = savedScreens();
  const first = saved.wrote({ask: 'first', page: read('hotel'), ...ana});
  const second = saved.wrote({ask: 'second', page: read('hotel'), replaces: first, ...ana});
  assert.deepEqual(asks(saved, ana), ['second']);
  saved.disliked(second, ana);
  assert.deepEqual(asks(saved, ana), []);
});

test('a page with data in it stays in its session', () => {
  const saved = savedScreens();
  const page = '<Text>Your seat is 18A, Ana Diaz</Text>';
  const given = {props: {pass: {name: 'Ana Diaz', seat: '18A'}}};
  assert.deepEqual(dataInside(page, given), ['Ana Diaz', '18A']);
  const id = saved.wrote({ask: 'pass', page, given, ...ana});
  saved.used(id, ana);
  assert.deepEqual(asks(saved, ana), ['pass']);
  assert.deepEqual(asks(saved, {person: 'ana', session: 2}), []);
  assert.throws(() => saved.approve(id), /data of a person/);
});

test('a screen reaches other people only after three used its kind and the app approved it', () => {
  const saved = savedScreens();
  for (const person of ['ana', 'bo', 'cy']) {
    assert.deepEqual(saved.proposed(), []);
    const id = saved.wrote({ask: `hotel for ${person}`, kind: 'hotel', page: read('hotel'), person, session: 1}); // prettier-ignore
    saved.used(id, {person});
  }
  const di = {person: 'di', session: 1};
  assert.deepEqual(asks(saved, di), []);
  const [{id}] = saved.proposed();
  saved.approve(id);
  assert.deepEqual(asks(saved, di), ['hotel for cy']);
  saved.disliked(id, di);
  assert.deepEqual(asks(saved, di), []);
  assert.equal(asks(saved, {person: 'ed', session: 1}).length, 1);
});

test('a new catalog takes old screens out until they are checked', () => {
  const saved = savedScreens({catalog: 1});
  const id = saved.wrote({ask: 'hotel', page: read('hotel'), ...ana});
  saved.newCatalog(2);
  assert.deepEqual(asks(saved, ana), []);
  saved.checked(id);
  assert.deepEqual(asks(saved, ana), ['hotel']);
});
