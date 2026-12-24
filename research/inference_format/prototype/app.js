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

import {HOST} from '../compile_page.mjs';
import {openScreen} from '../open_screen.mjs';
import {urlPolicy} from '../policy.mjs';
import runtime from '../runtime.js?raw';
import scriptRuntime from '../script_runtime.js?raw';
import guide from '../writing/page_guide.md?raw';
import {attacks} from './attacks.js';
import added from './components.json';
import {craftComponent, craftEngine, SOURCES} from './craft_components.js';
import {mountSurface, partComponent} from './dom_surface.js';
import {frame} from './frame.js';
import {CONFIRM, CRAFT, PARTS, REQUESTS, TOOLS} from './requests.js';
import {workerSandbox} from './worker_sandbox.js';

const FOUNDATION = 'Column Row Icon Image Text Badge Banner Button ButtonGroup IconButton SegmentedButton Card Checkbox Chips Datepicker Timepicker Dialog Divider List OptionSelector ProgressIndicator RadioButton Search Slider Switch TextField'; // prettier-ignore
for (const name of [
  ...FOUNDATION.split(' '),
  ...Object.keys(added.components),
  ...Object.keys(PARTS),
])
  HOST.add(name);
const $ = id => document.getElementById(id);
const make = (tag, className, ...inside) => {
  const element = document.createElement(tag);
  if (className) element.className = className;
  element.append(...inside);
  return element;
};
const get = async name => {
  const response = await fetch(name);
  if (!response.ok) throw new Error(`${name}: ${response.status}`);
  return response;
};

const [source, wasm, craftWasm] = await Promise.all([
  get('worker.js').then(r => r.text()),
  get('quickjs.wasm').then(r => r.arrayBuffer()),
  get('craft.wasm').then(r => r.arrayBuffer()),
]);
const {craft, engine, blocks} = await craftEngine(craftWasm);
let onSandboxTime = () => {};
const env = {
  catalogId: 'https://a2ui.org/specification/v1_0/catalogs/foundation/v0_1/catalog.json',
  values: added.values,
  runtime,
  scriptRuntime,
  sandbox: workerSandbox({source, wasm, onTime: ms => onSandboxTime(ms)}),
};

