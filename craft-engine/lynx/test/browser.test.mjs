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

// Runs the sample app in Lynx's own web runtime, in Chromium. Build first: npm run build.
import assert from 'node:assert/strict';
import {after, before, test} from 'node:test';

import {chromium} from 'playwright';

import {serve} from '../../web/serve.mjs';

let server;
let browser;
let page;
const problems = [];

before(async () => {
  server = await serve();
  browser = await chromium.launch();
});

after(async () => {
  await browser?.close();
  server?.close();
});

async function open() {
  page = await browser.newPage({viewport: {width: 390, height: 844}});
  page.on('pageerror', error => problems.push(error.message));
  await page.goto(`http://127.0.0.1:${server.address().port}/lynx/example/web.html`);
  await page.getByText('Flight 0', {exact: true}).waitFor();
}

const heard = () => page.locator('#heard').innerText();

test('a template draws Lynx elements, and its buttons work', async () => {
  await open();
  assert.equal(await heard(), 'Lynx heard: nothing yet');
  // Lynx's web runtime shows <text> as x-text.
  assert.equal(await page.getByText('SFO').evaluate(text => text.closest('x-text') !== null), true);

  await page.getByText('Show details').click();
  await page.getByText('F12').waitFor();
  await page.getByText('Hide details').click();
  await page.getByText('F12').waitFor({state: 'detached'});

  await page.getByText('Change flight').click();
  await page.getByText('Lynx heard: changeFlight {}').waitFor();
});

test('a change in the Lynx app updates only the views that show it', async () => {
  await page.evaluate(() => {
    const marks = new Map();
    const root = document.querySelector('lynx-view').shadowRoot;
    root.querySelectorAll('x-view, x-text').forEach((view, index) => marks.set(view, index));
    window.changes = [];
    new MutationObserver(records => {
      for (const {target} of records) {
        const view = target.closest?.('x-view, x-text') ?? target.parentElement;
        window.changes.push(marks.has(view) ? view.textContent : 'new');
      }
    }).observe(root, {subtree: true, childList: true, characterData: true, attributes: true});
  });
  await page.locator('#next').click();
  await page.getByText('Boarding', {exact: true}).waitFor();
  const changed = new Set(await page.evaluate(() => window.changes));
  const own = [...changed].filter(text => !text.startsWith('Lynx: the flight'));
  assert.deepEqual(own, ['Boarding']);
});

test('state, events and quick taps keep their order', async () => {
  const button = page.getByText(/^Clicked \d+$/);
  for (let i = 0; i < 5; i += 1) await button.click({noWaitAfter: true});
  await page.getByText('Clicked 5', {exact: true}).waitFor();
  assert.equal(await heard(), 'Lynx heard: clicked {}');
});

test('typing updates the template, and keeps the focus', async () => {
  const input = page.locator('input');
  await input.click();
  await page.keyboard.type('Ada Lovelace', {delay: 10});
  await page.getByText('Hello Ada Lovelace', {exact: true}).waitFor();
  assert.equal(await input.inputValue(), 'Ada Lovelace');
});

test('a list builds more rows as it scrolls', async () => {
  const rows = () => page.locator('list-item').count();
  assert.equal(await rows(), 20);
  await page.locator('x-list').hover();
  for (let i = 0; i < 6; i += 1) {
    await page.mouse.wheel(0, 80);
    await page.waitForTimeout(100);
  }
  await page.getByText('Flight 25', {exact: true}).waitFor();
  assert.ok((await rows()) < 100, 'and not all 1,000');
});

test('nothing failed on the way', async () => {
  assert.deepEqual(problems, []);
  assert.doesNotMatch(await heard(), /Error/);
});
