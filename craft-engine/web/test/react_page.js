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

// A page for the browser test: the flight card and a form, drawn with React.
import {createElement as h, useState} from 'react';
import {createRoot} from 'react-dom/client';

import {loadCraft} from '../src/engine.js';
import {Craft} from '../src/react.js';
import {reactDomBlocks} from '../src/react_dom_blocks.js';

const text = async name => (await fetch(`/examples/flight_card/${name}`)).text();
const craft = await loadCraft(fetch('/web/dist/craft.wasm'));
const engine = craft.createEngine();
engine.setBuildingBlocks('core', JSON.parse(await text('blocks.json')));
for (const name of ['ui', 'travel', 'form']) engine.trustLibrary(name);
engine.addLibrary('ui', await text('ui.craft'));
engine.addLibrary('travel', await text('travel.craft'));
engine.addLibrary(
  'form',
  `import core;
   widget Form { name: "" } = Column(children: [
     TextInput(label: "Name", value: state.name, onChanged: set state.name = event.value),
     Text(text: concat(a: "Hello ", b: state.name)),
     LazyList(items: data.items, builder: (item) => Text(text: item.name)),
   ]);`,
);

// Counts how often each block renders.
window.renders = {};
const counted = Object.fromEntries(
  Object.entries(reactDomBlocks).map(([type, Block]) => [
    type,
    props => {
      window.renders[type] = (window.renders[type] ?? 0) + 1;
      return Block(props);
    },
  ]),
);

window.events = [];

function Page({args}) {
  const [status, setStatus] = useState(args.status);
  const [width, setWidth] = useState(390);
  window.setStatus = setStatus;
  window.setWidth = setWidth;
  return h(
    'main',
    null,
    h(Craft, {
      open: () => engine.open('travel', 'FlightCard'),
      blocks: counted,
      args: {...args, status},
      media: {width, height: 800},
      onEvent: event => window.events.push(event.name),
    }),
    h(Craft, {
      open: () => engine.open('form', 'Form'),
      blocks: reactDomBlocks,
      data: {items: [{name: 'first'}, {name: 'second'}]},
      media: {width, height: 800},
    }),
  );
}

const args = JSON.parse(await text('arguments.json'));
createRoot(document.getElementById('root')).render(h(Page, {args}));
