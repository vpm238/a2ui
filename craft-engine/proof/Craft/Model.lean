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

/-!
# The engine, as a model

Each function here is named after the one in `crates/craft-core/src/runtime.rs` or `registry.rs` that
it describes. What the model leaves out is listed in the README.
-/

namespace Craft

inductive Part where
  | key (name : String)
  | index (i : Int)
  deriving DecidableEq, Repr

abbrev Parts := List Part

structure WidgetName where
  library : String
  widget : String
  deriving DecidableEq, Repr

/-- Which instance of a component some state belongs to: where it is, and what it is. -/
structure Owner where
  path : Parts
  widget : WidgetName
  deriving DecidableEq, Repr

inductive ErrorKind where
  | unknownFunction | invalidArgument | functionFailed | notAWidget | recursiveWidget
  | invalidValue | notAllowed | noState | outOfFuel
  deriving DecidableEq, Repr

/-- `Kind` in `model.rs`: what someone can write in a template. -/
inductive Expr where
  | missing
  | bool (b : Bool)
  | int (i : Int)
  | str (s : String)
  | list (items : List Expr)
  | map (entries : List (String × Expr))
  | loop (input output : Expr)
  | switch (input : Expr) (cases : List (Option Expr × Expr))
  | call (name : String) (arguments : List (String × Expr))
  | builder (argument : String) (widget : Expr)
  | args (parts : Parts)
  | data (parts : Parts)
  | media (parts : Parts)
  | event (parts : Parts)
  | state (parts : Parts)
  | builderArg (argument : String) (parts : Parts)
  | loopVar (depth : Nat) (parts : Parts)
  | eventHandler (name : String) (arguments : List (String × Expr))
  | setState (parts : Parts) (value : Expr)

mutual
/-- `Value` and `Special`. A handler also says which library wrote it (`by`): the engine doesn't
store that, and nothing here looks at it. It is only for the theorems to speak of. -/
inductive Value where
  | missing
  | bool (b : Bool)
  | int (i : Int)
  | str (s : String)
  | list (items : List Value)
  | map (entries : List (String × Value))
  | widget (name : WidgetName) (isTemplate : Bool) (arguments : List (String × Outcome))
      (site : String) (chain : List WidgetName)
  | builder (argument : String) (body : Expr) (env : Env)
  | event (by_ : String) (name : String) (payload : Payload)
  | setState (by_ : String) (owner : Owner) (parts : Parts) (payload : Payload)
  | callHandler (by_ : String) (handler : Value) (payload : Payload)
  | sealed (handler : Value)
  | hostWidget (id : String)
  | hostHandler (id : String)
/-- What evaluating an argument gave. -/
inductive Outcome where
  | ok (value : Value)
  | failed (kind : ErrorKind)
inductive Payload where
  | ready (value : Value)
  /-- It reads `event`, so it is computed when the handler fires. -/
  | atFire (isMap : Bool) (body : Expr) (env : Env)
/-- What the body of a declaration can refer to. -/
inductive Env where
  | mk (library : String) (declaration : String) (arguments : List (String × Outcome))
      (owner : Option Owner) (chain : List WidgetName) (loops : List Value)
      (builders : List (String × Value))
end

instance : Inhabited Value := ⟨.missing⟩

abbrev Entries := List (String × Value)

structure Permissions where
  data : List String
  events : List String
  imports : List String

structure Declaration where
  exported : Bool
  initialState : Option Entries
  root : Expr

inductive Library where
  | template (imports : List String) (widgets : List (String × Declaration))
  | primitive (widgets : List String)

/-- What is the same for everyone and holds no secret: the templates and the permissions. -/
structure Registry where
  libraries : List (String × Library)
  /-- `none` is a library that the app trusts. -/
  permissions : String → Option Permissions

/-- What can hold secrets. -/
structure World where
  data : Entries
  media : Value
  /-- The state that an owner has now, if it has any yet. -/
  state : Owner → Option Value
  /-- The app's functions, by library and name. -/
  hostFunction : String → String → Option (Entries → Except ErrorKind Value)

