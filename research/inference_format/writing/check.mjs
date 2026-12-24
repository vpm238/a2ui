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

// Checks what models wrote: node writing/check.mjs FOLDER... (NAME.page, or NAME.a2ui compiled by
// compile_express.py). Writes the A2UI messages of each screen to FOLDER/messages.json with --keep.
import {existsSync, readFileSync, writeFileSync} from 'node:fs';
import {join} from 'node:path';
import {fileURLToPath} from 'node:url';

import {encode} from 'gpt-tokenizer';

import {MORE} from '../surface.mjs';
import {use} from './person.mjs';
import {SCREENS} from './screens.mjs';

export function load(folder, name) {
  const page = join(folder, `${name}.page`);
  const no = join(folder, `${name}.no`);
  if (existsSync(no)) return {error: `Not written: ${readFileSync(no, 'utf8').trim()}`, source: ''};
  if (existsSync(page)) {
    const source = readFileSync(page, 'utf8');
    return {what: {page: source}, source, code: source.includes('<script>')};
  }
  const source = readFileSync(join(folder, `${name}.a2ui`), 'utf8');
  const {error, messages, script} = JSON.parse(readFileSync(join(folder, `${name}.json`), 'utf8'));
  if (error) return {error, source, code: Boolean(script)};
  return {what: {messages, script: script ?? undefined}, source, code: Boolean(script)};
}

export async function check(folder, {name, tools, check}) {
  const {what, source, error, code} = load(folder, name);
  const result = {name, tokens: encode(source).length, code, messages: []};
  let p;
  try {
    if (error) throw new Error(error);
    p = await use(what, {tools, functions: /(^|\/)more_/.test(folder) ? {...MORE, ...tools} : {}});
    result.messages = p.messages;
    await check(p);
    const [first] = [...p.errors, ...p.surface.errors];
    if (first) throw new Error(first);
  } catch (e) {
    const first = p?.errors[0] ?? p?.surface.errors[0];
    result.error = `${first && first !== e.message ? `${first}. ` : ''}${e.message}`.slice(0, 300);
  }
  return result;
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const args = process.argv.slice(2);
  for (const folder of args.filter(a => !a.startsWith('--'))) {
    const results = [];
    for (const screen of SCREENS) results.push(await check(folder, screen));
    const sum = list => list.reduce((n, r) => n + r.tokens, 0);
    const code = results.filter(r => r.code);
    console.log(
      `${folder}: ${results.filter(r => !r.error).length} of ${results.length} work, ${sum(results)} tokens. ` +
        `With code: ${code.length}. Without: ${results.filter(r => !r.code).map(r => r.name).join(', ') || 'none'}`, // prettier-ignore
    );
    for (const r of results) if (r.error) console.log(`  ${r.name}: ${r.error}`);
    if (args.includes('--tokens'))
      console.log('  ' + results.map(r => `${r.name} ${r.tokens}`).join(', '));
    if (args.includes('--keep'))
      writeFileSync(join(folder, 'messages.json'), JSON.stringify(Object.fromEntries(results.map(r => [r.name, r.messages])))); // prettier-ignore
  }
}
