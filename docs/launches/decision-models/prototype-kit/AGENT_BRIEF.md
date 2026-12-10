# Brief for the coding agent

Paste this into your coding agent along with the unzipped kit folder.

---

You are building two standalone web pages that explain decision models in A2UI, backed by a small Python server that uses the real `a2ui-agent-experimental` package and a real decision model.

**Read in this order before writing code:**

1. `PRD.md`: what and why, the architecture, and milestones.
2. `reference/decision-models-explained.html`: open it in a browser. This is the target look, with fake data. Also look at `reference/techniques.png` and `reference/demo-lunch-order.png`.
3. `specs/scenario.md` and `reference/trace/lunch_trace.py`: the scenario, and working code that already runs every step with the real package and a scripted model. `lunch_trace.json` is its output and your golden test.
4. `specs/server-api.md`: the endpoint and event contract. One envelope serves live, mock and replay.
5. `specs/page-lunch-order.md` and `specs/page-techniques.md`: page behaviour.
6. `design/visual-spec.md` and `design/tokens.css`: the look.
7. `acceptance.md`: definition of done.

**Where to build:** in the A2UI repository (`a2ui-project/a2ui`). Read `AGENTS.md` and the skills it points to first. Put the server in `samples/agent/adk/decision_explainer/` and the client in `samples/client/lit/decision_explainer/`. Reuse `samples/agent/adk/decision_playground/` (backend adapters, recording backend, trace adapter) and the renderer setup in `samples/client/lit/decision_playground/`.

**Rules:**

- Use only the public API of `a2ui.experimental.decision` and its submodules (`cascade`, `binder`, `gated`, `prose`, `rpc`). Don't modify the package. If you hit a gap, write it down in the README under "Package gaps" and work around it in the sample.
- Every value the UI shows must come from a server event. Mock mode reproduces the golden trace exactly; real backends are a config switch (`A2UI_DECISION_BACKEND`, plus the per-request Backend pill).
- Keep keys server-side. Label canned LLM output. Render A2UI only through `@a2ui/lit`.
- Work milestone by milestone (M1 to M6 in the PRD). After each one, run the tests, take the screenshots the visual spec asks for, and check the acceptance items for that milestone.
- If something in the specs conflicts with the real package's behaviour, the package wins. Note the difference in the README.

Start with M1: the server, with the mock backend and a golden test against `reference/trace/lunch_trace.json`.
