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
# Hostile templates can't learn secrets

`G` is the set of libraries that nobody trusts, the guests. They may work together. Take two worlds
that differ only in what no guest was given. `Rel` relates two values that look the same to a guest:
it may hold a widget, builder or handler of someone else, and then doesn't see what is inside.
-/

namespace Craft

/-- The library that wrote a handler. -/
def author : Value → Option String
  | .event b .. | .setState b .. | .callHandler b .. => some b
  | _ => none

def Env.library : Env → String
  | .mk lib .. => lib

/-- Whose part of the screen a widget makes. -/
def maker (name : WidgetName) (isTemplate : Bool) (site : String) : String :=
  if isTemplate then name.library else site

mutual
inductive Rel (G : String → Prop) : Value → Value → Prop where
  | missing : Rel G .missing .missing
  | bool (b : Bool) : Rel G (.bool b) (.bool b)
  | int (i : Int) : Rel G (.int i) (.int i)
  | str (s : String) : Rel G (.str s) (.str s)
  | list {a b : List Value} : ItemsRel G a b → Rel G (.list a) (.list b)
  | map {a b : Entries} : EntriesRel G a b → Rel G (.map a) (.map b)
  /-- What a widget was given matters only if a guest makes it. -/
  | widget {a b : List (String × Outcome)} (name : WidgetName) (isTemplate : Bool) (site : String)
      (chain : List WidgetName) : (G (maker name isTemplate site) → OutcomesRel G a b) →
      Rel G (.widget name isTemplate a site chain) (.widget name isTemplate b site chain)
  | builder {a b : Env} (argument : String) (body : Expr) :
      EnvRel G a b → Rel G (.builder argument body a) (.builder argument body b)
  | otherBuilder {a b : Env} (n m : String) (e f : Expr) :
      a.library = b.library → ¬ G a.library → Rel G (.builder n e a) (.builder m f b)
  | event {p q : Payload} (by_ name : String) :
      PayloadRel G p q → Rel G (.event by_ name p) (.event by_ name q)
  | setState {p q : Payload} (by_ : String) (owner : Owner) (parts : Parts) :
      PayloadRel G p q → Rel G (.setState by_ owner parts p) (.setState by_ owner parts q)
  | callHandler {h i : Value} {p q : Payload} (by_ : String) :
      Rel G h i → PayloadRel G p q → Rel G (.callHandler by_ h p) (.callHandler by_ i q)
  | otherHandler {h i : Value} (by_ : String) :
      author h = some by_ → author i = some by_ → ¬ G by_ → Rel G h i
  | sealed {h i : Value} : Rel G h i → Rel G (.sealed h) (.sealed i)
  | hostWidget (id : String) : Rel G (.hostWidget id) (.hostWidget id)
  | hostHandler (id : String) : Rel G (.hostHandler id) (.hostHandler id)
inductive ItemsRel (G : String → Prop) : List Value → List Value → Prop where
  | nil : ItemsRel G [] []
  | cons {a b : Value} {as bs : List Value} :
      Rel G a b → ItemsRel G as bs → ItemsRel G (a :: as) (b :: bs)
inductive EntriesRel (G : String → Prop) : Entries → Entries → Prop where
  | nil : EntriesRel G [] []
  | cons {a b : Value} {as bs : Entries} (k : String) :
      Rel G a b → EntriesRel G as bs → EntriesRel G ((k, a) :: as) ((k, b) :: bs)
inductive OutcomesRel (G : String → Prop) :
    List (String × Outcome) → List (String × Outcome) → Prop where
  | nil : OutcomesRel G [] []
  | ok {a b : Value} {as bs : List (String × Outcome)} (k : String) :
      Rel G a b → OutcomesRel G as bs → OutcomesRel G ((k, .ok a) :: as) ((k, .ok b) :: bs)
  | failed {as bs : List (String × Outcome)} (k : String) (e : ErrorKind) :
      OutcomesRel G as bs → OutcomesRel G ((k, .failed e) :: as) ((k, .failed e) :: bs)
inductive PayloadRel (G : String → Prop) : Payload → Payload → Prop where
  | ready {a b : Value} : Rel G a b → PayloadRel G (.ready a) (.ready b)
  | atFire {a b : Env} (isMap : Bool) (body : Expr) :
      EnvRel G a b → PayloadRel G (.atFire isMap body a) (.atFire isMap body b)
/-- The bodies of the same guest, given what looks the same to it. -/
inductive EnvRel (G : String → Prop) : Env → Env → Prop where
  | mk {a b : List (String × Outcome)} {l m : List Value} {p q : Entries}
      (library declaration : String) (owner : Option Owner) (chain : List WidgetName) :
      G library → (∀ o, owner = some o → G o.widget.library) →
      OutcomesRel G a b → ItemsRel G l m → EntriesRel G p q →
      EnvRel G (.mk library declaration a owner chain l p)
        (.mk library declaration b owner chain m q)
end

