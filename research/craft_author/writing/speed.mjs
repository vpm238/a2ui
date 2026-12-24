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

// Times the screens that models wrote: node writing/speed.mjs FOLDER... Uses only those that work
// in every folder, so that each folder does the same.
import {use} from '../headless.mjs';
import {check, load} from './check.mjs';
import {SCREENS} from './screens.mjs';

const median = list => [...list].sort((a, b) => a - b)[list.length >> 1];
const folders = process.argv.slice(2);
const works = [];
for (const screen of SCREENS) {
  const results = await Promise.all(folders.map(folder => check(folder, screen)));
  if (results.every(r => !r.error)) works.push(screen);
}
console.log(`${works.length} screens work in all: ${works.map(s => s.name).join(', ')}`);

for (const folder of folders) {
  const [compiles, opens, taps, withLogic, without] = [[], [], [], [], []];
  for (let round = 0; round < 15; round++) {
    for (const screen of works) {
      let began = performance.now();
      const compiled = load(folder, screen.name);
      const compile = performance.now() - began;
      began = performance.now();
      const page = await use(compiled, {tools: screen.tools});
      const open = performance.now() - began;
      page.wait = page.settled;
      await screen.check(page);
      if (round < 3) continue; // warms up
      compiles.push(compile);
      opens.push(open);
      taps.push(...page.taps);
      (compiled.logic ? withLogic : without).push(open);
    }
  }
  const show = list => (list.length ? median(list).toFixed(2) : '-');
  console.log(
    `${folder}: load ${show(compiles)} ms, open ${show(opens)} (with logic ${show(withLogic)}, without ${show(without)}), tap ${show(taps)}, slowest twentieth ${taps.sort((a, b) => a - b)[Math.floor(taps.length * 0.95)].toFixed(2)}`,
  );
}