let current;
function show(request) {
  current?.view.dispose();
  current?.screen.close();
  const log = [];
  const drawn = new Map();
  const times = {sandbox: [], craft: []};
  $('confirm').hidden = true;
  $('problem').textContent = '';
  const policy = urlPolicy();
  let view;
  let screen; // openScreen already calls onChange
  screen = openScreen(
    {page: request.page, messages: request.messages},
    {
      env,
      parts: PARTS,
      tools: policy.tools(TOOLS),
      allowUrl: policy.allowUrl,
      onMessage: message => log.push(message),
      onChange: () => (view?.update(), trace()),
      onEvent: (name, data) => confirm(name, data),
      onError: error => ($('problem').textContent = error.message),
    },
  );
  // A tap may change the data without a message, for example with setValue.
  const act = screen.surface.onData;
  screen.surface.onData = data => (act?.(data), view?.update());
  onSandboxTime = ms => (times.sandbox.push(ms), trace());
  const components = {Frame: frame};
  for (const [name, {library}] of Object.entries(CRAFT))
    components[name] = craftComponent(engine, library, name, {
      onError: error => ($('problem').textContent = error.message),
      onTime: (_, ms) => (times.craft.push(ms), trace()),
    });
  for (const [name, {author}] of Object.entries(PARTS))
    components[name] = partComponent(author, key => screen.parts.get(key));
  $('bubble').textContent = request.ask;
  view = mountSurface($('screen'), screen.surface, components);
  current = {request, screen, view};

  function trace() {
    if (!screen || current?.screen !== screen) return;
    drawn.clear();
    for (const {component} of screen.surface.components.values())
      drawn.set(component, (drawn.get(component) ?? 0) + 1);
    const craft = Object.keys(CRAFT).filter(name => drawn.has(name));
    const plain = [...drawn]
      .filter(([name]) => !added.components[name] && !PARTS[name])
      .reduce((n, [, c]) => n + c, 0);
    const ms = list => (list.length ? `${list.at(-1).toFixed(1)} ms` : '');
    $('messages').replaceChildren(...log.slice(-40).map(entry));
    $('count').textContent = `${log.length} ${log.length === 1 ? 'message' : 'messages'}`;
    $('sandboxText').textContent = request.page
      ? `QuickJS in WebAssembly, in a worker. The worker is in a hidden iframe with its own origin, which shows nothing. ${times.sandbox.length ? `Start: ${times.sandbox[0].toFixed(0)} ms. Last run: ${ms(times.sandbox)}.` : 'Starting.'}`
      : request.level === 'express'
        ? 'The Express compiler did this before the screen was sent. There is no code, so no sandbox is needed.'
        : 'A template is A2UI already. There is no code, so no sandbox is needed.';
    $('sandboxTitle').textContent = request.page
      ? 'The code was sent. A sandbox runs it, which gives A2UI JSON'
      : 'A2UI JSON was sent';
    const calls = log.flatMap(m => m.callRendererFunction?.callFunction['@call'] ?? []);
    $('bridge').textContent = calls.length
      ? `Called so far: ${[...new Set(calls)].map(name => `${name}()`).join(', ')}. The sandbox asks for a function by name, and the app runs it only if it is on the list.`
      : 'This screen has called none so far. A button can also send an event to the app, which asks before it acts.';
    $('safe').textContent = [
      request.page
        ? 'The code has no network, and can only call functions on the app’s list.'
        : 'This screen has no code.',
      'The app checks the address of each image and link.',
      drawn.has('Frame') && 'The iframe is cut off from the network, and closes if private data comes in.',
      craft.length > 0 && 'The Craft component can read only what it is given, and has no way to send it.',
      Object.keys(PARTS).some(name => drawn.has(name)) && 'The components of the two companies run apart, so neither can read the other.',
    ].filter(Boolean).join(' '); // prettier-ignore
    $('drawn').replaceChildren(
      make('li', '', `${plain} from the foundation catalog, drawn as native HTML elements`),
      ...craft.map(name => make('li', 'craftItem', `${name}, a Craft component, run by the Rust engine${times.craft.length ? ` in ${ms(times.craft)}` : ''}`)), // prettier-ignore
      ...Object.keys(PARTS).filter(name => drawn.has(name)).map(name => make('li', 'partItem', `${name}, from ${PARTS[name].author}: its own worker, interpreter and A2UI surface`)), // prettier-ignore
      ...(drawn.has('Frame')
        ? [
            make(
              'li',
              'frameItem',
              '1 generated iframe, for the globe: HTML that the model wrote, with its own origin and no network',
            ),
          ]
        : []),
    );
    $('before').replaceChildren(...made(request, drawn));
    $('who').replaceChildren(...sees(request, screen, drawn));
  }
  $('why').textContent = request.why ?? 'This form always writes a page in code mode.';
  $('level').replaceChildren(...levels(request));
  $('writtenLabel').textContent = request.label;
  $('size').textContent = TOKENS[request.id]
    ? `${TOKENS[request.id].toLocaleString('en-US')} tokens`
    : '';
  $('written').replaceChildren(...written(request.source.trim()));
  $('written').className = request.level === 'code' ? 'isCode' : 'isData';
  for (const button of document.querySelectorAll('#asks button, #companies button'))
    button.setAttribute('aria-pressed', button.dataset.id === request.id);
  trace();
}

const mark = text => make('span', 'made', text);
/** Where each component on the screen came from. Only a generated iframe can be new. */
function made(request, drawn) {
  const items = [make('li', '', mark('Build'), 'The foundation catalog: native controls that ship with the app.')]; // prettier-ignore
  for (const [name, {author, why}] of Object.entries(CRAFT)) {
    if (!drawn.has(name)) continue;
    const text = SOURCES[name].slice(SOURCES[name].indexOf('import core'));
    items.push(make('li', '', mark('Build'), make('b', '', name), `, a Craft component. ${author} added it to the catalog, because ${why}. The screen below only names it.`, make('details', '', make('summary', '', `Craft source that ${name} is in`), make('pre', 'isCode', text)))); // prettier-ignore
  }
  for (const [name, {author, page}] of Object.entries(PARTS))
    if (drawn.has(name))
      items.push(make('li', '', mark('Build'), make('b', '', name), `, a component that ${author} wrote as a page. It is not Craft.`, make('details', '', make('summary', '', `Source of ${name}`), make('pre', 'isCode', page.trim())))); // prettier-ignore
  if (drawn.has('Frame'))
    items.push(
      request.level === 'template'
        ? make('li', '', mark('Build'), make('b', '', 'Generated iframe'), ', for a globe that no component can draw. A model wrote its HTML once, and it was saved with the template. Only the data is new.') // prettier-ignore
        : make('li', '', make('span', 'made now', 'Run'), make('b', '', 'Generated iframe'), ', for a globe that no component can draw. The model writes its HTML together with the screen.'), // prettier-ignore
    );
  return items;
}

