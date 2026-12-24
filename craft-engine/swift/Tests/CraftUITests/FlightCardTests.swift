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
import Observation
import Testing

@MainActor
struct FlightCardTests {
  @Test func rendersTheCard() throws {
    let card = try flightCard(flightEngine())
    #expect(card.root?.type == "core::Box")
    #expect(card.root?.props["width"] == .string("fill"))
    for text in ["United", "UA 523", "Delayed", "SFO", "JFK", "Show details", "Change flight"] {
      #expect(card.texts.contains(text))
    }
    #expect(!card.texts.contains("Gate"))
    #expect(card.visible.count == card.nodes.count)
  }

  @Test func showsAndHidesTheDetails() throws {
    let card = try flightCard(flightEngine())
    let reports = Reports(card)
    let closed = card.texts

    try card.press("Show details")
    let gate = try #require(card.texts.firstIndex(of: "Gate"))
    #expect(card.texts[gate + 1] == "F12")
    #expect(card.texts.contains("43 min"))
    #expect(card.visible.count == card.nodes.count)

    try card.press("Hide details")
    #expect(card.texts == closed)
    #expect(card.visible.count == card.nodes.count)
    #expect(reports.events == [] && reports.problems == [])
  }

  @Test func reportsTheHostsHandler() throws {
    let card = try flightCard(flightEngine())
    let reports = Reports(card)
    try card.press("Change flight")
    #expect(reports.events == [.handler(id: "changeFlight", arguments: [:])])
  }

  @Test func changesLayoutAcross600Points() throws {
    let card = try flightCard(flightEngine())
    let hasArrow = { card.visible.contains { $0.string("name") == "arrowForward" } }
    #expect(!hasArrow())
    try card.setMedia(width: 599, height: 800, platform: "ios")
    card.render()
    #expect(!hasArrow())
    try card.setMedia(width: 600, height: 800, platform: "ios")
    card.render()
    #expect(hasArrow())
    try card.setMedia(width: 390, height: 800, platform: "ios")
    card.render()
    #expect(!hasArrow())
    #expect(card.visible.count == card.nodes.count)
  }

  @Test func statusChangesOnlyTheBadge() throws {
    let card = try flightCard(flightEngine())
    let changed = Changes()
    for node in card.nodes.values { changed.watch(node) }
    let count = card.nodes.count

    let boarding = try example("arguments.json").replacingOccurrences(
      of: #""delayed""#, with: #""boarding""#)
    try card.setArguments(boarding)
    card.render()

    #expect(changed.nodes.count == 2)
    let badge = try #require(changed.nodes.first { $0.type == "core::Box" })
    let label = try #require(changed.nodes.first { $0.type == "core::Text" })
    #expect(badge.child("child") == label)
    #expect(badge.string("color") == "#FF137333")
    #expect(label.string("text") == "Boarding")
    #expect(card.nodes.count == count)
  }
}

/// Records which nodes changed, the way SwiftUI finds out which views to evaluate.
@MainActor
final class Changes {
  var nodes: [CraftNode] = []

  func watch(_ node: CraftNode) {
    withObservationTracking {
      _ = node.props
    } onChange: { [weak self] in
      MainActor.assumeIsolated { self?.nodes.append(node) }
    }
  }
}
