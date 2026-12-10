# Snap-on speed: extending the A2UI Agent SDK, starting with decision models

_Draft for the Google Developers Blog. Before publishing, check the items in [the fact-check list](gtm-plan.md#fact-check-before-publishing)._

Last month we shipped [swappable inference formats](https://developers.googleblog.com/fast-reliable-a2ui/) in the A2UI Agent SDKs. You pick how your model writes UI (Express, Direct JSON, and others) with one argument, and the SDK compiles it into standard A2UI messages. In the same post we showed that a _decision model_ could build A2UI screens too, using [jev2ui](https://github.com/dglazkov/jev2ui) (hosted as [Apparite](https://apparite.cnfg.ai/)) as the example.

Since then, two things have come up in nearly every conversation we've had with teams building on A2UI:

- **There are many ways to use a decision model in a UI agent.** Routing, binding tool output, switching parts of a template on and off, checking a button press. People asked for libraries and guidance, not one fixed recipe.
- **People have their own extensions to share.** Inference formats for a domain, catalog transformers for an industry, validators for a company's rules. They wanted a supported way to publish them without forking the SDK.

So we're doing two things today:

1. **The A2UI Agent SDK is now extensible through public interfaces.** You can write a new inference format, transform a catalog before it reaches the model, load catalogs from your own service, or validate messages from your own loop, all without importing SDK internals. The [How to Extend the A2UI Agent SDK](https://a2ui.org/guides/extending-the-agent-sdk/) guide covers each one.
2. **We're using those interfaces for the first extension package, [`a2ui-agent-experimental`](https://pypi.org/project/a2ui-agent-experimental/).** It's a toolkit of decision-model strategies for experimenting with faster agent UIs.

Try the experimental package, enjoy the speed, and tell us how it goes.

## Decision models, explained like you're five

Imagine your app has two helpers.

The first is the **Storyteller**. That's your big language model. Ask it anything and it writes you an answer, one word at a time. It's brilliant, but writing takes time, and if you ask it to build a screen it has to write out every button and label, piece by piece.

The second is the **Quick Helper**. That's a decision model. It can't write stories at all. It can only play a game like twenty questions, with three kinds of answers:

- **Thumbs up or down** ("Does this message need a calendar?" Yes, 94% sure.)
- **Point at one** ("Is this meeting in person, on video, or by phone?" In person, 83% sure.)
- **Rate it** ("How urgent is this, from 1 to 5?" Mostly a 4.)

Two things make the Quick Helper fast. It hears all your questions at once and answers them together, in one go. And because it only points and nods, it never writes anything out. In our early experiments, a batch of layout questions came back in roughly 100 to 250 milliseconds. A big model writing the same screen out in full took several seconds.

The Quick Helper also tells you **how sure it is**. That's the secret to using it safely. When it's sure, you go ahead. When it isn't, you hand the job back to the Storyteller. You set the line between the two, like a bravery dial.

Here's the whole idea in code. You ask named questions, and you get answers with probabilities:

```python
from a2ui.experimental.decision import ask, choice, yes_no

answers = await ask(
    decision_model,
    "schedule lunch with Priya on Thursday near the office",
    needs_calendar=yes_no("Does the user want to put something on a calendar?"),
    meeting_kind=choice("What kind of meeting is this?", ["in_person", "video", "phone"]),
)

answers.needs_calendar.yes                          # 0.93
answers.meeting_kind.pick(min_probability=0.7)      # "in_person", or None if unsure
```

`decision_model` is any async function that takes a `DecisionBatch` and returns answers. You can back it with a decision model such as [Jev](https://docs.typesafe.ai/) from TypeSafe, a small classifier, or an adapter that reads token probabilities from a regular LLM. For tests, `MockDecisionModel` gives scripted answers with no network calls. We call it Pretend Mode.

## The toy box: five bricks you can use today

Each strategy in `a2ui.experimental.decision` is a brick. A brick snaps onto one spot in an agent turn and takes one job off the big model. You can use one brick, or snap several together.

### The Gatekeeper: "Do we even need the toy chest?"

_Module: `cascade`. Class: `DecisionCascadeRouter`._

Your app has a toy chest of forty UI components. Most agents dump the whole chest on the floor every turn by putting the entire catalog in the prompt, even when the user asked a question that only needs a sentence back.

The Gatekeeper looks at the request first and answers three questions in one batch:

- Does this turn need a UI at all, or is text better?
- Does one of your ready-made templates fit?
- If the big model has to build something new, which components will it actually need?

"What's the baggage fee?" gets plain text, and the chest stays closed. "Show my flight status" gets a ready-made template, with no big-model UI call. "Build me a packing checklist with a weather card" goes to the big model with only the handful of components it needs. You can also give it a latency budget: on a tight budget it only picks a template or plain text.

```python
from a2ui.experimental.decision.cascade import CascadeTier, DecisionCascadeRouter

router = DecisionCascadeRouter(decision_model, templates=my_templates)
route = await router.route(user_message, catalogs, latency_budget_ms=300)

if route.tier is CascadeTier.TEXT_ONLY:
    ...  # answer in prose, no UI prompt at all
elif route.tier is CascadeTier.TEMPLATE:
    ...  # render route.template directly
else:
    ...  # call your LLM with route.catalogs, already pruned
```

### The Shape Sorter: "Star block, star hole"

_Module: `binder`. Class: `ToolPointerBinder`._

When a tool returns JSON (a weather API, an order lookup, an MCP server), the usual path is to hand that JSON to the big model and ask it to write a UI around it. The model reads every field and copies it back out, which is slow.

The Shape Sorter skips that step. It looks at the shape of each field (this is a date, this is a price, this is a list of names) and drops each one into the matching slot on one of your registered targets: an Express template, a Python `@macro` component, or a Client-Side Template. It picks the target and fills every slot in one decision batch.

It also has a **secret trash can**. Fields that look like `apiKey`, `token`, or `password` are removed before any model or screen sees them. If nothing fits, it says so instead of forcing a broken layout.

### The Dollhouse: "Same house, flip the light switches"

_Module: `gated`. Class: `GatedTemplateEvaluator`._

Sometimes your designer has built the exact card they want, and the AI shouldn't move any walls. An order-status card always has the same header and item list, but a refund banner should only appear when the order is late, and the tracking area is either a small badge or a full timeline.

You mark those parts of an ordinary A2UI v1.0 template with switches: `a2ui_gate` for on or off, and `a2ui_variant` for one of several options. The Dollhouse flips every switch in one batch and removes the unused parts before anything is sent. The base template stays valid A2UI on its own, so your design stays yours.

### The Pop-up Book: "Just talk, and pop up a card when it helps"

_Module: `prose`. Class: `ProseSurfaceUpgrader`._

You might already have a chat agent that answers in plain text, with no A2UI in its prompt. The Pop-up Book sits after it and reads each answer. Most answers stay as text. When an answer contains something structured, such as an order summary or a ski report, it picks a card, pulls the values out of the text, checks that each value really appears in the answer, and pops up the card beside it.

If any required value can't be found with confidence, it does nothing and the text stays as it is. A missing card is better than a wrong one.

### Ask a Grown-up: "Check before you push the big red button"

_Module: `rpc`. Function: `build_predicate_agent_functions`._

Some buttons are risky: "Approve refund", "Delete cluster", "Send $1,000". A2UI v1.0 lets a button call a function on the agent before it acts. Ask a Grown-up turns a yes/no question that lives on your server ("Does this refund request describe a real defect?") into one of those functions. The client sends only the input. The question text, the model, and the rules stay on the server.

It answers in a fraction of a second, without a full big-model turn, and comes with input length limits, timeouts, and a per-session rate limiter so a noisy client can't run up your bill.

### Two extra knobs

- **The bravery dial.** Every answer has a probability. `answer.pick(min_probability=0.8)` returns `None` when the helper isn't sure enough, and your code falls back. Turn the dial up for risky screens and down for low-stakes ones.
- **Pretend Mode.** `MockDecisionModel(scripted_answers={...})` answers from a script. Use it in unit tests and CI with zero network calls.

### Which brick do I pick?

| If you're thinking...                                           | Reach for            |
| :-------------------------------------------------------------- | :------------------- |
| "My agent draws UIs for questions that only need a sentence."   | Gatekeeper           |
| "My UI prompt is huge because my catalog is huge."              | Gatekeeper (pruning) |
| "My tools return JSON and I'm tired of writing glue code."      | Shape Sorter         |
| "My designer wants a fixed layout, with parts shown or hidden." | Dollhouse            |
| "I have a plain chatbot and want a nice card once in a while."  | Pop-up Book          |
| "I need a cheap, fast check before a risky action."             | Ask a Grown-up       |

## They add up

Here's the most important idea in this post: **these strategies aren't competitors.** Each brick sits at a different spot in a turn, so you can use all of them at once.

![One agent turn drawn as a toy train track. Six bricks sit at six stops: Guess-ahead while you type, Gatekeeper before the big model, Shape sorter when a tool answers, Dollhouse while building the screen, Pop-up book after the answer, and Ask a grown-up on click. Below, a staircase shows the big model's jobs dropping from five to zero as bricks are added.](additive-bricks.svg)

Follow one turn of a travel assistant through the track:

1. The user asks, "Is my Friday flight still on time, and can I get a window seat?" The **Gatekeeper** decides this needs a UI and that the `flight_status` template fits. No catalog goes into any prompt.
2. The agent calls its flight-status tool. The **Shape Sorter** drops the gate, departure time, and seat map into the template's slots. The airline API key never reaches the screen.
3. The template has a delay banner and a seat-picker region. The **Dollhouse** turns the banner off (the flight is on time) and the seat picker on.
4. The big model writes one friendly sentence. The **Pop-up Book** sees that the sentence mentions a lounge pass, and adds a small lounge card beside it.
5. The user taps "Pay $45 for seat 14A". **Ask a Grown-up** checks on the server that the fare rules allow the change, then the payment goes ahead.

Every step that a brick handled is a step the big model didn't have to write out. Leave out any brick and the others still work. Add one and the turn gets lighter.

## The art of the possible: typeahead UI

The bricks above work on a finished message. But a decision model is fast enough to run on a message that isn't finished yet.

Picture typing into a chat box:

> Schedule lunch with Priya tomorrow near my design review

- After "Schedule", a faint "New event" card appears.
- After "with Priya", two contacts match. The helper picks Priya Shah from your design team, the one you meet most often, and shows Priya Raman as a one-tap alternative.
- After "tomorrow", your calendar for tomorrow slides in, with your 11:30 design review at the Pier 57 office.
- After "lunch", the helper decides this is in person, which means travel. It ranks nearby restaurants by the earliest table you can reach on foot after the review ends: Luna Noodle Bar, 6 minutes away, table at 12:45. The suggested time fills itself in.
- Change "lunch" to "a video call" and the restaurants disappear. The suggestion moves to 12:35, right after the review, with no travel time.
- Press "Send invite". If Priya is outside your company, a server check asks before sharing the meeting place.

By the time you finish the sentence, the screen is already built, and the big model was never called. Each card came from a yes/no or pick-one question with a confidence score.

[**Try the typeahead UI illustration →**](typeahead-demo.html) It also has a "split a bill" example and an interactive version of the brick track. The illustration uses scripted answers, not a live model. It shows what we're exploring, not a shipped feature.

We think typing is just the start: filling an expense report from a receipt photo, picking the next step in a multi-step form, keeping a live dashboard's most urgent panel on top. Typeahead UI isn't in the package yet. It's an idea we're sharing early, and it will only get faster as decision models improve.

## Get started in five minutes

**1. Install the package.** It depends only on `a2ui-core` and `a2ui-agent-sdk`. There's no dependency on a model provider or agent framework.

```bash
pip install a2ui-agent-experimental
```

**2. Run something in Pretend Mode.** This script runs offline with scripted answers:

```python
import asyncio

from a2ui.core.basic_catalog import BasicCatalog
from a2ui.experimental.decision import ExpressSurfaceSpec, MockDecisionModel, ask, choice, yes_no
from a2ui.experimental.decision.cascade import DecisionCascadeRouter

model = MockDecisionModel(
    scripted_answers={
        "needs_calendar": 0.93,
        "meeting_kind": ("in_person", 0.81),
        "gate:needs_ui": 0.91,
        "route:template": ("meeting_card", 0.88),
    }
)


async def main() -> None:
    draft = "schedule lunch with Priya on Thursday near the office"

    answers = await ask(
        model,
        draft,
        needs_calendar=yes_no("Does the user want to put something on a calendar?"),
        meeting_kind=choice("What kind of meeting is this?", ["in_person", "video", "phone"]),
    )
    print(answers.needs_calendar.yes, answers.meeting_kind.pick(min_probability=0.7))

    router = DecisionCascadeRouter(
        model,
        templates=[
            ExpressSurfaceSpec(
                id="meeting_card",
                description="Propose a meeting time, place, and attendees",
                dsl='surface "main" { root = Text("Lunch with Priya") }',
            ),
        ],
    )
    route = await router.route(draft, [BasicCatalog("v1.0")], latency_budget_ms=300)
    print(route.tier.value, route.template_id)


asyncio.run(main())
```

Every entry point is marked experimental and prints a warning. Set `A2UI_SUPPRESS_EXPERIMENTAL_FEATURE_WARNINGS=1` to silence it.

**3. Play with all five bricks.** The [decision playground](https://github.com/a2ui-project/a2ui/tree/main/samples/agent/adk/decision_playground) sample runs every brick with a step-by-step inspector that shows each question and probability. Start it with `./run.sh mock` to run offline with no API keys, then switch to a real decision backend when you're ready.

**4. Plug in your own decision model.** A backend is one async function:

```python
from collections.abc import Sequence

from a2ui.experimental.decision import DecisionAnswer, DecisionBatch


async def my_decision_model(batch: DecisionBatch) -> Sequence[DecisionAnswer]:
    ...  # send batch.questions to your decision model, return one answer per question
```

**5. Let your coding assistant help.** We've added a [decision-models skill](https://github.com/a2ui-project/a2ui/tree/main/skills/a2ui-decision-models) that walks an assistant through picking a brick and wiring it into your agent. There's also a new [decision models guide](https://a2ui.org/guides/decision-models/) on a2ui.org.

## What's next, and what we'd like to hear

This is an experimental package. APIs can change in any release, and we'd rather learn from you than guess. Coming up:

- **A decision-model inference format**, where the big model writes only the data and a decision model picks the layout. It's in review now.
- **A Flutter client for the playground**, so you can try the bricks on mobile.
- **A full write-up on typeahead UI** once we have a working prototype on a real decision model.

And if you've built your own extension, whether it's an inference format for your domain, a catalog transformer, or a validator, publish it as a package on the same public interfaces and tell us about it. We'd like to link to community extensions from a2ui.org.

Tell us which bricks you use, where the bravery dial ends up, and what's still too slow, on [GitHub Issues](https://github.com/a2ui-project/a2ui/issues).

## References

- [Fast, reliable A2UI, with swappable inference formats](https://developers.googleblog.com/fast-reliable-a2ui/), Google Developers Blog
- [A2UI 1.0: Build delightful, fast, reliable, agentic experiences](https://developers.googleblog.com/a2ui-10-build-delightful-fast-reliable-agentic-experiences/), Google Developers Blog
- [Introducing A2UI: An open project for agent-driven interfaces](https://developers.googleblog.com/introducing-a2ui-an-open-project-for-agent-driven-interfaces/), Google Developers Blog
- [How to Extend the A2UI Agent SDK](https://a2ui.org/guides/extending-the-agent-sdk/)
- [Inference formats](https://a2ui.org/concepts/inference-formats/)
- [`a2ui-agent-experimental` README](https://github.com/a2ui-project/a2ui/tree/main/python/a2ui_agent_experimental)
- [Decision playground sample](https://github.com/a2ui-project/a2ui/tree/main/samples/agent/adk/decision_playground)
- [jev2ui](https://github.com/dglazkov/jev2ui) and [Apparite](https://apparite.cnfg.ai/)
- [Jev by TypeSafe](https://docs.typesafe.ai/)
