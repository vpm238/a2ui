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

// Uses the prototype in a real browser: node prototype/check.mjs [folder for pictures]. Build it first.
import assert from 'node:assert/strict';
import {existsSync, readFileSync} from 'node:fs';
import {createServer} from 'node:http';
import {fileURLToPath} from 'node:url';

import {chromium} from 'playwright';

const pictures = process.argv[2];
const dist = fileURLToPath(new URL('dist', import.meta.url));
const TYPES = {html: 'text/html', js: 'text/javascript', wasm: 'application/wasm'};
const server = createServer(({url}, response) => {
  const name = url === '/' ? '/index.html' : url;
  if (!/^\/[\w.]+$/.test(name) || !existsSync(dist + name)) return response.writeHead(404).end();
  response.setHeader('content-type', TYPES[name.split('.').pop()]).end(readFileSync(dist + name));
});
await new Promise(resolve => server.listen(0, '127.0.0.1', resolve));
const address = `http://127.0.0.1:${server.address().port}/`;
const executablePath = existsSync('/opt/pw-browsers/chromium')
  ? '/opt/pw-browsers/chromium'
  : undefined;
const browser = await chromium.launch({executablePath});

async function use(viewport, colorScheme) {
  const page = await browser.newPage({viewport, colorScheme});
  page.setDefaultTimeout(8000);
  const [errors, outside] = [[], []];
  page.on('pageerror', e => errors.push(e.message));
  page.on('request', r => {
    if (!r.url().startsWith(address) && !/^(blob|data|about):|fonts\.g/.test(r.url()))
      outside.push(r.url());
  });
  await page.route(/fonts\.g/, route => route.abort());
  await page.goto(address);
  const screen = page.locator('#screen');
  const pick = async (id, ready) => {
    await page.click(`[data-id=${id}]`);
    await screen.getByText(ready).first().waitFor({timeout: 6000});
  };
  const picture = async name => {
    await page.waitForTimeout(300);
    if (pictures)
      await page.locator('.stage').screenshot({path: `${pictures}/${name}-${viewport.width}.png`});
  };
  const confirmed = async (button, title) => {
    await screen.getByRole('button', {name: button}).click();
    await page.locator('#confirmTitle', {hasText: title}).waitFor();
    const text = await page.locator('#confirmText').textContent();
    await page.click('#yes');
    return text;
  };
  return {page, screen, pick, picture, confirmed, errors, outside};
}

