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

// Runs pages without a screen, for tests and for the comparison.
import {readFileSync} from 'node:fs';

import variant from '@jitl/quickjs-ng-wasmfile-release-sync';
import {newQuickJSWASMModuleFromVariant} from 'quickjs-emscripten-core';

import {loadCraft} from '../../craft-engine/web/src/engine.js';
import {CraftView} from '../../craft-engine/web/src/view.js';
import {addCatalog} from './catalog.mjs';
import {compile} from './compile.mjs';
import {openPage} from './host.mjs';
import {quickSandbox} from './quick_sandbox.mjs';

const craft = await loadCraft(
  readFileSync(new URL('../../craft-engine/web/dist/craft.wasm', import.meta.url)),
);
const quickjs = await newQuickJSWASMModuleFromVariant(variant);

/** Compiles and opens a page, and gives ways to read and use it. */
export async function start(source, {tools} = {}) {
  return use(compile(source), {tools});
}

export async function use(page, {tools} = {}) {
  const sent = [];
  const errors = [];
  /** How long each tap or change took, until the screen was up to date. */
  const taps = [];
  const engine = craft.createEngine();
  addCatalog(engine);
  const opened = openPage({
    page,
    engine,
    sandbox: quickSandbox(quickjs),
    tools,
    onSend: (name, data) => sent.push([name, data]),
    onError: error => errors.push(error.message),
  });
  let root;
  const view = new CraftView(
    opened.surface,
    {
      create: (type, props) => ({type: type.replace(/^.*::/, ''), props}),
      update: (item, props) => void (item.props = props),
      showRoot: item => void (root = item),
    },
    {onEvent: opened.onEvent, onError: error => errors.push(`${error.kind}: ${error.message}`)},
  );
  opened.surface.setMedia({width: 390, height: 800});
  view.render();
  opened.onRedraw(() => view.render());
  await opened.settled();
  const all = (item = root) => [
    item,
    ...(Array.isArray(item?.props.children) ? item.props.children.flatMap(all) : []),
  ];
  const find = (type, name) => {
    const found = all().find(
      i =>
        i.type === type &&
        (name === undefined ||
          [i.props.children, i.props.label, i.props.title, i.props.placeholder].includes(name)),
    );
    if (!found) throw new Error(`There is no ${type} ${name}`);
    return found;
  };
  const fire = async (item, property, value) => {
    if (typeof item.props[property] !== 'function')
      throw new Error(`${item.type} has no ${property}`);
    const began = performance.now();
    item.props[property]({value});
    await opened.settled();
    taps.push(performance.now() - began);
  };
  return {
    page,
    sent,
    errors,
    all,
    find,
    settled: opened.settled,
    taps,
    text: () =>
      all()
        .flatMap(({type, props}) => [
          props.title,
          props.subtitle,
          props.error,
          ['Slider', 'Progress'].includes(type) && props.label,
          typeof props.children === 'string' && type !== 'Html' && props.children,
        ])
        .filter(Boolean)
        .join(' | '),
    click: (name, type = 'Button') => fire(find(type, name), 'onClick'),
    change: (type, name, value) => fire(find(type, name), 'onChange', value),
  };
}
