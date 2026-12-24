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

/** Draws Craft templates with DOM elements, without a framework. */

import {boxStyle, color, displayText, flexStyle, iconPaths, itemKeys, textStyle} from './values.js';
import {CraftView} from './view.js';

/**
 * Shows a template in `container`, and keeps it up to date as the container resizes.
 *
 * @param {object} options
 * @param {import('./engine.js').CraftEngine} options.engine
 * @param {HTMLElement} options.container
 * @param {string} options.library
 * @param {string} options.widget
 * @param {object} [options.args] The template's arguments.
 * @param {unknown} [options.data] What `data` reads in the template.
 * @param {(event: {name: string, arguments: object}) => void} [options.onEvent]
 * @param {(error: {kind: string, message: string}) => void} [options.onError]
 * @param {Record<string, Block>} [options.blocks] More building blocks, or other ones.
 * @param {Record<string, HTMLElement>} [options.hostViews] Elements for `{$hostWidget: id}`.
 */
export function mount({engine, container, library, widget, args, data, ...options}) {
  const surface = engine.open(library, widget);
  const blocks = {...domBlocks, ...options.blocks};
  const host = {
    create(type, props) {
      if (type === 'craft::Host') return options.hostViews?.[props.id] ?? unknown(props.id);
      const block = blocks[type] ?? {create: () => unknown(type), update() {}};
      const element = block.create(props);
      element.craftBlock = block;
      block.update(element, props);
      return element;
    },
    update(element, props) {
      element.craftBlock?.update(element, props);
    },
    showRoot(element) {
      container.replaceChildren(element);
    },
  };
  const view = new CraftView(surface, host, options);
  const motion = matchMedia('(prefers-reduced-motion: reduce)');
  const readMedia = () =>
    surface.setMedia({
      width: container.clientWidth,
      height: innerHeight,
      reducedMotion: motion.matches,
    });
  const refresh = () => {
    // Most resizes stay within a size class, and need no render.
    if (readMedia()) view.render();
  };
  surface.setArguments(args ?? {});
  surface.setData(data);
  readMedia();
  view.render();
  const observer = new ResizeObserver(refresh);
  observer.observe(container);
  motion.addEventListener('change', refresh);
  return {
    surface,
    setArguments(args) {
      surface.setArguments(args);
      view.render();
    },
    setData(data) {
      surface.setData(data);
      view.render();
    },
    /** Shows the templates that the engine has now. */
    reload() {
      surface.reload(engine);
      view.render();
    },
    dispose() {
      observer.disconnect();
      motion.removeEventListener('change', refresh);
      container.replaceChildren();
      surface.dispose();
    },
  };
}

function unknown(name) {
  return element('span', {color: '#D93025'}, `Unknown: ${name}`);
}

function element(tag, style = {}, text = '') {
  const created = document.createElement(tag);
  setStyle(created, style);
  created.textContent = text;
  return created;
}

function setStyle(element, style) {
  for (const [name, value] of Object.entries(style)) {
    const isLength = typeof value === 'number' && !['fontWeight', 'opacity'].includes(name);
    element.style[name] = value === undefined ? '' : isLength ? `${value}px` : value;
  }
}

/** Makes `children` the element's children. Those that stay aren't touched, so they keep focus. */
function setChildren(element, children) {
  const wanted = new Set(children);
  for (const child of [...element.childNodes]) {
    if (!wanted.has(child)) child.remove();
  }
  children.forEach((child, index) => {
    if (element.childNodes[index] !== child) {
      element.insertBefore(child, element.childNodes[index] ?? null);
    }
  });
}

const views = list => (Array.isArray(list) ? list.filter(item => item instanceof Element) : []);

const flex = direction => ({
  create: () => element('div'),
  update(element, props) {
    setStyle(element, flexStyle(props, direction));
    setChildren(element, views(props.children));
  },
});

/** How each button variant looks, by background, text and border. */
const buttonColors = {
  filled: ['#0B57D0', '#FFFFFF', 'transparent'],
  tonal: ['#D3E3FD', '#041E49', 'transparent'],
  outlined: ['transparent', 'light-dark(#0B57D0, #A8C7FA)', '#747775'],
  text: ['transparent', 'light-dark(#0B57D0, #A8C7FA)', 'transparent'],
};

/**
 * @typedef {object} Block
 * @property {(props: object) => HTMLElement} create Makes the element. `update` follows at once.
 * @property {(element: HTMLElement, props: object) => void} update Shows `props`.
 */

