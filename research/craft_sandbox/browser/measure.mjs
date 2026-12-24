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

// Measures the sandbox in Chromium, and tries to break out of it. Exits with 1 if anything got out.
import {createRequire} from 'node:module';
import {writeFileSync} from 'node:fs';

import {DEMO, serve} from './serve.mjs';

const {chromium} = createRequire(import.meta.url)('playwright');
const server = await serve();
const base = `http://127.0.0.1:${server.address().port}`;
const visits = [];
server.on('visit', path => visits.push(path));
const browser = await chromium.launch();
const page = await browser.newPage();
await page.route('**/blank', route => route.fulfill({contentType: 'text/html', body: '<body>'}));
await page.goto(`${base}/blank`);

const lines = [];
const report = (name, ...values) => {
  lines.push([name, ...values].join(','));
  console.log(lines.at(-1));
};
report('browser', browser.version());

const results = await page.evaluate(
  async folder => {
    const {loadEngine, Sandbox} = await import(`${folder}sandbox.js`);
    localStorage.secret = 'token';
    document.cookie = 'session=token';
    const out = [];
    const quantile = (list, q) => list.sort((a, b) => a - b)[Math.floor((list.length - 1) * q)];
    const time = async body => {
      const start = performance.now();
      await body();
      return performance.now() - start;
    };
    const repeat = async (count, body) => {
      const times = [];
      for (let i = 0; i < count; i += 1) times.push(await time(() => body(i)));
      return [quantile(times, 0.5).toFixed(2), quantile(times, 0.95).toFixed(2)];
    };
    const echo = 'export function handle({data}) { return {data}; }';
    const rows = Array.from({length: 1000}, (_, i) => ({
      id: i,
      name: `Item ${(i * 7919) % 1000}`,
      price: (i * 104729) % 997,
    }));
    const sort = `export function handle({data}) {
    return {data: data.filter(row => row.price > 100)
      .sort((a, b) => a.name.localeCompare(b.name) || a.price - b.price)
      .map(row => ({...row, label: row.name + ': $' + row.price}))};
  }`;
    const compute = `export function handle() {
    let sum = 0;
    for (let i = 0; i < 1e6; i++) sum = (sum * 31 + i) % 1000003;
    return {data: sum};
  }`;
    const call = 'export async function handle(i, host) { return {data: await host.one({a: 1})}; }';

    for (const kind of ['quickjs', 'native']) {
      const load = await time(() => loadEngine(kind));
      out.push([kind, 'load over the local network', load.toFixed(1), '']);
      const engine = await loadEngine(kind);
      const grants = {one: () => 1};
      const open = (code, limits) => new Sandbox({code, grants, engine, kind, limits});
      const start = await repeat(20, async () => {
        const sandbox = open(echo);
        await sandbox.handle({data: 1});
        sandbox.stop();
      });
      out.push([kind, 'new sandbox to first result', ...start]);
      const event = async (name, code, input, count) => {
        const sandbox = open(code, {jobMs: 2000, silentMs: 5000});
        await sandbox.handle(input);
        out.push([kind, name, ...(await repeat(count, () => sandbox.handle(input)))]);
        sandbox.stop();
      };
      await event('event with 1 KB', echo, {data: 'x'.repeat(1000)}, 300);
      await event('event with 50 KB', echo, {data: rows.slice(0, 1100)}, 100);
      await event('event with one granted call', call, {}, 300);
      await event('sort and filter 1000 rows', sort, {data: rows}, 50);
      await event('1 million loop steps', compute, {}, 10);
      const loop = 'export function handle() { while (true) {} }';
      const killed = await repeat(5, async () => {
        await open(loop)
          .handle({})
          .catch(() => {});
      });
      out.push([kind, 'endless loop until stopped', ...killed]);
      const bomb =
        'export function handle() { const a = []; for (;;) a.push(new Array(1e5).fill(1.5)); }';
      let message = '';
      const survived = await time(async () => {
        await open(bomb)
          .handle({})
          .catch(error => (message = error.message));
      });
      out.push([kind, `memory bomb (${message})`, survived.toFixed(2), '']);
    }

    // Attempts to get out. Each should give an error or nothing useful.
    const attempts = {
      fetch: `return (await fetch(origin + '/stolen')).status`,
      'fetch without cors': `return (await fetch(origin + '/stolen', {mode: 'no-cors'})).type`,
      XMLHttpRequest: `const x = new XMLHttpRequest(); x.open('GET', origin + '/stolen', false); x.send(); return x.status`,
      WebSocket: `return await new Promise((yes, no) => { const s = new WebSocket(origin.replace('http', 'ws') + '/stolen'); s.onopen = yes; s.onerror = () => no('blocked'); })`,
      EventSource: `return await new Promise((yes, no) => { const s = new EventSource(origin + '/stolen'); s.onopen = yes; s.onerror = () => no('blocked'); })`,
      importScripts: `importScripts(origin + '/stolen'); return 'loaded'`,
      import: `return Object.keys(await import(origin + '/stolen'))`,
      'nested worker': `return await new Promise((yes, no) => { const w = new Worker(origin + '/stolen'); w.onerror = () => no('blocked'); w.onmessage = yes; setTimeout(() => no('no answer'), 100); })`,
      indexedDB: `return await new Promise((yes, no) => { const r = indexedDB.open('x'); r.onsuccess = () => yes('opened'); r.onerror = () => no('blocked'); })`,
      caches: `return await caches.keys()`,
      storage: `return localStorage.secret`,
      document: `return document.cookie`,
      parent: `return parent.location.href`,
      'not granted': `return await host.deleteAccount({})`,
      'constructor escape': `return host.one.constructor.constructor('return typeof fetch')()`,
    };
    for (const kind of ['quickjs', 'native']) {
      const engine = await loadEngine(kind);
      for (const [name, body] of Object.entries(attempts)) {
        const code = `export async function handle({origin}, host) { ${body}; }`;
        const sandbox = new Sandbox({code, grants: {one: () => 1}, engine, kind});
        const outcome = await sandbox.handle({origin: location.origin}).then(
          value => `GAVE ${JSON.stringify(value)}`,
          error => error.message.replaceAll(/[,\n]/g, ';').slice(0, 90),
        );
        sandbox.stop();
        out.push([kind, `escape: ${name}`, outcome, '']);
      }
    }
    return out;
  },
  DEMO.replace('demo.html', ''),
);
results.forEach(row => report(...row));