/-- Two worlds that differ only in what no guest was given. -/
structure Agree (G : String → Prop) (r : Registry) (v w : World) : Prop where
  media : Rel G v.media w.media
  data : ∀ g, G g → EntriesRel G (allowedData r v g) (allowedData r w g)
  state : ∀ o : Owner, G o.widget.library → Rel G (stateOf r v o) (stateOf r w o)
  hostFunction : ∀ g library, G g → (imports r g).contains library = true →
    v.hostFunction library = w.hostFunction library

inductive ResultRel {α : Type} (R : α → α → Prop) :
    Except ErrorKind α → Except ErrorKind α → Prop where
  | ok {a b : α} : R a b → ResultRel R (.ok a) (.ok b)
  | error (k : ErrorKind) : ResultRel R (.error k) (.error k)

inductive EventRel (G : String → Prop) : Option Value → Option Value → Prop where
  | none : EventRel G none none
  | some {a b : Value} : Rel G a b → EventRel G (some a) (some b)

/-! ## Plain values -/

mutual
theorem Rel.isPlain {G : String → Prop} {h : Bool} : ∀ {a b : Value}, Rel G a b →
    isPlain h a = isPlain h b
  | _, _, .missing | _, _, .bool _ | _, _, .int _ | _, _, .str _ => rfl
  | _, _, .list r => by simpa [Craft.isPlain] using r.arePlain
  | _, _, .map r => by simpa [Craft.isPlain] using r.arePlain
  | _, _, .widget .. | _, _, .builder .. | _, _, .otherBuilder .. | _, _, .event ..
  | _, _, .setState .. | _, _, .callHandler .. | _, _, .sealed _ | _, _, .hostWidget _
  | _, _, .hostHandler _ => rfl
  | a, b, .otherHandler _ p q _ => by
    cases a <;> simp [author] at p <;> cases b <;> simp [author] at q <;> rfl
theorem ItemsRel.arePlain {G : String → Prop} {h : Bool} : ∀ {a b : List Value}, ItemsRel G a b →
    areItemsPlain h a = areItemsPlain h b
  | _, _, .nil => rfl
  | _, _, .cons r rs => by simp [areItemsPlain, r.isPlain (h := h), rs.arePlain (h := h)]
theorem EntriesRel.arePlain {G : String → Prop} {h : Bool} : ∀ {a b : Entries}, EntriesRel G a b →
    areEntriesPlain h a = areEntriesPlain h b
  | _, _, .nil => rfl
  | _, _, .cons _ r rs => by simp [areEntriesPlain, r.isPlain (h := h), rs.arePlain (h := h)]
end

mutual
/-- Plain values that look the same are the same. -/
theorem Rel.eq {G : String → Prop} : ∀ {a b : Value}, Rel G a b → isPlain false a = true → a = b
  | _, _, .missing, _ | _, _, .bool _, _ | _, _, .int _, _ | _, _, .str _, _ => rfl
  | _, _, .list r, p => by rw [r.eq (by simpa [Craft.isPlain] using p)]
  | _, _, .map r, p => by rw [r.eq (by simpa [Craft.isPlain] using p)]
  | _, _, .widget .., p | _, _, .builder .., p | _, _, .otherBuilder .., p | _, _, .event .., p
  | _, _, .setState .., p | _, _, .callHandler .., p | _, _, .sealed _, p
  | _, _, .hostWidget _, p | _, _, .hostHandler _, p => by simp [Craft.isPlain] at p
  | a, _, .otherHandler _ q _ _, p => by
    cases a <;> simp [author] at q <;> simp [Craft.isPlain] at p
theorem ItemsRel.eq {G : String → Prop} : ∀ {a b : List Value}, ItemsRel G a b →
    areItemsPlain false a = true → a = b
  | _, _, .nil, _ => rfl
  | _, _, .cons r rs, p => by
    simp [areItemsPlain] at p
    rw [r.eq p.1, rs.eq p.2]
theorem EntriesRel.eq {G : String → Prop} : ∀ {a b : Entries}, EntriesRel G a b →
    areEntriesPlain false a = true → a = b
  | _, _, .nil, _ => rfl
  | _, _, .cons _ r rs, p => by
    simp [areEntriesPlain] at p
    rw [r.eq p.1, rs.eq p.2]
end

mutual
theorem Rel.refl {G : String → Prop} : ∀ {a : Value}, isPlain false a = true → Rel G a a
  | .missing, _ => .missing
  | .bool _, _ => .bool _
  | .int _, _ => .int _
  | .str _, _ => .str _
  | .list _, p => .list (ItemsRel.refl (by simpa [Craft.isPlain] using p))
  | .map _, p => .map (EntriesRel.refl (by simpa [Craft.isPlain] using p))
  | .widget .., p | .builder .., p | .event .., p | .setState .., p | .callHandler .., p
  | .sealed _, p | .hostWidget _, p | .hostHandler _, p => by simp [Craft.isPlain] at p
theorem ItemsRel.refl {G : String → Prop} : ∀ {a : List Value}, areItemsPlain false a = true →
    ItemsRel G a a
  | [], _ => .nil
  | _ :: _, p => by
    simp [areItemsPlain] at p
    exact .cons (Rel.refl p.1) (ItemsRel.refl p.2)
