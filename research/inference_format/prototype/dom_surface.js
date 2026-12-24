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

// Draws an A2UI surface with HTML elements: the web's native components. Each element stays the same
// as long as its component does, so that text fields keep their focus.
const el = (tag, className = '', text) => {
  const made = document.createElement(tag);
  if (className) made.className = className;
  if (text !== undefined) made.textContent = text;
  return made;
};
const words = value =>
  value === undefined || value === null ? '' : typeof value === 'object' ? '' : String(value);
const setText = (element, value) => {
  if (element.textContent !== words(value)) element.textContent = words(value);
};
const token = value => words(value).split('-').pop();
function setChildren(element, wanted) {
  for (const child of [...element.childNodes]) if (!wanted.includes(child)) child.remove();
  wanted.forEach((child, i) => {
    if (element.childNodes[i] !== child) element.insertBefore(child, element.childNodes[i] ?? null);
  });
}
const icon = name => {
  const i = el('span', 'icon', words(name));
  i.setAttribute('aria-hidden', 'true');
  return i;
};
const options = value =>
  (Array.isArray(value) ? value : []).map(o =>
    typeof o === 'string'
      ? {label: o, value: o}
      : {label: words(o.label ?? o.labelText), value: o.value},
  );
const tapTarget = tag => () => {
  const button = el(tag, 'button');
  button.addEventListener('click', () => button.node.tap?.());
  return button;
};
const flex = {
  create: () => el('div'),
  update(e, {type, props}, inside) {
    e.className = `${type === 'Row' ? 'row' : 'column'} gap-${props.spacing ?? 'medium'} pad-${props.padding ?? 'none'} just-${props.justify ?? 'start'} align-${props.align ?? (type === 'Row' ? 'center' : 'stretch')} flow-${props.overflow ?? 'none'}`;
    setChildren(e, inside);
  },
};
const field = type => ({
  create() {
    const label = el('label', 'field');
    const input = el('input');
    input.addEventListener('input', () => label.node.change?.(input.value));
    label.append(el('span'), input, el('small'));
    return label;
  },
  update(label, {props, failed}) {
    const [caption, input, note] = label.children;
    setText(caption, props.label ?? props.supportingText);
    input.type =
      type ?? {number: 'number', email: 'email', tel: 'tel', url: 'url'}[props.type] ?? 'text';
    if (props.type === 'number') input.step = 'any';
    input.placeholder = words(props.placeholder);
    input.disabled = Boolean(props.disabled);
    const problem = props.errorText || (props.value ? failed : '');
    label.classList.toggle('wrong', Boolean(problem));
    setText(note, problem || props.helperText);
    const value = words(props.value ?? props.inputText);
    if (input.value !== value) input.value = value;
  },
});
const tick = kind => ({
  create() {
    const label = el('label', kind);
    const input = el('input');
    input.type = 'checkbox';
    if (kind === 'switch') input.setAttribute('role', 'switch');
    input.addEventListener('change', () => label.node.change?.(input.checked));
    label.append(input, el('span'));
    return label;
  },
  update(label, {props}) {
    label.firstChild.checked = Boolean(props.checked);
    label.firstChild.disabled = Boolean(props.disabled);
    setText(label.lastChild, props.label);
  },
});
/** A set of buttons, of which one or more are chosen. */
const choice = (list, role) => ({
  create() {
    const group = el('div', 'choice');
    group.append(el('span', 'caption'), el('div', 'segments'));
    group.setAttribute('role', 'group');
    return group;
  },
  update(group, {props, change}) {
    const [caption, box] = group.children;
    setText(caption, props.label);
    group.setAttribute('aria-label', words(props.label));
    const chosen = list
      ? Array.isArray(props.selectedValues)
        ? props.selectedValues
        : []
      : [props.value];
    const all = options(props.options);
    while (box.children.length > all.length) box.lastChild.remove();
    all.forEach((o, i) => {
      const button = box.children[i] ?? box.appendChild(el('button'));
      setText(button, o.label);
      button.disabled = Boolean(props.disabled);
      button.setAttribute('aria-pressed', chosen.includes(o.value));
      button.onclick = () => {
        if (!list) return change?.(o.value);
        if (!props.multiSelect) return change?.([o.value]);
        change?.(
          chosen.includes(o.value) ? chosen.filter(v => v !== o.value) : [...chosen, o.value],
        );
      };
    });
  },
});

