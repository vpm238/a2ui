/*
 * Copyright 2024 Google LLC
 *
 * Licensed under the Apache License, Version 2.0 (the "License");
 * you may not use this file except in compliance with the License.
 * You may obtain a copy of the License at
 *
 *     https://www.apache.org/licenses/LICENSE-2.0
 *
 * Unless required by applicable law or agreed to in writing, software
 * distributed under the License is distributed on an "AS IS" BASIS,
 * WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
 * See the License for the specific language governing permissions and
 * limitations under the License.
 */

// Usage: node [--jitless] run_js.mjs <label> <craft.js | craft.mjs of dart2wasm>
import {readFileSync} from 'node:fs';
import {pathToFileURL} from 'node:url';

const [, , label, file] = process.argv;
Object.assign(globalThis, {
  self: globalThis,
  craftNow: () => performance.now(),
  craftPrint: line => console.log(line),
  craftLabel: label,
  craftFixture: name =>
    new Uint8Array(readFileSync(new URL(`../fixtures/${name}.bin`, import.meta.url))).buffer,
});
if (file.endsWith('.mjs')) {
  const {compile} = await import(pathToFileURL(file));
  const app = await compile(readFileSync(file.replace('.mjs', '.wasm')));
  (await app.instantiate({})).invokeMain();
} else {
  (0, eval)(readFileSync(file, 'utf8'));
}
