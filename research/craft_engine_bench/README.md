# Craft engine runtime bake-off

Which language and runtime should the Craft engine use, so that Flutter, SwiftUI, Jetpack Compose and web apps can all
run it, on phones, watches, TVs and glasses? This directory measures the candidates. The findings and the recommendation
are in [`DECISION.md`](DECISION.md).

[Craft](https://github.com/a2ui-project/labs/tree/main/craft) already has an engine: `a2ui_craft`, written in Dart with
no Flutter dependency.

## What is measured

There are two workloads.

1. `craft_real/` runs the existing Craft engine, unmodified, on its example app's flight card, 5 or 50 times in a list.
   One Dart source is compiled to native code, JavaScript and Wasm. The JavaScript also runs in QuickJS, so the
   comparison between Dart and QuickJS uses the same code on both sides. `hosts/embed_dart.cc` embeds the native build in
   a C++ program that has no Dart or Flutter in it, and calls it synchronously.
2. `engines/` holds a small engine written for this comparison and ported by hand to JavaScript, Dart, C++, Rust, Swift
   and Kotlin. It decodes a binary template, expands it against data and a media context, compares the result with the
   previous tree, and writes a buffer of create, set, insert and remove commands. It is about 400 lines per language. It
   lacks most of Craft: functions, limits, local state, handlers and reuse of unchanged subtrees.

Every port must produce the same bytes. `summarize.mjs` compares a hash of the command buffer after a mount, an update
and a resize, and fails if any port differs.

| Column            | Operation                                                                |
| ----------------- | ------------------------------------------------------------------------ |
| `first`           | the first load and render in a new process, before any warm-up           |
| `decode` / `load` | decoding the templates (the mini engine also decodes the data)           |
| `mount`           | building the whole screen (`craft_real` also loads the templates)        |
| `update`          | one item changes                                                         |
| `resize`          | the media context changes from phone to tablet, which changes the layout |

## Running it

```bash
export OUT=/tmp/craft_bench DART=... CRAFT=... QUICKJS=... # run.sh lists every variable
./run.sh build
./run.sh time
```

A candidate is skipped when its toolchain is not set. `run.sh time` runs one process at a time and writes `results/`.

`embed_dart` needs a Dart SDK source checkout at the version of `$DART`, built with
`tools/build.py --mode product --arch x64 runtime/engine:dart_engine_aot_shared`.

`hosts/wasm_memory.mjs` drops 1,000 surfaces without disposing of them, with and without a finalizer.

## Mini engine wire format

Integers are LEB128 varints. A file starts with a string table: a count, then a length and UTF-8 bytes for each string.
Strings are referred to by index.

1. Values and expressions start with a tag: 0 null, 1 false, 2 true, 3 zigzag integer, 4 string, 5 double, 6 data path,
   7 loop variable path, 8 media field, 9 binary operator, 10 conditional, 11 concatenation, 12 argument, 13 list,
   14 map.
2. Nodes start with a tag: 0 primitive, 1 template call, 2 condition, 3 loop.
3. Commands start with a tag: 1 create, 2 set, 3 insert, 4 remove.

`fixtures/build_fixture.mjs` writes the fixtures.

## Limits of these results

1. Everything ran on one x86-64 Linux server. Ratios between candidates carry over to phones better than the times do.
   No phone, watch, TV or headset was used.
2. Kotlin on the JVM ran on HotSpot, which optimizes more than Android's ART does.
3. The ports are idiomatic code, not tuned code. C++ uses `shared_ptr` and one allocation per value, for example.
4. The mini engine shows how languages compare. It does not show how large or how fast a full port of Craft would be.
5. Android sizes are stripped arm64 libraries. "Compressed" is `gzip -9`, close to what a store download adds.
