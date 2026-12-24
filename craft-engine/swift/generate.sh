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

# Builds the engine for this computer and generates its Swift bindings, all into build/. On Linux
# that is all the package needs. On a Mac, run build_xcframework.sh, which runs this first.
set -euo pipefail

swift_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
build="$swift_dir/build"
cd "$swift_dir/.."
target_dir="${CARGO_TARGET_DIR:-$PWD/target}"

# A static library alone: Swift links it into the app or the test.
cargo rustc --release -p craft-uniffi --lib --crate-type staticlib
mkdir -p "$build/lib" "$build/CraftEngine" "$build/craftFFI"
cp "$target_dir/release/libcraft_uniffi.a" "$build/lib/"

# The generator reads the API from the library it is given. It takes the .a, since a release build
# strips that information from the .so and .dylib.
cargo run -p craft-uniffi --features bindgen --bin uniffi-bindgen -- \
  generate --library "$build/lib/libcraft_uniffi.a" --language swift --out-dir "$build/generated"
mv "$build/generated/craft.swift" "$build/CraftEngine/"
mv "$build/generated/craftFFI.h" "$build/craftFFI/"
# Swift looks for a module map under this name.
mv "$build/generated/craftFFI.modulemap" "$build/craftFFI/module.modulemap"
rmdir "$build/generated"
