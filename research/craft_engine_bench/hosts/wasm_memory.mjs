/**
 * Copyright 2024 Google LLC
 *
 * Licensed under the Apache License, Version 2.0 (the "License");
 * you may not use this file except in compliance with the License.
 * You may obtain a copy of the License at
 *
 *     http://www.apache.org/licenses/LICENSE-2.0
 *
 * Unless required by applicable law or agreed to in writing, software
 * distributed under the License is distributed on an "AS IS" BASIS,
 * WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
 * See the License for the specific language governing permissions and
 * limitations under the License.
 */

/**
 * Shows what "Wasm has no GC" costs an app: creates surfaces and drops them
 * without calling dispose(), with and without a finalizer in the SDK wrapper.
 * Usage: node --expose-gc wasm_memory.mjs <craft.wasm> <fixtures>
 */
import {readFileSync} from 'node:fs';
import {setImmediate} from 'node:timers/promises';

const module = await WebAssembly.compile(readFileSync(process.argv[2]));
const template = readFileSync(`${process.argv[3]}/template.bin`);
const data = readFileSync(`${process.argv[3]}/data_large.bin`);

async function run(finalize) {
  const {exports: x} = await WebAssembly.instantiate(module, {
    env: {emscripten_notify_memory_growth() {}},
    wasi_snapshot_preview1: {
      fd_close: () => 0,
      fd_write: () => 0,
      fd_seek: () => 0,
      proc_exit() {},
    },
  });
  x._initialize?.();
  const copyIn = b => {
    const p = (x.malloc ?? x.malloc_input)(b.length);
    new Uint8Array(x.memory.buffer).set(b, p);
    return [p, b.length];
  };
  const inputs = [...copyIn(template), ...copyIn(data)];
  const registry = new FinalizationRegistry(handle => x.craft_free(handle));

  /** The whole SDK side of memory management: one handle per surface. */
  class CraftSurface {
    #handle = x.craft_new(...inputs);
    constructor() {
      if (finalize) registry.register(this, this.#handle, this);
    }
    render() {
      return x.craft_render(this.#handle);
    }
    dispose() {
      registry.unregister(this);
      x.craft_free(this.#handle);
    }
  }

  for (let i = 0; i < 1000; i++) {
    new CraftSurface().render();
    if (i % 20 === 19) {
      gc();
      await setImmediate();
    }
  }
  return (x.memory.buffer.byteLength / 1048576).toFixed(1);
}

console.log(`1000 dropped surfaces, no finalizer:   ${await run(false)} MB`);
console.log(`1000 dropped surfaces, with finalizer: ${await run(true)} MB`);