const TYPES = {
  Column: flex,
  Row: flex,
  ButtonGroup: flex,
  Text: {
    create: ({props}) => el({headline: 'h2', title: 'h3'}[token(props.textStyle)] ?? 'p'),
    update(e, {props}) {
      e.className = `text ${token(props.textStyle) || 'body'}`;
      setText(e, props.text);
    },
  },
  Icon: {create: ({props}) => icon(props.icon), update: (e, {props}) => setText(e, props.icon)},
  Divider: {create: () => el('hr'), update() {}},
  Badge: {
    create: () => el('span', 'badge'),
    update: (e, {props}) => setText(e, props.text),
  },
  Banner: {
    create() {
      const e = el('div', 'banner');
      e.append(icon('info'), el('div'));
      e.lastChild.append(el('strong'), el('span'));
      return e;
    },
    update(e, {props}) {
      setText(e.firstChild, props.icon ?? 'info');
      setText(e.lastChild.firstChild, props.title);
      setText(e.lastChild.lastChild, props.text);
    },
  },
  Button: {
    create: tapTarget('button'),
    update(e, {props}) {
      e.className = `button ${props.configuration ?? 'filled'}`;
      e.disabled = Boolean(props.disabled);
      setText(e, props.labelText);
    },
  },
  IconButton: {
    create: tapTarget('button'),
    update(e, {props}) {
      e.className = `iconbutton ${props.configuration ?? 'standard'}`;
      e.disabled = Boolean(props.disabled);
      e.setAttribute('aria-label', words(props.tooltip ?? props.icon));
      if (e.name !== props.icon) e.replaceChildren(icon((e.name = props.icon)));
    },
  },
  Card: {
    create() {
      const card = el('div', 'card');
      card.append(el('strong'), el('span', 'caption'), el('div', 'column gap-small'));
      card.addEventListener(
        'click',
        e => card.node.tap && !e.target.closest('button, input, label') && card.node.tap(),
      );
      card.addEventListener(
        'keydown',
        e => e.target === card && ['Enter', ' '].includes(e.key) && card.click(),
      );
      return card;
    },
    update(card, {props, tap}, inside) {
      const [title, subtitle, body] = card.children;
      setText(title, props.title);
      setText(subtitle, props.subtitle);
      title.hidden = !words(props.title);
      subtitle.hidden = !words(props.subtitle);
      card.classList.toggle('taps', Boolean(tap));
      if (tap) card.tabIndex = 0;
      if (tap) card.setAttribute('role', 'button');
      setChildren(body, inside);
      body.hidden = inside.length === 0;
    },
  },
  TextField: field(),
  Search: field('search'),
  Datepicker: field('date'),
  Timepicker: field('time'),
  Checkbox: tick('checkbox'),
  Switch: tick('switch'),
  Slider: {
    create() {
      const label = el('label', 'slider');
      const input = el('input');
      input.type = 'range';
      input.addEventListener('input', () => label.node.change?.(+input.value));
      label.append(el('span'), input, el('span'));
      return label;
    },
    update(label, {props}) {
      const [before, input, after] = label.children;
      setText(before, props.leadingText);
      setText(after, props.trailingText);
      Object.assign(input, {
        min: props.min ?? 0,
        max: props.max ?? 100,
        step: props.step ?? 1,
        disabled: Boolean(props.disabled),
      });
      if (+input.value !== +props.value) input.value = props.value ?? 0;
    },
  },
  OptionSelector: choice(true),
  SegmentedButton: choice(true),
  RadioButton: choice(false),
  Chips: choice(false),
  ProgressIndicator: {
    create: () => el('progress'),
    update(e, {props}) {
      e.max = 100;
      if (props.behavior === 'determinate' || props.value !== undefined)
        e.value = +props.value || 0;
      else e.removeAttribute('value');
    },
  },
  List: {
    create: () => el('ul', 'list'),
    update(e, {props}) {
      e.replaceChildren(
        ...(Array.isArray(props.items) ? props.items : []).map(item => {
          const li = el('li');
          const main = el('div');
          main.append(
            el('span', '', words(item.headline)),
            el('small', '', words(item.supportingText)),
          );
          li.append(main, el('span', 'caption', words(item.trailingSupportingText)));
          return li;
        }),
      );
    },
  },
  Image: {
    create: () => el('img', 'image'),
    update(e, {props}) {
      // The surface has asked the app's rule about the address.
      if (props.allowed && e.src !== props.url) e.src = props.url;
      e.alt = '';
    },
  },
  Dialog: {
    create: () => el('div', 'dialog card'),
    update(e, {props}, inside) {
      e.hidden = !props.open;
      setChildren(e, [
        el('strong', '', words(props.title)),
        el('p', 'text body', words(props.supportingText)),
        ...inside,
      ]);
    },
  },
};

/** A component that another company wrote as a page. Its surface is drawn inside its own box. */
export const partComponent = (author, find) => ({
  create() {
    const box = el('section', 'part');
    // The app writes the name, so that a component can't pass for another company.
    box.append(el('small', 'from', `From ${author}`), el('div', 'inside'));
    box.dispose = () => box.view?.dispose();
    return box;
  },
  update(box, node) {
    const part = find(node.key);
    if (!part) return;
    if (box.screen !== part.screen) {
      box.view?.dispose();
      box.screen = part.screen;
      box.view = mountSurface(box.lastChild, part.screen.surface);
    } else box.view.draw();
  },
});

/** Shows a surface in an element. `added` holds the components that the app adds to the catalog. */
export function mountSurface(container, surface, added = {}) {
  const types = {...TYPES, ...added};
  let made = new Map();
  let waiting = false;
  function draw() {
    waiting = false;
    const next = new Map();
    const make = node => {
      const type = (Object.hasOwn(types, node.type) && types[node.type]) || {
        create: () => el('p', 'text body', `Unknown: ${node.type}`),
        update() {},
      };
      const place = `${node.key}:${node.type}`;
      const element = made.get(place) ?? type.create(node);
      element.node = node;
      next.set(place, element);
      type.update(element, node, node.nodes.map(make));
      return element;
    };
    setChildren(container, surface.components.has('root') ? surface.tree().map(make) : []);
    for (const [place, element] of made) if (!next.has(place)) element.dispose?.();
    made = next;
  }
  draw();
  return {
    /** Draws what changed, once, before the next frame. */
    update() {
      if (waiting) return;
      waiting = true;
      requestAnimationFrame(draw);
    },
    draw,
    dispose() {
      for (const element of made.values()) element.dispose?.();
      made.clear();
      container.replaceChildren();
    },
  };
}
