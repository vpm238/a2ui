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

const PRELUDE = `
  globalThis.waiting = new Map();
  globalThis.settle = (id, ok, json) => {
    const {resolve, reject} = waiting.get(id);
    ok ? resolve(JSON.parse(json)) : reject(new Error(json));
  };
  globalThis.run = (input, names) => handle(JSON.parse(input), Object.fromEntries(JSON.parse(names).map(name => [name,
    args => new Promise((resolve, reject) => waiting.set(call(name, JSON.stringify(args ?? {})), {resolve, reject}))]))).then(
      output => done(true, JSON.stringify(output)), error => done(false, String(error) + '\\n' + (error?.stack ?? '')));`;

/**
 * Runs a page's logic in an interpreter of its own, with nothing but the tools that it was given.
 * For tests and the playground. An app puts this in a worker or process too: see ../craft_sandbox.
 */
export const quickSandbox = quickjs => (code, tools) => {
  const runtime = quickjs.newRuntime();
  runtime.setMemoryLimit(32 * 1024 * 1024);
  runtime.setMaxStackSize(256 * 1024);
  let deadline = Infinity;
  runtime.setInterruptHandler(() => performance.now() > deadline);
  const vm = runtime.newContext();
  let settle;
  let calls = 0;
  const evaluate = source => {
    deadline = performance.now() + 500;
    for (const result of [vm.evalCode(source), runtime.executePendingJobs()]) {
      if (result.error) {
        const error = result.error.consume(e => vm.dump(e));
        throw new Error(`${error?.name}: ${error?.message}`);
      }
      result.value?.dispose?.();
    }
    deadline = Infinity;
  };
  const define = (name, body) =>
    vm.newFunction(name, body).consume(f => vm.setProp(vm.global, name, f));
  define('call', (nameHandle, argsHandle) => {
    const id = ++calls;
    const [name, args] = [vm.getString(nameHandle), JSON.parse(vm.getString(argsHandle))];
    (async () => tools[name](args))()
      .then(
        result =>
          evaluate(`settle(${id}, true, ${JSON.stringify(JSON.stringify(result ?? null))})`),
        error => evaluate(`settle(${id}, false, ${JSON.stringify(error.message)})`),
      )
      .catch(error => settle.reject(error));
    return vm.newNumber(id);
  });
  define('done', (ok, text) => {
    if (vm.dump(ok)) settle.resolve(JSON.parse(vm.getString(text)));
    else settle.reject(new Error(vm.getString(text)));
  });
  evaluate(PRELUDE);
  evaluate(code.replace('export async function handle', 'async function handle'));
  return {
    handle: input =>
      new Promise((resolve, reject) => {
        settle = {resolve, reject};
        try {
          evaluate(
            `run(${JSON.stringify(JSON.stringify(input))}, ${JSON.stringify(JSON.stringify(Object.keys(tools)))})`,
          );
        } catch (error) {
          reject(error);
        }
      }),
  };
};
