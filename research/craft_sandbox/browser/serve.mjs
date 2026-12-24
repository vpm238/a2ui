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

// Serves the repository, for the demo and the measurements. The demo uses craft-engine/web too.
import {createReadStream, existsSync, statSync} from 'node:fs';
import {createServer} from 'node:http';
import {extname, join, normalize} from 'node:path';
import {fileURLToPath} from 'node:url';

const root = fileURLToPath(new URL('../../..', import.meta.url));
const types = {
  '.html': 'text/html; charset=utf-8',
  '.js': 'text/javascript; charset=utf-8',
  '.json': 'application/json',
  '.wasm': 'application/wasm',
};

export const DEMO = '/research/craft_sandbox/browser/demo.html';

export function serve(port = 0) {
  const server = createServer((request, response) => {
    const {pathname} = new URL(request.url, 'http://localhost');
    server.emit('visit', pathname);
    if (pathname === '/') return response.writeHead(302, {location: DEMO}).end();
    const file = join(root, normalize(decodeURIComponent(pathname)));
    const isServed = ['research/craft_sandbox/', 'craft-engine/'].some(folder =>
      file.startsWith(join(root, folder)),
    );
    if (!isServed || !existsSync(file) || !statSync(file).isFile()) {
      return response.writeHead(404).end('Not found');
    }
    response.writeHead(200, {'content-type': types[extname(file)] ?? 'text/plain; charset=utf-8'});
    return createReadStream(file).pipe(response);
  });
  return new Promise(resolve => server.listen(port, '127.0.0.1', () => resolve(server)));
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  await serve(Number(process.env.PORT ?? 8081));
  console.log(`The demo is at http://localhost:${process.env.PORT ?? 8081}`);
}
