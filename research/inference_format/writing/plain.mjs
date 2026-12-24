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

// Which written pages need code at all? node writing/plain.mjs FOLDER... Compiles each page to plain A2UI where
// that is possible, and uses both forms of it with the same check as writing/check.mjs.
import {readFileSync} from 'node:fs';
import {join} from 'node:path';

import {compilePlain, NeedsCode} from '../compile_plain.mjs';
import {CATALOG} from '../host.mjs';
import {use} from './person.mjs';
import {SCREENS} from './screens.mjs';

for (const folder of process.argv.slice(2)) {
  const plain = [];
  for (const {name, tools, check} of SCREENS) {
    const page = readFileSync(join(folder, `${name}.page`), 'utf8');
    try {
      const messages = compilePlain(page, {surfaceId: 's', catalogId: CATALOG.catalogId});
      const p = await use({messages}, {tools});
      await check(p);
      const [first] = [...p.errors, ...p.surface.errors];
      if (first) throw new Error(first);
      plain.push(name);
      console.log(`  ${name}: plain A2UI, and it works`);
    } catch (error) {
      console.log(`  ${name}: ${error instanceof NeedsCode ? `needs code. ${error.message}` : `WRONG. ${error.message.slice(0, 300)}`}`); // prettier-ignore
    }
  }
  console.log(`${folder}: ${plain.length} of ${SCREENS.length} need no code`);
}
