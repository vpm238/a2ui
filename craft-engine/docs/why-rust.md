# Why one engine, and why Rust

This page explains the choice for people who weren't there when it was made. The full study, with the
test engines in eight runtimes and the raw timings, is in `research/craft_engine_bench` in the A2UI
repository where the prototype started.

## Short answer

The engine should be written once, because its rules and its security limits must be the same
everywhere. It should be in Rust because Rust is the only option we tried that reaches every device
we care about, is as fast as the best alternatives, stays small, and is safe with templates from
people we don't know.

Native UI is not in question. SwiftUI draws on Apple devices, Compose on Android, Flutter in
Flutter, and HTML in the browser. The shared part draws nothing.

## Choice one: one engine, or one per platform?

Writing the engine natively in Swift, Kotlin, TypeScript and Dart works, and we know it does. It also
gives the smallest apps and the easiest debugging. This is what speaks against it:

1. **Four of everything.** The engine's logic is about 7,900 lines. Every change to the
   language would be made four times, and Craft's language is still changing.
2. **Copies drift.** A2UI has four cores in four languages that share one test suite. Of 413 commits
   that touched a core, 324 touched only one of them. Of 144 commits titled as fixes, 120 did.
3. **Four places to attack.** Templates are untrusted input. Each engine would need its own review of
   its decoder and limits.

What it costs to share: a library of a few hundred kilobytes in each app, a Rust build in the
toolchain, and debugging across two languages. If you support two platforms and the language is
finished, write it twice instead.

## Choice two: which language?

We wrote the same small engine in each language and timed it on the same machine. We also timed the
existing Dart engine.

| Option                | Why not, or why                                                                                                                                                                                                                                                                          |
| --------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **Rust**              | Compiles for iOS, watchOS, tvOS, visionOS, Android, Wear OS and the web. In the small test engine, 0.5 to 1.4 times Dart's time. Memory-safe. Tools generate the Swift and Kotlin interfaces.                                                                                            |
| C++                   | The same reach and speed, but a mistake with an untrusted template can corrupt memory. It was more than twice Rust's size on the web.                                                                                                                                                    |
| Embedded Dart         | No rewrite needed, and it can be called through C. But the app must carry and start Dart's runtime, 2.7 MB on Android. There is no prebuilt runtime for this, we found no tool that generates Swift and Kotlin interfaces, and Dart doesn't list watchOS, tvOS or visionOS as supported. |
| Kotlin Multiplatform  | Small on Android. No visionOS, and 1.3 to 2 times Dart's time outside the JVM.                                                                                                                                                                                                           |
| Swift everywhere      | Excellent on Apple's devices. Elsewhere it brings 2.4 MB of runtime and took 2 to 3.3 times as long as Dart.                                                                                                                                                                             |
| JavaScript in QuickJS | 18 to 98 times as slow as Dart. Five cards took 44 ms, and a frame is 16.7 ms.                                                                                                                                                                                                           |

"The web version will be big and leak memory" was the main worry about C++ and Rust. The size is on
this page. The leak is real if nobody frees a surface, and it has a standard fix, which this
prototype uses: the JavaScript object frees the engine's memory when it is garbage collected. In the
study, 1,000 forgotten surfaces took 9 MB with the fix and 373 MB without.

## Did the prototype keep the promise?

The study used a small test engine. These numbers are from the whole engine, showing a feed of
flight cards. The two engines took turns on the same machine. Times are in
milliseconds.

|                                        | Rust, native | Dart, native | Rust, WebAssembly | Dart, WebAssembly |
| -------------------------------------- | ------------ | ------------ | ----------------- | ----------------- |
| 5 cards, first render                  | 0.31         | 0.63         | 0.65              | 0.81              |
| 5 cards, one status changes            | 0.14         | 0.08         | 0.30              | 0.10              |
| 5 cards, the width changes the layout  | 0.16         | 0.25         | 0.35              | 0.32              |
| 50 cards, first render                 | 2.2          | 3.7          | 4.0               | 5.2               |
| 50 cards, one status changes           | 1.4          | 0.4          | 2.7               | 0.5               |
| 50 cards, the width changes the layout | 1.7          | 3.9          | 3.4               | 6.4               |

Medians of three runs, on 23 December 2026, on an x86-64 Linux server. Timings vary by about a third
between runs. To time the Rust engine yourself, run `cargo run --release -p craft-core --example bench`
and `node web/bench.mjs`.

1. **Native first renders and layout changes take about half of Dart's time.** This is even though the
   Rust times include reading and writing JSON, and the Dart times don't.
2. **Updates are slower than Dart's:** about twice the time for 5 cards, three times for 50, and more
   in WebAssembly. Dart's engine skips the parts of a template whose inputs didn't change. The Rust engine expands everything again and sends only the
   difference. The next step is to bring that over.
3. **WebAssembly is slower than native code**, and here it is built for size. Building it for speed
   makes it faster and about 30% larger.

| Size                                                 | Compressed                           | Target |
| ---------------------------------------------------- | ------------------------------------ | ------ |
| Web, loads compiled templates                        | 142 KB with gzip, 118 KB with Brotli | 150 KB |
| Web, also reads template source                      | 161 KB with gzip, 133 KB with Brotli | 150 KB |
| Android arm64, C interface, loads compiled templates | 0.42 MB                              | 1 MB   |
| Android arm64, with the Kotlin interface             | 0.49 MB                              | 1 MB   |

The web build that also reads template source is slightly over the target with gzip, and under it with
Brotli. The one that only loads compiled templates, which is what an app should ship, passes both. The
existing Dart engine is smaller on the web: 76 KB for the build that loads compiled templates.

## Where the plan stands

The study set four conditions for going ahead.

| Condition                                                            | Result                                                                                                                                                              |
| -------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Pass Craft's conformance tests                                       | 685 of 691 pass. The other six use text that isn't valid Unicode, which Rust strings can't hold. See [testing](testing.md).                                         |
| An update under 2 ms and a first render under 8 ms, on slow devices  | Met on a server for the feed above. **Not measured on any device.**                                                                                                 |
| Under 1 MB on Android and 150 KB on the web, compressed              | Met, for the build that loads compiled templates.                                                                                                                   |
| The flight card in SwiftUI and Compose, through generated interfaces | Compose: drawn on a computer, not yet on Android. SwiftUI: the generated interface and the model are tested on Linux. **The views haven't been compiled on a Mac.** |

## What would change our mind

1. Slow devices missing the time targets by a lot, after subtree reuse is in.
2. Teams finding the Rust build too hard to live with in their app.
3. Watches, TVs and headsets leaving the scope. Then embedding Dart is simpler, because that engine
   already exists and is complete.
