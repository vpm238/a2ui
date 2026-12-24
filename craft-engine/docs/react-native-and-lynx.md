# React Native and Lynx

**Status:** the engine runs in Hermes, React Native's JavaScript engine, on Linux. It isn't a package
that an app can install yet. Lynx is designed, not built. Neither has run on a device.

Rust doesn't need special support from either framework. Both can call C, and the engine has a
[C interface](../crates/craft-ffi/include/craft.h). On React Native, a thin layer in C++ connects the
two, because its JavaScript interface is in C++. The engine itself stays in Rust.

Both work like Flutter does: the app keeps its own framework and components, and Craft decides what
to show with them. The engine is the same Rust library.

## What exists

1. `web/src/view.js` applies patches for any JavaScript platform. It never mentions the DOM.
2. `web/src/react.js` turns patches into React elements. It imports only `react`, and takes the
   components to draw with as a prop. It is tested in a browser.
3. `crates/craft-ffi` has a C interface that native modules can call.

4. `react-native/` gives Hermes the engine, with about 300 lines of C++. `view.js` and `react.js` run on
   it unchanged.

## React Native

The engine is linked into the app as a native library. Hermes
[doesn't list WebAssembly](https://github.com/facebook/hermes/blob/static_h/doc/Features.md) among its
features. What is left:

1. A [C++ Turbo Module](https://reactnative.dev/docs/the-new-architecture/pure-cxx-modules) that hands
   the binding to the app. [The README](../react-native/README.md#what-is-left) has a sketch.
2. Building the Rust library as part of an app's build.
3. The blocks, written with `View`, `Text`, `Pressable` and `TextInput`, and `FlatList` for `LazyList`.
4. A run on an iPhone and an Android phone.

The template then controls React Native components, so it looks like the rest of the app.

## Lynx

Lynx runs JavaScript on two threads. The main thread draws, and React runs on the background thread.
[Native modules can only be called from the background thread](https://lynxjs.org/guide/use-native-modules.html),
so there are two ways to connect Craft.

|            | A. ReactLynx draws                                                                                                   | B. A Craft element                                                                                                                                        |
| ---------- | -------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------- |
| How        | The engine is a native module. `react.js` runs on the background thread and draws with Lynx's `<view>` and `<text>`. | The Craft view for SwiftUI or Compose is registered as a [custom element](https://lynxjs.org/guide/custom-native-component.html), used as `<craft-view>`. |
| Looks like | Other Lynx components, and can hold them                                                                             | The platform's own controls                                                                                                                               |
| To write   | A native module for each platform, and the blocks                                                                    | One wrapper for each platform                                                                                                                             |
| Weak point | Lynx can't draw the first screen on its main thread, because the engine can't be called there                        | Lynx components can't go inside a template                                                                                                                |

We suggest starting with B if templates are self-contained cards, because the adapters exist. Choose A
if templates must hold components written in Lynx.

[Lynx supports WebAssembly](https://lynxjs.org/guide/scripting-runtime/webassembly.md) only on
Android and only on the background thread, so it isn't a way to share one build of the engine.

## Measure first

1. The time of one update, from `setArguments` to the changed pixel, against the same card written
   by hand.
2. The time for a tap that only changes local state.
3. The first screen, on a slow Android phone.
4. The growth of the app's download.
