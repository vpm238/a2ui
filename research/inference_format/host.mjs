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

// Opens screens in Node, for tests. prototype/ does the same in a browser.
import {readFileSync} from 'node:fs';

import variant from '@jitl/quickjs-ng-wasmfile-release-sync';
import {newQuickJSWASMModuleFromVariant} from 'quickjs-emscripten-core';

import {HOST} from './compile_page.mjs';
import {openInterpreter} from './interpreter.mjs';
import * as neutral from './open_screen.mjs';

const read = name => readFileSync(new URL(name, import.meta.url), 'utf8');
export const CATALOG = JSON.parse(read('../../catalogs/foundation/v0_1/catalog.json'));
/** The components that the prototype's app adds to the catalog. */
export const ADDED = JSON.parse(read('prototype/components.json'));
for (const name of Object.keys({...CATALOG.components, ...ADDED.components})) HOST.add(name);

const quickjs = await newQuickJSWASMModuleFromVariant(variant);
export const ENV = {
  catalogId: CATALOG.catalogId,
  values: ADDED.values,
  runtime: read('runtime.js'),
  scriptRuntime: read('script_runtime.js'),
  sandbox: (code, onMessage) => openInterpreter(quickjs, code, onMessage),
};
export const openScreen = (what, options = {}) => neutral.openScreen(what, {env: ENV, ...options});
