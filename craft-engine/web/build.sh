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

# Builds the engine for the web: dist/craft.wasm, and dist/craft_player.wasm, which only loads
# compiled templates and is smaller.
set -euo pipefail
cd "$(dirname "$0")/.."
target="${CARGO_TARGET_DIR:-$PWD/target}"
mkdir -p web/dist

build() { # output file, cargo options
  local output="web/dist/$1"
  shift
  # On the web, a small download matters more than the last bit of speed.
  CARGO_PROFILE_RELEASE_OPT_LEVEL="${OPT_LEVEL:-z}" \
    cargo build --quiet --release -p craft-ffi --target wasm32-unknown-unknown "$@"
  cp "$target/wasm32-unknown-unknown/release/craft.wasm" "$output"
  if command -v wasm-opt > /dev/null; then
    wasm-opt -Oz --enable-bulk-memory --enable-nontrapping-float-to-int --enable-sign-ext \
      --enable-mutable-globals "$output" -o "$output"
  fi
  echo "$output: $(wc -c < "$output") bytes, $(gzip -9c "$output" | wc -c) with gzip"
}

build craft_player.wasm --no-default-features
build craft.wasm
