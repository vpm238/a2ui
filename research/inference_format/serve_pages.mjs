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

// Runs pages on a server, and sends the device only A2UI messages. For devices that have no safe sandbox.
// One request opens a page, and its answer stays open: one A2UI message on each line. Every message from the
// device is a request of its own. This is a test server: it has no sign-in, and one process holds all pages.
import {randomUUID} from 'node:crypto';
import {createServer} from 'node:http';

import {compilePage} from './compile_page.mjs';

const MOST = 256 * 1024; // the longest message from a device, in characters

async function read(request) {
  let text = '';
  for await (const part of request.setEncoding('utf8'))
    if ((text += part).length > MOST) throw new Error('Too long');
  return JSON.parse(text);
}

/** `pages` holds the code of each page by name. `env` is that of openScreen, with `values` for the app's inputs. */
export function servePages(pages, env) {
  const open = new Map(); // a secret id -> its sandbox

  function start(name, {surfaceId, properties}, response) {
    const id = randomUUID();
    const timers = new Set();
    const line = value => response.write(`${JSON.stringify(value)}\n`);
    const close = () => {
      timers.forEach(clearTimeout);
      if (open.delete(id)) sandbox.close();
    };
    const options = {surfaceId, properties, catalogId: env.catalogId, values: env.values};
    const code = `${env.runtime}\n${compilePage(pages[name])}\nstart(Page, ${JSON.stringify(options)});`;
    const sandbox = env.sandbox(code, message => {
      if (!open.has(id)) return;
      if (!message.timer) return line(message);
      const timer = setTimeout(() => {
        timers.delete(timer);
        try {
          sandbox.ring(message.timer);
        } catch (error) {
          line({error: error.message});
        }
      }, message.ms);
      timers.add(timer);
    });
    open.set(id, sandbox);
    response.on('close', close);
    response.setHeader('content-type', 'application/x-ndjson');
    line({id});
  }

  return createServer(async (request, response) => {
    const [, what, name] = request.url.split('/');
    try {
      if (request.method !== 'POST') return response.writeHead(405).end();
      const body = await read(request);
      if (what === 'open' && Object.hasOwn(pages, name)) return start(name, body, response);
      if (what !== 'send' || !open.has(name)) return response.writeHead(404).end();
      open.get(name).receive(body);
      response.writeHead(204).end();
    } catch (error) {
      if (!response.headersSent) response.writeHead(400);
      response.end(JSON.stringify({error: error.message}));
    }
  });
}
