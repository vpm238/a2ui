#!/usr/bin/env bash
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

# Builds Hermes, and runs test/engine_test.js in it. Usage: ./test.sh
# Everything is built in $BUILD, or build/ here. The first run takes long, because of Hermes.
set -euo pipefail
cd "$(dirname "$0")"

# The version that React Native 0.89.1 uses: sdks/hermes-engine/version.properties in its package.
hermes_version=260318099.0.9
build="${BUILD:-$PWD/build}"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$build/target}"
jobs="${JOBS:-2}"
mkdir -p "$build/hermes" "$build/js"

if [[ ! -e $build/hermes/CMakeLists.txt ]]; then
  curl -fsSL "https://codeload.github.com/facebook/hermes/tar.gz/refs/tags/hermes-v$hermes_version" |
    tar xz -C "$build/hermes" --strip-components=1
fi
if [[ ! -e $build/hermes-build/build.ninja ]]; then
  cmake -S "$build/hermes" -B "$build/hermes-build" -G Ninja -DCMAKE_BUILD_TYPE=Release \
    -DHERMES_ENABLE_TEST_SUITE=OFF -DHERMES_UNICODE_LITE=ON
fi
ninja -j "$jobs" -C "$build/hermes-build" hermesvm hermesc > /dev/null

cargo build --quiet --release --jobs "$jobs" --manifest-path ../Cargo.toml -p craft-ffi
c++ -std=c++20 -O2 -Wall -Wextra cpp/CraftModule.cpp test/hermes_test.cpp -o "$build/hermes_test" \
  -Icpp -I../crates/craft-ffi/include \
  -isystem "$build/hermes/API" -isystem "$build/hermes/API/jsi" -isystem "$build/hermes/public" \
  "$CARGO_TARGET_DIR/release/libcraft.a" \
  -L"$build/hermes-build/lib" -lhermesvm -Wl,-rpath,"$build/hermes-build/lib" -lpthread -ldl

npm install --prefix "$build/js" --no-audit --no-fund --silent \
  esbuild@0.25 react@19 react-test-renderer@19
NODE_PATH="$build/js/node_modules" "$build/js/node_modules/.bin/esbuild" test/engine_test.js \
  --bundle --format=iife --target=es2020 --log-level=warning --loader:.craft=text \
  --alias:react="$build/js/node_modules/react" \
  --define:process.env.NODE_ENV="'${NODE_ENV:-development}'" --outfile="$build/bundle.js"
# React Native's Babel preset rewrites let and const; here Hermes handles them itself.
"$build/hermes-build/bin/hermesc" -w -O -Xes6-block-scoping -emit-binary \
  -out "$build/bundle.hbc" "$build/bundle.js"
"$build/hermes_test" "$build/bundle.hbc"
