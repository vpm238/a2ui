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
 * Draws Craft templates with React components.
 *
 * It imports only `react`, and no component of its own names a DOM element, so the same file is the
 * start of a React Native or Lynx adapter: pass that platform's components as `blocks`, and a
 * surface from its native module. docs/integration/react-native-and-lynx.md says what is left.
 */

import {createElement, useEffect, useMemo, useRef, useState, useSyncExternalStore} from 'react';

import {CraftView} from './view.js';

/** The props of one node. Only the component that shows it renders again when they change. */
class NodeStore {
  constructor(type, props) {
    this.type = type;
    this.props = props;
    this.listeners = new Set();
  }

  set(props) {
    this.props = props;
    this.listeners.forEach(listener => listener());
  }

  subscribe = listener => {
    this.listeners.add(listener);
    return () => this.listeners.delete(listener);
  };

  read = () => this.props;
}

function CraftNode({node, blocks}) {
  const props = useSyncExternalStore(node.subscribe, node.read, node.read);
  const Block = blocks[node.type] ?? blocks['craft::Error'];
  return Block ? createElement(Block, props) : null;
}

let nextKey = 0;

/** Makes a `CraftView` whose views are React elements. `onRoot` gets the one to show. */
export function createReactView(surface, blocks, onRoot, options) {
  const host = {
    create: (type, props) =>
      createElement(CraftNode, {key: nextKey++, node: new NodeStore(type, props), blocks}),
    update: (element, props) => element.props.node.set(props),
    showRoot: onRoot,
  };
  return new CraftView(surface, host, options);
}

/**
 * Shows a template.
 *
 * @param {object} props
 * @param {() => import('./engine.js').CraftSurface} props.open Opens the surface, for example
 *   `() => engine.open('travel', 'FlightCard')`. Called once.
 * @param {Record<string, import('react').ComponentType<any>>} props.blocks One component per type.
 * @param {object} [props.args]
 * @param {unknown} [props.data]
 * @param {{width: number, height: number, platform?: string, reducedMotion?: boolean}} props.media
 * @param {(event: {name: string, arguments: object}) => void} [props.onEvent]
 * @param {(error: {kind: string, message: string}) => void} [props.onError]
 */
export function Craft({open, blocks, args, data, media, onEvent, onError}) {
  const [root, setRoot] = useState(null);
  const latest = useRef();
  latest.current = {onEvent, onError};
  const viewRef = useRef(null);

  useEffect(() => {
    const surface = open();
    const view = createReactView(surface, blocks, setRoot, {
      onEvent: event => latest.current.onEvent?.(event),
      onError: error => latest.current.onError?.(error),
    });
    viewRef.current = view;
    return () => {
      viewRef.current = null;
      setRoot(null);
      surface.dispose?.();
    };
    // The surface lives as long as the component.
  }, []);

  // Inputs are compared by content, so a new but equal object costs no render.
  const input = useMemo(() => JSON.stringify([args, data, media]), [args, data, media]);
  useEffect(() => {
    const view = viewRef.current;
    view.surface.setArguments(args ?? {});
    view.surface.setData(data);
    view.surface.setMedia(media);
    view.render();
  }, [input]);

  return root;
}
