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

// Times the WebAssembly engine as the web adapter uses it, in Node: objects in, objects out.
// The workload is that of crates/craft-core/examples/bench.rs, and so are the columns.
import {readFileSync} from 'node:fs';

import {loadCraft} from './src/engine.js';

const read = name => readFileSync(new URL(name, import.meta.url));
const example = name => read(`../examples/flight_card/${name}`).toString();
const craft = await loadCraft(read(process.argv[2] ?? 'dist/craft.wasm'));
const blocks = JSON.parse(example('blocks.json'));
const templates = ['ui', 'travel', 'feed'].map(name => [
  name,
  craft.compile(example(`${name}.craft`)),
]);
const statuses = ['onTime', 'boarding', 'delayed', 'cancelled'];

const flight = (i, status) => ({
  airline: `Airline ${i % 7}`,
  number: `A2 ${i}`,
  status,
  from: {code: 'SFO', city: 'San Francisco'},
  to: {code: 'JFK', city: 'New York'},
  departs: `08:${i % 60}`,
  arrives: `16:${i % 60}`,
  terminal: '2',
  gate: `B${i}`,
  seat: '12A',
});

function openFeed(count) {
  const engine = craft.createEngine();
  engine.setBuildingBlocks('core', blocks);
  for (const [name, blob] of templates) {
    engine.addLibrary(name, blob);
    engine.trustLibrary(name);
  }
  const surface = engine.open('feed', 'root');
  surface.setMedia({width: 390, height: 844});
  const flights = Array.from({length: count}, (_, i) => flight(i, 'onTime'));
  const args = {title: 'Flights', flights, onChange: {$onHost: 'change'}};
  surface.setArguments(args);
  const dispose = () => {
    surface.dispose();
    engine.dispose();
  };
  return {surface, args, dispose};
}

function measure(body) {
  const run = ms => {
    const samples = [];
    const end = performance.now() + ms;
    while (performance.now() < end || samples.length < 5) {
      const start = performance.now();
      body();
      samples.push((performance.now() - start) * 1000);
    }
    return samples.sort((a, b) => a - b)[samples.length >> 1];
  };
  run(200);
  return run(500);
}

for (const count of [5, 50]) {
  const load = measure(() => openFeed(0).dispose());
  const mount = measure(() => {
    const feed = openFeed(count);
    feed.surface.render();
    feed.dispose();
  });
  const {surface, args} = openFeed(count);
  const first = surface.render();
  if (first.errors.length > 0) throw new Error(first.errors[0].message);
  const nodes = first.changes.filter(change => change.op === 'create').length;
  let tick = 0;
  const update = measure(() => {
    args.flights[3] = flight(3, statuses[++tick % 4]);
    surface.setArguments(args);
    surface.render();
  });
  tick = 0;
  const resize = measure(() => {
    surface.setMedia({width: ++tick % 2 ? 840 : 390, height: 844});
    surface.render();
  });
  const times = [load, mount, update, resize].map(time => time.toFixed(0));
  console.log(['rust-wasm', count, ...times, nodes].join(','));
}
