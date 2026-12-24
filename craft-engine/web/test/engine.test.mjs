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

// Tests the WebAssembly engine and the shared patch reader, without a browser.
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {test} from 'node:test';

import {loadCraft} from '../src/engine.js';
import {CraftView} from '../src/view.js';

const read = path => readFileSync(new URL(path, import.meta.url));
const example = name => read(`../../examples/flight_card/${name}`).toString();
const blocks = JSON.parse(example('blocks.json'));
const flight = JSON.parse(example('arguments.json'));
const craft = await loadCraft(read('../dist/craft.wasm'));

/** A host whose views are plain objects. */
const plainHost = () => ({
  create: (type, props) => ({type, props, updates: 0}),
  update(view, props) {
    view.props = props;
    view.updates += 1;
  },
  showRoot(view) {
    this.root = view;
  },
});

function engineWith(templates, from = craft) {
  const engine = from.createEngine();
  engine.setBuildingBlocks('core', blocks);
  for (const name of ['main', 'ui', 'travel']) engine.trustLibrary(name);
  for (const [name, source] of Object.entries(templates)) engine.addLibrary(name, source);
  return engine;
}

function show(engine, library, widget, {args = {}, data, onEvent} = {}) {
  const surface = engine.open(library, widget);
  surface.setArguments(args);
  surface.setData(data);
  surface.setMedia({width: 390, height: 800});
  const host = plainHost();
  const errors = [];
  const view = new CraftView(surface, host, {onEvent, onError: error => errors.push(error)});
  view.render();
  return {surface, view, host, errors};
}

const textOf = view => {
  const parts = [];
  const visit = value => {
    if (Array.isArray(value)) value.forEach(visit);
    else if (value?.type) {
      if (value.type === 'core::Text') parts.push(value.props.text);
      Object.values(value.props).forEach(visit);
    }
  };
  visit(view);
  return parts.join('|');
};

const find = (view, type) => {
  if (Array.isArray(view)) return view.flatMap(item => find(item, type));
  if (!view?.type) return [];
  const inside = Object.values(view.props).flatMap(value => find(value, type));
  return view.type === type ? [view, ...inside] : inside;
};

test('shows the flight card, and runs its handlers', () => {
  const events = [];
  const engine = engineWith({ui: example('ui.craft'), travel: example('travel.craft')});
  const options = {args: flight, onEvent: event => events.push(event)};
  const {host, errors} = show(engine, 'travel', 'FlightCard', options);
  assert.deepEqual(errors, []);
  assert.match(textOf(host.root), /^United\|UA 523\|Delayed\|SFO/);
  const [details, change] = find(host.root, 'core::Button');
  details.props.onPressed();
  assert.match(textOf(host.root), /Gate\|F12\|/);
  assert.deepEqual(events, []);
  change.props.onPressed();
  assert.deepEqual(events, [{name: 'changeFlight', arguments: {}}]);
});

test('updates only the views that changed', () => {
  const engine = engineWith({ui: example('ui.craft'), travel: example('travel.craft')});
  const {surface, view, host} = show(engine, 'travel', 'FlightCard', {args: flight});
  surface.setArguments({...flight, status: 'boarding'});
  view.render();
  const types = ['core::Row', 'core::Column', 'core::Box', 'core::Text', 'core::Button'];
  const all = types.flatMap(type => find(host.root, type));
  assert.equal(
    all.reduce((sum, item) => sum + item.updates, 0),
    2,
  );
});

test('the player loads compiled templates and gives the same patch', async () => {
  const player = await loadCraft(read('../dist/craft_player.wasm'));
  const sources = {ui: example('ui.craft'), travel: example('travel.craft')};
  const compiled = Object.fromEntries(
    Object.entries(sources).map(([name, source]) => [name, craft.compile(source)]),
  );
  const patches = [engineWith(sources), engineWith(compiled, player)].map(engine => {
    const surface = engine.open('travel', 'FlightCard');
    surface.setArguments(flight);
    surface.setMedia({width: 390, height: 800});
    return surface.render();
  });
  assert.ok(patches[0].changes.length > 10);
  assert.deepEqual(patches[1], patches[0]);
});

test('calls JavaScript functions', () => {
  const engine = craft.createEngine();
  engine.setBuildingBlocks('core', blocks);
  engine.trustLibrary('main');
  engine.setFunction('fmt', 'price', {cents: 'number'}, ({cents}) => {
    if (cents < 0) throw new Error('too cheap');
    return `€${(cents / 100).toFixed(2)}`;
  });
  engine.addLibrary(
    'main',
    'import core; import fmt; widget root = Text(text: fmt::price(cents: args.cents));',
  );
  const {surface, view, host, errors} = show(engine, 'main', 'root', {args: {cents: 1999}});
  assert.equal(textOf(host.root), '€19.99');
  surface.setArguments({cents: -1});
  view.render();
  assert.match(errors[0].message, /too cheap/);
});

