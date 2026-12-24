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
  import CraftEngine
  import SwiftUI

  /// Makes the view of a building block.
  public typealias CraftBlock = @MainActor @Sendable (CraftNode) -> AnyView
  /// Makes a view of the app's own, for `{"$hostWidget": "id"}` in the arguments.
  public typealias CraftHostView = @MainActor @Sendable () -> AnyView

  /// Shows a template. It fills the width it is given and is as high as its content.
  public struct CraftView: View {
    let engine: CraftEngine
    let library: String
    let widget: String
    let arguments: String
    let data: String
    let blocks: [String: CraftBlock]
    let hostViews: [String: CraftHostView]
    let viewportHeight: CGFloat?
    let onEvent: (CraftEvent) -> Void
    let onProblem: (CraftProblem) -> Void

    /// - Parameters:
    ///   - arguments: The template's arguments, a JSON object.
    ///   - data: The JSON that `data.…` reads.
    ///   - blocks: The building blocks by their full names, such as `core::Text`.
    ///   - viewportHeight: What `media.height` and `media.orientation` go by. This view's own height
    ///     depends on its content, so it can't be that. If nil, it is the height of the scroll view
    ///     around this view, or 800 without one.
    public init(
      engine: CraftEngine,
      library: String,
      widget: String,
      arguments: String = "{}",
      data: String = "{}",
      blocks: [String: CraftBlock] = coreBlocks,
      hostViews: [String: CraftHostView] = [:],
      viewportHeight: CGFloat? = nil,
      onEvent: @escaping (CraftEvent) -> Void = { _ in },
      onProblem: @escaping (CraftProblem) -> Void = { print("Craft: \($0.message)") }
    ) {
      self.engine = engine
      self.library = library
      self.widget = widget
      self.arguments = arguments
      self.data = data
      self.blocks = blocks
      self.hostViews = hostViews
      self.viewportHeight = viewportHeight
      self.onEvent = onEvent
      self.onProblem = onProblem
    }

    private struct Identity: Hashable {
      let engine: ObjectIdentifier
      let library: String
      let widget: String
    }

    public var body: some View {
      SurfaceView(inputs: self)
        .environment(\.craftCatalog, CraftCatalog(blocks: blocks, hostViews: hostViews))
        // Another template is another surface, with its own state.
        .id(Identity(engine: ObjectIdentifier(engine), library: library, widget: widget))
    }
  }

  /// Keeps the model of a surface, and passes on what changes around it.
  private struct SurfaceView: View {
    let inputs: CraftView
    @State private var model: SurfaceModel?
    @State private var size: CGSize?
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    /// What a new render depends on.
    private struct Snapshot: Equatable {
      let arguments: String
      let data: String
      let size: CGSize?
      let reduceMotion: Bool
    }

    var body: some View {
      // The closures may have captured new values. The model doesn't publish them, so setting them
      // here causes no update.
      let _ = connect(model)
      VStack(alignment: .leading, spacing: 0) {
        if let root = model?.root { CraftNodeView(node: root) }
      }
      // Until the width is known there is no content. The minimum keeps something to measure.
      .frame(maxWidth: .infinity, minHeight: 1, alignment: .topLeading)
      .onGeometryChange(for: CGSize.self) { [viewportHeight = inputs.viewportHeight] proxy in
        CGSize(
          width: proxy.size.width,
          height: viewportHeight ?? proxy.bounds(of: .scrollView)?.height ?? 800)
      } action: { newSize in
        size = newSize
      }
      .onChange(of: snapshot, initial: true) { _, snapshot in
        update(snapshot)
      }
    }

    private var snapshot: Snapshot {
      Snapshot(
        arguments: inputs.arguments, data: inputs.data, size: size, reduceMotion: reduceMotion)
    }

    private func update(_ snapshot: Snapshot) {
      guard let size = snapshot.size, size.width > 0 else { return }
      let model =
        model
        ?? SurfaceModel(engine: inputs.engine, library: inputs.library, widget: inputs.widget)
      connect(model)
      model.attempt { try model.setArguments(snapshot.arguments) }
      model.attempt { try model.setData(snapshot.data) }
      model.attempt {
        try model.setMedia(
          width: size.width, height: size.height, reduceMotion: snapshot.reduceMotion)
      }
      model.render()
      self.model = model
    }

    private func connect(_ model: SurfaceModel?) {
      model?.onEvent = inputs.onEvent
      // A lazy row is built while SwiftUI evaluates its view, when the app must not change state.
      model?.onProblem = { [onProblem = inputs.onProblem] problem in
        Task { @MainActor in onProblem(problem) }
      }
    }
  }

  /// Shows a node with its building block. Blocks use this for their children.
  public struct CraftNodeView: View {
    let node: CraftNode
    @Environment(\.craftCatalog) private var catalog

    public init(node: CraftNode) {
      self.node = node
    }

    public var body: some View {
      // Another node in the same place is another view, with its own focus and scroll position.
      content.id(node.id)
    }

    @ViewBuilder private var content: some View {
      if let block = catalog.blocks[node.type] {
        block(node)
      } else if node.type == "craft::Host", let view = catalog.hostViews[node.string("id") ?? ""] {
        view()
      } else {
        Text(verbatim: node.string("message") ?? "No view for \(node.type)")
          .font(.caption)
          .foregroundColor(.red)
      }
    }
  }

  /// What `CraftNodeView` looks views up in.
  struct CraftCatalog: Sendable {
    var blocks: [String: CraftBlock] = [:]
    var hostViews: [String: CraftHostView] = [:]
  }

  private struct CraftCatalogKey: EnvironmentKey {
    static let defaultValue = CraftCatalog()
  }

  extension EnvironmentValues {
    var craftCatalog: CraftCatalog {
      get { self[CraftCatalogKey.self] }
      set { self[CraftCatalogKey.self] = newValue }
    }
  }
#endif
