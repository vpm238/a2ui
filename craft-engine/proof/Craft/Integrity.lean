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

/-!
# Hostile templates can't forge an action

1. A guest gets no powers but its own and those it was handed (`no_new_powers`).
2. Firing uses only the powers in a handler (`firing_uses_only_its_powers`).
3. A sealed handler sends what its author wrote (`sealed_handler_keeps_its_arguments`,
   `sealed_event_keeps_its_argument`).
-/

namespace Craft

/-! ## Powers -/

inductive Power where
  /-- Send this event, as this library. -/
  | event (library name : String)
  /-- Change the state of this instance. -/
  | setState (owner : Owner)
  /-- Call this handler of the app's. -/
  | host (id : String)
  /-- Run code of this library, as this instance. -/
  | run (library : String) (owner : Option Owner)

mutual
/-- All powers in `value`, however deep, are in `P`. -/
inductive Only (P : Power → Prop) : Value → Prop where
  | missing : Only P .missing
  | bool (b : Bool) : Only P (.bool b)
  | int (i : Int) : Only P (.int i)
  | str (s : String) : Only P (.str s)
  | list {a : List Value} : OnlyItems P a → Only P (.list a)
  | map {a : Entries} : OnlyEntries P a → Only P (.map a)
  | widget {a : List (String × Outcome)} (name : WidgetName) (t : Bool) (site : String)
      (chain : List WidgetName) : OnlyOutcomes P a → Only P (.widget name t a site chain)
  | builder {env : Env} (argument : String) (body : Expr) :
      OnlyEnv P env → Only P (.builder argument body env)
  | event {p : Payload} (by_ name : String) :
      P (.event by_ name) → OnlyPayload P p → Only P (.event by_ name p)
  | setState {p : Payload} (by_ : String) (owner : Owner) (parts : Parts) :
      P (.setState owner) → OnlyPayload P p → Only P (.setState by_ owner parts p)
  | callHandler {h : Value} {p : Payload} (by_ : String) :
      Only P h → OnlyPayload P p → Only P (.callHandler by_ h p)
  | sealed {h : Value} : Only P h → Only P (.sealed h)
  | hostWidget (id : String) : Only P (.hostWidget id)
  | hostHandler (id : String) : P (.host id) → Only P (.hostHandler id)
inductive OnlyItems (P : Power → Prop) : List Value → Prop where
  | nil : OnlyItems P []
  | cons {a : Value} {as : List Value} : Only P a → OnlyItems P as → OnlyItems P (a :: as)
inductive OnlyEntries (P : Power → Prop) : Entries → Prop where
  | nil : OnlyEntries P []
  | cons {a : Value} {as : Entries} (k : String) :
      Only P a → OnlyEntries P as → OnlyEntries P ((k, a) :: as)
inductive OnlyOutcomes (P : Power → Prop) : List (String × Outcome) → Prop where
  | nil : OnlyOutcomes P []
  | ok {a : Value} {as : List (String × Outcome)} (k : String) :
      Only P a → OnlyOutcomes P as → OnlyOutcomes P ((k, .ok a) :: as)
  | failed {as : List (String × Outcome)} (k : String) (e : ErrorKind) :
      OnlyOutcomes P as → OnlyOutcomes P ((k, .failed e) :: as)
inductive OnlyPayload (P : Power → Prop) : Payload → Prop where
  | ready {a : Value} : Only P a → OnlyPayload P (.ready a)
  | atFire {env : Env} (isMap : Bool) (body : Expr) :
      OnlyEnv P env → OnlyPayload P (.atFire isMap body env)
inductive OnlyEnv (P : Power → Prop) : Env → Prop where
  | mk {a : List (String × Outcome)} {l : List Value} {p : Entries} (library decl : String)
      (owner : Option Owner) (chain : List WidgetName) :
      P (.run library owner) → OnlyOutcomes P a → OnlyItems P l → OnlyEntries P p →
      OnlyEnv P (.mk library decl a owner chain l p)
end

/-- Whoever can run a library's code has that library's powers, and no more. -/
structure Closed (r : Registry) (P : Power → Prop) : Prop where
  event : ∀ library owner name, P (.run library owner) → mayFire r library name = true →
    P (.event library name)
  setState : ∀ library o, P (.run library (some o)) → P (.setState o)

theorem OnlyEntries.get {P : Power → Prop} {k : String} {v : Value} : ∀ {a : Entries},
    OnlyEntries P a → Craft.get a k = some v → Only P v
  | _, .nil, h => by simp [Craft.get] at h
  | _, .cons n h hs, e => by
    by_cases c : n = k
    · simp [Craft.get, c] at e; subst e; exact h
    · simp [Craft.get, c] at e; exact hs.get e

