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

// Runs in a worker inside the sandboxed frame: the code runs in QuickJS, compiled to WebAssembly.
// QuickJS has no fetch, no storage and no timers, so the code has nothing but `host`.
import variant from '@jitl/quickjs-ng-wasmfile-release-sync';
import {newQuickJSWASMModuleFromVariant, newVariant} from 'quickjs-emscripten-core';

// Turns the module into a function of strings, and gives it a `host` object.
const PRELUDE = `
  globalThis.waiting = new Map();
  globalThis.makeHost = names => Object.freeze(Object.fromEntries(names.map(name => [name,
    args => new Promise((resolve, reject) => {
      waiting.set(call(name, JSON.stringify(args ?? {})), {resolve, reject});
    }),
  ])));
  globalThis.settle = (id, ok, json) => {
    const promise = waiting.get(id);
    waiting.delete(id);
    if (ok) promise.resolve(JSON.parse(json));
    else promise.reject(new Error(json));
  };
  globalThis.run = (id, input, names) => {
    (async () => handle(JSON.parse(input), makeHost(JSON.parse(names))))().then(
      output => done(id, true, JSON.stringify(output ?? {})),
      error => done(id, false, String(error)),
    );
  };`;

self.onmessage = async ({data: {port, wasm, code, limits}}) => {
  const quickjs = await newQuickJSWASMModuleFromVariant(newVariant(variant, {wasmBinary: wasm}));
  const runtime = quickjs.newRuntime();
  runtime.setMemoryLimit(limits.memoryBytes);
  runtime.setMaxStackSize(256 * 1024);
  let deadline = Infinity;
  runtime.setInterruptHandler(() => performance.now() > deadline);
  const vm = runtime.newContext();

  let calls = 0;
  const define = (name, body) =>
    vm.newFunction(name, body).consume(f => vm.setProp(vm.global, name, f));
  define('call', (name, args) => {
    calls += 1;
    port.postMessage(['call', calls, vm.getString(name), vm.getString(args)]);
    return vm.newNumber(calls);
  });
  define('done', (id, ok, text) => {
    port.postMessage(['result', vm.getNumber(id), vm.dump(ok), vm.getString(text)]);
  });

  /** Runs source or a function within the time limit, and then the promises it settled. */
  const evaluate = source => {
    deadline = performance.now() + limits.jobMs;
    const failure = result => {
      if (!result.error) return void result.value?.dispose?.();
      const {name, message} = result.error.consume(e => vm.dump(e)) ?? {};
      throw new Error(`${name}: ${message}`);
    };
    failure(vm.evalCode(source));
    failure(runtime.executePendingJobs());
    deadline = Infinity;
  };
  const text = JSON.stringify;

  try {
    evaluate(PRELUDE);
    evaluate(code.replace(/^\s*export\s+(?=(async\s+)?function\s+handle\b)/m, ''));
    port.postMessage(['ready']);
  } catch (error) {
    port.postMessage(['broken', error.message]);
    return;
  }
  port.onmessage = ({data: [kind, id, ...rest]}) => {
    try {
      if (kind === 'event') evaluate(`run(${id}, ${text(rest[0])}, ${text(rest[1])})`);
      else evaluate(`settle(${id}, ${rest[0]}, ${text(rest[1])})`);
    } catch (error) {
      // After an interrupt or a full memory, this interpreter is not used again.
      port.postMessage(['broken', error.message]);
    }
  };
};
