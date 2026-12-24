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

/// Makes the rows of a lazy list on demand.
@MainActor
public final class CraftBuilder: Equatable {
  nonisolated let id: UInt32
  private weak var surface: SurfaceModel?
  /// The rows that are built, by the JSON of their keys. SwiftUI can make a new view for a row
  /// before it drops the old one, so for a moment a key can have two.
  private var rows: [String: [WeakRow]] = [:]

  private struct WeakRow {
    weak var row: CraftRow?
  }

  init(id: UInt32, surface: SurfaceModel) {
    self.id = id
    self.surface = surface
  }

  /// Makes `row` show `item`, one of those in the block's props. Does nothing if it does already.
  /// `key` is a string or an integer.
  public func build(_ row: CraftRow, key: CraftValue, item: CraftValue) {
    let name = key.json
    let others = rows(for: name).filter { $0 !== row }
    let isBuilt = others.count < rows(for: name).count
    if isBuilt && row.item == item { return }
    // The engine names a row's node only when that changes, so take it over from the other view.
    if let other = others.first { row.node = other.node }
    row.item = item
    rows[name] = (others + [row]).map { WeakRow(row: $0) }
    surface?.build(id, key: name, item: item.patchJSON)
  }

  /// Lets go of a row that left the screen. Its local state is kept for when it comes back.
  public func release(_ row: CraftRow, key: CraftValue) {
    let name = key.json
    let before = rows(for: name)
    let others = before.filter { $0 !== row }
    guard others.count < before.count else { return }
    if others.isEmpty {
      rows[name] = nil
      surface?.release(id, key: name)
    } else {
      rows[name] = others.map { WeakRow(row: $0) }
    }
  }

  func show(_ node: CraftNode?, forKey name: String) {
    for row in rows(for: name) { row.node = node }
  }

  private func rows(for name: String) -> [CraftRow] {
    (rows[name] ?? []).compactMap(\.row)
  }

  public nonisolated static func == (a: CraftBuilder, b: CraftBuilder) -> Bool { a === b }
}

/// One row of a lazy list. The view of the row owns it.
@MainActor
@Observable
public final class CraftRow {
  public internal(set) var node: CraftNode?
  @ObservationIgnored var item: CraftValue?

  /// Whether `build` was ever called for this row.
  public var wasBuilt: Bool { item != nil }

  public init() {}
}
