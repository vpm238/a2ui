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
 * The Craft engine in Lynx, on top of the native module in android/ or ios/.
 *
 * Lynx's native modules answer through callbacks, so what web/src/engine.js returns is a promise
 * here. Answers come in the order of the calls. Errors go to the surface's next patch, so that
 * they reach `onError` like any other.
 */

/** Calls the native module. It answers with JSON: `{"ok": …}` or `{"failed": "why"}`. */
function call(module, method, ...values) {
  return new Promise((resolve, reject) => {
    module[method](...values, answer => {
      const {ok, failed} = JSON.parse(answer);
      if (failed === undefined) resolve(ok);
      else reject(new Error(failed));
    });
  });
}

/** The registered templates and building blocks. The native module owns the engine. */
export class CraftEngine {
  /** @param {object} [module] The native module, registered as `CraftModule`. */
  constructor(module = NativeModules.CraftModule) {
    if (!module) throw new Error('The app has not registered the native module CraftModule');
    this.module = module;
  }

  /** Declares what the app can draw: an object from each name to its metadata. */
  setBuildingBlocks(library, widgets) {
    return call(this.module, 'setBuildingBlocks', library, JSON.stringify(widgets));
  }

  /**
   * Lets the templates of a library use everything, also when the library is replaced. For templates
   * that your own team writes. A library that is neither trusted nor limited may use nothing, not
   * even building blocks.
   */
  trustLibrary(library) {
    return call(this.module, 'trustLibrary', library);
  }

  /**
   * Limits what the templates of a library may use, for templates that you don't trust. They may use
   * nothing that is not listed, except what another component passes them as an argument.
   *
   * @param {{data?: string[], events?: string[], imports?: string[]}} permissions The keys of `data`
   *     they may read, the events they may send, and the libraries they may import.
   */
  limitLibrary(library, permissions) {
    return call(this.module, 'limitLibrary', library, JSON.stringify(permissions));
  }

  /** Registers the source of a template library. Rejects if it is not valid. */
  addLibrary(library, source) {
    return call(this.module, 'addSource', library, source);
  }

  /** Opens a surface that shows a template. Libraries whose calls came before this are in it. */
  open(library, widget) {
    return new CraftSurface(this.module, library, widget);
  }
}

/** What templates read as `media.platform`. */
function currentPlatform() {
  const name = globalThis.SystemInfo?.platform ?? lynx.SystemInfo?.platform ?? '';
  return name.toLowerCase();
}

let nextSurface = 0;

/** One template on screen. docs/patch-format.md describes what `render` and `fire` resolve to. */
export class CraftSurface {
  constructor(module, library, widget) {
    this.module = module;
    // Chosen here, so that calls for the surface needn't wait for its number.
    this.id = nextSurface++;
    this.isOpen = true;
    this.errors = [];
    this.send('open', library, widget);
  }

  /** Frees the memory. Without it, the surface stays until the Lynx view is destroyed. */
  dispose() {
    this.send('dispose');
    this.isOpen = false;
  }

  setArguments(args) {
    this.send('setArguments', JSON.stringify(args));
  }

  setData(data) {
    this.send('setData', JSON.stringify(data ?? null));
  }

  setMedia({width, height, platform = currentPlatform(), reducedMotion = false}) {
    this.send('setMedia', width, height, platform, reducedMotion);
  }

  /** Takes the templates that the engine has now. */
  reload() {
    this.send('reload');
  }

  render() {
    return this.ask('render');
  }

  fire(handler, args) {
    return this.ask('fire', handler, JSON.stringify(args));
  }

  build(builder, key, item) {
    return this.ask('build', builder, JSON.stringify(key), JSON.stringify(item ?? null));
  }

  release(builder, key) {
    return this.ask('release', builder, JSON.stringify(key));
  }

  /** For calls that give nothing back. */
  send(method, ...values) {
    if (!this.isOpen) return;
    call(this.module, method, this.id, ...values).catch(error => this.fail(error));
  }

  /** For calls that give a patch. Once the surface is disposed, they never resolve. */
  async ask(method, ...values) {
    let result;
    try {
      result = await call(this.module, method, this.id, ...values);
    } catch (error) {
      this.fail(error);
      const nothing = {changes: [], removed: [], errors: []};
      result = method === 'fire' ? {patch: nothing, errors: [], events: []} : nothing;
    }
    if (!this.isOpen) return new Promise(() => {});
    if (this.errors.length > 0) {
      const {errors} = result.patch ?? result;
      errors.unshift(...this.errors.splice(0));
    }
    return result;
  }

  fail({message}) {
    this.errors.push({kind: 'invalidInput', message});
  }
}
