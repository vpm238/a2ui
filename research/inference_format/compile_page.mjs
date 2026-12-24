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

import {Parser} from 'acorn';
import jsx from 'acorn-jsx';

const JSX = Parser.extend(jsx());
const OPTIONS = {ecmaVersion: 2022, allowReturnOutsideFunction: true};

export class PageError extends Error {}

/** Turns a page into plain JavaScript that calls `h` and `open` of runtime.js. */
export function compilePage(source) {
  // The HTML of a generated iframe: `<html name="globe">…</html>` beside the page. It is only text here.
  // It comes out first, because it may hold scripts of its own.
  const frames = [];
  source = source.replace(/<html name="([A-Za-z_]\w*)">([\s\S]*?)<\/html>/g, (_, name, html) => {
    frames.push(`const ${name} = ${JSON.stringify(html)};`);
    return '';
  });
  const found = source.match(/<script>([\s\S]*?)<\/script>/);
  const script = found?.[1] ?? '';
  const body = found
    ? source.slice(0, found.index) + source.slice(found.index + found[0].length)
    : source;
  // Statements in the script see the hooks of the page, as they would inside a React component.
  return `${frames.join('\n')}\nfunction Page(props) {\n${translate(script)}\nreturn ${markup(body)};\n}\n`;
}

function parse(code) {
  try {
    return JSX.parse(code, OPTIONS);
  } catch (error) {
    const at = code.split('\n')[error.loc?.line - 1]?.trim();
    throw new PageError(`${error.message}. Near: ${at}`);
  }
}

/** Everything that people see: Markdown-like lines, components and {values}. */
function markup(body) {
  const code = `(<>${body}</>)`;
  const parts = parse(code).body[0].expression.children;
  const out = [];
  let line = [];
  const end = () => {
    const words = line.some(p => typeof p === 'string' && p.trim());
    if (!words) out.push(...line.filter(p => typeof p !== 'string').map(p => p.code));
    else {
      const first = typeof line[0] === 'string' ? line[0].trimStart() : line[0];
      const heading = typeof first === 'string' && first.match(/^(#{1,3})\s+/);
      const style = heading ? ['headline', 'title', 'title'][heading[1].length - 1] : null;
      line[0] = heading ? first.slice(heading[0].length) : first;
      const texts = line.map(p => (typeof p === 'string' ? JSON.stringify(p) : p.code));
      out.push(
        `h('Text', ${style ? `{textStyle: 'sys-typescale-${style}'}` : 'null'}, ${texts.join(', ')})`,
      );
    }
    line = [];
  };
  for (const part of parts) {
    if (part.type === 'JSXText') {
      const lines = part.value.split('\n');
      lines.forEach((text, i) => {
        if (i > 0) end();
        if (text !== '') line.push(text);
      });
    } else if (part.type === 'JSXExpressionContainer') {
      if (part.expression.type !== 'JSXEmptyExpression')
        line.push({code: generate(part.expression, code)});
    } else {
      line.push({code: generate(part, code)});
    }
  }
  end();
  return `[${out.join(',\n')}]`;
}

const translate = code => generate(parse(code), code);

/** The source of a node, with its JSX replaced by calls of `h`. */
function generate(node, code) {
  const made = [];
  (function find(n) {
    if (Array.isArray(n)) return n.forEach(find);
    if (!n || typeof n.type !== 'string') return;
    if (n.type === 'JSXElement' || n.type === 'JSXFragment') made.push(n);
    else
      Object.entries(n).forEach(
        ([key, value]) => key !== 'type' && typeof value === 'object' && find(value),
      );
  })(node);
  let [out, at] = ['', node.start];
  for (const n of made.sort((a, b) => a.start - b.start)) {
    out += code.slice(at, n.start) + element(n, code);
    at = n.end;
  }
  return out + code.slice(at, node.end);
}

function element(node, code) {
  const opening = node.openingElement;
  const name = opening ? code.slice(opening.name.start, opening.name.end) : 'Fragment';
  const own = opening && !HOST.has(name);
  const props = (opening?.attributes ?? []).map(a => {
    if (a.type === 'JSXSpreadAttribute') return `...${generate(a.argument, code)}`;
    const value =
      a.value === null ? 'true'
      : a.value.type === 'JSXExpressionContainer' ? `(${generate(a.value.expression, code)})`
      : a.value.type === 'Literal' ? JSON.stringify(a.value.value)
      : generate(a.value, code); // prettier-ignore
    return `${JSON.stringify(a.name.name)}: ${value}`;
  });
  const children = node.children.flatMap(child => {
    if (child.type === 'JSXText') {
      const lines = child.value.split('\n');
      const text = lines
        .map((l, i) => (i > 0 ? l.trimStart() : l))
        .map((l, i) => (i < lines.length - 1 ? l.trimEnd() : l))
        .filter(Boolean)
        .join(' ');
      return text ? [JSON.stringify(text)] : [];
    }
    if (child.type === 'JSXExpressionContainer')
      return child.expression.type === 'JSXEmptyExpression'
        ? []
        : [`(${generate(child.expression, code)})`];
    return [element(child, code)];
  });
  const type = opening ? (own ? name : `'${name}'`) : 'Fragment';
  return `h(${[type, props.length ? `{${props.join(', ')}}` : 'null', ...children].join(', ')})`;
}

/** The components of the catalog. Any other name is one that the page defines. */
export const HOST = new Set();
