-- Copyright 2024 Google LLC
--
-- Licensed under the Apache License, Version 2.0 (the "License");
-- you may not use this file except in compliance with the License.
-- You may obtain a copy of the License at
--
--     https://www.apache.org/licenses/LICENSE-2.0
--
-- Unless required by applicable law or agreed to in writing, software
-- distributed under the License is distributed on an "AS IS" BASIS,
-- WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
-- See the License for the specific language governing permissions and
-- limitations under the License.

import Craft.Model
import Lean.Data.Json

/-!
Reads the cases that `crates/craft-core/examples/model_cases.rs` prints, runs the model on each, and
compares what comes out with what came out of the engine.
-/

open Lean (Json)
open Craft

abbrev Read := Except String

def items (j : Json) : Read (List Json) := return (← j.getArr?).toList

partial def readPart (j : Json) : Read Part :=
  match j with
  | .str s => .ok (.key s)
  | _ => return .index (← j.getInt?)

def readParts' (j : Json) : Read Parts := do (← items j).mapM readPart

partial def readExpr (j : Json) : Read Expr := do
  let entries (j : Json) : Read (List (String × Expr)) := do
    (← items j).mapM fun e => return (← (← e.getArrVal? 0).getStr?, ← readExpr (← e.getArrVal? 1))
  let one ← j.getArrVal? 0 >>= Json.getStr?
  let at_ (i : Nat) := j.getArrVal? i
  let text (i : Nat) := at_ i >>= Json.getStr?
  match one with
  | "missing" => return .missing
  | "bool" => return .bool (← (← at_ 1).getBool?)
  | "int" => return .int (← (← at_ 1).getInt?)
  | "str" => return .str (← text 1)
  | "list" => return .list (← (← items (← at_ 1)).mapM readExpr)
  | "map" => return .map (← entries (← at_ 1))
  | "loop" => return .loop (← readExpr (← at_ 1)) (← readExpr (← at_ 2))
  | "switch" =>
    let cases ← (← items (← at_ 2)).mapM fun c => do
      let key ← c.getArrVal? 0
      let key ← if key.isNull then pure none else some <$> readExpr key
      return (key, ← readExpr (← c.getArrVal? 1))
    return .switch (← readExpr (← at_ 1)) cases
  | "call" => return .call (← text 1) (← entries (← at_ 2))
  | "builder" => return .builder (← text 1) (← readExpr (← at_ 2))
  | "args" => return .args (← readParts' (← at_ 1))
  | "data" => return .data (← readParts' (← at_ 1))
  | "media" => return .media (← readParts' (← at_ 1))
  | "event" => return .event (← readParts' (← at_ 1))
  | "state" => return .state (← readParts' (← at_ 1))
  | "builderArg" => return .builderArg (← text 1) (← readParts' (← at_ 2))
  | "loopVar" => return .loopVar (← (← at_ 1).getNat?) (← readParts' (← at_ 2))
  | "event!" => return .eventHandler (← text 1) (← entries (← at_ 2))
  | "set!" => return .setState (← readParts' (← at_ 1)) (← readExpr (← at_ 2))
  | other => .error s!"unknown expression {other}"

partial def readValue (j : Json) : Read Value := do
  match j with
  | .null => return .missing
  | .bool b => return .bool b
  | .str s => return .str s
  | .num _ => return .int (← j.getInt?)
  | .arr a => return .list (← a.toList.mapM readValue)
  | .obj o => return .map (← o.toList.mapM fun (k, v) => return (k, ← readValue v))

/-- State starts as plain values. -/
partial def plainOf : Expr → Value
  | .bool b => .bool b
  | .int i => .int i
  | .str s => .str s
  | .list es => .list (es.map plainOf)
  | .map es => .map (es.map fun (k, e) => (k, plainOf e))
  | _ => .missing

def readLibrary (j : Json) : Read Library := do
  if let .ok widgets := j.getObjVal? "primitives" then
    return .primitive (← (← items widgets).mapM Json.getStr?)
  let widgets ← (← items (← j.getObjVal? "widgets")).mapM fun w => do
    let state ← w.getObjVal? "state"
    let initial ← if state.isNull then pure none else
      match plainOf (← readExpr (.arr #[.str "map", state])) with
      | .map entries => pure (some entries)
      | _ => .error "state is a map"
    return (← (← w.getObjVal? "name").getStr?,
      Declaration.mk (← (← w.getObjVal? "exported").getBool?) initial
        (← readExpr (← w.getObjVal? "root")))
  return .template (← (← items (← j.getObjVal? "imports")).mapM Json.getStr?) widgets

def readRegistry (j : Json) : Read Registry := do
  let libraries ← (← items (← j.getObjVal? "libraries")).mapM fun l => do
    return (← (← l.getArrVal? 0).getStr?, ← readLibrary (← l.getArrVal? 1))
  let permissions ← (← items (← j.getObjVal? "permissions")).mapM fun p => do
    let given ← p.getArrVal? 1
    let names (key : String) : Read (List String) := do
      (← items (← given.getObjVal? key)).mapM Json.getStr?
    let permissions ← if given.isNull then pure none else
      some <$> (Permissions.mk <$> names "data" <*> names "events" <*> names "imports")
    return (← (← p.getArrVal? 0).getStr?, permissions)
  -- A library that nobody spoke of may use nothing.
  return ⟨libraries, fun name => (get permissions name).getD (some ⟨[], [], []⟩)⟩

/-- The functions that the cases use. -/
def standard : Standard
  | "absent" => some fun _ => .ok .missing
  | "orElse" => some fun a =>
    match (get a "value").getD .missing with
    | .missing => .ok ((get a "otherwise").getD .missing)
    | v => .ok v
  | "equals" => some fun a =>
    .ok (.bool (valueEquals ((get a "a").getD .missing) ((get a "b").getD .missing)))
  | "isSet" => some fun a =>
    match (get a "value").getD .missing with
    | .missing => .ok (.bool false)
    | _ => .ok (.bool true)
  | "not" => some fun a =>
    match get a "value" with
    | some (.bool b) => .ok (.bool !b)
    | _ => .ok .missing
  | "length" => some fun a =>
    match get a "value" with
    | some (.str s) => .ok (.int s.length)
    | some (.list l) => .ok (.int l.length)
    | _ => .ok .missing
  | _ => none

def hostFunction : String → String → Option (Entries → Except ErrorKind Value)
  | "bank", "pin" => some fun a => .ok (.list [.str "pin", (get a "given").getD .missing])
  | _, _ => none

/-! ## What came of it, as the engine's side writes it -/

def nameOf (n : WidgetName) : String := s!"{n.library}::{n.widget}"

def kindOf : ErrorKind → String
  | .unknownFunction => "unknownFunction"
  | .invalidArgument => "invalidArgument"
  | .functionFailed => "functionFailed"
  | .notAWidget => "notAWidget"
  | .recursiveWidget => "recursiveWidget"
  | .invalidValue => "invalidValue"
  | .notAllowed => "notAllowed"
  | .noState => "noState"
  | .outOfFuel => "outOfFuel"

def partsJson (p : Parts) : Json :=
  .arr (p.map fun | .key k => .str k | .index i => Lean.toJson i).toArray

mutual
partial def valueJson : Value → Json
  | .missing => .null
  | .bool b => .bool b
  | .int i => Lean.toJson i
  | .str s => .str s
  | .list vs => .arr (vs.map valueJson).toArray
  | .map es => entriesJson es
  | .event _ name p => .mkObj [("$event", .str name), ("with", payloadJson p)]
  | .setState _ o parts p => .mkObj [
      ("$set", .arr #[partsJson o.path, .str (nameOf o.widget), partsJson parts]),
      ("with", payloadJson p)]
  | .callHandler _ h p => .mkObj [("$call", valueJson h), ("with", payloadJson p)]
  | .sealed h => .mkObj [("$sealed", valueJson h)]
  | .hostHandler id => .mkObj [("$host", .str id)]
  | .widget .. | .builder .. | .hostWidget _ => .str "$notInATree"
partial def entriesJson (es : Entries) : Json := .mkObj (es.map fun (k, v) => (k, valueJson v))
partial def payloadJson : Payload → Json
  | .ready v => valueJson v
  | .atFire .. => .str "$atFire"
end

partial def treeJson : Tree → Json
  | .box _ t => treeJson t
  | .widget name a =>
    .mkObj [("$widget", .str (nameOf name)), ("with", .mkObj (a.map fun (k, t) => (k, treeJson t)))]
  | .error k => .mkObj [("$error", .str (kindOf k))]
  | .list ts => .arr (ts.map treeJson).toArray
  | .map ts => .mkObj (ts.map fun (k, t) => (k, treeJson t))
  | .builder .. => .str "$builder"
  | .handler v | .value v => valueJson v
  | .hostWidget id => .mkObj [("$hostWidget", .str id)]

/-- The handlers and builders, in the order of their names. -/
partial def find : Tree → List Tree
  | .box _ t => find t
  | .widget _ a | .map a =>
    (a.toArray.qsort (·.1 < ·.1)).toList.flatMap fun (_, t) => find t
  | .list ts => ts.flatMap find
  | t@(.handler _) | t@(.builder ..) => [t]
  | _ => []

/-- `Firing::replace`: a copy of a value with another one put in, if something was there. -/
partial def replace : Value → Parts → Value → Option Value
  | _, [], v => some v
  | .map es, .key k :: rest, v => do
    let old ← get es k
    return .map (insert es k (← replace old rest v))
  | .list vs, .index (.ofNat i) :: rest, v => do
    let old ← vs[i]?
    return .list (vs.set i (← replace old rest v))
  | _, _, _ => none

abbrev States := List (Owner × Value)

/-- `Firing::set`, for all that a handler did. The model doesn't say how state is stored. -/
def applyAll (now : States → Owner → Value) : List Fired → States → List Json → List Json →
    States × Json
  | [], states, events, errors =>
    (states, .mkObj [("events", .arr events.toArray), ("errors", .arr errors.toArray)])
  | f :: rest, states, events, errors =>
    let refuse (kind : String) := applyAll now rest states events (errors ++ [.str kind])
    match f with
    | .event _ name a =>
      applyAll now rest states (events ++ [.arr #[.str name, entriesJson a]]) errors
    | .host id a =>
      applyAll now rest states (events ++ [.arr #[.str s!"host {id}", entriesJson a]]) errors
    | .error k => refuse (kindOf k)
    | .setState _ _ _ .missing => refuse "absentValue"
    | .setState _ _ [] _ => refuse "unknownState"
    | .setState _ owner parts v =>
      match replace (now states owner) parts v with
      | some new => applyAll now rest ((owner, new) :: states) events errors
      | none => refuse "unknownState"

def fuel := 400

/-- What differs, if anything. -/
def check (j : Json) : Read (Option String) := do
  let registry ← readRegistry j
  let .map data ← readValue (← j.getObjVal? "data") | .error "data is a map"
  let media ← readValue (← j.getObjVal? "media")
  let root ← j.getObjVal? "root"
  let name : WidgetName := ⟨← (← root.getArrVal? 0).getStr?, ← (← root.getArrVal? 1).getStr?⟩
  let stored (states : States) (o : Owner) : Option Value :=
    (states.find? (·.1 = o)).map (·.2)
  let world (states : States) : World := ⟨data, media, stored states, hostFunction⟩
  let arguments : List (String × Outcome) := [("a", .ok (.str "x")),
    ("b", .ok (.list [.int 1, .int 2])), ("on", .ok (.hostHandler "on")),
    ("w", .ok (.hostWidget "w"))]
  let draw (states : States) : Tree :=
    expandWidget standard registry (world states) fuel [] name true arguments name.library []
  let same (what : String) (engine model : Json) : Option String :=
    if engine == model then none
    else some s!"{what}\n  engine {engine.compress}\n  model  {model.compress}"
  let first := draw []
  if let some difference := same "tree" (← j.getObjVal? "tree") (treeJson first) then
    return some difference
  let steps ← items (← j.getObjVal? "steps")
  let found := find first
  if min found.length 12 != steps.length then
    return some s!"{found.length} handlers and builders, not {steps.length}"
  for (step, tree) in steps.zip found do
    match tree with
    | .handler h =>
      let all := run standard registry (world []) fuel h
        [("value", .str "typed"), ("a", .str "typed")] []
      let now (states : States) (o : Owner) := stateOf registry (world states) o
      let (states, fired) := applyAll now all [] [] []
      if let some difference := same "fired" (← step.getObjVal? "fired") fired then
        return some difference
      if let some difference := same "after" (← step.getObjVal? "after") (treeJson (draw states)) then
        return some difference
    | .builder b path =>
      let built := expandItem standard registry (world []) fuel (path ++ [.index 0])
        (.map [("a", .str "item")]) b
      if let some difference := same "built" (← step.getObjVal? "built") (treeJson built) then
        return some difference
    | _ => return some "not a handler or a builder"
  return none

partial def loop (input : IO.FS.Stream) (ran steps differ : Nat) : IO (Nat × Nat × Nat) := do
  let line ← input.getLine
  if line.isEmpty then return (ran, steps, differ)
  let result := do
    let j ← Json.parse line
    let steps ← items (← j.getObjVal? "steps")
    return (← j.getObjVal? "seed", steps.length, ← check j)
  match result with
  | .error e => throw (.userError e)
  | .ok (_, n, none) => loop input (ran + 1) (steps + n) differ
  | .ok (seed, n, some difference) =>
    if differ < 5 then IO.println s!"seed {seed.compress}: {difference}"
    loop input (ran + 1) (steps + n) (differ + 1)

def main : IO UInt32 := do
  let (ran, steps, differ) ← loop (← IO.getStdin) 0 0 0
  IO.println s!"{ran} screens and {steps} steps on them: {differ} differ"
  return if differ == 0 && ran > 0 then 0 else 1
