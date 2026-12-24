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

@MainActor
struct SurfaceModelTests {
  @Test func showsAnErrorWhereItHappened() throws {
    let engine = try engine(
      "widget root = Column(children: [Text(text: nope()), Text(text: \"fine\")]);")
    let surface = SurfaceModel(engine: engine, library: "main", widget: "root")
    let reports = Reports(surface)
    surface.render()
    let children = try #require(surface.root).children("children")
    #expect(children.map(\.type) == ["craft::Error", "core::Text"])
    #expect(children[0].string("message")?.contains("nope") == true)
    #expect(children[1].string("text") == "fine")
    #expect(reports.problems.map(\.kind) == [children[0].string("kind")])
  }

  @Test func callsAHostFunction() throws {
    let engine = CraftEngine()
    try engine.setBuildingBlocks(library: "core", widgets: example("blocks.json"))
    engine.trustLibrary(library: "main")
    try engine.setFunction(
      library: "fmt", name: "price", parameters: #"{"cents": "number"}"#, function: Price())
    try engine.addSource(
      library: "main",
      source: "import core;\nimport fmt;\nwidget root = Text(text: fmt::price(cents: args.cents));")
    let surface = SurfaceModel(engine: engine, library: "main", widget: "root")
    let reports = Reports(surface)
    try surface.setArguments(#"{"cents": 1999}"#)
    surface.render()
    #expect(surface.texts == ["$19.99"])

    try surface.setArguments(#"{"cents": 1.5}"#)
    surface.render()
    #expect(surface.root?.type == "craft::Error")
    #expect(reports.problems.map(\.kind) == ["functionFailed"])
    #expect(reports.problems.first?.message.contains("cents is not an integer") == true)
  }

  @Test func aLibraryWithLimitsReadsOnlyItsOwnData() throws {
    let engine = try engine("import weather;\nwidget root = weather::Card();")
    try engine.addSource(
      library: "weather", source: "import core; export widget Card = Text(text: data.account);")
    try engine.limitLibrary(
      library: "weather", permissions: #"{"data": ["weather"], "imports": ["core"]}"#)
    let surface = SurfaceModel(engine: engine, library: "main", widget: "root")
    let reports = Reports(surface)
    try surface.setData(#"{"weather": "sunny", "account": "$ 90"}"#)
    surface.render()
    #expect(surface.root?.type == "craft::Error")
    #expect(reports.problems.map(\.kind) == ["notAllowed"])
  }

  @Test func passesWhatAControlReports() throws {
    let engine = try engine(
      """
      widget root { name: "a" } = Column(children: [
        TextInput(value: state.name, onChanged: set state.name = event.value),
        Button(child: Text(text: state.name), onPressed: event "send" {name: state.name}),
      ]);
      """)
    let surface = SurfaceModel(engine: engine, library: "main", widget: "root")
    let reports = Reports(surface)
    surface.render()
    #expect(reports.problems == [])
    let input = try #require(surface.root?.children("children").first)
    let typed = "\"quotes\" \\ and 한글\n"
    input.handler("onChanged")?.fire(["value": .string(typed)])
    #expect(input.string("value") == typed)
    try surface.press(typed)
    #expect(reports.events == [.event(name: "send", arguments: ["name": .string(typed)])])
  }

  @Test func dataCannotPassForAReference() throws {
    let surface = SurfaceModel(
      engine: try engine("widget root = Box(border: data.border, padding: data.one);"),
      library: "main", widget: "root")
    try surface.setData(#"{"border": {"$handler": 1, "$$x": 2.0}, "one": {"$node": 1}}"#)
    surface.render()
    #expect(
      surface.root?.props["border"] == .object(["$handler": .int(1), "$$x": .double(2)]))
    #expect(surface.root?.props["padding"] == .object(["$node": .int(1)]))
  }

  @Test func showsAHostViewAndDropsAnAbsentProp() throws {
    let surface = SurfaceModel(
      engine: try engine("widget root = Box(child: args.map, color: args.color);"),
      library: "main", widget: "root")
    try surface.setArguments(##"{"map": {"$hostWidget": "map"}, "color": "#FF000000"}"##)
    surface.render()
    #expect(surface.root?.child("child")?.type == "craft::Host")
    #expect(surface.root?.child("child")?.string("id") == "map")
    #expect(surface.root?.string("color") == "#FF000000")
    try surface.setArguments(#"{"map": {"$hostWidget": "map"}}"#)
    surface.render()
    #expect(surface.root?.props["color"] == nil)
  }

  @Test func newTemplatesReachOpenSurfaces() throws {
    let engine = try flightEngine()
    let card = try flightCard(engine)
    let other = try flightCard(flightEngine())
    try card.press("Show details")

    let pill = try example("ui.craft").replacingOccurrences(
      of: "text: args.label, variant: \"label\"", with: "text: \"New badge\"")
    try engine.addSource(library: "ui", source: pill)
    card.render()
    #expect(!card.texts.contains("New badge"))
    SurfaceModel.reloadAll(engine)
    #expect(card.texts.contains("New badge"))
    #expect(card.texts.contains("Hide details"), "the card is still open")
    #expect(card.visible.count == card.nodes.count)
    #expect(!other.texts.contains("New badge"), "another engine's surface stays as it is")
  }

  @Test func rejectsWrongInput() throws {
    let surface = SurfaceModel(
      engine: try engine("widget root = Text(text: args.a);"), library: "main", widget: "root")
    #expect(throws: CraftError.self) { try surface.setArguments("[]") }
    #expect(throws: CraftError.self) { try surface.setData("{") }
    #expect(throws: CraftError.self) {
      try surface.setMedia(width: 1, height: 1, platform: "toaster")
    }
  }

  @Test func closesWithNothingLeftBehind() throws {
    let engine = try flightEngine()
    weak var gone: SurfaceModel?
    var opened = 0
    func openAndDrop() throws {
      let card = try flightCard(engine)
      try card.press("Show details")
      gone = card
      opened += 1
    }

    for _ in 0..<200 { try pooled(openAndDrop) }
    #expect(gone == nil)
    let before = residentBytes()
    for _ in 0..<2000 { try pooled(openAndDrop) }
    #expect(opened == 2200 && gone == nil)
    // 2000 cards that stayed would take over 100 MB. This allows for noise.
    if let before, let after = residentBytes() {
      print("Memory after 200 cards: \(before / 1024) KB, after 2200: \(after / 1024) KB")
      #expect(after - before < 10_000_000)
    }
  }
}

/// Formats an amount of money.
private final class Price: HostFunction {
  func call(arguments: String) throws -> String {
    let map = try JSONSerialization.jsonObject(with: Data(arguments.utf8)) as? [String: Any]
    guard let cents = map?["cents"] as? Int else {
      throw CraftError.Failed(reason: "cents is not an integer")
    }
    return "\"$\(cents / 100).\(cents % 100)\""
  }
}

/// Runs `body` and frees what Objective-C put aside meanwhile, on the platforms that have it.
private func pooled(_ body: () throws -> Void) rethrows {
  #if canImport(ObjectiveC)
    try autoreleasepool(invoking: body)
  #else
    try body()
  #endif
}

/// The memory of this process that is in use. Only Linux says so in a file.
private func residentBytes() -> Int? {
  guard let status = try? String(contentsOfFile: "/proc/self/status", encoding: .utf8) else {
    return nil
  }
  let line = status.split(separator: "\n").first { $0.hasPrefix("VmRSS:") }
  let fields = line?.split(whereSeparator: \.isWhitespace) ?? []
  return fields.count > 1 ? Int(fields[1]).map { $0 * 1024 } : nil
}
