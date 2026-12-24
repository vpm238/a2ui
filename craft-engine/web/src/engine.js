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
 * The Craft engine in JavaScript: loads the WebAssembly module and wraps its C interface.
 *
 * Everything crosses as JSON. Nothing here knows about the DOM or React.
 */

/**
 * Loads the engine.
 *
 * @param {Response | Promise<Response> | BufferSource} source craft.wasm: `fetch(url)` or its bytes
 */
export async function loadCraft(source) {
  const functions = [];
  let module;
  const imports = {
    craft: {
      // A template called a host function.
      craft_call_host(index, pointer, length) {
        let ok = 1;
        let output;
        try {
          const result = functions[index](JSON.parse(module.readText(pointer, length)));
          output = JSON.stringify(result ?? null);
        } catch (error) {
          ok = 0;
          output = String(error?.message ?? error);
        }
        return module.withText(output, (at, size) => module.exports.craft_result_new(ok, at, size));
      },
    },
  };
  const awaited = await source;
  const {instance} =
    typeof Response !== 'undefined' && awaited instanceof Response
      ? await WebAssembly.instantiateStreaming(awaited, imports)
      : await WebAssembly.instantiate(awaited, imports);
  module = new Module(instance.exports);
  return {
    /** Makes an engine. `limits` can hold, for example, `{maxSteps: 50000}`. */
    createEngine: limits => new CraftEngine(module, functions, limits),
    /** Compiles the source of a template library to bytes that load faster. */
    compile: source => module.callBytes('craft_compile', source),
  };
}

const encoder = new TextEncoder();
const decoder = new TextDecoder();

/** Calls into the WebAssembly module, and the memory that text passes through. */
class Module {
  constructor(exports) {
    this.exports = exports;
    // Frees engines and surfaces that were dropped without `dispose`.
    this.dropped = new FinalizationRegistry(({free, pointer}) => exports[free](pointer));
  }

  readText(pointer, length) {
    return decoder.decode(new Uint8Array(this.exports.memory.buffer, pointer, length));
  }

  withText(value, body) {
    const bytes = typeof value === 'string' ? encoder.encode(value) : value;
    const pointer = this.exports.craft_alloc(bytes.length);
    new Uint8Array(this.exports.memory.buffer, pointer, bytes.length).set(bytes);
    try {
      return body(pointer, bytes.length);
    } finally {
      this.exports.craft_free(pointer, bytes.length);
    }
  }

  /** Passes strings and bytes as a pointer and a length, and numbers as they are. */
  callRaw(name, ...values) {
    const passed = [];
    const next = index => {
      if (index === values.length) return this.exports[name](...passed);
      const value = values[index];
      if (typeof value === 'number') {
        passed.push(value);
        return next(index + 1);
      }
      return this.withText(value, (pointer, length) => {
        passed.push(pointer, length);
        return next(index + 1);
      });
    };
    return next(0);
  }

  callBytes(name, ...values) {
    const result = this.callRaw(name, ...values);
    const [ok, data, length] = new Uint32Array(this.exports.memory.buffer, result, 3);
    const bytes = new Uint8Array(this.exports.memory.buffer, data, length).slice();
    this.exports.craft_result_free(result);
    if (!ok) throw new Error(decoder.decode(bytes));
    return bytes;
  }

  call(name, ...values) {
    return decoder.decode(this.callBytes(name, ...values));
  }
}

/** Something that lives in the module's memory. */
class Native {
  constructor(module, pointer, free) {
    this.module = module;
    this.pointer = pointer;
    this.free = free;
    module.dropped.register(this, {free, pointer}, this);
  }

  /** Frees the memory now, and not when JavaScript gets to it. */
  dispose() {
    if (this.pointer === 0) return;
    this.module.dropped.unregister(this);
    this.module.exports[this.free](this.pointer);
    this.pointer = 0;
  }

  call(name, ...values) {
    if (this.pointer === 0) throw new Error('It was disposed');
    return this.module.call(name, this.pointer, ...values);
  }
}

/** The registered templates, building blocks and functions. */
export class CraftEngine extends Native {
  constructor(module, functions, limits) {
    super(module, module.exports.craft_engine_new(), 'craft_engine_free');
    this.functions = functions;
    if (limits) this.call('craft_engine_set_limits', JSON.stringify(limits));
  }

  /** Declares what the app can draw: an object from each name to its metadata. */
  setBuildingBlocks(library, widgets) {
    this.call('craft_engine_set_building_blocks', library, JSON.stringify(widgets));
  }

  /**
   * Lets the templates of a library use everything, also when the library is replaced. For templates
   * that your own team writes. A library that is neither trusted nor limited may use nothing, not
   * even building blocks.
   */
  trustLibrary(library) {
    this.call('craft_engine_trust_library', library);
  }

  /**
   * Limits what the templates of a library may use, for templates that you don't trust. They may use
   * nothing that is not listed, except what another component passes them as an argument.
   *
   * @param {{data?: string[], events?: string[], imports?: string[]}} permissions The keys of `data`
   *     they may read, the events they may send, and the libraries they may import.
   */
  limitLibrary(library, permissions) {
    this.call('craft_engine_limit_library', library, JSON.stringify(permissions));
  }

  /** Registers a template library: its source, or the bytes of a compiled one. */
  addLibrary(library, template) {
    const kind = typeof template === 'string' ? 'source' : 'compiled';
    this.call(`craft_engine_add_${kind}`, library, template);
  }

  /**
   * Registers a function that templates call as `library::name`.
   *
   * @param {Record<string, 'number' | 'string' | 'boolean' | 'list' | 'any'>} parameters
   * @param {(args: object) => unknown} body
   */
  setFunction(library, name, parameters, body) {
    const index = this.functions.push(body) - 1;
    this.call('craft_engine_set_function', library, name, JSON.stringify(parameters), index);
  }

  /** Opens a surface that shows a template. */
  open(library, widget) {
    const pointer = this.module.callRaw('craft_surface_open', this.pointer, library, widget);
    return new CraftSurface(this.module, pointer);
  }
}

/** One template on screen. docs/patch-format.md describes what `render` and `fire` return. */
export class CraftSurface extends Native {
  constructor(module, pointer) {
    super(module, pointer, 'craft_surface_free');
  }

  setArguments(args) {
    this.call('craft_surface_set_arguments', JSON.stringify(args));
  }

  setData(data) {
    this.call('craft_surface_set_data', JSON.stringify(data ?? null));
  }

  /** Whether the surface must render again. */
  setMedia({width, height, platform = 'web', reducedMotion = false}) {
    const reduced = Number(reducedMotion);
    return this.call('craft_surface_set_media', width, height, platform, reduced) === 'true';
  }

  reload(engine) {
    this.call('craft_surface_reload', engine.pointer);
  }

  render() {
    return JSON.parse(this.call('craft_surface_render'));
  }

  fire(handler, args) {
    return JSON.parse(this.call('craft_surface_fire', handler, JSON.stringify(args)));
  }

  build(builder, key, item) {
    const [keyText, itemText] = [JSON.stringify(key), JSON.stringify(item ?? null)];
    return JSON.parse(this.call('craft_surface_build', builder, keyText, itemText));
  }

  release(builder, key) {
    return JSON.parse(this.call('craft_surface_release', builder, JSON.stringify(key)));
  }
}
