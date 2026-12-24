# craft_flutter

Shows Craft templates as Flutter widgets. The engine is the Rust library in
`../crates`; this package calls it through `dart:ffi`. It is a prototype.

## Quick start

Build the library, then run the tests:

```bash
cargo build --release -p craft-ffi   # in craft-engine/
cd flutter
flutter test
```

If the library is somewhere else than `../target/release/libcraft.so`, set
`CRAFT_LIBRARY` to its path.

Show a template in an app:

```dart
final engine = CraftEngine()
  ..setBuildingBlocks('core', blocks) // examples/flight_card/blocks.json
  ..addSource('ui', uiSource)
  ..addSource('travel', travelSource)
  ..trustLibrary('ui') // Your own templates. For others, use limitLibrary.
  ..trustLibrary('travel');

CraftView(
  engine: engine,
  library: 'travel',
  widget: 'FlightCard',
  blocks: coreBlocks,
  arguments: {
    'airline': 'United',
    'status': 'delayed',
    // ...
    'onChange': {r'$onHost': 'changeFlight'},
  },
  onEvent: (event) => print(event.name), // changeFlight
)
```

`example/` is a complete app. It has no platform folders; run
`flutter create .` there to add them.

The app must include the library:

1. Android: `libcraft.so` for each ABI in `android/app/src/main/jniLibs/`.
2. iOS: a static `libcraft.a`, linked with `-force_load`, since no Swift or
   Objective-C code refers to its functions.
3. Linux, macOS and Windows: `libcraft.so`, `libcraft.dylib` or `craft.dll`
   where the system's loader finds it. Or pass its path as
   `CraftEngine(libraryPath: ...)`.

## How it works

1. `lib/src/engine.dart` is the binding of `craft.h`. `CraftEngine` holds the
   templates, and `CraftSurface` is one template on screen.
2. `lib/src/view.dart` has `CraftView`. It applies each
   [patch](../docs/patch-format.md) to a map of nodes. Each node has its own
   widget that listens to it, so an update rebuilds that widget and no other.
   A new flight status rebuilds two: the badge's Box and its Text.
3. `lib/src/blocks.dart` has the nine building blocks as Material widgets.
   To use your own, pass another map to `blocks`:

```dart
blocks: {
  ...coreBlocks,
  'core::Divider': (context, props) => const MyDivider(),
}
```

Templates can arrive while the app runs. After `addSource`, `addCompiled` or
another registration, the open views of that engine show the change in the next
frame, once for all registrations until then. Templates in a library that was
registered again lose their local state; the others keep theirs. So register
templates when they arrive, and not in a `build` method.

`CraftView` measures its place with a `LayoutBuilder`, so it can't be inside a
widget that asks for intrinsic sizes, such as `AlertDialog` or
`IntrinsicWidth`.

## What was tested

With `flutter test` on Linux, using the real Rust library:

1. The binding: patches, compiled templates, errors, reload, functions of the
   app, and dispose in any order.
2. The flight card: details, events, both layouts, and how many widgets
   rebuild.
3. Templates that change or arrive while their view is open.
4. Focus and caret in a text field, lazy lists of 1000 rows, error nodes,
   widgets of the app, and data that looks like a handler.

To draw the card as PNG files in `build/screenshots/`:

```bash
flutter test --run-skipped --tags screenshot
```

What was not tested:

1. Any phone, simulator or desktop app. Loading the library on Android, iOS,
   macOS and Windows is written but has never run.
2. Input methods, screen readers, right-to-left text, dark mode and large text.
3. Speed.

## Known limits

1. In a Row, only the last Text wraps. An earlier one that is too long
   overflows, and so does any Text next to a Box with `flex`.
2. A LazyList can't be inside a Row that stretches its children.
3. Icon knows 21 names. Others leave an empty space.
4. An item of a LazyList can carry handlers, but no widgets. Make those in the
   template's builder.
