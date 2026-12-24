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

/** Scenario driver. Host shims supply `io = {template, data(name), now, print}`. */
import {CraftEngine} from './engine.mjs';

function median(xs) {
  xs.sort((a, b) => a - b);
  return xs[xs.length >> 1];
}

/** Runs `body` for about `ms` after a warm-up and returns the median microseconds. */
function measure(io, ms, body) {
  for (const end = io.now() + ms / 2; io.now() < end; ) body();
  const samples = [];
  for (const end = io.now() + ms; io.now() < end; ) {
    const t = io.now();
    body();
    samples.push((io.now() - t) * 1000);
  }
  return median(samples);
}

export function runBench(io, label, ms = 600) {
  for (const size of ['small', 'large']) {
    const data = io.data(size);
    const t0 = io.now();
    const e = new CraftEngine(io.template, data);
    e.render();
    const first = (io.now() - t0) * 1000;
    const mountHash = e.hash();
    const mountOps = e.cmd.count;
    e.setItem(3, 'likes', 999);
    e.render();
    const updateHash = e.hash();
    const updateOps = e.cmd.count;
    e.setMedia(840, 1200, 'tablet', 2, true);
    e.render();
    const resizeHash = e.hash();
    const resizeOps = e.cmd.count;

    const decode = measure(io, ms, () => new CraftEngine(io.template, data));
    e.setMedia(390, 844, 'phone', 3, false);
    const mount = measure(io, ms, () => {
      e.reset();
      e.render();
    });
    let k = 0;
    const update = measure(io, ms, () => {
      e.setItem(3, 'likes', k++);
      e.render();
    });
    let wide = false;
    const resize = measure(io, ms, () => {
      wide = !wide;
      if (wide) e.setMedia(840, 1200, 'tablet', 2, true);
      else e.setMedia(390, 844, 'phone', 3, false);
      e.render();
    });
    const f = x => x.toFixed(1);
    io.print(
      `${label},${size},${f(first)},${f(decode)},${f(mount)},${f(update)},${f(resize)},` +
        `${mountOps}/${updateOps}/${resizeOps},` +
        [mountHash, updateHash, resizeHash].map(h => h.toString(16)).join('/'),
    );
  }
}
