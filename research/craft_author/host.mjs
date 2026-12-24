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
 * Shows a compiled page: the template runs in the Rust engine, and its logic, if any, in a sandbox.
 *
 * @param {object} options
 * @param {{craft: string, logic: string | null, data: object}} options.page What `compile` gave.
 * @param {string} [options.name] A library name of its own for each page in an engine.
 * @param {import('../../craft-engine/web/src/engine.js').CraftEngine} options.engine With `addCatalog`.
 * @param {(code: string, tools: object) => {handle: (input: object) => Promise<object>}} options.sandbox
 * @param {Record<string, (args: any) => any>} [options.tools] What the page may ask of the app.
 * @param {(name: string, data: object) => void} [options.onSend]
 * @param {(error: Error) => void} [options.onError]
 */
export function openPage({
  page,
  name = 'page',
  engine,
  sandbox,
  tools = {},
  onSend = () => {},
  onError = () => {},
}) {
  engine.addLibrary(name, page.craft);
  // Trusted with its own surface only: that surface holds no data but what the page's own code made.
  engine.trustLibrary(name);
  const surface = engine.open(name, 'root');
  surface.setArguments({});
  surface.setData(page.data);
  let redraw = () => {};
  let waiting = 0;
  let state = {};
  const show = data => {
    // A newer event is on its way, and its answer replaces this one. So typing isn't undone.
    if (waiting > 1) return;
    surface.setData(data);
    redraw();
  };
  const box = page.logic && sandbox(page.logic, {...tools, __show: ({data}) => show(data)});
  let queue = Promise.resolve();
  const run = event => {
    waiting += 1;
    queue = queue.then(async () => {
      try {
        const output = await box.handle({event, state});
        state = output.state;
        show(output.data);
        for (const {name, data} of output.sent ?? []) onSend(name, data);
      } catch (error) {
        onError(error);
      } finally {
        waiting -= 1;
      }
    });
    return queue;
  };
  if (box) run({name: 'start', arguments: {}});
  return {
    surface,
    /** Give this to the view that draws the surface. */
    onEvent: event => (event.name === 'run' ? run(event) : onSend(event.name, event.arguments)),
    onRedraw(body) {
      redraw = body;
    },
    settled: () => queue,
  };
}
