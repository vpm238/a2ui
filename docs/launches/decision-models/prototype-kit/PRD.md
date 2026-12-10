# PRD: Live decision-model explainer pages

Status: ready to build. Owner: A2UI DevRel. Audience for this doc: the engineer or coding agent building the prototypes.

## 1. Summary

We have two mocked illustrations that explain how decision models work in A2UI. They live in one static page, [`reference/decision-models-explained.html`](reference/decision-models-explained.html). Every value on that page is scripted.

Build them as **two standalone pages backed by a real agent server**. The pages must look very close to the reference, but every question, probability, A2UI message and rendered surface must come from the real `a2ui-agent-experimental` package, calling a real decision model.

| Page                      | Reference                                                                         | What it becomes                                                                                                            |
| :------------------------ | :-------------------------------------------------------------------------------- | :------------------------------------------------------------------------------------------------------------------------- |
| **A. Technique explorer** | "The one idea" and "Five techniques, one picture each" sections, `techniques.png` | Five three-lane cards. Each card has editable input and a **Run** button that runs that technique live.                    |
| **B. Lunch-order demo**   | "Demo: all five on one order" section, `demo-lunch-order.png`                     | A five-step walkthrough of one order. Each step calls the server, which streams real questions, answers and A2UI messages. |

## 2. Why

The launch's key messages are "Try the experimental package, enjoy the speed", "A2UI is faster than I thought" and "I feel empowered to extend the A2UI Agent SDK". A scripted page tells people this. A live page lets them see it: real latency numbers, real probabilities, and real A2UI rendered by a real renderer. The pages will be used in the launch video, the in-person demo and linked from the blog.

## 3. Goals and non-goals

**Goals**

1. Visual parity with the reference: same layout, three-lane grammar, colours, type, chips and counters. See [`design/visual-spec.md`](design/visual-spec.md).
2. Truthful data: every question id, prompt, option, probability and A2UI message on screen comes from the server, which uses the public `a2ui.experimental.decision` API.
3. Show the speed: per-batch latency for the decision model next to the LLM's latency for the parts it writes.
4. Show where every question comes from (catalog, your template, tool JSON, or hand-written). See section 6.4.
5. Run offline in **mock mode** with zero keys, reproducing the golden trace exactly. Run live with a real decision backend by changing one setting.
6. Use a real A2UI renderer (`@a2ui/lit`), not the hand-rolled mini renderer in the reference.

**Non-goals**

- Production auth, persistence, multi-user scale.
- A general chat agent. Both pages run fixed, scripted scenarios with editable inputs.
- Typeahead UI. That is a separate, later prototype.
- New decision techniques or changes to `a2ui-agent-experimental`. If a gap is found, file it; don't patch the package from this project.

## 4. Users and scenarios

- **Developer reading the blog** opens Page A, edits the request "Schedule lunch with Priya Thursday near the office" to "What's the capital of France?" and sees the router answer `gate:needs_ui = no` and skip UI entirely.
- **Presenter at a conference** opens Page B on a laptop, presses Play, and talks over five steps while the counters climb to roughly 33 answers, 3 decision-built surfaces and 1 LLM-written surface.
- **Engineer evaluating backends** switches the backend pill from `mock` to `gemini`, `jev` or `step0` and compares probabilities and latency for the same step.

## 5. Architecture

```
Browser (2 static pages, Lit + @a2ui/lit renderer)
   │  POST /api/... (JSON)            ▲  SSE stream of events (specs/server-api.md)
   ▼                                   │
Explainer server (Python, FastAPI or Starlette)
   ├─ a2ui.experimental.decision: cascade, binder, gated, prose, rpc, ask
   ├─ Decision backend: mock | gemini | jev | step0   (reuse the playground's adapters)
   ├─ LLM (optional): Express writer for the pruned-catalog form, prose reply, field extractor
   └─ Scenario fixtures: find_tables tool, TableOption macro, invite template, booking template, predicate
```

### 5.1 Where to build it

Build inside the A2UI repository so it uses the workspace packages and follows repo rules (read `AGENTS.md` first):

- Server: `samples/agent/adk/decision_explainer/` (Python, `uv`, same layout as `samples/agent/adk/decision_playground/`).
- Client: `samples/client/lit/decision_explainer/` (Vite + Lit, registered as a Yarn workspace with the five canonical scripts: `build`, `lint`/`lint:fix`, `test`, `format`/`format:check`).
- Two entry pages: `/techniques.html` (Page A) and `/lunch.html` (Page B). Each page must work on its own, with a small link to the other.

### 5.2 Reuse, don't reinvent

