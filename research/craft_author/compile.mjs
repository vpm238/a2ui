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

/**
 * Compiles a page, which holds text, layout and logic in one file, to a Craft template and, only if
 * it needs any, a module of code for the sandbox.
 *
 * The rule for who does what: a value or a handler that Craft can express goes into the template.
 * Everything else goes to the sandbox, with the state that it touches. Whatever this can't place is
 * an error with a hint, and never a guess.
 */

import {Parser} from 'acorn';
import jsx from 'acorn-jsx';

import {COMPONENT_ALIASES, COMPONENTS, FORMATS, PROP_ALIASES, PURE} from './catalog.mjs';

const JSX = Parser.extend(jsx());
const OPTIONS = {ecmaVersion: 2022, sourceType: 'module', allowAwaitOutsideFunction: false};

export class PageError extends Error {
  constructor(message, source, offset) {
    const line = source === undefined ? 0 : source.slice(0, offset).split('\n').length;
    super(line ? `Line ${line}: ${message}` : message);
    this.line = line;
  }
}

/** Raised for what Craft can't express. The caller moves that part to the sandbox. */
class NotCraft extends Error {}

/**
 * @param {string} source
 * @returns {{craft: string, logic: string | null, data: object, report: {local: string[], shared: string[], moved: string[]}}}
 */
export function compile(source) {
  const page = new Page(source);
  // Moving one thing to the sandbox can move the state it reads, and so other things.
  for (let round = 0; round < 50; round++) {
    const before = page.size();
    const craft = page.translate();
    if (page.size() === before) return page.output(craft);
  }
  throw new PageError('The page is too tangled to compile');
}

class Page {
  constructor(source) {
    this.source = source;
    this.states = new Map();
    this.setters = new Map();
    this.derived = new Map();
    this.functions = new Map();
    this.components = new Map();
    this.effects = [];
    /** Names of states and derived values that live in the sandbox. */
    this.shared = new Set();
    /** Loops whose rows need a value from the sandbox: node -> the sources of those values. */
    this.loops = new Map();
    this.split();
    this.declare();
  }

  fail(message, node) {
    throw new PageError(message, this.source, typeof node === 'number' ? node : node.start);
  }

  size() {
    let size = this.shared.size;
    for (const {values} of this.loops.values()) size += 1 + values.length;
    return size;
  }

  // The parts of a page: script blocks, and text with components in between.

