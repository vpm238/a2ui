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

// The little of React Native's environment that React needs. Import this before anything else.

globalThis.global = globalThis;
globalThis.IS_REACT_ACT_ENVIRONMENT = true;
globalThis.IS_REACT_NATIVE_TEST_ENVIRONMENT = true;
globalThis.console = {log: print, info: print, warn: print, error: print};
globalThis.performance = {now};
// React looks for these, but the tests run in `act`, which needs no timers.
globalThis.setTimeout = globalThis.clearTimeout = () => {};
