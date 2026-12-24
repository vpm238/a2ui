# Can an existing library replace trust isolates?

Status: 24 December 2026. Timings are from one x86-64 Linux server, not a phone.

## The answer

Not without giving something up. The one real alternative is [Luau](https://github.com/luau-lang/luau), and it would replace Craft's evaluator, not only the isolates. We keep the Rust engine because its checks are few, templates stay data, and no C++ reads them. If Craft's own language is dropped one day, start with Luau.

With every option, we would still decide and check who may read which data.

## What we ran

A first render of 20 flight cards. Each program is in this folder. The Rust and WebAssembly rows give the same patches. Luau and JavaScript only build their objects, without comparing or writing JSON, so their numbers are too kind. They are also medians of warm runs.

| Setup                                                 | Milliseconds |
| ----------------------------------------------------- | ------------ |
| Rust engine with trust isolates                       | 0.9          |
| Luau, one VM                                          | 0.4          |
| Rust engine, one per author, 3 authors                | 1.1          |
| Engine in wasmi, an instance per author, ready ahead  | 9.5          |
| Engine in wasmi, an instance per card, ready ahead    | 16.3         |
| Engine in Pulley, an instance per author, ready ahead | 20.7         |
| Engine in Pulley, an instance per card, ready ahead   | 34.2         |
| Hardened JavaScript in V8                             | 0.05         |
| Hardened JavaScript in V8, interpreter only           | 0.3          |
| Hardened JavaScript in QuickJS                        | 1.1 to 1.4   |

The engine was built for speed here. Each WebAssembly instance takes 1.2 MB of memory.

Hardened JavaScript also has a cost at the start: `lockdown()` took 30 to 50 ms, once for each start of the app, and its library is 49 KB with gzip. A new compartment took 0.02 ms in V8 and 0.1 ms in QuickJS. Hardening each card's output, which it needs before one author passes it to another, raised the 20 cards to 1 ms in V8, 1.8 ms without its compiler and 5 ms in QuickJS. Only an app's web view can compile JavaScript on an iPhone, so the interpreter rows are the ones to compare there.

A separate QuickJS for each author, which shares nothing, took 0.27 ms to start and 95 KB. Hardened JavaScript saves little next to that, so logic that never shares objects doesn't need it.

In both, a payment passed as a closure stayed right, and one passed as plain data was changed. Freezing the data didn't help: the attacker copied it and changed the copy.

In Luau, a payment passed as a closure still went to the right person. A payment passed as a table was changed. Another template's globals were out of reach once `getfenv` was removed.

## What we read

| Option                                                                                                         | What it proves or isolates                                                                         | Why it doesn't fit                                                                                           |
| -------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------ |
| [vWasm](https://github.com/secure-foundations/vWasm)                                                           | Compiled code stays in its own memory. `Compiler.Sandbox.fst` assumes several steps with `admit()` | It emits x86-64 code. iPhone apps can't generate code, and it says nothing about data passed between authors |
| [rWasm](https://github.com/secure-foundations/rWasm)                                                           | Safe Rust made from Wasm. The argument is informal                                                 | Needs the Rust compiler for each module                                                                      |
| [WaVe](https://cseweb.ucsd.edu/~dstefan/pubs/johnson:2023:wave.pdf)                                            | A verified layer for system calls                                                                  | Templates make no system calls                                                                               |
| [Iris-Wasm](https://cs.au.dk/~birke/papers/iris-wasm.pdf), [Iris-MSWasm](https://github.com/logsem/MSWasm)     | A module's invariants survive hostile neighbours, for a model of the language                      | "We prove integrity, but not confidentiality" (MSWasm, section 1.2). There is no runtime to ship             |
| [SecWasm](https://www.cse.chalmers.se/research/group/security/secwasm/SecWasm-full.pdf)                        | The right kind of property: secrets don't affect outputs                                           | On paper only, without an implementation                                                                     |
| [Wasmtime](https://github.com/bytecodealliance/wasmtime) resource handles                                      | Only the component that made a handle can open it                                                  | We found no proof. iOS and Android have its lowest support level. Needs an instance per author               |
| [Cedar](https://github.com/cedar-policy/cedar)                                                                 | Lean proofs that deny is the default                                                               | It only answers whether something is allowed. 506 KB with gzip                                               |
| [Hardened JavaScript](https://github.com/endojs/endo)                                                          | JavaScript with separate globals and closures                                                      | Needs a JavaScript engine in every app. Four advisories, and no proof of its code                            |
| [capnp-rpc](https://github.com/capnproto/capnproto-rust)                                                       | Opaque references to objects                                                                       | The holder still chooses the arguments. A private Rust type does the same with less                          |
| [Carapace](https://github.com/PLaSSticity/Carapace-implementation), [Cocoon](https://arxiv.org/pdf/2311.00097) | Labels on values in Rust code                                                                      | They check code we write, not templates that arrive. No proof, and an old nightly Rust                       |
| [RedLeaf](https://www.usenix.org/system/files/osdi20-narayanan_vikram.pdf)                                     | Separate heaps for compiled Rust                                                                   | An operating system for signed, compiled code                                                                |

We rebuilt none of these proofs, and read most proof files only in part. We didn't build Luau or Wasmtime for a phone.

## What we took from it

1. `isolation.rs` now tests that a compiled template can't read the list items of the template that placed it.
2. For another round of proof, SecWasm's theorem 1 and Iris-MSWasm's section 4 are the statements to compare ours with.

## Run it

```sh
rustup target add wasm32-unknown-unknown
(cd craft-engine && CARGO_PROFILE_RELEASE_OPT_LEVEL=3 cargo build --release -p craft-ffi --target wasm32-unknown-unknown)
(cd research/craft_isolation/wasm_instances && cargo run --release -- ../../../craft-engine/target/wasm32-unknown-unknown/release/craft.wasm)
(cd research/craft_isolation/luau && cargo run --release)
(cd research/craft_isolation/hardened_js && npm install && npm run bench)
```
