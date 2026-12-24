# Testing, and what isn't done

## Run the tests

```sh
./check.sh               # everything this machine has the tools for
./check.sh rust web      # or some parts
```

## What the tests cover

| Part         | Tests                                                                                                                                                                            |
| ------------ | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Engine       | 691 conformance cases shared with the Dart engine, and tests of the parser, each function, patches and limits                                                                    |
| C interface  | Calls it as another language would, with host functions and bad input                                                                                                            |
| Command line | Compiling, and reporting mistakes with their line                                                                                                                                |
| Web          | The WebAssembly module in Node: patches, lists, memory growth, deep nesting. The DOM and React adapters in Chromium: clicks, typing, resizing, live reload, a list of 5,000 rows |
| Flutter      | Widget tests against the real engine                                                                                                                                             |
| Compose      | UI tests on the desktop, against the real engine                                                                                                                                 |
| React Native | The C++ binding in Hermes, React Native's JavaScript engine: patches, React, host functions, lists and garbage collection                                                        |
| SwiftUI      | The generated interface and the model behind the views, on Linux                                                                                                                 |

We also compared the Rust engine with the Dart one on random input: 1.1 million templates for the
parser, and 4.6 million calls of the built-in functions. The functions never differed. The parser
differs in two ways, both on purpose: it refuses escapes for half of a surrogate pair, and builders
in places where they could never work.

## Conformance cases that are skipped

1. Six cases use text with half of a surrogate pair, which isn't valid Unicode. Dart and JavaScript
   strings can hold it, and Rust strings can't. `crates/craft-core/tests/conformance.rs` names them.
2. The 42 cases of the `craft_a2ui_integration` suite test how Craft connects to A2UI. The prototype
   doesn't have that part.

## What isn't done

1. **Nothing has run on a phone, watch, TV or headset.** All timings are from an x86-64 Linux server.
2. The SwiftUI views haven't been compiled, because that takes a Mac.
3. The Compose adapter has only run on the desktop.
4. The engine expands unchanged parts of a template again on every update.
5. The React Native binding works in Hermes, but it isn't a package that an app can install. Lynx is
   [designed, not built](react-native-and-lynx.md).
6. There are nine building blocks, with a plain look. The original has more.
7. Accessibility, right-to-left text and dark mode have had no review.
8. No packages are published. You build from source.
