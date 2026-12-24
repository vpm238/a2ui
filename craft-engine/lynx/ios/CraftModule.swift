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

/// Gives a Lynx app the Craft engine. Register it as `CraftModule`; src/engine.js calls it.
///
/// Pass a `CraftEngine` as the module's `param` to share one engine between Lynx views, and to give
/// templates functions written in Swift.
///
/// Every method answers through its callback, with `{"ok": …}` or `{"failed": "why"}` as text.
///
/// Needs `#import <Lynx/LynxModule.h>` in the bridging header.
@objcMembers
public final class CraftModule: NSObject, LynxModule {
  public typealias Callback = (NSString) -> Void

  public static var name: String { "CraftModule" }

  public static var methodLookup: [String: String] {
    [
      "setBuildingBlocks": NSStringFromSelector(#selector(setBuildingBlocks(_:_:_:))),
      "trustLibrary": NSStringFromSelector(#selector(trustLibrary(_:_:))),
      "limitLibrary": NSStringFromSelector(#selector(limitLibrary(_:_:_:))),
      "addSource": NSStringFromSelector(#selector(addSource(_:_:_:))),
      "open": NSStringFromSelector(#selector(open(_:_:_:_:))),
      "dispose": NSStringFromSelector(#selector(dispose(_:_:))),
      "reload": NSStringFromSelector(#selector(reload(_:_:))),
      "setArguments": NSStringFromSelector(#selector(setArguments(_:_:_:))),
      "setData": NSStringFromSelector(#selector(setData(_:_:_:))),
      "setMedia": NSStringFromSelector(#selector(setMedia(_:_:_:_:_:_:))),
      "render": NSStringFromSelector(#selector(render(_:_:))),
      "fire": NSStringFromSelector(#selector(fire(_:_:_:_:))),
      "build": NSStringFromSelector(#selector(build(_:_:_:_:_:))),
      "release": NSStringFromSelector(#selector(release(_:_:_:_:))),
    ]
  }

  private let engine: CraftEngine
  private var surfaces: [Int: CraftSurface] = [:]
  private let lock = NSLock()

  public init(param: Any) {
    engine = param as? CraftEngine ?? CraftEngine()
  }

  public override init() {
    engine = CraftEngine()
  }

  func setBuildingBlocks(_ library: String, _ widgets: String, _ callback: Callback) {
    answer(callback) { try engine.setBuildingBlocks(library: library, widgets: widgets) }
  }

  func trustLibrary(_ library: String, _ callback: Callback) {
    answer(callback) { engine.trustLibrary(library: library) }
  }

  func limitLibrary(_ library: String, _ permissions: String, _ callback: Callback) {
    answer(callback) { try engine.limitLibrary(library: library, permissions: permissions) }
  }

  func addSource(_ library: String, _ source: String, _ callback: Callback) {
    answer(callback) { try engine.addSource(library: library, source: source) }
  }

  func open(_ id: Int, _ library: String, _ widget: String, _ callback: Callback) {
    answer(callback) { surfaces[id] = engine.open(library: library, widget: widget) }
  }

  func dispose(_ id: Int, _ callback: Callback) {
    answer(callback) { surfaces[id] = nil }
  }

  func reload(_ id: Int, _ callback: Callback) {
    answer(callback) { try surface(id).reload(engine: engine) }
  }

  func setArguments(_ id: Int, _ arguments: String, _ callback: Callback) {
    answer(callback) { try surface(id).setArguments(arguments: arguments) }
  }

  func setData(_ id: Int, _ data: String, _ callback: Callback) {
    answer(callback) { try surface(id).setData(data: data) }
  }

  func setMedia(
    _ id: Int, _ width: Double, _ height: Double, _ platform: String, _ reducedMotion: Bool,
    _ callback: Callback
  ) {
    answer(callback) {
      _ = try surface(id).setMedia(
        width: width, height: height, platform: platform, reducedMotion: reducedMotion)
    }
  }

  func render(_ id: Int, _ callback: Callback) {
    answerJSON(callback) { try surface(id).render() }
  }

  func fire(_ id: Int, _ handler: Int, _ arguments: String, _ callback: Callback) {
    answerJSON(callback) {
      try surface(id).fire(handler: UInt32(clamping: handler), arguments: arguments)
    }
  }

  func build(_ id: Int, _ builder: Int, _ key: String, _ item: String, _ callback: Callback) {
    answerJSON(callback) {
      try surface(id).build(builder: UInt32(clamping: builder), key: key, item: item)
    }
  }

  func release(_ id: Int, _ builder: Int, _ key: String, _ callback: Callback) {
    answerJSON(callback) { try surface(id).release(builder: UInt32(clamping: builder), key: key) }
  }

  private func surface(_ id: Int) throws -> CraftSurface {
    guard let surface = surfaces[id] else {
      throw CraftError.Failed(reason: "Surface \(id) is not open")
    }
    return surface
  }

  private func answer(_ callback: Callback, _ body: () throws -> Void) {
    answerJSON(callback) {
      try body()
      return "null"
    }
  }

  private func answerJSON(_ callback: Callback, _ body: () throws -> String) {
    lock.lock()
    let result = Result { try body() }
    lock.unlock()
    switch result {
    case .success(let json):
      callback("{\"ok\":\(json)}" as NSString)
    case .failure(let error):
      var reason = "\(error)"
      if case CraftError.Failed(let message) = error { reason = message }
      let data = try? JSONEncoder().encode(["failed": reason])
      callback((data.flatMap { String(data: $0, encoding: .utf8) } ?? "{}") as NSString)
    }
  }
}
