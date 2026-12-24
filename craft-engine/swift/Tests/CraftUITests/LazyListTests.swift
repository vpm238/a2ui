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
import Testing

@MainActor
struct LazyListTests {
  private let source = """
    widget Entry { on: false } = Box(child: Button(
      child: Text(text: switch state.on { true: "on", default: args.label }),
      onPressed: set state.on = true,
    ));
    widget root = LazyList(
      items: data.items,
      builder: (item) => Entry(label: concat(a: data.prefix, b: item.name)),
    );
    """
  private let ann = CraftValue.object(["name": .string("Ann")])
  private let bob = CraftValue.object(["name": .string("Bob")])

  private func openList() throws -> (SurfaceModel, CraftBuilder) {
    let surface = SurfaceModel(engine: try engine(source), library: "main", widget: "root")
    try surface.setData(#"{"items": [{"name": "Ann"}, {"name": "Bob"}], "prefix": "a "}"#)
    surface.render()
    return (surface, try #require(surface.root?.builder("builder")))
  }

  private func text(_ row: CraftRow) -> String? {
    row.node?.child("child")?.child("child")?.string("text")
  }

  @Test func buildsUpdatesAndReleasesRows() throws {
    let (surface, builder) = try openList()
    #expect(surface.root?.props["items"] == .list([ann, bob]))
    #expect(surface.nodes.count == 1, "no row is built yet")

    let first = CraftRow()
    let second = CraftRow()
    builder.build(first, key: .int(0), item: ann)
    builder.build(second, key: .string("x"), item: bob)
    #expect(text(first) == "a Ann" && text(second) == "a Bob")
    #expect(surface.nodes.count == 7)

    // New data reaches the rows that are built. The builder stays the same.
    try surface.setData(#"{"items": [], "prefix": "b "}"#)
    surface.render()
    #expect(text(first) == "b Ann" && text(second) == "b Bob")
    #expect(surface.root?.builder("builder") == builder)

    // So does a new item.
    builder.build(second, key: .string("x"), item: ann)
    #expect(text(second) == "b Ann")

    // Local state survives scrolling away and back.
    first.node?.child("child")?.handler("onPressed")?.fire()
    #expect(text(first) == "on")
    builder.release(first, key: .int(0))
    #expect(surface.nodes.count == 4)
    builder.build(first, key: .int(0), item: ann)
    #expect(text(first) == "on")

    builder.release(first, key: .int(0))
    builder.release(second, key: .string("x"))
    #expect(surface.nodes.count == 1)
  }

  @Test func aRowRunsAHandlerFromItsItem() throws {
    let engine = try engine(
      """
      widget root { picked: "none" } = Column(children: [
        Text(text: state.picked),
        LazyList(
          items: [
            ...for item in data.items:
              {name: item.name, extra: item.extra, pick: set state.picked = item.name}
          ],
          builder: (item) => Button(
            child: Text(text: item.name, color: item.extra), onPressed: item.pick),
        ),
      ]);
      """)
    let surface = SurfaceModel(engine: engine, library: "main", widget: "root")
    let reports = Reports(surface)
    try surface.setData(
      #"{"items": [{"name": "Ann", "extra": {"$handler": 1, "$$x": 2.0}}, {"name": "Bob"}]}"#)
    surface.render()
    let list = try #require(surface.root?.children("children").last)
    let items = try #require(list.props["items"]?.list)
    let rows = [CraftRow(), CraftRow()]
    for (index, row) in rows.enumerated() {
      list.builder("builder")?.build(row, key: .int(index), item: items[index])
    }
    #expect(reports.problems == [])

    // Data that looks like a reference comes through the row unchanged.
    let extra = CraftValue.object(["$handler": .int(1), "$$x": .double(2)])
    #expect(rows[0].node?.child("child")?.props["color"] == extra)

    try #require(rows[1].node?.handler("onPressed")).fire()
    #expect(surface.texts.first == "Bob")
    try #require(rows[0].node?.handler("onPressed")).fire()
    #expect(surface.texts.first == "Ann")
  }

  @Test func aRowStaysWhileAViewShowsIt() throws {
    let (surface, builder) = try openList()
    let old = CraftRow()
    let new = CraftRow()
    builder.build(old, key: .int(0), item: ann)
    builder.build(new, key: .int(0), item: ann)
    #expect(new.node != nil && new.node == old.node)
    builder.release(old, key: .int(0))
    #expect(surface.nodes.count == 4)
    new.node?.child("child")?.handler("onPressed")?.fire()
    #expect(text(new) == "on")
    builder.release(new, key: .int(0))
    #expect(surface.nodes.count == 1)
  }
}
