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

// The sandbox has no clock of its own. It asks for a call later, and the host decides.
const TIMERS = `
const timers = new Map();
let timerCount = 0;
const setTimeout = (run, ms = 0) => {
  timers.set(++timerCount, {run});
  post(JSON.stringify({timer: timerCount, ms}));
  return timerCount;
};
const setInterval = (run, ms = 0) => {
  const id = setTimeout(run, ms);
  timers.get(id).every = ms;
  return id;
};
const clearTimeout = id => void timers.delete(id);
const clearInterval = clearTimeout;
const ring = id => {
  const timer = timers.get(id);
  if (!timer) return;
  if (timer.every === undefined) timers.delete(id);
  else post(JSON.stringify({timer: id, ms: Math.max(16, timer.every)}));
  timer.run();
};`;

/**
 * Runs code in a QuickJS interpreter with a heap of its own. A2UI messages, as text, are all that goes
 * in or out. The interpreter has no network, no storage and no page: those functions don't exist in it.
 */
export function openInterpreter(quickjs, code, onMessage) {
  const runtime = quickjs.newRuntime();
  runtime.setMemoryLimit(32 * 1024 * 1024);
  runtime.setMaxStackSize(256 * 1024);
  let deadline = Infinity;
  runtime.setInterruptHandler(() => performance.now() > deadline);
  const vm = runtime.newContext();
  vm.newFunction('post', text => {
    const message = vm.getString(text);
    queueMicrotask(() => onMessage(JSON.parse(message)));
  }).consume(f => vm.setProp(vm.global, 'post', f));
  const run = source => {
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
  run(`${TIMERS}\n${code}`);
  return {
    receive: message => run(`receive(${JSON.stringify(JSON.stringify(message))})`),
    ring: id => run(`ring(${Number(id)})`),
    close() {
      vm.dispose();
      runtime.dispose();
    },
  };
}
