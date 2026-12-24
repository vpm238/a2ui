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

#include "CraftModule.h"

#include <cstdint>
#include <exception>
#include <memory>
#include <string>
#include <tuple>
#include <utility>

#include "craft.h"

namespace craft {
namespace {

namespace jsi = facebook::jsi;

const uint8_t* bytes(const std::string& text) {
  return reinterpret_cast<const uint8_t*>(text.data());
}

// An engine or surface that a JavaScript object owns. Hermes frees it on a thread of its own, some
// time after the object is dropped. craft.h allows that.
template <typename T, void (*Free)(T*)>
struct Owned : jsi::NativeState {
  explicit Owned(T* pointer) : pointer(pointer) {}
  ~Owned() override { dispose(); }
  Owned(const Owned&) = delete;
  Owned& operator=(const Owned&) = delete;

  void dispose() {
    if (pointer) Free(std::exchange(pointer, nullptr));
  }

  T* pointer;
  bool busy = false;  // The engine is using it, further up the stack.
};
using Engine = Owned<CraftEngine, craft_engine_free>;
using Surface = Owned<CraftSurface, craft_surface_free>;

// Roughly what a small card takes. The garbage collector sees only JavaScript's side of a surface,
// so without a hint it lets dropped surfaces pile up.
constexpr size_t kSurfaceSize = 16 * 1024;

// The arguments of a call from JavaScript.
struct Arguments {
  jsi::Runtime& runtime;
  const jsi::Value* values;
  size_t count;

  const jsi::Value& at(size_t index) const {
    if (index >= count) throw jsi::JSError(runtime, "An argument is missing");
    return values[index];
  }

  double number(size_t index) const { return at(index).asNumber(); }

  uint32_t id(size_t index) const {
    double value = number(index);
    if (!(value >= 0 && value <= UINT32_MAX)) throw jsi::JSError(runtime, "It is not an id");
    return static_cast<uint32_t>(value);
  }

  std::string text(size_t index) const { return at(index).asString(runtime).utf8(runtime); }

  // An engine or surface that may be disposed already.
  template <typename T>
  std::shared_ptr<T> owned(size_t index) const {
    jsi::Object object = at(index).asObject(runtime);
    if (!object.hasNativeState<T>(runtime)) throw jsi::JSError(runtime, "It is of another type");
    std::shared_ptr<T> owned = object.getNativeState<T>(runtime);
    if (owned->busy) {
      throw jsi::JSError(runtime, "A host function can't use the surface that calls it");
    }
    return owned;
  }