| Need                                      | Reuse                                                                                                                                                                                                     |
| :---------------------------------------- | :-------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Decision backends and env-var handling    | `samples/agent/adk/decision_playground/adapters.py`: `create_playground_model(...)`, `GeminiDecisionAdapter`, `JevDecisionAdapter`, `StepZeroLogprobAdapter`                                              |
| Recording questions and answers per batch | `samples/agent/adk/decision_playground/recording_backend.py`: `RecordingDecisionBackend`                                                                                                                  |
| Turning batches into inspector traces     | `samples/agent/adk/decision_playground/trace_adapter.py`                                                                                                                                                  |
| Rendering A2UI in the browser             | The same renderer imports `samples/client/lit/decision_playground/app.ts` uses (`@a2ui/lit`, `@a2ui/web_core`, `<a2ui-surface>`). Check the packages' `exports` for a newer protocol path before copying. |
| Scenario code that already works          | [`reference/trace/lunch_trace.py`](reference/trace/lunch_trace.py) runs every step with the real package and a scripted model. Start from it.                                                             |

If importing from the playground sample is awkward, copy the adapter module and keep a header comment saying where it came from.

### 5.3 Backends

| Backend  | How it answers                                                                                                         | Config (same names as the playground)                                         |
| :------- | :--------------------------------------------------------------------------------------------------------------------- | :---------------------------------------------------------------------------- |
| `mock`   | `MockDecisionModel` with the scripted answers in `lunch_trace.py`. Must reproduce `lunch_trace.json` exactly. Default. | none                                                                          |
| `gemini` | Gemini Decisions API, model `gemini-decision-1`                                                                        | `GEMINI_API_KEY` or `GOOGLE_GENAI_USE_VERTEXAI=TRUE`; `GEMINI_DECISION_MODEL` |
| `jev`    | Jev by TypeSafe                                                                                                        | `JEV_API_KEY` or `A2UI_DECISION_AUTH`; `JEV_MODEL`                            |
| `step0`  | Token log-probabilities from any OpenAI-compatible completions URL                                                     | `A2UI_DECISION_URL`                                                           |

Select the backend from `A2UI_DECISION_BACKEND` at startup, and per request from the UI's Backend pill. If a backend isn't configured, the pill shows it greyed out with a tooltip naming the missing variable (from `GET /api/health`).

### 5.4 LLM parts

Two parts of the order are written by an LLM, on purpose. They show where the chef still cooks.

1. **Step 1 form:** after the router picks `pruned_catalog`, the LLM writes the scheduling form in Express with only the kept components in its prompt. Use the Agent SDK's Express inference format with `route.catalogs`.
2. **Step 4 reply:** the LLM writes the plain-text booking confirmation. The prose upgrader then runs on that text. For field extraction use `StructuredOutputExtractor` with the same LLM.

