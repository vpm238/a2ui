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

// Turns a page into plain A2UI, if the functions of the catalog are enough for its logic. Then no code is
// sent to the device, and no sandbox is needed. Throws NeedsCode, with the reason, if they are not enough.
//
// State becomes data, `{bill * 2}` becomes a call of `multiply`, `onChange={setBill}` becomes a binding, and
// `onClick={() => send('book', {bill})}` becomes an event. Lists and values that never change are worked out here,
// and so are `props`, which hold the data that the app has for this request.
import {HOST, parsePage} from './compile_page.mjs';

export class NeedsCode extends Error {}
const no = why => {
  throw new NeedsCode(why);
};

const INPUTS = {
  TextField: 'value', Slider: 'value', Checkbox: 'checked', Switch: 'checked', Search: 'inputText',
  Datepicker: 'value', Timepicker: 'value', RadioButton: 'value', OptionSelector: 'selectedValues', SegmentedButton: 'selectedValues',
}; // prettier-ignore
const TEXTS = {Text: 'text', Button: 'labelText', Badge: 'text', Banner: 'text'};
const SLOTS = new Set(['Column', 'Row', 'Card', 'Dialog', 'ButtonGroup']);
const MATH = {'+': 'add', '-': 'subtract', '*': 'multiply', '/': 'divide'};
const COMPARE = {'<': 'lt', '<=': 'lte', '>': 'gt', '>=': 'gte'};
const FOLD = {
  '+': (a, b) => a + b, '-': (a, b) => a - b, '*': (a, b) => a * b, '/': (a, b) => a / b, '%': (a, b) => a % b,
  '<': (a, b) => a < b, '<=': (a, b) => a <= b, '>': (a, b) => a > b, '>=': (a, b) => a >= b,
  '===': (a, b) => a === b, '!==': (a, b) => a !== b,
}; // prettier-ignore

// What an expression can be: known now, or a dynamic A2UI value with the type that JavaScript would give it.
const known = value => ({known: true, value});
const dynamic = (value, type) => ({value, type});
const call = (name, args, type) => dynamic({'@call': name, args}, type);
const typeOf = x => (x.known ? typeof x.value : x.type);
const plain = x => x.known && (x.value === null || typeof x.value !== 'object');
const own = (o, k) =>
  o !== null && typeof o === 'object' && Object.hasOwn(o, k)
    ? o[k]
    : no(`"${String(k)}" is not in the data`);

/** How the page uses its setters. `listed`: those of inputs that keep a list. `above`: whether one keeps a number above 0. */
function readUse(trees) {
  const listed = new Set();
  const uses = new Map(); // a setter -> whether each use keeps a number above 0
  const use = (name, ok) => uses.set(name, [...(uses.get(name) ?? []), ok]);
  const least = n => n?.type === 'Literal' && n.value > 0;
  const seen = new Set();
  (function find(n) {
    if (Array.isArray(n)) return n.forEach(find);
    if (!n || typeof n.type !== 'string') return;
    if (n.type === 'JSXOpeningElement') {
      const of = Object.fromEntries(
        n.attributes.map(a => [a.name?.name, a.value?.expression ?? a.value]),
      );
      const set = of.onChange?.type === 'Identifier' && of.onChange;
      if (set) {
        seen.add(set);
        use(set.name, n.name.name === 'Slider' && least(of.min));
        if (/^(SegmentedButton|OptionSelector)$/.test(n.name.name) && !('multiSelect' in of))
          listed.add(set.name);
      }
    }
    if (n.type === 'CallExpression' && n.callee.type === 'Identifier') {
      const [next] = n.arguments;
      const clamped =
        next?.type === 'CallExpression' &&
        next.callee.property?.name === 'max' &&
        next.arguments.some(least);
      const more =
        next?.type === 'BinaryExpression' &&
        next.operator === '+' &&
        `set${next.left.name}`.toLowerCase() === n.callee.name.toLowerCase() &&
        least(next.right);
      seen.add(n.callee);
      use(n.callee.name, clamped || more);
    }
    if (n.type === 'ArrayPattern') return;
    if (n.type === 'Identifier' && !seen.has(n)) use(n.name, false);
    for (const [key, value] of Object.entries(n)) if (key !== 'type') find(value);
  })(trees);
  return {listed, above: set => (uses.get(set) ?? []).every(Boolean)};
}

