/*
 * Copyright 2024 Google LLC
 *
 * Licensed under the Apache License, Version 2.0 (the "License");
 * you may not use this file except in compliance with the License.
 * You may obtain a copy of the License at
 *
 *     https://www.apache.org/licenses/LICENSE-2.0
 *
 * Unless required by applicable law or agreed to in writing, software
 * distributed under the License is distributed on an "AS IS" BASIS,
 * WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
 * See the License for the specific language governing permissions and
 * limitations under the License.
 */

// The Craft engine's C interface.
//
// Text goes in as UTF-8 with its length; it needs no terminating zero. JSON comes out in a
// CraftResult, which the caller frees with craft_result_free. An engine or surface may move between
// threads, but only one thread may use it at a time.
//
// A host function runs inside the call that needs it. It must not use the surface of that call: it
// gets an error if it tries, and must not free that surface.
//
// The JSON of patches and reactions is described in docs/patch-format.md.

#ifndef CRAFT_H
#define CRAFT_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef struct CraftEngine CraftEngine;
typedef struct CraftSurface CraftSurface;

typedef struct {
  uint32_t ok;  // 1, or 0 if data is an error message
  uint8_t* data;
  size_t length;
} CraftResult;

// Computes a host function. `arguments` is a JSON object. Returns craft_result_new(1, json, length),
// or craft_result_new(0, message, length) if it fails. An engine and the surfaces opened from it can
// call it until all of them are freed, so keep what `context` refers to until then.
typedef CraftResult* (*CraftHostFunction)(uintptr_t context, const uint8_t* arguments,
                                          size_t length);

// Memory. craft_alloc gives a buffer for input to callers that have none, such as JavaScript.
uint8_t* craft_alloc(size_t length);
void craft_free(uint8_t* data, size_t length);
CraftResult* craft_result_new(uint32_t ok, const uint8_t* data, size_t length);
void craft_result_free(CraftResult* result);

// The engine: registered building blocks, templates and functions.
CraftEngine* craft_engine_new(void);
void craft_engine_free(CraftEngine* engine);
// Starts the engine over, with limits such as {"maxSteps": 50000}.
CraftResult* craft_engine_set_limits(CraftEngine* engine, const uint8_t* limits, size_t length);
// `widgets`: a JSON object from each building block to its metadata.
CraftResult* craft_engine_set_building_blocks(CraftEngine* engine, const uint8_t* library,
                                              size_t library_length, const uint8_t* widgets,
                                              size_t widgets_length);
// A library may use nothing until it is trusted or limited, not even building blocks.
// Trust is for templates that the app's own team writes. They may use everything.
CraftResult* craft_engine_trust_library(CraftEngine* engine, const uint8_t* library,
                                        size_t library_length);
// Limits what a library's templates may use, such as
// {"data": ["flight"], "events": ["changeFlight"], "imports": ["core"]}.
CraftResult* craft_engine_limit_library(CraftEngine* engine, const uint8_t* library,
                                        size_t library_length, const uint8_t* permissions,
                                        size_t permissions_length);
CraftResult* craft_engine_add_source(CraftEngine* engine, const uint8_t* library,
                                     size_t library_length, const uint8_t* source,
                                     size_t source_length);
CraftResult* craft_engine_add_compiled(CraftEngine* engine, const uint8_t* library,
                                       size_t library_length, const uint8_t* blob,
                                       size_t blob_length);
// `parameters`: a JSON object from each parameter to number, string, boolean, list or any.
CraftResult* craft_engine_set_function(CraftEngine* engine, const uint8_t* library,
                                       size_t library_length, const uint8_t* name,
                                       size_t name_length, const uint8_t* parameters,
                                       size_t parameters_length, CraftHostFunction function,
                                       uintptr_t context);
// Gives the compiled bytes of a template library.
CraftResult* craft_compile(const uint8_t* source, size_t length);

// A surface: one template on screen. It keeps what the engine had when it was opened.
CraftSurface* craft_surface_open(const CraftEngine* engine, const uint8_t* library,
                                 size_t library_length, const uint8_t* widget,
                                 size_t widget_length);
void craft_surface_free(CraftSurface* surface);
CraftResult* craft_surface_set_arguments(CraftSurface* surface, const uint8_t* arguments,
                                         size_t length);
CraftResult* craft_surface_set_data(CraftSurface* surface, const uint8_t* data, size_t length);
// Gives `true` if the surface must render again. `platform` may be empty.
CraftResult* craft_surface_set_media(CraftSurface* surface, double width, double height,
                                     const uint8_t* platform, size_t platform_length,
                                     uint32_t reduced_motion);
// Uses what the engine has now.
CraftResult* craft_surface_reload(CraftSurface* surface, const CraftEngine* engine);
// Gives a patch.
CraftResult* craft_surface_render(CraftSurface* surface);
// Gives a reaction.
CraftResult* craft_surface_fire(CraftSurface* surface, uint32_t handler, const uint8_t* arguments,
                                size_t length);
// Give patches. `key`: a JSON string or integer.
CraftResult* craft_surface_build(CraftSurface* surface, uint32_t builder, const uint8_t* key,
                                 size_t key_length, const uint8_t* item, size_t item_length);
CraftResult* craft_surface_release(CraftSurface* surface, uint32_t builder, const uint8_t* key,
                                   size_t key_length);

#ifdef __cplusplus
}
#endif

#endif  // CRAFT_H
