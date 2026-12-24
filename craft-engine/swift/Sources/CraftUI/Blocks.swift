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

#if canImport(SwiftUI)
  import SwiftUI

  /// The building blocks of examples/flight_card/blocks.json, registered as the library `core`.
  /// Add your own to a copy of this, or replace some.
  public let coreBlocks: [String: CraftBlock] = [
    "core::Row": { AnyView(RowBlock(node: $0)) },
    "core::Column": { AnyView(ColumnBlock(node: $0)) },
    "core::Box": { AnyView(BoxBlock(node: $0)) },
    "core::Text": { AnyView(TextBlock(node: $0)) },
    "core::Icon": { AnyView(IconBlock(node: $0)) },
    "core::Divider": { AnyView(DividerBlock(node: $0)) },
    "core::Button": { AnyView(ButtonBlock(node: $0)) },
    "core::TextInput": { AnyView(TextInputBlock(node: $0)) },
    "core::LazyList": { AnyView(LazyListBlock(node: $0)) },
  ]

  // Layout.

  /// Where a block is, for the two things that depend on it.
  private struct Placement {
    /// Whether the parent is a row. Only there can a Box grow by its `flex`.
    var isInRow = false
    /// Whether the block has to share a width, so that a Column is as wide as its content.
    /// Elsewhere it fills the width.
    var hugsWidth = false
  }

  private struct PlacementKey: EnvironmentKey {
    static let defaultValue = Placement()
  }

  extension EnvironmentValues {
    fileprivate var placement: Placement {
      get { self[PlacementKey.self] }
      set { self[PlacementKey.self] = newValue }
    }
  }

  /// A row fills the width if its children are spread out or not at the start.
  private struct RowBlock: View {
    let node: CraftNode

    var body: some View {
      let children = node.children("children")
      let gap = length(node.props["gap"]) ?? 0
      let main = node.string("mainAxisAlignment")
      let isSpread = ["spaceBetween", "spaceAround", "spaceEvenly"].contains(main)
      let hasEdges = isSpread && main != "spaceBetween"
      let stretches = node.string("crossAxisAlignment") == "stretch"

      HStack(alignment: alignment, spacing: isSpread ? 0 : gap) {
        if hasEdges { Spacer(minLength: 0) }
        ForEach(children) { child in
          if isSpread && child != children.first { Spacer(minLength: gap) }
          CraftNodeView(node: child)
            .frame(maxHeight: stretches ? .infinity : nil, alignment: .topLeading)
        }
        if hasEdges { Spacer(minLength: 0) }
      }
      .environment(\.placement, Placement(isInRow: true, hugsWidth: true))
      // As high as the highest child, also when a child fills the height, such as a divider.
      .fixedSize(horizontal: false, vertical: true)
      .frame(
        maxWidth: main == "center" || main == "end" ? .infinity : nil,
        alignment: main == "end" ? .trailing : .center)
    }

    private var alignment: VerticalAlignment {
      switch node.string("crossAxisAlignment") {
      case "center": return .center
      case "end": return .bottom
      default: return .top
      }
    }
  }

  /// `mainAxisAlignment` has no effect: a column is as high as its children.
  private struct ColumnBlock: View {
    let node: CraftNode
    @Environment(\.placement) private var placement

    var body: some View {
      let stretches = node.string("crossAxisAlignment") == "stretch"
      VStack(alignment: horizontal, spacing: length(node.props["gap"]) ?? 0) {
        ForEach(node.children("children")) { child in
          CraftNodeView(node: child)
            .frame(maxWidth: stretches ? .infinity : nil, alignment: .leading)
        }
      }
      .environment(\.placement, Placement(hugsWidth: placement.hugsWidth))
      .frame(
        maxWidth: placement.hugsWidth ? nil : .infinity,
        alignment: Alignment(horizontal: horizontal, vertical: .top))
    }

    private var horizontal: HorizontalAlignment {
      switch node.string("crossAxisAlignment") {
      case "center": return .center
      case "end": return .trailing
      default: return .leading
      }
    }
  }

  /// Boxes that grow share the space equally: SwiftUI's stacks have no weights.
  private struct BoxBlock: View {
    let node: CraftNode
    @Environment(\.placement) private var placement

    var body: some View {
      let width = Extent(node.props["width"]) ?? .hug
      let height = Extent(node.props["height"]) ?? .hug
      let grows = placement.isInRow && (node.number("flex") ?? 0) >= 1
      let border = BorderLine(node.props["border"])
      let shape = RoundedRectangle(cornerRadius: length(node.props["cornerRadius"]) ?? 0)
      let isFree = width == .hug && !grows

      ZStack(alignment: .topLeading) {
        if let child = node.child("child") { CraftNodeView(node: child) }
      }
      .environment(\.placement, Placement(hugsWidth: placement.hugsWidth && isFree))
      .padding(padding)
      .padding(border?.width ?? 0)
      .frame(width: grows ? nil : width.points, height: height.points, alignment: .topLeading)
      .frame(
        maxWidth: grows || width == .fill ? .infinity : nil,
        maxHeight: height == .fill ? .infinity : nil,
        alignment: .topLeading
      )
      .background(Color(hex: node.string("color")) ?? .clear, in: shape)
      .overlay {
        if let border {
          shape.strokeBorder(Color(border.color) ?? .hairline, lineWidth: border.width)
        }
      }
    }

    private var padding: EdgeInsets {
      guard let insets = Insets(node.props["padding"]) else { return EdgeInsets() }
      return EdgeInsets(
        top: insets.top, leading: insets.start, bottom: insets.bottom, trailing: insets.end)
    }
  }

  /// Makes the rows that are in view. A list can't be as high as rows it hasn't made, so without a
  /// height it fills what there is, or takes 200 points inside something that scrolls.
  private struct LazyListBlock: View {
    let node: CraftNode

    private struct Entry: Identifiable {
      let key: CraftValue
      let item: CraftValue
      var id: String { key.json }
    }

    var body: some View {
      let items = node.props["items"]?.list ?? []
      let entries = zip(rowKeys(items), items).map { Entry(key: $0, item: $1) }
      let height = length(node.props["height"])

      ScrollView {
        if let builder = node.builder("builder") {
          LazyVStack(alignment: .leading, spacing: length(node.props["gap"]) ?? 0) {
            ForEach(entries) { entry in
              LazyRow(builder: builder, key: entry.key, item: entry.item)
            }
          }
          .id(ObjectIdentifier(builder))
        }
      }
      .environment(\.placement, Placement())
      .frame(idealHeight: height ?? 200, maxHeight: height ?? .infinity)
    }
  }

  private struct LazyRow: View {
    let builder: CraftBuilder
    let key: CraftValue
    let item: CraftValue
    @State private var row = CraftRow()

    var body: some View {
      // The first time, build before the row appears: the list has to know how high a row is to
      // know how many are in view.
      let _ = row.wasBuilt ? () : build()
      ZStack(alignment: .topLeading) {
        if let node = row.node { CraftNodeView(node: node) }
      }
      .frame(maxWidth: .infinity, minHeight: 1, alignment: .topLeading)
      .onAppear { build() }
      .onChange(of: item) { build() }
      .onDisappear { builder.release(row, key: key) }
    }

    private func build() {
      builder.build(row, key: key, item: item)
    }
  }

  // Content.

  private struct TextBlock: View {
    let node: CraftNode

    var body: some View {
      let level = node.number("level").flatMap { headings[$0] }
      Text(verbatim: node.props["text"]?.displayText ?? "")
        .font(font)
        // Without a color the text takes the one around it, such as a button's.
        .foregroundColor(Color(hex: node.string("color")))
        .accessibilityAddTraits(level == nil ? [] : .isHeader)
        .accessibilityHeading(level ?? .unspecified)
    }

    /// These sizes follow the text size that the user has set.
    private var font: Font {
      switch node.string("variant") {
      case "display": return .largeTitle
      case "title": return .title3.weight(.semibold)
      case "label": return .subheadline.weight(.medium)
      case "caption": return .caption
      default: return .body
      }
    }
  }

  private let headings: [Double: AccessibilityHeadingLevel] = [
    1: .h1, 2: .h2, 3: .h3, 4: .h4, 5: .h5, 6: .h6,
  ]

  private struct IconBlock: View {
    let node: CraftNode

    var body: some View {
      let size = length(node.props["size"]) ?? 24
      let label = node.string("label")
      ZStack {
        if let symbol = symbols[node.string("name") ?? ""] {
          Image(systemName: symbol)
            .resizable()
            .scaledToFit()
            .foregroundColor(Color(hex: node.string("color")))
        }
      }
      .frame(width: size, height: size)
      .accessibilityElement(children: .ignore)
      .accessibilityLabel(Text(verbatim: label ?? ""))
      .accessibilityHidden(label == nil)
    }
  }

  private struct DividerBlock: View {
    let node: CraftNode

    var body: some View {
      let thickness = length(node.props["thickness"]) ?? 1
      let isVertical = node.string("axis") == "vertical"
      Rectangle()
        .fill(Color(hex: node.string("color")) ?? .hairline)
        .frame(width: isVertical ? thickness : nil, height: isVertical ? nil : thickness)
        .accessibilityHidden(true)
    }
  }

  // Controls. One without a handler is disabled.

  private struct ButtonBlock: View {
    let node: CraftNode

    var body: some View {
      let handler = node.handler("onPressed")
      let button = Button {
        handler?.fire()
      } label: {
        if let child = node.child("child") { CraftNodeView(node: child) }
      }
      .environment(\.placement, Placement(hugsWidth: true))
      .disabled(handler == nil)

      if let label = node.string("label") {
        styled(button).accessibilityLabel(Text(verbatim: label))
      } else {
        styled(button)
      }
    }

    @ViewBuilder private func styled(_ button: some View) -> some View {
      switch node.string("variant") {
      case "tonal", "outlined": button.buttonStyle(.bordered)
      case "text": button.buttonStyle(.borderless)
      default: button.buttonStyle(.borderedProminent)
      }
    }
  }

  private struct TextInputBlock: View {
    let node: CraftNode
    /// What the user typed, which stays if the template doesn't write it back.
    @State private var text: String
    /// The text that the template knows of, to tell typing from a new value.
    @State private var known: String

    init(node: CraftNode) {
      self.node = node
      let value = node.props["value"]?.displayText ?? ""
      _text = State(initialValue: value)
      _known = State(initialValue: value)
    }

    var body: some View {
      let handler = node.handler("onChanged")
      let label = node.string("label")
      let placeholder = node.string("placeholder")

      VStack(alignment: .leading, spacing: 4) {
        if let label {
          Text(verbatim: label).font(.caption).accessibilityHidden(true)
        }
        TextField(label ?? "", text: $text, prompt: placeholder.map { Text(verbatim: $0) })
          .outlined()
          .accessibilityLabel(Text(verbatim: label ?? placeholder ?? ""))
          .disabled(handler == nil)
      }
      .onChange(of: text) { _, newText in
        guard newText != known else { return }
        known = newText
        handler?.fire(["value": .string(newText)])
      }
      .onChange(of: node.props["value"]?.displayText ?? "") { _, newValue in
        known = newValue
        text = newValue
      }
    }
  }

  extension View {
    /// The rounded border of a text field, where the platform has one.
    @ViewBuilder fileprivate func outlined() -> some View {
      #if os(watchOS) || os(tvOS)
        self
      #else
        textFieldStyle(.roundedBorder)
      #endif
    }
  }

  // Values.

  extension Extent {
    fileprivate var points: CGFloat? {
      if case .fixed(let points) = self { return points }
      return nil
    }
  }

  extension Color {
    fileprivate static let hairline = Color.secondary.opacity(0.3)

    fileprivate init?(hex: String?) {
      self.init(HexColor(hex))
    }

    fileprivate init?(_ color: HexColor?) {
      guard let color else { return nil }
      self.init(.sRGB, red: color.red, green: color.green, blue: color.blue, opacity: color.alpha)
    }
  }
#endif