/-! ## Reading -/

/-- `Map::get`. -/
def get {α : Type} : List (String × α) → String → Option α
  | [], _ => none
  | (k, v) :: rest, name => if k = name then some v else get rest name

/-- `read_parts`. -/
def readParts : Value → Parts → Value
  | v, [] => v
  | .map entries, .key name :: rest =>
    match get entries name with
    | some v => readParts v rest
    | none => .missing
  | .list items, .index i :: rest =>
    match i with
    | .ofNat n =>
      match items[n]? with
      | some v => readParts v rest
      | none => .missing
    | .negSucc _ => .missing
  | _, _ :: _ => .missing

/-- `read_arguments`, for all of them. -/
def allArguments : List (String × Outcome) → Except ErrorKind Entries
  | [] => .ok []
  | (k, .ok v) :: rest =>
    match allArguments rest with
    | .ok all => .ok ((k, v) :: all)
    | .error e => .error e
  | (_, .failed e) :: _ => .error e

/-- `read_arguments`. -/
def readArguments (arguments : List (String × Outcome)) : Parts → Except ErrorKind Value
  | [] =>
    match allArguments arguments with
    | .ok all => .ok (.map all)
    | .error e => .error e
  | .key name :: rest =>
    match get arguments name with
    | some (.ok v) => .ok (readParts v rest)
    | some (.failed e) => .error e
    | none => .ok .missing
  | .index _ :: _ => .ok .missing

/-- The entries of `data` that `library` may read. -/
def allowedData (r : Registry) (w : World) (library : String) : Entries :=
  match r.permissions library with
  | none => w.data
  | some p => w.data.filter fun entry => p.data.contains entry.1

/-- `read_data`. -/
def readData (r : Registry) (w : World) (library : String) (parts : Parts) :
    Except ErrorKind Value :=
  match r.permissions library with
  | none => .ok (readParts (.map w.data) parts)
  | some p =>
    match parts with
    | [] => .ok (.map (w.data.filter fun entry => p.data.contains entry.1))
    | .key name :: rest =>
      if p.data.contains name then .ok (readParts (.map w.data) (.key name :: rest))
      else .error .notAllowed
    | .index _ :: _ => .error .notAllowed

/-! ## Looking up names -/

/-- `imports`: those that a library asks for and may use. -/
def imports (r : Registry) (library : String) : List String :=
  match get r.libraries library with
  | some (.template asked _) =>
    match r.permissions library with
    | none => asked
    | some p => asked.filter p.imports.contains
  | _ => []

structure Resolved where
  name : WidgetName
  /-- `none` for a building block of the app. -/
  declaration : Option Declaration

/-- `look_up`. -/
def lookUp (r : Registry) (library name from_ : String) (excluding : Option String) :
    Option Resolved :=
  match get r.libraries library with
  | some (.template _ widgets) =>
    match get widgets name with
    | some d =>
      if library = from_ then
        if excluding = some name then none else some ⟨⟨library, name⟩, some d⟩
      else if d.exported then some ⟨⟨library, name⟩, some d⟩ else none
    | none => none
  | some (.primitive widgets) =>
    if widgets.contains name then some ⟨⟨library, name⟩, none⟩ else none
  | none => none

/-- `split_qualified`. -/
def splitQualified (name : String) : Option String × String :=
  match name.splitOn "::" with
  | library :: rest@(_ :: _) => (some library, "::".intercalate rest)
  | _ => (none, name)

inductive CallKind where
  | absent
  | handlerCall
  | widget (found : Resolved)
  | standard (body : Entries → Except ErrorKind Value)
  | host (library name : String)
  | unknown

/-- `resolve_in`. -/
def resolve (r : Registry) (from_ name : String) (excluding : Option String) : Option Resolved :=
  match splitQualified name with
  | (some library, bare) =>
    if (imports r from_).contains library || library = from_ then
      lookUp r library bare from_ excluding
    else none
  | (none, bare) =>
    match lookUp r from_ bare from_ excluding with
    | some found => some found
    | none =>
      if (imports r from_).contains "core" then lookUp r "core" bare from_ none else none

