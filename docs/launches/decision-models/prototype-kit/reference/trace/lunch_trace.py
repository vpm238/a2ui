import asyncio, json
from typing import Literal

from a2ui.builder.v1_0 import Action, Button, Card, Column, DynamicString, Row, Text
from a2ui.core.basic_catalog import BasicCatalog
from a2ui.experimental.decision import (
    ActionSpec, DecisionDistribution, ExpressSurfaceSpec, MockDecisionModel, QuestionKind,
)
from a2ui.experimental.decision.binder import ToolPointerBinder
from a2ui.experimental.decision.cascade import DecisionCascadeRouter
from a2ui.experimental.decision.gated import GatedTemplateEvaluator, GatedTemplateSpec
from a2ui.experimental.decision.prose import (
    DeterministicMockExtractor, FieldType, ProseSurfaceUpgrader, ProseTemplateSpec, TypedFieldSpec,
)
from a2ui.transformers.macros import macro

basic = BasicCatalog("v1.0")
out = {}

def dump(batches):
    rows = []
    for b in batches:
        for q in b.questions:
            rows.append({"id": q.id, "kind": q.kind.value, "prompt": q.prompt, "options": list(q.options)})
    return rows

def msgs(ms):
    return [m.model_dump(by_alias=True, exclude_none=True) for m in ms]

def model(script, keep=()):
    def scorer(q):
        if q.kind is QuestionKind.BOOLEAN:
            name = q.id.rsplit(":", 1)[-1]
            p = 0.9 if name in keep else 0.08
            return DecisionDistribution({"yes": p, "no": 1 - p})
        opts = list(q.candidates()) if hasattr(q, "candidates") else list(q.options)
        return DecisionDistribution({o: (0.9 if i == 0 else 0.1 / max(1, len(opts) - 1)) for i, o in enumerate(opts)})
    return MockDecisionModel(scripted_answers=script, scorer=scorer)