/** The source, with the HTML of a generated iframe set apart from the screen around it. */
function written(source) {
  const [, before, html, after] =
    source.match(/^([\s\S]*?Frame\(html=r""")([\s\S]*?)("""[\s\S]*)$/) ??
    source.match(/^([\s\S]*?<html name="\w+">)([\s\S]*?)(<\/html>[\s\S]*)$/) ??
    [];
  if (!html) return [source];
  const lines = html.trim().split('\n').length;
  const block = make('details', 'iframeCode', make('summary', '', `HTML of the generated iframe (${lines} lines)`), html.trim()); // prettier-ignore
  return [before, block, after];
}

/** On a narrow screen, each cell shows its column's name. */
function labelled(names, row) {
  names.forEach((name, i) => name && row.cells[i].setAttribute('data-h', name));
  return row;
}

/** For each piece of the screen: who wrote it, what it was given, and what it can reach. */
function sees({page, level}, screen, drawn) {
  const row = (...cells) => labelled(['', 'Written by', 'Is given', 'Can reach'], make('tr', '', ...cells.map(text => make('td', '', text)))); // prettier-ignore
  const rows = [];
  if (page)
    rows.push(
      row(
        'The page',
        'The model',
        'Answers of the tools it calls',
        'Tools on the app’s list. No network',
      ),
    );
  else
    rows.push(
      row(
        'The screen',
        level === 'template' ? 'The app’s team' : 'The model',
        'Its own data model',
        'No code, so nothing',
      ),
    );
  const seen = new Set();
  for (const {type, author, text} of screen.parts.values()) {
    seen.add(type);
    rows.push(
      row(
        type,
        author,
        `Only: ${Object.keys(JSON.parse(text)).join(', ')}`,
        'Nothing. One value goes back to the page',
      ),
    );
  }
  for (const [
    name,
    given,
    back,
  ] of [['BoardingPass', 'pass', ''], ['TripBalances', 'people', ''], ['AcmeSeatMap', 'seats, picked', '. One value goes back to the page']]) // prettier-ignore
    if (drawn.has(name))
      rows.push(row(name, CRAFT[name].author, `Only: ${given}`, `Nothing${back}`));
  if (drawn.has('Frame'))
    rows.push(
      row(
        'Generated iframe',
        'The model',
        'Only: data',
        'Nothing. It closes if private data comes in',
      ),
    );
  return rows;
}

const NAMES = {
  template: 'Pick: decision model',
  express: 'Write, without logic: A2UI Express',
  code: 'Write, with logic: code mode',
};
function levels({level, odds, pick}) {
  const rows = Object.entries(NAMES).map(([key, name]) => {
    const share = odds?.[key] ?? (key === level ? 1 : 0);
    const bar = make('i');
    bar.style.width = `${share * 100}%`;
    const row = make('div', key === level ? 'odds on' : 'odds', make('span', '', name), make('div', '', bar), make('span', '', odds ? `${Math.round(share * 100)}%` : '')); // prettier-ignore
    return row;
  });
  const note = pick ? `Then: which template? ${pick}.` : '';
  if (!odds)
    return [
      make(
        'p',
        '',
        'This request was not in the recorded routing test. The way was picked by hand.',
      ),
    ];
  return [...rows, ...(note ? [make('p', '', note)] : [])];
}
function entry(message) {
  const kind = Object.keys(message).find(k => k !== 'version');
  const body = message[kind];
  const about =
    kind === 'updateDataModel' ? body.path
    : kind === 'callRendererFunction' ? `${body.callFunction['@call']}()`
    : `${body.components.length} ${body.components.length === 1 ? 'component' : 'components'}`; // prettier-ignore
  return make('details', '', make('summary', '', make('b', '', kind), ` ${about}`), make('pre', 'isData', JSON.stringify(message, null, 1).slice(0, 6000))); // prettier-ignore
}

/** The app draws this itself, above the screen, and works out the amounts from its own data. */
function confirm(name, data) {
  const [title, text] = Object.hasOwn(CONFIRM, name) ? CONFIRM[name](data) : [`The screen sent “${name}”`, JSON.stringify(data)]; // prettier-ignore
  $('confirmTitle').textContent = title;
  $('confirmText').textContent = text;
  $('confirm').hidden = false;
  $('yes').focus();
}
$('yes').onclick = $('no').onclick = () => ($('confirm').hidden = true);

const USES = {
  foundation: 'Foundation components only',
  craft: 'With a Craft component',
  iframe: 'With a generated iframe',
};
const ask = request => {
  const button = make('button', '', request.ask);
  button.dataset.id = request.id;
  button.onclick = () => show(request);
  return button;
};
$('asks').tBodies[0].replaceChildren(
  ...Object.entries(NAMES).map(([level, name]) => {
    const cells = Object.keys(USES).map(uses => {
      const found = REQUESTS.filter(r => r.level === level && r.uses === uses);
      return make('td', '', ...found.map(ask));
    });
    return labelled(['', ...Object.values(USES)], make('tr', '', make('td', '', make('b', '', name)), ...cells)); // prettier-ignore
  }),
);
$('companies').append(ask(REQUESTS.find(r => r.uses === 'companies')));
show(REQUESTS.find(r => r.id === 'split'));

const list = attacks({
  open: (what, options) => openScreen(what, {env, ...options}),
  engine: () => {
    const own = craft.createEngine();
    own.setBuildingBlocks('core', blocks);
    return own;
  },
  parts: PARTS,
});
$('attacks').replaceChildren(
  ...list.map(({id, what, how}) => {
    const row = make(
      'tr',
      '',
      make('td', '', what),
      make('td', '', how),
      make('td', 'result', '–'),
      make('td', 'result', '–'),
    );
    row.id = `attack-${id}`;
    return labelled(['', 'Protection', 'Protection off', 'Protection on'], row);
  }),
);
$('run').onclick = async () => {
  $('run').disabled = true;
  for (const {id, off, on} of list) {
    const cells = $(`attack-${id}`).cells;
    for (const [cell, attack] of [
      [cells[2], off],
      [cells[3], on],
    ]) {
      cell.textContent = 'Running';
      try {
        cell.textContent = (await attack()) ?? 'No answer';
      } catch (error) {
        cell.textContent = error.message;
      }
      cell.classList.add(cell === cells[2] ? 'got' : 'held');
    }
  }
  $('run').disabled = false;
};

// Requests of the reader's own, where the page may ask a model.
const sample = await globalThis.claude?.use?.('sample');
if (sample) {
  $('own').hidden = false;
  $('own').onsubmit = async event => {
    event.preventDefault();
    const ask = $('ask').value.trim();
    if (!ask) return;
    $('go').disabled = true;
    const say = text => ($('state').textContent = text);
    try {
      say('Choosing the way');
      const answer = await sample.json(
        `Answer about a request for an app screen. Give only JSON: {"template": p, "express": p, "code": p}, probabilities that add up to 1.
template: a ready screen for the status of a booked flight shows all that is asked.
express: text, inputs and buttons. A tap sets one value. Values are worked out with arithmetic, comparisons and sums, or can be listed ahead of time.
code: something that a formula can't do: adding to or removing from a list, sorting or filtering, several steps on one tap, timers, or a calculation with loops.
Request: ${JSON.stringify(ask)}`,
        {modelTier: 'quick'},
      );
      const odds = Object.fromEntries(
        Object.keys(NAMES).map(k => [k, Math.min(1, Math.max(0, Number(answer?.[k]) || 0))]),
      );
      const best = Object.keys(odds).reduce((a, b) => (odds[b] > odds[a] ? b : a));
      say('Writing the page');
      const {text} = await sample(
        `${guide}\n\n# Task\n\nWrite one page for this request. No tools exist here, so make up believable data where it is needed. Answer with the page only, without a code fence.\n\nRequest: ${ask}`,
        {
          onText: ({text}) =>
            ($('state').textContent = `Writing the page: ${text.length} characters`),
        },
      );
      const page = text.replace(/^\s*```\w*\n|\n```\s*$/g, '');
      show({id: 'own', ask, page, source: page, level: 'code', odds, label: `Written just now as a page. The way that was chosen: ${NAMES[best]}`}); // prettier-ignore
      say('');
      $('prototype').scrollIntoView();
    } catch (error) {
      say(error?.code === 'rate_limited' ? 'Too many requests. Try again later.' : `That did not work: ${error?.message ?? error}`); // prettier-ignore
    }
    $('go').disabled = false;
  };
}