theorem EntriesRel.refl {G : String → Prop} : ∀ {a : Entries}, areEntriesPlain false a = true →
    EntriesRel G a a
  | [], _ => .nil
  | (_, _) :: _, p => by
    simp [areEntriesPlain] at p
    exact .cons _ (Rel.refl p.1) (EntriesRel.refl p.2)
end

mutual
theorem Rel.seal {G : String → Prop} : ∀ {a b : Value}, Rel G a b →
    Rel G (sealValue a) (sealValue b)
  | _, _, .missing => .missing
  | _, _, .bool _ => .bool _
  | _, _, .int _ => .int _
  | _, _, .str _ => .str _
  | _, _, .list r => .list r.seal
  | _, _, .map r => .map r.seal
  | _, _, .widget n t s c r => .widget n t s c r
  | _, _, .builder a b r => .builder a b r
  | _, _, .otherBuilder n m e f h g => .otherBuilder n m e f h g
  | _, _, .event b n r => .sealed (.event b n r)
  | _, _, .setState b o p r => .sealed (.setState b o p r)
  | _, _, .callHandler b h r => .sealed (.callHandler b h r)
  | a, b, .otherHandler by_ p q g => by
    cases a <;> simp [author] at p <;> cases b <;> simp [author] at q <;>
      exact .sealed (.otherHandler by_ (by simp [author, p]) (by simp [author, q]) g)
  | _, _, .sealed r => .sealed r
  | _, _, .hostWidget _ => .hostWidget _
  | _, _, .hostHandler _ => .sealed (.hostHandler _)
theorem ItemsRel.seal {G : String → Prop} : ∀ {a b : List Value}, ItemsRel G a b →
    ItemsRel G (sealItems a) (sealItems b)
  | _, _, .nil => .nil
  | _, _, .cons r rs => .cons r.seal rs.seal
theorem EntriesRel.seal {G : String → Prop} : ∀ {a b : Entries}, EntriesRel G a b →
    EntriesRel G (sealEntries a) (sealEntries b)
  | _, _, .nil => .nil
  | _, _, .cons _ r rs => .cons _ r.seal rs.seal
end

/-! ## Reading -/

theorem EntriesRel.get {G : String → Prop} {a b : Entries} (r : EntriesRel G a b) (k : String) :
    (Craft.get a k = none ∧ Craft.get b k = none) ∨
      ∃ v w, Craft.get a k = some v ∧ Craft.get b k = some w ∧ Rel G v w := by
  match r with
  | .nil => exact .inl ⟨rfl, rfl⟩
  | .cons n h rs =>
    by_cases e : n = k
    · exact .inr ⟨_, _, by simp [Craft.get, e], by simp [Craft.get, e], h⟩
    · simpa [Craft.get, e] using rs.get k

theorem ItemsRel.get {G : String → Prop} {a b : List Value} (r : ItemsRel G a b) (i : Nat) :
    (a[i]? = none ∧ b[i]? = none) ∨ ∃ v w, a[i]? = some v ∧ b[i]? = some w ∧ Rel G v w := by
  match r, i with
  | .nil, _ => exact .inl ⟨by simp, by simp⟩
  | .cons h _, 0 => exact .inr ⟨_, _, by simp, by simp, h⟩
  | .cons _ rs, i + 1 => simpa using rs.get i

theorem ItemsRel.append {G : String → Prop} : ∀ {a b c d : List Value}, ItemsRel G a b →
    ItemsRel G c d → ItemsRel G (a ++ c) (b ++ d)
  | _, _, _, _, .nil, s => s
  | _, _, _, _, .cons h rs, s => .cons h (rs.append s)

/-- Nothing comes out of a widget, a builder or a handler by reading into it. -/
theorem Rel.read {G : String → Prop} : ∀ (parts : Parts) {a b : Value}, Rel G a b →
    Rel G (readParts a parts) (readParts b parts)
  | [], _, _, r => by simpa [readParts] using r
  | part :: rest, a, b, r => by
    cases r with
    | list rs =>
      cases part with
      | key _ => simpa [readParts] using Rel.missing
      | index i =>
        cases i with
        | negSucc _ => simpa [readParts] using Rel.missing
        | ofNat i =>
          rcases rs.get i with ⟨x, y⟩ | ⟨v, w, x, y, h⟩
          · simp only [readParts, x, y]; exact .missing
          · simp only [readParts, x, y]; exact Rel.read rest h
    | map rs =>
      cases part with
      | index _ => simpa [readParts] using Rel.missing
      | key k =>
        rcases rs.get k with ⟨x, y⟩ | ⟨v, w, x, y, h⟩
        · simp only [readParts, x, y]; exact .missing
        · simp only [readParts, x, y]; exact Rel.read rest h
    | otherHandler _ p q _ =>
      cases a <;> simp [author] at p <;> cases b <;> simp [author] at q <;>
        simpa [readParts] using Rel.missing
    | _ => simpa [readParts] using Rel.missing

theorem OutcomesRel.all {G : String → Prop} : ∀ {a b : List (String × Outcome)},
    OutcomesRel G a b → ResultRel (EntriesRel G) (allArguments a) (allArguments b)
  | _, _, .nil => .ok .nil
  | _, _, .failed _ e _ => .error e
  | _, _, .ok k h rs => by
    have := rs.all
    generalize x : allArguments _ = p at this
    generalize y : allArguments _ = q at this
    cases this with
    | ok r => simp only [allArguments, x, y]; exact .ok (.cons k h r)
    | error e => simp only [allArguments, x, y]; exact .error e

