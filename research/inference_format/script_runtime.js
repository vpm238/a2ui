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

// Runs the script of an Express screen inside the sandbox. The screen's data model is the only state.
// `Event("add", {...})` in the screen calls `add(data, context)` here, as it would call an agent.
const {tools, send, update, receive, start} = (() => {
  const waiting = new Map();
  const data = {};
  let [surfaceId, catalogId, script, sent, calls] = ['', '', {}, {}, 0];
  const message = body => post(JSON.stringify({version: '1.0', ...body}));
  const fail = error => post(JSON.stringify({error: String(error?.message ?? error)}));

  /** Sends what the script changed. */
  function flush() {
    script.derive?.(data);
    for (const key of new Set([...Object.keys(sent), ...Object.keys(data)])) {
      const now = JSON.stringify(data[key]);
      if (now === sent[key]) continue;
      sent[key] = now;
      message({updateDataModel: {surfaceId, path: `/${key}`, value: data[key] ?? null}});
    }
  }
  const tools = new Proxy({}, {
    get: (_, name) => (args = {}) =>
      new Promise((resolve, reject) => {
        flush();
        const functionCallId = `call${++calls}`;
        waiting.set(functionCallId, {resolve, reject});
        message({callRendererFunction: {functionCallId, callFunction: {'@call': name, catalogId, args}}});
      }),
  }); // prettier-ignore
  const send = (name, body = {}) => void tools[name](body).catch(() => {});
  /** Takes over what the person changed in the renderer. */
  const take = model => {
    for (const [key, value] of Object.entries(model)) {
      const text = JSON.stringify(value);
      if (text === sent[key]) continue;
      data[key] = value;
      sent[key] = text;
    }
  };
  const run = (name, context) =>
    Promise.resolve()
      .then(() => script[name]?.(data, context ?? {}))
      .then(flush)
      .catch(fail);

  function receive(text) {
    const {action, dataModel, rendererFunctionResponse: answer} = JSON.parse(text);
    if (dataModel) take(dataModel);
    if (action) run(action.name, action.context);
    else if (dataModel) run();
    else if (answer) {
      const {resolve, reject} = waiting.get(answer.functionCallId) ?? {};
      waiting.delete(answer.functionCallId);
      if (answer.error) reject?.(new Error(answer.error.message));
      else resolve?.(answer.value);
    }
  }
  const start = (functions, options) => {
    ({surfaceId, catalogId} = options);
    script = functions;
    take(options.dataModel);
    run('open');
  };
  return {tools, send, update: flush, receive, start};
})();
