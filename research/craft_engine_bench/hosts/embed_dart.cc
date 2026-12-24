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

// A native (non-Dart, non-Flutter) host that embeds the Craft engine through the
// Dart SDK's runtime/engine API and calls it synchronously on its own thread.
// Usage: embed_dart <craft_aot_snapshot.so>
#include <dlfcn.h>

#include <algorithm>
#include <chrono>
#include <cstdio>
#include <cstdlib>
#include <fstream>
#include <string>
#include <vector>

#include "engine/include/dart_engine.h"

static double now() {
  using namespace std::chrono;
  return duration<double, std::micro>(steady_clock::now().time_since_epoch()).count();
}
static long rss_kb() {
  std::ifstream f("/proc/self/status");
  for (std::string l; std::getline(f, l);)
    if (l.rfind("VmRSS:", 0) == 0) return atol(l.c_str() + 6);
  return 0;
}
static Dart_Handle check(Dart_Handle h) {
  if (Dart_IsError(h)) {
    std::fprintf(stderr, "%s\n", Dart_GetError(h));
    exit(1);
  }
  return h;
}
static Dart_Handle call(const char* name, int argc = 0, Dart_Handle* argv = nullptr) {
  return check(Dart_Invoke(Dart_RootLibrary(), Dart_NewStringFromCString(name), argc, argv));
}
template <class F>
static double median(int n, F body) {
  std::vector<double> s;
  for (int i = 0; i < n; i++) {
    const double t = now();
    body();
    s.push_back(now() - t);
  }
  std::sort(s.begin(), s.end());
  return s[n / 2];
}

int main(int, char** argv) {
  const long rss0 = rss_kb();
  const double t0 = now();
  void* so = dlopen(argv[1], RTLD_NOW | RTLD_LOCAL);
  if (!so) return std::fprintf(stderr, "%s\n", dlerror()), 1;
  DartEngine_SnapshotData snap{};
  snap.script_uri = "craft";
  snap.kind = DartEngine_SnapshotKind_AOT;
  snap.snapshot_data = static_cast<const uint8_t*>(dlsym(so, "_kDartSnapshotData"));
  snap.snapshot_text = static_cast<const uint8_t*>(dlsym(so, "_kDartSnapshotText"));
  char* error = nullptr;
  if (!DartEngine_Init(&error)) return std::fprintf(stderr, "init: %s\n", error), 1;
  const double t1 = now();
  Dart_Isolate isolate = DartEngine_CreateIsolate(snap, &error);
  if (!isolate) return std::fprintf(stderr, "isolate: %s\n", error), 1;
  const double t2 = now();

  DartEngine_AcquireIsolate(isolate);
  Dart_EnterScope();
  call("prepare");
  const auto entry = [](int i) {
    Dart_Handle a[] = {Dart_NewInteger(i)};
    int64_t p;
    check(Dart_IntegerToInt64(call("entry", 1, a), &p));
    return p;
  };
  const auto ping = reinterpret_cast<int64_t (*)(int64_t)>(entry(0));
  const auto render = reinterpret_cast<int64_t (*)()>(entry(1));
  const auto update = reinterpret_cast<int64_t (*)()>(entry(2));
  const auto resize = reinterpret_cast<int64_t (*)()>(entry(3));
  const auto copy = reinterpret_cast<int64_t (*)(uint8_t*, int64_t)>(entry(4));

  Dart_Handle five[] = {Dart_NewInteger(5)};
  const double t3 = now();
  call("open", 1, five);
  const int64_t bytes = render();
  std::vector<uint8_t> patch(1 << 20);
  copy(patch.data(), patch.size());
  const double t4 = now();
  std::printf("embed: engine init %.2f ms, isolate %.2f ms, first screen (load, expand, patch, copy) %.2f ms, "
              "patch %lld bytes, RSS +%ld KB\n",
              (t1 - t0) / 1e3, (t2 - t1) / 1e3, (t4 - t3) / 1e3, (long long)bytes, rss_kb() - rss0);

  int64_t sink = 0;
  const int n = 5000000;
  double t = now();
  for (int i = 0; i < n; i++) sink += ping(i);
  std::printf("embed: native->Dart call %.1f ns\n", (now() - t) * 1e3 / n);
  t = now();
  for (int i = 0; i < 200000; i++) DartEngine_ReleaseIsolate(), DartEngine_AcquireIsolate(isolate);
  std::printf("embed: release+acquire isolate %.1f ns\n", (now() - t) * 1e3 / 200000);

  for (int count : {5, 50}) {
    Dart_Handle a[] = {Dart_NewInteger(count)};
    call("open", 1, a);
    render();
    const auto step = [&](int64_t (*f)()) {
      return [&, f] { f(), copy(patch.data(), patch.size()); };
    };
    median(300, step(update)), median(100, step(resize));
    const double u = median(1000, step(update)), r = median(300, step(resize));
    std::printf("dart-embedded,%d,update %.0f us,resize %.0f us\n", count, u, r);
  }
  std::fflush(stdout);
  _Exit(sink == 42);
}
