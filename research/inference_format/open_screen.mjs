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

import {compilePage} from './compile_page.mjs';
import {Surface} from './surface.mjs';

const ALLOWED = new Set([
  'createSurface',
  'updateComponents',
  'updateDataModel',
  'callRendererFunction',
]);
let made = 0;

/** The names of the functions at the top of a script. */
function functionsIn(script) {
  const names = [];
  for (const node of Parser.parse(script, {ecmaVersion: 2022}).body) {
    if (node.type === 'FunctionDeclaration') names.push(node.id.name);
    if (node.type === 'VariableDeclaration')
      for (const d of node.declarations)
        if (/Function/.test(d.init?.type ?? '')) names.push(d.id.name);
  }
  return names;
}

/**
 * Opens a screen, whatever it was written in:
 * - `messages`: A2UI, from a template or from Express. Without `script`, no code runs.
 * - `script`: JavaScript beside it, for the events that it has functions for.
 * - `page`: a page in the style of React, which makes the A2UI itself.
 * - `remote`: such a page that runs on a server (see serve_pages.mjs). Only A2UI messages come from there.
 *
 * `tools` are the functions that the app lends. `onEvent` gets everything else that the screen sends.
 * A tool is a function, or `{run, private, outside}`: `private` if its answer must stay on the device, and
 * `outside` if it passes its arguments to another company. Once a private answer is in the screen, frames
 * close, and `askOutside(name, args)` must agree to each outside call. A `remote` page gets no private answer,
 * because it would leave the device, unless `trustServer` is true.
 * `parts` are components that others wrote as pages: `{Name: {page, properties, event, value, author}}`. Each one that
 * shows gets a sandbox and a surface of its own. It is given the properties on its list, and gives back
 * the value of one event, which goes to its property `value`. It has no tools, no frames and no parts.
 * `allowUrl` is the app's rule for images and links. `env` gives what differs between a browser and Node.
 */
