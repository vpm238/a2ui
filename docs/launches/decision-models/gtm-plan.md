# Decision models in A2UI: launch plan

The launch tells developers that the A2UI Agent SDK can be extended through public interfaces, and that the first extension package, `a2ui-agent-experimental`, uses decision models to make agent UIs faster.

## Key messages

| Message                                                                       | Where it lands                                                                         |
| :---------------------------------------------------------------------------- | :------------------------------------------------------------------------------------- |
| "Try the experimental package, enjoy the speed, and let us know how it goes." | Blog intro and closing ask, guide, playground README, social posts                     |
| "A2UI is faster than I thought, and constantly getting faster."               | Brick track illustration, playground inspector timings, typeahead demo, video          |
| "I feel empowered to try extending the A2UI Agent SDKs."                      | Blog section on extensibility, extending guide cross-link, call for community packages |

The framing line for the blog: "We added a way to extend the A2UI Agent SDK, and we're using it to speed up A2UI with decision models."

## Story spine

1. Last month: swappable inference formats, and a first look at decision models building A2UI screens (jev2ui and Apparite).
2. Two things became clear: there are many ways to use decision models and people want libraries and guidance, and teams have domain-specific extensions (inference formats, catalog transformers, validators) they want to share.
3. Today: public extension interfaces in the Agent SDK, and the first extension package for experimenting with decision-model strategies.
4. Explained like you're five: the Storyteller (big LLM) and the Quick Helper (decision model) that only nods, points, or rates.
5. The toy box: five bricks that ship today (Gatekeeper, Shape Sorter, Dollhouse, Pop-up Book, Ask a Grown-up), plus Pretend Mode and the bravery dial.
6. They add up: one turn drawn as a train track with six stops.
7. The art of the possible: typeahead UI, where cards assemble while the user types.
8. Get started in five minutes, then tell us how it goes.

## Metaphor key

Use the same names everywhere (blog, video, demo, talks) so they stick.

| Metaphor       | Module and class                                    | Runs when                | What it takes off the big model                         |
| :------------- | :-------------------------------------------------- | :----------------------- | :------------------------------------------------------ |
| Quick Helper   | `DecisionModel`, `ask`, `yes_no`, `choice`, `score` | Anywhere                 | Writing out an answer to a question with known options  |
| Gatekeeper     | `cascade.DecisionCascadeRouter`                     | Before the big model     | Deciding whether UI is needed; reading the full catalog |
| Shape Sorter   | `binder.ToolPointerBinder`                          | When a tool returns JSON | Copying tool data into a layout                         |
| Dollhouse      | `gated.GatedTemplateEvaluator`                      | Building a known screen  | Writing a fixed layout                                  |
| Pop-up Book    | `prose.ProseSurfaceUpgrader`                        | After a text answer      | Deciding whether text deserves a card                   |
| Ask a Grown-up | `rpc.build_predicate_agent_functions`               | When the user clicks     | A full turn to check a risky action                     |
| Bravery dial   | `DecisionAnswer.pick(min_probability=...)`          | Every answer             | Nothing; it decides when to fall back                   |
| Pretend Mode   | `MockDecisionModel`                                 | Tests and CI             | Nothing; it removes network calls in tests              |
| Guess-ahead    | Not shipped (typeahead UI idea)                     | While the user types     | New capability, not a replaced job                      |

## Assets

| Asset                                          | Status in this change                                                                           | Owner | Notes                                                                                                           |
| :--------------------------------------------- | :---------------------------------------------------------------------------------------------- | :---- | :-------------------------------------------------------------------------------------------------------------- |
| Google Developers Blog post                    | Drafted: [`blog-post.md`](blog-post.md)                                                         | TBD   | Needs the fact-check below and blog-team formatting. Upload `additive-bricks.svg` as an image.                  |
| Brick track illustration                       | Drafted: [`additive-bricks.svg`](additive-bricks.svg)                                           | TBD   | Design team can redraw in brand style; keep the six stops and the staircase.                                    |
| Typeahead UI illustration (inspirational demo) | Drafted: [`typeahead-demo.html`](typeahead-demo.html)                                           | TBD   | Scripted, not a live model. Host it on a2ui.org or as a page linked from the blog.                              |
| Getting-started guide on a2ui.org              | Added: `docs/site/src/content/docs/guides/decision-models.mdx`                                  | TBD   | Code verified against `a2ui-agent-experimental` 0.1.0 with `MockDecisionModel`.                                 |
| Website updates                                | Added: sidebar entry, roadmap update, links from the extending guide and inference formats page | TBD   | See the PR for preview links.                                                                                   |
| Agent skill                                    | Added: `skills/a2ui-decision-models/SKILL.md`                                                   | TBD   | Helps a coding assistant pick a brick and wire it in.                                                           |
| Flutter client for the playground              | Not started                                                                                     | TBD   | Port `samples/client/lit/decision_playground` (or the restaurant finder sample) to Flutter with `a2ui_flutter`. |
| Video                                          | Script below                                                                                    | TBD   | Record against the playground with a live backend, plus the typeahead illustration.                             |
| In-person demo                                 | Plan below                                                                                      | TBD   | Conference booth or meetup.                                                                                     |
| Typeahead UI (autocomplete) write-up           | Wait                                                                                            | TBD   | Publish after a prototype runs on a real decision model. Say it will get faster "as decision models improve."   |