theorem OnlyItems.get {P : Power → Prop} {v : Value} : ∀ {a : List Value} {i : Nat},
    OnlyItems P a → a[i]? = some v → Only P v
  | _, _, .nil, h => by simp at h
  | _, 0, .cons h _, e => by simp at e; subst e; exact h
  | _, _ + 1, .cons _ hs, e => hs.get (by simpa using e)

theorem OnlyItems.append {P : Power → Prop} {b : List Value} : ∀ {a : List Value},
    OnlyItems P a → OnlyItems P b → OnlyItems P (a ++ b)
  | _, .nil, h => h
  | _, .cons h hs, i => .cons h (hs.append i)

theorem Only.read {P : Power → Prop} : ∀ (parts : Parts) {v : Value}, Only P v →
    Only P (readParts v parts)
  | [], _, h => by simpa [readParts] using h
  | part :: rest, v, h => by
    cases h with
    | list hs =>
      rename_i items
      cases part with
      | key _ => simpa [readParts] using Only.missing
      | index i =>
        cases i with
        | negSucc _ => simpa [readParts] using Only.missing
        | ofNat i =>
          cases e : items[i]? with
          | none => simp only [readParts, e]; exact .missing
          | some x => simp only [readParts, e]; exact Only.read rest (hs.get e)
    | map hs =>
      rename_i entries
      cases part with
      | index _ => simpa [readParts] using Only.missing
      | key k =>
        cases e : Craft.get entries k with
        | none => simp only [readParts, e]; exact .missing
        | some x => simp only [readParts, e]; exact Only.read rest (hs.get e)
    | _ => simpa [readParts] using Only.missing

theorem OnlyOutcomes.all {P : Power → Prop} {vs : Entries} : ∀ {a : List (String × Outcome)},
    OnlyOutcomes P a → allArguments a = .ok vs → OnlyEntries P vs
  | _, .nil, e => by simp [allArguments] at e; subst e; exact .nil
  | _, .failed _ _ _, e => by simp [allArguments] at e
  | _, .ok k h hs, e => by
    simp only [allArguments] at e
    split at e
    · next x => cases e; exact .cons k h (hs.all x)
    · cases e

theorem OnlyOutcomes.get {P : Power → Prop} {k : String} {v : Value} :
    ∀ {a : List (String × Outcome)}, OnlyOutcomes P a → Craft.get a k = some (.ok v) → Only P v
  | _, .nil, h => by simp [Craft.get] at h
  | _, .ok n h hs, e => by
    by_cases c : n = k
    · simp [Craft.get, c] at e; subst e; exact h
    · simp [Craft.get, c] at e; exact hs.get e
  | _, .failed n _ hs, e => by
    by_cases c : n = k
    · simp [Craft.get, c] at e
    · simp [Craft.get, c] at e; exact hs.get e

mutual
theorem Only.plain {P : Power → Prop} : ∀ {v : Value}, isPlain false v = true → Only P v
  | .missing, _ => .missing
  | .bool _, _ => .bool _
  | .int _, _ => .int _
  | .str _, _ => .str _
  | .list _, p => .list (OnlyItems.plain (by simpa [isPlain] using p))
  | .map _, p => .map (OnlyEntries.plain (by simpa [isPlain] using p))
  | .widget .., p | .builder .., p | .event .., p | .setState .., p | .callHandler .., p
  | .sealed _, p | .hostWidget _, p | .hostHandler _, p => by simp [isPlain] at p
theorem OnlyItems.plain {P : Power → Prop} : ∀ {a : List Value}, areItemsPlain false a = true →
    OnlyItems P a
  | [], _ => .nil
  | _ :: _, p => by
    simp [areItemsPlain] at p
    exact .cons (Only.plain p.1) (OnlyItems.plain p.2)
theorem OnlyEntries.plain {P : Power → Prop} : ∀ {a : Entries}, areEntriesPlain false a = true →
    OnlyEntries P a
  | [], _ => .nil
  | (_, _) :: _, p => by
    simp [areEntriesPlain] at p
    exact .cons _ (Only.plain p.1) (OnlyEntries.plain p.2)
end

mutual
theorem Only.seal {P : Power → Prop} : ∀ {v : Value}, Only P v → Only P (sealValue v)
  | _, .missing => .missing
  | _, .bool _ => .bool _
  | _, .int _ => .int _
  | _, .str _ => .str _
  | _, .list h => .list h.seal
  | _, .map h => .map h.seal
  | _, .widget n t s c h => .widget n t s c h
  | _, .builder a b h => .builder a b h
  | _, .event b n h p => .sealed (.event b n h p)
  | _, .setState b o p h q => .sealed (.setState b o p h q)
  | _, .callHandler b h p => .sealed (.callHandler b h p)
  | _, .sealed h => .sealed h
  | _, .hostWidget _ => .hostWidget _
  | _, .hostHandler _ h => .sealed (.hostHandler _ h)