export function compilePlain(source, {surfaceId, catalogId, values: inputs = {}, properties = {}}) {
  const {frames, script, body} = parsePage(source);
  const {listed, above} = readUse([script, body]);
  const [data, components] = [{}, []];
  let count = 0;

  function look(name, scope) {
    for (let s = scope; s; s = s.up) if (Object.hasOwn(s.names, name)) return s.names[name];
    return no(`${name} is not a catalog function`);
  }
  const value = (node, scope) => {
    const x = evaluate(node, scope);
    return x.kind ? no('A function is used as a value') : x;
  };
  const number = x => (typeOf(x) === 'number' ? x.value : no('It calculates with something that is not a number')); // prettier-ignore
  const truth = x =>
    x.known ? known(Boolean(x.value))
    : x.type === 'boolean' ? x
    : x.type === 'number' ? call('compare', {a: x.value, b: 0, op: 'neq'}, 'boolean')
    : x.type === 'string' ? call('not', {value: call('equals', {a: x.value, b: ''}).value}, 'boolean')
    : no('It tests a list or an object'); // prettier-ignore

  const quote = v =>
    /[\\{}]|'.*"|".*'/.test(v)
      ? no('A text in a text has quotes or braces')
      : v.includes("'")
        ? `"${v}"`
        : `'${v}'`;
  /** Texts and values, one after the other, as one text. */
  function join(parts) {
    if (parts.every(plain)) return known(parts.map(p => String(p.value)).join(''));
    const inner = v =>
      typeof v === 'string' ? quote(v)
      : v === null || typeof v !== 'object' ? String(v)
      : '@path' in v ? v['@path']
      : `${v['@call']}(${Object.entries(v.args).map(([k, a]) => `${k}: ${inner(a)}`).join(', ')})`; // prettier-ignore
    const text = parts
      .map(p =>
        p.known
          ? String(p.value).replaceAll('${', '\\${')
          : p.value['@call'] === 'formatString'
            ? p.value.args.value
            : `\${${inner(p.value)}}`,
      ) // prettier-ignore
      .join('');
    return call('formatString', {value: text}, 'string');
  }

  const FUNCTIONS = {
    'Math.round': ([x]) =>
      x.known ? known(Math.round(x.value)) : call('round', {value: number(x)}, 'number'),
    'Math.max': ([a, b]) => clamp(a, b, 'min', Math.max),
    'Math.min': ([a, b]) => clamp(a, b, 'max', Math.min),
    currency: ([x, code = known('USD'), decimals = known(2)]) =>
      call('formatCurrency', {value: number(x), currency: code.value, decimals: decimals.value}, 'string'), // prettier-ignore
    number: ([x, decimals]) =>
      call('formatNumber', {value: number(x), ...(decimals && {decimals: decimals.value})}, 'string'), // prettier-ignore
    date: ([x, format = known('MMM d, yyyy')]) =>
      call('formatDate', {value: x.value, format: format.value}, 'string'),
  };
  function clamp(a, b, side, run) {
    if (a?.known && b?.known) return known(run(a.value, b.value));
    const [x, limit] = a.known ? [b, a] : [a, b];
    return call('clamp', {value: number(x), [side]: number(limit)}, 'number');
  }
  function apply(f, args, scope) {
    if (f?.kind !== 'function') no('It calls something that is not one of its functions');
    const {node} = f;
    if (node.async || node.generator) no('It waits for an answer');
    const names = {};
    node.params.forEach((p, i) => {
      if (p.type !== 'Identifier') no('A function takes its arguments apart');
      names[p.name] = args[i] ?? known(undefined);
    });
    const inside = {names, up: f.scope};
    const {body} = node;
    if (body.type !== 'BlockStatement') return evaluate(body, inside);
    const last = body.body.at(-1);
    if (last?.type !== 'ReturnStatement') no('A handler does several things');
    declare(body.body.slice(0, -1), inside);
    return evaluate(last.argument, inside);
  }

  function evaluate(node, scope) {
    const at = n => evaluate(n, scope);
    switch (node.type) {
      case 'Literal':
        return node.regex ? no('It uses a pattern') : known(node.value);
      case 'Identifier':
        return node.name === 'undefined' ? known(undefined) : look(node.name, scope);
      case 'ArrowFunctionExpression':
      case 'FunctionExpression':
        return {kind: 'function', node, scope};
      case 'TemplateLiteral':
        return join(
          node.quasis.flatMap(
            (q, i) =>
            [known(q.value.cooked), ...(node.expressions[i] ? [value(node.expressions[i], scope)] : [])], // prettier-ignore
          ),
        );
      case 'ArrayExpression': {
        const items = node.elements.map(e => (e.type === 'SpreadElement' ? no('It copies a list') : value(e, scope))); // prettier-ignore
        return items.every(i => i.known) ? known(items.map(i => i.value)) : no('A list has values that change'); // prettier-ignore
      }
      case 'ObjectExpression': {
        const out = {};
        for (const p of node.properties) {
          if (p.type !== 'Property' || p.computed) no('It copies an object');
          const x = value(p.value, scope);
          out[p.key.name ?? p.key.value] = x.known ? x.value : no('An object has values that change'); // prettier-ignore
        }
        return known(out);
      }
      case 'UnaryExpression': {
        if (node.operator === '!') {
          const x = truth(value(node.argument, scope));
          return x.known ? known(!x.value) : call('not', {value: x.value}, 'boolean');
        }
        const x = value(node.argument, scope);
        if (node.operator !== '-') no(`It uses ${node.operator}`);
        return x.known ? known(-x.value) : call('subtract', {a: 0, b: number(x)}, 'number');
      }
      case 'BinaryExpression': {
        const [a, b, op] = [value(node.left, scope), value(node.right, scope), node.operator];
        if (a.known && b.known && FOLD[op]) return known(FOLD[op](a.value, b.value));
        if (op === '+' && (typeOf(a) === 'string' || typeOf(b) === 'string')) return join([a, b]);
        // `divide` gives 0 for a division by 0. JavaScript doesn't.
        if (op === '/' && !(b.known && b.value !== 0) && !b.above)
          no('It may divide by zero, which the catalog answers with 0');
        if (MATH[op]) return call(MATH[op], {a: number(a), b: number(b)}, 'number');
        if (COMPARE[op]) return call('compare', {a: number(a), b: number(b), op: COMPARE[op]}, 'boolean'); // prettier-ignore
        const equal = {a: a.value, b: b.value};
        if (op === '===') return call('equals', equal, 'boolean');
        if (op === '!==') return call('not', {value: call('equals', equal).value}, 'boolean');
        return no(`It uses ${op}`);
      }
      case 'LogicalExpression': {
        const [a, op] = [value(node.left, scope), node.operator];
        if (op === '??') return a.known ? (a.value ?? null) === null ? at(node.right) : a : no('It uses ??'); // prettier-ignore
        if (a.known) return Boolean(a.value) === (op === '&&') ? at(node.right) : a;
        const values = [truth(a).value, truth(value(node.right, scope)).value];
        return call(op === '&&' ? 'and' : 'or', {values}, 'boolean');
      }
      case 'ConditionalExpression': {
        const test = truth(value(node.test, scope));
        if (test.known) return at(test.value ? node.consequent : node.alternate);
        const [a, b] = [value(node.consequent, scope), value(node.alternate, scope)];
        if (typeOf(a) !== typeOf(b)) no('A choice gives two kinds of values');
        return call('select', {condition: test.value, then: a.value, else: b.value}, typeOf(a));
      }
      case 'MemberExpression': {
        const of = value(node.object, scope);
        const key = node.computed ? value(node.property, scope) : known(node.property.name);
        if (!key.known) no('It looks something up by a value that changes');
        if (of.known && Array.isArray(of.value) && key.value === 'length') return known(of.value.length); // prettier-ignore
        if (of.known) return known(own(of.value, key.value));
        if (!of.sample) no(`It reads ${String(key.value)} of a value that changes`);
        return bound(`${of.value['@path']}/${key.value}`, own(of.sample, key.value));
      }
      case 'CallExpression': {
        const {callee} = node;
        const args = node.arguments.map(a => at(a));
        const name = callee.type === 'MemberExpression' && !callee.computed ? `${callee.object.name}.${callee.property.name}` : callee.name; // prettier-ignore
        if (Object.hasOwn(FUNCTIONS, name)) return FUNCTIONS[name](args);
        if (callee.type === 'MemberExpression') no(`It uses .${callee.property.name}()`);
        return apply(look(callee.name, scope), args, scope);
      }
      default:
        return no(`It uses ${node.type}`);
    }
  }
  /** A value of the data model. `sample` is what it starts with, which gives its type. */
  function bound(path, sample) {
    const type = sample === null ? no('A value starts as null') : typeof sample;
    return {...dynamic({'@path': path}, type), ...(type === 'object' && {sample})};
  }

  function declare(statements, scope) {
    for (const s of statements) {
      if (s.type === 'FunctionDeclaration')
        scope.names[s.id.name] = {kind: 'function', node: s, scope};
      else if (s.type === 'VariableDeclaration')
        for (const {id, init} of s.declarations) {
          if (init?.type === 'CallExpression' && init.callee.name === 'useState') {
            const first = init.arguments[0] ? value(init.arguments[0], scope) : known(null);
            const [name, set] = id.elements.map(e => e?.name);
            data[name] = first.known ? first.value : no('State starts with a value that changes');
            // SegmentedButton and OptionSelector keep a list. The page keeps its only value.
            const path = listed.has(set) ? `/${name}/0` : `/${name}`;
            const it = {...bound(path, data[name]), above: data[name] > 0 && above(set)};
            if (listed.has(set)) data[name] = [data[name]];
            scope.names[name] = it;
            if (set) scope.names[set] = {kind: 'setter', path, state: it};
          } else if (id.type !== 'Identifier') no('It takes an object or a list apart');
          else later(scope, id.name, init);
        }
      else no(s.expression?.callee?.name === 'useEffect' ? 'It runs when the screen opens or changes' : `It uses ${s.type}`); // prettier-ignore
    }
  }
  /** Constants are worked out at their first use. One that no plain screen could need stays unused. */
  function later(scope, name, init) {
    let made;
    Object.defineProperty(scope.names, name, {
      enumerable: true,
      get: () => (made ??= evaluate(init, scope)),
    });
  }

  /** One action: an event for the app, or one change of the data. */
  function action(node, scope) {
    const f = evaluate(node, scope);
    if (f.kind !== 'function') no('A handler is not a function');
    let [body, inside] = [f.node.body, {names: {}, up: f.scope}];
    if (f.node.async) no('It waits for an answer');
    if (body.type === 'BlockStatement') {
      if (body.body.length !== 1) no('One tap does several things');
      body = body.body[0].expression ?? no('A handler has a condition');
    }
    if (body.type !== 'CallExpression') no('A handler does something other than a call');
    const args = body.arguments;
    if (body.callee.name === 'send') {
      const context = Object.fromEntries(
        (args[1]?.properties ?? []).map(
          p =>
          p.type === 'Property' && !p.computed ? [p.key.name ?? p.key.value, value(p.value, inside).value] : no('An event copies an object'), // prettier-ignore
        ),
      );
      if (args[1] && args[1].type !== 'ObjectExpression') no('An event gets a whole object');
      const name = value(args[0], inside);
      return {event: {name: name.known ? name.value : no('The name of an event changes'), context}};
    }
    if (body.callee.type !== 'Identifier') no('A handler asks the app for something');
    const target = look(body.callee.name, inside);
    if (target.kind === 'function') return action({...target.node, type: 'ArrowFunctionExpression'}, target.scope); // prettier-ignore
    if (target.kind !== 'setter') no('A handler does something other than set a value');
    const next = value(args[0], inside);
    return {functionCall: {'@call': 'setValue', args: {path: target.path, value: next.value}}};
  }

  /** Components of one part of the page. Gives their ids. */
  function draw(node, scope, visible) {
    if (node.type === 'Text line') return [text(node, scope, visible)];
    if (node.type === 'JSXText') return no('Text stands outside of a component');
    if (node.type === 'JSXExpressionContainer') return draw(node.expression, scope, visible);
    if (node.type === 'JSXEmptyExpression') return [];
    if (node.type === 'JSXFragment') return node.children.filter(solid).flatMap(n => draw(n, scope, visible)); // prettier-ignore
    if (node.type === 'JSXElement')
      return HOST.has(node.openingElement.name.name)
        ? [element(node, scope, visible)]
        : component(node, scope, visible);
    if (node.type === 'LogicalExpression' && node.operator === '&&') {
      const test = truth(value(node.left, scope));
      if (test.known) return test.value ? draw(node.right, scope, visible) : [];
      return draw(node.right, scope, both(visible, test));
    }
    if (node.type === 'ConditionalExpression') {
      const test = truth(value(node.test, scope));
      if (test.known) return draw(test.value ? node.consequent : node.alternate, scope, visible);
      const not = call('not', {value: test.value}, 'boolean');
      return [
        ...draw(node.consequent, scope, both(visible, test)),
        ...draw(node.alternate, scope, both(visible, not)),
      ];
    }
    if (node.type === 'Literal' && (node.value === null || typeof node.value === 'boolean')) return []; // prettier-ignore
    if (node.type === 'CallExpression' && node.callee.property?.name === 'map') {
      const list = value(node.callee.object, scope);
      if (!list.known) no('It repeats a list that changes');
      const f = evaluate(node.arguments[0], scope);
      return list.value.flatMap((item, i) => {
        const names = {};
        [known(item), known(i)].forEach((x, k) => {
          const p = f.node?.params[k];
          if (p?.type === 'Identifier') names[p.name] = x;
          else if (p?.type === 'ObjectPattern')
            for (const {key, value: to} of p.properties) names[to.name] = known(own(item, key.name)); // prettier-ignore
          else if (p?.type === 'ArrayPattern')
            p.elements.forEach((e, n) => e && (names[e.name] = known(own(item, n)))); // prettier-ignore
          else if (p) no('It takes an item apart');
        });
        return f.node?.body.type !== 'BlockStatement' ? draw(f.node.body, {names, up: f.scope}, visible) : no('It repeats with statements'); // prettier-ignore
      });
    }
    return no(`It shows the result of ${node.type}`);
  }
  const both = (a, b) => (a ? call('and', {values: [a.value, b.value]}, 'boolean') : b);
  const solid = n => n.type !== 'JSXText' || n.value.trim() !== '';
  const add = (type, props, visible) => {
    const made = {id: `c${count++}`, component: type, ...props};
    if (visible) made.visible = visible.value;
    components.push(made);
    return made.id;
  };
  /** The text between two tags, as JSX reads it. */
  const words = (children, scope) =>
    join(
      children.flatMap(n => {
        if (n.type === 'JSXText') {
          const lines = n.value.split('\n');
          const text = lines.map((l, i) => (i > 0 ? l.trimStart() : l)).map((l, i) => (i < lines.length - 1 ? l.trimEnd() : l)).filter(Boolean).join(' '); // prettier-ignore
          return text ? [known(text)] : [];
        }
        if (n.type === 'JSXExpressionContainer' && n.expression.type !== 'JSXEmptyExpression') {
          const x = value(n.expression, scope);
          return x.known && [null, undefined, true, false].includes(x.value) ? [] : [x];
        }
        return n.type === 'JSXExpressionContainer' ? [] : no('A text has a component in it');
      }),
    );
  function text({style, parts}, scope, visible) {
    const all = parts.map(p => (typeof p === 'string' ? known(p) : value(p, scope)));
    const props = {text: join(all).value};
    return add('Text', style ? {...props, textStyle: `sys-typescale-${style}`} : props, visible);
  }

  /** A component that the page defines: its markup, with the properties in place. */
  function component(node, scope, visible) {
    const f = look(node.openingElement.name.name, scope);
    if (f.kind !== 'function') no('A component of the page is not a function');
    if (node.children.some(solid)) no('A component of the page has children');
    const given = {};
    for (const a of node.openingElement.attributes) {
      if (a.type === 'JSXSpreadAttribute') no('It copies properties');
      const inner = a.value?.type === 'JSXExpressionContainer' ? a.value.expression : a.value;
      given[a.name.name] = inner ? evaluate(inner, scope) : known(true);
    }
    const names = {};
    const [p] = f.node.params;
    if (p?.type === 'ObjectPattern')
      for (const {key, value: to} of p.properties) names[to.name ?? no('A property has a default')] = given[key.name] ?? known(undefined); // prettier-ignore
    else if (p) no('A component takes its properties as one object');
    const inside = {names, up: f.scope};
    let {body} = f.node;
    if (body.type === 'BlockStatement') {
      const last = body.body.at(-1);
      if (last?.type !== 'ReturnStatement') no('A component of the page has conditions');
      declare(body.body.slice(0, -1), inside);
      body = last.argument;
    }
    return draw(body, inside, visible);
  }

  function element(node, scope, visible) {
    const type = node.openingElement.name.name;
    const input = inputs[type] ?? INPUTS[type];
    const many = input === 'selectedValues';
    const props = {};
    let [change, current] = [];
    for (const a of node.openingElement.attributes) {
      if (a.type === 'JSXSpreadAttribute') no('It copies properties');
      const name = a.name.name;
      const inner = a.value?.type === 'JSXExpressionContainer' ? a.value.expression : a.value;
      if (name === 'key') continue;
      if (name === 'onClick') props.action = action(inner, scope);
      else if (name === 'onChange') change = evaluate(inner, scope);
      else if (inner?.type === 'JSXElement') [props[name]] = draw(inner, scope);
      else {
        const x = inner === null || inner === undefined ? known(true) : value(inner, scope);
        if (name === input || (many && name === 'value')) current = x;
        else if (name === 'visible') visible = visible ? both(visible, truth(x)) : truth(x);
        else if (x.value !== undefined && x.value !== null) props[name] = x.value;
      }
    }
    if (change) {
      if (change.kind !== 'setter') no('A change of an input does more than set a value');
      if (current?.value?.['@path'] !== change.path) no('An input shows another value than it sets'); // prettier-ignore
      if (type === 'TextField' && change.state.type !== 'string') no('A text field sets a number');
      props[input] =
        many && !props.multiSelect ? {'@path': change.path.replace(/\/0$/, '')} : current.value;
    } else if (current) props[input] = many ? [current.value].flat() : current.value;
    if (TEXTS[type]) {
      const said = words(node.children, scope);
      if (!said.known || said.value !== '') props[TEXTS[type]] = said.value;
    } else if (SLOTS.has(type)) {
      props.children = node.children.filter(solid).flatMap(
        n =>
        n.type === 'JSXText' ? [text({parts: [n.value.trim()]}, scope)] : draw(n, scope), // prettier-ignore
      );
    }
    return add(type, props, visible);
  }

  const top = {
    names: {
      props: known(properties),
      ...Object.fromEntries(Object.entries(frames).map(([k, html]) => [k, known(html)])),
    },
  };
  declare(script, top);
  const children = body.flatMap(n => draw(n, top));
  components.unshift({id: 'root', component: 'Column', children});
  return [{version: '1.0', createSurface: {surfaceId, catalogId, components, dataModel: data}}];
}
