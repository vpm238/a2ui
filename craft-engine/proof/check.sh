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

# Checks the proof, and compares the model it is about with the engine on random templates.
#
#   ./check.sh            60000 cases from seed 0
#   ./check.sh 1000 5     1000 cases from seed 5
set -euo pipefail
cd "$(dirname "$0")"

lake build Craft craft-model
if grep -rnE '\b(sorry|axiom|native_decide|unsafe)\b' Craft; then
  echo "The proof has a gap." >&2
  exit 1
fi
lake env leanchecker Craft.Model Craft.Secrecy Craft.Integrity
(cd .. && cargo run -q --release -p craft-core --example model_cases -- "${1:-60000}" "${2:-0}") |
  .lake/build/bin/craft-model