theorem OnlyItems.seal {P : Power → Prop} : ∀ {a : List Value}, OnlyItems P a →
    OnlyItems P (sealItems a)
  | _, .nil => .nil
  | _, .cons h hs => .cons h.seal hs.seal
theorem OnlyEntries.seal {P : Power → Prop} : ∀ {a : Entries}, OnlyEntries P a →
    OnlyEntries P (sealEntries a)
  | _, .nil => .nil
  | _, .cons _ h hs => .cons _ h.seal hs.seal
end

/-- A world whose data, state and screen are values, not widgets or handlers. The engine checks
this when the app sets them, and when a handler changes state. -/
structure PlainWorld (r : Registry) (w : World) : Prop where
  data : areEntriesPlain false w.data = true
  media : isPlain false w.media = true
  state : ∀ o, isPlain false (stateOf r w o) = true

theorem checkPayload_plain {m : Bool} {v x : Value} (h : checkPayload m v = .ok x) :
    isPlain false x = true := by
  unfold checkPayload at h
  split at h
  · next p => split at h <;> cases h <;> exact p
  · cases h

theorem apply_plain {f : Entries → Except ErrorKind Value} {vs : Entries} {x : Value}
    (h : apply f vs = .ok x) : isPlain false x = true := by
  unfold apply at h
  split at h
  · split at h
    · next p => cases h; exact p
    · cases h
  · cases h

theorem areEntriesPlain_filter (f : String × Value → Bool) : ∀ a : Entries,
    areEntriesPlain false a = true → areEntriesPlain false (a.filter f) = true
  | [], _ => rfl
  | (k, v) :: rest, p => by
    simp [areEntriesPlain] at p
    have := areEntriesPlain_filter f rest p.2
    simp only [List.filter]
    split
    · simp [areEntriesPlain, p.1, this]
    · exact this

theorem Only.data {P : Power → Prop} {r : Registry} {w : World} (plain : PlainWorld r w)
    {library : String} {parts : Parts} {x : Value}
    (h : readData r w library parts = .ok x) : Only P x := by
  have all : Only P (.map w.data) := .map (.plain plain.data)
  unfold readData at h
  split at h
  · cases h; exact all.read _
  · split at h
    · cases h; exact .map (.plain (areEntriesPlain_filter _ _ plain.data))
    · split at h
      · cases h; exact all.read _
      · cases h
    · cases h

structure Kept (P : Power → Prop) (s : Standard) (r : Registry) (w : World) (n : Nat) : Prop where
  eval : ∀ {env ev e x}, OnlyEnv P env → (∀ v, ev = some v → Only P v) →
    eval s r w n env ev e = .ok x → Only P x
  payload : ∀ {env ev m e x}, OnlyEnv P env → (∀ v, ev = some v → Only P v) →
    evalPayload s r w n env ev m e = .ok x → OnlyPayload P x
  items : ∀ {env ev es x}, OnlyEnv P env → (∀ v, ev = some v → Only P v) →
    evalItems s r w n env ev es = .ok x → OnlyItems P x
  loop : ∀ {env ev e vs x}, OnlyEnv P env → (∀ v, ev = some v → Only P v) → OnlyItems P vs →
    evalLoop s r w n env ev e vs = .ok x → OnlyItems P x
  entries : ∀ {env ev c es x}, OnlyEnv P env → (∀ v, ev = some v → Only P v) →
    evalEntries s r w n env ev c es = .ok x → OnlyEntries P x
  arguments : ∀ {env ev c es}, OnlyEnv P env → (∀ v, ev = some v → Only P v) →
    OnlyOutcomes P (evalArguments s r w n env ev c es)
  cases : ∀ {env ev i o es x}, OnlyEnv P env → (∀ v, ev = some v → Only P v) →
    evalCases s r w n env ev i o es = .ok x → Only P x

variable {P : Power → Prop} {s : Standard} {r : Registry} {w : World}

