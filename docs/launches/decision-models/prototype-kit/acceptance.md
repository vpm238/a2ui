# Acceptance checklist

Tick every box before calling a milestone done. Attach screenshots and test output to the PR.

## Data truth

- [ ] **Golden test** (`pytest`): running all five steps with the `mock` backend produces questions (`id`, `kind`, `prompt`, `options`), answers and A2UI messages that equal `reference/trace/lunch_trace.json` after key sorting. The `rpc` step is new and has its own assertion.
- [ ] Regenerating the replay stream from a mock run equals `fixtures/lunch_order.events.ndjson`, except for `tMs` and `latencyMs`.
- [ ] Every number on screen comes from an event. Grep the client for `0.93`, `0.91` and `0.86`: there must be no hits outside test fixtures.
- [ ] With a real backend (`gemini`, `jev` or `step0`), probabilities differ run to run or prompt to prompt, and `latencyMs` is measured by the server around the backend call.
- [ ] Canned LLM output is labelled "canned LLM output" wherever it appears.

## Behaviour

- [ ] Page B Play runs all five steps unattended, including the automatic Book and Send invite clicks.
- [ ] Book and Send invite also work when clicked by hand, through the `@a2ui/lit` renderer's real action path.
- [ ] Counters end at 33 answers, 3 decision surfaces and 1 LLM surface in mock mode.
- [ ] Every Page A card runs, can be edited, and has a working "Unsure" preset that shows the abstain path.
- [ ] "What's the capital of France?" on card 1 gives Text only (live backends) and the card says so.
- [ ] The video preset on card 3 flips the variant and the travel gate (live backends).
- [ ] The rude note on card 5 keeps Send invite disabled (live backends).
- [ ] Replay mode works with the server stopped (`?replay=1`) and shows the Replay badge.
- [ ] Backend errors show a retryable error card; nothing hangs.

## Security

- [ ] No key, token or credentialed URL is in any client bundle, event or log line. Check `dist/` and the server logs.
- [ ] `apiKey` never appears in an event: only its name, in `redactedKeys`.
- [ ] The predicate question text is not in the client bundle.
- [ ] The predicate is rate-limited per server session; exceeding the limit is handled in the UI.
- [ ] Server strings reach the DOM only through the A2UI renderer or text nodes, never through `innerHTML`.

## Look and accessibility

- [ ] Screenshot review against both reference PNGs passes (see `design/visual-spec.md`).
- [ ] Light and dark both look right.
- [ ] axe reports no serious or critical issues on either page.
- [ ] All controls work with the keyboard and have visible focus; streaming panes use `aria-live="polite"`.
- [ ] Reduced motion disables the animations.

## Repo hygiene (when built in the A2UI repo)

- [ ] The client is a Yarn workspace with `build`, `lint`, `lint:fix`, `test`, `format`, `format:check`.
- [ ] Python follows the repo's Python guide (`.agents/skills/coding-principles/subskills/python/INDEX.md`). Imports are sorted and grouped, and there are no deep imports of package internals: only `a2ui.experimental.decision` and its public submodules.
- [ ] READMEs for the server and client give exact run commands for mock and each real backend.
- [ ] No `CHANGELOG.md` edits and no model identifiers in commits or PR text.
