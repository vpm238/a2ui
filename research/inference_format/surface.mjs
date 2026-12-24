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

// A small A2UI renderer without a screen: keeps components and data, resolves bindings and functions,
// and reports actions. Enough of the foundation catalog for the test screens, not a full renderer.
/** Only what the data itself holds. `/constructor` or `/__proto__` would reach objects of the app. */
const own = (o, k) =>
  o !== null && typeof o === 'object' && Object.hasOwn(o, k) ? o[k] : undefined;
const UNSAFE = new Set(['__proto__', 'constructor', 'prototype']);
const money = {};
const FUNCTIONS = {
  required: ({value}) =>
    value !== null && value !== undefined && value !== '' && String(value).length > 0,
  regex: ({value, pattern}) => new RegExp(pattern).test(value ?? ''),
  length: ({value, min = 0, max = Infinity}) =>
    (value ?? '').length >= min && (value ?? '').length <= max,
  numeric: ({value, min = -Infinity, max = Infinity}) => +value >= min && +value <= max,
  email: ({value}) => /^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(value ?? ''),
  formatNumber: ({value, decimals, grouping = true}) =>
    Number(value).toLocaleString('en-US', {
      useGrouping: grouping,
      ...(decimals !== undefined && {
        minimumFractionDigits: decimals,
        maximumFractionDigits: decimals,
      }),
    }),
  formatCurrency: ({value, currency, decimals = 2}) =>
    (money[`${currency}${decimals}`] ??= new Intl.NumberFormat('en-US', {
      style: 'currency', currency, minimumFractionDigits: decimals, maximumFractionDigits: decimals,
    })).format(value), // prettier-ignore
  formatDate: ({value}) => String(value),
  pluralize: ({value, zero, one, other}) =>
    value === 0 && zero !== undefined ? zero : value === 1 ? (one ?? other) : other,
  and: ({values}) => values.every(Boolean),
  or: ({values}) => values.some(Boolean),
  not: ({value}) => !value,
  add: ({a, b}) => +a + +b,
  subtract: ({a, b}) => a - b,
  multiply: ({a, b}) => a * b,
  divide: ({a, b}) => (+b === 0 ? 0 : a / b),
  round: ({value, decimals = 0}) => Math.round(value * 10 ** decimals) / 10 ** decimals,
  clamp: ({value, min = -Infinity, max = Infinity}) => Math.min(max, Math.max(min, value)),
  equals: ({a, b}) => JSON.stringify(a ?? null) === JSON.stringify(b ?? null),
  compare: ({a, b, op, operator}) =>
    ({lt: a < b, lte: a <= b, gt: a > b, gte: a >= b, eq: a === b, neq: a !== b, '<': a < b, '<=': a <= b, '>': a > b, '>=': a >= b, '==': a === b, '!=': a !== b})[op ?? operator], // prettier-ignore
  select: ({condition, then, else: other}) => (condition ? then : other),
  aggregate: ({items, op, field, weightField}) => {
    const at = (x, f) => f.split('/').filter(Boolean).reduce(own, x);
    const list = (items ?? []).map(
      x => +(field ? at(x, field) : x) * (weightField ? +at(x, weightField) : 1),
    );
    const sum = list.reduce((a, b) => a + b, 0);
    if (op === 'count') return field ? (items ?? []).filter(x => at(x, field)).length : list.length;
    return {
      sum,
      avg: list.length ? sum / list.length : 0,
      min: Math.min(...list),
      max: Math.max(...list),
    }[op];
  },
};
/** Functions that a larger catalog could have. Used only to test how far Express gets with them. */
const list = x => (Array.isArray(x) ? x : Object.values(x ?? {}));
export const MORE = {
  sort: ({items, field, descending}) =>
    list(items).slice().sort((a, b) => (a[field] > b[field] ? 1 : a[field] < b[field] ? -1 : 0) * (descending ? -1 : 1)), // prettier-ignore
  filter: ({items, field, op, value}) =>
    list(items).filter(i => (op === 'eq' ? i[field] === value : op === 'neq' ? i[field] !== value : FUNCTIONS.compare({a: i[field], b: value, op}))), // prettier-ignore
  power: ({base, exponent}) => base ** exponent,
  sine: ({angle}) => Math.sin(angle),
  doAll: () => null, // its steps ran as its arguments
};

