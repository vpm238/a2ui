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
 * Runs untrusted code in a worker, inside an invisible frame with an origin of its own.
 *
 * The code exports `handle(input, host)`. It gets JSON and returns JSON, and can call only what the
 * app grants. Everything that comes out is checked here, as if an attacker had sent it.
 */

const DEFAULTS = {
  /** Time for one stretch of work between two waits, stopped by the interpreter. */
  jobMs: 100,
  /** Time without any sign of life, after which the worker is stopped. */
  silentMs: 300,
  memoryBytes: 32 * 1024 * 1024,
  messageChars: 1_000_000,
  callsPerEvent: 20,
};

const frameSource = engine => `<!doctype html>
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; worker-src blob:;
  script-src 'unsafe-inline' blob: 'wasm-unsafe-eval' ${engine === 'native' ? "'unsafe-eval'" : ''}">
<script>
  onmessage = ({data, ports}) => {
    onmessage = null;
    const url = URL.createObjectURL(new Blob([data.worker], {type: 'text/javascript'}));
    const worker = new Worker(url);
    worker.postMessage({...data.start, port: ports[0]}, [ports[0]]);
  };
</script>`;

let nextEvent = 1;

export class Sandbox {
  /**
   * @param {object} options
   * @param {string} options.code
   * @param {Record<string, (args: any) => any>} [options.grants] What the code may call.
   * @param {{worker: string, wasm?: ArrayBuffer}} options.engine
   * @param {'quickjs' | 'native'} [options.kind]
   * @param {Partial<typeof DEFAULTS>} [options.limits]
   */
  constructor({code, grants = {}, engine, kind = 'quickjs', limits}) {
    this.grants = new Map(Object.entries(grants));
    this.names = JSON.stringify([...this.grants.keys()]);
    this.limits = {...DEFAULTS, ...limits};
    this.pending = new Map();
    this.asked = 0;
    const {port1, port2} = new MessageChannel();
    this.port = port1;
    port1.onmessage = ({data}) => this.receive(data);
    this.frame = document.createElement('iframe');
    this.frame.sandbox = 'allow-scripts';
    this.frame.hidden = true;
    this.frame.srcdoc = frameSource(kind);
    this.ready = new Promise((resolve, reject) => {
      this.started = {resolve, reject};
    });
    this.ready.catch(() => {});
    this.frame.onload = () => {
      this.frame.onload = null;
      const start = {code, wasm: engine.wasm, limits: this.limits};
      this.frame.contentWindow.postMessage({worker: engine.worker, start}, '*', [port2]);
    };
    document.body.append(this.frame);
  }

  /** Runs `handle` for an event, and gives what it returned. */
  async handle(input) {
    await this.ready;
    const id = nextEvent++;
    return new Promise((resolve, reject) => {
      if (this.stopped) return reject(this.stopped);
      this.pending.set(id, {resolve, reject});
      this.asked = 0;
      this.port.postMessage(['event', id, JSON.stringify(input), this.names]);
      this.watch();
    });
  }

  /** Ends the frame and its worker. State lives in the app, so a new sandbox can take over. */
  stop(reason = 'The sandbox was stopped') {
    if (this.stopped) return;
    this.stopped = new Error(reason);
    clearTimeout(this.timer);
    this.port.close();
    this.frame.remove();
    this.started.reject(this.stopped);
    for (const {reject} of this.pending.values()) reject(this.stopped);
    this.pending.clear();
  }

  watch() {
    clearTimeout(this.timer);
    if (this.pending.size === 0 || this.granting > 0) return;
    this.timer = setTimeout(() => this.stop('It took too long'), this.limits.silentMs);
  }

  receive(message) {
    if (!Array.isArray(message) || message.length > 4) return this.stop('It broke the protocol');
    const [kind, id, first, second] = message;
    const text = typeof second === 'string' ? second : '';
    if (text.length > this.limits.messageChars) return this.stop('It sent too much');
    switch (kind) {
      case 'ready':
        return this.started.resolve();
      case 'broken':
        return this.stop(String(id).slice(0, 500));
      case 'result':
        return this.finish(id, first, text);
      case 'call':
        return this.call(id, first, text);
      default:
        return this.stop('It broke the protocol');
    }
  }

  finish(id, ok, text) {
    const pending = this.pending.get(id);
    if (!pending) return;
    this.pending.delete(id);
    this.watch();
    if (!ok) return pending.reject(new Error(text.slice(0, 500)));
    try {
      pending.resolve(JSON.parse(text));
    } catch {
      this.stop('It broke the protocol');
    }
  }

  granting = 0;

  async call(id, name, text) {
    this.asked += 1;
    if (this.asked > this.limits.callsPerEvent) return this.stop('It called the app too often');
    const grant = this.grants.get(name);
    if (!grant || !Number.isInteger(id)) return this.stop('It called something it was not granted');
    this.granting += 1;
    clearTimeout(this.timer);
    let reply;
    try {
      reply = ['reply', id, true, JSON.stringify((await grant(JSON.parse(text))) ?? null)];
    } catch (error) {
      reply = ['reply', id, false, error.message];
    }
    this.granting -= 1;
    if (this.stopped) return;
    this.port.postMessage(reply);
    this.watch();
  }
}

/** Loads what a sandbox needs, once per page. */
export async function loadEngine(kind = 'quickjs', base = new URL('dist/', import.meta.url)) {
  const load = async name => {
    const response = await fetch(new URL(name, base));
    if (!response.ok) throw new Error(`${name}: ${response.status}. Run "npm run build" first.`);
    return response;
  };
  const worker = load(`worker_${kind}.js`).then(r => r.text());
  const wasm = kind === 'quickjs' ? load('quickjs.wasm').then(r => r.arrayBuffer()) : undefined;
  return {worker: await worker, wasm: await wasm};
}