  template <typename T>
  std::shared_ptr<T> live(size_t index) const {
    std::shared_ptr<T> live = owned<T>(index);
    if (!live->pointer) throw jsi::JSError(runtime, "It was disposed");
    return live;
  }
};

template <typename T>
jsi::Object toJs(jsi::Runtime& runtime, std::shared_ptr<T> owned) {
  jsi::Object object(runtime);
  object.setNativeState(runtime, std::move(owned));
  return object;
}

// What a call to the engine gave, or a JavaScript exception.
using Result = std::unique_ptr<CraftResult, decltype(&craft_result_free)>;

Result checked(jsi::Runtime& runtime, CraftResult* raw) {
  Result result(raw, craft_result_free);
  if (!result->ok) {
    throw jsi::JSError(runtime,
                       std::string(reinterpret_cast<const char*>(result->data), result->length));
  }
  return result;
}

template <typename T>
auto spread(const T& value) {
  return std::make_tuple(value);
}
auto spread(const std::string& text) { return std::make_tuple(bytes(text), text.size()); }

// Calls the engine. A string becomes a pointer and a length.
template <typename Function, typename... Values>
Result call(jsi::Runtime& runtime, Function function, const Values&... values) {
  return checked(runtime, std::apply(function, std::tuple_cat(spread(values)...)));
}

// For calls that give nothing back.
template <typename Function, typename... Values>
jsi::Value send(const Arguments& in, Function function, const Values&... values) {
  call(in.runtime, function, values...);
  return jsi::Value();
}

jsi::Value parse(jsi::Runtime& runtime, const Result& json) {
  return jsi::Value::createFromJsonUtf8(runtime, json->data, json->length);
}

// The call into the engine that runs on this thread, for the host functions that it calls. No
// JavaScript function is kept between calls, so none can leak.
struct RunningCall {
  jsi::Runtime& runtime;
  const jsi::Function& callHost;
};
thread_local const RunningCall* running = nullptr;

// A template called a host function. No exception may cross the engine's Rust code.
CraftResult* callHost(uintptr_t index, const uint8_t* arguments, size_t length) noexcept {
  bool ok = false;
  std::string output;
  try {
    if (running) {
      jsi::Runtime& runtime = running->runtime;
      jsi::Value input = jsi::Value::createFromJsonUtf8(runtime, arguments, length);
      jsi::Value json = running->callHost.call(runtime, static_cast<double>(index), input);
      output = json.asString(runtime).utf8(runtime);
      ok = true;
    } else {
      output = "It can only be called during a render or an event";
    }
  } catch (const jsi::JSError& error) {
    output = error.getMessage();
  } catch (const std::exception& error) {
    output = error.what();
  } catch (...) {
    output = "It threw an unknown exception";
  }
  return craft_result_new(ok, bytes(output), output.size());
}

// Calls the engine for something that can run templates, and gives the JSON it returns as a value.
// The first arguments from JavaScript are the surface, and the function that runs host functions.
template <typename Function, typename... Values>
jsi::Value run(const Arguments& in, Function function, const Values&... values) {
  std::shared_ptr<Surface> surface = in.live<Surface>(0);
  jsi::Function host = in.at(1).asObject(in.runtime).asFunction(in.runtime);
  RunningCall current{in.runtime, host};
  const RunningCall* outer = std::exchange(running, &current);
  surface->busy = true;
  CraftResult* result =
      std::apply(function, std::tuple_cat(spread(surface->pointer), spread(values)...));
  surface->busy = false;
  running = outer;
  return parse(in.runtime, checked(in.runtime, result));
}

struct CompiledTemplate : jsi::MutableBuffer {
  explicit CompiledTemplate(Result result) : result(std::move(result)) {}
  size_t size() const override { return result->length; }
  uint8_t* data() override { return result->data; }
  Result result;
};

struct Method {
  const char* name;
  unsigned parameters;
  jsi::Value (*body)(const Arguments&);
};

const Method kMethods[] = {
    {"compile", 1,
     [](const Arguments& in) -> jsi::Value {
       auto blob = std::make_shared<CompiledTemplate>(call(in.runtime, craft_compile, in.text(0)));
       return jsi::ArrayBuffer(in.runtime, std::move(blob));
     }},
    {"newEngine", 0,
     [](const Arguments& in) {
       return jsi::Value(toJs(in.runtime, std::make_shared<Engine>(craft_engine_new())));
     }},
    {"disposeEngine", 1,
     [](const Arguments& in) {
       in.owned<Engine>(0)->dispose();
       return jsi::Value();
     }},
    {"setLimits", 2,
     [](const Arguments& in) {
       return send(in, craft_engine_set_limits, in.live<Engine>(0)->pointer, in.text(1));
     }},
    {"setBuildingBlocks", 3,
     [](const Arguments& in) {
       return send(in, craft_engine_set_building_blocks, in.live<Engine>(0)->pointer, in.text(1),
                   in.text(2));
     }},
    {"trustLibrary", 2,
     [](const Arguments& in) {
       return send(in, craft_engine_trust_library, in.live<Engine>(0)->pointer, in.text(1));
     }},
    {"limitLibrary", 3,
     [](const Arguments& in) {
       return send(in, craft_engine_limit_library, in.live<Engine>(0)->pointer, in.text(1),
                   in.text(2));
     }},
    {"addSource", 3,
     [](const Arguments& in) {
       return send(in, craft_engine_add_source, in.live<Engine>(0)->pointer, in.text(1),
                   in.text(2));
     }},
    {"addCompiled", 3,
     [](const Arguments& in) {
       jsi::ArrayBuffer blob = in.at(2).asObject(in.runtime).getArrayBuffer(in.runtime);
       const uint8_t* data = blob.data(in.runtime);
       return send(in, craft_engine_add_compiled, in.live<Engine>(0)->pointer, in.text(1), data,
                   blob.size(in.runtime));
     }},
    {"setFunction", 5,
     [](const Arguments& in) {
       return send(in, craft_engine_set_function, in.live<Engine>(0)->pointer, in.text(1),
                   in.text(2), in.text(3), callHost, uintptr_t{in.id(4)});
     }},
    {"open", 3,
     [](const Arguments& in) {
       std::string library = in.text(1), widget = in.text(2);
       auto surface = std::make_shared<Surface>(craft_surface_open(in.live<Engine>(0)->pointer,
                                                                   bytes(library), library.size(),
                                                                   bytes(widget), widget.size()));
       jsi::Object object = toJs(in.runtime, std::move(surface));
       object.setExternalMemoryPressure(in.runtime, kSurfaceSize);
       return jsi::Value(std::move(object));
     }},
    {"disposeSurface", 1,
     [](const Arguments& in) {
       in.owned<Surface>(0)->dispose();
       return jsi::Value();
     }},
    {"setArguments", 2,
     [](const Arguments& in) {
       return send(in, craft_surface_set_arguments, in.live<Surface>(0)->pointer, in.text(1));
     }},
    {"setData", 2,
     [](const Arguments& in) {
       return send(in, craft_surface_set_data, in.live<Surface>(0)->pointer, in.text(1));
     }},
    {"setMedia", 5,
     [](const Arguments& in) {
       return parse(in.runtime,
                    call(in.runtime, craft_surface_set_media, in.live<Surface>(0)->pointer,
                         in.number(1), in.number(2), in.text(3), uint32_t{in.at(4).asBool()}));
     }},
    {"reload", 2,
     [](const Arguments& in) {
       return send(in, craft_surface_reload, in.live<Surface>(0)->pointer,
                   in.live<Engine>(1)->pointer);
     }},
    {"render", 2, [](const Arguments& in) { return run(in, craft_surface_render); }},
    {"fire", 4,
     [](const Arguments& in) { return run(in, craft_surface_fire, in.id(2), in.text(3)); }},
    {"build", 5,
     [](const Arguments& in) {
       return run(in, craft_surface_build, in.id(2), in.text(3), in.text(4));
     }},
    {"release", 4,
     [](const Arguments& in) { return run(in, craft_surface_release, in.id(2), in.text(3)); }},
};

}  // namespace

jsi::Object createCraft(jsi::Runtime& runtime) {
  jsi::Object module(runtime);
  for (const Method& method : kMethods) {
    auto name = jsi::PropNameID::forAscii(runtime, method.name);
    auto body = [&method](jsi::Runtime& runtime, const jsi::Value&, const jsi::Value* values,
                          size_t count) { return method.body({runtime, values, count}); };
    module.setProperty(
        runtime, name,
        jsi::Function::createFromHostFunction(runtime, name, method.parameters, body));
  }
  return module;
}

}  // namespace craft
