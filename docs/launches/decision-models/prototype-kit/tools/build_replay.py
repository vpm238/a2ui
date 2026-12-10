"""Builds fixtures/lunch_order.events.ndjson from reference/trace/lunch_trace.json.

The replay stream uses the event envelope in specs/server-api.md. Timings are
illustrative mock timings, so the UI must label replay as "Replay".
Run: python3 tools/build_replay.py  (from the kit root)
"""

import json
import pathlib

ROOT = pathlib.Path(__file__).resolve().parent.parent
trace = json.loads((ROOT / "reference/trace/lunch_trace.json").read_text())
canned = json.loads((ROOT / "fixtures/llm_canned.json").read_text())

PACKAGE_IDS = {"gate:needs_ui", "route:tier", "select:target", "gate:has_structured_content", "select:template"}


def source(qid: str) -> str:
    if qid in PACKAGE_IDS:
        return "package"
    if qid.startswith("prune:"):
        return "catalog"
    if qid.startswith(("bind:", "gate:", "variant:", "route:template")):
        return "template"
    return "developer"


def scripted(qid, kept):
    """Mock answers matching reference/trace/lunch_trace.py."""
    table = {
        "gate:needs_ui": ("yes", 0.93), "route:tier": ("pruned_catalog", 0.81),
        "select:target": ("urn:demo:macros:TableOption", 0.94),
        "gate:travel": ("yes", 0.91), "variant:location": ("in_person", 0.86),
        "gate:has_structured_content": ("yes", 0.95), "select:template": ("booking", 0.9),
        "note_is_polite": ("yes", 0.97),
    }
    if qid in table:
        return table[qid]
    if qid.startswith("prune:"):
        name = qid.rsplit(":", 1)[-1]
        return ("yes", 0.9) if name in kept else ("no", 0.92)
    return None


events, seq, t = [], 0, 0.0


def emit(step, typ, data, dt=0.0):
    global seq, t
    t += dt
    seq += 1
    events.append({"v": 1, "seq": seq, "tMs": round(t, 1), "step": step, "type": typ, "data": data})


def batch(step, qs, answers, latency, bid):
    emit(step, "decision.batch", {"batchId": bid, "questions": [
        {"id": q["id"], "kind": q["kind"], "prompt": q["prompt"], "options": q["options"],
         "source": source(q["id"]), **({"optionSource": "tool_json"} if q["id"].startswith("bind:") and q["options"] and q["options"][0].startswith("/") else {})}
        for q in qs]}, 40)
    emit(step, "decision.answers", {"batchId": bid, "latencyMs": latency, "backend": "mock", "answers": answers}, latency)


def surface(step, msgs, origin):
    for m in msgs:
        sid = next(v["surfaceId"] for k, v in m.items() if k != "version")
        emit(step, "a2ui.message", {"surfaceId": sid, "origin": origin, "message": m}, 30)


h, r, g, w = trace["host"], trace["receiving"], trace["house"], trace["waiter"]
kept = set(h["kept"])

# 1 router
emit("router", "step.started", {"technique": "cascade", "title": "Cascade router", "backend": "mock"})
emit("router", "chat.message", {"role": "user", "author": "user", "text": "Schedule lunch with Priya Thursday near the office"}, 10)
ans = []
for q in h["questions"]:
    top, p = scripted(q["id"], kept)
    ans.append({"id": q["id"], "top": top, "probability": p, "abstained": False})
batch("router", h["questions"], ans, 160.0, "b1")
emit("router", "chat.message", {"role": "decision", "author": "decision", "text": f"Router: needs UI, pruned catalog, {len(kept)} of {h['catalog_total']} components"}, 10)
emit("router", "llm.call", {"purpose": "express_form", "latencyMs": 0, "canned": True, "promptComponents": len(kept)}, 10)
emit("router", "chat.message", {"role": "assistant", "author": "canned_llm", "text": "The LLM writes the scheduling form in Express, with 8 components in its prompt."}, 10)
surface("router", canned["express_form"]["messages"], "llm")
emit("router", "step.completed", {"counts": {"answers": 20, "decisionSurfaces": 0, "llmSurfaces": 1}, "decisionMs": 160.0, "llmMs": 0}, 10)

# 2 binder
emit("binder", "step.started", {"technique": "binder", "title": "Tool-pointer binder", "backend": "mock"})
emit("binder", "tool.output", {"tool": "find_tables", "args": {"near": "Pier 57", "time": "2026-12-10T12:30", "partySize": 2},
                               "output": {k: v for k, v in r["tool_json"].items() if k != "apiKey"}, "redactedKeys": ["apiKey"]}, 20)
