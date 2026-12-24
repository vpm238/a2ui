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
 * Applies the engine's patches to native views, whatever a "view" is.
 *
 * This is the part that every JavaScript platform shares. What differs is the `host`, which makes
 * and changes the views: see dom.js and react.js. The surface may be any object with the methods of
 * `CraftSurface`, so a native module can stand in for WebAssembly. Its `render`, `fire`, `build` and
 * `release` may also return promises, which Lynx needs: lynx/src/engine.js.
 *
 * @typedef {object} Host
 * @property {(type: string, props: object) => unknown} create Makes a view.
 * @property {(view: unknown, props: object) => void} update Shows new props on a view.
 * @property {(view: unknown) => void} showRoot Puts a view at the top of the surface.
 */
export class CraftView {
  /**
   * @param {import('./engine.js').CraftSurface} surface
   * @param {Host} host
   * @param {object} [options]
   * @param {(event: {name: string, arguments: object}) => void} [options.onEvent]
   * @param {(error: {kind: string, message: string}) => void} [options.onError]
   */
  constructor(surface, host, {onEvent, onError} = {}) {
    this.surface = surface;
    this.host = host;
    this.onEvent = onEvent ?? (() => {});
    this.onError = onError ?? (error => console.warn(`Craft: ${error.message}`));
    this.nodes = new Map();
    this.builders = new Map();
    /** The value in the patch behind each resolved object, to hand items back to the engine. */
    this.received = new WeakMap();
  }

  /** Brings the screen up to date after a change of the surface's inputs. */
  render() {
    whenReady(this.surface.render(), patch => this.apply(patch));
  }

  fire(handler, args = {}) {
    whenReady(this.surface.fire(handler, args), reaction => {
      reaction.errors.forEach(this.onError);
      this.apply(reaction.patch);
      for (const event of reaction.events) {
        this.onEvent({name: event.event ?? event.handler, arguments: event.arguments});
      }
    });
  }

  apply(patch) {
    for (const change of patch.changes) {
      switch (change.op) {
        case 'create': {
          const props = this.resolveAll(change.props);
          this.nodes.set(change.id, {props, view: this.host.create(change.type, props)});
          break;
        }
        case 'update': {
          const node = this.nodes.get(change.id);
          node.props = {...node.props, ...this.resolveAll(change.set)};
          for (const name of change.unset) delete node.props[name];
          this.host.update(node.view, node.props);
          break;
        }
        case 'root':
          this.host.showRoot(this.nodes.get(change.id).view);
          break;
        case 'item':
          this.builders.get(change.builder)?.show(change.key, this.nodes.get(change.id).view);
          break;
      }
    }
    for (const id of patch.removed) {
      this.nodes.delete(id);
      this.builders.delete(id);
    }
    patch.errors.forEach(this.onError);
  }

  resolveAll(object) {
    const entries = Object.entries(object).map(([key, value]) => [
      key.startsWith('$$') ? key.slice(1) : key,
      this.resolve(value),
    ]);
    const resolved = Object.fromEntries(entries);
    this.received.set(resolved, object);
    return resolved;
  }

  /** Replaces references in a prop's value with views, functions and builders. */
  resolve(value) {
    if (Array.isArray(value)) {
      const resolved = value.map(item => this.resolve(item));
      this.received.set(resolved, value);
      return resolved;
    }
    if (value === null || typeof value !== 'object') return value;
    if ('$node' in value) return this.nodes.get(value.$node).view;
    if ('$handler' in value) return args => this.fire(value.$handler, args);
    if ('$builder' in value) return new ItemBuilder(this, value.$builder);
    return this.resolveAll(value);
  }
}

/** Calls `use` with a result: at once, or later if it is a promise. */
function whenReady(result, use) {
  // Not instanceof: on Android, Lynx replaces the global Promise, and async functions don't use it.
  if (typeof result?.then === 'function') result.then(use);
  else use(result);
}

/** Makes the views of a lazy list, one item at a time. */
class ItemBuilder {
  constructor(view, id) {
    this.view = view;
    this.id = id;
    this.views = new Map();
    this.building = false;
    /** Called when an item gets a view that `build` didn't return. */
    this.onChange = () => {};
    view.builders.set(id, this);
  }

  /**
   * The view for `item`, one of those in the block's props. `key` is its id or index. If the surface
   * answers with promises, a new item has no view yet, and `onChange` tells when it has.
   */
  build(key, item) {
    const received = this.view.received.get(item) ?? item;
    this.building = true;
    whenReady(this.view.surface.build(this.id, key, received), patch => this.view.apply(patch));
    this.building = false;
    return this.views.get(key);
  }

  /** Lets go of an item that is out of view. Its local state is kept. */
  release(key) {
    this.views.delete(key);
    whenReady(this.view.surface.release(this.id, key), patch => this.view.apply(patch));
  }

  show(key, view) {
    const isNew = !this.views.has(key);
    this.views.set(key, view);
    if (!isNew || !this.building) this.onChange(key, view);
  }
}
