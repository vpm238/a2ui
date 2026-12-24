# How it works

```
 template + data + screen size
              │
              ▼
   ┌──────────────────────┐
   │  Engine (Rust)       │   same code on every platform
   │  1. expand template  │
   │  2. compare with     │
   │     what is on screen│
   └──────────┬───────────┘
              │  patch: "create this, change that"
              ▼
   ┌──────────────────────┐
   │  Adapter             │   small, one per UI framework
   └──────────┬───────────┘
              ▼
   Flutter widgets · SwiftUI views · composables · HTML elements · React components
```

The engine decides what to show. The adapter shows it with the platform's own controls. The engine
never draws, and the adapter never reads a template.

## One update, step by step

1. The app calls `setArguments` with a new flight status.
2. The engine expands the template. The result is a tree of building blocks, such as a `Row` with a
   `Text` inside.
3. It compares that tree with the last one, and returns the difference as one JSON patch. For the
   flight card this is two changes: the badge's text and its color.
4. The adapter updates those two native views. Nothing else is touched, so scroll positions, focus
   and running animations stay.

A tap goes the other way. The adapter calls `fire` with the handler's number. The engine changes the
template's local state, and returns both a patch and the events that the app should hear about.

[The patch format](patch-format.md) is the whole contract between the engine and an adapter.

## What separates components

A template can only name what the language gives it, and the language has no way to name another
component's arguments or state. Your app can also limit which data, events and libraries a template may
use. [Keeping templates apart](isolation.md) explains why that doesn't need a separate memory for each
template, and what it doesn't cover.

## What is in the folders

| Folder                | What it holds                                                                                                |
| --------------------- | ------------------------------------------------------------------------------------------------------------ |
| `crates/craft-core`   | The engine: parser, binary format, functions, expansion, patches. No `unsafe` code and one small dependency. |
| `crates/craft-ffi`    | The C interface, `include/craft.h`. The web and Flutter use it, and anything that can call C can.            |
| `crates/craft-uniffi` | Generates the Swift and Kotlin interfaces with [UniFFI](https://mozilla.github.io/uniffi-rs/).               |
| `crates/craft-cli`    | The `craft` command: checks and compiles templates.                                                          |
| `web`                 | The adapters for the DOM and React, and the demo.                                                            |
| `flutter`             | The adapter for Flutter.                                                                                     |
| `compose`             | The adapter for Jetpack Compose.                                                                             |
| `swift`               | The adapter for SwiftUI.                                                                                     |
| `react-native`        | The engine for React Native's JavaScript.                                                                    |
| `lynx`                | The adapter for Lynx.                                                                                        |
| `conformance`         | Test cases that every Craft engine must pass, shared with the Dart engine.                                   |
| `examples`            | The flight card that all the demos and benchmarks show.                                                      |

## Decisions, and what they cost

1. **The engine compares trees, not the adapter.** Without this, each adapter would need its own
   comparison, and the bugs that come with one. The cost is that the engine keeps a copy of what is
   on screen.
2. **One call per update, with JSON.** A call across languages is awkward to batch and to debug if
   there are hundreds of them, so there is one. JSON is easy to read in a debugger, and every
   platform has a fast parser. A binary format would be faster; it can come later without changing
   what a patch means.
3. **Safe Rust in the core.** Templates come from servers and AI models, so the parser and decoder
   read input that nobody has checked. The only `unsafe` code is in the C interface.
4. **Limits on everything.** Each render has a budget of steps, nodes, depth and text length. A
   template that loops or grows without end gets an error, and the app goes on.
5. **An error takes out one part, not the screen.** The part that failed shows an error block, and
   its neighbors still render.
6. **Unchanged parts are expanded again on each update.** The Dart engine reuses them, which makes
   its updates faster on long screens. This prototype doesn't yet. See [why Rust](why-rust.md) for the
   numbers.
