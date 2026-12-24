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

/// Something to call when an event happens.
@MainActor
public final class CraftHandler: Equatable {
  nonisolated let id: UInt32
  private weak var surface: SurfaceModel?

  init(id: UInt32, surface: SurfaceModel) {
    self.id = id
    self.surface = surface
  }

  /// Runs the handler, with what the control reports, such as `["value": .string("new text")]`.
  public func fire(_ arguments: [String: CraftValue] = [:]) {
    surface?.fire(id, arguments)
  }

  public nonisolated static func == (a: CraftHandler, b: CraftHandler) -> Bool { a.id == b.id }
}
