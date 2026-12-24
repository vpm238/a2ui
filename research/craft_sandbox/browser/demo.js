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

import {mount} from '../../../craft-engine/web/src/dom.js';
import {loadCraft} from '../../../craft-engine/web/src/engine.js';
import {loadEngine, Sandbox} from './sandbox.js';

const $ = id => document.getElementById(id);
const text = async url => (await fetch(url)).text();
const log = line => {
  $('log').textContent = `${line}\n${$('log').textContent}`;
};

const [craft, interpreter, blocks, template, logic] = await Promise.all([
  loadCraft(fetch('../../../craft-engine/web/dist/craft.wasm')),
  loadEngine(),
  text('../../../craft-engine/examples/flight_card/blocks.json').then(JSON.parse),
  text('search.craft'),
  text('logic.js'),
]);
const original = logic.slice(logic.indexOf('export'));

// What the app allows. It has the login and makes the request; the code only gets the answer.
const grants = {
  async searchFlights({to}) {
    log(`→ searchFlights ${JSON.stringify({to})}`);
    if (typeof to !== 'string' || to.length > 60) throw new Error('`to` must be a short text');
    await new Promise(resolve => setTimeout(resolve, 150));
    const cities = ['new york', 'london', 'tokyo'];
    if (!cities.includes(to.trim().toLowerCase())) return [];
    return ['United', 'Delta', 'JetBlue', 'Alaska', 'American'].map((airline, i) => ({
      airline,
      number: `${523 + i * 111}`,
      departs: `${8 + i * 2}:15`,
      stops: i % 2,
      price: 199 + ((i * 83) % 230),
    }));
  },
};

const engine = craft.createEngine();
engine.setBuildingBlocks('core', blocks);
engine.addLibrary('search', template);
engine.trustLibrary('search');

let sandbox;
let state = {};
const start = () => {
  sandbox?.stop();
  sandbox = new Sandbox({code: $('code').value, grants, engine: interpreter});
};

const view = mount({
  engine,
  container: $('screen'),
  library: 'search',
  widget: 'Search',
  data: {message: 'The code has not run yet', rows: []},
  async onEvent(event) {
    const began = performance.now();
    try {
      const output = await sandbox.handle({event, state});
      state = output.state ?? {};
      view.setData(output.data);
      const time = (performance.now() - began).toFixed(1);
      log(`← ${JSON.stringify(output.data).slice(0, 200)} (${time} ms)`);
    } catch (error) {
      log(`✕ ${error.message}`);
      view.setData({message: `The code failed: ${error.message}`, rows: []});
      // The state is the app's, so a new sandbox goes on from the last good one.
      if (sandbox.stopped) start();
    }
  },
});

const tries = {
  '': original,
  loop: 'export function handle() {\n  while (true) {}\n}',
  memory: "export function handle() {\n  let s = 'x';\n  while (true) s += s + [s];\n}",
  fetch: "export async function handle() {\n  await fetch('/secrets');\n}",
  grant: 'export async function handle(input, host) {\n  await host.deleteAccount();\n}',
};
document.querySelectorAll('[data-try]').forEach(button => {
  button.addEventListener('click', () => {
    $('code').value = tries[button.dataset.try];
    start();
    if (button.dataset.try) log('Now press Search');
  });
});
$('code').value = original;
$('code').addEventListener('input', start);
start();
