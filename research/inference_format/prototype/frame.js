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

const POLICY = `default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; img-src data:`;
const VARIABLES = ['--surface', '--ink', '--soft', '--line', '--accent', '--accent-ink'];
// A content policy doesn't stop WebRTC, which can reach other computers, so its names are taken away.
const NO_RTC = `for(const n of['RTCPeerConnection','webkitRTCPeerConnection'])Object.defineProperty(window,n,{value:undefined});`;

/** A canvas can't use `light-dark()` or `var()`, so frames get colours like `rgb(28, 27, 58)`. */
function plainColour(variable) {
  const probe = document.createElement('i');
  probe.style.color = `var(${variable})`;
  document.getElementById('screen').append(probe);
  const {color} = getComputedStyle(probe);
  probe.remove();
  return color;
}

/** The HTML that the author wrote, with `frame` and the design's variables in front of it. */
export const innerPage = (html, data = 'null', colours = '') =>
  `<!doctype html><meta charset="utf-8"><meta http-equiv="Content-Security-Policy" content="${POLICY}"><style>:root{${colours}}body{margin:0;font:15px/1.45 system-ui,sans-serif;color:var(--ink);background:var(--surface)}</style><script>${NO_RTC}window.frame={data:${data.replaceAll('<', '\\u003c')},onData:null,send:value=>parent.postMessage({value},'*')};
onmessage=e=>{if(e.source===parent&&'data'in e.data){frame.data=e.data.data;frame.onData?.(frame.data)}};</script>${html}`;

/** A page around it. Its policy allows no frame but the one inside, so that one can't go to another address. */
export const OUTER = `<!doctype html><meta http-equiv="Content-Security-Policy" content="${POLICY}; frame-src 'none'"><style>body{margin:0}iframe{border:0;display:block;width:100%;height:100vh}</style><body><script>
let inner;
onmessage=({source,data})=>{
  if(source===parent&&'html'in data){inner?.remove();inner=document.createElement('iframe');inner.sandbox='allow-scripts';inner.srcdoc=data.html;document.body.append(inner)}
  else if(source===parent)inner?.contentWindow.postMessage(data,'*');
  else if(source===inner?.contentWindow)parent.postMessage({value:data?.value},'*');
};</script>`;

/**
 * The Frame component, a generated iframe: a small HTML page that a model wrote for what no component can draw. It has an origin of its own and
 * no network. Like any component, it gets data and gives back a value. The surface says whether it may
 * be open: not in a screen that holds private data.
 */
export const frame = {
  create() {
    const element = document.createElement('div');
    element.listen = ({source, data}) => {
      if (element.frame && source === element.frame.contentWindow) element.change?.(data.value);
    };
    addEventListener('message', element.listen);
    element.dispose = () => removeEventListener('message', element.listen);
    return element;
  },
  update(element, {props, change}) {
    element.change = change;
    if (!props.allowed) {
      element.frame = null;
      element.html = undefined;
      element.replaceChildren('This drawing is closed, because the screen holds private data.');
      return;
    }
    const data = JSON.stringify(props.data ?? null);
    if (element.html !== props.html) {
      element.html = props.html;
      const colours = VARIABLES.map(v => `${v}:${plainColour(v)}`).join(';');
      const frame = (element.frame = document.createElement('iframe'));
      frame.className = 'frame';
      frame.sandbox = 'allow-scripts';
      frame.title = 'Generated iframe';
      frame.style.height = `${Math.min(+props.height || 240, 640)}px`;
      frame.srcdoc = OUTER;
      const html = innerPage(props.html, data, colours);
      frame.onload = () => {
        frame.onload = null;
        frame.contentWindow.postMessage({html}, '*');
      };
      // This label is part of the prototype, to show where the iframe starts and ends.
      const label = document.createElement('span');
      label.className = 'from';
      label.textContent = 'Generated iframe: HTML written by the model';
      element.className = 'generated';
      element.replaceChildren(label, frame);
    } else if (element.data !== data) {
      element.frame.contentWindow?.postMessage({data: props.data ?? null}, '*');
    }
    element.data = data;
  },
};
