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

// Runs a page inside the sandbox: components, state and effects in the style of React, and A2UI out.
// The host gives `post(text)`. It calls `receive(text)` with A2UI messages from the renderer.
// Not React: it has no DOM, no events of its own, and only the two hooks that pages may use.
const {h, Fragment, useState, useEffect, tools, send, currency, number, date, receive, start} =
  (() => {
    const VALUES = {
    TextField: 'value', Search: 'inputText', Slider: 'value', Checkbox: 'checked', Switch: 'checked',
    Datepicker: 'value', Timepicker: 'value', RadioButton: 'value',
    OptionSelector: 'selectedValues', SegmentedButton: 'selectedValues',
  }; // prettier-ignore
    const TEXTS = {Text: 'text', Button: 'labelText', Badge: 'text', Banner: 'text'};
    const SLOTS = new Set(['Column', 'Row', 'Card', 'Dialog', 'ButtonGroup']);
    const instances = new Map(); // place in the page -> its hooks
    const ids = new Map(); // place in the page -> component id
    const shown = new Map(); // component id -> what the renderer has, as JSON
    const values = {}; // component id -> the value that the renderer has for an input
    const waiting = new Map(); // call id -> how to settle it
    let handlers = new Map();
    let effects = [];
    let given = {}; // the properties, if this page is a component of another screen
    let [surfaceId, catalogId, root, current, opened, dirty, calls, drawn] = [
      '',
      '',
      null,
      null,
      false,
      false,
      0,
    ];

    const message = body => post(JSON.stringify({version: '1.0', ...body}));
    const list = x => (Array.isArray(x) ? x : [x]);
    const same = (a, b) => a && b && a.length === b.length && a.every((x, i) => Object.is(x, b[i]));

    function hook(make) {
      if (!current) throw new Error('Use hooks at the top of the script or of a component');
      return (current.hooks[current.at++] ??= make());
    }
    function useState(first) {
      const it = hook(() => {
        const it = {value: typeof first === 'function' ? first() : first};
        it.set = next => {
          const value = typeof next === 'function' ? next(it.value) : next;
          if (Object.is(value, it.value)) return;
          it.value = value;
          redraw();
        };
        return it;
      });
      return [it.value, it.set];
    }
    function useEffect(run, needs) {
      const it = hook(() => ({}));
      if (it.needs && same(it.needs, needs)) return;
      it.needs = needs ?? null;
      effects.push(() => {
        it.stop?.();
        const stop = run();
        it.stop = typeof stop === 'function' ? stop : undefined;
      });
    }
    const h = (type, props, ...children) => ({type, props: props ?? {}, children});
    const Fragment = ({children}) => children;
    const isNode = x => x !== null && typeof x === 'object' && 'type' in x && 'children' in x;

    // Money, numbers and dates are shown by the renderer, which knows the person's language.
    const mark = (name, args) =>
    `\uE000${name}(${Object.entries(args).filter(([, v]) => v !== undefined).map(([k, v]) => `${k}: ${typeof v === 'number' ? v : `'${String(v).replace(/['\uE000\uE001]/g, '')}'`}`).join(', ')})\uE001`; // prettier-ignore
    const currency = (value, code = 'USD', decimals = 2) =>
      mark('formatCurrency', {value: +value || 0, currency: code, decimals});
    const number = (value, decimals) => mark('formatNumber', {value: +value || 0, decimals});
    const date = (value, format = 'MMM d, yyyy') => mark('formatDate', {value, format});
    const texts = value => {
      if (typeof value === 'string' && value.includes('\uE000'))
        return {
          '@call': 'formatString',
          args: {
            value: value
              .replaceAll('${', '\\${')
              .replaceAll('\uE000', '${')
              .replaceAll('\uE001', '}'),
          },
        };
      if (Array.isArray(value)) return value.map(texts);
      if (value && typeof value === 'object')
        return Object.fromEntries(Object.entries(value).map(([k, v]) => [k, texts(v)]));
      return value;
    };

    /** Turns part of a page into components, and gives their ids. */
    function draw(node, place, out) {
      if (node === null || node === undefined || typeof node === 'boolean') return [];
      if (Array.isArray(node))
        return node.flatMap((n, i) =>
          draw(n, `${place}/${n?.props?.key === undefined ? i : `key ${n.props.key}`}`, out),
        );
      if (!isNode(node)) node = h('Text', null, node);
      const {type, props} = node;
      if (typeof type === 'function') {
        const here = `${place}:${type.name}`;
        drawn.add(here);
        const [before, own] = [current, instances.get(here) ?? {hooks: []}];
        instances.set(here, own);
        [current, own.at] = [own, 0];
        let view;
        try {
          view = type({...props, children: node.children});
        } finally {
          current = before;
        }
        return draw(view, here, out);
      }
      if (!ids.has(place)) ids.set(place, place === '' ? 'root' : `c${ids.size}`);
      const id = ids.get(place);
      const made = {id, component: type};
      out.push(made);
      let act;
      for (const [name, value] of Object.entries(props)) {
        if (name === 'key' || value === undefined || value === null) continue;
        if (typeof value === 'function') act = value;
        else if (isNode(value)) [made[name]] = draw(value, `${place}.${name}`, out);
        else if (Array.isArray(value) && value.some(isNode))
          made[name] = draw(value, `${place}.${name}`, out);
        else made[name] = texts(value);
      }
      if (TEXTS[type]) {
        const text = node.children
          .flat(Infinity)
          .filter(c => c !== null && c !== undefined && typeof c !== 'boolean')
          .join('');
        if (text !== '') made[TEXTS[type]] = texts(text);
      } else if (SLOTS.has(type)) made.children = draw(node.children, place, out);
      const property = VALUES[type];
      const many = property === 'selectedValues';
      if (many && 'value' in made) {
        made.selectedValues = list(made.value);
        delete made.value;
      }
      if (property && act) {
        const value =
          made[property] ??
          (type === 'Slider' ? 0 : property === 'checked' ? false : many ? [] : '');
        made[property] = {'@path': `/values/${id}`};
        if (JSON.stringify(values[id]) !== JSON.stringify(value)) {
          values[id] = value;
          if (opened) message({updateDataModel: {surfaceId, path: `/values/${id}`, value}});
        }
      }
      if (act) {
        handlers.set(id, {act, input: Boolean(property), one: many && !made.multiSelect});
        made.action = {
          event: {name: 'run', ...(property && {context: {value: {'@path': `/values/${id}`}}})},
        };
      }
      return [id];
    }

    function render() {
      dirty = false;
      handlers = new Map();
      drawn = new Set();
      const out = [];
      draw(h('Column', null, h(root, given)), '', out);
      for (const [place, {hooks}] of instances)
        if (!drawn.has(place)) {
          for (const it of hooks) it.stop?.();
          instances.delete(place);
        }
      const changed = out.filter(c => shown.get(c.id) !== JSON.stringify(c));
      for (const c of changed) shown.set(c.id, JSON.stringify(c));
      if (!opened)
        message({createSurface: {surfaceId, catalogId, components: out, dataModel: {values}}});
      else if (changed.length > 0) message({updateComponents: {surfaceId, components: changed}});
      opened = true;
      const due = effects;
      effects = [];
      for (const run of due) run();
    }
    function redraw() {
      if (dirty) return;
      dirty = true;
      Promise.resolve().then(render);
    }

    /** `tools.name(args)` asks the app, and waits for its answer. */
    const tools = new Proxy({}, {
    get: (_, name) => (args = {}) =>
      new Promise((resolve, reject) => {
        const functionCallId = `call${++calls}`;
        waiting.set(functionCallId, {resolve, reject});
        message({callRendererFunction: {functionCallId, callFunction: {'@call': name, catalogId, args}}});
      }),
  }); // prettier-ignore
    const send = (name, data = {}) => void tools[name](data).catch(() => {});

    function receive(text) {
      const {action, rendererFunctionResponse: answer, properties} = JSON.parse(text);
      if (properties) {
        given = properties;
        return redraw();
      }
      if (action) {
        const found = handlers.get(action.sourceComponentId);
        if (!found) return;
        let value = action.context?.value;
        if (found.input) {
          values[action.sourceComponentId] = value;
          if (found.one) value = value[0];
        }
        Promise.resolve(found.input ? found.act(value) : found.act()).catch(fail);
        // An input that the page doesn't follow goes back to the page's value.
        if (found.input) redraw();
      } else if (answer) {
        const {resolve, reject} = waiting.get(answer.functionCallId) ?? {};
        waiting.delete(answer.functionCallId);
        if (answer.error) reject?.(new Error(answer.error.message));
        else resolve?.(answer.value);
      }
    }
    const fail = error => post(JSON.stringify({error: String(error?.message ?? error)}));
    const start = (page, options) => {
      ({surfaceId, catalogId} = options);
      given = options.properties ?? {};
      Object.assign(VALUES, options.values); // components of the app whose value a person can change
      root = page;
      render();
    };
    return {h, Fragment, useState, useEffect, tools, send, currency, number, date, receive, start};
  })();
