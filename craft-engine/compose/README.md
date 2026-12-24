# Craft for Jetpack Compose

Draws Craft templates with Material 3 composables. The engine is the Rust core of this repository,
called through generated Kotlin bindings. The adapter uses only the Compose APIs that Android and
the desktop share, so its tests run on a computer.

## Run the tests

You need Rust, JDK 21 and Gradle 8.14.

```sh
cd compose
gradle test
gradle screenshots   # writes PNGs of the flight card to build/shots
```

Gradle builds the engine and generates the bindings first. To use an engine that is built already,
set `CRAFT_LIBRARY` to the path of `libcraft_uniffi.so` (`.dylib` on a Mac). It must come from the
same sources, because the bindings check that when they load.

## Use it

```kotlin
val engine = CraftEngine().apply {
  setBuildingBlocks("core", blocksJson) // examples/flight_card/blocks.json
  addSource("ui", uiCraft)
  addSource("travel", travelCraft)
  trustLibrary("ui") // Your own templates. For others, use limitLibrary.
  trustLibrary("travel")
}

@Composable
fun Flight(flight: JsonObject) {
  CraftView(
    engine, "travel", "FlightCard",
    arguments = flight,
    onEvent = { event -> println("${event.name} ${event.arguments}") },
  )
}
```

1. Recompose with other `arguments` or `data` to update the view.
2. `addSource` with the name of a library that exists replaces it, and open views show the new one.
   Templates in the other libraries keep their local state.
3. `blocks` replaces the building blocks or adds your own:
   `materialBlocks + ("core::Chart" to { args -> … })`. Declare its name with `setBuildingBlocks`
   too, and apply `args.modifier` first in the block, because the parent sets the size there.
4. `hostViews` are views of your app that a template can place.
5. `setFunction` adds a function that templates can call.

Use the engine and the view on the main thread.

## Use it in an Android app

There is no published package yet, and we haven't tried these steps on a device:

1. Build the engine for each processor type. With the Android NDK and
   [cargo-ndk](https://github.com/bbqsrc/cargo-ndk), run this from the root of this repository:

   ```sh
   rustup target add aarch64-linux-android
   cargo ndk -t arm64-v8a -o path/to/app/src/main/jniLibs build --release -p craft-uniffi
   ```

2. Run `gradle generateBindings` here. Add `src/main/kotlin` and `build/generated/craft` to your
   app's sources.
3. Add the dependencies. JNA needs its `aar` on Android:

   ```kotlin
   implementation("net.java.dev.jna:jna:5.19.1@aar")
   implementation("org.jetbrains.kotlinx:kotlinx-serialization-json:1.13.0")
   implementation("androidx.compose.material3:material3:1.5.0")
   implementation("androidx.compose.foundation:foundation:1.13.1")
   ```

4. If the app shrinks its code, keep the classes that JNA finds by name:

   ```
   -keep class com.sun.jna.** { *; }
   -keep class uniffi.craft.** { *; }
   ```

## How it works

1. `CraftView.kt` gives the engine the arguments, the data and the size, and draws the views that
   come back.
2. `SurfaceState.kt` applies the engine's [patches](../docs/patch-format.md). Each view's props are
   snapshot state, so a patch recomposes only the views it names. A new flight status recomposes
   two of them: the badge's box and its text.
3. `Blocks.kt` has the nine building blocks. `Values.kt` reads their sizes, colors and padding.
4. `CraftEngine.kt` holds the templates, and tells the open views when one changes.

The first render happens while composing, so a view is there from the first frame. Later changes are
applied right after composing and show in the frame after that.

## What was tested

The tests use the real engine, on Linux, with Compose Multiplatform 1.13 and no window. They cover
the flight card, events, resizing, recomposition counts, text input, lazy lists, reloading, errors,
host functions and views, and closing. We also compiled the adapter once against the classes of
Android's own Compose (1.13.1, Material 3 1.5.0).

What wasn't:

1. Nothing has run on an Android device or emulator. That includes loading the engine there, soft
   keyboards, TalkBack and speed.
2. Right-to-left layout and large fonts haven't been tried.
3. Local state doesn't survive when Android recreates the activity.

Known gaps:

1. When the children of a `Row` don't fit, the first ones take the space they want and the last ones
   get what is left. The original blocks shrink all of them in proportion.
2. There are five icons: `send`, `arrowForward`, `error`, `check` and `info`. Another name leaves an
   empty space of the right size.
3. A host view inside a `Row` can't be a lazy list or use `BoxWithConstraints`, because the `Row`
   asks for its natural width.
