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

// Tests the DOM and React adapters in a real browser.
import assert from 'node:assert/strict';
import {createRequire} from 'node:module';
import {after, before, test} from 'node:test';
import {fileURLToPath} from 'node:url';

import {build} from 'esbuild';

import {serve} from '../serve.mjs';

const {chromium} = createRequire(import.meta.url)('playwright');
let server;
let browser;
let base;

before(async () => {
  server = await serve();
  base = `http://127.0.0.1:${server.address().port}`;
  browser = await chromium.launch();
});

after(async () => {
  await browser.close();
  server.close();
});

async function open(path, setUp = () => {}) {
  const page = await browser.newPage();
  const errors = [];
  page.on('pageerror', error => errors.push(error.message));
  await setUp(page);
  await page.goto(base + path);
  return {page, errors};
}

/** Opens an empty page with an engine and the DOM adapter in reach of `evaluate`. */
async function openBlank() {
  const {page, errors} = await open('/', page =>
    page.route('**/blank', route => route.fulfill({contentType: 'text/html', body: '<main>'})),
  );
  await page.goto(`${base}/blank`);
  await page.evaluate(async () => {
    const {loadCraft} = await import('/web/src/engine.js');
    window.mount = (await import('/web/src/dom.js')).mount;
    const craft = await loadCraft(fetch('/web/dist/craft.wasm'));
    window.engine = craft.createEngine();
    const blocks = await (await fetch('/examples/flight_card/blocks.json')).json();
    window.engine.setBuildingBlocks('core', blocks);
  });
  return {page, errors};
}

test('the demo shows a card that reacts, resizes and reloads', async () => {
  const {page, errors} = await open('/web/demo/index.html');
  const screen = page.locator('#screen');
  await screen.getByText('Delayed').waitFor();
  assert.equal(await screen.locator('hr').count(), 0);

  // A local change: no app code runs, and the button stays the same element, with its focus.
  await screen.getByRole('button', {name: 'Show details'}).click();
  await screen.getByText('F12').waitFor();
  const focused = await page.evaluate(() => document.activeElement.textContent);
  assert.equal(focused, 'Hide details');

  await screen.getByRole('button', {name: 'Change flight'}).click();
  assert.match(await page.locator('#events').textContent(), /changeFlight/);

  await page.locator('#width').fill('700');
  await screen.locator('hr').first().waitFor();

  await page.locator('#status').selectOption('cancelled');
  await screen.getByText('Cancelled').waitFor();
  assert.match(await page.locator('#patch').textContent(), /^\d changes/);

  const source = await page.locator('#source').inputValue();
  await page.locator('#source').fill(source.replace('"Change flight"', '"Rebook"'));
  await screen.getByRole('button', {name: 'Rebook'}).waitFor();
  await page.locator('#source').fill(source.replace('"Change flight"', ''));
  assert.match(await page.locator('#error').textContent(), /line \d+/);
  await screen.getByRole('button', {name: 'Rebook'}).waitFor();
  assert.deepEqual(errors, []);
});

test('typing keeps the focus and the caret', async () => {
  const {page, errors} = await openBlank();
  await page.evaluate(() => {
    window.engine.trustLibrary('main');
    window.engine.addLibrary(
      'main',
      `import core;
       widget root { name: "" } = Column(children: [
         ...if isSet(value: data.note): Text(text: data.note),
         TextInput(label: "Name", value: state.name, onChanged: set state.name = event.value),
         Text(text: concat(a: "Hello ", b: state.name)),
       ]);`,
    );
    const container = document.querySelector('main');
    window.view = window.mount({engine: window.engine, container, library: 'main', widget: 'root'});
  });
  const input = page.getByRole('textbox', {name: 'Name'});
  await input.pressSequentially('Ada');
  await input.press('ArrowLeft');
  await page.evaluate(() => window.view.setData({note: 'New above'}));
  await page.getByText('New above').waitFor();
  await page.keyboard.type('x');
  await page.getByText('Hello Adxa').waitFor();
  assert.deepEqual(errors, []);
});

test('a lazy list builds only the rows near the visible part', async () => {
  const {page, errors} = await openBlank();
  await page.evaluate(() => {
    window.engine.trustLibrary('main');
    window.engine.addLibrary(
      'main',
      `import core;
       widget root = LazyList(height: 300, items: data.items, builder: (item) => Text(text: item.name));`,
    );
    const items = Array.from({length: 5000}, (_, id) => ({id, name: `Row ${id}`}));
    const container = document.querySelector('main');
    const mounted = {engine: window.engine, container, library: 'main', widget: 'root'};
    window.view = window.mount({...mounted, data: {items}});
  });
  await page.getByText('Row 0', {exact: true}).waitFor();
  const rows = () => page.locator('main span').count();
  assert.ok((await rows()) < 40, `${await rows()} rows`);
  await page.evaluate(() => (document.querySelector('main > div').scrollTop = 1e6));
  await page.getByText('Row 4999').waitFor();
  await page.waitForFunction(() => !document.body.textContent.includes('Row 0'));
  assert.ok((await rows()) < 40, `${await rows()} rows`);
  assert.deepEqual(errors, []);
});

test('React draws the same templates, and renders only what changed', async () => {
  const bundle = await build({
    entryPoints: [fileURLToPath(new URL('react_page.js', import.meta.url))],
    bundle: true,
    format: 'esm',
    write: false,
    define: {'process.env.NODE_ENV': '"production"'},
  });
  const {page, errors} = await open('/react', async page => {
    const html = '<div id="root"></div><script type="module" src="/bundle.js"></script>';
    await page.route('**/react', route => route.fulfill({contentType: 'text/html', body: html}));
    await page.route('**/bundle.js', route =>
      route.fulfill({contentType: 'text/javascript', body: bundle.outputFiles[0].text}),
    );
  });
  await page.getByText('Delayed').waitFor();
  await page.evaluate(() => (window.renders = {}));
  await page.evaluate(() => window.setStatus('boarding'));
  await page.getByText('Boarding').waitFor();
  // The badge's text and its box.
  assert.deepEqual(await page.evaluate(() => window.renders), {'core::Text': 1, 'core::Box': 1});

  await page.getByRole('button', {name: 'Show details'}).click();
  await page.getByText('F12').waitFor();
  await page.getByRole('button', {name: 'Change flight'}).click();
  assert.deepEqual(await page.evaluate(() => window.events), ['changeFlight']);
  await page.evaluate(() => window.setWidth(700));
  await page.locator('hr').first().waitFor();

  await page.getByRole('textbox', {name: 'Name'}).pressSequentially('Ada');
  await page.getByText('Hello Ada').waitFor();
  await page.getByText('second').waitFor();
  assert.deepEqual(errors, []);
});