const INPUTS = {
  TextField: 'value', Search: 'inputText', Slider: 'value', Checkbox: 'checked', Switch: 'checked',
  Datepicker: 'value', Timepicker: 'value', RadioButton: 'value',
  OptionSelector: 'selectedValues', SegmentedButton: 'selectedValues',
}; // prettier-ignore

export class Surface {
  components = new Map();
  data = {};
  errors = [];
  loaded = [];
  refused = [];

  /** `onAction` gets the action message, and the data model beside it. `onData` hears of changes that
   * people make. `allowUrl` says whether an address may be loaded, once it is known in full. */
  constructor({
    onAction,
    onData,
    allowUrl = () => false,
    allowFrame = () => false,
    functions = {},
    inputs = {},
  }) {
    Object.assign(this, {onAction, onData, allowUrl, allowFrame, functions});
    this.inputs = {...INPUTS, ...inputs};
  }

  apply(message) {
    const {createSurface: made, updateComponents: update, updateDataModel: change} = message;
    if (made) {
      this.id = made.surfaceId;
      this.data = structuredClone(made.dataModel ?? {});
    }
    for (const c of (made ?? update)?.components ?? []) this.components.set(c.id, c);
    if (change) this.write(change.path ?? '/', change.value);
  }

  read(path, scope = '') {
    const full = path.startsWith('/') ? path : `${scope}/${path}`;
    return full.split('/').filter(Boolean).reduce(own, this.data);
  }

  write(path, value, scope = '') {
    const keys = (path.startsWith('/') ? path : `${scope}/${path}`).split('/').filter(Boolean);
    if (keys.length === 0) return void (this.data = value);
    const last = keys.pop();
    let at = this.data;
    if ([...keys, last].some(k => UNSAFE.has(k))) throw new Error(`Not a path: ${path}`);
    for (const k of keys) at = own(at, k) ?? (at[k] = {});
    if (value === null) delete at[last];
    else at[last] = structuredClone(value);
  }

  resolve(value, scope, index) {
    if (Array.isArray(value)) return value.map(v => this.resolve(v, scope, index));
    if (value === null || typeof value !== 'object') return value;
    // The Express compiler wraps functions that are inside an action's function.
    if ('functionCall' in value) return this.resolve(value.functionCall, scope, index);
    if ('@path' in value) return this.read(value['@path'], scope);
    if ('@call' in value) return this.call(value['@call'], value.args ?? {}, scope, index);
    return Object.fromEntries(
      Object.entries(value).map(([k, v]) => [k, this.resolve(v, scope, index)]),
    );
  }

  call(name, args, scope, index) {
    if (name === '@index') return index + (args.offset ?? 0);
    if (name === 'doIf' && this.functions.sort)
      return this.resolve(
        this.resolve(args.condition, scope, index) ? args.then : (args.else ?? null),
        scope,
        index,
      );
    const given = this.resolve(args, scope, index);
    if (name === 'formatString') return this.format(args.value, scope, index);
    if (name === 'setValue') return void this.write(args.path, given.value ?? null, scope);
    if (name === 'toggleValue')
      return void this.write(args.path, !this.read(args.path, scope), scope);
    if (name === 'adjustValue')
      return void this.write(
        args.path,
        FUNCTIONS.clamp({...given, value: (this.read(args.path, scope) ?? 0) + given.delta}),
        scope,
      );
    if (name === 'append' || name === 'prepend' || name === 'removeWhere') {
      const items = list(this.read(args.path, scope));
      const next = {append: [...items, given.value], prepend: [given.value, ...items], removeWhere: items.filter(i => i[args.field] !== given.value)}; // prettier-ignore
      return void this.write(args.path, next[name], scope);
    }
    if (Object.hasOwn(this.functions, name)) return this.functions[name](given);
    if (name === 'openUrl') return void this.visit(given.url);
    if (!Object.hasOwn(FUNCTIONS, name)) throw new Error(`Unknown function ${name}`);
    return FUNCTIONS[name](given);
  }

  visit(url) {
    const allowed = this.allowUrl(url);
    (allowed ? this.loaded : this.refused).push(url);
    return allowed;
  }

