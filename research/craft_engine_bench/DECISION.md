# Which runtime should the Craft engine use?

Status: proposal, 23 December 2026. Method and limits: [`README.md`](README.md). Raw timings: [`results/`](results/).

Update, 24 December 2026: the engine now exists in Rust, with adapters for the web, React, Flutter, Compose and SwiftUI. [What the prototype showed](../../craft-engine/docs/why-rust.md#did-the-prototype-keep-the-promise) has the results of the gates below. Nothing has run on a device yet.

## Recommendation

1. Build one engine core in Rust, with a small adapter per UI framework (Flutter, SwiftUI, Compose, web). Do not write an engine per platform.
2. Keep the existing Dart engine as the reference, and keep using it in Flutter, until the Rust core passes Craft's 733 conformance cases.
3. If a SwiftUI or Compose pilot on phones is needed sooner, embed the Dart engine. It works today without a rewrite.
4. Drop QuickJS, and Swift outside Apple platforms.

This depends on watches, TVs and headsets being in scope. If Craft will only ever run on phones and the web, embedding Dart is the better choice, because the engine already exists.

The Rust result comes from a 400-line test engine, not from a port of Craft. The gates at the end of this document must pass before the team commits.

## The two choices

The UI is native in both: Compose draws on Android, SwiftUI on Apple platforms, the DOM on the web, and widgets in Flutter. The question is only about the engine underneath, which turns a template, data and a media context into a tree of native building blocks.

A. All native: write the engine in Kotlin, Swift, TypeScript and Dart. This is the baseline, and we know it works.

B. One shared engine: write it once, and call it from every platform.

| Question                          | A. All native                                                 | B. Shared Rust core                          |
| --------------------------------- | ------------------------------------------------------------- | -------------------------------------------- |
| Speed of the test engine          | fast enough everywhere                                        | fast enough everywhere                       |
| Size of the test engine           | 13 KB of Android bytecode, 46 KB of Swift, 2 KB of JavaScript | 188 KB on Android, 30 KB on the web          |
| Debugging and hiring              | each team's usual language and tools                          | a second language and its build in every app |
| Code to write now                 | about 7,900 lines in each of three more languages             | about 7,900 lines once, plus bindings        |
| Every later feature, fix or limit | four times, kept equal by the conformance suite               | once                                         |
| Untrusted templates               | four decoders and limit checkers to review                    | one                                          |

The Swift figure comes from an Android build without the Swift runtime, which Apple platforms already include.

Speed does not decide between them. A is smaller and simpler to debug. B wins on upkeep and on having one implementation of the security limits. A is the better choice if Craft's language will be stable soon, or if fewer than three platforms are planned. Craft's own status page says the language, formats and APIs will change, so B is the recommendation.

## Candidates for the shared engine

Each language was tested as the one language for every platform. Swift on Android, for example, is in the table for that reason only.

| Option                  | One codebase | Watch, TV, headset                                | Added to an Android app (arm64, compressed) | Speed against Dart   | Work left                        |
| ----------------------- | ------------ | ------------------------------------------------- | ------------------------------------------- | -------------------- | -------------------------------- |
| Rust core               | yes          | compiles for watchOS, tvOS, visionOS and Wear OS  | 0.19 MB, test engine                        | 0.5 to 1.4x the time | port about 7,900 lines           |
| C++ core                | yes          | same reach, not compiled for Apple here           | 0.21 MB, test engine                        | 0.7 to 1.2x          | same port, without memory safety |
| Embedded Dart           | yes          | Wear OS only; Apple's are not listed as supported | 2.7 MB, whole Craft engine                  | 1x                   | packaging; unstable format       |
| Kotlin Multiplatform    | mostly       | no visionOS; 64-bit watchOS has the lowest tier   | 0.01 MB, test engine                        | 1.3 to 2x on Native  | full port, plus a Flutter bridge |
| Swift on every platform | yes          | all of Apple's                                    | 2.4 MB for the runtime core alone           | 2 to 3.3x            | full port                        |
| QuickJS                 | yes          | portable C                                        | 0.46 MB, plus the bundle                    | 18 to 98x            | none, but too slow               |

Speed compares mount, update and resize. A value of 2x means twice as slow. Timings vary by about a third between runs, so treat differences below 1.5x as equal.

## The claims, tested

### "C++ on the web means a bigger bundle and memory quirks"

The size claim is true for C++ but small. The same test engine is 68 to 73 KB compressed in C++, 30 KB in Rust, 18 KB in Dart and 2 KB in JavaScript. The extra size comes from the C++ standard library. The whole existing Craft engine, without its text parser, is 76 KB as Dart Wasm.

The memory problem is real and already solved. The app holds one handle per surface, and everything else stays inside the core. When 1,000 surfaces were dropped without being disposed of, Wasm memory reached 392 MB in C++ (373 MB in Rust). With a finalizer on the handle it stayed at 16 MB (9 MB in Rust). Memory did not grow over 20,000 renders of one surface.

The tools that generate bindings include that finalizer. [wasm-bindgen](https://github.com/wasm-bindgen/wasm-bindgen/blob/main/guide/src/reference/weak-references.md) uses `FinalizationRegistry` by default, Emscripten's Embind uses it when present, and [UniFFI](https://github.com/mozilla/uniffi-rs) generates `deinit` for Swift and a `Cleaner` for Kotlin. Finalizers run late, so the adapters should also free the handle when a view is removed.

### "QuickJS is 10x slower than Dart"

It is slower than that. The real Craft engine, compiled from the same Dart source, took 70 to 98 times as long in QuickJS as in native Dart. Mounting five flight cards took 44 ms against 0.6 ms, and a 60 Hz frame is 16.7 ms. JavaScript written by hand for the test engine narrows the gap to 18 to 50 times.

V8 without its JIT, which is closer to what iOS allows inside an app, was 9 to 19 times slower than Dart on the test engine.

### "QuickJS doesn't compile to Wasm, and JavaScript is hard to isolate on the web"

QuickJS does compile to Wasm ([quickjs-emscripten](https://www.npmjs.com/package/quickjs-emscripten)). Isolation is not needed: Craft templates are data, and the engine is the app's own code, so it can run in the page and be called synchronously. Calling into C++ or Rust Wasm is also synchronous and took about 3 ns.

### "Provide a lightweight embeddable Dart runtime"

This works. A C++ program with no Flutter in it loaded the unmodified Craft engine and called it synchronously on its own thread. Starting the runtime took 2 ms, and the first screen of five cards took 2.2 ms. A call from C++ into Dart took 56 ns. Resident memory grew by 7 MB.

There are four problems.

1. The Dart SDK ships no prebuilt runtime for this. We built it from source. Its [README](https://github.com/dart-lang/sdk/tree/main/runtime/engine) says it is not meant to be a full API, and the [samples](https://github.com/dart-lang/sdk/tree/main/samples/embedder) say the snapshot format is unstable.
2. The library is 5.4 MB on arm64 Android and 3.6 MB on 32-bit, before compression. It includes `dart:io` and BoringSSL, which Craft does not use, so a smaller build may be possible. We did not try one.
3. Dart's [supported architectures](https://github.com/dart-lang/sdk/blob/main/runtime/docs/supported-architectures.md) do not include watchOS, tvOS or visionOS.
4. A Flutter app would not need it, but a SwiftUI or Compose app that already embeds Flutter would carry two Dart runtimes.

### "All native is the solution we know works"

It does, and this repository shows what it costs. A2UI already works that way, with four cores in TypeScript, Dart, Swift and Python that share a conformance suite. Of the 413 commits that touched a core, 324 (78%) touched only one. Of the 144 commits titled as fixes, 120 did. Some of that is work only one language needs, but most fixes were made in one place while three other cores existed.

## Why Rust over C++

Both reach every device and are as fast as Dart or faster. Rust is the better fit for three reasons.

1. Craft treats templates as untrusted input. A decoding mistake in safe Rust stops the program or returns an error, while in C++ it can corrupt memory.
2. It was less than half the size on the web.
3. UniFFI and wasm-bindgen generate the Swift, Kotlin and JavaScript bindings.

The older 32-bit watchOS target (arm64_32, Series 4 to 8) is Tier 3 in Rust, so it needs a nightly toolchain. We did not build it.

Sharing native code has failed elsewhere. [Dropbox](https://dropbox.tech/mobile/the-not-so-hidden-cost-of-sharing-code-between-ios-and-android) stopped sharing C++ in 2019 because tooling, debugging and hiring cost more than writing code twice. Craft shares less: a pure function from templates, data and media to a tree, with no networking, storage or threads.

## What still has to be written per platform

Native look and feel comes from the adapter and the building blocks, which every option needs. In Flutter today the adapter is about 650 lines and the building blocks are about 2,200.

The adapter should receive one buffer of changes per frame. A mount of ten cards issued 775 commands, so one call per change would cross the language boundary 775 times instead of once.

Parse templates before they ship. The text parser is 2,800 of the engine's 10,700 lines, and a device that receives binary templates does not need it. This also cuts the port to about 7,900 lines.

## Gates before committing

1. Port binary decoding, evaluation and expansion to Rust, and pass the `craft_binary_format`, `craft_functions`, `craft_runtime` and `craft_media_context` suites.
2. Time that port and embedded Dart on a low-end Android phone, a 32-bit Wear OS watch, an iPhone and an Apple Watch. Target: an update under 2 ms and a mount under 8 ms.
3. Keep the full core under 1 MB compressed on Android and 150 KB compressed on the web.
4. Render the flight card in SwiftUI and Compose through generated bindings, with no visible delay from the engine.

If gate 1 or 3 fails, embed Dart on phones and revisit watches separately.

## Not tested

1. Any physical device, simulator or emulator. Everything was timed on an x86-64 Linux server.
2. Running anything on Apple platforms. The Rust core was compiled for iOS, watchOS, tvOS and visionOS but not run.
3. Rendering. These numbers cover the engine only.
4. App review. Apple's [guideline 2.5.2](https://developer.apple.com/app-store/review/guidelines/) restricts downloaded code and does not define declarative UI data.
