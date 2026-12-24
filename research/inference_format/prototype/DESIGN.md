# Design of frames

A frame is a small HTML page inside the app. It looks like the rest of the screen, and has no network.

- Colours, as CSS variables that are already there: `--surface` (the card's ground), `--ink` (text), `--soft` (secondary text), `--line` (borders), `--accent` (what matters most, once), `--accent-ink` (text on it). They follow light and dark. Never write other colours, except shades for a drawing made with `color-mix()`.
- Type: the page's font is set. Text is 15px, small labels 13px, nothing smaller. Weight 600 for the one thing to read first. Sentence case.
- Space: 8, 12 or 16px. The frame has no margin and no border of its own. Corners are 10px.
- It must work from 300 to 700px wide. Draw canvases at `devicePixelRatio`.
- Controls are at least 44px high, and work with touch, mouse and keyboard. No motion under `prefers-reduced-motion`.
- No heading that repeats the text above the frame.