async def main():
    # 1. Host: cascade router, prune Basic catalog.
    m1 = model({"gate:needs_ui": 0.93, "route:tier": ("pruned_catalog", 0.81)},
               keep={"Card", "Column", "Row", "Text", "Button", "DateTimeInput", "List", "Icon"})
    router = DecisionCascadeRouter(m1)
    r = await router.route("Find a lunch spot near my 11:30 design review tomorrow and book it with Priya", [basic])
    kept = sorted(r.catalogs[0].components.keys()) if r.catalogs else []
    out["host"] = {"tier": r.tier.value, "needs_ui": r.needs_ui_probability, "catalog_total": len(basic.components),
                   "kept": kept, "questions": dump(m1.batches), "reason": r.reason}

    # 2. Receiving: binder fills a @macro from tool JSON.
    @macro()
    def TableOption(
        restaurant: DynamicString,
        walk_minutes: int,
        table_time: str,
        party_size: int,
        outdoor: bool = False,
        density: Literal["compact", "detailed"] = "detailed",
        on_book: Action | None = None,
    ) -> Card:
        """A restaurant table option with walking time, table time and a book button."""
        kids = [Text(text=restaurant), Text(text=f"{walk_minutes} min walk - table at {table_time} for {party_size}",
                variant="caption" if density == "compact" else "body")]
        if outdoor:
            kids.append(Text(text="Outdoor seating"))
        if on_book is not None:
            kids.append(Button(child=Text(text="Book"), action=on_book))
        return Card(child=Column(children=kids))
    key = "urn:demo:macros:TableOption"
    m2 = model({
        "select:target": (key, 0.94),
        f"bind:{key}:restaurant": ("/name", 0.95),
        f"bind:{key}:walk_minutes": ("/walkMinutes", 0.93),
        f"bind:{key}:table_time": ("/nextTable", 0.92),
        f"bind:{key}:party_size": ("/partySize", 0.9),
        f"bind:{key}:outdoor": 0.12,
        f"bind:{key}:density": ("detailed", 0.8),
        f"bind:{key}:on_book": ("book_table", 0.91),
    })
    binder = ToolPointerBinder(m2, transport_catalogs=[basic], macros=[TableOption], macro_catalog_id="urn:demo:macros")
    tool_json = {"name": "Luna Noodle Bar", "walkMinutes": 6, "nextTable": "12:45", "partySize": 2,
                 "apiKey": "sk_live_" + "7" * 40}
    b = await binder.bind_tool_output("Show the best table near the design review", "find_tables", tool_json,
                                      actions=[ActionSpec(id="book_table", label="Book")], surface_id="tables")
    out["receiving"] = {"target": b.target_id, "calls": b.decision_calls, "bindings": b.bindings,
                        "questions": dump(m2.batches), "messages": msgs(b.messages), "tool_json": {**tool_json, "apiKey": "sk_live_…"}}

    # 3. House special: gated invite card.
    comps = (
        {"id": "root", "component": "Card", "child": "col"},
        {"id": "col", "component": "Column", "children": ["title", "when", "travel", "place_in_person", "place_video", "send"]},
        {"id": "title", "component": "Text", "text": {"@path": "/title"}},
        {"id": "when", "component": "Text", "text": {"@path": "/time"}},
        {"id": "travel", "component": "Text", "text": {"@path": "/travelNote"},
         "@metadata": {"extensions": {"a2ui_gate": {"condition": "Show travel time when the meeting is in person and follows another meeting.", "threshold": 0.5}}}},
        {"id": "place_in_person", "component": "Text", "text": {"@path": "/place"},
         "@metadata": {"extensions": {"a2ui_variant": {"group": "location", "name": "in_person", "description": "Restaurant name and address.", "prompt": "Where does this meeting happen?"}}}},
        {"id": "place_video", "component": "Text", "text": "Video link added on send",
         "@metadata": {"extensions": {"a2ui_variant": {"group": "location", "name": "video", "description": "A video call link."}}}},
        {"id": "send_label", "component": "Text", "text": "Send invite"},
        {"id": "send", "component": "Button", "child": "send_label", "action": {"event": {"name": "send_invite"}}},
    )
    spec = GatedTemplateSpec(id="invite", description="Meeting invite card", components=comps, catalog_id=basic.catalog_id)
    m3 = model({"gate:travel": 0.91, "variant:location": ("in_person", 0.86)})
    ev = GatedTemplateEvaluator(m3, transport_catalogs=[basic], templates=[spec])
    g = await ev.evaluate("invite", "Lunch with Priya after the design review",
                          {"title": "Lunch with Priya", "time": "Thu 12:45", "travelNote": "6 min walk from Pier 57", "place": "Luna Noodle Bar"},
                          surface_id="invite")
    out["house"] = {"questions": dump(m3.batches), "pruned": sorted(g.pruned_component_ids), "messages": msgs(g.messages)}

    # 4. Waiter: prose upgrade.
    tmpl = ProseTemplateSpec(
        id="booking", description="Restaurant booking confirmation",
        surface=ExpressSurfaceSpec(id="booking", description="Booking confirmation",
            dsl='root = Card(Column([Text("Booked"), Text($/restaurant), Text($/time), Text($/guests)]))',
            required_paths=("/restaurant", "/time")),
        fields=(TypedFieldSpec("/restaurant", FieldType.TEXT, "Restaurant name"),
                TypedFieldSpec("/time", FieldType.TEXT, "Booking time"),
                TypedFieldSpec("/guests", FieldType.TEXT, "Guests", required=False)))
    m4 = model({"gate:has_structured_content": 0.95, "select:template": ("booking", 0.9)})
    ex = DeterministicMockExtractor({"/restaurant": "Luna Noodle Bar", "/time": "12:45", "/guests": "You and Priya"})
    up = ProseSurfaceUpgrader(m4, ex, transport_catalogs=[basic], templates=[tmpl])
    prose = "Done! I booked Luna Noodle Bar for you and Priya at 12:45. It's a 6 minute walk from Pier 57."
    p = await up.upgrade(prose, surface_id="booked")
    out["waiter"] = {"prose": prose, "abstained": p.abstained, "questions": dump(m4.batches), "messages": msgs(p.messages)}

    print(json.dumps(out, indent=1, default=str))

asyncio.run(main())
