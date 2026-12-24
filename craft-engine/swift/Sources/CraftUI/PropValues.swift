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

// How building blocks read their props. Free of SwiftUI, so that the tests run anywhere.

/// A width or a height.
enum Extent: Equatable {
  case hug
  case fill
  case fixed(Double)

  /// Reads "hug", "fill" or a number of points.
  init?(_ value: CraftValue?) {
    switch value {
    case .string("hug"): self = .hug
    case .string("fill"): self = .fill
    default:
      guard let length = length(value) else { return nil }
      self = .fixed(length)
    }
  }
}

struct Insets: Equatable {
  var top = 0.0
  var end = 0.0
  var bottom = 0.0
  var start = 0.0

  /// Reads one number for all sides, [vertical, horizontal], or [top, end, bottom, start].
  init?(_ value: CraftValue?) {
    if let all = length(value) {
      (top, end, bottom, start) = (all, all, all, all)
      return
    }
    guard let list = value?.list else { return nil }
    let sides = list.compactMap { length($0) }
    guard sides.count == list.count else { return nil }
    switch sides.count {
    case 2: (top, end, bottom, start) = (sides[0], sides[1], sides[0], sides[1])
    case 4: (top, end, bottom, start) = (sides[0], sides[1], sides[2], sides[3])
    default: return nil
    }
  }
}

/// A color as red, green, blue and alpha from 0 to 1.
struct HexColor: Equatable {
  let red, green, blue, alpha: Double

  /// Reads #RRGGBB or #AARRGGBB.
  init?(_ text: String?) {
    guard let text, text.hasPrefix("#") else { return nil }
    let digits = text.dropFirst()
    guard digits.allSatisfy(\.isHexDigit), let bits = UInt32(digits, radix: 16) else { return nil }
    guard digits.count == 6 || digits.count == 8 else { return nil }
    let argb = digits.count == 6 ? bits | 0xFF00_0000 : bits
    func channel(_ shift: UInt32) -> Double { Double(argb >> shift & 0xFF) / 255 }
    (alpha, red, green, blue) = (channel(24), channel(16), channel(8), channel(0))
  }
}

/// A line around a box, given as `{width, color}` or as a width.
struct BorderLine: Equatable {
  let width: Double
  let color: HexColor?

  init?(_ value: CraftValue?) {
    guard let width = length(value?.object?["width"] ?? value), width > 0 else { return nil }
    self.width = width
    color = HexColor(value?.object?["color"]?.string)
  }
}

/// A size in points: a number that is finite and at least 0.
func length(_ value: CraftValue?) -> Double? {
  guard let number = value?.number, number.isFinite, number >= 0 else { return nil }
  return number
}

/// The keys of a lazy list's items: their ids if each has its own string or integer `id`, so that a
/// row keeps its state when the list is sorted. Otherwise their positions.
func rowKeys(_ items: [CraftValue]) -> [CraftValue] {
  var ids: [CraftValue] = []
  var seen: Set<String> = []
  for item in items {
    guard let id = item.object?["id"], id.isRowKey, seen.insert(id.json).inserted else {
      return items.indices.map { .int($0) }
    }
    ids.append(id)
  }
  return ids
}

extension CraftValue {
  /// The engine takes a string or an integer as the key of a row.
  fileprivate var isRowKey: Bool {
    switch self {
    case .string, .int: return true
    default: return false
    }
  }
}
