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

import {readFileSync} from 'node:fs';
import {runBench} from '../engines/js/bench.mjs';

const fixture = name =>
  new Uint8Array(readFileSync(new URL(`../fixtures/${name}.bin`, import.meta.url)));
runBench(
  {
    template: fixture('template'),
    data: n => fixture(`data_${n}`),
    now: () => performance.now(),
    print: console.log,
  },
  process.argv[2] ?? 'js-v8',
);
