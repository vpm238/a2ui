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

/** Reading the values that Craft's building blocks take. */

/** Font size, line height and weight of each text variant. */
export const textVariants = {
  display: [36, 44, 400],
  title: [20, 28, 600],
  body: [16, 24, 400],
  label: [14, 20, 500],
  caption: [12, 16, 400],
};

/** `#AARRGGBB` or `#RRGGBB` as a CSS color. Anything else is no color. */
export function color(value) {
  if (typeof value !== 'string' || !/^#([0-9a-f]{6}|[0-9a-f]{8})$/i.test(value)) return undefined;
  return value.length === 7 ? value : `#${value.slice(3)}${value.slice(1, 3)}`;
}

/** A length in pixels, `fill` or `hug`. */
export function extent(value) {
  if (value === 'fill') return '100%';
  return typeof value === 'number' && value >= 0 ? value : undefined;
}

/** One length for all sides, `[vertical, horizontal]`, or `[top, end, bottom, start]`. */
export function insets(value) {
  const sides = typeof value === 'number' ? [value] : Array.isArray(value) ? value : [];
  return sides.map(side => `${side}px`).join(' ') || undefined;
}

const alignments = {start: 'flex-start', center: 'center', end: 'flex-end', stretch: 'stretch'};
const distributions = {
  ...alignments,
  spaceBetween: 'space-between',
  spaceAround: 'space-around',
  spaceEvenly: 'space-evenly',
};

/** The styles of a Row or a Column. */
export function flexStyle(props, direction) {
  return {
    display: 'flex',
    flexDirection: direction,
    gap: props.gap ?? 0,
    alignItems: alignments[props.crossAxisAlignment] ?? 'flex-start',
    justifyContent: distributions[props.mainAxisAlignment] ?? 'flex-start',
    width: extent(props.width),
    height: extent(props.height),
    minWidth: 0,
  };
}

/** The styles of a Box. */
export function boxStyle(props) {
  const {border} = props;
  const width = typeof border === 'number' ? border : border?.width;
  return {
    boxSizing: 'border-box',
    width: extent(props.width),
    height: extent(props.height),
    padding: insets(props.padding),
    background: color(props.color),
    borderRadius: props.cornerRadius,
    border: width > 0 ? `${width}px solid ${color(border.color) ?? 'currentColor'}` : undefined,
    flex: props.flex >= 1 ? `${props.flex} 1 0` : '0 1 auto',
    minWidth: 0,
  };
}

/** The styles of a Text. */
export function textStyle(props) {
  const [size, lineHeight, weight] = textVariants[props.variant] ?? textVariants.body;
  return {
    margin: 0,
    fontSize: size,
    lineHeight: `${lineHeight}px`,
    fontWeight: weight,
    color: color(props.color),
  };
}

/** Text shows strings, numbers and booleans, and nothing else. */
export function displayText(value) {
  return ['string', 'number', 'boolean'].includes(typeof value) ? String(value) : '';
}

/** The items' ids if all have one, or their indexes. */
export function itemKeys(items) {
  const ids = items.map(item => item?.id);
  const isKey = id => typeof id === 'string' || Number.isInteger(id);
  const isUsable = ids.every(isKey) && new Set(ids).size === ids.length;
  return isUsable ? ids : items.map((_, index) => index);
}

/** Outlines of Material icons, on a grid of 24 by 24. */
export const iconPaths = {
  send: 'M2.01 21 23 12 2.01 3 2 10l15 2-15 2z',
  arrowForward: 'm12 4-1.41 1.41L16.17 11H4v2h12.17l-5.58 5.59L12 20l8-8z',
  check: 'M9 16.17 4.83 12l-1.42 1.41L9 19 21 7l-1.41-1.41z',
  error: 'M12 2a10 10 0 1 0 0 20 10 10 0 0 0 0-20zm1 15h-2v-2h2zm0-4h-2V7h2z',
  info: 'M12 2a10 10 0 1 0 0 20 10 10 0 0 0 0-20zm1 15h-2v-6h2zm0-8h-2V7h2z',
};
