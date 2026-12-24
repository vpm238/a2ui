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

// Runs in a worker: one QuickJS interpreter, compiled to WebAssembly, for the code of one screen.
import variant from '@jitl/quickjs-ng-wasmfile-release-sync';
import {newQuickJSWASMModuleFromVariant, newVariant} from 'quickjs-emscripten-core';

import {openInterpreter} from '../interpreter.mjs';

let interpreter;
self.onmessage = async ({data: {port, wasm, code}}) => {
  const attempt = async run => {
    try {
      await run();
    } catch (error) {
      port.postMessage({error: String(error.message)});
    }
    // The page stops a worker that doesn't say this in time.
    port.postMessage({done: true});
  };
  const ready = attempt(async () => {
    const quickjs = await newQuickJSWASMModuleFromVariant(newVariant(variant, {wasmBinary: wasm}));
    interpreter = openInterpreter(quickjs, code, message => port.postMessage({message}));
  });
  // Messages can come before the interpreter has started.
  port.onmessage = ({data}) =>
    ready.then(() =>
      attempt(() => (data.ring ? interpreter.ring(data.ring) : interpreter.receive(data.receive))),
    );
};
