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

// Runs a bundled test in Hermes, with the Craft module installed as React Native would install it.
// Usage: hermes_test bundle.hbc

#include <hermes/hermes.h>
#include <jsi/instrumentation.h>
#include <malloc.h>
#include <pthread.h>

#include <chrono>
#include <cstdio>
#include <fstream>
#include <iterator>
#include <string>
#include <thread>

#include "CraftModule.h"

namespace jsi = facebook::jsi;

namespace {

// iOS and Android give React Native's JavaScript thread about this much.
constexpr size_t kStackSize = 1024 * 1024;

template <typename Body>
void define(jsi::Runtime& runtime, const char* name, Body body) {
  auto function = [body](jsi::Runtime& runtime, const jsi::Value&, const jsi::Value* values,
                         size_t) -> jsi::Value { return body(runtime, values); };
  runtime.global().setProperty(runtime, name,
                               jsi::Function::createFromHostFunction(
                                   runtime, jsi::PropNameID::forAscii(runtime, name), 1, function));
}

// Whether the tests in the bundle passed.
bool runBundle(const char* path) {
  std::ifstream file(path, std::ios::binary);
  std::string code{std::istreambuf_iterator<char>(file), {}};

  auto runtime = facebook::hermes::makeHermesRuntime();
  runtime->global().setProperty(*runtime, "craftNative", craft::createCraft(*runtime));
  define(*runtime, "print", [](jsi::Runtime& runtime, const jsi::Value* values) {
    printf("%s\n", values[0].toString(runtime).utf8(runtime).c_str());
    return jsi::Value();
  });
  define(*runtime, "now", [](jsi::Runtime&, const jsi::Value*) {
    std::chrono::duration<double, std::milli> time =
        std::chrono::steady_clock::now().time_since_epoch();
    return jsi::Value(time.count());
  });
  // The bytes that are allocated outside the JavaScript heap. The engine's memory is a part.
  define(*runtime, "nativeBytes", [](jsi::Runtime& runtime, const jsi::Value*) {
    runtime.instrumentation().collectGarbage("test");
    // Hermes frees the native parts of dropped objects on a thread of its own. Let it finish.
    std::this_thread::sleep_for(std::chrono::milliseconds(500));
    struct mallinfo2 info = mallinfo2();
    return jsi::Value(static_cast<double>(info.uordblks + info.hblkhd));
  });

  runtime->evaluateJavaScript(std::make_shared<jsi::StringBuffer>(std::move(code)), path);
  auto passed = runtime->global().getProperty(*runtime, "passed");
  return passed.isBool() && passed.asBool();
}

void* start(void* path) {
  try {
    if (runBundle(static_cast<const char*>(path))) return nullptr;
  } catch (const jsi::JSError& error) {
    fprintf(stderr, "%s\n%s\n", error.getMessage().c_str(), error.getStack().c_str());
  } catch (const std::exception& error) {
    fprintf(stderr, "%s\n", error.what());
  }
  return path;
}

}  // namespace

int main(int count, char** arguments) {
  if (count != 2) return 2;
  pthread_attr_t attributes;
  pthread_attr_init(&attributes);
  pthread_attr_setstacksize(&attributes, kStackSize);
  pthread_t thread;
  void* failure = nullptr;
  if (pthread_create(&thread, &attributes, start, arguments[1]) != 0) return 2;
  pthread_join(thread, &failure);
  return failure ? 1 : 0;
}
