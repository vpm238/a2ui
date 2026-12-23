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

/** Craft's building blocks as React components for the web. */

import {createElement as h, useEffect, useReducer} from 'react';

import {boxStyle, displayText, flexStyle, iconPaths, itemKeys, textStyle} from './values.js';

const flex = direction => props =>
  h('div', {style: flexStyle(props, direction)}, ...(props.children ?? []));

export const reactDomBlocks = {
  'core::Row': flex('row'),
  'core::Column': flex('column'),
  'core::Box': props => h('div', {style: boxStyle(props)}, props.child),
  'core::Text': props =>
    h(props.level ? `h${props.level}` : 'span', {style: textStyle(props)}, displayText(props.text)),
  'core::Icon': ({name, size = 24, label}) =>
    h(
      'svg',
      {viewBox: '0 0 24 24', width: size, height: size, 'aria-label': label, fill: 'currentColor'},
      h('path', {d: iconPaths[name]}),
    ),
  'core::Divider': () => h('hr', {style: {width: '100%'}}),
  'core::Button': ({child, onPressed}) =>
    h('button', {type: 'button', disabled: !onPressed, onClick: () => onPressed()}, child),
  'core::TextInput': ({value, onChanged, label}) =>
    h('input', {
      'aria-label': label,
      value: displayText(value),
      disabled: !onChanged,
      onChange: event => onChanged({value: event.target.value}),
    }),
  'core::LazyList': LazyList,
  'craft::Error': ({message}) => h('span', {title: message}, '⚠ This part could not be shown'),
};

/** Shows every item. A real app passes `builder` to its list component instead. */
function LazyList({items = [], builder}) {
  const [, renderAgain] = useReducer(count => count + 1, 0);
  const keys = itemKeys(items);
  useEffect(() => {
    builder.onChange = renderAgain;
    items.forEach((item, index) => builder.build(keys[index], item));
    renderAgain();
  }, [items, builder]);
  return h('div', null, ...keys.map(key => builder.views.get(key)));
}
