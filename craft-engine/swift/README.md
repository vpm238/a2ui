# Craft for Swift

Shows Craft templates with SwiftUI. The engine is the Rust library that every platform shares; this
package draws what it says with native views. It needs Swift 6 (Xcode 16) and iOS 17, macOS 14,
watchOS 10, tvOS 17 or visionOS 1.

The SwiftUI views have not been compiled or run on an Apple device yet. See
[What was tested](#what-was-tested).

## Quick start

You need Rust and Swift. The scripts put what they generate into `build/`, outside git. Run them
again after a change of the engine.

On Linux:

```bash
./generate.sh
swift test
```

On a Mac with Xcode:

```bash
./build_xcframework.sh macos   # without arguments: iOS, the iOS simulator and macOS
swift test
```

## Use it in an app

Run `./build_xcframework.sh`, then add this folder to your Xcode project as a local package and link
`CraftUI`.

```swift
import CraftEngine
import CraftUI
import SwiftUI

/// Once for the app: the templates and the building blocks they may use. The strings are the files
/// in ../examples/flight_card.
func makeEngine(blocks: String, ui: String, travel: String) throws -> CraftEngine {
  let engine = CraftEngine()
  try engine.setBuildingBlocks(library: "core", widgets: blocks)
  try engine.addSource(library: "ui", source: ui)
  try engine.addSource(library: "travel", source: travel)
  engine.trustLibrary(library: "ui")  // Your own templates. For others, use limitLibrary.
  engine.trustLibrary(library: "travel")
  return engine
}

struct FlightView: View {
  let engine: CraftEngine
  let flight: String  // JSON, such as arguments.json

  var body: some View {
    ScrollView {
      CraftView(engine: engine, library: "travel", widget: "FlightCard", arguments: flight) {
        event in
        if case .handler("changeFlight", _) = event { print("Change the flight") }
      }
    }
  }
}
```

1. **Your own views**: pass `blocks`, a map from a name such as `core::Text` to a view. Start from
   `coreBlocks` in [Blocks.swift](Sources/CraftUI/Blocks.swift). A block reads its props from its
   `CraftNode` and shows its children with `CraftNodeView`.
2. **New templates while the app runs**: register them, then call `SurfaceModel.reloadAll(engine)`.
3. **Functions for templates**: pass an object that conforms to `HostFunction` to
   `engine.setFunction`. To report a failure, throw `CraftError.Failed(reason:)`. Don't use the
   surface that called the function from inside it: that ends the app.

## How it works

1. `CraftView` measures its width and passes the size, the arguments and the data to a
   `SurfaceModel`.
2. The model asks the engine to render. The engine returns a patch, which says what changed; see
   [the patch format](../docs/patch-format.md).
3. The model applies it to a tree of `CraftNode`s. Each is observable on its own, so SwiftUI
   evaluates only the views whose node changed.
4. A press fires a handler in the engine. A change of local state comes back as another patch, and
   what concerns the app goes to `onEvent`.

`LazyList` makes a row when SwiftUI asks for it, and lets go of it when it disappears.

## What was tested

Tested on Linux, with the real Rust library, by `swift test`: the flight card, its events, the
layout change at 600 points, which nodes a change reaches, lazy rows, errors, host functions, new
templates, and that closed surfaces free their memory.

Only checked on Linux:

1. `CraftView.swift` and `Blocks.swift` pass the type checker against hand-written declarations of
   the parts of SwiftUI they use. Apple's own SwiftUI may still disagree, and nobody has seen them
   on a screen.
2. The static library compiles for iOS, watchOS, tvOS and visionOS devices.

Not tested: `build_xcframework.sh`, the simulators, macOS, and linking into an app.

## Known limits

1. Boxes with `flex` share the space equally, whatever the number: SwiftUI's stacks have no weights.
2. `stretch` in a `Column` gives each child the full width to stand in, but doesn't widen a button.
3. A `Row` that is spread out, centered or at the end fills the width.
4. The height of a `CraftView` depends on its content, so templates read the height of the scroll
   view around it as `media.height`. Pass `viewportHeight` to choose another.
5. If SwiftUI prepares a row and never shows it, the row stays in the engine until the list goes.
6. The script builds for `arm64` watches. Older ones, which run `arm64_32`, need another build.
