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

// Runs in Hermes: see hermes_test.cpp. The engine is the native one, and view.js and react.js are
// the web's.
import './environment.js';

import {act, createElement as h} from 'react';
import {create} from 'react-test-renderer';

import blocks from '../../examples/flight_card/blocks.json';
import feedSource from '../../examples/flight_card/feed.craft';
import flight from '../../examples/flight_card/arguments.json';
import travelSource from '../../examples/flight_card/travel.craft';
import uiSource from '../../examples/flight_card/ui.craft';
import {Craft} from '../../web/src/react.js';
import {CraftView} from '../../web/src/view.js';
import {loadCraft} from '../src/engine.js';

const craft = loadCraft(craftNative);
const media = {width: 390, height: 844};

const tests = [];
const test = (name, body) => tests.push([name, body]);

function equal(actual, expected) {
  const [a, b] = [JSON.stringify(actual), JSON.stringify(expected)];
  if (a !== b) throw new Error(`Got ${a}, not ${b}`);
}

function matches(text, pattern) {
  if (!pattern.test(text)) throw new Error(`${pattern} doesn't match ${text}`);
}

function throws(body, pattern) {
  let error;
  try {
    body();
  } catch (thrown) {
    error = thrown;
  }
  if (!(error instanceof Error)) throw new Error(`Nothing threw ${pattern}`);
  matches(error.message, pattern);
}

function engineWith(templates) {
  const engine = craft.createEngine();
  engine.setBuildingBlocks('core', blocks);
  for (const name of ['main', 'ui', 'travel', 'feed']) engine.trustLibrary(name);
  for (const [name, source] of Object.entries(templates)) engine.addLibrary(name, source);
  return engine;
}

const flightEngine = () => engineWith({ui: uiSource, travel: travelSource});

/** Shows a template with views that are plain objects. */
function show(surface, {args = {}, data, onEvent} = {}) {
  surface.setArguments(args);
  surface.setData(data);
  surface.setMedia(media);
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
  view.render();
  return {view, host, errors};
}

const find = (view, type) => {
  if (Array.isArray(view)) return view.flatMap(item => find(item, type));
  if (!view?.type) return [];
  const inside = Object.values(view.props).flatMap(value => find(value, type));
  return view.type === type ? [view, ...inside] : inside;
};

const textOf = view =>
  find(view, 'core::Text')
    .map(({props}) => props.text)
    .join('|');

test('a library with limits reads only its own data', () => {
  const engine = engineWith({
    weather: `import core; export widget Card =
      Column(children: [Text(text: data.weather), Text(text: data.account)]);`,
    main: `import core; import weather;
      widget root = Column(children: [Text(text: data.account), weather::Card()]);`,
  });
  engine.limitLibrary('weather', {data: ['weather'], imports: ['core']});
  const {host, errors} = show(engine.open('main', 'root'), {
    data: {weather: 'sunny', account: '$ 90'},
  });
  equal(textOf(host.root), '$ 90|sunny');
  matches(errors[0].message, /weather may not read data.account/);
});

test('shows the flight card, and runs its handlers', () => {
  const events = [];
  const surface = flightEngine().open('travel', 'FlightCard');
  const options = {args: flight, onEvent: event => events.push(event)};
  const {host, errors} = show(surface, options);
  equal(errors, []);
  matches(textOf(host.root), /^United\|UA 523\|Delayed\|SFO/);
  const [details, change] = find(host.root, 'core::Button');
  details.props.onPressed();
  matches(textOf(host.root), /Gate\|F12\|/);
  details.props.onPressed();
  equal(/Gate/.test(textOf(host.root)), false);
  equal(events, []);
  change.props.onPressed();
  equal(events, [{name: 'changeFlight', arguments: {}}]);
});

test('loads compiled templates', () => {
  const patches = [source => source, craft.compile].map(prepare => {
    const engine = engineWith({ui: prepare(uiSource), travel: prepare(travelSource)});
    const surface = engine.open('travel', 'FlightCard');
    surface.setArguments(flight);
    surface.setMedia(media);
    return surface.render();
  });
  equal(patches[1], patches[0]);
});