## Video script (about 3 minutes)

1. **Cold open (15 s).** Screen recording of the typeahead illustration. The sentence types itself, cards snap in, the log on the right fills with questions. Caption: "Zero big-model calls."
2. **The problem (20 s).** The big model writing a UI token by token, with a stopwatch. "A full screen takes seconds. Most of that is writing things a quicker helper could just pick."
3. **Explain it like I'm five (40 s).** The Storyteller and the Quick Helper, drawn as two characters. The Quick Helper only nods, points, and rates, and answers a whole stack of questions at once.
4. **The toy box (60 s).** Each brick gets ten seconds in the playground: Gatekeeper on "What's the capital of France?", Shape Sorter on the Host Health tool (show the API key disappearing), Dollhouse on Order Delayed vs. Delivered, Pop-up Book on Order Prose, Ask a Grown-up on the Bug Report form.
5. **They add up (25 s).** The brick track animation: bricks snap on, the staircase of big-model jobs drops to zero.
6. **Get started (20 s).** `pip install a2ui-agent-experimental`, `./run.sh mock`, the guide URL. Closing line: "Try it, enjoy the speed, tell us how it goes."

## In-person demo plan

- **Setup.** A laptop running the decision playground with a live decision backend, next to a phone running the Flutter client (once built). A second screen loops the typeahead illustration.
- **Visitor flow.** The visitor types a request into the typeahead illustration and watches cards appear. They then try the playground's Mode pills and see the inspector's per-question probabilities and timings.
- **The scheduling story.** "Lunch with Priya tomorrow" shows why in-person matters: the helper needs the previous meeting's location and end time, the walking time, and restaurant table availability. Switching to "video call" removes travel and moves the slot. Keep the sample data local so the demo works offline.
- **Offline fallback.** `./run.sh mock` runs with no network.

## Launch sequence

1. Merge the website updates and the skill.
2. Confirm `a2ui-agent-experimental` 0.1.0 is on PyPI and the playground runs from a clean checkout.
3. Publish the blog post with the illustration and a link to the hosted typeahead demo.
4. Post the video and social threads that link to the blog.
5. Two to four weeks later: Flutter client, then the typeahead UI write-up when the prototype runs on a real decision model.

## What to measure

- PyPI downloads of `a2ui-agent-experimental`.
- Page views of the decision models guide and the extending guide.
- GitHub issues and discussions that mention decision models or community extension packages.
- Playground runs reported in issues, and which bricks people use.

## Fact-check before publishing

These claims come from internal drafts and experiments. Confirm each one, or remove it, before the blog goes out.

- The previous post, "Fast, reliable A2UI, with swappable inference formats," was published last month (October 27, 2026, by search results) and links to jev2ui and Apparite. The fetch of developers.googleblog.com failed from the drafting environment, so the post's wording was not re-read.
- "Roughly 100 to 250 milliseconds" per decision batch comes from the internal idea catalog (87 to 250 ms). Confirm on the backend named in the post.
- "Several seconds" for big-model UI generation comes from the idea catalog (7 to 14 s median on `core_v1_0`).
- The Gemini Decisions API (`gemini-decision-1`) is named in the playground README and the guide. Confirm it is publicly available before naming it in the blog. The blog currently names only Jev.
- The decision-model inference format (`DecisionFormat`) and the archetype synthesizer are in draft PRs and are not in 0.1.0. The blog lists it under "What's next". The benchmark table from the earlier draft (451 vs. 5,422 input tokens) measures `DecisionFormat` and is left out for that reason.
- The guide and skill links (`a2ui.org/guides/decision-models/`, `skills/a2ui-decision-models`) go live only when this change merges upstream.
- Internal-only references from the source docs (internal short links, internal extraction models) are left out on purpose.
