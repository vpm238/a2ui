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

# Builds the engine for Apple's platforms into build/craftFFI.xcframework. Needs a Mac with Xcode.
#
#   ./build_xcframework.sh                     iOS devices, the iOS simulator and macOS
#   ./build_xcframework.sh macos               only macOS, which is enough for swift test
#   ./build_xcframework.sh ios macos watchos   any of ios, macos, watchos, tvos and visionos
#
# It builds for Apple silicon and 64-bit devices only.
set -euo pipefail

swift_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
build="$swift_dir/build"

if [[ $# -eq 0 ]]; then set -- ios macos; fi
targets=()
for platform in "$@"; do
  case "$platform" in
    macos) targets+=(aarch64-apple-darwin) ;;
    ios | watchos | tvos | visionos)
      targets+=("aarch64-apple-$platform" "aarch64-apple-$platform-sim")
      ;;
    *)
      echo "Unknown platform: $platform" >&2
      exit 1
      ;;
  esac
done

if ! command -v xcodebuild >/dev/null; then
  echo "This needs a Mac with Xcode. On Linux, run ./generate.sh and swift test." >&2
  exit 1
fi

# Makes the bindings, and the header that goes into the framework.
"$swift_dir/generate.sh"

cd "$swift_dir/.."
target_dir="${CARGO_TARGET_DIR:-$PWD/target}"
rustup target add "${targets[@]}"
libraries=()
for target in "${targets[@]}"; do
  cargo rustc --release -p craft-uniffi --lib --crate-type staticlib --target "$target"
  libraries+=(-library "$target_dir/$target/release/libcraft_uniffi.a" -headers "$build/craftFFI")
done

# xcodebuild doesn't replace a framework that is there.
rm -rf "$build/craftFFI.xcframework"
xcodebuild -create-xcframework "${libraries[@]}" -output "$build/craftFFI.xcframework"
