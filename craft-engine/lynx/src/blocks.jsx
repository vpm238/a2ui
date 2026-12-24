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

/** Craft's building blocks, drawn with Lynx's own elements. */

import {createContext, useContext, useEffect, useReducer, useState} from '@lynx-js/react';

import {
  boxStyle,
  displayText,
  flexStyle,
  iconPaths,
  itemKeys,
  textStyle,
} from '../../web/src/values.js';

const colors = {ink: '#1f1f1f', primary: '#0b57d0', line: '#c4c7c5', error: '#d93025'};

/** In Lynx, a length needs its unit. */
const lengths = ['width', 'height', 'gap', 'minWidth', 'fontSize', 'borderRadius', 'margin'];
function lynxStyle(style) {
  const entries = Object.entries(style)
    .filter(([, value]) => value !== undefined)
    .map(([name, value]) => [
      name,
      typeof value === 'number' && lengths.includes(name) ? `${value}px` : String(value),
    ]);
  return Object.fromEntries(entries);
}

const Flex = direction => props => (
  <view style={lynxStyle(flexStyle(props, direction))}>{props.children}</view>
);

function Box(props) {
  const {background, ...style} = boxStyle(props);
  return <view style={lynxStyle({...style, backgroundColor: background})}>{props.child}</view>;
}

/** The color of text without one. Lynx's text doesn't take it from the view around it. */
const TextColor = createContext(colors.ink);

function Text(props) {
  const inherited = useContext(TextColor);
  const style = textStyle(props);
  return (
    <text style={lynxStyle({...style, color: style.color ?? inherited})}>
      {displayText(props.text)}
    </text>
  );
}

function Icon({name, size = 24, label}) {
  const path = iconPaths[name] ?? '';
  const svg =
    '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">' +
    `<path d="${path}" fill="${colors.ink}"/></svg>`;
  return (
    <svg
      content={svg}
      accessibility-label={label ?? ''}
      style={{width: `${size}px`, height: `${size}px`}}
    />
  );
}

function Divider() {
  return <view style={{width: '100%', height: '1px', backgroundColor: colors.line}} />;
}

const buttons = {
  filled: {backgroundColor: colors.primary, borderColor: colors.primary, color: '#ffffff'},
  outlined: {backgroundColor: 'transparent', borderColor: '#747775', color: colors.primary},
  text: {backgroundColor: 'transparent', borderColor: 'transparent', color: colors.primary},
};

function Button({child, onPressed, variant, label}) {
  const {color, ...look} = buttons[variant] ?? buttons.filled;
  const style = {
    ...look,
    display: 'flex',
    alignItems: 'center',
    justifyContent: 'center',
    minHeight: '40px',
    padding: '8px 16px',
    borderWidth: '1px',
    borderStyle: 'solid',
    borderRadius: '20px',
    opacity: onPressed ? '1' : '0.4',
  };
  return (
    <view
      style={style}
      accessibility-element={true}
      accessibility-label={label ?? ''}
      accessibility-trait="button"
      bindtap={() => onPressed?.()}
    >
      <TextColor.Provider value={color}>{child}</TextColor.Provider>
    </view>
  );
}

/** A text field. It shows `value` at first, and then what is typed. */
function TextInput({value, onChanged, label, placeholder}) {
  const [first] = useState(displayText(value));
  return (
    <view style={{display: 'flex', flexDirection: 'column', width: '100%'}}>
      {label ? <text style={{color: colors.ink, fontSize: '12px'}}>{label}</text> : null}
      <input
        default-value={first}
        placeholder={placeholder ?? ''}
        disabled={!onChanged}
        accessibility-label={label ?? ''}
        bindinput={event => onChanged?.({value: event.detail.value})}
        style={{
          height: '40px',
          padding: '0px 12px',
          border: `1px solid ${colors.line}`,
          borderRadius: '4px',
          color: colors.ink,
          fontSize: '16px',
        }}
      />
    </view>
  );
}

/** How many rows are built at a time. More are built before the last ones come into view. */
const page = 20;

/** A list that builds its rows in pages while it scrolls. It keeps them until it goes. */
function LazyList({items = [], builder, gap = 0, height = 320}) {
  const [, renderAgain] = useReducer(count => count + 1, 0);
  const [wanted, setWanted] = useState(page);
  const keys = itemKeys(items);
  const count = Math.min(wanted, items.length);
  useEffect(() => {
    builder.onChange = renderAgain;
    for (let index = 0; index < count; index += 1) builder.build(keys[index], items[index]);
  }, [items, builder, count]);
  const rows = keys.slice(0, count).filter(key => builder.views.has(key));
  return (
    <list
      list-type="single"
      span-count={1}
      scroll-orientation="vertical"
      lower-threshold-item-count={page / 2}
      bindscrolltolower={() => setWanted(rows.length + page)}
      style={{width: '100%', height: height === 'fill' ? '100%' : `${height}px`}}
    >
      {rows.map((key, index) => (
        <list-item key={String(key)} item-key={String(key)}>
          <view style={{paddingTop: index > 0 ? `${gap}px` : '0px'}}>{builder.views.get(key)}</view>
        </list-item>
      ))}
    </list>
  );
}

const Failure = () => (
  <text style={{color: colors.error, fontSize: '12px'}}>⚠ This part could not be shown</text>
);

export const lynxBlocks = {
  'core::Row': Flex('row'),
  'core::Column': Flex('column'),
  'core::Box': Box,
  'core::Text': Text,
  'core::Icon': Icon,
  'core::Divider': Divider,
  'core::Button': Button,
  'core::TextInput': TextInput,
  'core::LazyList': LazyList,
  'craft::Error': Failure,
};
