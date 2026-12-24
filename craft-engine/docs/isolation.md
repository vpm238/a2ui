# Keeping templates apart

What stops a badly written or hostile template from reading what belongs to another one? Dart has
isolates and the web has WebAssembly instances, which give each program a memory of its own. Craft
doesn't need one for each template, because of what a template is.

## Why a separate memory isn't needed

A separate memory protects against code that can reach any address. A template has no such code. It
is data, which the engine reads and carries out, and the language has:

1. No pointers, no global variables, and no way to look up another component.
2. No way to run code of its own. It calls only the functions that your app registers.
3. No way to keep something in a place that another component reads.

So the engine decides on every read.

The engine itself is Rust without `unsafe` code in the core, so a strange template can't make it read the
wrong memory either.

| Way to separate              | Cost for each component             | Works in an iPhone app                         |
| ---------------------------- | ----------------------------------- | ---------------------------------------------- |
| Rules in the engine (chosen) | One lookup when it reads or sends   | Yes, the same everywhere                       |
| A WebAssembly instance       | Its own memory and engine           | Needs a web view, or an interpreter in the app |
| A Dart isolate               | Its own memory and a thread to call | Only in Flutter                                |
| A process                    | Several megabytes                   | No, iOS apps can't start their own             |

## What always holds

1. **Between surfaces, everything is separate.** Each open template has its own arguments, data, state
   and budget.
2. **Arguments and state are private to a component.** One component can't read those of another, not even
   of the one around it.
3. **A component can share on purpose.** What it passes as an argument, the other one can use. That
   includes a handler: whoever gets it can fire it, but can't see or change what it does.

## Limits for templates you don't trust

Without limits, every component in a surface can read all of `data`, send any event, and import any
library. Limit a library that comes from someone else:

```js
engine.limitLibrary('weather', {
  data: ['weather'], //         It can read data.weather, and nothing else in data.
  events: ['refresh'], //       It can send this event only.
  imports: ['core'], //         It can use these libraries only.
});
```

What isn't listed isn't allowed, so `limitLibrary('weather', {})` allows nothing. Set the limits before
you open a surface. They stay when the library is replaced.

A limited component inside someone else's screen also gets at most a tenth of the budget for a render. If it
does too much, an error takes its place and the rest of the screen still shows.

## Two hostile templates together

They can't meet. For one to pass something to the other, it must import it, and `imports` decides that.
They have no shared place to leave a note. The one way left is through your app: if an event of the
first changes `data` that the second may read, your app has passed it on.

The tests in `crates/craft-core/tests/surface.rs` try this with 13 attacks, two templates that
work together, and one that never stops working.

## What this doesn't protect against

1. **Your building blocks.** If a block loads an image from any address, a template can put what it may read
   into that address. Check addresses in the block, or leave the block out of the library that you let
   strangers import.
2. **Looks.** A template can draw something that looks like another part of your app. Show where it came
   from.
3. **Many greedy components.** Ten that each use up their tenth still use up the whole render. Give
   those their own surfaces.
4. **Generated code.** This is for templates. A script needs a real sandbox. The study in
   `research/craft_sandbox` covers that.
5. **A mistake in the engine.** All surfaces share the app's process. No outside security review has been done.