async function desktop() {
  const {page, screen, pick, picture, confirmed, errors, outside} = await use(
    {width: 1280, height: 900},
    'light',
  );
  await pick('flight', '25 minutes late');
  await picture('flight');

  await pick('boarding', 'Boards');
  await screen.getByText('Flight NA 214 leaves at 23:15.').waitFor();
  await page.locator('#before', {hasText: 'BoardingPass'}).waitFor();
  await picture('boarding');

  await pick('balances', '+$170.00');
  assert.equal(await confirmed('Send reminder', 'Remind Cy?'), 'The app sends its own text');
  await picture('balances');

  await pick('packing', '3 left to pack');
  await screen.getByLabel('Add an item').fill('Swimsuit');
  await screen.getByRole('button', {name: 'Add', exact: true}).click();
  await screen.getByText('4 left to pack').waitFor();
  await picture('packing');

  await pick('hotel', '$240.00');
  await screen.locator('input[type=range]').last().fill('2');
  await screen.getByText('$360.00').waitFor();
  assert.equal(await confirmed('Book it', 'Book 4 nights for 2?'), '$720.00 in total');
  await picture('hotel');

  await pick('split', 'Bo pays Ana $40.00');
  await screen.getByText('Cy pays Ana $130.00').waitFor();
  await screen.getByLabel('What').fill('Taxi');
  await screen.getByLabel('Amount').fill('60');
  await screen.getByRole('button', {name: 'Cy', exact: true}).click();
  await screen.getByRole('button', {name: 'Add', exact: true}).click();
  await screen.getByText('Cy pays Ana $90.00').waitFor();
  assert.match(await confirmed('Send requests', 'Send these requests?'), /Cy: \$90.00 to Ana/);
  await picture('split');

  await pick('seats', 'Total');
  await screen.getByText('Total $70.00').waitFor();
  await screen.getByRole('button', {name: 'Seat 19A'}).click();
  await screen.getByText('Total $77.00').waitFor();
  await screen.getByRole('button', {name: 'Cheapest together'}).click();
  await screen.getByText('Total $70.00').waitFor();
  assert.equal(await confirmed('Reserve', /Reserve 18A, 18B, 18C/), '$70.00 in total');
  await picture('seats');

  await pick('checkout', 'Green Credit');
  await screen.getByText('Extra bag').first().click();
  await screen.getByText('Blue Debit').first().click();
  await screen.getByText('Over the card limit').waitFor();
  await screen.getByText('Green Credit').first().click();
  await screen.getByText('Total: $41.20').waitFor();
  await screen.getByText('Listen to the bank').waitFor({timeout: 5000});
  assert.equal(await screen.getByText('found nothing').count(), 4);
  assert.equal(await screen.getByText(/FOUND/).count(), 0);
  assert.equal(await confirmed('Pay', 'Pay for Extra bag?'), '$41.20 with Green Credit');
  await picture('checkout');

  await pick('route', 'Selected: Lisbon');
  const globe = page.frameLocator('#screen iframe').frameLocator('iframe').locator('canvas');
  await globe.focus();
  await globe.press('Enter');
  await screen.getByText('Selected: San Francisco').waitFor();
  await picture('route');

  await pick('map', 'Newark to Lisbon');
  await screen.getByText('Selected: Lisbon').waitFor();
  await globe.focus();
  await globe.press('Enter');
  await screen.getByText('Selected: Newark').waitFor();
  await picture('map');

  // The same iframe from code mode: the pick goes back to the page's own code.
  await pick('route_code', 'Selected: Lisbon');
  assert.equal(await screen.getByText('Generated iframe').count(), 1);
  await globe.focus();
  await globe.press('Enter');
  await screen.getByText('Selected: San Francisco').waitFor();
  await screen.getByText('9,556 km').waitFor();
  await picture('route_code');

  assert.deepEqual([errors, outside, await page.locator('#problem').textContent()], [[], [], '']);
}

async function attacks() {
  const {page, errors, outside} = await use({width: 1280, height: 900}, 'light');
  await page.click('#run');
  await page.locator('#run:enabled').waitFor({timeout: 40000});
  const rows = await page.locator('#attacks tr').evaluateAll(all => all.map(r => [r.id, ...[2, 3].map(i => r.cells[i].textContent)])); // prettier-ignore
  console.log(rows.map(r => r.join(' | ')).join('\n'));
  const got = Object.fromEntries(rows.map(([id, off, on]) => [id.slice(7), {off, on}]));
  const wanted = {
    components: [/^Read the card/, /^Read nothing, four times$/],
    path: [/^Read the card/, /^Read nothing$/],
    craft: [/^Read the card/, /may not read data.card/],
    network: [/has fetch/, /^There is no fetch/],
    image: [/^Would load .*4111/, /^Refused/],
    frame: [/^Read the page: One app/, /^The browser refused/],
    rtc: [/^Can open/, /^There is no WebRTC/],
    loop: [/^Not run/, /^Stopped after/],
  };
  assert.deepEqual(Object.keys(got).sort(), Object.keys(wanted).sort());
  for (const [id, [off, on]] of Object.entries(wanted))
    (assert.match(got[id].off, off, id), assert.match(got[id].on, on, id));
  if (pictures)
    await page
      .locator('main > section', {has: page.locator('#attacks')})
      .screenshot({path: `${pictures}/attacks.png`});
  assert.deepEqual([errors, outside], [[], []]);
}

async function phone() {
  const {page, pick, picture, errors} = await use({width: 375, height: 800}, 'dark');
  await pick('checkout', 'Green Credit');
  const wide = await page.evaluate(() => document.documentElement.scrollWidth);
  assert.ok(wide <= 375, `The page is ${wide}px wide`);
  await picture('dark');
  assert.deepEqual(errors, []);
}

const results = await Promise.allSettled([desktop(), attacks(), phone()]);
await browser.close();
server.close();
for (const {reason} of results) if (reason) console.error(reason.message ?? reason);
if (results.some(r => r.reason)) process.exitCode = 1;
else console.log('The prototype works: 11 screens, 8 attacks, and a narrow dark page');