theorem OutcomesRel.read {G : String → Prop} {a b : List (String × Outcome)}
    (r : OutcomesRel G a b) (parts : Parts) :
    ResultRel (Rel G) (readArguments a parts) (readArguments b parts) := by
  match parts with
  | [] =>
    have := r.all
    generalize x : allArguments a = p at this
    generalize y : allArguments b = q at this
    cases this with
    | ok r => simp only [readArguments, x, y]; exact .ok (.map r)
    | error e => simp only [readArguments, x, y]; exact .error e
  | .index _ :: _ => exact .ok .missing
  | .key k :: rest =>
    match r with
    | .nil => exact .ok .missing
    | .ok n h rs =>
      by_cases e : n = k
      · simp only [readArguments, Craft.get, e, ite_true]; exact .ok (h.read rest)
      · simpa [readArguments, Craft.get, e] using rs.read (.key k :: rest)
    | .failed n x rs =>
      by_cases e : n = k
      · simp only [readArguments, Craft.get, e, ite_true]; exact .error x
      · simpa [readArguments, Craft.get, e] using rs.read (.key k :: rest)

theorem get_filter (allowed : String → Bool) (k : String) (h : allowed k = true) :
    ∀ entries : Entries, get (entries.filter fun e => allowed e.1) k = get entries k
  | [] => rfl
  | (n, v) :: rest => by
    by_cases e : n = k
    · subst e; simp [List.filter, h, get]
    · cases a : allowed n <;> simp [List.filter, a, get, e, get_filter allowed k h rest]

/-- Reading `data` depends only on the entries that the library may read. -/
theorem readData_allowed (r : Registry) (w : World) (library : String) (parts : Parts) :
    readData r w library parts = match r.permissions library, parts with
      | some p, .key name :: _ =>
        if p.data.contains name then .ok (readParts (.map (allowedData r w library)) parts)
        else .error .notAllowed
      | some _, .index _ :: _ => .error .notAllowed
      | _, _ => .ok (readParts (.map (allowedData r w library)) parts) := by
  unfold readData allowedData
  cases h : r.permissions library with
  | none => simp
  | some p =>
    match parts with
    | [] => simp [readParts]
    | .index _ :: _ => simp
    | .key name :: rest =>
      by_cases c : p.data.contains name
      · simp only [c, ite_true, readParts]
        rw [get_filter p.data.contains name c]
      · simp only [c, Bool.false_eq_true, ite_false]

theorem Agree.readData {G : String → Prop} {r : Registry} {v w : World} (a : Agree G r v w)
    {library : String} (g : G library) (parts : Parts) :
    ResultRel (Rel G) (readData r v library parts) (readData r w library parts) := by
  rw [readData_allowed, readData_allowed]
  have h := (Rel.map (a.data library g)).read parts
  split
  · split
    · exact .ok h
    · exact .error _
  · exact .error _
  · exact .ok h

/-- A function of the app's is found only through an import that the library may use. -/
theorem classify_host {s : Standard} {r : Registry} {from_ name decl library bare : String}
    (h : classify s r from_ name decl = .host library bare) :
    (imports r from_).contains library = true := by
  unfold classify at h
  split at h
  · cases h
  · split at h
    · cases h
    · split at h
      · cases h
      · split at h
        · split at h <;> cases h
        · split at h
          · next c => cases h; exact c
          · cases h

/-! ## Evaluating -/

theorem Rel.checkPayload {G : String → Prop} {a b : Value} (r : Rel G a b) (isMap : Bool) :
    ResultRel (Rel G) (checkPayload isMap a) (checkPayload isMap b) := by
  unfold Craft.checkPayload
  rw [← r.isPlain (h := false)]
  by_cases p : Craft.isPlain false a = true
  · have e := r.eq p
    subst e
    simp only [p, ite_true]
    split
    · exact .ok r
    · exact .ok r
    · exact .error _
  · simp only [p, Bool.false_eq_true, ite_false]
    exact .error _

theorem apply_rel {G : String → Prop} (f : Entries → Except ErrorKind Value) (vs : Entries) :
    ResultRel (Rel G) (apply f vs) (apply f vs) := by
  unfold apply
  split
  · split
    · next h => exact .ok (Rel.refl h)
    · exact .error _
  · exact .error _

