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

import {mount} from '../src/dom.js';
import {loadCraft} from '../src/engine.js';

const $ = id => document.getElementById(id);
const example = '../../examples/flight_card/';
const text = async file => (await fetch(example + file)).text();

const craft = await loadCraft(fetch('../dist/craft.wasm'));
const [ui, travel, blocks, args] = await Promise.all([
  text('ui.craft'),
  text('travel.craft'),
  text('blocks.json').then(JSON.parse),
  text('arguments.json').then(JSON.parse),
]);

const engine = craft.createEngine();
engine.setBuildingBlocks('core', blocks);
// The app's own templates. Limit templates that come from someone else: docs/trust-isolates.md.
engine.trustLibrary('ui');
engine.trustLibrary('travel');
engine.addLibrary('ui', ui);
engine.addLibrary('travel', travel);

const card = mount({
  engine,
  container: $('screen'),
  library: 'travel',
  widget: 'FlightCard',
  args,
  onEvent(event) {
    const line = `${event.name} ${JSON.stringify(event.arguments)}\n`;
    $('events').textContent = line + $('events').textContent;
  },
  onError(error) {
    $('error').textContent = error.message;
  },
});

// Shows each patch, by listening in on the surface.
for (const method of ['render', 'fire']) {
  const original = card.surface[method].bind(card.surface);
  card.surface[method] = (...values) => {
    const start = performance.now();
    const result = original(...values);
    const time = performance.now() - start;
    const patch = result.patch ?? result;
    const lines = patch.changes.map(change => JSON.stringify(change));
    const summary = `${lines.length} changes, computed in ${time.toFixed(1)} ms`;
    $('patch').textContent = [summary, ...lines].join('\n');
    return result;
  };
}

$('source').value = travel.slice(travel.indexOf('// A flight status card'));
$('source').addEventListener('input', () => {
  $('error').textContent = '';
  try {
    engine.addLibrary('travel', $('source').value);
    card.reload();
  } catch (error) {
    // The card keeps showing the last template that was right.
    $('error').textContent = error.message;
  }
});

$('status').addEventListener('change', () => {
  card.setArguments({...args, status: $('status').value});
});

const setWidth = () => {
  $('screen').style.width = `${$('width').value}px`;
  $('pixels').value = `${$('width').value} px`;
};
$('width').addEventListener('input', setWidth);
setWidth();