test('calls JavaScript functions', () => {
  const engine = engineWith({});
  engine.setFunction('fmt', 'price', {cents: 'number'}, ({cents}) => {
    if (cents < 0) throw new Error('too cheap');
    return `€${(cents / 100).toFixed(2)}`;
  });
  const source =
    'import core; import fmt; widget root = Text(text: fmt::price(cents: args.cents));';
  engine.addLibrary('main', source);
  const surface = engine.open('main', 'root');
  const {view, host, errors} = show(surface, {args: {cents: 1999}});
  equal(textOf(host.root), '€19.99');
  surface.setArguments({cents: -1});
  view.render();
  matches(errors[0].message, /too cheap/);
});

test('a host function can use other surfaces, but not the one that calls it', () => {
  const engine = engineWith({});
  let body;
  engine.setFunction('app', 'ask', {n: 'number'}, args => body(args));
  const source = 'import core; import app; widget root = Text(text: app::ask(n: args.n));';
  engine.addLibrary('main', source);
  const surface = engine.open('main', 'root');

  body = ({n}) => {
    if (n === 0) return 'innermost';
    const inner = engine.open('main', 'root');
    return `${n} ${textOf(show(inner, {args: {n: n - 1}}).host.root)}`;
  };
  equal(textOf(show(surface, {args: {n: 3}}).host.root), '3 2 1 innermost');

  for (const use of [() => surface.render(), () => surface.setData(1), () => surface.dispose()]) {
    body = use;
    const {errors} = show(surface, {args: {n: Math.random()}});
    matches(errors[0].message, /can't use the surface that calls it/);
  }
  // The template keeps what it needs of an engine that is gone.
  engine.dispose();
  body = () => 'still here';
  equal(textOf(show(surface, {args: {n: 9}}).host.root), 'still here');
});

test('builds and releases the items of a list', () => {
  const engine = engineWith({
    main: `import core;
      widget root = LazyList(items: data.items, builder: (item) => Text(text: item.name));`,
  });
  const {view, host} = show(engine.open('main', 'root'), {data: {items: []}});
  const {builder} = host.root.props;
  equal(builder.build(0, {name: 'a'}).props.text, 'a');
  equal(builder.build('k', {name: '日本 🛫'}).props.text, '日本 🛫');
  builder.release(0);
  equal(view.nodes.size, 2);
});

test('reports mistakes as errors', () => {
  const engine = engineWith({});
  throws(() => engine.addLibrary('main', 'widget = ;'), /main: .*line 1/);
  throws(() => engine.addLibrary('main', new Uint8Array([1, 2, 3])), /main: /);
  throws(() => craft.compile('widget = ;'), /line 1/);
  throws(() => craft.createEngine({nope: 1}), /nope/);
  const surface = engine.open('main', 'root');
  throws(() => surface.setArguments(undefined), /String/);
  throws(() => surface.setArguments([]), /JSON object/);
  throws(() => surface.fire(-1, {}), /not an id/);
  throws(() => craftNative.render(engine.handle, () => {}), /another type/);
  throws(() => craftNative.render(), /missing/);
  equal(surface.render().errors[0].kind, 'notAWidget');
  surface.dispose();
  surface.dispose();
  throws(() => surface.render(), /disposed/);
  engine.dispose();
  throws(() => engine.open('main', 'root'), /disposed/);
});

test('the deepest templates and data fit in the stack', () => {
  const nested = 'Box(child: '.repeat(90) + 'Text(text: "x")' + ')'.repeat(90);
  const engine = engineWith({main: `import core; widget root = ${nested};`});
  const surface = engine.open('main', 'root');
  equal(show(surface).errors, []);
  const tooDeep = '{"a":'.repeat(5000) + '1' + '}'.repeat(5000);
  throws(() => craftNative.setData(surface.handle, tooDeep), /JSON/);
});

test('frees surfaces that are dropped', () => {
  const engine = flightEngine();
  let kept = [];
  const open = count => {
    for (let i = 0; i < count; i += 1) {
      const surface = engine.open('travel', 'FlightCard');
      show(surface, {args: flight});
      kept.push(surface);
    }
  };
  open(100);
  kept = [];
  const before = nativeBytes();
  open(1000);
  const full = nativeBytes();
  equal(kept.length, 1000);
  kept = [];
  const after = nativeBytes();
  const [held, left] = [full - before, after - before].map(size => (size / 1024).toFixed(0));
  print(`  1,000 surfaces held ${held} KB; ${left} KB is left after they were dropped`);
  equal(full - before > 1000 * 1024, true);
  equal(after - before < (full - before) / 100, true);
});

/** Stand-ins for React Native's components, and the least that blocks need to do with them. */
const nativeBlocks = {
  'core::Row': ({children}) => h('View', {style: {flexDirection: 'row'}}, ...children),
  'core::Column': ({children}) => h('View', null, ...children),
  'core::Box': ({child}) => h('View', null, child),
  'core::Text': ({text}) => h('Text', null, String(text)),
  'core::Icon': ({name}) => h('Icon', {name}),
  'core::Divider': () => h('View'),
  'core::Button': ({child, onPressed}) => h('Pressable', {onPress: () => onPressed()}, child),
  'craft::Error': ({message}) => h('Text', null, message),
};

/** Mounts `react.js` in `engine`, and gives what is on screen. */
function mount(engine, library, widget, props) {
  const open = () => engine.open(library, widget);
  const element = extra => h(Craft, {open, blocks: nativeBlocks, media, ...props, ...extra});
  let tree;
  act(() => {
    tree = create(element());
  });
  return {tree, update: extra => act(() => tree.update(element(extra)))};
}

const shownText = tree =>
  tree.root
    .findAllByType('Text')
    .map(({props}) => props.children)
    .join('|');

test('react.js shows the flight card', () => {
  const events = [];
  const props = {args: flight, onEvent: event => events.push(event.name)};
  const {tree, update} = mount(flightEngine(), 'travel', 'FlightCard', props);
  matches(shownText(tree), /^United\|UA 523\|Delayed\|SFO/);
  const [details, change] = tree.root.findAllByType('Pressable');
  act(() => details.props.onPress());
  matches(shownText(tree), /Gate\|F12\|/);
  act(() => change.props.onPress());
  equal(events, ['changeFlight']);
  update({args: {...flight, status: 'boarding'}});
  matches(shownText(tree), /\|Boarding\|/);
  act(() => tree.unmount());
});

/** The median time of `body` in microseconds, once it is warm. */
function measure(body) {
  const run = ms => {
    const samples = [];
    const end = now() + ms;
    while (now() < end) {
      const start = now();
      body();
      samples.push((now() - start) * 1000);
    }
    return samples.sort((a, b) => a - b)[samples.length >> 1].toFixed(0);
  };
  run(500);
  return run(1000);
}

// The workload of crates/craft-core/examples/bench.rs: one flight of a feed changes its status.
test('times one status update', () => {
  const statuses = ['onTime', 'boarding', 'delayed', 'cancelled'];
  const flightAt = (i, status) => ({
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
  for (const count of [5, 50]) {
    const engine = engineWith({ui: uiSource, travel: travelSource, feed: feedSource});
    const surface = engine.open('feed', 'root');
    const flights = Array.from({length: count}, (_, i) => flightAt(i, 'onTime'));
    const args = {title: 'Flights', flights, onChange: {$onHost: 'change'}};
    const {view, errors} = show(surface, {args});
    equal(errors, []);
    let tick = 0;
    const update = render => () => {
      args.flights[3] = flightAt(3, statuses[++tick % 4]);
      surface.setArguments(args);
      render();
    };
    const engineOnly = measure(update(() => surface.render()));
    const withView = measure(update(() => view.render()));
    const input = measure(() => JSON.stringify(args));
    print(`  ${count} cards: engine ${engineOnly} µs, with view.js ${withView} µs`);
    print(`    of which JSON.stringify of the arguments ${input} µs`);
  }
  const surface = flightEngine().open('travel', 'FlightCard');
  const {view} = show(surface, {args: flight});
  let tick = 0;
  const one = measure(() => {
    surface.setArguments({...flight, status: statuses[++tick % 4]});
    view.render();
  });
  print(`  One card: ${one} µs with view.js`);
});

let failed = 0;
for (const [name, body] of tests) {
  try {
    body();
    print(`ok   ${name}`);
  } catch (error) {
    failed += 1;
    print(`FAIL ${name}\n${error.stack}`);
  }
}
print(`${tests.length - failed} of ${tests.length} tests passed`);
globalThis.passed = failed === 0;
