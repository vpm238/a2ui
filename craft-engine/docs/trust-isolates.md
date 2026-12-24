# Trust isolates

Every component made from a Craft template runs in its own **trust isolate**. It can use what it was given,
and nothing else. A template that is hostile or badly written can't read another one's state or data.

The name comes from Dart's isolates, which also share no state. Ours differ in one important way: they are
meant for templates that nobody trusts.

## The rules

1. **Nothing by default.** A template library may use nothing until your app trusts or limits it. It can't
   even show a text.
2. **Arguments and state are private.** They belong to one component on the screen. No other one can read
   them, not even one from the same library.
3. **`data`, events and imports need permission.** Your app names what each library may use.
4. **Sharing is always on purpose.** A component can use what another one passes it as an argument.
5. **A passed handler is sealed.** Whoever gets it can fire it and add arguments, but can't replace the
   ones it came with. If you pass `event "pay" {to: "alice"}`, no template can change `to`.
6. **Too much work fails alone.** A limited component gets at most a tenth of a render's budget. If it uses
   more, an error takes its place, and the rest of the screen still shows.
7. **Surfaces are separate.** Each template that your app opens has its own arguments, data, state and
   budget.

## Use them

```js
engine.trustLibrary('travel'); // Your own team wrote it. It may use everything.

engine.limitLibrary('weather', {
  data: ['weather'], //           It can read data.weather, and nothing else in data.
  events: ['refresh'], //         It can send this event only.
  imports: ['core'], //           It can use these libraries only.
});
```

Do this before you open a surface. Both belong to the name, and stay when the library is replaced. So
trust a name only if its templates always come from you.

## Why it can't leak

A template isn't a program. It is data that the engine reads, with no pointers, no global variables and
no code of its own. A value can reach it in five ways only, and the engine checks each one:

| A template reads                | What it gets                                       |
| ------------------------------- | -------------------------------------------------- |
| `args`                          | What the component around it passed                |
| `state`                         | Its own component's state                          |
| `data`                          | The keys that your app allowed                     |
| `media`                         | The size and kind of screen, the same for everyone |
| A function or another component | Only from libraries that your app allowed          |

Loop items and event values come from these. The list is complete because the engine handles every kind of
expression in one place, `eval_node` in `runtime.rs`, and Rust doesn't compile it if a kind is missing.

This is also [proved for a model of the engine](../proof/README.md), and we test that the model and the engine
do the same. The proof isn't reviewed by others yet, and its README lists what it leaves out.

## How we test it

An argument on paper can be wrong, so a test looks for leaks:

1. It makes a screen with secrets in the arguments, state, data and functions of trusted components.
2. It adds two random hostile templates that try to read, forge and pass on what they can. A third of the
   cases use compiled templates, some of them damaged.
3. It shows each screen three times with different secrets, and fires every handler.
4. If anything the templates show, send or report differs, one of them learned a secret.

| 1,500 random cases, of which 807 are valid | Screens that leaked |
| ------------------------------------------ | ------------------- |
| Without trust isolates                     | 306                 |
| With trust isolates                        | 0                   |

A longer run had 222,989 valid screens, no leak and no crash. We also removed each protection from the
engine, one at a time: sealing, the check on `data`, the check on events, and private state. The test
failed each time.

Run it yourself:

```sh
cargo test -p craft-core --test isolation -- --nocapture
CRAFT_CASES=100000 CRAFT_SEED=7 cargo test --release -p craft-core --test isolation
```

Testing found a real hole. A template that was given a `pay` handler could replace who gets the money. Rule
5 is the fix.

## Compared with Dart isolates

