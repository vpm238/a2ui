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

/// Something the app must act on.
public enum CraftEvent: Equatable, Sendable {
  /// The template sent `event name(...)`.
  case event(name: String, arguments: [String: CraftValue])
  /// The template fired a handler that the app passed in as `{"$onHost": "id"}`.
  case handler(id: String, arguments: [String: CraftValue])
}

/// Something that failed in a template or in what the app passed in. The rest of the UI still shows.
public struct CraftProblem: Equatable, Sendable {
  /// Such as `functionFailed`; `invalidInput` if the app's JSON can't be read.
  public let kind: String
  /// Names the template and line.
  public let message: String
}
