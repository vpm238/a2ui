# Page A: Technique explorer (`/techniques.html`)

Look: [`../reference/techniques.png`](../reference/techniques.png), and the `#idea` and `#techniques` sections of [`../reference/decision-models-explained.html`](../reference/decision-models-explained.html). Keep the "One idea" section, the five three-lane cards and the "Which one do I reach for?" table. Make each card live.

## Card anatomy

```
┌ [n] Name   api.path                                         Use when … ┐
│ Kid line                                                              │
│ ┌ ON THE TABLE ────┐ ┌ THE HELPER IS ASKED ───┐ ┌ OUT COMES ─────────┐ │
│ │ editable input    │ │ question rows + source  │ │ <a2ui-surface>      │ │
│ │ (preset menu)     │ │ tags + probability bars │ │ ▸ messages (JSON)   │ │
│ └───────────────────┘ └─────────────────────────┘ └────────────────────┘ │
│ [Run]  [Unsure preset]   decision 183 ms · LLM — · 8 questions  [Copy Python] │
└───────────────────────────────────────────────────────────────────────┘
```

Runs stream from `POST /api/techniques/{name}/run`, so cards fill progressively, like Page B. On first load in mock mode, all five run once so the page matches the reference.

## The five cards

Copy for the header and kid line is in the reference HTML's `TECH` array. Reuse it verbatim.

### 1. Cascade router (`cascade`)

- **Input:** a request text box. Presets: "Schedule lunch with Priya Thursday near the office" (default), "What's the capital of France?" (expected: text only), "Show my flight status" (expected: template, if you register a `flight_status` template spec), "Build me a packing checklist with a weather card" (expected: pruned catalog). Also a latency budget slider, off or 100–2000 ms, which maps to `latency_budget_ms`. Under 500 ms only text or a template is allowed.
- **On the table lane:** the request plus the 18 component chips.
- **Asked lane:** `gate:needs_ui`, `route:tier`, optional `route:template`, then the `prune:*` chip grid.
- **Out comes lane:** the tier as a large label (Text only / Template / Pruned catalog / Full catalog), the kept chip grid, and the sentence "The LLM's prompt now lists N of 18 components." When the tier is Template, render the template surface.
- **Copy Python:** a `DecisionCascadeRouter(...).route(...)` snippet with the current text and budget.

### 2. Tool-pointer binder (`binder`)

- **Input:** a JSON editor holding the `find_tables` output, with `apiKey` included, and an intent text box. Presets: the default; "two restaurants" (an array, to show the binder picking a list target or abstaining); "missing walkMinutes" (shows a slot abstaining).
- **On the table lane:** the JSON with redacted keys struck through in red (from `tool.output.redactedKeys`), and the macro signature with 7 slots.
- **Asked lane:** `select:target` plus the 7 `bind:*` rows. Pointer options carry a second "Tool JSON" source tag.
- **Out comes lane:** the `tables` surface rendered by `@a2ui/lit`, and the text "createSurface, updateComponents (…), updateDataModel. No LLM call."

### 3. Gated template (`gated`)

- **Input:** an intent text box, with presets "Lunch with Priya after the design review" (in person) and "Quick video sync with Priya at noon" (video: expect `variant:location = video` and the travel gate off), plus the payload JSON (collapsed by default).
- **On the table lane:** the wireframe list of the 8 components, with switch rows in green. The wireframe is generated from the template JSON, not hard-coded.
- **Asked lane:** `gate:travel` and `variant:location`, both tagged "Your template".
- **Out comes lane:** the wireframe again with kept switches ✓ and pruned components struck through (from `pruned_component_ids`), then the rendered `invite` surface.

### 4. Prose upgrader (`prose`)

- **Input:** a text area for an "LLM reply", with presets: the canonical booking reply; "Sure, lunch is a great idea, let me know when works." (expect abstain on `gate:has_structured_content`); and a reply that names a restaurant but no time (expect no card because a required field is missing). Add a "Generate with LLM" button when the LLM is available.
- **On the table lane:** the reply, with extracted spans highlighted after the run.
- **Asked lane:** the two gate/template questions, then an "Extracted fields" list: value, confidence, and kept or dropped (dropped when the grounding check fails).
- **Out comes lane:** the `booked` surface, or "No card. The text stays as it is." on abstain.

### 5. Predicate RPC (`rpc`)

- **Input:** a note text box. Presets "Lunch? My treat" (yes) and a rude note (no). Show "Question text: kept on the server" instead of the prompt.
- **On the table lane:** a live `@a2ui/lit` surface with the note `TextField` and a Send invite button wired to `note_is_polite` through `callAgentFunction`. The user can type in it directly.
- **Asked lane:** one row, `note_is_polite`, tagged "You wrote this", with the answer and latency. Below it, the limits: 2000 chars, 5 s timeout, per-session rate limit.
- **Out comes lane:** the same surface with the button enabled ✓ or disabled, plus the raw `agentFunctionResponse`.

## "The one idea" section

Static copy from the reference, with one dynamic element: step 3's example chips ("yes 0.93", "TableOption 0.9", "/name") show the most recent real answers from any card, with a tiny "from card 2" caption.

## "Which one do I reach for?" table

Static, from the reference. Add a sixth row: "My own question" → `ask()` → "Writing anything at all for a simple yes/no", linking to a small `ask()` playground at the bottom of the page. The playground has a question text box, kind (yes/no or pick one) and an options box, and it runs through `POST /api/techniques/ask/run`. Add `ask` to the server's technique list for this.