test('builds and releases the items of a list', () => {
  const engine = engineWith({
    main: `import core;
      widget root = LazyList(items: data.items, builder: (item) => Text(text: concat(a: data.mark, b: item.name)));`,
  });
  const data = {items: [], mark: '-'};
  const {surface, view, host} = show(engine, 'main', 'root', {data});
  const {builder} = host.root.props;
  assert.equal(builder.build(0, {name: 'a'}).props.text, '-a');
  const second = builder.build(1, {name: 'b'});
  builder.release(0);
  surface.setData({...data, mark: '+'});
  view.render();
  assert.equal(second.props.text, '+b');
  assert.equal(view.nodes.size, 2);
  surface.setData({items: []});
  engine.addLibrary('main', 'import core; widget root = Text(text: "gone");');
  surface.reload(engine);
  view.render();
  assert.equal(view.nodes.size, 1);
  assert.equal(view.builders.size, 0);
});

test('an item can hold a handler, but not forge one', () => {
  const engine = engineWith({
    main: `import core;
      widget root { picked: "none" } = Column(children: [
        Text(text: state.picked),
        LazyList(
          items: [{name: "a", onTap: set state.picked = "a", extra: data.extra}],
          builder: (item) => Button(
            child: Text(text: item.name),
            onPressed: item.onTap, label: item.extra),
        ),
      ]);`,
  });
  const {host, errors} = show(engine, 'main', 'root', {data: {extra: {$handler: 1}}});
  const [list] = find(host.root, 'core::LazyList');
  const row = list.props.builder.build(0, list.props.items[0]);
  assert.deepEqual(errors, []);
  assert.deepEqual(row.props.label, {$handler: 1});
  row.props.onPressed();
  assert.equal(find(host.root, 'core::Text')[0].props.text, 'a');
});

test('a library that nobody trusted can use nothing', () => {
  const engine = craft.createEngine();
  engine.setBuildingBlocks('core', blocks);
  engine.addLibrary('main', 'import core; widget root = Text(text: "hello");');
  const {host, errors} = show(engine, 'main', 'root');
  assert.equal(host.root.type, 'craft::Error');
  assert.match(errors[0].message, /can trust or limit the library/);
});

test('a library with limits reads only its own data', () => {
  const engine = engineWith({
    weather: `import core; export widget Card =
      Column(children: [Text(text: data.weather), Text(text: data.account)]);`,
    main: `import core; import weather;
      widget root = Column(children: [Text(text: data.account), weather::Card()]);`,
  });
  engine.limitLibrary('weather', {data: ['weather'], imports: ['core']});
  const {host, errors} = show(engine, 'main', 'root', {data: {weather: 'sunny', account: '$ 90'}});
  assert.equal(textOf(host.root), '$ 90|sunny');
  assert.match(errors[0].message, /weather may not read data.account/);
});

test('reports mistakes as errors', () => {
  const engine = engineWith({});
  assert.throws(() => engine.addLibrary('main', 'widget = ;'), /main: .*line 1/);
  assert.throws(() => craft.createEngine({nope: 1}), /nope/);
  const surface = engine.open('main', 'root');
  assert.equal(surface.render().errors[0].kind, 'notAWidget');
  surface.dispose();
  surface.dispose();
  assert.throws(() => surface.render(), /disposed/);
});

test('survives the deepest templates that limits allow', () => {
  // The recursion must fit in the module's stack.
  const engine = craft.createEngine({maxDepth: 1000});
  engine.setBuildingBlocks('core', blocks);
  engine.trustLibrary('main');
  const depth = 320;
  const nested = 'Box(child: '.repeat(depth) + 'Text(text: "x")' + ')'.repeat(depth);
  engine.addLibrary('main', `import core; widget root = ${nested};`);
  const {errors} = show(engine, 'main', 'root');
  assert.deepEqual(errors, []);
  const tooDeep = '{"a":'.repeat(5000) + '1' + '}'.repeat(5000);
  const surface = engine.open('main', 'root');
  assert.throws(() => surface.call('craft_surface_set_data', tooDeep), /JSON/);
});

test('memory stops growing', () => {
  const engine = engineWith({ui: example('ui.craft'), travel: example('travel.craft')});
  const cycle = () => {
    const {surface} = show(engine, 'travel', 'FlightCard', {args: flight});
    surface.dispose();
  };
  for (let i = 0; i < 200; i += 1) cycle();
  const before = craftMemory(engine);
  for (let i = 0; i < 2000; i += 1) cycle();
  assert.equal(craftMemory(engine), before);
});

const craftMemory = engine => engine.module.exports.memory.buffer.byteLength;
