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

// The same pages, run on the device and on a server. Both must give the same A2UI messages.
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {after, test} from 'node:test';

import {HOST} from '../compile_page.mjs';
import {ENV, openScreen} from '../host.mjs';
import {remotePage} from '../remote_page.mjs';
import {servePages} from '../serve_pages.mjs';

const read = name => readFileSync(new URL(`../prototype/${name}.page`, import.meta.url), 'utf8');
const SCREENS = ['split', 'packing', 'seats', 'route_code', 'checkout'];
const PAGES = Object.fromEntries(SCREENS.map(name => [name, read(`screens/${name}`)]));
const PART_PAGES = {AcmeExtras: read('parts/acme_extras'), BankCards: read('parts/bank_cards')};
const PARTS = {
  AcmeExtras: {author: 'Acme', properties: ['extras', 'picked'], event: 'pick', value: 'picked'},
  BankCards: {author: 'Northbank', properties: ['cards', 'picked'], event: 'pick', value: 'picked'},
};
for (const name of Object.keys(PARTS)) HOST.add(name);
const NUMBER = '4111 0000 0000 1234';
const TOOLS = {
  getCosts: {
    private: true,
    run: () => [
      {id: 1, what: 'Hotel', amount: 300, by: 'Ana'},
      {id: 2, what: 'Dinner', amount: 90, by: 'Bo'},
      {id: 3, what: 'Taxi', amount: 45, by: 'Cy'},
    ],
  },
  getSeats: () =>
    ['11A', '11B', '12A', '12B'].map((id, i) => ({
      id,
      row: +id.slice(0, 2),
      letter: id[2],
      price: 20 + i,
      taken: i === 1,
      type: 'window',
    })),
  getExtras: () => [{id: 'bag', name: 'Extra bag', price: 40}],
  getCards: {private: true, run: () => [{id: 'debit', name: 'Blue', number: NUMBER, limit: 900}]},
};

const server = servePages(
  {...PAGES, ...PART_PAGES},
  {...ENV, values: {...ENV.values, AcmeExtras: 'picked', BankCards: 'picked'}},
);
await new Promise(resolve => server.listen(0, '127.0.0.1', resolve));
const address = `http://127.0.0.1:${server.address().port}`;
after(() => (server.close(), server.closeAllConnections()));

const pause = ms => new Promise(resolve => setTimeout(resolve, ms));

/** Opens one page, on the device or on the server, and writes down all messages. */
async function open(name, onServer, options = {}) {
  const [log, errors, events] = [[], [], []];
  let changes = 0;
  const parts = Object.fromEntries(
    Object.entries(PARTS).map(([part, about]) => [
      part,
      {...about, ...(onServer ? {remote: remotePage(address, part)} : {page: PART_PAGES[part]})},
    ]),
  );
  const screen = openScreen(onServer ? {remote: remotePage(address, name)} : {page: PAGES[name]}, {
    parts,
    tools: TOOLS,
    trustServer: true,
    onChange: () => changes++,
    onMessage: message => (log.push(message), changes++),
    onPartMessage: () => changes++,
    onError: e => errors.push(e.message),
    onEvent: (...e) => (events.push(e), changes++),
    ...options,
  });
  /** Waits until nothing has changed for a while. */
  const quiet = async () => {
    for (let [seen, since] = [-1, 0]; since < 6; since++) {
      if (seen !== changes) [seen, since] = [changes, 0];
      await pause(10);
    }
  };
  await quiet();
  return Object.assign(screen, {log, errors, events, quiet});
}
const plain = value => JSON.stringify(value).replace(/"surfaceId":"page\d+"/g, '"surfaceId":"p"');

/** Uses everything on the screen once: each button and each input, of the page and of its parts. */
async function use(screen) {
  const surfaces = [screen.surface, ...[...screen.parts.values()].map(p => p.screen.surface)];
  let used = 0;
  for (const surface of surfaces)
    for (const {id} of surface.shown().filter(i => i.tap || i.change)) {
      const it = surface.shown().find(i => i.id === id);
      if (!it || it.props.disabled) continue;
      if (it.type === 'AcmeSeatMap') it.change('12A');
      else if (it.type === 'Frame') it.change('Newark');
      else if (it.type === 'Slider') it.change((it.props.min ?? 0) + 1);
      else if (/Checkbox|Switch/.test(it.type)) it.change(!it.props.checked);
      else if (it.type === 'TextField') it.change('7');
      else if (it.tap && !it.change) it.tap();
      else if (it.change && it.props.options)
        it.change([it.props.options.at(-1).value ?? it.props.options.at(-1)]);
      else continue;
      used++;
      await screen.quiet();
    }
  return used;
}

for (const name of SCREENS)
  test(`${name}: a server gives the same messages as the device`, async t => {
    const [here, there] = await Promise.all([open(name, false), open(name, true)]);
    const [used, usedThere] = await Promise.all([use(here), use(there)]);
    assert.ok(used > 0 && here.log.length > 1, `${name} did something`);
    assert.equal(usedThere, used);
    assert.deepEqual(there.errors, here.errors);
    assert.deepEqual(there.log.map(plain), here.log.map(plain));
    assert.deepEqual(plain(there.events), plain(here.events));
    t.diagnostic(`${used} uses, ${here.log.length} messages`);
    here.close();
    there.close();
  });

test('the device receives A2UI, and none of the code', async () => {
  const lines = [];
  const response = await fetch(`${address}/open/split`, {
    method: 'POST',
    body: JSON.stringify({surfaceId: 's'}),
  });
  const reader = response.body.pipeThrough(new TextDecoderStream()).getReader();
  while (!lines.join('').includes('callRendererFunction')) lines.push((await reader.read()).value);
  await reader.cancel();
  const text = lines.join('');
  for (const line of text.trim().split('\n').slice(1))
    assert.equal(JSON.parse(line).version, '1.0', line);
  assert.doesNotMatch(text, /useState|=>|function\s*\(/);
  assert.match(PAGES.split, /useState/);
});

test('private data does not go to the server unless the app allows it', async () => {
  const sent = [];
  const real = globalThis.fetch;
  globalThis.fetch = (url, options) => (sent.push(options.body), real(url, options));
  try {
    for (const trustServer of [false, true]) {
      sent.length = 0;
      const screen = await open('checkout', true, {trustServer});
      assert.equal(/4111/.test(sent.join()), trustServer);
      screen.close();
    }
  } finally {
    globalThis.fetch = real;
  }
});

test('a page on the server stops when its device goes, and strangers cannot reach it', async () => {
  const post = (path, body = '{}') => fetch(`${address}/${path}`, {method: 'POST', body});
  assert.equal((await post('send/guess')).status, 404);
  assert.equal((await post('open/constructor')).status, 404);
  assert.equal((await post('open/split', 'x'.repeat(300_000))).status, 400);
  const response = await post('open/split', JSON.stringify({surfaceId: 's'}));
  const reader = response.body.pipeThrough(new TextDecoderStream()).getReader();
  const {id} = JSON.parse((await reader.read()).value.split('\n')[0]);
  assert.equal((await post(`send/${id}`, JSON.stringify({version: '1.0'}))).status, 204);
  await reader.cancel();
  await pause(50);
  assert.equal((await post(`send/${id}`)).status, 404);
});
