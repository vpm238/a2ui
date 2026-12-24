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

// Checks what a model wrote: node writing/check.mjs FOLDER. A folder holds NAME.page files, or
// NAME.craft files with NAME.js beside them where there is logic.
import {existsSync, readFileSync} from 'node:fs';
import {join} from 'node:path';
import {fileURLToPath} from 'node:url';

import {compile} from '../compile.mjs';
import {use} from '../headless.mjs';
import {SCREENS} from './screens.mjs';

const read = path => (existsSync(path) ? readFileSync(path, 'utf8') : null);

export function load(folder, name) {
  const page = read(join(folder, `${name}.page`));
  if (page !== null) return compile(page);
  const craft = read(join(folder, `${name}.craft`));
  if (craft === null) throw new Error('Nothing was written');
  return {craft, logic: read(join(folder, `${name}.js`)), data: {}};
}

export async function check(folder, {name, tools, check}) {
  const files = ['page', 'craft', 'js'].map(end => read(join(folder, `${name}.${end}`)) ?? '');
  const result = {name, characters: files.join('').length};
  try {
    const compiled = load(folder, name);
    result.logic = compiled.logic !== null;
    const page = await use(compiled, {tools});
    page.wait = page.settled;
    await check(page);
    if (page.errors.length > 0) throw new Error(page.errors[0]);
  } catch (error) {
    result.error = String(error.message).slice(0, 400);
  }
  return result;
}

const isMain = process.argv[1] === fileURLToPath(import.meta.url);
for (const folder of isMain ? process.argv.slice(2) : []) {
  const results = [];
  for (const screen of SCREENS) results.push(await check(folder, screen));
  const works = results.filter(r => !r.error);
  const size = results.reduce((sum, r) => sum + r.characters, 0);
  console.log(
    `${folder}: ${works.length} of ${results.length} work, ${size} characters, ${results.filter(r => r.logic).length} need the sandbox`,
  );
  for (const r of results.filter(r => r.error)) console.log(`  ${r.name}: ${r.error}`);
}
