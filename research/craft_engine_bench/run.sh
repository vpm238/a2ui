#!/bin/bash
# Copyright 2024 Google LLC
#
# Licensed under the Apache License, Version 2.0 (the "License");
# you may not use this file except in compliance with the License.
# You may obtain a copy of the License at
#
#     https://www.apache.org/licenses/LICENSE-2.0
#
# Unless required by applicable law or agreed to in writing, software
# distributed under the License is distributed on an "AS IS" BASIS,
# WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
# See the License for the specific language governing permissions and
# limitations under the License.

# Builds and times every candidate whose toolchain is given. See README.md.
#   run.sh build   compile into $OUT
#   run.sh time    run each benchmark $REPS times, one at a time, into results/
set -euo pipefail
cd "$(dirname "$0")"
: "${OUT:=/tmp/craft_bench}" "${REPS:=3}"
# Toolchains: DART (dart binary), CRAFT (a checkout of a2ui-project/labs/craft
# after `dart pub get` in packages/a2ui_craft), CXX, SWIFTC, KONANC,
# KOTLIN_CP (compiler jars), KOTLIN_STDLIB, QUICKJS (built source tree), ESBUILD,
# EMXX (em++), DART_SDK_SRC (SDK source built with runtime/engine:dart_engine_aot_shared).
have() { [[ -n "${!1:-}" ]]; }
mkdir -p "$OUT"

build() {
  node fixtures/build_fixture.mjs
  clang++ -std=c++20 -O2 hosts/main.cpp -o "$OUT/bench_cpp"
  (cd engines/rust && CARGO_TARGET_DIR="$OUT/rust" cargo build --release)
  if have ESBUILD; then
    "$ESBUILD" hosts/embedded.mjs --bundle --minify --format=iife --target=es2020 --outfile="$OUT/mini.js"
  fi
  if have QUICKJS; then
    clang -O2 -I"$QUICKJS" hosts/quickjs.c "$QUICKJS/libquickjs.a" -lm -lpthread -ldl -o "$OUT/quickjs_host"
  fi
  if have SWIFTC; then "$SWIFTC" -O -wmo engines/swift/Engine.swift hosts/main.swift -o "$OUT/bench_swift"; fi
  if have KOTLIN_CP; then
    java -cp "$KOTLIN_CP" org.jetbrains.kotlin.cli.jvm.K2JVMCompiler -no-stdlib -no-reflect -cp "$KOTLIN_STDLIB" \
      engines/kotlin/Engine.kt hosts/MainJvm.kt -d "$OUT/kt.jar"
  fi
  if have KONANC; then "$KONANC" -opt engines/kotlin/Engine.kt hosts/MainNative.kt -o "$OUT/bench_kn"; fi
  if have EMXX; then
    "$EMXX" -std=c++20 -O2 -flto -fno-exceptions -fno-rtti -sSTANDALONE_WASM --no-entry -sALLOW_MEMORY_GROWTH \
      -sMALLOC=emmalloc -sEXPORTED_FUNCTIONS=_malloc,_free engines/cpp/craft_c_api.cpp -o "$OUT/cpp.wasm"
  fi
  if have DART; then
    "$DART" compile exe hosts/main.dart -o "$OUT/bench_dart"
    "$DART" compile js -O2 --no-source-maps hosts/main_web.dart -o "$OUT/mini_dart.js"
    "$DART" compile wasm -O2 hosts/main_web.dart -o "$OUT/mini_dart.wasm"
    if have CRAFT; then
      local p=--packages=$CRAFT/packages/a2ui_craft/.dart_tool/package_config.json
      craft_real/build_templates.sh "$CRAFT"
      "$DART" compile exe "$p" craft_real/main_vm.dart -o "$OUT/craft_aot"
      "$DART" compile js "$p" -O2 --no-source-maps craft_real/main_web.dart -o "$OUT/craft.js"
      "$DART" compile wasm "$p" -O2 craft_real/main_web.dart -o "$OUT/craft_w.wasm"
      "$DART" compile aot-snapshot "$p" craft_real/embed_main.dart -o "$OUT/craft_embed.so"
    fi
  fi
  if have DART_SDK_SRC; then
    local lib=$DART_SDK_SRC/out/ProductX64
    clang++ -std=c++20 -O2 -I"$DART_SDK_SRC/runtime" hosts/embed_dart.cc -L"$lib" -ldart_engine_aot_shared \
      -Wl,-rpath,"$lib" -Wl,--allow-shlib-undefined -o "$OUT/embed_dart"
  fi
}

run_time() {
  mkdir -p results
  : >results/mini_engine.csv
  : >results/craft_engine.csv
  : >results/embedding.txt
  local rust=$OUT/rust/release/bench_rust
  for _ in $(seq "$REPS"); do
    {
      "$OUT/bench_cpp" fixtures
      "$rust" fixtures
      [[ -x $OUT/bench_dart ]] && "$OUT/bench_dart" fixtures
      [[ -x $OUT/bench_swift ]] && "$OUT/bench_swift" fixtures
      [[ -f $OUT/kt.jar ]] && java -cp "$OUT/kt.jar:$KOTLIN_STDLIB" MainJvmKt fixtures
      [[ -x $OUT/bench_kn.kexe ]] && "$OUT/bench_kn.kexe" fixtures
      [[ -x $OUT/quickjs_host ]] && "$OUT/quickjs_host" js-quickjs "$OUT/mini.js" fixtures
      node hosts/node.mjs js-v8
      node --jitless hosts/node.mjs js-v8-jitless
      [[ -f $OUT/cpp.wasm ]] && node hosts/wasm_cpp.mjs "$OUT/cpp.wasm" fixtures cpp-wasm
      [[ -f $OUT/rust.wasm ]] && node hosts/wasm_cpp.mjs "$OUT/rust.wasm" fixtures rust-wasm
      [[ -f $OUT/mini_dart.mjs ]] && node craft_real/run_js.mjs dart2wasm "$OUT/mini_dart.mjs"
      [[ -f $OUT/mini_dart.js ]] && node craft_real/run_js.mjs dart2js "$OUT/mini_dart.js"
    } 2>/dev/null | grep -v '^#' >>results/mini_engine.csv || true
    {
      [[ -x $OUT/craft_aot ]] && "$OUT/craft_aot" dart-aot
      [[ -f $OUT/craft_w.mjs ]] && node craft_real/run_js.mjs dart2wasm-v8 "$OUT/craft_w.mjs"
      [[ -f $OUT/craft.js ]] && node craft_real/run_js.mjs dart2js-v8 "$OUT/craft.js"
      [[ -f $OUT/craft.js ]] && "$OUT/quickjs_host" dart2js-quickjs "$OUT/craft.js"
    } 2>/dev/null >>results/craft_engine.csv || true
    [[ -x $OUT/embed_dart ]] && "$OUT/embed_dart" "$OUT/craft_embed.so" >>results/embedding.txt
  done
  node summarize.mjs
}

case "${1:-}" in
  build) build ;;
  time) run_time ;;
  *) echo "usage: run.sh build|time" >&2; exit 2 ;;
esac