|                        | Dart isolate                                                                                                    | Trust isolate                                        |
| ---------------------- | --------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------- |
| Shares no state        | [Yes](https://dart.dev/language/concurrency)                                                                    | Yes                                                  |
| Talks by               | Messages, copied unless they can't change                                                                       | Arguments and events, which can't change             |
| Runs                   | Dart code                                                                                                       | Templates only                                       |
| Has permissions        | No. It can use files and the network                                                                            | Yes, and none by default                             |
| Limits work and memory | We found no limit for each isolate in the docs                                                                  | Yes, by steps and nodes                              |
| Runs at the same time  | Yes, that is its purpose                                                                                        | No. Components of a surface render one after another |
| Memory                 | [One heap for a group](https://github.com/dart-lang/sdk/blob/main/runtime/docs/README.md), which code can't see | One heap, which templates can't see                  |
| Works on the web       | [No](https://dart.dev/language/concurrency)                                                                     | Yes                                                  |

We found nothing in Dart's documentation that calls isolates a wall against hostile code.

## Why we didn't reuse something

We looked for a library that keeps untrusted templates apart inside one app, with a proof of it, and found none.
Most isolate running code. A template is data that our engine reads, so they have nothing to contain.

| Existing option                                  | Why not for each template                                                                                            |
| ------------------------------------------------ | -------------------------------------------------------------------------------------------------------------------- |
| WebAssembly runtimes, such as wasmi and Wasmtime | They contain running code. Each template would need an engine and memory of its own, and still a list of permissions |
| JavaScript isolates, such as V8's                | The same, and iOS apps can't ship V8 with its compiler                                                               |
| SES compartments                                 | They need JavaScript. They don't stop an endless loop                                                                |
| Operating system processes                       | The strongest wall, but iOS apps can't start their own at will                                                       |
| Policy engines, such as Cedar                    | They decide who may do what, but we need three lists of names. They wouldn't replace the checks in the engine        |

These came closest:

| Library                                                                                                    | What is missing                                                                                                         |
| ---------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------- |
| [Hardened JavaScript](https://hardenedjs.org)                                                              | It is for JavaScript. We found no proof, and [four published holes](https://github.com/endojs/endo/security/advisories) |
| [remedy-lua](https://docs.rs/remedy-lua)                                                                   | It keeps Lua scripts apart, so templates would have to be Lua. It has no proof                                          |
| [vWasm](https://github.com/secure-foundations/vWasm)                                                       | It has a proof that code stays in its own memory, but only for x86-64 Linux                                             |
| [Cocoon](https://github.com/PLaSSticity/Cocoon-implementation) and other Rust libraries that track secrets | They check Rust code when it is compiled, not templates that arrive later                                               |
| [cap-std](https://github.com/bytecodealliance/cap-std)                                                     | It says itself that it isn't a sandbox for untrusted code                                                               |

None of them would have stopped a template from changing a payment that it was handed. That happens in what
templates pass to each other, which such a library leaves to its user.

The idea is not ours. It is known as object capabilities: code can use only what it was handed. We reuse that,
and Rust, whose compiler rules out most memory mistakes. The checks themselves are small and sit where the
engine already looks up each name.

## What this doesn't protect against

No software can promise that it has no vulnerability. These are the limits we know of:

1. **A mistake in the engine or in a library it uses.** All templates share the app's process. The core
   has no `unsafe` code of its own, but nobody outside the project has reviewed it. Get a security review
   before you show strangers' templates to real users.
2. **Your building blocks and functions.** If a block loads an image from any address, a template can put what
   it may read into that address. Check addresses, or don't let strangers import that block.
3. **Input from a template.** Extra arguments of an event, and items that a template passes to a builder, can
   be anything. Name each argument that matters in the handler you pass, and check the rest.
4. **Libraries that you let strangers import.** Their components keep their own permissions. A stranger can place
   them and choose their arguments.
5. **Looks.** A template can draw something that looks like another part of your app.
6. **Time and budget.** Templates share the time of a render. Ten greedy ones can use up a screen's budget. A
   template could also guess how much work others did from whether it ran out itself. Use separate surfaces.
7. **Generated code.** Scripts need a separate process. See the study in `research/craft_sandbox`.
