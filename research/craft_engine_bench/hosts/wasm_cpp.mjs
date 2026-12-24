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

/** Drives the C++ or Rust engine through their shared C ABI in linear-memory Wasm. Usage: node wasm_cpp.mjs <craft.wasm> <fixtures> <label> */
import {readFileSync} from 'node:fs';

const {instance} = await WebAssembly.instantiate(readFileSync(process.argv[2]), {
  env: {emscripten_notify_memory_growth() {}},
  wasi_snapshot_preview1: {fd_close: () => 0, fd_write: () => 0, fd_seek: () => 0, proc_exit() {}},
});
const x = instance.exports;
x._initialize?.();
const copyIn = name => {
  const b = readFileSync(`${process.argv[3]}/${name}.bin`);
  const p = (x.malloc ?? x.malloc_input)(b.length);
  new Uint8Array(x.memory.buffer).set(b, p);
  return [p, b.length];
};
const measure = body => {
  const run = ms => {
    const s = [];
    for (const end = performance.now() + ms; performance.now() < end; ) {
      const t = performance.now();
      body();
      s.push((performance.now() - t) * 1000);
    }
    return s.sort((a, b) => a - b)[s.length >> 1];
  };
  run(300);
  return run(600);
};
const template = copyIn('template');
for (const size of ['small', 'large']) {
  const data = copyIn(`data_${size}`);
  const t0 = performance.now();
  const e = x.craft_new(...template, ...data);
  x.craft_render(e);
  const times = [(performance.now() - t0) * 1000];
  const ops = [x.craft_count(e)];
  const hashes = [x.craft_hash(e)];
  const record = () => {
    x.craft_render(e);
    ops.push(x.craft_count(e));
    hashes.push(x.craft_hash(e));
  };
  x.craft_set_likes(e, 3, 999);
  record();
  x.craft_set_media(e, 840, 1200, 1, 2, 1);
  record();
  times.push(measure(() => x.craft_free(x.craft_new(...template, ...data))));
  x.craft_set_media(e, 390, 844, 0, 3, 0);
  times.push(measure(() => (x.craft_reset(e), x.craft_render(e))));
  let k = 0;
  times.push(measure(() => (x.craft_set_likes(e, 3, k++), x.craft_render(e))));
  let wide = false;
  times.push(
    measure(() => {
      wide = !wide;
      if (wide) x.craft_set_media(e, 840, 1200, 1, 2, 1);
      else x.craft_set_media(e, 390, 844, 0, 3, 0);
      x.craft_render(e);
    }),
  );
  console.log(
    `${process.argv[4]},${size},${times.map(t => t.toFixed(1)).join(',')},${ops.join('/')},` +
      hashes.map(h => (h >>> 0).toString(16)).join('/'),
  );
}
let t = performance.now();
const e = x.craft_new(...template, ...copyIn('data_small'));
for (let i = 0; i < 5e6; i++) x.craft_count(e);
console.log(`# crossing: js->wasm ${(((performance.now() - t) * 1e6) / 5e6).toFixed(1)} ns`);

const before = x.memory.buffer.byteLength;
for (let i = 0; i < 20000; i++)
  (x.craft_set_likes(e, i % 10, i), i % 50 || x.craft_reset(e), x.craft_render(e));
console.log(
  `# memory: ${before / 1024} KB before, ${x.memory.buffer.byteLength / 1024} KB after 20000 renders`,
);
