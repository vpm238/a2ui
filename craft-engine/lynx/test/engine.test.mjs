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

// The Lynx engine against a native module that answers late, as on a phone.
import assert from 'node:assert/strict';
import {readFile} from 'node:fs/promises';
import {test} from 'node:test';

import {CraftView} from '../../web/src/view.js';
import {CraftEngine} from '../src/engine.js';
import createCraftModule from '../src/web_module.js';

globalThis.SystemInfo = {platform: 'Android'};
const read = file => readFile(new URL(`../../${file}`, import.meta.url));
const wasm = await read('web/dist/craft.wasm');
const blocks = JSON.parse(await read('examples/flight_card/blocks.json'));

/** Waits until the module has answered everything. */
let answered;
const settled = async () => {
  await new Promise(resolve => answered.setBuildingBlocks('unused', '{}', resolve));
  await new Promise(resolve => setTimeout(resolve));
};

function open(source, {onEvent, prepare} = {}) {
  answered = createCraftModule({}, null, {initData: wasm});
  const engine = new CraftEngine(answered);
  engine.setBuildingBlocks('core', blocks);
  engine.trustLibrary('main');
  const added = engine.addLibrary('main', source);
  prepare?.(engine);
  const surface = engine.open('main', 'root');
  const errors = [];
  const host = {
    create: (type, props) => ({type, props}),
    update: (view, props) => {
      view.props = props;
    },
    showRoot: view => {
      host.root = view;
    },
  };
  const view = new CraftView(surface, host, {onEvent, onError: error => errors.push(error)});
  surface.setMedia({width: 390, height: 800});
  return {added, engine, surface, view, host, errors};
}

test('calls that overlap apply in order', async () => {
  const {surface, view, host, errors} = open('import core; widget root = Text(text: args.n);');
  for (let n = 0; n < 50; n += 1) {
    surface.setArguments({n});
    view.render();
  }
  await settled();
  assert.equal(host.root.props.text, 49);
  assert.deepEqual(errors, []);
});

test('templates see which platform it is', async () => {
  const {view, host} = open('import core; widget root = Text(text: media.platform);');
  view.render();
  await settled();
  assert.equal(host.root.props.text, 'android');
});

test('a wrong template and wrong input are reported', async () => {
  const {added, surface, view, errors} = open('widget = ;');
  await assert.rejects(added, /line 1/);
  surface.setArguments([1]);
  view.render();
  // A tap on something that is gone is no mistake.
  view.fire(99);
  await settled();
  const messages = errors.map(error => error.message);
  assert.deepEqual(messages, ['Expected a JSON object', 'root is not a widget visible from main.']);
});

test('nothing arrives after dispose', async () => {
  const {surface, view, host} = open('import core; widget root = Text(text: "late");');
  view.render();
  surface.dispose();
  view.render();
  await settled();
  assert.equal(host.root, undefined);
});

test('a list gets its rows later, through onChange', async () => {
  const {surface, view, host} = open(
    'import core; widget root = LazyList(items: data.items, builder: (item) => Text(text: item.name));',
  );
  surface.setData({items: [{id: 'a', name: 'Ada'}]});
  view.render();
  await settled();
  const {builder, items} = host.root.props;
  const seen = [];
  builder.onChange = (key, row) => seen.push([key, row.props.text]);
  assert.equal(builder.build('a', items[0]), undefined);
  await settled();
  assert.deepEqual(seen, [['a', 'Ada']]);
});

test('a library with limits reads only its own data', async () => {
  const {surface, view, host, errors} = open(
    'import core; import weather; widget root = weather::Card();',
    {
      prepare: engine => {
        const card = 'import core; export widget Card = Text(text: data.account);';
        engine.addLibrary('weather', card);
        engine.limitLibrary('weather', {data: ['weather'], imports: ['core']});
      },
    },
  );
  surface.setData({weather: 'sunny', account: '$ 90'});
  view.render();
  await settled();
  assert.equal(host.root.type, 'craft::Error');
  assert.match(errors[0].message, /weather may not read data.account/);
});
