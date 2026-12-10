# Page B: Lunch-order demo (`/lunch.html`)

Look: [`../reference/demo-lunch-order.png`](../reference/demo-lunch-order.png), and the `#demo` section of [`../reference/decision-models-explained.html`](../reference/decision-models-explained.html). Keep the structure, copy and colours. Replace scripted data with server events.

## Layout (unchanged from reference)

1. Page header band (tomato), with title "Demo: all five on one order", the lede, and the Backend pill plus Live/Replay badge on the right.
2. Editable request input, prefilled with the canonical request, and an **Order** button. This is new; the reference has a fixed request.
3. Controls: Play/Pause, Back, Next, Start over.
4. Step chips: Start, 1 Router, 2 Binder, 3 Gated, 4 Prose, 5 RPC. Chip states are done (green outline), current (filled green), todo (grey). Clicking a done chip scrolls the panes to that step; you can't skip ahead.
5. Three panes:
    - Conversation
    - Questions the helper answered (newest group on top, with a running total)
    - What the renderer shows (newest surface on top, each labelled "Built from decisions · surface "x"" in green or "Written by the LLM (Express) · surface "x"" in red)
6. Counters (three tiles), then the new **latency strip**.
7. "A2UI messages sent so far" disclosure. Pretty-print each message on one line, prefixed by its origin.

At widths under 900 px, the panes stack in the order Conversation, Renderer, Questions.

## Streaming behaviour

When a step runs:

1. Its `chat.message` events append to Conversation.
2. On `decision.batch`, a new group appears in Questions with every question in a pending state: grey answer chip and a shimmer, without motion when reduced motion is on.
3. On `decision.answers`, each chip fills with `top` and a probability bar. The group header shows `latencyMs` and backend, for example "2 · Tool-pointer binder · 8 questions · 183 ms · gemini".
4. On `a2ui.message`, feed the message into the `@a2ui/lit` message processor. The surface appears or updates in the Renderer pane.
5. On `fallback`, show the red strip "Not sure: handed to the LLM", and the LLM's surface follows.
6. On `step.completed`, update counters and the latency strip, mark the chip done, and in Play mode advance after 1.5 s.

The 18 `prune:*` questions render as a compact chip grid (kept in green, dropped struck through), as in the reference. They don't render as 18 rows. The `gate:needs_ui` and `route:tier` questions render as rows above the grid.

## Steps

| Step     | Trigger                                                                                                        | Server work                                                                                                                                                                                                                                                                             | Expected in mock mode                                                                                                                              |
| :------- | :------------------------------------------------------------------------------------------------------------- | :-------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | :------------------------------------------------------------------------------------------------------------------------------------------------- |
| `router` | Order / Next / Play                                                                                            | Run the cascade on the request. If the tier is `pruned_catalog` or `full_catalog`, call the LLM with Express and `route.catalogs` to write the `schedule` surface. If `text_only`, the LLM answers in text and the demo ends with a note: "No UI needed. Try a request that needs one." | 20 questions. `needs_ui` yes 0.93; tier `pruned_catalog`; 8 of 18 kept. `schedule` surface from `fixtures/llm_canned.json` unless the LLM is live. |
| `binder` | Next / Play                                                                                                    | Call `find_tables`, emit `tool.output` (redacted), then run `bind_tool_output` with the `TableOption` macro.                                                                                                                                                                            | 8 questions. Target `urn:demo:macros:TableOption`. Bindings and messages as in `lunch_trace.json` `receiving`.                                     |
| `gated`  | Next / Play                                                                                                    | Evaluate the `invite` template with a payload built from the bound values.                                                                                                                                                                                                              | 2 questions. `gate:travel` yes 0.91, `variant:location` in_person 0.86; `place_video` pruned. Messages as in `house`.                              |
| `prose`  | The user clicks **Book** on `tables` (Play clicks it)                                                          | The server receives `book_table`. The LLM writes the confirmation (or uses the canned reply), emitted as `chat.message` author `llm`. Then the upgrader runs on it.                                                                                                                     | 2 questions, `booking` template, `booked` surface with restaurant and time. `/guests` dropped by grounding.                                        |
| `rpc`    | The user types in the invite's note field and clicks **Send invite** (Play types "Lunch? My treat" and clicks) | The renderer's `callAgentFunction("note_is_polite", {value})` goes to `POST /api/sessions/{id}/a2ui`. Reply with an `agentFunctionResponse`. On true, emit a `send_invite` confirmation `chat.message`.                                                                                 | 1 question, `yes`. Send invite then shows ✓.                                                                                                       |

To build the invite surface with a note field, extend the gated template with a `TextField` (id `note`, bound to `/note`) above `send`. Set the button's enabled state from the predicate result using the A2UI v1.0 function-call pattern the playground's `/form` mode uses. Don't hard-code it in the client.

## Counters and latency strip

- **Multiple-choice answers:** the sum of answered questions (33 in mock).
- **Surfaces built from answers:** surfaces whose messages all have `origin: "decision"` (3).
- **Surfaces the LLM wrote:** `origin: "llm"` (1).
- **Latency strip:** one row per completed step, with a green bar for summed `decision.answers.latencyMs` and a red bar for summed `llm.call.latencyMs`. Use a shared linear scale and print the ms value at the end of each bar. In mock mode, label the strip "mock timings, not representative".

## Edge cases

- **Backend error mid-step:** show an `error` card in the Questions pane with a Retry button. The step stays current.
- **Abstain on `select:target` in the binder:** show the fallback strip; the LLM writes the tables card in Express (`origin: "llm"`). The counters shift accordingly.
- **Rate limit hit on the predicate:** Send invite stays disabled, and the note "Too many checks, try again in a few seconds" appears.
- **Start over:** creates a new session.
