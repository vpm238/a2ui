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

// C ABI that SwiftUI (module map), Compose (JNI), Dart (FFI) and the web (wasm) would bind to.
#include "engine.hpp"

#if defined(__EMSCRIPTEN__)
#include <emscripten.h>
#define CRAFT_API extern "C" EMSCRIPTEN_KEEPALIVE
#else
#define CRAFT_API extern "C" __attribute__((visibility("default")))
#endif

using craft::Engine;

CRAFT_API Engine* craft_new(const uint8_t* t, size_t tn, const uint8_t* d, size_t dn) {
#if defined(__cpp_exceptions)
  try {
    return new Engine(t, tn, d, dn);
  } catch (...) {
    return nullptr;
  }
#else
  return new Engine(t, tn, d, dn);
#endif
}
CRAFT_API void craft_free(Engine* e) { delete e; }
CRAFT_API void craft_reset(Engine* e) { e->reset(); }
CRAFT_API size_t craft_render(Engine* e) { return e->render(); }
CRAFT_API const uint8_t* craft_commands(Engine* e) { return e->cmd.b.data(); }
CRAFT_API uint32_t craft_count(Engine* e) { return e->cmd.count; }
CRAFT_API uint32_t craft_hash(Engine* e) { return e->hash(); }
CRAFT_API void craft_set_likes(Engine* e, size_t i, double v) { e->setItem(i, "likes", v); }
CRAFT_API void craft_set_media(Engine* e, double w, double h, int type, double density, int dark) {
  static const char* const kTypes[] = {"phone", "tablet", "watch", "tv", "xr"};
  e->setMedia(w, h, kTypes[type], density, dark != 0);
}