/** Craft's building blocks. @type {Record<string, Block>} */
export const domBlocks = {
  'core::Row': flex('row'),
  'core::Column': flex('column'),
  'core::Box': {
    create: () => element('div'),
    update(element, props) {
      setStyle(element, boxStyle(props));
      setChildren(element, views([props.child]));
    },
  },
  'core::Text': {
    create: props => element(props.level >= 1 ? `h${Math.min(props.level, 6)}` : 'span'),
    update(element, props) {
      setStyle(element, textStyle(props));
      element.textContent = displayText(props.text);
    },
  },
  'core::Icon': {
    create() {
      const svg = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
      svg.setAttribute('viewBox', '0 0 24 24');
      svg.append(document.createElementNS(svg.namespaceURI, 'path'));
      return svg;
    },
    update(svg, props) {
      const size = props.size ?? 24;
      const fill = color(props.color) ?? 'currentColor';
      setStyle(svg, {width: size, height: size, flex: 'none', fill});
      svg.firstChild.setAttribute('d', iconPaths[props.name] ?? '');
      if (props.label) {
        svg.setAttribute('role', 'img');
        svg.setAttribute('aria-label', props.label);
      } else {
        svg.setAttribute('aria-hidden', 'true');
      }
    },
  },
  'core::Divider': {
    create: () => element('hr'),
    update(element, props) {
      const [thickness, background] = [props.thickness ?? 1, color(props.color) ?? '#C4C7C5'];
      const size =
        props.axis === 'vertical'
          ? {width: thickness, alignSelf: 'stretch'}
          : {height: thickness, width: '100%'};
      setStyle(element, {margin: 0, border: 'none', background, ...size});
    },
  },
  'core::Button': {
    create() {
      const button = element('button');
      button.type = 'button';
      button.addEventListener('click', () => button.craftPress?.());
      return button;
    },
    update(button, props) {
      const [background, text, border] = buttonColors[props.variant] ?? buttonColors.filled;
      const style = {background, color: text, border: `1px solid ${border}`};
      setStyle(button, {
        ...style,
        font: 'inherit',
        minHeight: 40,
        padding: '8px 16px',
        borderRadius: 20,
        cursor: props.onPressed ? 'pointer' : 'default',
        opacity: props.onPressed ? 1 : 0.4,
      });
      button.disabled = !props.onPressed;
      button.craftPress = props.onPressed;
      if (props.label) button.setAttribute('aria-label', props.label);
      setChildren(button, views([props.child]));
    },
  },
  'core::TextInput': {
    create() {
      const label = element('label', {display: 'grid', gap: 4, width: '100%'});
      const input = element('input', {
        font: 'inherit',
        minHeight: 40,
        padding: '0 12px',
        borderRadius: 4,
        border: '1px solid #747775',
        boxSizing: 'border-box',
        width: '100%',
      });
      input.addEventListener('input', () => label.craftChange?.({value: input.value}));
      label.append(element('span', textStyle({variant: 'caption'})), input);
      return label;
    },
    update(label, props) {
      const [caption, input] = label.children;
      caption.textContent = displayText(props.label);
      input.placeholder = displayText(props.placeholder);
      input.disabled = !props.onChanged;
      label.craftChange = props.onChanged;
      // The text is the user's while they type: set it only when the template means another.
      const value = displayText(props.value);
      if (input.value !== value) input.value = value;
    },
  },
  'core::LazyList': {
    create: () => element('div', {overflow: 'auto', width: '100%'}),
    update: updateLazyList,
  },
  'craft::Error': {
    create: () => element('span', {color: '#D93025', fontSize: 12}),
    update(element, props) {
      element.textContent = '⚠ This part could not be shown';
      element.title = props.message;
    },
  },
};

/** Builds each row when it comes near the visible part, and lets go of it when it leaves. */
function updateLazyList(list, {items = [], builder, gap = 0, height = 320}) {
  setStyle(list, {height: height === 'fill' ? '100%' : height});
  const keys = itemKeys(items);
  list.craftObserver ??= new IntersectionObserver(
    entries => {
      for (const {target, isIntersecting} of entries) {
        if (isIntersecting) {
          target.craftShow();
        } else if (target.craftKey !== undefined && target.firstChild) {
          // Keeps the row's height, so that nothing jumps.
          target.style.minHeight = `${target.offsetHeight}px`;
          target.replaceChildren();
          list.craftBuilder.release(target.craftKey);
        }
      }
    },
    {root: list, rootMargin: '200px'},
  );
  list.craftBuilder = builder;
  list.craftRows ??= new Map();
  const rows = new Map();
  items.forEach((item, index) => {
    const key = keys[index];
    const row = list.craftRows.get(key) ?? element('div', {minHeight: 40});
    list.craftRows.delete(key);
    rows.set(key, row);
    row.style.marginTop = index > 0 ? `${gap}px` : '';
    row.craftKey = key;
    row.craftShow = () => row.replaceChildren(builder.build(key, item));
    if (row.firstChild) row.craftShow();
    else list.craftObserver.observe(row);
  });
  for (const [key, row] of list.craftRows) {
    list.craftObserver.unobserve(row);
    if (row.firstChild) builder.release(key);
  }
  list.craftRows = rows;
  builder.onChange = (key, view) => rows.get(key)?.replaceChildren(view);
  setChildren(list, [...rows.values()]);
}
