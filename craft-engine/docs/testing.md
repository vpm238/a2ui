# Testing, and what isn't done

## Run the tests

```sh
./check.sh               # everything this machine has the tools for
./check.sh rust web      # or some parts
```

## What the tests cover

| Part           | Tests                                                                                                                                                                            |
| -------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Engine         | 691 conformance cases shared with the Dart engine, and tests of the parser, each function, patches and limits                                                                    |
| C interface    | Calls it as another language would, with host functions and bad input                                                                                                            |
| Command line   | Compiling, and reporting mistakes with their line                                                                                                                                |
| Web            | The WebAssembly module in Node: patches, lists, memory growth, deep nesting. The DOM and React adapters in Chromium: clicks, typing, resizing, live reload, a list of 5,000 rows |
| Flutter        | Widget tests against the real engine                                                                                                                                             |
| Compose        | UI tests on the desktop, against the real engine                                                                                                                                 |
| React Native   | The C++ binding in Hermes, React Native's JavaScript engine: patches, React, host functions, lists and garbage collection                                                        |
| Lynx           | The sample app in Lynx's web runtime in Chromium: taps, typing, a list, and that only changed views update. The engine against a module that answers late                        |
| Trust isolates | Random hostile templates on screens with different secrets, and attacks by hand. Without trust isolates, the same test finds leaks                                               |
| Proof          | `proof/check.sh` checks a proof about a model of the engine, and compares the two on random templates                                                                            |
| SwiftUI        | The generated interface and the model behind the views, on Linux                                                                                                                 |

We also compared the Rust engine with the Dart one on random input: 1.1 million templates for the
parser, and 4.6 million calls of the built-in functions. The functions never differed. The parser
differs in two ways, both on purpose: it refuses escapes for half of a surrogate pair, and builders
in places where they could never work.

### Lynx on Android, by hand

We ran the sample app in an Android 10 emulator, once as an app for `x86_64` and once for `x86`. We checked
the card, its details, a change from the app, the counter, typing and scrolling the list. There is no
automated test for this yet. It found one bug that the browser tests couldn't: Lynx on Android has two kinds
of promise. On `x86_64` the icon is missing, because Lynx's package for `<svg>` has no library for it.

## Conformance cases that are skipped

1. Six cases use text with half of a surrogate pair, which isn't valid Unicode. Dart and JavaScript
   strings can hold it, and Rust strings can't. `crates/craft-core/tests/conformance.rs` names them.
2. The 42 cases of the `craft_a2ui_integration` suite test how Craft connects to A2UI. The prototype
   doesn't have that part.

## What isn't done

1. **Nothing has run on a real phone, watch, TV or headset.** The Lynx sample ran in an Android emulator. All timings are from an x86-64 Linux server.
2. The SwiftUI views haven't been compiled, because that takes a Mac.
3. The Compose adapter has only run on the desktop.
4. The engine expands unchanged parts of a template again on every update.
5. The React Native binding works in Hermes, and the Lynx one in an Android emulator. Neither is
   [a package that an app can install](react-native-and-lynx.md).
6. The Lynx module for iOS has only been type-checked, on Linux and without Lynx's own headers.
7. There are nine building blocks, with a plain look. The original has more.
8. Accessibility, right-to-left text and dark mode have had no review.
9. No packages are published. You build from source.
