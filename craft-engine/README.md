# Craft engine

Send a UI as a template, and show it with the platform's own controls. One Rust engine drives
Flutter, SwiftUI, Jetpack Compose and the web.

![The same template drawn with web, Flutter and Compose controls](docs/images/flight_card.png)

_The same template on three platforms. Each draws it with its own controls and fonts._

**This is a prototype.** It passes Craft's conformance tests, and has not run on a real phone yet.
[What isn't done](docs/testing.md#what-isnt-done) has the list.

## Try it

You need [Rust](https://rustup.rs) and Node 20 or later.

```sh
rustup target add wasm32-unknown-unknown
./web/build.sh
node web/serve.mjs
```

Open http://localhost:8080. Edit the template and the card changes as you type. Drag the width and
the layout switches from a column to a row. Below the card you see how little is sent to the screen
each time.

## What a template looks like

```
import core;

widget Greeting { count: 0 } = Column(gap: 8, children: [
  Text(text: concat(a: "Hello ", b: args.name), variant: "title"),
  ...if equals(a: media.width, b: "compact"): Text(text: "On a small screen"),
  Button(
    child: Text(text: concat(a: "Clicked ", b: state.count)),
    onPressed: [set state.count = add(a: state.count, b: 1), event "clicked" {}],
  ),
]);
```

A template is data, not code. It arranges controls that your app already contains, so a server or an
AI model can send a new one without an app release. It can't open files, use the network or loop
forever.

1. `args` are values from your app. When they change, only what depends on them is redrawn.
2. `state` is local. The counter works without asking a server.
3. `media` is the size and kind of screen, so one template fits a watch and a desktop.
4. `event` tells your app that something happened.

## Use it in your app

| Platform              | Guide                                       | State                                                              |
| --------------------- | ------------------------------------------- | ------------------------------------------------------------------ |
| Web, DOM              | [web](web/README.md)                        | Works, tested in Chromium                                          |
| React                 | [web](web/README.md#use-it-with-react)      | Works, tested in Chromium                                          |
| Flutter               | [flutter](flutter/README.md)                | Works in widget tests, not run on a phone                          |
| Jetpack Compose       | [compose](compose/README.md)                | Works on the desktop, not run on Android                           |
| SwiftUI               | [swift](swift/README.md)                    | Model tested on Linux, views not compiled yet                      |
| React Native          | [react-native](react-native/README.md)      | Binding tested in Hermes, no package yet                           |
| Lynx                  | [lynx](lynx/README.md)                      | Sample app runs in an Android emulator and in Chromium, not on iOS |
| Anything that calls C | [craft.h](crates/craft-ffi/include/craft.h) | Works, tested                                                      |

## Why build it this way

1. **It looks native because it is native.** The engine never draws. A button is a SwiftUI button on
   an iPhone and an HTML button in a browser.
2. **One set of rules.** The language, its limits and its fixes live in one place, so a template means
   the same thing everywhere. A2UI's four separate cores show the alternative: 78% of the commits to
   them touched only one.
3. **Safe with templates from strangers.** The engine is written in safe Rust, and every render has a
   budget of steps, nodes and depth. One template can't read another's state, and your app can limit
   what each one may read and send. [How that works](docs/trust-isolates.md).
4. **Small and fast.** Expanding five flight cards takes 0.3 ms on a server, about half of the existing
   Dart engine's time. The engine is 144 KB on the web and about half a megabyte on Android, compressed.
   Updates are still slower than Dart's. See
   [the numbers](docs/why-rust.md#did-the-prototype-keep-the-promise).

It has costs too: a library in each app, and a Rust build in the toolchain. [Why one engine, and why
Rust](docs/why-rust.md) has the comparison with C++, Dart, Kotlin, Swift and JavaScript, including
where they win.

## Learn more

1. [How it works](docs/architecture.md): the parts, one update step by step, and the decisions.
2. [Why one engine, and why Rust](docs/why-rust.md): the reasons and the measurements.
3. [The patch format](docs/patch-format.md): what to read if you write an adapter.
4. [Trust isolates](docs/trust-isolates.md): what a hostile template can and can't do.
5. [Testing, and what isn't done](docs/testing.md).

A template can't run code. For screens that need logic written by an AI model or a third party, there
is a separate study with a working browser version, in `research/craft_sandbox` in the A2UI
repository where this prototype started.

## License

[Apache 2.0](LICENSE).
