# React Native and Lynx

**Status:** in Lynx, a sample app runs in an Android emulator and in Lynx's web runtime. In React Native,
the engine runs in Hermes, its JavaScript engine, on Linux. Neither is a package that an app can install
yet. Neither has run on a real phone, and nothing has run on iOS.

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
4. `lynx/` has native modules for Android, iOS and the web, and the blocks as Lynx elements.
5. `react-native/` gives Hermes the engine, with about 300 lines of C++. `view.js` and `react.js` run on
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

Lynx works the same way. ReactLynx calls the engine through a native module, and draws the result with
Lynx's own elements: `<view>`, `<text>`, `<input>`, `<svg>` and `<list>`. The app's own Lynx components can
be blocks too. [The README](../lynx/README.md) shows how to use it.

![The sample app in Lynx on Android](images/lynx_android.png)

_Lynx on an Android emulator. The card, the button, the input and the list are Craft templates._

Lynx differs from React Native in three ways:

1. **Answers come later.** [Native modules can only be called from the background thread](https://lynxjs.org/guide/use-native-modules.html),
   and they answer through a callback. So a template appears one round trip after the screen around it. Lynx
   also can't draw it as part of its instant first frame.
2. **Templates can't call JavaScript functions.** The engine would have to wait for the answer. Register functions
   in Kotlin or Swift instead, on the engine that you give to the module.
3. **Rows arrive in pages.** The list asks for 20 rows at a time, and for more near its end.

[Lynx supports WebAssembly](https://lynxjs.org/guide/scripting-runtime/webassembly.md) only on Android and only on the
background thread, so on phones the engine is a native library. In a browser it is WebAssembly.

A Craft view for SwiftUI or Compose could also be a
[custom Lynx element](https://lynxjs.org/guide/custom-native-component.html). Then Lynx components couldn't go inside a
template, so we didn't choose that.

## Measure first

1. The time of one update, from `setArguments` to the changed pixel, against the same card written
   by hand.
2. The time for a tap that only changes local state.
3. The first screen, on a slow Android phone.
4. The growth of the app's download.
