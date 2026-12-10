# Scenario: lunch with Priya

The fixtures every step and card share. Working Python for all of them is in [`../reference/trace/lunch_trace.py`](../reference/trace/lunch_trace.py), and its output is [`../reference/trace/lunch_trace.json`](../reference/trace/lunch_trace.json). Move these into a `scenario.py` module on the server.

## Canonical texts

| Thing                  | Text                                                                                            |
| :--------------------- | :---------------------------------------------------------------------------------------------- |
| User request (default) | `Schedule lunch with Priya Thursday near the office`                                            |
| Binder intent          | `Show the best table near the design review`                                                    |
| Gated intent           | `Lunch with Priya after the design review`                                                      |
| LLM booking reply      | `Done! I booked Luna Noodle Bar for you and Priya at 12:45. It's a 6 minute walk from Pier 57.` |
| Note typed before send | `Lunch? My treat`                                                                               |

The reference HTML shows slightly different wording in places. **The trace is canonical.** Use the texts above.

## Catalog

`BasicCatalog("v1.0")`, 18 components: Text, Image, Icon, Video, AudioPlayer, Row, Column, List, Card, Tabs, Modal, Divider, Button, TextField, CheckBox, ChoicePicker, Slider, DateTimeInput.

## Tool: `find_tables`

A deterministic fake. Args: `near` (string), `time` (ISO string), `partySize` (int). Returns:

```json
{"name": "Luna Noodle Bar", "walkMinutes": 6, "nextTable": "12:45", "partySize": 2, "apiKey": "sk_live_…"}
```

The `apiKey` field is in the raw output on purpose, so the binder's redaction shows. Page A's binder card lets the user edit this JSON. Keep a short list of alternates in fixtures (for example "Green Fig", 9 min, 13:00) for experimentation.

## Macro: `TableOption`

Seven parameters: `restaurant: DynamicString`, `walk_minutes: int`, `table_time: str`, `party_size: int`, `outdoor: bool = False`, `density: Literal["compact", "detailed"] = "detailed"`, `on_book: Action | None = None`. Registered with `macro_catalog_id="urn:demo:macros"`, so its target id is `urn:demo:macros:TableOption`. Available action: `ActionSpec(id="book_table", label="Book")`.

## Gated template: `invite`

Eight components: root Card, col Column, title, when, travel, place_in_person, place_video, send (plus send_label).

- `travel` carries `a2ui_gate`: `{"condition": "Show travel time when the meeting is in person and follows another meeting.", "threshold": 0.5}`.
- `place_in_person` and `place_video` carry `a2ui_variant` with group `location`; the in-person one holds the prompt `Where does this meeting happen?`.

The payload is `{"title": "Lunch with Priya", "time": "Thu 12:45", "travelNote": "6 min walk from Pier 57", "place": "Luna Noodle Bar"}`. In the live version, build `time`, `travelNote` and `place` from the binder's bound values rather than hard-coding them.

## Prose template: `booking`

An `ExpressSurfaceSpec` with the DSL `root = Card(Column([Text("Booked"), Text($/restaurant), Text($/time), Text($/guests)]))`, `required_paths=("/restaurant", "/time")`. Fields: `/restaurant` (TEXT, required), `/time` (TEXT, required), `/guests` (TEXT, optional).

Note: in the trace, `/guests` is extracted as "You and Priya", but the grounding check drops it because the reply says "you and Priya". The Booked card shows only restaurant and time. **Keep this behaviour visible:** it is a good example of "a missing field beats a wrong one". Show dropped fields as struck-through chips in the Questions pane.

## Predicate: `note_is_polite`

```python
NamedPredicateSpec(
    name="note_is_polite",
    question_prompt="Is this note to a colleague polite and appropriate to send with a meeting invite?",
    max_input_length=2000,
    timeout_seconds=5.0,
)
```

The invite surface gets a `TextField` bound to `/note`. The Send invite button is disabled until `note_is_polite` returns true. Wire it with `catalog.copy_with(agent_functions=...)`. Don't put the question text in any client bundle.

## Mock answers

Use the `scripted_answers` and `scorer` in `lunch_trace.py`. The scorer keeps exactly these 8 components: Button, Card, Column, DateTimeInput, Icon, List, Row, Text.

For the "unsure" preset, use the same scripts with the deciding answer's probability lowered to 0.42. Set each technique's confidence threshold explicitly in the server config (for example `CascadeConfig(template_min_confidence=0.7)`, and `pick(min_probability=0.8)` style thresholds elsewhere), so the abstain path triggers predictably. Check each technique's defaults in its config class rather than assuming a shared value.
