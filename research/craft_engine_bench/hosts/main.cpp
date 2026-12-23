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

#include <algorithm>
#include <chrono>
#include <cstdio>
#include <fstream>
#include <iterator>

#include "../engines/cpp/engine.hpp"

static double now() {
  using namespace std::chrono;
  return duration<double, std::milli>(steady_clock::now().time_since_epoch()).count();
}

template <class F>
static double measure(double ms, F body) {
  for (const double end = now() + ms / 2; now() < end;) body();
  std::vector<double> samples;
  for (const double end = now() + ms; now() < end;) {
    const double t = now();
    body();
    samples.push_back((now() - t) * 1000);
  }
  std::sort(samples.begin(), samples.end());
  return samples[samples.size() / 2];
}

static std::vector<uint8_t> load(const std::string& path) {
  std::ifstream f(path, std::ios::binary);
  return {std::istreambuf_iterator<char>(f), {}};
}

int main(int argc, char** argv) {
  const std::string dir = argv[1];
  const char* label = argc > 2 ? argv[2] : "cpp";
  const double ms = 600;
  const auto t = load(dir + "/template.bin");
  for (const char* size : {"small", "large"}) {
    const auto d = load(dir + "/data_" + size + ".bin");
    const double t0 = now();
    craft::Engine e(t.data(), t.size(), d.data(), d.size());
    e.render();
    const double first = (now() - t0) * 1000;
    uint32_t h[3] = {e.hash()}, c[3] = {e.cmd.count};
    e.setItem(3, "likes", int64_t(999));
    e.render();
    h[1] = e.hash(), c[1] = e.cmd.count;
    e.setMedia(840, 1200, "tablet", 2, true);
    e.render();
    h[2] = e.hash(), c[2] = e.cmd.count;
    const double decode = measure(ms, [&] { craft::Engine x(t.data(), t.size(), d.data(), d.size()); });
    e.setMedia(390, 844, "phone", 3, false);
    const double mount = measure(ms, [&] { e.reset(), e.render(); });
    int64_t k = 0;
    const double update = measure(ms, [&] { e.setItem(3, "likes", k++), e.render(); });
    bool wide = false;
    const double resize = measure(ms, [&] {
      wide = !wide;
      if (wide) e.setMedia(840, 1200, "tablet", 2, true);
      else e.setMedia(390, 844, "phone", 3, false);
      e.render();
    });
    std::printf("%s,%s,%.1f,%.1f,%.1f,%.1f,%.1f,%u/%u/%u,%x/%x/%x\n", label, size, first, decode, mount, update, resize,
                c[0], c[1], c[2], h[0], h[1], h[2]);
  }
}