ans = []
for q in r["questions"]:
    if q["id"] == "select:target":
        ans.append({"id": q["id"], "top": r["target"], "probability": 0.94, "abstained": False})
        continue
    slot = q["id"].rsplit(":", 1)[-1]
    # Scripted answers from lunch_trace.py: what the model picked, then what the binder bound.
    top, p = {
        "restaurant": ("/name", 0.95), "walk_minutes": ("/walkMinutes", 0.93),
        "table_time": ("/nextTable", 0.92), "party_size": ("/partySize", 0.9),
        "outdoor": ("no", 0.88), "density": ("detailed", 0.8), "on_book": ("book_table", 0.91),
    }[slot]
    ans.append({"id": q["id"], "top": top, "probability": p, "abstained": False, "bound": r["bindings"][slot]})
batch("binder", r["questions"], ans, 140.0, "b2")
emit("binder", "chat.message", {"role": "decision", "author": "decision", "text": "Binder: apiKey removed, TableOption filled"}, 10)
surface("binder", r["messages"], "decision")
emit("binder", "step.completed", {"counts": {"answers": 28, "decisionSurfaces": 1, "llmSurfaces": 1}, "decisionMs": 140.0, "llmMs": 0}, 10)

# 3 gated
emit("gated", "step.started", {"technique": "gated", "title": "Gated template", "backend": "mock"})
ans = [{"id": q["id"], "top": scripted(q["id"], kept)[0], "probability": scripted(q["id"], kept)[1], "abstained": False} for q in g["questions"]]
batch("gated", g["questions"], ans, 90.0, "b3")
emit("gated", "chat.message", {"role": "decision", "author": "decision", "text": "Invite template: travel on, in-person variant, video row pruned (" + ", ".join(g["pruned"]) + ")"}, 10)
surface("gated", g["messages"], "decision")
emit("gated", "step.completed", {"counts": {"answers": 30, "decisionSurfaces": 2, "llmSurfaces": 1}, "decisionMs": 90.0, "llmMs": 0}, 10)

# 4 prose
emit("prose", "step.started", {"technique": "prose", "title": "Prose upgrader", "backend": "mock"})
emit("prose", "chat.message", {"role": "user", "author": "user", "text": "Taps Book"}, 10)
emit("prose", "llm.call", {"purpose": "prose_reply", "latencyMs": 0, "canned": True}, 10)
emit("prose", "chat.message", {"role": "assistant", "author": "canned_llm", "text": w["prose"]}, 10)
ans = [{"id": q["id"], "top": scripted(q["id"], kept)[0], "probability": scripted(q["id"], kept)[1], "abstained": False} for q in w["questions"]]
batch("prose", w["questions"], ans, 95.0, "b4")
emit("prose", "chat.message", {"role": "decision", "author": "decision", "text": "Prose upgrader: record found, booking card (/guests dropped by the grounding check)"}, 10)
surface("prose", w["messages"], "decision")
emit("prose", "step.completed", {"counts": {"answers": 32, "decisionSurfaces": 3, "llmSurfaces": 1}, "decisionMs": 95.0, "llmMs": 0}, 10)

# 5 rpc
emit("rpc", "step.started", {"technique": "rpc", "title": "Predicate RPC", "backend": "mock"})
emit("rpc", "chat.message", {"role": "user", "author": "user", "text": "Types a note: \"Lunch? My treat\" and taps Send invite"}, 10)
batch("rpc", [{"id": "note_is_polite", "kind": "boolean", "prompt": "(kept on the server)", "options": []}],
      [{"id": "note_is_polite", "top": "yes", "probability": 0.97, "abstained": False}], 70.0, "b5")
emit("rpc", "chat.message", {"role": "decision", "author": "decision", "text": "Renderer called note_is_polite: true. Send invite enabled."}, 10)
emit("rpc", "step.completed", {"counts": {"answers": 33, "decisionSurfaces": 3, "llmSurfaces": 1}, "decisionMs": 70.0, "llmMs": 0}, 10)

out = ROOT / "fixtures/lunch_order.events.ndjson"
out.write_text("".join(json.dumps(e, separators=(",", ":")) + "\n" for e in events))
print(f"wrote {len(events)} events to {out.relative_to(ROOT)}")
