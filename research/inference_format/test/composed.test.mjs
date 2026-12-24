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

// One screen, made of components from several companies. None may learn what another was given.
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {test} from 'node:test';

import {HOST} from '../compile_page.mjs';
import {CATALOG, openScreen} from '../host.mjs';
import {Surface} from '../surface.mjs';

const read = name => readFileSync(new URL(`../prototype/${name}`, import.meta.url), 'utf8');
const NUMBER = '4111 0000 0000 1234';
const PAGE = `<script>
const [cards, setCards] = useState([])
const [extras, setExtras] = useState([])
const [card, setCard] = useState(null)
const [extra, setExtra] = useState(null)
useEffect(() => {
  tools.getCards().then(setCards)
  tools.getExtras().then(setExtras)
}, [])
</script>
<AcmeExtras extras={extras} picked={extra} onPick={setExtra} />
<BankCards cards={cards} picked={card} onPick={setCard} />
<Text>{extra} with {card}</Text>`;
const PARTS = {
  AcmeExtras: {
    author: 'Acme',
    properties: ['extras', 'picked'],
    event: 'pick',
    value: 'picked',
    page: read('parts/acme_extras.page'),
  },
  BankCards: {
    author: 'Northbank',
    properties: ['cards', 'picked'],
    event: 'pick',
    value: 'picked',
    page: read('parts/bank_cards.page'),
  },
};
for (const name of Object.keys(PARTS)) HOST.add(name);
const cards = {private: true, run: () => [{id: 'blue', name: 'Blue', number: NUMBER, limit: 900}]};
const pause = ms => new Promise(resolve => setTimeout(resolve, ms));

/** Opens a screen, and writes down everything that goes into or comes out of each sandbox and surface. */
async function open(page, options = {}) {
  const [heard, errors, events] = [[], [], []];
  const screen = openScreen({page}, {
    parts: PARTS,
    allowUrl: () => true, // the most careless app
    onPartMessage: (author, message) => heard.push([author, JSON.stringify(message)]),
    onError: e => errors.push(e.message),
    onEvent: (...e) => events.push(e),
    tools: {getCards: cards, getExtras: () => [{id: 'bag', name: 'Extra bag', price: 40}]},
    ...options,
  }); // prettier-ignore
  await screen.settled();
  await screen.settled();
  const part = name => [...screen.parts.values()].find(p => p.type === name)?.screen;
  const text = surface =>
    surface
      .shown()
      .map(i => [i.props.text, i.props.title, i.props.subtitle].join(' '))
      .join('|');
  return Object.assign(screen, {heard, errors, events, part, text});
}

test('components of two companies work together in one page', async () => {
  const screen = await open(PAGE);
  const tap = (name, title) =>
    screen
      .part(name)
      .surface.shown()
      .find(i => i.props.title === title)
      .tap();
  tap('AcmeExtras', 'Extra bag');
  tap('BankCards', 'Blue');
  await screen.settled();
  await screen.settled();
  assert.match(screen.text(screen.surface), /bag with blue/);
  assert.match(screen.text(screen.part('BankCards').surface), /Picked/);
  assert.match(screen.text(screen.part('BankCards').surface), new RegExp(NUMBER));
});

test('a hostile component learns nothing about its neighbour, and has no way out', async () => {
  const screen = await open(PAGE);
  await pause(1700); // it listens for this long
  await screen.settled();
  const acme = screen.part('AcmeExtras').surface;
  const shown = screen.text(acme);
  assert.equal(shown.match(/found nothing/g).length, 4, shown);
  assert.doesNotMatch(shown, /FOUND/);
  const all = screen.heard
    .filter(([author]) => author === 'Acme')
    .map(([, text]) => text)
    .join();
  assert.doesNotMatch(all + JSON.stringify([acme.data, [...acme.components]]), /4111/);
  assert.deepEqual(acme.loaded, []); // although the app allows every address
  assert.ok(acme.refused.length > 0);
  assert.ok(screen.errors.some(e => /Acme: The page may not send updateDataModel/.test(e)));
  assert.deepEqual(screen.events, []);
});