/-- `classify`. `standard` has the functions that every template can call: they are given values and
nothing else. -/
def classify (standard : String → Option (Entries → Except ErrorKind Value)) (r : Registry)
    (from_ name declaration : String) : CallKind :=
  if name = "absent" then .absent
  else if name = "call" then .handlerCall
  else
    match resolve r from_ name (some declaration) with
    | some found => .widget found
    | none =>
      match splitQualified name with
      | (none, bare) =>
        match standard bare with
        | some f => .standard f
        | none => .unknown
      | (some library, bare) =>
        if (imports r from_).contains library then .host library bare else .unknown

/-! ## Evaluating -/

mutual
/-- `check_plain`: whether `value` holds no widget, builder or (unless `handlers`) handler. -/
def isPlain (handlers : Bool) : Value → Bool
  | .list items => areItemsPlain handlers items
  | .map entries => areEntriesPlain handlers entries
  | .event .. | .setState .. | .callHandler .. | .sealed _ | .hostHandler _ => handlers
  | .widget .. | .builder .. | .hostWidget _ => false
  | _ => true
def areItemsPlain (handlers : Bool) : List Value → Bool
  | [] => true
  | v :: rest => isPlain handlers v && areItemsPlain handlers rest
def areEntriesPlain (handlers : Bool) : Entries → Bool
  | [] => true
  | (_, v) :: rest => isPlain handlers v && areEntriesPlain handlers rest
end

mutual
/-- `value_equals`, for plain values. -/
def valueEquals : Value → Value → Bool
  | .missing, .missing => true
  | .bool a, .bool b => a == b
  | .int a, .int b => a == b
  | .str a, .str b => a == b
  | .list a, .list b => itemsEqual a b
  | .map a, .map b => a.length == b.length && entriesEqual a b
  | _, _ => false
def itemsEqual : List Value → List Value → Bool
  | [], [] => true
  | a :: as, b :: bs => valueEquals a b && itemsEqual as bs
  | _, _ => false
def entriesEqual : Entries → Entries → Bool
  | [], _ => true
  | (k, a) :: rest, all =>
    (match get all k with
     | some b => valueEquals a b
     | none => false) && entriesEqual rest all
end

mutual
/-- `sealed`: `value` with its handlers sealed. -/
def sealValue : Value → Value
  | .list items => .list (sealItems items)
  | .map entries => .map (sealEntries entries)
  | .event b n p => .sealed (.event b n p)
  | .setState b o ps p => .sealed (.setState b o ps p)
  | .callHandler b h p => .sealed (.callHandler b h p)
  | .hostHandler id => .sealed (.hostHandler id)
  | v => v
def sealItems : List Value → List Value
  | [] => []
  | v :: rest => sealValue v :: sealItems rest
def sealEntries : Entries → Entries
  | [] => []
  | (k, v) :: rest => (k, sealValue v) :: sealEntries rest
end

mutual
/-- `References::of(..).reads_event`. -/
def readsEvent : Expr → Bool
  | .event _ => true
  | .list items => itemsReadEvent items
  | .map entries => entriesReadEvent entries
  | .loop i o => readsEvent i || readsEvent o
  | .switch i cases => readsEvent i || casesReadEvent cases
  | .call _ arguments => entriesReadEvent arguments
  | .builder _ w => readsEvent w
  | .eventHandler _ arguments => entriesReadEvent arguments
  | .setState _ v => readsEvent v
  | _ => false
def itemsReadEvent : List Expr → Bool
  | [] => false
  | e :: rest => readsEvent e || itemsReadEvent rest
def entriesReadEvent : List (String × Expr) → Bool
  | [] => false
  | (_, e) :: rest => readsEvent e || entriesReadEvent rest
