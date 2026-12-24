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

// The device's side of serve_pages.mjs. It has no code of the page, and no interpreter.

/** Gives `remote` for openScreen: the page `name` of the server at `address`. */
export const remotePage = (address, name) => (start, onMessage, onError) => {
  const stop = new AbortController();
  let known;
  const id = new Promise(resolve => (known = resolve));
  let last = id; // one message at a time, so that they arrive in order
  const failed = error => stop.signal.aborted || onError(error);
  const post = (path, body) =>
    fetch(`${address}/${path}`, {method: 'POST', body: JSON.stringify(body), signal: stop.signal});

  async function listen() {
    const response = await post(`open/${name}`, start);
    if (!response.ok) throw new Error(`The server refused ${name}: ${response.status}`);
    let rest = '';
    for await (const part of response.body.pipeThrough(new TextDecoderStream())) {
      const lines = (rest + part).split('\n');
      rest = lines.pop();
      for (const message of lines.map(l => JSON.parse(l)))
        if (message.id) known(message.id);
        else if (!stop.signal.aborted) onMessage(message);
    }
    throw new Error('The connection to the page closed');
  }
  listen().catch(failed);
  return {
    receive(message) {
      last = last
        .then(async () => {
          const response = await post(`send/${await id}`, message);
          if (!response.ok) throw new Error((await response.json().catch(() => ({}))).error ?? `The server answered ${response.status}`); // prettier-ignore
        })
        .catch(failed);
    },
    close: () => stop.abort(),
  };
};