  split() {
    const blank = text => text.replace(/[^\n]/g, ' ');
    let script = blank(this.source);
    let rest = this.source;
    for (const match of this.source.matchAll(/<script>([\s\S]*?)<\/script>/g)) {
      const at = match.index + '<script>'.length;
      script = script.slice(0, at) + match[1] + script.slice(at + match[1].length);
      rest =
        rest.slice(0, match.index) + blank(match[0]) + rest.slice(match.index + match[0].length);
    }
    this.script = script;
    this.program = this.parse(() => JSX.parse(script, OPTIONS));
    this.blocks = [];
    let at = 0;
    while (at < rest.length) {
      const line = rest.slice(at).match(/^[^\n]*/)[0];
      const start = at + line.length - line.trimStart().length;
      if (line.trim() === '') {
        at += line.length + 1;
      } else if (/^\s*(<[A-Za-z>]|\{)/.test(line)) {
        const node = this.parse(() => this.view(rest, this.rest(rest, start)));
        const isWrapped = rest[start] === '{';
        at = isWrapped ? rest.indexOf('}', node.end) + 1 : node.end;
        const tail = rest.slice(at).match(/^[^\n]*/)[0];
        if (tail.trim() === '') this.blocks.push({kind: 'jsx', node});
        // `{name} has {n} points` is text that starts with a value.
        else if (isWrapped) at = this.paragraph(rest, start);
        else this.fail('Put a component on lines of its own', at);
      } else {
        at = this.paragraph(rest, start);
      }
    }
    if (this.blocks.length === 0)
      this.fail('The page shows nothing. Write text or components after the script', 0);
  }

  /** Parses one view. The parser objects to a second one right after it, which a page can have. */
  view(text, start) {
    try {
      return JSX.parseExpressionAt(text, start, OPTIONS);
    } catch (error) {
      if (!/^Adjacent JSX/.test(error.message)) throw error;
      return JSX.parseExpressionAt(text.slice(0, error.pos), start, OPTIONS);
    }
  }

  rest(text, start) {
    return text[start] === '{' ? start + 1 : start;
  }

  paragraph(text, start) {
    const first = text.slice(start).match(/^[^\n]*/)[0];
    const single = /^(#{1,3}|[-*]|\d+\.)\s/.exec(first);
    const length = single
      ? first.length
      : text.slice(start).match(/^[\s\S]*?(?=\n\s*\n|\n\s*<[A-Z]|\n#|\n- |$(?![\s\S]))/)[0].length;
    const mark = single?.[1] ?? '';
    const from = start + (single && mark.startsWith('#') ? single[0].length : 0);
    this.blocks.push({
      kind: 'text',
      mark,
      start: from,
      parts: this.inline(text, from, start + length),
    });
    return start + length;
  }

  /** Text with `{values}` in it. */
  inline(text, start, end) {
    const parts = [];
    let from = start;
    for (let at = start; at < end; ) {
      if (text[at] !== '{') {
        at += 1;
        continue;
      }
      if (at > from) parts.push(text.slice(from, at));
      const node = this.parse(() => JSX.parseExpressionAt(text, at + 1, OPTIONS));
      parts.push(node);
      at = text.indexOf('}', node.end) + 1;
      from = at;
    }
    if (from < end) parts.push(text.slice(from, end));
    return parts.map(p =>
      typeof p === 'string' ? p.replace(/\*\*|__|`/g, '').replace(/\s*\n\s*/g, ' ') : p,
    );
  }

  parse(read) {
    try {
      return read();
    } catch (error) {
      if (error.pos === undefined) throw error;
      this.fail(error.message.replace(/ \(\d+:\d+\)$/, ''), error.pos);
    }
  }

  // The script.

  declare() {
    for (const node of this.program.body) {
      if (node.type === 'FunctionDeclaration') {
        const table = /^[A-Z]/.test(node.id.name) ? this.components : this.functions;
        table.set(node.id.name, node);
      } else if (node.type === 'VariableDeclaration') {
        for (const item of node.declarations) this.variable(item);
      } else if (node.type === 'ExpressionStatement' && callee(node.expression) === 'useEffect') {
        this.effects.push(node);
      } else if (node.type === 'ImportDeclaration') {
        this.fail('Nothing can be imported. Components, formats and tools are already there', node);
      } else {
        this.fail('Only const, function and useEffect can stand at the top of the script', node);
      }
    }
  }

  variable({id, init}) {
    if (id.type === 'ArrayPattern' && callee(init) === 'useState') {
      const [name, setter] = id.elements.map(e => e?.name);
      this.states.set(name, init.arguments[0] ?? null);
      if (setter) this.setters.set(setter, name);
      if (!isPlain(init.arguments[0])) this.shared.add(name);
      return;
    }
    if (id.type !== 'Identifier')
      this.fail('Give each const one name. Only useState gives two', id);
    if (['ArrowFunctionExpression', 'FunctionExpression'].includes(init?.type)) {
      (/^[A-Z]/.test(id.name) ? this.components : this.functions).set(id.name, init);
    } else {
      if (/^use[A-Z]/.test(callee(init) ?? ''))
        this.fail(`There is no ${callee(init)}. Use useState, useEffect and plain consts`, init);
      this.derived.set(id.name, init);
    }
  }

  // Names.

  /** What `name` means in `scope`: a loop's variable, a component's property, or something in the script. */
  look(name, scope) {
    for (let s = scope; s; s = s.outer) if (s.names.has(name)) return s.names.get(name);
    if (this.states.has(name)) return {kind: 'state', name};
    if (this.setters.has(name)) return {kind: 'setter', name: this.setters.get(name)};
    if (this.derived.has(name)) return {kind: 'derived', name, node: this.derived.get(name)};
    if (this.functions.has(name)) return {kind: 'function', name, node: this.functions.get(name)};
    return null;
  }

  // The template.

  translate() {
    this.moved = [];
    this.handlers = [];
    this.guards = [];
    const children = this.blocks.flatMap(block =>
      block.kind === 'jsx' ? this.children(block.node, null) : [this.text(block)],
    );
    if (this.effects.length > 0) for (const effect of this.effects) this.share(effect, null);
    const states = [...this.states].filter(([name]) => !this.shared.has(name));
    const initial =
      states.length === 0
        ? ''
        : ` { ${states.map(([n, init]) => `${n}: ${plain(init)}`).join(', ')} }`;
    return `import core;\nimport js;\n\nwidget root${initial} = Column(gap: 12, children: [\n${children.map(c => `  ${c},\n`).join('')}]);\n`;
  }

  text({mark, parts}) {
    const size = {'#': 'title', '##': 'title', '###': 'heading'}[mark] ?? 'body';
    return `Text(children: ${this.join(parts, null)}, size: "${size}")`;
  }

  /** Text and values as one text. */
  join(parts, scope) {
    const texts = parts
      .map(p => (typeof p === 'string' ? JSON.stringify(p) : this.value(p, scope)))
      .filter(t => t !== '""');
    if (texts.length === 0) return '""';
    const all = texts.reduce((a, b) => `concat(a: ${a}, b: ${b})`);
    return texts.length === 1 && !texts[0].startsWith('"') ? `concat(a: ${all}, b: "")` : all;
  }

  /** Views for a list of children, each an element or a spread. */
  children(node, scope) {
    if (node == null) return [];
    switch (node.type) {
      case 'JSXText': {
        const text = jsxText(node.value);
        return text ? [`Text(children: ${JSON.stringify(text)})`] : [];
      }
      case 'JSXExpressionContainer':
        return this.children(node.expression, scope);
      case 'JSXEmptyExpression':
        return [];
      case 'JSXFragment':
        return this.all(node.children, scope);
      case 'JSXElement':
        return this.element(node, scope);
      case 'LogicalExpression':
        if (node.operator === '&&' && hasViews(node.right)) {
          const test = this.condition(node.left, scope);
          return this.guarded(node.left, scope, '', () => this.children(node.right, scope)).map(
            child => `...if ${test}: ${child}`,
          );
        }
        break;
      case 'ConditionalExpression':
        if (hasViews(node)) {
          const test = this.condition(node.test, scope);
          return [
            ...this.guarded(node.test, scope, '', () => this.children(node.consequent, scope)).map(
              child => `...if ${test}: ${child}`,
            ),
            ...this.guarded(node.test, scope, '!', () => this.children(node.alternate, scope)).map(
              child => `...if not(value: ${test}): ${child}`,
            ),
          ];
        }
        break;
      case 'Literal':
        if (node.value === null || typeof node.value === 'boolean') return [];
        break;
      case 'Identifier': {
        const found = this.look(node.name, scope);
        if (found?.kind === 'property' && found.nodes) return this.all(found.nodes, found.scope);
        if (found?.kind === 'property' && hasViews(found.node))
          return this.children(found.node, found.scope);
        if (found?.kind === 'derived' && hasViews(found.node))
          return this.children(found.node, null);
        break;
      }
      case 'CallExpression':
        if (hasViews(node)) return this.repeat(node, scope);
        break;
    }
    return [`Text(children: concat(a: ${this.value(node, scope)}, b: ""))`];
  }

  /** Runs `body` for views that show only if `test` holds. The sandbox then works out no others. */
  guarded(test, scope, not, body) {
    this.guards.push({test, scope, not});
    const views = body();
    this.guards.pop();
    return views;
  }

  all(nodes, scope) {
    // Text and values next to each other, as in `{n} items`, are one text.
    const out = [];
    let run = [];
    const flush = () => {
      const isText = run.some(n => typeof n !== 'string' || n.trim());
      if (isText)
        out.push(
          run.length === 1 && typeof run[0] !== 'string'
            ? `Text(children: concat(a: ${this.value(run[0], scope)}, b: ""))`
            : `Text(children: ${this.join(trimEnds(run), scope)})`,
        );
      run = [];
    };
    for (const node of nodes) {
      if (node.type === 'JSXText') {
        const text = jsxText(node.value, true);
        if (text) run.push(text);
      } else if (
        node.type === 'JSXExpressionContainer' &&
        node.expression.type !== 'JSXEmptyExpression' &&
        !this.isView(node.expression, scope)
      ) {
        run.push(node.expression);
      } else {
        flush();
        out.push(...this.children(node, scope));
      }
    }
    flush();
    return out;
  }

  isView(node, scope) {
    if (hasViews(node)) return true;
    if (node.type !== 'Identifier') return false;
    const found = this.look(node.name, scope);
    if (found?.kind === 'property')
      return Boolean(found.nodes) || (found.node && this.isView(found.node, found.scope));
    return found?.kind === 'derived' && hasViews(found.node);
  }

  /** `list.map(x => <View/>)`, also after `.filter`. */
  repeat(node, scope) {
    const {
      callee: target,
      arguments: [callback],
    } = node;
    if (
      target.type !== 'MemberExpression' ||
      target.property.name !== 'map' ||
      !isFunction(callback)
    ) {
      this.fail('To make views from a list, write list.map(item => <Card/>)', node);
    }
    const body = returned(callback);
    if (!body)
      this.fail('A function in map must only return a view. Work values out before it', callback);
    const [name, index] = callback.params;
    const loop = {id: node, names: new Map(), outer: scope, depth: (scope?.depth ?? 0) + 1};
    const variable = `it${loop.depth}`;
    const known = this.loops.get(node);
    const item = {kind: 'item', loop: node, craft: known ? `${variable}.item` : variable};
    this.bind(name, item, loop.names);
    if (index) loop.names.set(index.name, {kind: 'index', loop: node, craft: `${variable}.index`});
    loop.variable = variable;
    loop.guards = this.guards.length;
    loop.list = {node: target.object, scope};
    loop.pattern = name ? this.source.slice(name.start, name.end) : '_';
    loop.index = index?.name ?? 'index';
    let list;
    if (known) {
      // The sandbox makes the rows, each with its item and what Craft can't work out.
      const values = known.values.map((v, i) => `e${i}: ${v}`);
      const rows = `(${this.code(target.object, scope)} ?? []).map((${loop.pattern}, ${loop.index}) => ({item: ${this.itemCode(name)}, index: ${loop.index}, ${values.join(', ')}}))`;
      list = this.move(rows, target.object, scope);
    } else {
      list = this.value(target.object, scope);
    }
    return this.children(body, loop).map(child => `...for ${variable} in ${list}: ${child}`);
  }

  /** Binds a name, or the names in `{a, b}`. */
  bind(pattern, item, names) {
    if (!pattern) return;
    if (pattern.type === 'Identifier') return void names.set(pattern.name, item);
    if (pattern.type !== 'ObjectPattern')
      this.fail('Give the item a name, or write {a, b}', pattern);
    for (const p of pattern.properties) {
      if (p.type !== 'Property' || p.value.type !== 'Identifier')
        this.fail('Only plain names can stand in {a, b}', p);
      names.set(p.value.name, {...item, craft: `${item.craft}.${p.key.name}`});
    }
  }

  itemCode(pattern) {
    if (!pattern) return '_';
    if (pattern.type === 'Identifier') return pattern.name;
    return `{${pattern.properties.map(p => `${p.key.name}: ${p.value.name}`).join(', ')}}`;
  }

  element(node, scope) {
    let name = node.openingElement.name.name ?? '';
    const properties = new Map();
    for (const a of node.openingElement.attributes) {
      if (a.type !== 'JSXAttribute') this.fail('Name each property. {...rest} is not supported', a);
      const value = a.value?.type === 'JSXExpressionContainer' ? a.value.expression : a.value;
      if (a.name.name !== 'key')
        properties.set(
          a.name.name,
          value ?? {type: 'Literal', value: true, start: a.start, end: a.end, isImplied: true},
        );
    }
    if (this.components.has(name)) return this.custom(name, node, properties, scope);
    name = COMPONENT_ALIASES[name] ?? name;
    const known = COMPONENTS[name];
    if (!known) {
      const hint = /^[a-z]/.test(name) ? ' HTML goes inside <Html>.' : '';
      this.fail(
        `There is no <${name}>.${hint} ${closest(name, [...Object.keys(COMPONENTS), ...this.components.keys()])}`,
        node,
      );
    }
    const out = [];
    for (const [written, value] of properties) {
      const key = written in known ? written : (PROP_ALIASES[written] ?? written);
      if (key === 'children' && written !== 'children' && node.children.length > 0) continue;
      const type = known[key];
      if (!type)
        this.fail(
          `<${name}> has no property ${written}. ${closest(written, Object.keys(known))}`,
          value,
        );
      if (type === 'handler') {
        const handler = this.handler(value, scope);
        if (handler) out.push(`${key}: ${handler}`);
      } else {
        out.push(
          `${key}: ${type === 'boolean' ? this.condition(value, scope) : this.value(value, scope)}`,
        );
      }
    }
    const kids = known.children;
    if (kids === 'views') {
      out.push(`children: [${this.all(node.children, scope).join(', ')}]`);
    } else if (kids === 'text' && node.children.length > 0) {
      const parts = node.children.flatMap(c => {
        if (c.type === 'JSXText') return [jsxText(c.value, true)];
        if (c.type === 'JSXExpressionContainer' && !hasViews(c.expression))
          return c.expression.type === 'JSXEmptyExpression' ? [] : [c.expression];
        this.fail(`<${name}> holds text only. Put views in a Row, Column or Card`, c);
      });
      out.push(`children: ${this.join(trimEnds(parts), scope)}`);
    } else if (kids === 'html') {
      const [only] = node.children.filter(c => c.type !== 'JSXText' || c.value.trim());
      const html = only?.expression;
      if (html?.type !== 'TemplateLiteral' || html.expressions.length > 0)
        this.fail('Write <Html>{`...`}</Html>, with plain HTML and no ${}', node);
      out.push(`children: ${JSON.stringify(html.quasis[0].value.cooked)}`);
    } else if (!kids && node.children.some(c => c.type !== 'JSXText' || c.value.trim())) {
      this.fail(`<${name}> has no children. ${closest('', Object.keys(known))}`, node);
    }
    return [`${name}(${out.join(', ')})`];
  }

  /** A component of the page itself: its view, with the properties put in. */
  custom(name, node, properties, scope) {
    const declaration = this.components.get(name);
    if ((this.nesting ?? 0) > 20) this.fail(`${name} uses itself without an end`, node);
    const body = returned(declaration);
    if (!body)
      this.fail(
        `${name} must only return a view. State and calculations go in the script, outside it`,
        declaration,
      );
    const names = new Map();
    const [given] = declaration.params;
    const property = key => {
      if (key === 'children') return {kind: 'property', nodes: node.children, scope};
      const value = properties.get(key) ?? null;
      return {
        kind: 'property',
        node: value ?? {type: 'Literal', value: null, start: node.start, end: node.start},
        scope,
      };
    };
    if (given?.type === 'ObjectPattern') {
      for (const p of given.properties) {
        const local = p.value.type === 'AssignmentPattern' ? p.value.left.name : p.value.name;
        const isGiven = properties.has(p.key.name) || p.key.name === 'children';
        const otherwise = p.value.type === 'AssignmentPattern' && !isGiven;
        names.set(
          local,
          otherwise ? {kind: 'property', node: p.value.right, scope: null} : property(p.key.name),
        );
      }
    } else if (given) {
      this.fail(`Write the properties of ${name} as {a, b}`, given);
    }
    this.nesting = (this.nesting ?? 0) + 1;
    const views = this.children(body, {names, outer: null, depth: scope?.depth ?? 0});
    this.nesting -= 1;
    return views;
  }

  // Values.

  /** A value for a property or a text: in Craft if it can be, and otherwise from the sandbox. */
  value(node, scope) {
    try {
      return this.craft(node, scope);
    } catch (error) {
      if (!(error instanceof NotCraft)) throw error;
      return this.move(this.code(node, scope), node, scope);
    }
  }

  condition(node, scope) {
    const value = this.value(node, scope);
    return this.type(node, scope) === 'boolean' ? value : `js::truthy(a: ${value})`;
  }

  /** Has the sandbox work out `code`, and gives where the template finds it. */
  move(code, node, scope) {
    this.share(node, scope);
    let loop = this.loopOf(node, scope);
    for (const guard of this.guards) {
      const other = this.loopOf(guard.test, guard.scope);
      if (other && other.depth > (loop?.depth ?? 0)) loop = other;
    }
    // The rows of a loop are only made if the conditions around the loop hold.
    const guards = this.guards.slice(loop?.guards ?? 0);
    for (const guard of guards) this.share(guard.test, guard.scope);
    if (guards.length > 0) {
      const tests = guards.map(g => `${g.not}(${this.code(g.test, g.scope)})`);
      code = `${tests.join(' && ')} ? ${code} : null`;
    }
    if (loop) {
      let entry = this.loops.get(loop.id);
      if (!entry) this.loops.set(loop.id, (entry = {values: []}));
      let at = entry.values.indexOf(code);
      if (at < 0) at = entry.values.push(code) - 1;
      return `${loop.variable}.e${at}`;
    }
    let at = this.moved.indexOf(code);
    if (at < 0) at = this.moved.push(code) - 1;
    return `data.v${at}`;
  }

  /** The innermost loop whose item or index `node` reads. */
  loopOf(node, scope) {
    let inner = null;
    this.each(node, scope, found => {
      if (found.kind !== 'item' && found.kind !== 'index') return;
      for (let s = scope; s; s = s.outer ?? null)
        if (s.id === found.loop && s.depth > (inner?.depth ?? 0)) inner = s;
      inner ??= this.findLoop(scope, found.loop);
    });
    return inner;
  }

  findLoop(scope, id) {
    for (let s = scope; s; s = s.outer) {
      if (s.id === id) return s;
      for (const n of s.names.values()) {
        const found = n.scope && this.findLoop(n.scope, id);
        if (found) return found;
      }
    }
    return null;
  }

  /** Calls `visit` for each name that `node` uses, also through properties and functions. */
  each(node, scope, visit, seen = new Set()) {
    for (const name of names(node)) {
      const found = this.look(name, scope);
      if (!found) continue;
      visit(found, name);
      if (found.kind === 'property' && found.node) this.each(found.node, found.scope, visit, seen);
      if ((found.kind === 'function' || found.kind === 'derived') && !seen.has(found.node)) {
        seen.add(found.node);
        this.each(found.node, null, visit, seen);
      }
    }
  }

  /** Moves the state that `node` uses to the sandbox. */
  share(node, scope) {
    this.each(node, scope, found => {
      if (found.kind === 'state' || found.kind === 'setter') this.shared.add(found.name);
    });
  }

  /** The JavaScript of `node`, with a component's properties put in. */
  code(node, scope) {
    let text = this.source.slice(node.start, node.end);
    if (node.isImplied) text = 'true';
    else if (node.start === node.end) text = 'null';
    const used = [...names(node)]
      .map(n => [n, this.look(n, scope)])
      .filter(([, f]) => f?.kind === 'property');
    if (used.length === 0) return text;
    const given = used.map(([n, f]) => `${n}: ${f.node ? this.code(f.node, f.scope) : 'null'}`);
    return `(({${used.map(([n]) => n).join(', ')}}) => (${text}))({${given.join(', ')}})`;
  }

  /** `boolean`, `number`, `string` or `unknown`. */
  type(node, scope) {
    switch (node.type) {
      case 'Literal':
        return typeof node.value;
      case 'TemplateLiteral':
        return 'string';
      case 'UnaryExpression':
        return node.operator === '!' ? 'boolean' : 'number';
      case 'BinaryExpression':
        if (/[<>=]/.test(node.operator)) return 'boolean';
        if (node.operator !== '+') return 'number';
        return this.type(node.left, scope) === 'number' && this.type(node.right, scope) === 'number'
          ? 'number'
          : 'unknown';
      case 'LogicalExpression': {
        const type = this.type(node.left, scope);
        return type === this.type(node.right, scope) ? type : 'unknown';
      }
      case 'MemberExpression':
        return !node.computed && node.property.name === 'length' ? 'number' : 'unknown';
      case 'CallExpression':
        return ['includes', 'startsWith', 'endsWith', 'some', 'every'].includes(
          node.callee.property?.name,
        )
          ? 'boolean'
          : 'unknown';
      case 'Identifier': {
        const found = this.look(node.name, scope);
        if (found?.kind === 'state')
          return found.name && isPlain(this.states.get(found.name))
            ? this.type(this.states.get(found.name) ?? {type: 'Other'}, null)
            : 'unknown';
        if (found?.kind === 'derived') return this.type(found.node, null);
        if (found?.kind === 'property' && found.node) return this.type(found.node, found.scope);
      }
    }
    return 'unknown';
  }

  /** `node` as a Craft expression. Raises `NotCraft` if there is none that means the same. */
  craft(node, scope) {
    const c = n => this.craft(n, scope);
    const call = (name, ...values) =>
      `js::${name}(${values.map((v, i) => `${'abc'[i]}: ${v}`).join(', ')})`;
    switch (node.type) {
      case 'Literal':
        if (node.regex || node.bigint) throw new NotCraft();
        return node.value === null ? 'absent' : JSON.stringify(node.value);
      case 'TemplateLiteral': {
        const parts = node.quasis.flatMap((q, i) => [
          JSON.stringify(q.value.cooked),
          ...(node.expressions[i] ? [c(node.expressions[i])] : []),
        ]);
        return parts.filter(p => p !== '""').reduce((a, b) => `concat(a: ${a}, b: ${b})`, '""');
      }
      case 'Identifier':
        return this.name(node, scope);
      case 'MemberExpression': {
        if (!node.computed && node.property.name === 'length')
          return `length(value: ${c(node.object)})`;
        const object = c(node.object);
        if (!/^[A-Za-z_]\w*(\.\w+)*$/.test(object)) throw new NotCraft();
        if (!node.computed) return `${object}.${node.property.name}`;
        if (Number.isInteger(node.property.value)) return `${object}.${node.property.value}`;
        throw new NotCraft();
      }
      case 'ChainExpression':
        return c(node.expression);
      case 'UnaryExpression':
        if (node.operator === '!') return `not(value: ${this.test(node.argument, scope)})`;
        if (node.operator === '-')
          return node.argument.type === 'Literal'
            ? `-${node.argument.raw}`
            : `subtract(a: 0, b: ${c(node.argument)})`;
        throw new NotCraft();
      case 'BinaryExpression':
        return this.binary(node, scope, c, call);
      case 'LogicalExpression': {
        const isBoolean = this.type(node, scope) === 'boolean';
        if (node.operator === '??')
          return `orElse(value: ${c(node.left)}, otherwise: ${c(node.right)})`;
        const name = node.operator === '&&' ? 'and' : 'or';
        return isBoolean
          ? `${name}(a: ${c(node.left)}, b: ${c(node.right)})`
          : call(name, c(node.left), c(node.right));
      }
      case 'ConditionalExpression':
        return `switch ${this.test(node.test, scope)} { true: ${c(node.consequent)}, default: ${c(node.alternate)} }`;
      case 'ArrayExpression':
        return `[${node.elements.map(e => (e.type === 'SpreadElement' ? `...for x in ${c(e.argument)}: x` : c(e))).join(', ')}]`;
      case 'ObjectExpression':
        return `{${node.properties
          .map(p => {
            if (p.type !== 'Property' || p.computed || p.kind !== 'init' || p.method)
              throw new NotCraft();
            return `${JSON.stringify(p.key.name ?? String(p.key.value))}: ${c(p.value)}`;
          })
          .join(', ')}}`;
      case 'CallExpression':
        return this.call(node, scope, c, call);
    }
    throw new NotCraft();
  }

  test(node, scope) {
    const value = this.craft(node, scope);
    return this.type(node, scope) === 'boolean' ? value : `js::truthy(a: ${value})`;
  }

  name(node, scope) {
    if (node.name === 'undefined') return 'absent';
    const found = this.look(node.name, scope);
    switch (found?.kind) {
      case 'state':
        return this.shared.has(found.name) ? `data.s.${found.name}` : `state.${found.name}`;
      case 'derived':
        if (hasViews(found.node)) this.fail(`${node.name} is a view. Use it as a child`, node);
        return this.craft(found.node, null);
      case 'property':
        if (!found.node) this.fail(`${node.name} can only be placed between tags`, node);
        return this.craft(found.node, found.scope);
      case 'item':
        return found.craft;
      case 'index':
        if (this.loops.has(found.loop)) return found.craft;
        throw new NotCraft();
      case 'event':
        return 'event.value';
      case 'function':
      case 'setter':
        this.fail(`${node.name} is a function. Call it, or give it to onClick or onChange`, node);
    }
    if (['tools', 'send'].includes(node.name))
      this.fail(`${node.name} can only be used in a handler or useEffect`, node);
    this.fail(`Nothing is called ${node.name}`, node);
  }

  binary(node, scope, c, call) {
    const {left, right, operator} = node;
    const isNothing = n => (n.type === 'Literal' && n.value === null) || n.name === 'undefined';
    if (/^[!=]==?$/.test(operator)) {
      const other = isNothing(right) ? left : isNothing(left) ? right : null;
      const same = other
        ? `not(value: isSet(value: ${c(other)}))`
        : `equals(a: ${c(left)}, b: ${c(right)})`;
      return operator[0] === '!' ? `not(value: ${same})` : same;
    }
    const areNumbers = this.type(left, scope) === 'number' && this.type(right, scope) === 'number';
    const [a, b] = [c(left), c(right)];
    switch (operator) {
      case '+':
        return areNumbers ? `add(a: ${a}, b: ${b})` : call('plus', a, b);
      case '-':
        return `subtract(a: ${a}, b: ${b})`;
      case '*':
        return `multiply(a: ${a}, b: ${b})`;
      case '/':
        return `divide(a: ${a}, b: ${b})`;
      case '<':
        return call('less', a, b);
      case '>':
        return call('less', b, a);
      case '<=':
        return call('lessOrEqual', a, b);
      case '>=':
        return call('lessOrEqual', b, a);
    }
    throw new NotCraft();
  }

  call(node, scope, c, call) {
    const {callee: target, arguments: given} = node;
    if (given.some(a => a.type === 'SpreadElement')) throw new NotCraft();
    if (target.type === 'Identifier') {
      const {name} = target;
      if (name in FORMATS || name === 'Number' || name === 'String') {
        if (!this.look(name, scope)) return call(name, ...given.map(c));
      }
      const found = this.look(name, scope);
      if (!found && name !== 'send') {
        if (typeof globalThis[name] === 'function' && /^(parse|is|encode|Boolean|Array)/.test(name))
          throw new NotCraft();
        this.fail(
          `There is no function ${name}. ${closest(name, [...this.functions.keys(), ...Object.keys(FORMATS)])}`,
          node,
        );
      }
      if (found?.kind === 'setter' || name === 'send')
        this.fail(`${name} changes something, so it can only be called in a handler`, node);
      throw new NotCraft();
    }
    if (target.type !== 'MemberExpression' || target.computed) throw new NotCraft();
    const method = target.property.name;
    if (
      target.object.name === 'Math' &&
      ['round', 'floor', 'ceil', 'abs', 'min', 'max'].includes(method)
    ) {
      if (given.length > 2) throw new NotCraft();
      return call(method, ...given.map(c));
    }
    if (target.object.name === 'tools')
      this.fail('Tools can only be used in a handler or useEffect', node);
    if (
      ['map', 'filter'].includes(method) &&
      isFunction(given[0]) &&
      given[0].params.length === 1 &&
      given[0].params[0].type === 'Identifier'
    ) {
      const body = returned(given[0]);
      if (!body || (scope?.depth ?? 0) > 20) throw new NotCraft();
      const depth = (scope?.depth ?? 0) + 1;
      const variable = `it${depth}`;
      const inner = {
        names: new Map([[given[0].params[0].name, {kind: 'item', craft: variable}]]),
        outer: scope,
        depth,
      };
      const list = c(target.object);
      return method === 'map'
        ? `[...for ${variable} in ${list}: ${this.craft(body, inner)}]`
        : `[...for ${variable} in ${list}: ...if ${this.test(body, inner)}: ${variable}]`;
    }
    const pure = [
      'includes',
      'startsWith',
      'endsWith',
      'toFixed',
      'toString',
      'toUpperCase',
      'toLowerCase',
      'trim',
      'slice',
      'join',
      'at',
    ];
    if (pure.includes(method) && method in PURE && given.length < 3)
      return call(method, c(target.object), ...given.map(c));
    throw new NotCraft();
  }

  // Handlers.

  handler(node, scope) {
    if (node.type === 'Identifier') {
      const found = this.look(node.name, scope);
      if (!found) this.fail(`Nothing is called ${node.name}`, node);
      if (found.kind === 'property')
        return found.node.start === found.node.end || found.node.value === null
          ? null
          : this.handler(found.node, found.scope);
      if (found.kind === 'setter' && !this.shared.has(found.name))
        return `set state.${found.name} = event.value`;
    }
    if (isFunction(node)) {
      try {
        return this.simple(node, scope);
      } catch (error) {
        if (!(error instanceof NotCraft)) throw error;
      }
    } else if (node.type === 'CallExpression' && node.callee.type === 'Identifier') {
      this.fail('This runs at once, not on a tap. Write () => before it', node);
    }
    return this.moveHandler(node, scope);
  }

  /** A handler of setters and `send` only, with values that Craft can work out. */
  simple(node, scope) {
    if (node.async) throw new NotCraft();
    const [event] = node.params;
    if (event && event.type !== 'Identifier') throw new NotCraft();
    const inner = {
      names: new Map(event ? [[event.name, {kind: 'event'}]] : []),
      outer: scope,
      depth: scope?.depth ?? 0,
    };
    const statements =
      node.body.type === 'BlockStatement' ? node.body.body.map(s => s.expression) : [node.body];
    const written = new Set();
    const actions = statements.map(call => {
      if (call?.type !== 'CallExpression' || call.callee.type !== 'Identifier')
        throw new NotCraft();
      const name = call.callee.name;
      const found = this.look(name, scope);
      // React's handlers see the state from before the tap. Craft's see each change at once.
      this.each({type: 'Block', body: call.arguments}, inner, f => {
        if (f.kind === 'state' && written.has(f.name)) throw new NotCraft();
      });
      if (found?.kind === 'property' && found.node) return this.passed(found, call, inner);
      if (name === 'send' && !found) {
        const [event_, data] = call.arguments;
        if (typeof event_?.value !== 'string') this.fail('Write send("name", {…})', call);
        const text = data ? this.craft(data, inner) : '{}';
        if (!text.startsWith('{')) throw new NotCraft();
        return `event ${JSON.stringify(event_.value)} ${eventValues(text)}`;
      }
      if (found?.kind !== 'setter' || this.shared.has(found.name)) throw new NotCraft();
      const [value] = call.arguments;
      if (!value) return `set state.${found.name} = absent`;
      written.add(found.name);
      if (!isFunction(value))
        return `set state.${found.name} = ${eventValues(this.craft(value, inner))}`;
      const body = returned(value);
      if (!body || value.params[0]?.type !== 'Identifier') throw new NotCraft();
      const updater = {
        names: new Map([[value.params[0].name, {kind: 'state', name: found.name}]]),
        outer: inner,
        depth: inner.depth,
      };
      return `set state.${found.name} = ${eventValues(this.craft(body, updater))}`;
    });
    if (actions.length === 0) return null;
    return actions.length === 1 ? actions[0] : `[${actions.join(', ')}]`;
  }

  /** A handler that a component got as a property, and calls: `onClick={() => onPick(id)}`. */
  passed() {
    throw new NotCraft();
  }

  moveHandler(node, scope) {
    this.share(node, scope);
    // The values of the loops around it, as they were when it was drawn.
    const loops = new Map();
    this.each(node, scope, (found, name) => {
      if (found.kind === 'item' || found.kind === 'index') loops.set(name, found.craft);
      if (found.kind === 'index' && !this.loops.has(found.loop))
        this.loops.set(found.loop, {values: []});
    });
    const code = this.code(node, scope);
    const wrapped = `({${[...loops.keys()].join(', ')}}) => (${code})`;
    let at = this.handlers.indexOf(wrapped);
    if (at < 0) at = this.handlers.push(wrapped) - 1;
    const captured = [...loops].map(([name, craft]) => `${name}: ${craft}`).join(', ');
    return `event "run" {h: ${at}, v: event.value, c: {${captured}}}`;
  }

  // The result.

  output(craft) {
    const shared = [...this.states.keys()].filter(name => this.shared.has(name));
    const hasLogic = this.moved.length > 0 || this.handlers.length > 0 || this.effects.length > 0;
    const data = {
      s: Object.fromEntries(
        shared.filter(n => isPlain(this.states.get(n))).map(n => [n, value(this.states.get(n))]),
      ),
    };
    return {
      craft,
      logic: hasLogic ? this.module(shared) : null,
      data,
      report: {
        local: [...this.states.keys()].filter(name => !this.shared.has(name)),
        shared,
        moved: [
          ...this.moved,
          ...this.handlers,
          ...this.effects.map(e => this.source.slice(e.start, e.end)),
        ],
      },
    };
  }

  /** The code for the sandbox: the page's own script, and what the template asks of it. */
  module(shared) {
    let script = this.script.slice(this.program.start, this.program.end);
    const cuts = this.program.body.filter(
      n =>
        (n.type === 'VariableDeclaration' &&
          n.declarations.some(
            d =>
              callee(d.init) === 'useState' ||
              hasViews(d.init) ||
              (d.id.name && this.components.has(d.id.name)),
          )) ||
        (n.type === 'FunctionDeclaration' && this.components.has(n.id.name)),
    );
    for (const n of cuts.reverse()) {
      const from = n.start - this.program.start;
      script =
        script.slice(0, from) + ' '.repeat(n.end - n.start) + script.slice(from + n.end - n.start);
    }
    const setters = [...this.setters].filter(([, name]) => shared.includes(name));
    const initial = shared.map(name => {
      const node = this.states.get(name);
      const text = node ? this.source.slice(node.start, node.end) : 'null';
      return `${name}: ${isFunction(node) ? `(${text})()` : text}`;
    });
    return `${FORMAT_CODE}
const initial = () => ({${initial.join(', ')}});
function draw({${shared.join(', ')}}, $set, tools, send) {
${setters.map(([setter, name]) => `  const ${setter} = value => $set(${JSON.stringify(name)}, value);\n`).join('')}  const $effects = [];
  const useEffect = (run, needs) => $effects.push({run, needs});
  ${script.trim().replace(/\n\s*\n+/g, '\n')}
  return {
    effects: $effects,
    handlers: [${this.handlers.join(',\n      ')}],
    data: () => ({s: {${shared.join(', ')}}${this.moved.map((code, i) => `, v${i}: (${code})`).join('')}}),
  };
}
${RUNTIME}`;
  }
}

const FORMAT_CODE = `const {number, currency, percent, date, plural} = (() => {
  const two = n => String(n).padStart(2, '0');
  const MONTHS = ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec'];
  const DAYS = ['Sun', 'Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat'];
  const SIGNS = {USD: '$', EUR: '€', GBP: '£', JPY: '¥', INR: '₹'};
  const FORMATS = {${Object.entries(FORMATS)
    .map(([name, body]) => (String(body).startsWith(name) ? String(body) : `${name}: ${body}`))
    .join(', ')}};
  return FORMATS;
})();`;

/** Runs a handler as React would: it sees the state from before, and the page is drawn after it. */
const RUNTIME = `export async function handle({event, state}, host) {
  let now = state.now ?? initial();
  let next = {...now};
  let seen = state.seen ?? [];
  const sent = [];
  const busy = new Set();
  const set = (name, value) => {
    next = {...next, [name]: typeof value === 'function' ? value(next[name]) : value};
  };
  const send = (name, data) => sent.push({name, data: data ?? {}});
  // Shows what changed so far, such as "Loading", before it waits for the app.
  const tools = new Proxy({}, {
    get: (_, name) => async args => {
      if (!(name in host)) throw new Error('The app has no tool ' + String(name));
      let finish;
      const work = new Promise(resolve => { finish = resolve; });
      busy.add(work);
      try {
        now = next;
        await host.__show({data: draw(now, set, tools, send).data()});
        return await host[name](args ?? {});
      } finally {
        busy.delete(work);
        finish();
      }
    },
  });
  // Waits also for tools that the page called without await, and for what it does next.
  const idle = async () => {
    do {
      await Promise.all(busy);
      for (let i = 0; i < 20; i++) await null;
    } while (busy.size > 0);
  };
  if (event.name === 'run') {
    const {h, v, c} = event.arguments;
    const run = draw(now, set, tools, send).handlers[h](c ?? {});
    // Works for value => ..., and for event => ... event.target.value ...
    const isEvent = /\\.target\\b|preventDefault/.test(String(run));
    await run(isEvent ? {target: {value: v, checked: v}, value: v, preventDefault() {}, stopPropagation() {}} : v ?? undefined);
    await idle();
  }
  for (let round = 0; round < 10; round++) {
    now = next;
    const {effects} = draw(now, set, tools, send);
    const due = effects.filter(({needs}, i) => !needs || JSON.stringify(needs) !== seen[i]);
    seen = effects.map(({needs}) => JSON.stringify(needs ?? null));
    for (const {run} of due) await run();
    await idle();
    if (next === now) break;
  }
  now = next;
  return {state: {now, seen}, data: draw(now, set, tools, send).data(), sent};
}`;

// Helpers.

const callee = node => (node?.type === 'CallExpression' ? node.callee.name : undefined);
const isFunction = node =>
  ['ArrowFunctionExpression', 'FunctionExpression', 'FunctionDeclaration'].includes(node?.type);

/** The expression that a function returns, if that is all it does. */
function returned(node) {
  if (node.body.type !== 'BlockStatement') return node.body;
  const [only, more] = node.body.body;
  return !more && only?.type === 'ReturnStatement' ? only.argument : null;
}

function* walk(node) {
  if (!node || typeof node !== 'object') return;
  if (Array.isArray(node)) {
    for (const n of node) yield* walk(n);
    return;
  }
  if (typeof node.type !== 'string') return;
  yield node;
  for (const [key, child] of Object.entries(node))
    if (key !== 'type' && typeof child === 'object') yield* walk(child);
}

function hasViews(node) {
  for (const n of walk(node)) if (n.type === 'JSXElement' || n.type === 'JSXFragment') return true;
  return false;
}

/** The names that `node` reads from around it. */
function names(node) {
  const found = new Set();
  const visit = (n, own) => {
    if (!n || typeof n !== 'object') return;
    if (Array.isArray(n)) return void n.forEach(x => visit(x, own));
    if (typeof n.type !== 'string') return;
    if (n.type === 'Identifier') return void (own.has(n.name) || found.add(n.name));
    if (n.type === 'JSXIdentifier') return;
    if (n.type === 'MemberExpression') {
      visit(n.object, own);
      if (n.computed) visit(n.property, own);
      return;
    }
    if (n.type === 'Property') {
      if (n.computed) visit(n.key, own);
      return visit(n.value, own);
    }
    let inner = own;
    if (isFunction(n)) inner = new Set([...own, ...bound(n.params), ...declared(n.body)]);
    else if (n.type === 'BlockStatement' || /^For/.test(n.type) || n.type === 'CatchClause')
      inner = new Set([...own, ...declared(n), ...(n.param ? bound([n.param]) : [])]);
    for (const [key, child] of Object.entries(n))
      if (key !== 'type' && typeof child === 'object') visit(child, inner);
  };
  visit(node, new Set());
  return found;
}

function bound(patterns) {
  const out = [];
  const visit = p => {
    if (!p) return;
    if (p.type === 'Identifier') out.push(p.name);
    else if (p.type === 'ObjectPattern') p.properties.forEach(x => visit(x.value ?? x.argument));
    else if (p.type === 'ArrayPattern') p.elements.forEach(visit);
    else if (p.type === 'AssignmentPattern') visit(p.left);
    else if (p.type === 'RestElement') visit(p.argument);
  };
  patterns.forEach(visit);
  return out;
}

function declared(node) {
  const out = [];
  for (const n of walk(node)) {
    if (n.type === 'VariableDeclarator') out.push(...bound([n.id]));
    if (n.type === 'FunctionDeclaration') out.push(n.id.name);
  }
  return out;
}

/** Whether `node` is a value that can be written down as JSON. */
function isPlain(node) {
  if (!node) return true;
  if (node.type === 'Literal') return !node.regex && !node.bigint;
  if (node.type === 'UnaryExpression')
    return node.operator === '-' && node.argument.type === 'Literal';
  if (node.type === 'TemplateLiteral') return node.expressions.length === 0;
  if (node.type === 'ArrayExpression') return node.elements.every(e => e && isPlain(e));
  if (node.type === 'ObjectExpression')
    return node.properties.every(
      p => p.type === 'Property' && !p.computed && p.kind === 'init' && isPlain(p.value),
    );
  return false;
}

function value(node) {
  if (!node) return null;
  if (node.type === 'Literal') return node.value;
  if (node.type === 'UnaryExpression') return -node.argument.value;
  if (node.type === 'TemplateLiteral') return node.quasis[0].value.cooked;
  if (node.type === 'ArrayExpression') return node.elements.map(value);
  return Object.fromEntries(node.properties.map(p => [p.key.name ?? p.key.value, value(p.value)]));
}

/** Craft's state can't hold `null` in every place, but reads a missing one the same way. */
const plain = node => JSON.stringify(value(node)).replace(/\bnull\b(?=[,\]}]|$)/g, 'absent');

/** Makes `event.target.value` and `event.checked` mean what the control sent. */
const eventValues = text =>
  text.replace(/event\.value(\.target)?(\.(value|checked))?/g, 'event.value');

function jsxText(text, keepsEnds = false) {
  const joined = text.replace(/\s*\n\s*/g, text.trim() ? '\n' : '');
  const lines = joined.replace(/^\n|\n$/g, '').replace(/\n/g, ' ');
  return keepsEnds ? lines : lines.trim();
}

function trimEnds(parts) {
  const out = [...parts];
  if (typeof out[0] === 'string') out[0] = out[0].trimStart();
  if (typeof out.at(-1) === 'string') out[out.length - 1] = out.at(-1).trimEnd();
  return out;
}

function closest(name, all) {
  const distance = (a, b) => {
    const row = [...Array(b.length + 1).keys()];
    for (let i = 1; i <= a.length; i++) {
      let last = row[0]++;
      for (let j = 1; j <= b.length; j++)
        [last, row[j]] = [
          row[j],
          Math.min(row[j] + 1, row[j - 1] + 1, last + (a[i - 1] !== b[j - 1])),
        ];
    }
    return row[b.length];
  };
  const [best] = all
    .map(n => [distance(name.toLowerCase(), n.toLowerCase()), n])
    .sort((a, b) => a[0] - b[0]);
  const hint = best && best[0] <= Math.max(2, name.length / 3) ? `Did you mean ${best[1]}? ` : '';
  return `${hint}There is ${all.join(', ')}.`;
}
