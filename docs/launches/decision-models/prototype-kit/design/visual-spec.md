# Visual spec

The reference HTML is the source of truth for look and feel. Open [`../reference/decision-models-explained.html`](../reference/decision-models-explained.html) in a browser next to your build. Lift its CSS where you can. Tokens are in [`tokens.css`](tokens.css).

## Must match

- **Colour meaning everywhere:**
    - Red (`--llm`): the LLM wrote it.
    - Green (`--dec`): a decision built it.
    - Blue (`--msg`): A2UI messages and the user.
    - Grey dashed (`--off`): dropped, pruned or abstained.
    - Never use these colours for anything else.
- **Type:** Fredoka 600 for titles, names, numbers and small uppercase lane labels (12px, letter-spacing 0.06em). Nunito for text. JetBrains Mono for question ids, API names and JSON.
- **Three-lane grammar:** On the table, The helper is asked, Out comes. Lanes are `--soft` rounded panels inside a white `--card` with a 20px radius. At 900px and below, lanes stack.
- **Question row:** id in mono 11.5px muted on top; prompt left; answer right in green Fredoka. "no" answers use `--off`. Add a thin probability bar under the row, filled `--dec` to the probability; abstained rows show a dashed outline and the label "abstained".
- **Chips:** pill shape. Kept components are green on `--dec-soft`; dropped ones are struck through with a dashed border.
- **Surface labels in the Renderer pane:** uppercase Fredoka 11px, green "Built from decisions · surface "x"" or red "Written by the LLM (Express) · surface "x"".
- **Header band:** tomato `--llm` background, white text, max width 1180px.
- **Motion:** new rows and surfaces fade up 6px over 300ms. There's none with `prefers-reduced-motion`.

## Rendered A2UI surfaces

Use `@a2ui/lit`. Theme it to look like the reference's mini renderer:

- Cards are white with a 12px radius and a 1px `--line` border.
- The first Text in a card is Fredoka 16px; other text is 14px.
- Buttons are pills in `--msg`; disabled buttons use `--off`.
- DateTimeInput is a label over a bordered field.

Do the theming through the renderer's supported theming or styling hooks, not by forking components.

## Additions (not in the reference)

- **Backend pill and Live/Replay badge** in the header: pill style like `.chip`. Replay badge in `--msg-soft`.
- **Source tags** on question rows: tiny pills after the id. Colours:
    - A2UI package: grey
    - Catalog: blue
    - Your template: green
    - Tool JSON: amber `#f6b81a` on a light amber background
    - You wrote this: purple `#8a5cd6`
- **Latency strip:** horizontal bars, green for decision and red for LLM, with the ms value in Fredoka.
- **Copy Python button:** small secondary button, bottom right of each card.

## Screenshot review

Take screenshots at 1280×900 and 420×900, at device scale factor 2, in light and dark. Compare against `reference/techniques.png` and `reference/demo-lunch-order.png`. Differences in data are expected. Differences in structure, spacing rhythm, colour meaning or type are bugs.