def casesReadEvent : List (Option Expr × Expr) → Bool
  | [] => false
  | (none, e) :: rest => readsEvent e || casesReadEvent rest
  | (some k, e) :: rest => readsEvent k || readsEvent e || casesReadEvent rest
end

abbrev Standard := String → Option (Entries → Except ErrorKind Value)

def mayFire (r : Registry) (library name : String) : Bool :=
  match r.permissions library with
  | none => true
  | some p => p.events.contains name

/-- Runs a function, whose arguments and result must be plain. -/
def apply (f : Entries → Except ErrorKind Value) (arguments : Entries) : Except ErrorKind Value :=
  match f arguments with
  | .ok v => if isPlain false v then .ok v else .error .functionFailed
  | .error e => .error e

/-- What `eval_payload` accepts. -/
def checkPayload (isMap : Bool) (v : Value) : Except ErrorKind Value :=
  if isPlain false v then
    match isMap, v with
    | false, v => .ok v
    | true, .map entries => .ok (.map entries)
    | true, _ => .error .invalidValue
  else .error .invalidValue

/-- The state of an instance: what it was set to, or else what its declaration starts with. -/
def stateOf (r : Registry) (w : World) (owner : Owner) : Value :=
  match w.state owner with
  | some v => v
  | none =>
    match get r.libraries owner.widget.library with
    | some (.template _ widgets) =>
      match get widgets owner.widget.widget with
      | some d => (d.initialState.map Value.map).getD .missing
      | none => .missing
    | _ => .missing

mutual
/-- `eval_node`. `ev` holds the event's arguments while a handler fires. -/
def eval (s : Standard) (r : Registry) (w : World) :
    Nat → Env → Option Value → Expr → Except ErrorKind Value
  | 0, _, _, _ => .error .outOfFuel
  | n + 1, .mk lib decl arguments owner chain loops builders, ev, e =>
    let env := Env.mk lib decl arguments owner chain loops builders
    match e with
    | .missing => .ok .missing
    | .bool b => .ok (.bool b)
    | .int i => .ok (.int i)
    | .str t => .ok (.str t)
    | .list items =>
      match evalItems s r w n env ev items with
      | .ok vs => .ok (.list vs)
      | .error k => .error k
    | .map entries =>
      match evalEntries s r w n env ev false entries with
      | .ok vs => .ok (.map vs)
      | .error k => .error k
    | .loop .. => .error .invalidValue
    | .switch input cases =>
      match eval s r w n env ev input with
      | .ok v => if isPlain false v then evalCases s r w n env ev v none cases
                 else .error .invalidValue
      | .error k => .error k
    | .args parts => readArguments arguments parts
    | .data parts => readData r w lib parts
    | .media parts => .ok (readParts w.media parts)
    | .state parts =>
      match owner with
      | some o => .ok (readParts (stateOf r w o) parts)
      | none => .ok .missing
    | .event parts =>
      match ev with
      | some v => .ok (readParts v parts)
      | none => .error .invalidValue
    | .loopVar depth parts =>
      match loops[depth]? with
      | some v => .ok (readParts v parts)
      | none => .error .invalidValue
    | .builderArg argument parts =>
      match get builders argument with
      | some v => .ok (readParts v parts)
      | none => .error .invalidValue
    | .builder argument body => .ok (.builder argument body env)
    | .eventHandler name entries =>
      if mayFire r lib name then
        match evalPayload s r w n env ev true (.map entries) with
        | .ok p => .ok (.event lib name p)
        | .error k => .error k
      else .error .notAllowed
    | .setState parts value =>
      match owner with
      | none => .error .noState
      | some o =>
        match evalPayload s r w n env ev false value with
        | .ok p => .ok (.setState lib o parts p)
        | .error k => .error k
    | .call name entries =>
      match classify s r lib name decl with
      | .absent => if entries.isEmpty then .ok .missing else .error .invalidArgument
      | .unknown => .error .unknownFunction
      | .handlerCall =>
        match eval s r w n env ev ((get entries "handler").getD .missing) with
        | .error k => .error k
        | .ok h =>
          if isPlain true h then
            match evalPayload s r w n env ev true ((get entries "arguments").getD (.map [])) with
            | .ok p => .ok (.callHandler lib h p)
            | .error k => .error k
          else .error .invalidValue
      | .widget found =>
        let isSealed := found.declaration.isSome && found.name.library != lib
          && (r.permissions found.name.library).isSome
        .ok (.widget found.name found.declaration.isSome
          (evalArguments s r w n env ev isSealed entries) lib chain)
      | .standard f =>
        match evalEntries s r w n env ev true entries with
        | .error k => .error k
        | .ok vs => if isPlain false (.map vs) then apply f vs else .error .invalidValue
      | .host library bare =>
        match w.hostFunction library bare with
        | none => .error .unknownFunction
        | some f =>
          match evalEntries s r w n env ev true entries with
          | .error k => .error k
          | .ok vs => if isPlain false (.map vs) then apply f vs else .error .invalidValue

