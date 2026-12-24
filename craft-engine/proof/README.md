# Proof of trust isolates

A machine-checked proof about a model of the engine, and a test that the model and the engine do the same.
Read [Trust isolates](../docs/trust-isolates.md) first. Status: work in progress. Nobody but its author has reviewed it.

## What is proved

In the table, a guest is a library with permissions or none, one that isn't trusted.

| Theorem                              | In words                                                                                                                  |
| ------------------------------------ | ------------------------------------------------------------------------------------------------------------------------- |
| `guest_learns_nothing`               | Change any secret that a guest wasn't given: what the guest draws stays the same                                          |
| `guest_item_learns_nothing`          | The same for a row of a list                                                                                              |
| `guest_handler_learns_nothing`       | The same for what its handlers send                                                                                       |
| `guest_values_are_equal`             | The same for every text, number and list that it works out                                                                |
| `no_new_powers`                      | Whatever a guest makes can send only events it is allowed or was handed, and set only its own state or what it was handed |
| `firing_uses_only_its_powers`        | Firing a handler does nothing beyond the powers in it                                                                     |
| `sealed_handler_keeps_its_arguments` | A guest can add arguments to a finished handler that it was handed, but not change any                                    |
| `sealed_event_keeps_its_argument`    | The same for an event whose arguments are worked out when it fires, for each argument that doesn't read `event`           |

What a trusted template hands to a guest is given away. The theorems don't call that a leak.

## Check it

Install [Lean](https://lean-lang.org) and Rust, then run `./check.sh`. It builds the proof, looks for gaps, checks
it a second time, and compares the model with the engine on 60000 random cases.

To review it by hand, you don't need to follow the proofs. Lean does that. Read what it can't judge:

1. `Craft/Model.lean`: is this what the engine does?
2. `Agree` in `Craft/Secrecy.lean`: is this what a secret is?
3. `Only`, `Closed` and `PlainWorld` in `Craft/Integrity.lean`: is this what a power is?
4. The eight theorems themselves.

## The model and the engine

`crates/craft-core/examples/model_cases.rs` draws random templates with random permissions in the engine, fires
each handler and builds each row. `Main.lean` does the same in the model. On 152953 screens and 23556 steps,
nothing differed. We then broke a copy of the engine to see whether this notices, on 17058 screens:

| Taken out of the engine       | Screens that differ |
| ----------------------------- | ------------------- |
| Nothing                       | 0                   |
| The check on `data`           | 943                 |
| The check on events           | 324                 |
| Sealing of handed-on handlers | 10                  |

This is a test, not a proof. A difference that no random case hit can still exist.

## What it leaves out

1. How long the engine takes. The budgets that stop endless templates aren't in the model either.
2. Limits on size and depth, numbers with a fraction, and `theme`.
3. Functions that ask about the registry, such as `hasWidget`, and what a building block says of itself.
4. The texts of errors. The model has only their kinds.
5. Reading templates, and working out what changed on the screen.
6. The building blocks and functions of your app, Rust's compiler, and Lean's.
