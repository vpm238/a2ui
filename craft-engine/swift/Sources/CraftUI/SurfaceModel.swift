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

import CraftEngine
import Foundation
import Observation

/// A template on screen. It applies the engine's patches to a tree of `CraftNode`s that views draw.
///
/// docs/patch-format.md describes the patches.
@MainActor
@Observable
public final class SurfaceModel {
  /// The node at the top. Nil until the first `render`.
  public private(set) var root: CraftNode?

  /// Every node on screen. Views get theirs from `root` and from props, so they don't observe this.
  @ObservationIgnored public private(set) var nodes: [UInt32: CraftNode] = [:]
  @ObservationIgnored public var onEvent: (CraftEvent) -> Void = { _ in }
  @ObservationIgnored public var onProblem: (CraftProblem) -> Void = { _ in }

  @ObservationIgnored private let surface: CraftSurface
  @ObservationIgnored private var needsRender = true
  @ObservationIgnored private var arguments: String?
  @ObservationIgnored private var data: String?
  /// The builders on screen. The props own them, since each one refers back to this model.
  @ObservationIgnored private var builders: [UInt32: WeakBuilder] = [:]

  private struct WeakBuilder {
    weak var builder: CraftBuilder?
  }

  private struct WeakSurface {
    weak var model: SurfaceModel?
  }

  @ObservationIgnored private let engine: CraftEngine
  /// The surfaces that are open, for `reloadAll`.
  private static var open: [WeakSurface] = []

  public init(engine: CraftEngine, library: String, widget: String) {
    self.engine = engine
    surface = engine.open(library: library, widget: widget)
    Self.open.removeAll { $0.model == nil }
    Self.open.append(WeakSurface(model: self))
  }

  // Inputs. Set them, then call `render`.

  /// Sets the template's arguments, a JSON object.
  public func setArguments(_ json: String) throws {
    guard json != arguments else { return }
    arguments = json
    try surface.setArguments(arguments: json)
    needsRender = true
  }

  /// Sets the JSON that `data.…` reads.
  public func setData(_ json: String) throws {
    guard json != data else { return }
    data = json
    try surface.setData(data: json)
    needsRender = true
  }

  /// Sets the size in points, and what the surface runs on, such as `ios`.
  public func setMedia(
    width: Double, height: Double, platform: String = currentPlatform, reduceMotion: Bool = false
  ) throws {
    let changed = try surface.setMedia(
      width: width, height: height, platform: platform, reducedMotion: reduceMotion)
    // Within one size class a resize doesn't matter.
    if changed { needsRender = true }
  }

  /// Brings the nodes up to date, if an input changed.
  public func render() {
    guard needsRender else { return }
    needsRender = false
    apply(parse(surface.render()))
  }

  /// Shows new templates on every open surface of `engine`. Call it after registering a library
  /// again; until then a surface keeps the templates it opened with. Local state stays, except that
  /// of the widgets in a library that was registered again.
  public static func reloadAll(_ engine: CraftEngine) {
    for model in open.compactMap(\.model) where model.engine === engine {
      model.surface.reload(engine: engine)
      model.needsRender = true
      model.render()
    }
  }

  // What views call, through `CraftHandler` and `CraftBuilder`.

  func fire(_ handler: UInt32, _ arguments: [String: CraftValue]) {
    attempt {
      let text = try surface.fire(handler: handler, arguments: CraftValue.object(arguments).json)
      let reaction = parse(text)
      apply(reaction["patch"] as? [String: Any] ?? [:])
      report(reaction["errors"])
      for event in reaction["events"] as? [[String: Any]] ?? [] {
        let arguments = CraftValue(plain: event["arguments"] ?? [:]).object ?? [:]
        if let name = event["event"] as? String {
          onEvent(.event(name: name, arguments: arguments))
        } else if let id = event["handler"] as? String {
          onEvent(.handler(id: id, arguments: arguments))
        }
      }
    }
  }

  func build(_ builder: UInt32, key: String, item: String) {
    attempt { apply(parse(try surface.build(builder: builder, key: key, item: item))) }
  }

  func release(_ builder: UInt32, key: String) {
    attempt { apply(parse(try surface.release(builder: builder, key: key))) }
  }

  // Patches.

  private func apply(_ patch: [String: Any]) {
    for change in patch["changes"] as? [[String: Any]] ?? [] {
      guard let id = change["id"] as? UInt32 else { continue }
      switch change["op"] as? String {
      case "create":
        let type = change["type"] as? String ?? ""
        nodes[id] = CraftNode(id: id, type: type, props: props(change["props"]))
      case "update":
        guard let node = nodes[id] else { continue }
        // Assigned once, so that a view is evaluated once.
        var updated = node.props.merging(props(change["set"])) { _, new in new }
        for name in change["unset"] as? [String] ?? [] { updated[name] = nil }
        node.props = updated
      case "root":
        root = nodes[id]
      case "item":
        guard let builder = change["builder"] as? UInt32, let key = change["key"] else { continue }
        builders[builder]?.builder?.show(nodes[id], forKey: CraftValue(plain: key).json)
      default:
        break
      }
    }
    for id in patch["removed"] as? [UInt32] ?? [] {
      nodes[id] = nil
      builders[id] = nil
    }
    report(patch["errors"])
  }

  private func props(_ any: Any?) -> [String: CraftValue] {
    (any as? [String: Any] ?? [:]).mapValues { CraftValue($0, object: resolve) }
  }

  /// Turns `{"$node": 2}` and its like into what it refers to. A `$` that is in the template's own
  /// data comes with one more `$`, which goes.
  private func resolve(_ map: [String: Any]) -> CraftValue {
    if map.count == 1, let (key, value) = map.first, let id = value as? UInt32 {
      switch key {
      case "$node": return nodes[id].map { .node($0) } ?? .null
      case "$handler": return .handler(CraftHandler(id: id, surface: self))
      case "$builder": return .builder(builder(id))
      default: break
      }
    }
    let entries = map.map { key, value in
      (key.hasPrefix("$") ? String(key.dropFirst()) : key, CraftValue(value, object: resolve))
    }
    return .object(Dictionary(entries) { _, last in last })
  }

  /// The builder with this id. It stays the same object, since it knows which rows are built.
  private func builder(_ id: UInt32) -> CraftBuilder {
    if let builder = builders[id]?.builder { return builder }
    let builder = CraftBuilder(id: id, surface: self)
    builders[id] = WeakBuilder(builder: builder)
    return builder
  }

  private func parse(_ json: String) -> [String: Any] {
    (try? JSONSerialization.jsonObject(with: Data(json.utf8))) as? [String: Any] ?? [:]
  }

  private func report(_ errors: Any?) {
    for error in errors as? [[String: String]] ?? [] {
      onProblem(CraftProblem(kind: error["kind"] ?? "", message: error["message"] ?? ""))
    }
  }

  /// Reports what `body` throws: the views that call this have nobody to throw it to.
  func attempt(_ body: () throws -> Void) {
    do {
      try body()
    } catch CraftError.Failed(let message) {
      onProblem(CraftProblem(kind: "invalidInput", message: message))
    } catch {
      onProblem(CraftProblem(kind: "invalidInput", message: "\(error)"))
    }
  }

  /// What templates read as `media.platform`.
  public nonisolated static var currentPlatform: String {
    #if os(iOS)
      "ios"
    #elseif os(macOS)
      "macos"
    #elseif os(watchOS)
      "watchos"
    #elseif os(tvOS)
      "tvos"
    #elseif os(visionOS)
      "visionos"
    #else
      "linux"
    #endif
  }
}