export function openScreen({messages, script, page, remote}, options) {
  const {
    env,
    tools = {},
    onEvent,
    onError,
    onMessage,
    onChange,
    allowUrl,
    functions,
    later = setTimeout,
  } = options;
  const {parts = {}, properties, askOutside = () => false, trustServer = false} = options;
  const live = page || remote;
  const surfaceId =
    messages?.find(m => m.createSurface)?.createSurface.surfaceId ?? `page${++made}`;
  let sandbox;
  const values = {...env.values};
  for (const [name, part] of Object.entries(parts)) values[name] = part.value;
  let waiting = 0;
  let secret = false;
  const open = new Map(); // where a part is -> its screen
  const fail = error => onError?.(error instanceof Error ? error : new Error(error));
  const attempt = run => {
    try {
      return run();
    } catch (error) {
      fail(error);
    }
  };
  const handled = new Set(script ? functionsIn(script) : []);
  const surface = new Surface({
    allowUrl,
    allowFrame: () => !secret && !properties,
    functions,
    inputs: values,
    onAction: (message, dataModel) => {
      const {name, context} = message.action;
      if (live) attempt(() => sandbox.receive(message));
      else if (handled.has(name)) attempt(() => sandbox.receive({...message, dataModel}));
      else onEvent?.(name, context);
    },
    onData: dataModel => {
      if (sandbox && !live) attempt(() => sandbox.receive({dataModel}));
      changed();
    },
  });

  async function answer({functionCallId, callFunction: {'@call': name, args}}) {
    waiting++;
    let result;
    try {
      if (Object.hasOwn(tools, name)) {
        const tool = typeof tools[name] === 'function' ? {run: tools[name]} : tools[name];
        if (tool.outside && secret && !(await askOutside(name, args)))
          throw new Error(
            `${name} passes data to another company, and this screen holds private data`,
          );
        if (tool.private && remote && !trustServer)
          throw new Error(`${name} gives private data, and this page runs on a server`);
        // Before the answer goes in, so that nothing outside is open when it does.
        if (tool.private) secret = true;
        result = {value: (await tool.run(args)) ?? null};
      } else ((result = {value: null}), onEvent?.(name, args));
    } catch (error) {
      result = {error: {code: 'FAILED', message: String(error.message)}};
    }
    waiting--;
    attempt(() =>
      sandbox.receive({version: '1.0', rendererFunctionResponse: {functionCallId, ...result}}),
    );
  }
  /** The only way out of the sandbox. */
  function fromSandbox(message) {
    if (message.error) return fail(message.error);
    if (message.timer)
      return void later(() => attempt(() => sandbox.ring(message.timer)), message.ms);
    const [kind, more] = Object.keys(message).filter(k => k !== 'version');
    const about = message[kind];
    if (more || !ALLOWED.has(kind) || (about.surfaceId ?? surfaceId) !== surfaceId)
      return fail(`The page may not send ${kind}`);
    onMessage?.(message);
    if (kind === 'callRendererFunction') answer(about);
    else attempt(() => surface.apply(message));
    changed();
  }
  function changed() {
    attempt(syncParts);
    onChange?.();
  }

  /** Opens, updates and closes the parts, so that they match what shows. */
  function syncParts() {
    if (Object.keys(parts).length === 0 || !surface.components.has('root')) return;
    const nodes = surface.shown().filter(n => Object.hasOwn(parts, n.type));
    for (const [key, part] of open)
      if (!nodes.some(n => n.key === key && n.type === part.type))
        (part.screen.close(), open.delete(key));
    for (const node of nodes) {
      const {page, remote, properties: names, event, author} = parts[node.type];
      const given = Object.fromEntries(
        names.filter(n => n in node.props).map(n => [n, node.props[n]]),
      );
      const text = JSON.stringify(given);
      const part = open.get(node.key) ?? {type: node.type, author};
      part.change = node.change;
      if (!part.screen) {
        open.set(node.key, part);
        part.text = text;
        part.screen = openScreen({page, remote}, {
          env,
          later,
          properties: given,
          // An address must be among its properties, and pass the app's rule too.
          allowUrl: url => part.text.includes(JSON.stringify(url)) && Boolean(allowUrl?.(url)),
          trustServer,
          onEvent: (name, value) => name === event && part.change?.(value),
          onError: error => fail(new Error(`${author}: ${error.message}`)),
          onMessage: message => options.onPartMessage?.(author, message),
          onChange,
        }); // prettier-ignore
      } else if (part.text !== text) {
        part.text = text;
        part.screen.setProperties(given);
      }
    }
  }

  for (const message of messages ?? []) {
    onMessage?.(message);
    surface.apply(message);
  }
  const start = JSON.stringify({
    surfaceId,
    catalogId: env.catalogId,
    dataModel: surface.data,
    values,
    properties,
  });
  attempt(() => {
    if (remote) sandbox = remote({surfaceId, properties}, fromSandbox, fail);
    else if (page)
      sandbox = env.sandbox(
        `${env.runtime}\n${compilePage(page)}\nstart(Page, ${start});`,
        fromSandbox,
        fail,
      );
    else if (script)
      sandbox = env.sandbox(
        `${env.scriptRuntime}\nstart((() => {${script}\nreturn {${[...handled]}};\n})(), ${start});`,
        fromSandbox,
        fail,
      );
  });
  const settled = async () => {
    for (let quiet = 0; quiet < 3; quiet = waiting > 0 ? 0 : quiet + 1)
      await new Promise(r => setImmediate(r));
    for (const {screen} of open.values()) await screen.settled();
  };
  changed();
  return {
    surface,
    settled,
    parts: open,
    isPrivate: () => secret,
    setProperties: given => attempt(() => sandbox.receive({properties: given})),
    close() {
      for (const {screen} of open.values()) screen.close();
      open.clear();
      sandbox?.close();
    },
  };
}
