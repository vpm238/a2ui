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

// Builds the prototype into dist/: node prototype/build.mjs. It needs craft-engine/web/dist/craft.wasm.
import {copyFileSync, mkdirSync, readdirSync, readFileSync} from 'node:fs';
import {createRequire} from 'node:module';
import {dirname, resolve} from 'node:path';
import {fileURLToPath} from 'node:url';
import {gzipSync} from 'node:zlib';

import {build} from 'esbuild';
import {encode} from 'gpt-tokenizer';

const here = dirname(fileURLToPath(import.meta.url));
const out = resolve(here, 'dist');
mkdirSync(out, {recursive: true});
/** `import text from './file?raw'` gives the text of a file. */
const raw = {
  name: 'raw',
  setup(build) {
    build.onResolve({filter: /\?raw$/}, ({path, resolveDir}) => ({path: resolve(resolveDir, path.slice(0, -4)), namespace: 'raw'})); // prettier-ignore
    build.onLoad({filter: /.*/, namespace: 'raw'}, ({path}) => ({contents: readFileSync(path, 'utf8').replace(/^(\/\/.*\n)+\n/, ''), loader: 'text'})); // prettier-ignore
  },
};
const TOKENS = Object.fromEntries(
  readdirSync(resolve(here, 'screens'))
    .filter(name => !name.endsWith('.json'))
    .map(name => [
      name.split('.')[0],
      encode(readFileSync(resolve(here, 'screens', name), 'utf8')).length,
    ]),
);
const common = {
  bundle: true,
  minify: true,
  target: 'es2022',
  logLevel: 'warning',
  legalComments: 'none',
  nodePaths: [resolve(here, '../node_modules')],
  conditions: ['browser', 'import'],
  define: {TOKENS: JSON.stringify(TOKENS), 'import.meta.url': '"https://none.invalid/"'},
  plugins: [raw],
};
await build({...common, format: 'esm', entryPoints: [resolve(here, 'app.js')], outdir: out});
await build({
  ...common,
  format: 'iife',
  entryPoints: {worker: resolve(here, 'sandbox_worker.js')},
  outdir: out,
});
const quickjs = createRequire(import.meta.url).resolve(
  '@jitl/quickjs-ng-wasmfile-release-sync/wasm',
);
copyFileSync(quickjs, resolve(out, 'quickjs.wasm'));
copyFileSync(
  resolve(here, '../../../craft-engine/web/dist/craft.wasm'),
  resolve(out, 'craft.wasm'),
);
copyFileSync(resolve(here, 'index.html'), resolve(out, 'index.html'));
for (const name of ['app.js', 'worker.js', 'quickjs.wasm', 'craft.wasm']) {
  const bytes = readFileSync(resolve(out, name));
  console.log(`${name}: ${bytes.length} bytes, ${gzipSync(bytes, {level: 9}).length} with gzip`);
}