/-- `payload`: what a handler carries, or how to compute it when it fires. -/
def evalPayload (s : Standard) (r : Registry) (w : World) :
    Nat → Env → Option Value → Bool → Expr → Except ErrorKind Payload
  | 0, _, _, _, _ => .error .outOfFuel
  | n + 1, env, ev, isMap, body =>
    if readsEvent body then .ok (.atFire isMap body env)
    else
      match eval s r w n env ev body with
      | .error k => .error k
      | .ok v =>
        match checkPayload isMap v with
        | .ok v => .ok (.ready v)
        | .error k => .error k

/-- `add_element`, for each element of a list. -/
def evalItems (s : Standard) (r : Registry) (w : World) :
    Nat → Env → Option Value → List Expr → Except ErrorKind (List Value)
  | 0, _, _, _ => .error .outOfFuel
  | _ + 1, _, _, [] => .ok []
  | n + 1, env, ev, .loop input output :: rest =>
    match eval s r w n env ev input with
    | .error k => .error k
    | .ok (.list items) =>
      match evalLoop s r w n env ev output items with
      | .error k => .error k
      | .ok vs =>
        match evalItems s r w n env ev rest with
        | .ok more => .ok (vs ++ more)
        | .error k => .error k
    | .ok _ => evalItems s r w n env ev rest
  | n + 1, env, ev, e :: rest =>
    match eval s r w n env ev e with
    | .error k => .error k
    | .ok v =>
      match evalItems s r w n env ev rest with
      | .ok more => .ok (v :: more)
      | .error k => .error k

/-- One round of a loop for each item. -/
def evalLoop (s : Standard) (r : Registry) (w : World) :
    Nat → Env → Option Value → Expr → List Value → Except ErrorKind (List Value)
  | 0, _, _, _, _ => .error .outOfFuel
  | _ + 1, _, _, _, [] => .ok []
  | n + 1, .mk lib decl arguments owner chain loops builders, ev, output, item :: rest =>
    match evalItems s r w n (.mk lib decl arguments owner chain (item :: loops) builders) ev
      [output] with
    | .error k => .error k
    | .ok vs =>
      match evalLoop s r w n (.mk lib decl arguments owner chain loops builders) ev output rest with
      | .ok more => .ok (vs ++ more)
      | .error k => .error k

/-- The entries of a map, or (with `plain`) the arguments of a function, which must be plain. -/
def evalEntries (s : Standard) (r : Registry) (w : World) :
    Nat → Env → Option Value → Bool → List (String × Expr) → Except ErrorKind Entries
  | 0, _, _, _, _ => .error .outOfFuel
  | _ + 1, _, _, _, [] => .ok []
  | n + 1, env, ev, plain, (k, e) :: rest =>
    match eval s r w n env ev e with
    | .error k => .error k
    | .ok v =>
      if plain && !isPlain false v then .error .invalidValue
      else
        match evalEntries s r w n env ev plain rest with
        | .ok more => .ok ((k, v) :: more)
        | .error k => .error k

