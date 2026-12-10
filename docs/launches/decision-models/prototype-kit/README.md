# Decision-model explainer: prototype kit

Everything a coding agent needs to turn the two mocked illustrations (the technique pictures and the lunch-order demo) into live standalone pages backed by real decision models.

**Start here:** give your coding agent this folder and the text in [`AGENT_BRIEF.md`](AGENT_BRIEF.md).

| Path                                                         | What it is                                                                                                       |
| :----------------------------------------------------------- | :--------------------------------------------------------------------------------------------------------------- |
| [`PRD.md`](PRD.md)                                           | Product requirements: goals, architecture, backends, requirements, milestones                                    |
| [`AGENT_BRIEF.md`](AGENT_BRIEF.md)                           | Copy-paste brief for the coding agent                                                                            |
| [`acceptance.md`](acceptance.md)                             | Definition of done                                                                                               |
| `specs/server-api.md`                                        | Endpoints, SSE event envelope and types                                                                          |
| `specs/scenario.md`                                          | The "lunch with Priya" fixtures: tool, macro, gated template, prose template, predicate, mock answers            |
| `specs/page-lunch-order.md`                                  | Page B, step by step                                                                                             |
| `specs/page-techniques.md`                                   | Page A, card by card                                                                                             |
| `design/visual-spec.md`, `design/tokens.css`                 | The look, and the tokens to use                                                                                  |
| `reference/decision-models-explained.html`                   | The mocked page both prototypes are based on (open in a browser)                                                 |
| `reference/techniques.png`, `reference/demo-lunch-order.png` | Screenshots to match                                                                                             |
| `reference/trace/lunch_trace.py`                             | Working script that runs steps 1 to 4 with the real package and a scripted model                                 |
| `reference/trace/lunch_trace.json`                           | Its output: the golden questions, answers and A2UI messages                                                      |
| `fixtures/lunch_order.events.ndjson`                         | A replay stream in the server's event format, for building the UI before the server exists and for offline demos |
| `fixtures/llm_canned.json`                                   | Stand-in LLM outputs for when no LLM key is set                                                                  |
| `tools/build_replay.py`                                      | Regenerates the replay stream from the trace                                                                     |

Run the reference trace from a checkout of the A2UI repository:

```bash
A2UI_SUPPRESS_EXPERIMENTAL_FEATURE_WARNINGS=1 uv run -q --isolated --no-project \
  --with ./python/a2ui_core --with ./python/a2ui_agent --with ./python/a2ui_agent_experimental \
  python path/to/prototype-kit/reference/trace/lunch_trace.py > lunch_trace.json
```
