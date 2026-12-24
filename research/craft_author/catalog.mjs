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

/** The components that a page can use, with the properties of each. One place to change them. */

const spacing = {gap: 'number', padding: 'number', align: 'start | center | end', grow: 'boolean'};

export const COMPONENTS = {
  Column: {children: 'views', ...spacing},
  Row: {children: 'views', ...spacing, justify: 'start | center | end | between', wrap: 'boolean'},
  Card: {children: 'views', ...spacing, title: 'text', subtitle: 'text', onClick: 'handler'},
  Text: {
    children: 'text',
    size: 'title | heading | body | caption',
    bold: 'boolean',
    color: 'color',
    strike: 'boolean',
    grow: 'boolean',
  },
  Badge: {children: 'text', color: 'color'},
  Button: {
    children: 'text',
    onClick: 'handler',
    kind: 'primary | secondary | plain | danger',
    disabled: 'boolean',
  },
  TextField: {
    label: 'text',
    value: 'text',
    placeholder: 'text',
    type: 'text | number | email | password | date | time',
    multiline: 'boolean',
    error: 'text',
    disabled: 'boolean',
    onChange: 'handler',
    onSubmit: 'handler',
    grow: 'boolean',
  },
  Checkbox: {label: 'text', checked: 'boolean', disabled: 'boolean', onChange: 'handler'},
  Switch: {label: 'text', checked: 'boolean', disabled: 'boolean', onChange: 'handler'},
  Slider: {
    label: 'text',
    value: 'number',
    min: 'number',
    max: 'number',
    step: 'number',
    onChange: 'handler',
  },
  Select: {
    label: 'text',
    value: 'any',
    options: 'list of text, or of {value, label}',
    onChange: 'handler',
    grow: 'boolean',
  },
  Tabs: {value: 'any', options: 'list of text, or of {value, label}', onChange: 'handler'},
  Image: {url: 'text', alt: 'text', height: 'number'},
  Icon: {name: 'text', size: 'number', color: 'color'},
  Progress: {value: 'number from 0 to 1', label: 'text'},
  BarChart: {data: 'list of {label, value}', height: 'number'},
  Divider: {},
  Html: {children: 'html', height: 'number'},
};

/** What models write out of habit, and what they mean. */
export const PROP_ALIASES = {
  onTap: 'onClick',
  onPress: 'onClick',
  onPressed: 'onClick',
  src: 'url',
  variant: 'kind',
  text: 'children',
  onValueChange: 'onChange',
  onCheckedChange: 'onChange',
  onInput: 'onChange',
  spacing: 'gap',
};
export const COMPONENT_ALIASES = {
  Input: 'TextField',
  TextInput: 'TextField',
  Toggle: 'Switch',
  Dropdown: 'Select',
  ProgressBar: 'Progress',
  Stack: 'Column',
  VStack: 'Column',
  HStack: 'Row',
  Label: 'Text',
  TextArea: 'TextField',
};

const two = n => String(n).padStart(2, '0');
const MONTHS = ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec'];
const DAYS = ['Sun', 'Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat'];
const SIGNS = {USD: '$', EUR: '€', GBP: '£', JPY: '¥', INR: '₹'};

/**
 * Formatting for pages. A real app would use the platform's own, in the user's language. These work
 * the same in the engine and in the sandbox, which has no `Intl`.
 */
export const FORMATS = {
  number(value, decimals) {
    if (typeof value !== 'number' || !isFinite(value)) return '';
    const text = decimals == null ? String(Math.round(value * 100) / 100) : value.toFixed(decimals);
    return text.replace(/^(-?\d+)/, digits => digits.replace(/\B(?=(\d{3})+$)/g, ','));
  },
  currency(value, code = 'USD') {
    if (typeof value !== 'number' || !isFinite(value)) return '';
    const text = FORMATS.number(Math.abs(value), code === 'JPY' ? 0 : 2);
    return `${value < 0 ? '-' : ''}${SIGNS[code] ?? `${code} `}${text}`;
  },
  percent: (value, decimals = 0) => `${FORMATS.number(value * 100, decimals)}%`,
  date(value, style = 'medium') {
    const d = new Date(
      typeof value === 'string' && value.length === 10 ? `${value}T00:00:00` : value,
    );
    if (isNaN(d)) return '';
    const day = `${MONTHS[d.getMonth()]} ${d.getDate()}`;
    if (style === 'time') return `${two(d.getHours())}:${two(d.getMinutes())}`;
    if (style === 'short') return day;
    if (style === 'weekday') return `${DAYS[d.getDay()]}, ${day}`;
    return `${day}, ${d.getFullYear()}`;
  },
  plural: (count, one, other = `${one}s`) =>
    `${FORMATS.number(count)} ${count === 1 ? one : other}`,
};

/** Pure JavaScript operations that templates can use. Each always finishes. */
export const PURE = {
  truthy: a => Boolean(a),
  plus: (a, b) => (a ?? '') + (b ?? ''),
  or: (a, b) => a || b,
  and: (a, b) => a && b,
  less: (a, b) => a < b,
  lessOrEqual: (a, b) => a <= b,
  includes: (a, b) => a?.includes?.(b) ?? false,
  startsWith: (a, b) => a?.startsWith?.(b) ?? false,
  endsWith: (a, b) => a?.endsWith?.(b) ?? false,
  toFixed: (a, b) => Number(a).toFixed(b ?? 0),
  toString: a => String(a),
  toUpperCase: a => String(a ?? '').toUpperCase(),
  toLowerCase: a => String(a ?? '').toLowerCase(),
  trim: a => String(a ?? '').trim(),
  slice: (a, b, c) => a?.slice?.(b ?? 0, c ?? undefined) ?? null,
  join: (a, b) => a?.join?.(b ?? ',') ?? '',
  at: (a, b) => a?.[b < 0 ? a.length + b : b] ?? null,
  Number: a => Number(a),
  String: a => String(a),
  round: a => Math.round(a),
  floor: a => Math.floor(a),
  ceil: a => Math.ceil(a),
  abs: a => Math.abs(a),
  min: (a, b) => Math.min(a, b),
  max: (a, b) => Math.max(a, b),
  ...FORMATS,
};

/** Adds the building blocks and the pure functions to an engine. */
export function addCatalog(engine) {
  engine.setBuildingBlocks(
    'core',
    Object.fromEntries(Object.keys(COMPONENTS).map(name => [name, {}])),
  );
  for (const [name, body] of Object.entries(PURE)) {
    const parameters = {a: 'any', b: 'any', c: 'any'};
    engine.setFunction('js', name, parameters, ({a, b, c}) => {
      const value = body(a, b ?? undefined, c ?? undefined);
      return typeof value === 'number' && !isFinite(value) ? null : value;
    });
  }
}
