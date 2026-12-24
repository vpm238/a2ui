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

// Uses a screen as a person would, by what it says, so that the same check fits any way of writing.
import {openScreen} from '../host.mjs';

const TEXTS = ['text', 'title', 'subtitle', 'labelText', 'label', 'errorText', 'helperText', 'leadingText', 'trailingText', 'supportingText', 'headline', 'trailingSupportingText']; // prettier-ignore
const strings = props =>
  TEXTS.map(k => props[k])
    .concat((Array.isArray(props.items) ? props.items : []).flatMap(strings))
    .filter(t => typeof t === 'string' && t !== '');

export async function use(what, {tools, functions} = {}) {
  const sent = [];
  const errors = [];
  const messages = [];
  const timers = [];
  let now = 0;
  const screen = openScreen(what, {
    tools,
    functions,
    onEvent: (name, data) => sent.push([name, data]),
    onError: error => errors.push(error.message),
    onMessage: message => messages.push(message),
    later: (run, ms) => timers.push({run, at: now + ms}),
  });
  const {surface, settled} = screen;
  await settled();
  const all = () => surface.shown();
  const text = () => all().flatMap(i => [...strings(i.props), i.failed]).filter(Boolean).join(' | '); // prettier-ignore
  const says = item => [item, ...item.inside].flatMap(i => strings(i.props));
  const need = (item, what) => {
    if (!item) throw new Error(`There is no ${what}: ${text().slice(0, 300)}`);
    return item;
  };
  const buttons = label =>
    all().filter(i => i.tap && !i.change && (i.type === 'Card' ? says(i).some(t => t.startsWith(label)) : (i.props.labelText ?? i.props.tooltip) === label)); // prettier-ignore
  const input = label => {
    const items = all();
    const before = i => items.slice(0, i).reverse().find(o => strings(o.props).length > 0); // prettier-ignore
    const found = items.findIndex(
      (it, i) => it.change && (strings(it.props).concat(it.props.placeholder ?? []).some(t => t.startsWith(label)) || (it.type === 'Slider' && !it.props.leadingText && strings(before(i)?.props ?? {}).some(t => t.startsWith(label)))), // prettier-ignore
    );
    return need(items[found], `input ${label}`);
  };
  const able = item => {
    if (item.props.disabled) throw new Error(`${strings(item.props)[0]} is disabled`);
    return item;
  };
  return {
    sent,
    errors,
    messages,
    text,
    all,
    settled,
    surface, // prettier-ignore
    disabled: label => Boolean(need(buttons(label)[0], `button ${label}`).props.disabled),
    count: label => buttons(label).length,
    error: label => {
      const it = input(label);
      return it.props.errorText || it.failed || '';
    },
    value: label => input(label).props.value ?? '',
    async tap(label, nth = 0) {
      able(need(buttons(label)[nth], `button ${label}`)).tap();
      await settled();
    },
    async set(label, value) {
      able(input(label)).change(value);
      await settled();
    },
    /** Chooses one of several, however they are shown. */
    async pick(label) {
      const options = o => (Array.isArray(o) ? o : []).map(x => (typeof x === 'string' ? {label: x, value: x} : {label: x.label ?? x.labelText, value: x.value})); // prettier-ignore
      const chooser = all().find(
        i => i.change && options(i.props.options).some(o => o.label === label),
      );
      if (!chooser) return this.tap(label);
      const {value} = options(chooser.props.options).find(o => o.label === label);
      able(chooser).change(chooser.type === 'RadioButton' ? value : [value]);
      await settled();
    },
    async wait(ms) {
      for (const until = now + ms; ; ) {
        const next = timers.filter(t => t.at <= until).sort((a, b) => a.at - b.at)[0];
        if (!next) return void (now = until);
        timers.splice(timers.indexOf(next), 1);
        now = Math.max(now, next.at);
        next.run();
        await settled();
      }
    },
  };
}
