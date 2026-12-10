# Decision models launch kit

Launch materials for `a2ui-agent-experimental`, the first extension package built on the public A2UI Agent SDK extension interfaces.

- [`gtm-plan.md`](gtm-plan.md): key messages, metaphor key, asset status, video script, in-person demo plan, and the fact-check list to clear before publishing.
- [`blog-post.md`](blog-post.md): draft Google Developers Blog post.
- [`decision-models-explained.html`](decision-models-explained.html): the explainer. It covers the mental model (the LLM writes, the decision model only points), one three-lane picture per technique (on the table, the question asked, what A2UI comes out), and a step-through demo of one order that uses all five. Values for steps 1 to 4 come from a real run with a scripted model; the predicate step is illustrative.
- [`techniques.png`](techniques.png) and [`demo-lunch-order.png`](demo-lunch-order.png): static exports of that page's technique pictures and finished demo, for the blog and slides.
- [`kitchen-map.html`](kitchen-map.html) and [`kitchen-map.svg`](kitchen-map.svg): the restaurant illustration of the five shipped strategies (interactive page and static image for the blog). Regenerate the SVG from the page with `window.__kitchenSvg(true)`.
- [`additive-bricks.svg`](additive-bricks.svg): illustration of how the strategies snap onto one agent turn.
- [`typeahead-demo.html`](typeahead-demo.html): a self-contained page that illustrates typeahead UI and lets readers toggle the strategy bricks. Open it in a browser. Its answers are scripted; it does not call a model.
- [`prototype-kit/`](prototype-kit/): PRD, specs, design tokens, golden trace and replay fixtures for building the explainer and lunch-order demo as live pages on real decision models. Start with its `AGENT_BRIEF.md`.

The public guide is at `docs/site/src/content/docs/guides/decision-models.mdx`, and the coding-assistant skill is at `skills/a2ui-decision-models/SKILL.md`.