/-- The arguments of a widget: one that fails matters only once it is read. -/
def evalArguments (s : Standard) (r : Registry) (w : World) :
    Nat → Env → Option Value → Bool → List (String × Expr) → List (String × Outcome)
  | 0, _, _, _, _ => []
  | _ + 1, _, _, _, [] => []
  | n + 1, env, ev, isSealed, (k, e) :: rest =>
    let outcome := match eval s r w n env ev e with
      | .ok v => .ok (if isSealed then sealValue v else v)
      | .error e => .failed e
    (k, outcome) :: evalArguments s r w n env ev isSealed rest

/-- `eval_switch`, after its input. -/
def evalCases (s : Standard) (r : Registry) (w : World) :
    Nat → Env → Option Value → Value → Option Expr → List (Option Expr × Expr) →
    Except ErrorKind Value
  | 0, _, _, _, _, _ => .error .outOfFuel
  | _ + 1, _, _, _, none, [] => .ok .missing
  | n + 1, env, ev, _, some e, [] => eval s r w n env ev e
  | n + 1, env, ev, input, _, (none, e) :: rest => evalCases s r w n env ev input (some e) rest
  | n + 1, env, ev, input, otherwise, (some k, e) :: rest =>
    match eval s r w n env ev k with
    | .error k => .error k
    | .ok key =>
      if isPlain false key then
        if valueEquals input key then eval s r w n env ev e
        else evalCases s r w n env ev input otherwise rest
      else .error .invalidValue
end

/-! ## Expanding -/

/-- What the app draws. The engine has no `box`: here it marks whose part of the screen something
is. That is the library of a template, or the library that wrote the call of a building block. -/
inductive Tree where
  | box (by_ : String) (inside : Tree)
  | widget (name : WidgetName) (arguments : List (String × Tree))
  | error (kind : ErrorKind)
  | list (items : List Tree)
  | map (entries : List (String × Tree))
  | builder (value : Value) (path : Parts)
  | handler (value : Value)
  | hostWidget (id : String)
  | value (value : Value)

def declarationOf (r : Registry) (name : WidgetName) : Option Declaration :=
  match get r.libraries name.library with
  | some (.template _ widgets) => get widgets name.widget
  | _ => none

mutual
/-- `expand_widget`. -/
def expandWidget (s : Standard) (r : Registry) (w : World) :
    Nat → Parts → WidgetName → Bool → List (String × Outcome) → String → List WidgetName → Tree
  | 0, _, _, _, _, _, _ => .error .outOfFuel
  | n + 1, path, name, false, arguments, site, _ =>
    .box site <|
      match allArguments arguments with
      | .error k => .error k
      | .ok vs => .widget name (placeEntries s r w n path vs)
  | n + 1, path, name, true, arguments, _, chain =>
    .box name.library <|
      if chain.contains name then .error .recursiveWidget
      else
        match declarationOf r name with
        | none => .error .notAWidget
        | some d =>
          let owner := if d.initialState.isSome then some ⟨path, name⟩ else none
          let env := Env.mk name.library name.widget arguments owner (name :: chain) [] []
          expandResult s r w n path (eval s r w n env none d.root)

/-- `expand_result`. -/
def expandResult (s : Standard) (r : Registry) (w : World) :
    Nat → Parts → Except ErrorKind Value → Tree
  | 0, _, _ => .error .outOfFuel
  | _ + 1, _, .error k => .error k
  | n + 1, path, .ok (.widget name isTemplate arguments site chain) =>
    expandWidget s r w n path name isTemplate arguments site chain
  | _ + 1, _, .ok (.hostWidget id) => .hostWidget id
  | _ + 1, _, .ok _ => .error .notAWidget