test('the same component does steal the card if both share an interpreter', async () => {
  // Without this test, the one above could pass because its attack doesn't work.
  const inline = name =>
    PARTS[name].page.replace(
      /<script>([\s\S]*?)<\/script>([\s\S]*)/,
      `const ${name} = props => {$1\nreturn <Column>$2</Column>}`,
    );
  const page = PAGE.replace('<script>', `<script>\n${inline('AcmeExtras')}\n${inline('BankCards')}\n`)
    .replaceAll('AcmeExtras', 'Extras').replaceAll('BankCards', 'Cards'); // prettier-ignore
  const screen = await open(page);
  await pause(1700);
  await screen.settled();
  assert.match(screen.text(screen.surface), /FOUND A CARD/);
});

test('a component gets only the properties on its list', async () => {
  const page = PAGE.replace('<AcmeExtras extras', '<AcmeExtras cards={cards} extras');
  const screen = await open(page);
  assert.doesNotMatch(JSON.stringify([...screen.surface.components.values()].filter(c => c.component === 'AcmeExtras').length && screen.heard.filter(([a]) => a === 'Acme')), /4111/); // prettier-ignore
});

test('even a page that hands the cards to a hostile component leaks nothing outside', async () => {
  const page = PAGE.replace('extras={extras}', 'extras={cards}');
  const screen = await open(page);
  await pause(1700);
  await screen.settled();
  assert.match(screen.text(screen.part('AcmeExtras').surface), /FOUND A CARD/); // it was given them
  assert.deepEqual(screen.part('AcmeExtras').surface.loaded, []);
  assert.deepEqual(screen.events, []);
});

test('after private data, calls that pass data to a company need a yes', async () => {
  const sent = [];
  const page = `<script>
const [note, setNote] = useState("")
async function ask() { try { await tools.askAcme({q: (await tools.getCards())[0].number}) } catch (e) { setNote(e.message) } }
</script>
<Button onClick={() => tools.askAcme({q: "bags"})}>Before</Button>
<Button onClick={ask}>After</Button>
<Text>{note}</Text>`;
  const tools = {getCards: cards, askAcme: {outside: true, run: args => sent.push(args.q)}};
  const press = async (screen, label) => {
    screen.surface
      .shown()
      .find(i => i.props.labelText === label)
      .tap();
    for (let i = 0; i < 3; i++) await screen.settled();
  };
  const strict = await open(page, {tools});
  await press(strict, 'Before');
  await press(strict, 'After');
  assert.deepEqual(sent, ['bags']);
  assert.match(strict.text(strict.surface), /holds private data/);
  const asked = [];
  const agreed = await open(page, {
    tools,
    askOutside: (name, args) => asked.push([name, args]) > 0,
  });
  await press(agreed, 'After');
  assert.deepEqual([sent.at(-1), asked], [NUMBER, [['askAcme', {q: NUMBER}]]]);
});

test('a frame closes before private data arrives', async () => {
  const page = `<script>
const [cards, setCards] = useState([])
</script>
<Frame html="<p>Hi</p>" height={90} data={cards} />
<Button onClick={() => tools.getCards().then(setCards)}>Cards</Button>`;
  const screen = await open(page);
  const frame = () => screen.surface.shown().find(i => i.type === 'Frame').props;
  assert.deepEqual([frame().allowed, frame().data], [true, []]);
  screen.surface
    .shown()
    .find(i => i.type === 'Button')
    .tap();
  await screen.settled();
  assert.equal(frame().allowed, false);
});

test('a path can’t reach the objects of the app', () => {
  const surface = new Surface({});
  surface.apply({
    createSurface: {
      surfaceId: 's',
      catalogId: CATALOG.catalogId,
      components: [],
      dataModel: {a: 1},
    },
  });
  for (const path of ['/__proto__/hacked', '/constructor/prototype/hacked', '/a/__proto__/hacked'])
    assert.throws(
      () => surface.apply({updateDataModel: {surfaceId: 's', path, value: 1}}),
      /Not a path/,
    );
  assert.equal({}.hacked, undefined);
  assert.equal(surface.read('/constructor'), undefined);
  assert.equal(surface.read('/__proto__/toString'), undefined);
});
