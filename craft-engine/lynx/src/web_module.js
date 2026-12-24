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
 * The native module for Lynx's web runtime: the same methods as android/ and ios/, on top of
 * WebAssembly. Lynx loads it in its background worker. `initData` holds the bytes of craft.wasm.
 */

import {loadCraft} from '../../web/src/engine.js';

export default function createCraftModule(_modules, _call, {initData}) {
  const ready = loadCraft(initData).then(craft => craft.createEngine());
  const surfaces = new Map();
  let last = ready;
  const answer = (callback, body) => {
    // In the order of the calls, like a native module.
    last = last
      .catch(() => {})
      .then(async () => {
        let reply;
        try {
          reply = {ok: body(await ready) ?? null};
        } catch (error) {
          reply = {failed: error.message};
        }
        callback(JSON.stringify(reply));
      });
  };
  const surface = id => {
    if (!surfaces.has(id)) throw new Error(`Surface ${id} is not open`);
    return surfaces.get(id);
  };
  return {
    setBuildingBlocks: (library, widgets, callback) =>
      answer(callback, engine => engine.setBuildingBlocks(library, JSON.parse(widgets))),
    trustLibrary: (library, callback) => answer(callback, engine => engine.trustLibrary(library)),
    limitLibrary: (library, permissions, callback) =>
      answer(callback, engine => engine.limitLibrary(library, JSON.parse(permissions))),
    addSource: (library, source, callback) =>
      answer(callback, engine => engine.addLibrary(library, source)),
    open: (id, library, widget, callback) =>
      answer(callback, engine => void surfaces.set(id, engine.open(library, widget))),
    dispose: (id, callback) =>
      answer(callback, () => {
        surface(id).dispose();
        surfaces.delete(id);
      }),
    reload: (id, callback) => answer(callback, engine => surface(id).reload(engine)),
    setArguments: (id, args, callback) =>
      answer(callback, () => surface(id).setArguments(JSON.parse(args))),
    setData: (id, data, callback) => answer(callback, () => surface(id).setData(JSON.parse(data))),
    setMedia: (id, width, height, platform, reducedMotion, callback) =>
      answer(callback, () => surface(id).setMedia({width, height, platform, reducedMotion})),
    render: (id, callback) => answer(callback, () => surface(id).render()),
    fire: (id, handler, args, callback) =>
      answer(callback, () => surface(id).fire(handler, JSON.parse(args))),
    build: (id, builder, key, item, callback) =>
      answer(callback, () => surface(id).build(builder, JSON.parse(key), JSON.parse(item))),
    release: (id, builder, key, callback) =>
      answer(callback, () => surface(id).release(builder, JSON.parse(key))),
  };
}
