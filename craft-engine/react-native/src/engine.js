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
 * The Craft engine in React Native: the same objects as in web/src/engine.js, on top of the native
 * module in cpp/CraftModule.cpp.
 */

/** @param {object} native What `createCraft` in cpp/CraftModule.h returned. */
export const loadCraft = native => ({
  /** Makes an engine. `limits` can hold, for example, `{maxSteps: 50000}`. */
  createEngine: limits => new CraftEngine(native, limits),
  /** Compiles the source of a template library to bytes that load faster. */
  compile: source => new Uint8Array(native.compile(source)),
});

/** The registered templates, building blocks and functions. */
export class CraftEngine {
  constructor(native, limits) {
    this.native = native;
    this.handle = native.newEngine();
    this.functions = [];
    if (limits) native.setLimits(this.handle, JSON.stringify(limits));
  }

  /** Frees the memory now, and not when the garbage collector gets to it. */
  dispose() {
    this.native.disposeEngine(this.handle);
  }

  /** Declares what the app can draw: an object from each name to its metadata. */
  setBuildingBlocks(library, widgets) {
    this.native.setBuildingBlocks(this.handle, library, JSON.stringify(widgets));
  }

  /**
   * Lets the templates of a library use everything, also when the library is replaced. For templates
   * that your own team writes. A library that is neither trusted nor limited may use nothing, not
   * even building blocks.
   */
  trustLibrary(library) {
    this.native.trustLibrary(this.handle, library);
  }

  /**
   * Limits what the templates of a library may use, for templates that you don't trust. They may use
   * nothing that is not listed, except what another component passes them as an argument.
   *
   * @param {{data?: string[], events?: string[], imports?: string[]}} permissions The keys of `data`
   *     they may read, the events they may send, and the libraries they may import.
   */
  limitLibrary(library, permissions) {
    this.native.limitLibrary(this.handle, library, JSON.stringify(permissions));
  }

  /** Registers a template library: its source, or the bytes of a compiled one. */
  addLibrary(library, template) {
    if (typeof template === 'string') {
      this.native.addSource(this.handle, library, template);
    } else {
      // A copy, because the bytes may be part of a larger buffer.
      this.native.addCompiled(this.handle, library, template.slice().buffer);
    }
  }

  /**
   * Registers a function that templates call as `library::name`. It runs during `render`, so it
   * must be quick, and it can't use the surface that calls it.
   *
   * @param {Record<string, 'number' | 'string' | 'boolean' | 'list' | 'any'>} parameters
   * @param {(args: object) => unknown} body
   */
  setFunction(library, name, parameters, body) {
    const index = this.functions.push(body) - 1;
    this.native.setFunction(this.handle, library, name, JSON.stringify(parameters), index);
  }

  /** Opens a surface that shows a template. */
  open(library, widget) {
    return new CraftSurface(this, library, widget);
  }
}

/** One template on screen. docs/patch-format.md describes what `render` and `fire` return. */
export class CraftSurface {
  constructor(engine, library, widget) {
    this.native = engine.native;
    this.handle = this.native.open(engine.handle, library, widget);
    this.functions = engine.functions;
  }

  /** Runs a host function that a template called. */
  callHost = (index, args) => JSON.stringify(this.functions[index](args) ?? null);

  /** Frees the memory now, and not when the garbage collector gets to it. */
  dispose() {
    this.native.disposeSurface(this.handle);
  }

  setArguments(args) {
    this.native.setArguments(this.handle, JSON.stringify(args));
  }

  setData(data) {
    this.native.setData(this.handle, JSON.stringify(data ?? null));
  }

  /** Whether the surface must render again. `platform` can be React Native's `Platform.OS`. */
  setMedia({width, height, platform = '', reducedMotion = false}) {
    return this.native.setMedia(this.handle, width, height, platform, reducedMotion);
  }

  reload(engine) {
    this.native.reload(this.handle, engine.handle);
    this.functions = engine.functions;
  }

  render() {
    return this.native.render(this.handle, this.callHost);
  }

  fire(handler, args) {
    return this.native.fire(this.handle, this.callHost, handler, JSON.stringify(args));
  }

  build(builder, key, item) {
    const [keyText, itemText] = [JSON.stringify(key), JSON.stringify(item ?? null)];
    return this.native.build(this.handle, this.callHost, builder, keyText, itemText);
  }

  release(builder, key) {
    return this.native.release(this.handle, this.callHost, builder, JSON.stringify(key));
  }
}
