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

/** Prints the median of the repetitions in results/, and fails if any two ports disagree. */
import {readFileSync} from 'node:fs';

const median = xs => xs.sort((a, b) => a - b)[xs.length >> 1];

for (const [file, columns, checks] of [
  ['mini_engine', ['first', 'decode', 'mount', 'update', 'resize'], 2],
  ['craft_engine', ['first', 'load', 'mount', 'update', 'resize'], 2],
]) {
  const groups = new Map();
  const seen = new Map();
  for (const line of readFileSync(new URL(`results/${file}.csv`, import.meta.url), 'utf8')
    .trim()
    .split('\n')) {
    const f = line.split(',');
    const key = `${f[0]},${f[1]}`;
    if (!groups.has(key)) groups.set(key, []);
    groups.get(key).push(f.slice(2, 7).map(Number));
    const check = f.slice(-checks).join(',');
    if (!seen.has(f[1])) seen.set(f[1], check);
    if (seen.get(f[1]) !== check) throw new Error(`${key} computed something else: ${check}`);
  }
  console.log(`\n${file} (median, microseconds)\nengine,size,${columns.join(',')},runs`);
  for (const [key, rows] of groups) {
    console.log(
      `${key},${columns.map((_, i) => median(rows.map(r => r[i]))).join(',')},${rows.length}`,
    );
  }
}