/-- What holds of each part of the evaluator, given `n` fuel. -/
structure Sound (G : String → Prop) (s : Standard) (r : Registry) (v w : World) (n : Nat) :
    Prop where
  eval : ∀ {a b ev fv} (e : Expr), EnvRel G a b → EventRel G ev fv →
    ResultRel (Rel G) (eval s r v n a ev e) (eval s r w n b fv e)
  payload : ∀ {a b ev fv} (m : Bool) (e : Expr), EnvRel G a b → EventRel G ev fv →
    ResultRel (PayloadRel G) (evalPayload s r v n a ev m e) (evalPayload s r w n b fv m e)
  items : ∀ {a b ev fv} (es : List Expr), EnvRel G a b → EventRel G ev fv →
    ResultRel (ItemsRel G) (evalItems s r v n a ev es) (evalItems s r w n b fv es)
  loop : ∀ {a b ev fv xs ys} (e : Expr), EnvRel G a b → EventRel G ev fv → ItemsRel G xs ys →
    ResultRel (ItemsRel G) (evalLoop s r v n a ev e xs) (evalLoop s r w n b fv e ys)
  entries : ∀ {a b ev fv} (c : Bool) (es : List (String × Expr)), EnvRel G a b →
    EventRel G ev fv →
    ResultRel (EntriesRel G) (evalEntries s r v n a ev c es) (evalEntries s r w n b fv c es)
  arguments : ∀ {a b ev fv} (c : Bool) (es : List (String × Expr)), EnvRel G a b →
    EventRel G ev fv →
    OutcomesRel G (evalArguments s r v n a ev c es) (evalArguments s r w n b fv c es)
  cases : ∀ {a b ev fv x y} (o : Option Expr) (es : List (Option Expr × Expr)), EnvRel G a b →
    EventRel G ev fv → Rel G x y → isPlain false x = true →
    ResultRel (Rel G) (evalCases s r v n a ev x o es) (evalCases s r w n b fv y o es)


variable {G : String → Prop} {s : Standard} {r : Registry} {v w : World}

theorem ResultRel.inv {α : Type} {R : α → α → Prop} {x y : Except ErrorKind α}
    (h : ResultRel R x y) :
    (∃ k, x = .error k ∧ y = .error k) ∨ ∃ a b, x = .ok a ∧ y = .ok b ∧ R a b := by
  cases h with
  | ok h => exact .inr ⟨_, _, rfl, rfl, h⟩
  | error k => exact .inl ⟨k, rfl, rfl⟩

theorem eval_step (agree : Agree G r v w) (n : Nat) (ih : Sound G s r v w n)
    {a b : Env} {ev fv : Option Value} (e : Expr) (env : EnvRel G a b) (event : EventRel G ev fv) :
    ResultRel (Rel G) (eval s r v (n + 1) a ev e) (eval s r w (n + 1) b fv e) := by
  cases env with
  | mk lib decl owner chain guest owned arguments loops builders =>
  have env := EnvRel.mk lib decl owner chain guest owned arguments loops builders
  cases e <;> simp only [eval]
  case missing => exact .ok .missing
  case bool => exact .ok (.bool _)
  case int => exact .ok (.int _)
  case str => exact .ok (.str _)
  case loop => exact .error _
  case list es =>
    rcases (ih.items es env event).inv with ⟨k, x, y⟩ | ⟨_, _, x, y, h⟩ <;> simp only [x, y]
    · exact .error _
    · exact .ok (.list h)
  case map es =>
    rcases (ih.entries false es env event).inv with ⟨k, x, y⟩ | ⟨_, _, x, y, h⟩ <;> simp only [x, y]
    · exact .error _
    · exact .ok (.map h)
  case switch input cases =>
    rcases (ih.eval input env event).inv with ⟨k, x, y⟩ | ⟨_, _, x, y, h⟩ <;> simp only [x, y]
    · exact .error _
    · rw [← h.isPlain (h := false)]
      split
      · next p => exact ih.cases none cases env event h p
      · exact .error _
  case args parts => exact arguments.read parts
  case data parts => exact agree.readData guest parts
  case media parts => exact .ok (agree.media.read parts)
  case state parts =>
    cases owner with
    | none => exact .ok .missing
    | some o => exact .ok ((agree.state o (owned o rfl)).read parts)
  case event parts =>
    cases event with
    | none => exact .error _
    | some h => exact .ok (h.read parts)
  case loopVar depth parts =>
    rcases loops.get depth with ⟨x, y⟩ | ⟨_, _, x, y, h⟩ <;> simp only [x, y]
    · exact .error _
    · exact .ok (h.read parts)
  case builderArg name parts =>
    rcases builders.get name with ⟨x, y⟩ | ⟨_, _, x, y, h⟩ <;> simp only [x, y]
    · exact .error _
    · exact .ok (h.read parts)
  case builder name body => exact .ok (.builder name body env)
  case eventHandler name entries =>
    split
    · rcases (ih.payload true (.map entries) env event).inv with ⟨k, x, y⟩ | ⟨_, _, x, y, h⟩ <;>
        simp only [x, y]
      · exact .error _
      · exact .ok (.event lib name h)
    · exact .error _
  case setState parts value =>
    cases owner with
    | none => exact .error _
    | some o =>
      rcases (ih.payload false value env event).inv with ⟨k, x, y⟩ | ⟨_, _, x, y, h⟩ <;>
        simp only [x, y]
      · exact .error _
      · exact .ok (.setState lib o parts h)
  case call name entries =>
    split
    · split
      · exact .ok .missing
      · exact .error _
    · exact .error _
    · rcases (ih.eval ((get entries "handler").getD .missing) env event).inv with
        ⟨k, x, y⟩ | ⟨_, _, x, y, h⟩ <;> simp only [x, y]
      · exact .error _
      · rw [← h.isPlain (h := true)]
        split
        · rcases (ih.payload true ((get entries "arguments").getD (.map [])) env event).inv with
            ⟨k, x, y⟩ | ⟨_, _, x, y, i⟩ <;> simp only [x, y]
          · exact .error _
          · exact .ok (.callHandler lib h i)
        · exact .error _
    · next found _ =>
      exact .ok (.widget _ _ _ _ fun _ => ih.arguments _ entries env event)
    · rcases (ih.entries true entries env event).inv with ⟨k, x, y⟩ | ⟨_, _, x, y, h⟩ <;>
        simp only [x, y]
      · exact .error _
      · rw [← (Rel.map h).isPlain (h := false)]
        split
        · next p =>
          have e := h.eq (by simpa [isPlain] using p)
          subst e
          exact apply_rel _ _
        · exact .error _
    · next library bare found =>
      rw [← agree.hostFunction lib library guest (classify_host found)]
      split
      · exact .error _
      · rcases (ih.entries true entries env event).inv with ⟨k, x, y⟩ | ⟨_, _, x, y, h⟩ <;>
          simp only [x, y]
        · exact .error _
        · rw [← (Rel.map h).isPlain (h := false)]
          split
          · next p =>
            have e := h.eq (by simpa [isPlain] using p)
            subst e
            exact apply_rel _ _
          · exact .error _

