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

# Builds the engine for Android and its Kotlin interface, into build/engine.
# Usage: ANDROID_NDK_HOME=… ./build_engine.sh [arm64-v8a|armeabi-v7a|x86_64|x86]...
set -euo pipefail
cd "$(dirname "$0")"
engine="$PWD/build/engine"
root="$PWD/../.."
target_dir="${CARGO_TARGET_DIR:-$root/target}"
tools=$(echo "${ANDROID_NDK_HOME:?Set it to the folder of the Android NDK}"/toolchains/llvm/prebuilt/*/bin)
[[ $# -gt 0 ]] || set -- arm64-v8a x86_64

for abi in "$@"; do
  case "$abi" in
    arm64-v8a) triple=aarch64-linux-android ;;
    armeabi-v7a) triple=armv7-linux-androideabi ;;
    x86_64) triple=x86_64-linux-android ;;
    x86) triple=i686-linux-android ;;
    *) echo "Unknown processor type: $abi" >&2; exit 2 ;;
  esac
  rustup target add "$triple"
  name=$(echo "$triple" | tr 'a-z-' 'A-Z_')
  # Only the 32-bit Arm compiler has another name than its target.
  export "CARGO_TARGET_${name}_LINKER=$tools/${triple/armv7-/armv7a-}24-clang"
  (cd "$root" && cargo rustc --release -p craft-uniffi --lib --crate-type cdylib --target "$triple")
  mkdir -p "$engine/jniLibs/$abi"
  cp "$target_dir/$triple/release/libcraft_uniffi.so" "$engine/jniLibs/$abi/"
done

# The generator reads the API from a debug build, since a release build leaves it out.
(
  cd "$root"
  cargo build -p craft-uniffi --features bindgen
  library="$target_dir/debug/libcraft_uniffi.so"
  [[ $(uname) != Darwin ]] || library="${library%.so}.dylib"
  cargo run -p craft-uniffi --features bindgen --bin uniffi-bindgen -- generate "$library" \
    --language kotlin --no-format --out-dir "$engine/kotlin"
)