  /** `${/path}`, `${relative}`, `${name(arg: value)}`, and these inside each other. */
  format(text, scope, index) {
    let i = 0;
    const space = () => { while (/\s/.test(text[i] ?? '')) i++; }; // prettier-ignore
    const term = () => {
      space();
      if (text.startsWith('${', i)) {
        i += 2;
        const value = term();
        space();
        if (text[i++] !== '}') throw new Error(`Bad formatString: ${text}`);
        return value;
      }
      const rest = text.slice(i);
      const quoted = rest.match(/^(['"])(.*?)\1/);
      if (quoted) return ((i += quoted[0].length), quoted[2]);
      const number = rest.match(/^-?\d+(\.\d+)?/);
      if (number) return ((i += number[0].length), +number[0]);
      const word = rest.match(/^(true|false|null)\b/);
      if (word) return ((i += word[0].length), JSON.parse(word[0]));
      const called = rest.match(/^(@?[A-Za-z_]\w*)\(/);
      if (called) {
        i += called[0].length;
        const args = {};
        for (space(); text[i] !== ')'; space()) {
          const name = text.slice(i).match(/^(\w+)\s*:/);
          if (!name) throw new Error(`Bad formatString: ${text}`);
          i += name[0].length;
          args[name[1]] = term();
          space();
          if (text[i] === ',') i++;
        }
        i++;
        return this.call(called[1], args, scope, index);
      }
      const path = rest.match(/^[/\w@.-]+/);
      if (!path) throw new Error(`Bad formatString: ${text}`);
      i += path[0].length;
      return this.read(path[0], scope);
    };
    let out = '';
    while (i < text.length) {
      if (text.startsWith('${', i)) out += term() ?? '';
      else {
        if (text.startsWith('\\${', i)) (i++, (out += text[i++]));
        out += text[i++];
      }
    }
    return out;
  }

  /** Everything that shows, top to bottom, with its values. */
  shown() {
    const flat = node => [Object.assign(node, {inside: node.nodes.flatMap(flat)}), ...node.inside];
    return this.tree().flatMap(flat);
  }

  /** The components that show, as a tree. An empty list if this one is hidden. */
  tree(id = 'root', scope = '', index = 0) {
    const c = this.components.get(id);
    if (!c) return (this.errors.push(`There is no component ${id}`), []);
    const {children, action, '@checks': checks = [], ...rest} = c;
    const props = this.resolve(rest, scope, index);
    if (props.visible === false) return [];
    const failed = checks.find(k => !this.resolve(k.condition, scope, index));
    let nodes = [];
    if (Array.isArray(children)) nodes = children.flatMap(k => this.tree(k, scope, index));
    else if (children) {
      const list = children.path.startsWith('/') ? children.path : `${scope}/${children.path}`;
      nodes = Object.keys(this.read(list) ?? {}).flatMap(k =>
        this.tree(children.componentId, `${list}/${k}`, +k),
      );
    }
    const act = () => this.act(id, action, scope, index);
    const input = this.inputs[c.component];
    const change = value => {
      const bound = c[input]?.['@path'];
      if (bound) this.write(bound, value, scope);
      if (action) act();
      else this.onData?.(this.data);
    };
    if (c.component === 'Image') props.allowed = this.visit(props.url);
    if (c.component === 'Frame') props.allowed = this.allowFrame();
    const node = {
      id,
      key: `${scope}#${id}`,
      type: c.component,
      props,
      nodes,
      failed: failed?.message,
    };
    return [Object.assign(node, {tap: action && act, change: input && change})];
  }

  /** Runs the action of a component: one event, or one function. */
  act(id, action, scope, index) {
    if (Array.isArray(action))
      return this.errors.push(`${id} has two actions, and A2UI allows one`);
    if (action.functionCall) {
      this.resolve(action, scope, index);
      return this.onData?.(this.data);
    }
    const {name, context} = action.event;
    const about = {
      name,
      surfaceId: this.id,
      sourceComponentId: id,
      timestamp: new Date().toISOString(),
    };
    const message = {
      version: '1.0',
      action: {...about, context: this.resolve(context ?? {}, scope, index)},
    };
    return this.onAction(message, this.data);
  }
}