theorem sound (agree : Agree G r v w) : ∀ n, Sound G s r v w n
  | 0 => {
      eval := fun _ env _ => by cases env; exact .error _
      payload := fun _ _ _ _ => .error _
      items := fun _ _ _ => .error _
      loop := fun _ _ _ _ => .error _
      entries := fun _ _ _ _ => .error _
      arguments := fun _ _ _ _ => .nil
      cases := fun _ _ _ _ _ _ => .error _ }
  | n + 1 => by
    have ih := sound agree n
    refine ⟨fun e env event => eval_step agree n ih e env event, ?_, ?_, ?_, ?_, ?_, ?_⟩
    · intro a b ev fv m e env event
      simp only [evalPayload]
      split
      · exact .ok (.atFire m e env)
      · rcases (ih.eval e env event).inv with ⟨k, x, y⟩ | ⟨_, _, x, y, h⟩ <;> simp only [x, y]
        · exact .error _
        · rcases (h.checkPayload m).inv with ⟨k, x, y⟩ | ⟨_, _, x, y, h⟩ <;> simp only [x, y]
          · exact .error _
          · exact .ok (.ready h)
    · intro a b ev fv es env event
      match es with
      | [] => exact .ok .nil
      | e :: rest =>
        have one := (ih.eval e env event).inv
        cases e
        case loop input output =>
          simp only [evalItems]
          rcases (ih.eval input env event).inv with ⟨k, x, y⟩ | ⟨p, q, x, y, h⟩ <;>
            simp only [x, y]
          · exact .error _
          · have skip := ih.items rest env event
            cases h with
            | list h =>
              simp only
              rcases (ih.loop output env event h).inv with ⟨k, x, y⟩ | ⟨_, _, x, y, h⟩ <;>
                simp only [x, y]
              · exact .error _
              · rcases skip.inv with ⟨k, x, y⟩ | ⟨_, _, x, y, i⟩ <;> simp only [x, y]
                · exact .error _
                · exact .ok (h.append i)
            | otherHandler _ c d _ =>
              cases p <;> simp [author] at c <;> cases q <;> simp [author] at d <;>
                simpa using skip
            | _ => simpa using skip
        all_goals
          simp only [evalItems]
          rcases one with ⟨k, x, y⟩ | ⟨_, _, x, y, h⟩ <;> simp only [x, y]
          · exact .error _
          · rcases (ih.items rest env event).inv with ⟨k, x, y⟩ | ⟨_, _, x, y, i⟩ <;>
              simp only [x, y]
            · exact .error _
            · exact .ok (.cons h i)
    · intro a b ev fv xs ys e env event items
      cases env with
      | mk lib decl owner chain guest owned arguments loops builders =>
      have env := EnvRel.mk lib decl owner chain guest owned arguments loops builders
      cases items with
      | nil => exact .ok .nil
      | cons h hs =>
        simp only [evalLoop]
        have inner := EnvRel.mk lib decl owner chain guest owned arguments (.cons h loops) builders
        rcases (ih.items [e] inner event).inv with ⟨k, x, y⟩ | ⟨_, _, x, y, h⟩ <;> simp only [x, y]
        · exact .error _
        · rcases (ih.loop e env event hs).inv with ⟨k, x, y⟩ | ⟨_, _, x, y, i⟩ <;> simp only [x, y]
          · exact .error _
          · exact .ok (h.append i)
    · intro a b ev fv c es env event
      match es with
      | [] => exact .ok .nil
      | (k, e) :: rest =>
        simp only [evalEntries]
        rcases (ih.eval e env event).inv with ⟨k, x, y⟩ | ⟨_, _, x, y, h⟩ <;> simp only [x, y]
        · exact .error _
        · rw [← h.isPlain (h := false)]
          split
          · exact .error _
          · rcases (ih.entries c rest env event).inv with ⟨k, x, y⟩ | ⟨_, _, x, y, i⟩ <;>
              simp only [x, y]
            · exact .error _
            · exact .ok (.cons _ h i)
    · intro a b ev fv c es env event
      match es with
      | [] => exact .nil
      | (k, e) :: rest =>
        simp only [evalArguments]
        have others := ih.arguments c rest env event
        rcases (ih.eval e env event).inv with ⟨k, x, y⟩ | ⟨_, _, x, y, h⟩ <;> simp only [x, y]
        · exact .failed _ _ others
        · cases c
          · exact .ok _ h others
          · exact .ok _ h.seal others
    · intro a b ev fv x y o es env event h p
      match o, es with
      | none, [] => exact .ok .missing
      | some e, [] => exact ih.eval e env event
      | _, (none, e) :: rest =>
        simp only [evalCases]
        exact ih.cases (some e) rest env event h p
      | o, (some k, e) :: rest =>
        simp only [evalCases]
        rcases (ih.eval k env event).inv with ⟨k, x, y⟩ | ⟨_, _, x, y, i⟩ <;> simp only [x, y]
        · exact .error _
        · rw [← i.isPlain (h := false)]
          split
          · next q =>
            have e₁ := h.eq p
            have e₂ := i.eq q
            subst e₁ e₂
            split
            · exact ih.eval e env event
            · exact ih.cases o rest env event h p
          · exact .error _

