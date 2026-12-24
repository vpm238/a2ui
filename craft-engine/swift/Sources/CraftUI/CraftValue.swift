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

import Foundation

/// A value in a node's props: JSON, or one of the three things a patch can refer to.
public enum CraftValue: Equatable, Sendable {
  case null
  case bool(Bool)
  case int(Int)
  case double(Double)
  case string(String)
  case list([CraftValue])
  case object([String: CraftValue])
  case node(CraftNode)
  case handler(CraftHandler)
  case builder(CraftBuilder)

  /// Converts what `JSONSerialization` gives, with no references in it.
  init(plain any: Any) {
    self.init(any) { map in .object(map.mapValues { CraftValue(plain: $0) }) }
  }

  /// Converts what `JSONSerialization` gives. `object` converts the objects.
  init(_ any: Any, object: ([String: Any]) -> CraftValue) {
    switch any {
    case let text as String: self = .string(text)
    case let list as [Any]: self = .list(list.map { CraftValue($0, object: object) })
    case let map as [String: Any]: self = object(map)
    case let number as NSNumber:
      // The type code is the way to tell 1, 1.0 and true apart on every platform.
      switch String(cString: number.objCType) {
      case "c", "B": self = .bool(number.boolValue)
      case "d", "f": self = .double(number.doubleValue)
      default: self = .int(number.intValue)
      }
    default: self = .null
    }
  }

  /// This value as JSON text. A reference has no JSON, so it becomes null.
  public var json: String { write(asInPatch: false) }

  /// This value as it was in the patch. The engine takes a row's item back in this form, so that a
  /// row can use a handler that its item carries.
  var patchJSON: String { write(asInPatch: true) }

  private func write(asInPatch: Bool) -> String {
    switch self {
    case .null, .node, .builder: return "null"
    case .handler(let handler): return asInPatch ? "{\"$handler\":\(handler.id)}" : "null"
    case .bool(let value): return value ? "true" : "false"
    case .int(let value): return String(value)
    case .double(let value): return value.isFinite ? String(value) : "null"
    case .string(let value): return Self.quoted(value)
    case .list(let items):
      let items = items.map { $0.write(asInPatch: asInPatch) }
      return "[" + items.joined(separator: ",") + "]"
    case .object(let map):
      let entries = map.sorted { $0.key < $1.key }.map { key, value in
        Self.quoted(asInPatch && key.hasPrefix("$") ? "$" + key : key) + ":"
          + value.write(asInPatch: asInPatch)
      }
      return "{" + entries.joined(separator: ",") + "}"
    }
  }

  private static func quoted(_ text: String) -> String {
    // Encoding a string cannot fail.
    guard let data = try? JSONEncoder().encode(text) else { return "\"\"" }
    return String(decoding: data, as: UTF8.self)
  }

  /// This value as text to show, or nil if it is no text, number or boolean. 1.0 shows as 1.
  public var displayText: String? {
    switch self {
    case .string(let value): return value
    case .bool(let value): return value ? "true" : "false"
    case .int(let value): return String(value)
    case .double(let value):
      let text = value == 0 ? "0" : String(value)
      return text.hasSuffix(".0") ? String(text.dropLast(2)) : text
    default: return nil
    }
  }

  public var string: String? {
    if case .string(let value) = self { return value }
    return nil
  }

  public var number: Double? {
    switch self {
    case .int(let value): return Double(value)
    case .double(let value): return value
    default: return nil
    }
  }

  public var list: [CraftValue]? {
    if case .list(let value) = self { return value }
    return nil
  }

  public var object: [String: CraftValue]? {
    if case .object(let value) = self { return value }
    return nil
  }

  public var node: CraftNode? {
    if case .node(let value) = self { return value }
    return nil
  }
}
