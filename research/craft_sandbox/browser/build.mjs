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

// Builds the two workers and copies the interpreter to dist/.
import {copyFileSync, readFileSync} from 'node:fs';
import {createRequire} from 'node:module';
import {gzipSync} from 'node:zlib';

import {build} from 'esbuild';

process.chdir(new URL('.', import.meta.url).pathname);
const common = {bundle: true, format: 'iife', minify: true, target: 'es2022', logLevel: 'warning'};
await build({
  ...common,
  entryPoints: ['worker_quickjs.js', 'worker_native.js'],
  outdir: 'dist',
  // The interpreter's file is handed over as bytes, so its address is never used.
  define: {'import.meta.url': '"https://none.invalid/"'},
  conditions: ['browser', 'import'],
});
const path = '@jitl/quickjs-ng-wasmfile-release-sync/wasm';
copyFileSync(createRequire(import.meta.url).resolve(path), 'dist/quickjs.wasm');
for (const name of ['quickjs.wasm', 'worker_quickjs.js', 'worker_native.js']) {
  const bytes = readFileSync(`dist/${name}`);
  console.log(`${name}: ${bytes.length} bytes, ${gzipSync(bytes, {level: 9}).length} with gzip`);
}