/-! ## The screen -/

mutual
/-- Screens that look the same, except in the parts that aren't a guest's. -/
inductive TreeRel (G : String → Prop) : Tree → Tree → Prop where
  | box {a b : Tree} (by_ : String) :
      (G by_ → TreeRel G a b) → TreeRel G (.box by_ a) (.box by_ b)
  | widget {a b : List (String × Tree)} (name : WidgetName) :
      BranchesRel G a b → TreeRel G (.widget name a) (.widget name b)
  | error (k : ErrorKind) : TreeRel G (.error k) (.error k)
  | list {a b : List Tree} : TreesRel G a b → TreeRel G (.list a) (.list b)
  | map {a b : List (String × Tree)} : BranchesRel G a b → TreeRel G (.map a) (.map b)
  | builder {a b : Value} (path : Parts) :
      Rel G a b → TreeRel G (.builder a path) (.builder b path)
  | handler {a b : Value} : Rel G a b → TreeRel G (.handler a) (.handler b)
  | hostWidget (id : String) : TreeRel G (.hostWidget id) (.hostWidget id)
  | value {a b : Value} : Rel G a b → TreeRel G (.value a) (.value b)
inductive TreesRel (G : String → Prop) : List Tree → List Tree → Prop where
  | nil : TreesRel G [] []
  | cons {a b : Tree} {as bs : List Tree} :
      TreeRel G a b → TreesRel G as bs → TreesRel G (a :: as) (b :: bs)
inductive BranchesRel (G : String → Prop) :
    List (String × Tree) → List (String × Tree) → Prop where
  | nil : BranchesRel G [] []
  | cons {a b : Tree} {as bs : List (String × Tree)} (k : String) :
      TreeRel G a b → BranchesRel G as bs → BranchesRel G ((k, a) :: as) ((k, b) :: bs)
end

structure Drawn (G : String → Prop) (s : Standard) (r : Registry) (v w : World) (n : Nat) :
    Prop where
  widget : ∀ {a b} (path : Parts) (name : WidgetName) (t : Bool) (site : String)
    (chain : List WidgetName), (G (maker name t site) → OutcomesRel G a b) →
    TreeRel G (expandWidget s r v n path name t a site chain)
      (expandWidget s r w n path name t b site chain)
  result : ∀ {a b} (path : Parts), ResultRel (Rel G) a b →
    TreeRel G (expandResult s r v n path a) (expandResult s r w n path b)
  place : ∀ {a b} (path : Parts), Rel G a b → TreeRel G (place s r v n path a) (place s r w n path b)
  items : ∀ {a b} (path : Parts) (i : Nat), ItemsRel G a b →
    TreesRel G (placeItems s r v n path i a) (placeItems s r w n path i b)
  entries : ∀ {a b} (path : Parts), EntriesRel G a b →
    BranchesRel G (placeEntries s r v n path a) (placeEntries s r w n path b)

