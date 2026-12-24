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

// Makes the guides that models read: node writing/guides.mjs. Both list the same components.
import {readFileSync, writeFileSync} from 'node:fs';

import {CATALOG} from '../host.mjs';

const defs = CATALOG.$defs;
const SKIP = new Set(['component', 'weight', 'visible', 'containerShape', 'containerColor', 'selectionColor', 'color', 'focusColor', 'activeTrackColor', 'indicatorColor', 'dividerColor', 'iconColor', 'textColor', 'trigger', 'orientation', 'width', 'indeterminate']); // prettier-ignore
const values = p => {
  const e = p.enum ?? defs[p.$ref?.split('/').pop()]?.enum;
  if (e) return ` (${e.join(', ')})`;
  if (p.type === 'number' || /Number/.test(p.$ref ?? '')) return ' (number)';
  return '';
};
const components = action =>
  Object.entries(CATALOG.components)
    // Chips has no action, so a page can't hear from it.
    .filter(([name]) => name !== 'Chips')
    .map(([name, {properties, required = []}]) => {
      const list = Object.entries(properties)
        .filter(([p]) => !SKIP.has(p))
        .map(([p, v]) => `\`${p}\`${required.includes(p) ? '*' : ''}${values(v)}`);
      return `- ${name}: ${list.join(', ')}`;
    })
    .join('\n') +
  `\n\nA star marks what is needed. All have \`visible\`. \`options\` of OptionSelector are texts or \`{label, value}\`, of RadioButton \`{label, value}\`, of SegmentedButton \`{labelText, value}\`. ProgressIndicator goes from 0 to 100, with \`behavior\` "determinate". A slider has no label but \`leadingText\`. ${action}\n`;
const functions = Object.entries(CATALOG.functions)
  .filter(([name]) => name !== 'areComponentsValid')
  .map(([name, f]) => {
    const {properties = {}, required = []} = f.properties.args;
    return `${name}(${Object.keys(properties)
      .map(p => (required.includes(p) ? p : `${p}?`))
      .join(', ')})`;
  })
  .join(', ');
const read = name => readFileSync(new URL(name, import.meta.url), 'utf8');
writeFileSync(
  new URL('page_guide.md', import.meta.url),
  read('page_rules.md').replace(
    '{{components}}',
    components('`action` is `onClick` or `onChange` here.'),
  ),
);
writeFileSync(
  new URL('express_guide.md', import.meta.url),
  read('express_rules.md')
    .replace('{{components}}', components('`action` takes one Event or one function call.'))
    .replace('{{functions}}', functions),
);
