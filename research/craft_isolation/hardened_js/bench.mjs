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

// Runs cards.js in Node. With --jitless, V8 only interprets, as an iPhone app's own engine must.
import {readFileSync} from 'node:fs';
import {createRequire} from 'node:module';
import {runInThisContext} from 'node:vm';

globalThis.now = () => performance.now();
globalThis.print = line => console.log(line);
const read = path => readFileSync(path, 'utf8');
const cards = read(new URL('cards.js', import.meta.url));
const ses = read(
  createRequire(import.meta.url)
    .resolve('ses')
    .replace(/[^/]*$/, 'ses.umd.min.js'),
);

console.log(
  `Node ${process.version}${process.execArgv.includes('--jitless') ? ', interpreter only' : ''}`,
);
runInThisContext(cards);
runInThisContext('plain()');
const began = performance.now();
runInThisContext(ses);
runInThisContext('lockdown({errorTaming: "unsafe"})');
runInThisContext('hardened')(performance.now() - began);
