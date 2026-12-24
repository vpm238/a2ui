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

import Observation

/// One view of the surface: a building block and its props.
///
/// Each node is observable on its own, so SwiftUI evaluates only the views whose node changed.
@MainActor
@Observable
public final class CraftNode: Identifiable, Equatable {
  public nonisolated let id: UInt32
  /// The building block, such as `core::Text`.
  public nonisolated let type: String
  public internal(set) var props: [String: CraftValue]

  init(id: UInt32, type: String, props: [String: CraftValue]) {
    self.id = id
    self.type = type
    self.props = props
  }

  /// Nodes are compared by identity: a node that changed inside is still the same prop.
  public nonisolated static func == (a: CraftNode, b: CraftNode) -> Bool { a === b }

  // What building blocks read. A prop of another type counts as absent.

  public func string(_ name: String) -> String? { props[name]?.string }

  public func number(_ name: String) -> Double? { props[name]?.number }

  public func child(_ name: String) -> CraftNode? { props[name]?.node }

  public func children(_ name: String) -> [CraftNode] {
    (props[name]?.list ?? []).compactMap(\.node)
  }

  /// Nil if firing the handler would do nothing, so show the control disabled.
  public func handler(_ name: String) -> CraftHandler? {
    if case .handler(let handler) = props[name] { return handler }
    return nil
  }

  public func builder(_ name: String) -> CraftBuilder? {
    if case .builder(let builder) = props[name] { return builder }
    return nil
  }
}