theorem eval_kept (closed : Closed r P) (plain : PlainWorld r w) (n : Nat)
    (ih : Kept P s r w n) {env : Env} {ev : Option Value} {e : Expr} {x : Value}
    (env' : OnlyEnv P env) (ev' : ∀ v, ev = some v → Only P v)
    (h : eval s r w (n + 1) env ev e = .ok x) : Only P x := by
  cases env' with
  | mk lib decl owner chain power arguments loops builders =>
  have env' := OnlyEnv.mk lib decl owner chain power arguments loops builders
  cases e <;> simp only [eval] at h
  case missing => cases h; exact .missing
  case bool => cases h; exact .bool _
  case int => cases h; exact .int _
  case str => cases h; exact .str _
  case loop => cases h
  case list => split at h <;> cases h; next i => exact .list (ih.items env' ev' i)
  case map => split at h <;> cases h; next i => exact .map (ih.entries env' ev' i)
  case switch =>
    split at h
    · split at h
      · exact ih.cases env' ev' h
      · cases h
    · cases h
  case args parts =>
    unfold readArguments at h
    split at h
    · split at h <;> cases h; next i => exact .map (arguments.all i)
    · split at h <;> cases h
      · next i => exact (arguments.get i).read _
      · exact .missing
    · cases h; exact .missing
  case data => exact .data plain h
  case media => cases h; exact (Only.plain plain.media).read _
  case state =>
    split at h <;> cases h
    · exact (Only.plain (plain.state _)).read _
    · exact .missing
  case event => split at h <;> cases h; exact (ev' _ rfl).read _
  case loopVar => split at h <;> cases h; next i => exact (loops.get i).read _
  case builderArg => split at h <;> cases h; next i => exact (builders.get i).read _
  case builder => cases h; exact .builder _ _ env'
  case eventHandler name _ =>
    split at h
    · next may =>
      split at h <;> cases h
      next i => exact .event _ _ (closed.event _ _ name power may) (ih.payload env' ev' i)
    · cases h
  case setState =>
    split at h
    · cases h
    · split at h <;> cases h
      next i => exact .setState _ _ _ (closed.setState _ _ power) (ih.payload env' ev' i)
  case call =>
    split at h
    · split at h <;> cases h; exact .missing
    · cases h
    · split at h
      · cases h
      · next i =>
        split at h
        · split at h <;> cases h
          next j => exact .callHandler _ (ih.eval env' ev' i) (ih.payload env' ev' j)
        · cases h
    · cases h; exact .widget _ _ _ _ (ih.arguments env' ev')
    · split at h
      · cases h
      · split at h
        · exact .plain (apply_plain h)
        · cases h
    · split at h
      · cases h
      · split at h
        · cases h
        · split at h
          · exact .plain (apply_plain h)
          · cases h

theorem kept (closed : Closed r P) (plain : PlainWorld r w) : ∀ n, Kept P s r w n
  | 0 => by
    refine ⟨?_, ?_, ?_, ?_, ?_, ?_, ?_⟩
    · intro env _ _ _ _ _ h; cases env; simp [eval] at h
    · intro _ _ _ _ _ _ _ h; simp [evalPayload] at h
    · intro _ _ _ _ _ _ h; simp [evalItems] at h
    · intro _ _ _ _ _ _ _ _ h; simp [evalLoop] at h
    · intro _ _ _ _ _ _ _ h; simp [evalEntries] at h
    · intro _ _ _ _ _ _; exact .nil
    · intro _ _ _ _ _ _ _ _ h; simp [evalCases] at h
  | n + 1 => by
    have ih := kept closed plain n
    refine ⟨fun a b c => eval_kept closed plain n ih a b c, ?_, ?_, ?_, ?_, ?_, ?_⟩
    · intro env ev m e x env' ev' h
      simp only [evalPayload] at h
      split at h
      · cases h; exact .atFire _ _ env'
      · split at h
        · cases h
        · split at h <;> cases h
          next c => exact .ready (.plain (checkPayload_plain c))
    · intro env ev es x env' ev' h
      match es with
      | [] => simp [evalItems] at h; subst h; exact .nil
      | e :: rest =>
        cases e
        case loop input output =>
          simp only [evalItems] at h
          split at h
          · cases h
          · next i =>
            split at h
            · cases h
            · next j =>
              split at h <;> cases h
              next k =>
              cases ih.eval env' ev' i with
              | list items => exact (ih.loop env' ev' items j).append (ih.items env' ev' k)
          · exact ih.items env' ev' h
        all_goals
          simp only [evalItems] at h
          split at h
          · cases h
          · next i =>
            split at h <;> cases h
            next j => exact .cons (ih.eval env' ev' i) (ih.items env' ev' j)
    · intro env ev e vs x env' ev' items h
      cases env' with
      | mk lib decl owner chain power arguments loops builders =>
      have env' := OnlyEnv.mk lib decl owner chain power arguments loops builders
      cases items with
      | nil => simp [evalLoop] at h; subst h; exact .nil
      | cons v vs =>
        simp only [evalLoop] at h
        split at h
        · cases h
        · next i =>
          split at h <;> cases h
          next j =>
          have inner := OnlyEnv.mk lib decl owner chain power arguments (.cons v loops) builders
          exact (ih.items inner ev' i).append (ih.loop env' ev' vs j)
    · intro env ev c es x env' ev' h
      match es with
      | [] => simp [evalEntries] at h; subst h; exact .nil
      | (k, e) :: rest =>
        simp only [evalEntries] at h
        split at h
        · cases h
        · next i =>
          split at h
          · cases h
          split at h <;> cases h
          next j => exact .cons _ (ih.eval env' ev' i) (ih.entries env' ev' j)
    · intro env ev c es env' ev'
      match es with
      | [] => exact .nil
      | (k, e) :: rest =>
        simp only [evalArguments]
        have others : OnlyOutcomes P (evalArguments s r w n env ev c rest) :=
          ih.arguments env' ev'
        split
        · next i =>
          cases c
          · exact .ok _ (ih.eval env' ev' i) others
          · exact .ok _ (ih.eval env' ev' i).seal others
        · exact .failed _ _ others
    · intro env ev i o es x env' ev' h
      match o, es with
      | none, [] => simp [evalCases] at h; subst h; exact .missing
      | some e, [] => simp only [evalCases] at h; exact ih.eval env' ev' h
      | _, (none, e) :: rest => simp only [evalCases] at h; exact ih.cases env' ev' h
      | o, (some k, e) :: rest =>
        simp only [evalCases] at h
        split at h
        · cases h
        · split at h
          · split at h
            · exact ih.eval env' ev' h
            · exact ih.cases env' ev' h
          · cases h

/-- The powers a component has: its library's, to its own state, and those in what it was given. -/
def powers (r : Registry) (library : String) (owner : Option Owner) (handed : Power → Prop) :
    Power → Prop
  | .run l o => (l = library ∧ o = owner) ∨ handed (.run l o)
  | .event l name => (l = library ∧ mayFire r library name = true) ∨ handed (.event l name)
  | .setState o => owner = some o ∨ handed (.setState o)
  | .host id => handed (.host id)

/-- **A guest can't make up a power.** Every handler that a component can get hold of sends an event
that its library may send, changes its own state, or was in what it was given. -/
theorem no_new_powers (handed : Power → Prop) (closed : Closed r handed) (plain : PlainWorld r w)
    (n : Nat) {library decl : String} {arguments : List (String × Outcome)} {owner : Option Owner}
    {chain : List WidgetName} {e : Expr} {x : Value}
    (h : OnlyOutcomes (powers r library owner handed) arguments)
    (result : eval s r w n (.mk library decl arguments owner chain [] []) none e = .ok x) :
    Only (powers r library owner handed) x := by
  refine (kept ?_ plain n).eval (.mk _ _ _ _ (.inl ⟨rfl, rfl⟩) h .nil .nil) (by simp) result
  constructor
  · rintro l o name (⟨rfl, _⟩ | h) may
    · exact .inl ⟨rfl, may⟩
    · exact .inr (closed.event _ _ _ h may)
  · rintro l o (⟨_, e⟩ | h)
    · exact .inl e.symm
    · exact .inr (closed.setState _ _ h)

/-! ## Firing -/

/-- That `P` allows what happened. -/
def Fired.isIn (P : Power → Prop) : Fired → Prop
  | .event by_ name _ => P (.event by_ name)
  | .setState _ owner _ _ => P (.setState owner)
  | .host id _ => P (.host id)
  | .error _ => True

theorem run_only : ∀ n,
    (∀ {h a b f}, Only P h → f ∈ run s r w n h a b → f.isIn P) ∧
    (∀ {hs a b f}, OnlyItems P hs → f ∈ runAll s r w n hs a b → f.isIn P)
  | 0 => ⟨by intro _ _ _ _ _ h; simp [run] at h, by intro _ _ _ _ _ h; simp [runAll] at h⟩
  | n + 1 => by
    have ih := run_only n
    constructor
    · intro h a b f only m
      cases only <;> simp only [run] at m
      case list hs => exact ih.2 hs m
      case event p _ =>
        split at m <;> simp at m <;> subst m
        · trivial
        · exact p
      case setState p _ =>
        split at m <;> simp at m <;> subst m
        · trivial
        · exact p
      case callHandler h _ =>
        split at m
        · simp at m; subst m; trivial
        · exact ih.1 h m
        · simp at m
      case sealed h => exact ih.1 h m
      case hostHandler p => simp at m; subst m; exact p
      all_goals simp at m
    · intro hs a b f only m
      cases only with
      | nil => simp [runAll] at m
      | cons h hs =>
        simp only [runAll, List.mem_append] at m
        exact m.elim (ih.1 h) (ih.2 hs)

/-- **Firing a handler does nothing that isn't in it**, whoever fires it and with whatever. -/
theorem firing_uses_only_its_powers (n : Nat) {h : Value} {a b : Entries} {f : Fired}
    (only : Only P h) (m : f ∈ run s r w n h a b) : f.isIn P :=
  (run_only n).1 only m

/-! ## Seals -/

theorem get_insert (k j : String) (v : Value) : ∀ m : Entries,
    get (insert m k v) j = if k = j then some v else get m j
  | [] => rfl
  | (n, u) :: rest => by
    unfold insert
    by_cases e : n = k
    · subst e
      by_cases f : n = j <;> simp [get, f]
    · by_cases f : n = j
      · subst f
        have : k ≠ n := fun h => e h.symm
        simp [get, e, this]
      · simp [get, e, f, get_insert k j v rest]

/-- Every argument in `a` is in `b` too, with the same value. -/
def Within (a b : Entries) : Prop := ∀ k v, get a k = some v → get b k = some v

theorem merged_within : ∀ (over : Entries) {a b : Entries}, Within a b →
    Within (merged a over) (merged b over)
  | [], _, _, h => h
  | (k, v) :: rest, a, b, h => by
    refine merged_within rest (a := insert a k v) (b := insert b k v) fun j x => ?_
    rw [get_insert, get_insert]
    split
    · exact id
    · exact h j x

inductive Extends : Fired → Fired → Prop where
  | event {a b : Entries} (by_ name : String) :
      Within a b → Extends (.event by_ name a) (.event by_ name b)
  | setState (by_ : String) (owner : Owner) (parts : Parts) (v : Value) :
      Extends (.setState by_ owner parts v) (.setState by_ owner parts v)
  | host {a b : Entries} (id : String) : Within a b → Extends (.host id a) (.host id b)
  | error (k : ErrorKind) : Extends (.error k) (.error k)

/-- The same things happen, in the same order; the second time some have more arguments. -/
inductive AllExtend : List Fired → List Fired → Prop where
  | nil : AllExtend [] []
  | cons {a b : Fired} {as bs : List Fired} :
      Extends a b → AllExtend as bs → AllExtend (a :: as) (b :: bs)

theorem AllExtend.append : ∀ {a b c d : List Fired}, AllExtend a b → AllExtend c d →
    AllExtend (a ++ c) (b ++ d)
  | _, _, _, _, .nil, h => h
  | _, _, _, _, .cons h hs, i => .cons h (hs.append i)

mutual
/-- That no part of a handler reads `event`. -/
inductive Fixed : Value → Prop where
  | list {hs : List Value} : AllFixed hs → Fixed (.list hs)
  | event (by_ name : String) (v : Value) : Fixed (.event by_ name (.ready v))
  | setState (by_ : String) (owner : Owner) (parts : Parts) (v : Value) :
      Fixed (.setState by_ owner parts (.ready v))
  | callHandler {h : Value} (by_ : String) (v : Value) :
      Fixed h → Fixed (.callHandler by_ h (.ready v))
  | sealed {h : Value} : Fixed h → Fixed (.sealed h)
  | hostHandler (id : String) : Fixed (.hostHandler id)
inductive AllFixed : List Value → Prop where
  | nil : AllFixed []
  | cons {h : Value} {hs : List Value} : Fixed h → AllFixed hs → AllFixed (h :: hs)
end

theorem run_extends : ∀ n,
    (∀ {h a x y}, Fixed h → Within x y → AllExtend (run s r w n h a x) (run s r w n h a y)) ∧
    (∀ {hs a x y}, AllFixed hs → Within x y →
      AllExtend (runAll s r w n hs a x) (runAll s r w n hs a y))
  | 0 => ⟨fun _ _ => .nil, fun _ _ => .nil⟩
  | n + 1 => by
    have ih := run_extends n
    constructor
    · intro h a x y fixed within
      cases fixed <;> simp only [run, firePayload]
      case list hs => exact ih.2 hs within
      case event by_ name v =>
        cases v
        case map => exact .cons (.event _ _ (merged_within _ within)) .nil
        all_goals exact .nil
      case setState => exact .cons (.setState _ _ _ _) .nil
      case callHandler v h =>
        cases v
        case map => exact ih.1 h within
        all_goals exact .nil
      case sealed h => exact ih.1 h (merged_within _ within)
      case hostHandler id => exact .cons (.host _ (merged_within _ within)) .nil
    · intro hs a x y fixed within
      cases fixed with
      | nil => exact .nil
      | cons h hs => exact (ih.1 h within).append (ih.2 hs within)

/-- **A sealed handler does what its author wrote.** Whatever a guest adds, the same events are sent, in
the same order, and each has at least the arguments that it has when nobody adds any. -/
theorem sealed_handler_keeps_its_arguments (n : Nat) {h : Value} (fixed : Fixed h)
    (arguments added : Entries) :
    AllExtend (run s r w (n + 1) (.sealed h) [] [])
      (run s r w (n + 1) (.sealed h) arguments added) := by
  simp only [run]
  exact (run_extends n).1 fixed fun _ _ h => by simp [merged, get] at h

/-! ### Handlers that read `event` -/

/-- What `e` gives doesn't depend on `event`, if it doesn't mention it. -/
structure Deaf (s : Standard) (r : Registry) (w : World) (n : Nat) : Prop where
  eval : ∀ {env ev fv e}, readsEvent e = false →
    eval s r w n env ev e = eval s r w n env fv e
  payload : ∀ {env ev fv m e}, readsEvent e = false →
    evalPayload s r w n env ev m e = evalPayload s r w n env fv m e
  items : ∀ {env ev fv es}, itemsReadEvent es = false →
    evalItems s r w n env ev es = evalItems s r w n env fv es
  loop : ∀ {env ev fv e vs}, readsEvent e = false →
    evalLoop s r w n env ev e vs = evalLoop s r w n env fv e vs
  entries : ∀ {env ev fv c es}, entriesReadEvent es = false →
    evalEntries s r w n env ev c es = evalEntries s r w n env fv c es
  arguments : ∀ {env ev fv c es}, entriesReadEvent es = false →
    evalArguments s r w n env ev c es = evalArguments s r w n env fv c es
  cases : ∀ {env ev fv i o es}, (∀ e, o = some e → readsEvent e = false) →
    casesReadEvent es = false →
    evalCases s r w n env ev i o es = evalCases s r w n env fv i o es

theorem get_deaf {k : String} : ∀ {es : List (String × Expr)}, entriesReadEvent es = false →
    ∀ d, readsEvent d = false → readsEvent ((get es k).getD d) = false
  | [], _, d, h => by simpa [get] using h
  | (n, e) :: rest, h, d, i => by
    simp [entriesReadEvent] at h
    by_cases c : n = k
    · simpa [get, c] using h.1
    · simpa [get, c] using get_deaf h.2 d i

theorem deaf : ∀ n, Deaf s r w n
  | 0 => by
    refine ⟨?_, fun _ => rfl, fun _ => rfl, fun _ => rfl, fun _ => rfl, fun _ => rfl,
      fun _ _ => rfl⟩
    intro env _ _ _ _; cases env; rfl
  | n + 1 => by
    have ih := deaf n
    refine ⟨?_, ?_, ?_, ?_, ?_, ?_, ?_⟩
    · intro env ev fv e h
      cases env
      cases e <;> simp only [eval]
      case list => rw [ih.items (fv := fv) (by simpa [readsEvent] using h)]
      case map => rw [ih.entries (fv := fv) (by simpa [readsEvent] using h)]
      case switch =>
        simp [readsEvent] at h
        rw [ih.eval (fv := fv) h.1]
        split
        · rw [ih.cases (fv := fv) (by simp) h.2]
        · rfl
      case event => simp [readsEvent] at h
      case eventHandler => rw [ih.payload (fv := fv) (by simpa [readsEvent] using h)]
      case setState =>
        split
        · rfl
        · rw [ih.payload (fv := fv) (by simpa [readsEvent] using h)]
      case call name entries =>
        have h : entriesReadEvent entries = false := by simpa [readsEvent] using h
        split
        · rfl
        · rfl
        · rw [ih.eval (fv := fv) (get_deaf h _ rfl), ih.payload (fv := fv) (get_deaf h _ rfl)]
        · rw [ih.arguments (fv := fv) h]
        · rw [ih.entries (fv := fv) h]
        · rw [ih.entries (fv := fv) h]
    · intro env ev fv m e h
      simp only [evalPayload, h]
      rw [ih.eval (fv := fv) h]
    · intro env ev fv es h
      match es with
      | [] => rfl
      | e :: rest =>
        simp [itemsReadEvent] at h
        cases e
        case loop =>
          have i := h.1
          simp [readsEvent] at i
          simp only [evalItems]
          rw [ih.eval (fv := fv) i.1, ih.items (fv := fv) h.2]
          split
          · rfl
          · rw [ih.loop (fv := fv) i.2]
          · rfl
        all_goals
          simp only [evalItems]
          rw [ih.eval (fv := fv) h.1, ih.items (fv := fv) h.2]
    · intro env ev fv e vs h
      cases env
      cases vs with
      | nil => rfl
      | cons =>
        simp only [evalLoop]
        rw [ih.items (fv := fv) (by simp [itemsReadEvent, h]), ih.loop (fv := fv) h]
    · intro env ev fv c es h
      match es with
      | [] => rfl
      | (_, e) :: rest =>
        simp [entriesReadEvent] at h
        simp only [evalEntries]
        rw [ih.eval (fv := fv) h.1, ih.entries (fv := fv) h.2]
    · intro env ev fv c es h
      match es with
      | [] => rfl
      | (_, e) :: rest =>
        simp [entriesReadEvent] at h
        simp only [evalArguments]
        rw [ih.eval (fv := fv) h.1, ih.arguments (fv := fv) h.2]
    · intro env ev fv i o es ho h
      match o, es with
      | none, [] => rfl
      | some e, [] => simp only [evalCases]; exact ih.eval (ho e rfl)
      | _, (none, e) :: rest =>
        simp [casesReadEvent] at h
        simp only [evalCases]
        exact ih.cases (by rintro _ ⟨rfl⟩; exact h.1) h.2
      | o, (some k, e) :: rest =>
        simp [casesReadEvent] at h
        simp only [evalCases]
        rw [ih.eval (e := k) (fv := fv) h.1.1, ih.eval (e := e) (fv := fv) h.1.2,
          ih.cases (fv := fv) ho h.2]

/-- What an argument is in the end, however the others turn out. -/
theorem merged_deaf {k : String} : ∀ (n : Nat) {env : Env} {ev fv : Option Value}
    {es : List (String × Expr)} {own₁ own₂ base₁ base₂ : Entries},
    (∀ e, (k, e) ∈ es → readsEvent e = false) →
    ((∃ e, (k, e) ∈ es) ∨ get base₁ k = get base₂ k) →
    evalEntries s r w n env ev false es = .ok own₁ →
    evalEntries s r w n env fv false es = .ok own₂ →
    get (merged base₁ own₁) k = get (merged base₂ own₂) k
  | 0, _, _, _, _, _, _, _, _, _, _, x, _ => by simp [evalEntries] at x
  | n + 1, _, _, _, [], _, _, _, _, _, h, x, y => by
    simp [evalEntries] at x y
    subst x y
    simpa [merged] using h
  | n + 1, env, ev, fv, (j, d) :: rest, own₁, own₂, base₁, base₂, silent, h, x, y => by
    simp only [evalEntries, Bool.false_and, Bool.false_eq_true, ite_false] at x y
    split at x
    · cases x
    · next v p =>
      split at x <;> cases x
      next xs =>
      split at y
      · cases y
      · next u q =>
        split at y <;> cases y
        next ys =>
        refine merged_deaf n (base₁ := insert base₁ j v) (base₂ := insert base₂ j u)
          (fun e m => silent e (.tail _ m)) ?_ xs ys
        by_cases c : j = k
        · subst c
          rw [(deaf n).eval (fv := fv) (silent d (.head _)), q] at p
          cases p
          exact .inr (by simp [get_insert])
        · rcases h with ⟨e, m⟩ | h
          · cases m with
            | head => exact absurd rfl c
            | tail _ m => exact .inl ⟨e, m⟩
          · exact .inr (by simp [get_insert, c, h])

/-- **The same for one argument of an event that also reads `event`.** If `to` is written without
`event`, as in `event "pay" {to: args.friend, at: event.value}`, then no guest can change `to`: any
two ways to fire the sealed handler send the same `to`. -/
theorem sealed_event_keeps_its_argument (n : Nat) {by_ name k : String}
    {written : List (String × Expr)} {env : Env} (is_written : ∃ e, (k, e) ∈ written)
    (silent : ∀ e, (k, e) ∈ written → readsEvent e = false) {a₁ b₁ a₂ b₂ sent₁ sent₂ : Entries}
    (first : .event by_ name sent₁ ∈
      run s r w n (.sealed (.event by_ name (.atFire true (.map written) env))) a₁ b₁)
    (second : .event by_ name sent₂ ∈
      run s r w n (.sealed (.event by_ name (.atFire true (.map written) env))) a₂ b₂) :
    get sent₁ k = get sent₂ k := by
  match n with
  | 0 | 1 => simp [run] at first
  | 2 => cases env; simp [run, firePayload, eval] at first
  | n + 3 =>
    cases env with
    | mk lib decl arguments owner chain loops builders =>
    simp only [run, firePayload, eval] at first second
    generalize some (Value.map (merged (merged b₁ a₁) [])) = ev at first
    generalize some (Value.map (merged (merged b₂ a₂) [])) = fv at second
    cases x : evalEntries s r w n (.mk lib decl arguments owner chain loops builders) ev false
      written with
    | error k => simp [x] at first
    | ok own₁ =>
      cases y : evalEntries s r w n (.mk lib decl arguments owner chain loops builders) fv false
        written with
      | error k => simp [y] at second
      | ok own₂ =>
        simp only [x, y, checkPayload] at first second
        by_cases p : isPlain false (.map own₁) = true
        · by_cases q : isPlain false (.map own₂) = true
          · simp [p] at first
            simp [q] at second
            subst first second
            exact merged_deaf n silent (.inl is_written) x y
          · simp [q] at second
        · simp [p] at first

end Craft