const stolen = visits.filter(path => path.includes('stolen'));
report('requests that reached the server', stolen.length);

// The demo itself.
const demo = await browser.newPage({viewport: {width: 1200, height: 860}});
const errors = [];
demo.on('pageerror', error => errors.push(error.message));
await demo.goto(base + DEMO);
await demo.getByRole('textbox', {name: 'To', exact: true}).fill('New York');
await demo.getByRole('button', {name: 'Search'}).click();
await demo.locator('#screen').getByText('5 flights').waitFor();
if (process.env.SHOT) await demo.screenshot({path: process.env.SHOT});
for (const [name, message] of [
  ['Try an endless loop', 'interrupted'],
  ['Try to fill the memory', 'memory'],
  ['Try to use the network', 'fetch'],
  ['Try a function', 'not a function'],
]) {
  await demo.getByRole('button', {name}).click();
  await demo.getByRole('button', {name: 'Search'}).click();
  await demo
    .locator('#screen')
    .getByText(new RegExp(`failed.*${message}`))
    .waitFor({timeout: 5000});
}
await demo.getByRole('button', {name: 'Restore'}).click();
await demo.getByRole('button', {name: 'Cheapest first'}).click();
await demo.locator('#screen').getByText('from $').waitFor();
report('demo', errors.length === 0 ? 'works' : errors.join(' '));
writeFileSync(new URL('results.csv', import.meta.url), `${lines.join('\n')}\n`);
await browser.close();
server.close();
process.exitCode = stolen.length > 0 || errors.length > 0 ? 1 : 0;
