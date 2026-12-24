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

# Runs every check that this machine has the tools for, and says which ones it skipped.
# Usage: ./check.sh [rust|web|flutter|compose|swift|react-native|lynx]...
set -euo pipefail
cd "$(dirname "$0")"
parts=("$@")
[[ $# -gt 0 ]] || parts=(rust web flutter compose swift react-native lynx)

needs() { # tool, part
  command -v "$1" > /dev/null && return
  echo "SKIPPED $2: $1 is not installed"
  return 1
}

rust() {
  cargo fmt --all --check
  cargo clippy --quiet --all-targets -- -D warnings
  cargo test --quiet
}

web() {
  needs node web || return 0
  ./web/build.sh
  (cd web && npm install --no-audit --no-fund --silent && npm test)
}

library() {
  cargo build --quiet --release -p "$1"
  local folder="${CARGO_TARGET_DIR:-$PWD/target}/release"
  if [[ $(uname) == Darwin ]]; then echo "$folder/lib$2.dylib"; else echo "$folder/lib$2.so"; fi
}

flutter_() {
  needs flutter flutter || return 0
  CRAFT_LIBRARY="$(library craft-ffi craft)"
  export CRAFT_LIBRARY
  (cd flutter && flutter analyze && flutter test && cd example && flutter test)
}

compose() {
  needs gradle compose || return 0
  (cd compose && gradle --quiet test)
}

swift_() {
  needs swift swift || return 0
  local prepare=(./generate.sh)
  [[ $(uname) != Darwin ]] || prepare=(./build_xcframework.sh macos)
  (cd swift && "${prepare[@]}" && swift test)
}

react-native_() {
  needs cmake react-native && needs ninja react-native || return 0
  ./react-native/test.sh
}

lynx() {
  needs node lynx || return 0
  # The web runtime loads the engine as WebAssembly.
  ./web/build.sh
  (cd lynx && npm install --no-audit --no-fund --silent && npm test)
}

for part in "${parts[@]}"; do
  echo "== $part"
  case "$part" in
    rust | web | compose | lynx) "$part" ;;
    flutter | swift | react-native) "${part}_" ;;
    *) echo "Unknown part: $part" >&2; exit 2 ;;
  esac
done