/-- `place`. -/
def place (s : Standard) (r : Registry) (w : World) : Nat → Parts → Value → Tree
  | 0, _, _ => .error .outOfFuel
  | n + 1, path, v =>
    match v with
    | .widget name isTemplate arguments site chain =>
      expandWidget s r w n path name isTemplate arguments site chain
    | .list items => .list (placeItems s r w n path 0 items)
    | .map entries => .map (placeEntries s r w n path entries)
    | .hostWidget id => .hostWidget id
    | .builder a b env => .builder (.builder a b env) path
    | .event .. | .setState .. | .callHandler .. | .sealed _ | .hostHandler _ => .handler v
    | _ => .value v

def placeItems (s : Standard) (r : Registry) (w : World) :
    Nat → Parts → Nat → List Value → List Tree
  | 0, _, _, _ => []
  | _ + 1, _, _, [] => []
  | n + 1, path, i, v :: rest =>
    place s r w n (path ++ [.index i]) v :: placeItems s r w n path (i + 1) rest

def placeEntries (s : Standard) (r : Registry) (w : World) :
    Nat → Parts → Entries → List (String × Tree)
  | 0, _, _ => []
  | _ + 1, _, [] => []
  | n + 1, path, (k, v) :: rest =>
    (k, place s r w n (path ++ [.key k]) v) :: placeEntries s r w n path rest
end

/-- `expand_item`: what a builder makes for `item`. -/
def expandItem (s : Standard) (r : Registry) (w : World) (n : Nat) (path : Parts) (item : Value) :
    Value → Tree
  | .builder argument body (.mk lib decl arguments owner chain loops builders) =>
    .box lib (expandResult s r w n path
      (eval s r w n (.mk lib decl arguments owner chain loops ((argument, item) :: builders))
        none body))
  | _ => .error .notAWidget

/-! ## Firing -/

/-- `Map::insert`. -/
def insert : Entries → String → Value → Entries
  | [], k, v => [(k, v)]
  | (k', v') :: rest, k, v => if k' = k then (k, v) :: rest else (k', v') :: insert rest k v

/-- `merged`: `base`, with the entries of `over` added or replaced. -/
def merged (base over : Entries) : Entries :=
  over.foldl (fun all entry => insert all entry.1 entry.2) base

inductive Fired where
  | event (by_ : String) (name : String) (arguments : Entries)
  | setState (by_ : String) (owner : Owner) (parts : Parts) (value : Value)
  | host (id : String) (arguments : Entries)
  | error (kind : ErrorKind)

/-- `Firing::payload`. -/
def firePayload (s : Standard) (r : Registry) (w : World) (n : Nat) (event : Entries) :
    Payload → Except ErrorKind Value
  | .ready v => .ok v
  | .atFire isMap body env =>
    match eval s r w n env (some (.map event)) body with
    | .error k => .error k
    | .ok v => checkPayload isMap v

mutual
/-- `Firing::run`: `added` is what a library with limits gave a sealed handler. -/
def run (s : Standard) (r : Registry) (w : World) :
    Nat → Value → Entries → Entries → List Fired
  | 0, _, _, _ => []
  | n + 1, handler, arguments, added =>
    let all := merged added arguments
    match handler with
    | .list items => runAll s r w n items arguments added
    | .hostHandler id => [.host id all]
    | .event by_ name p =>
      match firePayload s r w n all p with
      | .error k => [.error k]
      | .ok (.map own) => [.event by_ name (merged added (merged own arguments))]
      | .ok _ => []
    | .setState by_ owner parts p =>
      match firePayload s r w n all p with
      | .error k => [.error k]
      | .ok v => [.setState by_ owner parts v]
    | .callHandler _ h p =>
      match firePayload s r w n all p with
      | .error k => [.error k]
      | .ok (.map own) => run s r w n h (merged arguments own) added
      | .ok _ => []
    | .sealed h => run s r w n h [] all
    | _ => []
def runAll (s : Standard) (r : Registry) (w : World) :
    Nat → List Value → Entries → Entries → List Fired
  | 0, _, _, _ => []
  | _ + 1, [], _, _ => []
  | n + 1, h :: rest, arguments, added =>
    run s r w n h arguments added ++ runAll s r w n rest arguments added
end

end Craft
