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
import CraftUI
import Foundation
import Testing

/// The files of examples/flight_card.
func example(_ name: String) throws -> String {
  let engineRoot = URL(fileURLWithPath: #filePath)
    .deletingLastPathComponent().deletingLastPathComponent()
    .deletingLastPathComponent().deletingLastPathComponent()
  let file = engineRoot.appendingPathComponent("examples/flight_card/\(name)")
  return try String(contentsOf: file, encoding: .utf8)
}

func flightEngine() throws -> CraftEngine {
  let engine = CraftEngine()
  try engine.setBuildingBlocks(library: "core", widgets: example("blocks.json"))
  for name in ["ui", "travel", "main"] { engine.trustLibrary(library: name) }
  try engine.addSource(library: "ui", source: example("ui.craft"))
  try engine.addSource(library: "travel", source: example("travel.craft"))
  return engine
}

/// An engine with one library, `main`.
func engine(_ source: String) throws -> CraftEngine {
  let engine = CraftEngine()
  try engine.setBuildingBlocks(library: "core", widgets: example("blocks.json"))
  for name in ["ui", "travel", "main"] { engine.trustLibrary(library: name) }
  try engine.addSource(library: "main", source: "import core;\n" + source)
  return engine
}

/// What a surface reported.
@MainActor
final class Reports {
  var events: [CraftEvent] = []
  var problems: [CraftProblem] = []

  init(_ surface: SurfaceModel) {
    surface.onEvent = { [weak self] in self?.events.append($0) }
    surface.onProblem = { [weak self] in self?.problems.append($0) }
  }
}

@MainActor
func flightCard(_ engine: CraftEngine) throws -> SurfaceModel {
  let card = SurfaceModel(engine: engine, library: "travel", widget: "FlightCard")
  try card.setArguments(example("arguments.json"))
  try card.setMedia(width: 390, height: 800, platform: "ios")
  card.render()
  return card
}

@MainActor
extension SurfaceModel {
  /// The nodes a view would reach from the root, from top to bottom.
  var visible: [CraftNode] {
    var found: [CraftNode] = []
    func visit(_ value: CraftValue) {
      switch value {
      case .node(let node):
        found.append(node)
        for prop in node.props.sorted(by: { $0.key < $1.key }) { visit(prop.value) }
      case .list(let items): items.forEach(visit)
      case .object(let map): map.values.forEach(visit)
      default: break
      }
    }
    if let root { visit(.node(root)) }
    return found
  }

  var texts: [String] { visible.compactMap { $0.props["text"]?.displayText } }

  func button(_ label: String) throws -> CraftNode {
    try #require(
      visible.first { $0.type == "core::Button" && $0.child("child")?.string("text") == label })
  }

  func press(_ label: String) throws {
    try #require(try button(label).handler("onPressed")).fire()
  }
}
