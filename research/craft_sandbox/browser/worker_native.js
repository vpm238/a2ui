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

// The same worker, but the browser's own JavaScript engine runs the code. It is faster. Everything a
// worker has is in reach of the code, and only the frame's policy and origin hold it back.
self.onmessage = ({data: {port, code}}) => {
  const waiting = new Map();
  let calls = 0;
  const makeHost = names => {
    const functions = names.map(name => [
      name,
      args =>
        new Promise((resolve, reject) => {
          calls += 1;
          waiting.set(calls, {resolve, reject});
          port.postMessage(['call', calls, name, JSON.stringify(args ?? {})]);
        }),
    ]);
    return Object.freeze(Object.fromEntries(functions));
  };
  let handle;
  try {
    const source = code.replace(/^\s*export\s+(?=(async\s+)?function\s+handle\b)/m, '');
    handle = new Function(`"use strict"; ${source}; return handle;`)();
  } catch (error) {
    port.postMessage(['broken', String(error)]);
    return;
  }
  port.onmessage = async ({data: [kind, id, ...rest]}) => {
    if (kind === 'reply') {
      const {resolve, reject} = waiting.get(id);
      waiting.delete(id);
      if (rest[0]) resolve(JSON.parse(rest[1]));
      else reject(new Error(rest[1]));
      return;
    }
    try {
      const output = await handle(JSON.parse(rest[0]), makeHost(JSON.parse(rest[1])));
      port.postMessage(['result', id, true, JSON.stringify(output ?? {})]);
    } catch (error) {
      port.postMessage(['result', id, false, String(error)]);
    }
  };
  port.postMessage(['ready']);
};
