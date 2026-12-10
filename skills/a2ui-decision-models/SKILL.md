---
name: a2ui-decision-models
description: >-
  Add a fast decision model to an A2UI agent with the experimental
  a2ui-agent-experimental Python package. Use when a developer wants faster or
  cheaper agent-generated UI, wants to skip UI generation on text-only turns,
  shrink a large component catalog in the prompt, turn tool or MCP JSON output
  into A2UI surfaces without an LLM call, show or hide parts of a fixed
  template, add cards to a plain-text chatbot, or validate a risky button press
  on the server. Triggers on: "decision model", "a2ui-agent-experimental",
  "DecisionCascadeRouter", "ToolPointerBinder", "GatedTemplateEvaluator",
  "ProseSurfaceUpgrader", "faster A2UI", "Jev", "typeahead UI".
---

## What this package is

`a2ui-agent-experimental` is the first extension package built on the public
A2UI Agent SDK extension interfaces. Its `a2ui.experimental.decision`
subpackage uses a decision model: a model that answers batches of yes/no
(`yes_no`), multiple-choice (`choice`), and rating (`score`) questions with
calibrated probabilities instead of generating text. Answers come back in a few
hundred milliseconds and carry a confidence, so code can fall back to the LLM
when the model is unsure.

- Install: `pip install a2ui-agent-experimental` (Python only; depends only on
  `a2ui-core` and `a2ui-agent-sdk`).
- Protocol: targets A2UI **v1.0**.
- Status: experimental. APIs can change in any release. Entry points emit a
  `UserWarning`; set `A2UI_SUPPRESS_EXPERIMENTAL_FEATURE_WARNINGS=1` to silence.
- Guide: https://a2ui.org/guides/decision-models/
- Package README: https://github.com/a2ui-project/a2ui/tree/main/python/a2ui_agent_experimental
- Runnable sample: https://github.com/a2ui-project/a2ui/tree/main/samples/agent/adk/decision_playground

## Pick a strategy

Strategies are independent and additive. Each runs at a different point in a
turn, so a project can use one or all of them. Ask the developer what hurts
today, then pick from this table.

| Symptom                                                         | Module    | Entry point                          |
| :-------------------------------------------------------------- | :-------- | :----------------------------------- |
| UI generated for questions that only need text                  | `cascade` | `DecisionCascadeRouter.route`        |
| Prompt is large because the catalog is large                    | `cascade` | `DecisionCascadeRouter.route`        |
| Tools or MCP servers return JSON and the LLM re-writes it as UI | `binder`  | `ToolPointerBinder.bind_tool_output` |
| A designer-owned template needs parts shown, hidden or swapped  | `gated`   | `GatedTemplateEvaluator.evaluate`    |
| Existing text-only chatbot should sometimes show a card         | `prose`   | `ProseSurfaceUpgrader.upgrade`       |
| A button needs a fast server-side check before it acts          | `rpc`     | `build_predicate_agent_functions`    |
| Custom yes/no or choice logic anywhere                          | root      | `ask`, `yes_no`, `choice`, `score`   |

## Steps

1. **Start with the mock.** Wire everything against `MockDecisionModel` so
   tests run offline. Script answers by question id:

   ```python
   from a2ui.experimental.decision import MockDecisionModel

   model = MockDecisionModel(
       scripted_answers={
           "gate:needs_ui": 0.91,
           "route:template": ("meeting_card", 0.88),
       }
   )
   ```

2. **Ask questions or route a turn.** Verified example:

   ```python
   from a2ui.core.basic_catalog import BasicCatalog
   from a2ui.experimental.decision import ExpressSurfaceSpec, ask, choice, yes_no
   from a2ui.experimental.decision.cascade import CascadeTier, DecisionCascadeRouter

   answers = await ask(
       model,
       "schedule lunch with Priya on Thursday",
       needs_calendar=yes_no("Does the user want to put something on a calendar?"),
       meeting_kind=choice("What kind of meeting is this?", ["in_person", "video", "phone"]),
   )
   kind = answers.meeting_kind.pick(min_probability=0.7)  # None means "not sure"

   router = DecisionCascadeRouter(
       model,
       templates=[
           ExpressSurfaceSpec(
               id="meeting_card",
               description="Propose a meeting time, place, and attendees",
               dsl='surface "main" { root = Text("Lunch") }',
           ),
       ],
   )
   route = await router.route("schedule lunch", [BasicCatalog("v1.0")], latency_budget_ms=300)
   if route.tier is CascadeTier.TEMPLATE:
       ...  # render route.template
   ```

3. **Branch on confidence.** Every path needs a fallback: `pick()` returns
   `None` when unsure, the router returns `FULL_CATALOG` or `TEXT_ONLY`, and the
   binder and prose upgrader abstain. Route those cases to the existing LLM
   inference format (for example Express) rather than forcing a layout.

4. **Plug in a real backend.** A backend is any
   `async def model(batch: DecisionBatch) -> Sequence[DecisionAnswer]`. Copy an
   adapter from the playground sample (`adapters.py`) or write one for the
   developer's provider. Keep provider SDKs and HTTP clients in the
   application, not in shared libraries.

5. **Test.** Assert on `model.batches` (every batch the mock received) and on
   the returned tier, template, or bound messages.

## Rules and pitfalls

- Import only from public facades: `a2ui.experimental.decision`,
  `a2ui.experimental.decision.cascade`, `.binder`, `.gated`, `.prose`, `.rpc`,
  `.payload`. Never import `_internal` or other underscore modules.
- Keep thresholds explicit (`min_probability`, `CascadeConfig`,
  `BinderConfig`). Raise them for risky surfaces.
- `rpc` predicates cross a trust boundary. Keep question text on the server,
  send only user input, and always configure `SessionRateLimiter` and a
  timeout. Never expose a generic "ask the model anything" agent function.
- The binder, gated, and prose modules redact secret-looking fields (`apiKey`,
  `token`, `password`). Add a custom `is_secret` filter for domain-specific
  secrets.
- Decision models judge facts well and visual taste poorly. Ask factual
  questions ("Is the order delayed?"), not aesthetic ones ("Does this look
  good?").
- Typeahead UI (updating cards while the user types) is an idea being explored,
  not a feature of the package. Do not promise it as shipped.
