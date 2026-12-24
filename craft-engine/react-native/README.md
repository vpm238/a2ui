# Craft in React Native

A binding that gives React Native's JavaScript the Craft engine. **This is not an installable package
yet.** The binding is tested in Hermes on Linux. It has not run on a phone or inside a React Native
app.

1. `cpp/CraftModule.cpp` exposes [craft.h](../crates/craft-ffi/include/craft.h) through JSI, the C++
   interface of React Native's JavaScript engines. The same file is meant for iOS and Android.
2. `src/engine.js` turns that into the same objects as [web/src/engine.js](../web/src/engine.js).
   So `web/src/view.js` and `web/src/react.js` work without changes.

```js
const engine = loadCraft(native).createEngine(); // native: what createCraft() in C++ returned
engine.setBuildingBlocks('core', blocks);
engine.addLibrary('travel', source);
engine.trustLibrary('travel'); // Your own templates. For others, use limitLibrary.
<Craft
  open={() => engine.open('travel', 'FlightCard')}
  blocks={components}
  args={flight}
  media={size}
/>;
```

## Run the test

You need Rust, Node, CMake 3.21 or later, Ninja and a C++20 compiler, on Linux.

```sh
./test.sh
```

It downloads and builds Hermes 260318099.0.9, the version that React Native 0.89.1 uses. That takes
about 15 minutes the first time. `BUILD` sets the folder to build in, and `JOBS` the number of
compiler processes.

## What is proven

These run in Hermes, on a thread with a 1 MB stack, as on iOS:

1. The flight card renders through `view.js`, and through `react.js` with stand-ins for `View`, `Text`
   and `Pressable`. Its buttons work.
2. Compiled templates load, and lists build and release their items.
3. Templates call JavaScript functions. Errors on either side become JavaScript exceptions or
   entries in `errors`.
4. A host function may open and render other surfaces. If it uses the surface that is calling it, it
   gets an exception.
5. 1,000 dropped flight cards give back their 18 MB after a garbage collection. Call `dispose` anyway
   when you know that a surface is done; `react.js` does.

The C++ also compiles and links for arm64 Android with NDK r29, against the JSI headers of React Native
0.89.1. The library with the engine and the binding is 1.0 MB, or 0.5 MB compressed with gzip.

## Speed

One flight changes its status. This is the time from `setArguments` to a patch, in µs. It is the
fastest of five runs, each a median, on a shared Linux machine. The runs differ by up to a factor of
two, so read the numbers as rough. A phone will be slower.

|                  | Rust only | From Hermes | With `view.js` |
| ---------------- | --------- | ----------- | -------------- |
| Feed of 5 cards  | 136       | 160         | 164            |
| Feed of 50 cards | 1,409     | 1,614       | 1,647          |

React and drawing are not in these times.

## What is left

1. A module that React Native loads. The sketch is below.
2. Building the Rust library in the app's build: a podspec for iOS and CMake for Android.
3. The building blocks, written with React Native's components, and `FlatList` for `LazyList`.
4. A run on an iPhone and an Android phone. Nothing here was compiled for iOS.

React Native loads C++ through a
[C++ Turbo Module](https://reactnative.dev/docs/the-new-architecture/pure-cxx-modules). It needs this
spec, in a file whose name starts with `Native`:

```ts
import {TurboModule, TurboModuleRegistry} from 'react-native';
import type {UnsafeObject} from 'react-native/Libraries/Types/CodegenTypes';

export interface Spec extends TurboModule {
  readonly create: () => UnsafeObject;
}

export default TurboModuleRegistry.getEnforcing<Spec>('NativeCraft');
```

And this class, which the app registers as that page describes:

```cpp
class NativeCraft : public NativeCraftCxxSpec<NativeCraft> {
 public:
  explicit NativeCraft(std::shared_ptr<CallInvoker> invoker)
      : NativeCraftCxxSpec(std::move(invoker)) {}
  jsi::Object create(jsi::Runtime& runtime) { return craft::createCraft(runtime); }
};
```

**The sketch is untested.** React Native's code generator accepts the spec and expects this `create`,
but the class was not compiled.
