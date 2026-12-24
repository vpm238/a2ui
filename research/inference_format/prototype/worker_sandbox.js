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

const POLICY = `default-src 'none'; worker-src blob:; script-src 'unsafe-inline' blob: 'wasm-unsafe-eval'`;
const STARTER = `<!doctype html><meta http-equiv="Content-Security-Policy" content="${POLICY}"><script>
onmessage = ({data, ports}) => {
  onmessage = null;
  const worker = new Worker(URL.createObjectURL(new Blob([data.source], {type: 'text/javascript'})));
  worker.postMessage({port: ports[0], wasm: data.wasm, code: data.code}, [ports[0]]);
};
</script>`;

/**
 * Gives each screen's code a hidden frame with an origin of its own, a worker in it, and an interpreter
 * in that. The code would have to break out of all of them to reach the page.
 */
export const workerSandbox =
  ({source, wasm, onTime}) =>
  (code, onMessage, onError) => {
    const {port1, port2} = new MessageChannel();
    const frame = document.createElement('iframe');
    frame.sandbox = 'allow-scripts';
    frame.hidden = true;
    frame.srcdoc = STARTER;
    let [open, busy, timer, began] = [true, 1, 0, performance.now()];
    const close = () => {
      open = false;
      clearTimeout(timer);
      port1.close();
      frame.remove();
    };
    const watch = ms => {
      clearTimeout(timer);
      timer = setTimeout(() => {
        close();
        onError('The code took too long, and its sandbox was stopped');
      }, ms);
    };
    const tell = message => {
      if (!open) return;
      if (busy++ === 0) began = performance.now();
      port1.postMessage(message);
      watch(2000);
    };
    port1.onmessage = ({data}) => {
      if (data.message) onMessage(data.message);
      if (data.error) onError(data.error);
      if (data.done && --busy === 0) {
        clearTimeout(timer);
        onTime?.(performance.now() - began);
      }
    };
    frame.onload = () => {
      frame.onload = null;
      frame.contentWindow.postMessage({source, wasm, code}, '*', [port2]);
    };
    document.body.append(frame);
    watch(15000);
    return {receive: message => tell({receive: message}), ring: id => tell({ring: id}), close};
  };
