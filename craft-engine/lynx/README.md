# Craft in Lynx

Shows Craft templates in a ReactLynx app, with Lynx's own elements. **This is not an installable package
yet.** The sample app runs in an Android emulator and in Lynx's web runtime. The iOS module has only been
type-checked.

```jsx
import {Craft, CraftEngine, lynxBlocks} from 'craft-lynx';

const engine = new CraftEngine();
engine.setBuildingBlocks('core', blocks);
engine.addLibrary('travel', source);
engine.trustLibrary('travel'); // Your own templates. For others, use limitLibrary.

<Craft
  open={() => engine.open('travel', 'FlightCard')}
  blocks={lynxBlocks}
  args={flight}
  media={{width: 390, height: 800}}
  onEvent={event => console.log(event)}
/>;
```

Make the engine on the background thread, for example in an effect. `example/index.jsx` does that.

To draw a block with your own Lynx component, pass your own map: `{...lynxBlocks, 'core::Button': MyButton}`.

## Try it in a browser

You need Rust and Node 20 or later. From the folder above this one:

```sh
rustup target add wasm32-unknown-unknown
./web/build.sh
(cd lynx && npm install && npm run build)
node web/serve.mjs
```

Open http://localhost:8080/lynx/example/web.html. This is Lynx's own web runtime.

## Try it on Android

You need the Android SDK and NDK, and Gradle. Start an emulator or connect a phone, then run this in this
folder:

```sh
npm install && npm run build
cd android
ANDROID_NDK_HOME=/path/to/ndk ./build_engine.sh
gradle installDebug
```

In your own app, add `CraftModule.kt` and what `build_engine.sh` makes, and register the module:

```kotlin
LynxEnv.inst().registerModule("CraftModule", CraftModule::class.java, engine)
```

The last argument is a `CraftEngine` that all Lynx views share. Leave it out to give each view its own. To
let templates call Kotlin, use `engine.setFunction`.

## iOS

`ios/CraftModule.swift` does the same as the Android module. It uses the Swift package in
[swift](../swift/README.md). Nobody has built it with Lynx yet, because that takes a Mac.

## Tests

`npm test` builds the sample, runs it in Chromium, and tests the engine against a native module that
answers late.