theorem drawn (agree : Agree G r v w) : ∀ n, Drawn G s r v w n
  | 0 => {
      widget := fun _ _ _ _ _ _ => .error _
      result := fun _ _ => .error _
      place := fun _ _ => .error _
      items := fun _ _ _ => .nil
      entries := fun _ _ => .nil }
  | n + 1 => by
    have ih := drawn agree n
    refine ⟨?_, ?_, ?_, ?_, ?_⟩
    · intro a b path name t site chain h
      cases t with
      | false =>
        refine .box site fun g => ?_
        rcases (h g).all.inv with ⟨k, x, y⟩ | ⟨_, _, x, y, i⟩ <;> simp only [x, y]
        · exact .error _
        · exact .widget name (ih.entries path i)
      | true =>
        refine .box name.library fun g => ?_
        split
        · exact .error _
        · split
          · exact .error _
          · next d _ =>
            refine ih.result path ((sound agree n).eval d.root ?_ .none)
            refine .mk _ _ _ _ g ?_ (h g) .nil .nil
            intro o e
            split at e
            · cases e; exact g
            · cases e
    · intro a b path h
      cases h with
      | error k => exact .error _
      | ok h =>
        cases h with
        | widget name t site chain h => exact ih.widget path name t site chain h
        | hostWidget id => exact .hostWidget id
        | otherHandler u c d g =>
          rename_i p q
          cases p <;> simp [author] at c <;> cases q <;> simp [author] at d <;> exact .error _
        | _ => exact .error _
    · intro a b path h
      cases h with
      | widget name t site chain h => exact ih.widget path name t site chain h
      | list h => exact .list (ih.items path 0 h)
      | map h => exact .map (ih.entries path h)
      | hostWidget id => exact .hostWidget id
      | builder c d h => exact .builder path (.builder c d h)
      | otherBuilder c d e f h g => exact .builder path (.otherBuilder c d e f h g)
      | event c d h => exact .handler (.event c d h)
      | setState c d e h => exact .handler (.setState c d e h)
      | callHandler c d h => exact .handler (.callHandler c d h)
      | sealed h => exact .handler (.sealed h)
      | hostHandler id => exact .handler (.hostHandler id)
      | otherHandler by_ c d g =>
        cases a <;> simp [author] at c <;> cases b <;> simp [author] at d <;>
          exact .handler (.otherHandler by_ (by simp [author, c]) (by simp [author, d]) g)
      | missing => exact .value .missing
      | bool _ => exact .value (.bool _)
      | int _ => exact .value (.int _)
      | str _ => exact .value (.str _)
    · intro a b path i h
      cases h with
      | nil => exact .nil
      | cons h hs => exact .cons (ih.place _ h) (ih.items _ _ hs)
    · intro a b path h
      cases h with
      | nil => exact .nil
      | cons k h hs => exact .cons k (ih.place _ h) (ih.entries _ hs)

/-! ## The theorems -/

/-- **A guest can't learn a secret.** Take a component of a library that nobody trusts, and two worlds
that differ only in what no guest was given: other components' state and arguments, `data` it may not
read, functions it may not import. Given arguments that look the same to it, the component shows the
same in both. That includes its errors, and all that other guests in it show. -/
theorem guest_learns_nothing (agree : Agree G r v w) (n : Nat) (path : Parts) (name : WidgetName)
    (site : String) (chain : List WidgetName) {a b : List (String × Outcome)}
    (given : OutcomesRel G a b) :
    TreeRel G (expandWidget s r v n path name true a site chain)
      (expandWidget s r w n path name true b site chain) :=
  (drawn agree n).widget path name true site chain fun _ => given

/-- The same for what a builder makes for an item of a list. -/
theorem guest_item_learns_nothing (agree : Agree G r v w) (n : Nat) (path : Parts)
    {a b item other : Value} (builder : Rel G a b) (items : Rel G item other) :
    TreeRel G (expandItem s r v n path item a) (expandItem s r w n path other b) := by
  cases builder with
  | builder argument body env =>
    cases env with
    | mk lib decl owner chain guest owned arguments loops builders =>
    exact .box lib fun _ => (drawn agree n).result path ((sound agree n).eval body
      (.mk lib decl owner chain guest owned arguments loops (.cons _ items builders)) .none)
  | @otherBuilder a b _ _ _ _ same g =>
    cases a; cases b
    simp only [Env.library] at same g
    subst same
    exact .box _ fun h => absurd h g
  | otherHandler u c d g =>
    cases a <;> simp [author] at c <;> cases b <;> simp [author] at d <;> exact .error _
  | _ => exact .error _

/-- The same for what a handler that a guest wrote carries when it fires. With this, a guest's own
state can't come to hold a secret either: only its own handlers set it. -/
theorem guest_handler_learns_nothing (agree : Agree G r v w) (n : Nat) {p q : Payload}
    {e f : Entries} (payload : PayloadRel G p q) (event : EntriesRel G e f) :
    ResultRel (Rel G) (firePayload s r v n e p) (firePayload s r w n f q) := by
  cases payload with
  | ready h => exact .ok h
  | atFire m body env =>
    simp only [firePayload]
    rcases ((sound agree n).eval (s := s) body env (.some (.map event))).inv with
      ⟨k, x, y⟩ | ⟨_, _, x, y, h⟩ <;> simp only [x, y]
    · exact .error _
    · exact h.checkPayload m

/-- Whatever a guest works out and can show as a text, number or list is the very same value. -/
theorem guest_values_are_equal (agree : Agree G r v w) (n : Nat) {a b : Env} (e : Expr)
    (env : EnvRel G a b) {x : Value} (h : eval s r v n a none e = .ok x)
    (plain : isPlain false x = true) : eval s r w n b none e = .ok x := by
  rcases ((sound agree n).eval (s := s) e env .none).inv with ⟨k, p, _⟩ | ⟨c, d, p, q, i⟩
  · rw [h] at p; cases p
  · rw [h] at p; cases p
    rw [q, i.eq plain]

end Craft
