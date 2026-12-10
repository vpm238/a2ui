# Server API contract

The server exposes plain JSON endpoints and Server-Sent Events (SSE) streams. Every streamed event uses one envelope, and Replay mode reads the same envelope from NDJSON. So **one client reducer** handles live, mock and replay.

Base URL: `http://localhost:10020` by default (`--port` overrides). Allow CORS from the Vite dev origin only.

## Endpoints

### `GET /api/health`

```json
{
  "backends": {
    "mock": {"available": true},
    "gemini": {"available": false, "missing": ["GEMINI_API_KEY"]},
    "jev": {"available": false, "missing": ["JEV_API_KEY"]},
    "step0": {"available": false, "missing": ["A2UI_DECISION_URL"]}
  },
  "llm": {"available": false, "missing": ["GEMINI_API_KEY"], "fallback": "canned"},
  "defaultBackend": "mock",
  "package": {"name": "a2ui-agent-experimental", "version": "0.1.0"}
}
```

Never return key values, only variable names.

### `POST /api/sessions`

Request `{"backend": "mock"}`. Response `{"sessionId": "s_…"}`. The session holds the order state between steps (request text, tool output, booked flag). Sessions expire after 30 minutes idle.

### `POST /api/sessions/{sessionId}/steps/{step}` → SSE

`step` is one of `router`, `binder`, `gated`, `prose`, `rpc`. Request body:

```json
{"backend": "gemini", "input": {"request": "Schedule lunch with Priya Thursday near the office"}}
```

Per-step `input` fields are listed in `page-lunch-order.md`. Steps must run in order. A step called out of order returns `409` with `{"error": "run 'binder' first"}`.

### `POST /api/techniques/{name}/run` → SSE

`name` is one of `cascade`, `binder`, `gated`, `prose`, `rpc`. Stateless. The request body holds that card's inputs (see `page-techniques.md`) plus `backend` and an optional `"preset": "unsure"`.

### `POST /api/sessions/{sessionId}/a2ui`

Renderer-to-agent messages from `@a2ui/lit`: action events (`book_table`, `send_invite`) and `callAgentFunction` (`note_is_polite`). Response: the agent's A2UI reply messages (for `callAgentFunction`, the `agentFunctionResponse`). Run the predicate through the package's `build_predicate_agent_functions` with a shared `SessionRateLimiter`. The `session_id` passed to it is the server session id, never a client-supplied surface id.

## Event envelope

```json
{"v": 1, "seq": 7, "tMs": 412.5, "step": "binder", "type": "decision.answers", "data": {}}
```

- `seq` increases by 1 within a stream.
- `tMs` is milliseconds since the stream started. Replay uses it for timing.
- `step` is the lunch step or the technique name.

## Event types

| `type`             | `data`                                                                                                                                    |
| :----------------- | :---------------------------------------------------------------------------------------------------------------------------------------- |
| `step.started`     | `{"technique": "cascade", "title": "Cascade router", "backend": "mock"}`                                                                  |
| `chat.message`     | `{"role": "user" \| "assistant" \| "tool" \| "decision", "author": "user" \| "llm" \| "canned_llm" \| "tool" \| "decision", "text": "…"}` |
| `tool.output`      | `{"tool": "find_tables", "args": {…}, "output": {…redacted…}, "redactedKeys": ["apiKey"]}`                                                |
| `decision.batch`   | `{"batchId": "b1", "questions": [Question]}`. Sent **before** calling the model.                                                          |
| `decision.answers` | `{"batchId": "b1", "latencyMs": 183.2, "backend": "gemini", "answers": [Answer]}`                                                         |
| `llm.call`         | `{"purpose": "express_form" \| "prose_reply" \| "field_extraction", "latencyMs": 2140.0, "canned": false, "promptComponents": 8}`         |
| `a2ui.message`     | `{"surfaceId": "tables", "origin": "decision" \| "llm", "message": {…A2UI v1.0 message…}}`                                                |
| `fallback`         | `{"questionId": "select:target", "reason": "below min_probability 0.8", "handedTo": "llm"}`                                               |
| `step.completed`   | `{"counts": {"answers": 28, "decisionSurfaces": 2, "llmSurfaces": 1}, "decisionMs": 371.0, "llmMs": 2140.0}`                              |
| `error`            | `{"message": "…", "retryable": true}`. Never include keys, URLs with credentials or raw upstream bodies.                                  |

### `Question`

```json
{
  "id": "bind:urn:demo:macros:TableOption:restaurant",
  "kind": "choice",
  "prompt": "Bind payload pointer for 'restaurant' of 'TableOption'.",
  "options": ["/name", "/nextTable"],
  "source": "template",
  "optionSource": "tool_json"
}
```

`kind` is `boolean`, `choice` or `score`. `source` and `optionSource` follow PRD section 6.4.

### `Answer`

```json
{
  "id": "bind:urn:demo:macros:TableOption:restaurant",
  "top": "/name",
  "probability": 0.95,
  "distribution": {"/name": 0.95, "/nextTable": 0.05},
  "abstained": false,
  "threshold": 0.5
}
```

For boolean questions, `top` is `"yes"` or `"no"` and `probability` is the probability of `top`.

## Mapping to the package

The server is thin. Each step calls one public API and wraps the backend in a recorder, so it can emit `decision.batch` before the call and `decision.answers` after it:

| Step / technique   | Call                                                                                                                               |
| :----------------- | :--------------------------------------------------------------------------------------------------------------------------------- |
| `router` / cascade | `DecisionCascadeRouter(model, templates=…).route(request, [BasicCatalog("v1.0")])`                                                 |
| `binder`           | `ToolPointerBinder(model, transport_catalogs=…, macros=[TableOption], macro_catalog_id=…).bind_tool_output(…)`                     |
| `gated`            | `GatedTemplateEvaluator(model, transport_catalogs=…, templates=[invite]).evaluate("invite", intent, payload, surface_id="invite")` |
| `prose`            | `ProseSurfaceUpgrader(model, extractor, transport_catalogs=…, templates=[booking]).upgrade(text, surface_id="booked")`             |
| `rpc`              | `build_predicate_agent_functions(model, [note_is_polite], session_id=…, rate_limiter=…)`                                           |

The exact scenario objects are in `reference/trace/lunch_trace.py` and `scenario.md`.
