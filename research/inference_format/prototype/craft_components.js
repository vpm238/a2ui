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

import blocks from '../../../craft-engine/examples/flight_card/blocks.json';
import {mount} from '../../../craft-engine/web/src/dom.js';
import {loadCraft} from '../../../craft-engine/web/src/engine.js';
import acme from './craft/acme.craft?raw';
import trip from './craft/trip.craft?raw';

const list = value => (Array.isArray(value) ? value : []);

/** Loads the Rust engine, and the two libraries that the app has added to its catalog. */
export async function craftEngine(wasm) {
  const craft = await loadCraft(wasm);
  const engine = craft.createEngine();
  engine.setBuildingBlocks('core', blocks);
  engine.setFunction('lists', 'largest', {items: 'list', field: 'string'}, ({items, field}) =>
    Math.max(1, ...list(items).map(i => Math.abs(i[field]))),
  );
  engine.setFunction('lists', 'group', {items: 'list', field: 'string'}, ({items, field}) => {
    const groups = new Map();
    for (const item of list(items)) {
      const name = String(item[field]);
      groups.set(name, [...(groups.get(name) ?? []), item]);
    }
    return [...groups].map(([name, items]) => ({name, items}));
  });
  engine.setFunction('lists', 'money', {value: 'number'}, ({value}) =>
    value.toLocaleString('en-US', {style: 'currency', currency: 'USD', signDisplay: 'exceptZero'}),
  );
  engine.trustLibrary('trip');
  // From another company: it may draw, and may send `tap`. It may read nothing but its properties.
  engine.limitLibrary('acme', {imports: ['core', 'lists'], events: ['tap']});
  engine.addLibrary('trip', trip);
  engine.addLibrary('acme', acme);
  return {craft, engine, blocks};
}

/** A catalog component that a Craft template draws. */
export const craftComponent = (engine, library, widget, {onError, onTime} = {}) => ({
  create(node) {
    const element = document.createElement('div');
    element.className = 'craft';
    const {props} = node;
    element.craft = mount({
      engine,
      container: element,
      library,
      widget,
      args: clean(props),
      onEvent: event => element.change?.(event.arguments.value),
      onError: error => onError?.(error),
    });
    element.dispose = () => element.craft.dispose();
    return element;
  },
  update(element, {props, change}) {
    element.change = change;
    const text = JSON.stringify(props);
    if (element.text === text) return;
    element.text = text;
    const began = performance.now();
    element.craft.setArguments(clean(props));
    onTime?.(widget, performance.now() - began);
  },
});
const clean = ({component, id, tapped, ...props}) => props;
export const SOURCES = {TripBalances: trip, BoardingPass: trip, AcmeSeatMap: acme};