LLM config: `GEMINI_API_KEY` (as in the playground's `express` mode). With no LLM key, use the canned outputs in [`fixtures/llm_canned.json`](fixtures/llm_canned.json) and label them "canned LLM output" in the UI. **Never present canned output as live.**

## 6. Functional requirements

### 6.1 Shared shell (both pages)

- **Header band:** title, one-line lede, and on the right a **Backend pill** (`mock` · `gemini` · `jev` · `step0`) and a **Live / Replay** indicator.
- **Replay mode** plays [`fixtures/lunch_order.events.ndjson`](fixtures/lunch_order.events.ndjson) with no server. It is the fallback for conference Wi-Fi. It's selected with `?replay=1` or automatically when the server is unreachable, and it shows a visible "Replay" badge.
- **Abstain path:** when any answer is below its threshold, show the question with a grey "abstained" chip and a red "handed to the LLM" note, and (where the technique supports it) run the LLM fallback. This must be demonstrable: Page A has an "Unsure" preset per technique that lowers confidence (mock) or uses an ambiguous input (live).
- **Accessibility:** keyboard-operable controls, visible focus, `aria-live="polite"` on streaming panes, respects `prefers-reduced-motion`, and passes axe with no serious issues.
- **Light and dark:** both, using the tokens in `design/tokens.css`.

### 6.2 Page A: Technique explorer

Top section "The one idea": the chef/helper pair, the five-step flow, and the "not sure" strip, exactly as in the reference. Static, except that the example chips in step 3 show the last real answer from any run on the page.

Then five technique cards. Every card has:

- **Header:** number badge, name, API (`cascade.DecisionCascadeRouter`, etc.), "use when" text and the one-line kid explanation (copy in `specs/page-techniques.md`).
- **Three lanes:**
    - _On the table:_ editable input.
    - _The helper is asked:_ the live questions, each with id, prompt, top answer, probability bar and source tag.
    - _Out comes:_ the rendered A2UI surface, with a "messages" disclosure showing the raw JSON.
- **Footer:** a **Run** button, latency (decision ms, and LLM ms when used), question count, and a "Copy Python" button that copies a runnable snippet of the exact call.

Per-card inputs and outputs are specified in [`specs/page-techniques.md`](specs/page-techniques.md). Cards run on load in mock mode so the page is never empty.

### 6.3 Page B: Lunch-order demo

Matches the reference layout:

- **Controls:** Play/Pause, Back, Next, Start over.
- **Step chips:** Start, 1 Router, 2 Binder, 3 Gated, 4 Prose, 5 RPC.
- **Three panes:** Conversation, Questions the helper answered (with running total), What the renderer shows.
- **Counters:** multiple-choice answers, surfaces built from answers, surfaces the LLM wrote.
- **"A2UI messages sent so far"** disclosure.

Real-data changes from the reference:

- Each step calls the server and streams. Questions appear as their batch is sent, answers fill in when the batch returns, then surfaces render from real A2UI messages through `@a2ui/lit`.
- The user's first message is editable before Play.
- Steps 4 and 5 are triggered by real UI actions: clicking **Book** on the `tables` surface sends the `book_table` event (step 4); typing a note and clicking **Send invite** calls the `note_is_polite` agent function through A2UI `callAgentFunction` (step 5). Play mode clicks them automatically and highlights the click.
- Add a **latency strip** under the counters: one bar per step for decision time, and red bars for LLM time in steps 1 and 4.
- Step 5 is real now. Drop the "illustrative" label when the predicate is live.

Step-by-step behaviour, inputs, question ids and expected mock outputs are in [`specs/page-lunch-order.md`](specs/page-lunch-order.md).

### 6.4 Question source tags

Every question chip shows who wrote it. Derive the tag on the server from the question id and the technique, and send it as `source` in the event:

| `source`    | Label          | Questions                                                                                                                                   |
| :---------- | :------------- | :------------------------------------------------------------------------------------------------------------------------------------------ |
| `package`   | A2UI package   | `gate:needs_ui`, `route:tier`, `select:target`, `gate:has_structured_content`, `select:template` (fixed wording)                            |
| `catalog`   | Catalog        | `prune:<i>:<Component>` (wording includes the catalog's component description)                                                              |
| `template`  | Your template  | `route:template`, `bind:<target>:<slot>` (slot names from your macro), `gate:<id>` and `variant:<group>` (text from `@metadata.extensions`) |
| `tool_json` | Tool JSON      | The options of `bind:*` pointer questions (shown as a second tag on those options)                                                          |
| `developer` | You wrote this | `ask()` questions and `NamedPredicateSpec.question_prompt`                                                                                  |

## 7. Server API

Full contract in [`specs/server-api.md`](specs/server-api.md). In short: `GET /api/health`, `POST /api/sessions`, `POST /api/sessions/{id}/steps/{step}` (SSE), `POST /api/techniques/{name}/run` (SSE), and `POST /api/sessions/{id}/a2ui` for renderer-to-agent messages (actions and `callAgentFunction`). All events share one envelope, so Replay mode is just playing the NDJSON file through the same reducer.

## 8. Non-functional requirements

- **Latency:** with `gemini` or `jev`, a decision batch should render answers within 1 s of the request at p50 on normal broadband. Always show measured numbers; never hard-code them.
- **Security:**
    - Keys stay server-side.
    - The binder's redaction of `apiKey`, `token` and `password` must be visible: the tool JSON shown in the UI comes from the server after redaction.
    - Rate-limit the predicate with `SessionRateLimiter` and sessions overall.
    - Treat all rendered content as untrusted (no `innerHTML` with server strings outside the A2UI renderer).
- **Experimental warnings:** set `A2UI_SUPPRESS_EXPERIMENTAL_FEATURE_WARNINGS=1` in the server, and show "Experimental" in the page footer.
- **Version labels:** follow the repo's version-label rules in `AGENTS.md`. Say "A2UI v1.0" plainly, without "latest" or "current".
- **No model identifiers in commits or PR text.**

## 9. Acceptance criteria

See [`acceptance.md`](acceptance.md). Headline checks:

1. In mock mode, Page B's questions, answers and A2UI messages match `reference/trace/lunch_trace.json` byte for byte (after key sorting).
2. Side-by-side screenshots at 1280 px wide and 420 px wide are visually close to `reference/techniques.png` and `reference/demo-lunch-order.png`: same section order, lane structure and colours. A reviewer should recognise them as the same design.
3. With a real backend, every probability on screen is from the backend response, and the latency strip shows measured values.
4. Replay mode works with the server stopped.
5. The abstain path is demonstrable on every technique card.

## 10. Milestones

| #   | Deliverable                                                                                  | Done when                                   |
| :-- | :------------------------------------------------------------------------------------------- | :------------------------------------------ |
| M1  | Server with mock backend, all five steps, SSE events, golden test against `lunch_trace.json` | `pytest` passes; NDJSON fixture regenerated |
| M2  | Page B in Replay mode, pixel-close to reference, `@a2ui/lit` rendering                       | Screenshot review passes                    |
| M3  | Page B live (mock), with real Book and Send invite clicks                                    | Acceptance 1, 4                             |
| M4  | Page A, all five cards live (mock), inputs editable, Copy Python                             | Acceptance 2, 5                             |
| M5  | Real backends (`gemini`, `jev`, `step0`) and LLM parts; latency strip                        | Acceptance 3                                |
| M6  | Polish: dark mode, a11y, reduced motion, README with run commands                            | axe clean; README reviewed                  |

## 11. Open questions

1. Which real backend do we show in the video: `gemini` or `jev`? Choose after M5 by comparing latency and calibration on this scenario.
2. Should Page A's binder card accept a real MCP tool URL? Not in v1; fixtures only.
3. Should Page B offer a "video call" variant of the order (it flips `variant:location` to `video` and drops the tables step)? Nice to have after M6.
