// Copyright 2024 Google LLC
//
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//     https://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

//! Expands a template into a tree of building blocks, keeps its local state and fires its handlers.

use std::borrow::Cow;
use std::cell::Cell;
use std::fmt;
use std::sync::{Arc, OnceLock};

use foldhash::{HashMap, HashMapExt, HashSet, HashSetExt};

use crate::binary::plain_map;
use crate::functions::{equality_units, Context, FunctionError, WorkMeter};
use crate::limits::{check_value, truncated, truncated_to, Limit, LimitError, Limits};
use crate::map::{Map, Str};
use crate::media::Media;
use crate::model::{
    Call, Declaration, Kind, LibraryName, Node, NodeRef, Part, Parts, Position, Switch, WidgetName,
};
use crate::registry::{read_parts, CallKind, Callable, Registry, Resolved, UnresolvedReason};
use crate::value::{utf16_len, value_equals, Value};

/// Values that only the runtime makes: templates pass them on, but can't compute with them.
#[derive(Debug)]
pub enum Special {
    /// A widget that hasn't been expanded yet.
    Widget(WidgetCall),
    /// `(item) => Widget(...)`.
    Builder(Closure),
    Handler(Handler),
    /// A widget of the host's, passed as an argument. The host knows it by this id.
    HostWidget(Str),
    /// A handler of the host's, passed as an argument.
    HostHandler(Str),
}

impl Special {
    pub fn host_handler(id: &str) -> Value {
        Value::Special(Arc::new(Special::HostHandler(id.into())))
    }

    pub fn host_widget(id: &str) -> Value {
        Value::Special(Arc::new(Special::HostWidget(id.into())))
    }
}

/// What to do when an event fires.
#[derive(Debug)]
pub enum Handler {
    /// `event "name" {...}`
    Event { name: Str, arguments: Payload },
    /// `set state.x = ...`
    SetState {
        owner: Arc<StateOwner>,
        parts: Parts,
        value: Payload,
    },
    /// `call handler {...}`
    Call { handler: Value, arguments: Payload },
    /// A handler that was passed to a library with limits. What that library gives it can add to the
    /// handler's own arguments, but not replace them.
    Sealed(Value),
}

/// What a handler carries.
#[derive(Debug)]
pub enum Payload {
    Ready(Value),
    /// It reads `event`, so it is computed when the handler fires.
    AtFire(Box<Deferred>),
}

#[derive(Debug)]
pub struct Deferred {
    /// The handler's node, which holds the payload's.
    node: NodeRef,
    env: Arc<Env>,
    depth: usize,
    data: Value,
    media: Value,
}

/// A template's instance in the tree that has local state.
#[derive(Debug)]
pub struct StateOwner {
    id: u64,
    pub path: Vec<Part>,
    pub widget: WidgetName,
}

#[derive(Debug)]
pub struct WidgetCall {
    widget: Resolved,
    arguments: Arguments,
    site: Arc<Env>,
    /// The call's node, for error messages; `None` for the root.
    node: Option<NodeRef>,
}

#[derive(Debug)]
enum Arguments {
    /// A primitive's: evaluated when it is expanded.
    Nodes(NodeRef),
    /// A template's: each is evaluated when the template first reads it.
    Lazy(Arc<Map<Argument>>),
}

#[derive(Debug)]
struct Argument {
    source: Option<(NodeRef, Arc<Env>)>,
    /// It goes from one library to another that has limits, so its handlers are sealed.
    is_sealed: bool,
    outcome: OnceLock<Result<Value, Box<Failure>>>,
}

impl Argument {
    fn ready(value: Value) -> Self {
        Argument {
            source: None,
            is_sealed: false,
            outcome: OnceLock::from(Ok(value)),
        }
    }

    fn lazy(node: NodeRef, env: Arc<Env>, is_sealed: bool) -> Self {
        Argument {
            source: Some((node, env)),
            is_sealed,
            outcome: OnceLock::new(),
        }
    }
}

/// What the body of a declaration can refer to.
#[derive(Clone, Debug)]
struct Env {
    library: LibraryName,
    declaration: Option<Str>,
    arguments: Arc<Map<Argument>>,
    owner: Option<Arc<StateOwner>>,
    /// The templates being expanded around this one, innermost first: none may call itself.
    chain: Option<Arc<Chain>>,
    /// The items of the enclosing loops, innermost first.
    loops: Option<Arc<Bound<()>>>,
    /// The arguments of the enclosing builders, innermost first.
    builders: Option<Arc<Bound<Str>>>,
}

#[derive(Debug)]
struct Chain {
    declaration: Arc<Declaration>,
    outer: Option<Arc<Chain>>,
}

#[derive(Debug)]
struct Bound<N> {
    name: N,
    value: Value,
    outer: Option<Arc<Bound<N>>>,
}

impl Env {
    fn outside(library: LibraryName) -> Arc<Env> {
        Arc::new(Env {
            library,
            declaration: None,
            arguments: Arc::default(),
            owner: None,
            chain: None,
            loops: None,
            builders: None,
        })
    }

    fn is_expanding(&self, declaration: &Arc<Declaration>) -> bool {
        let mut link = &self.chain;
        while let Some(chain) = link {
            if Arc::ptr_eq(&chain.declaration, declaration) {
                return true;
            }
            link = &chain.outer;
        }
        false
    }

    fn loop_item(&self, depth: i64) -> Option<&Value> {
        let mut scope = self.loops.as_ref()?;
        for _ in 0..usize::try_from(depth).ok()? {
            scope = scope.outer.as_ref()?;
        }
        Some(&scope.value)
    }

    fn builder_argument(&self, name: &str) -> Option<&Value> {
        let mut link = &self.builders;
        while let Some(scope) = link {
            if &*scope.name == name {
                return Some(&scope.value);
            }
            link = &scope.outer;
        }
        None
    }

    /// Where an error in this body is reported.
    fn template(&self) -> Option<WidgetName> {
        Some(WidgetName {
            library: self.library.clone(),
            widget: self.declaration.clone()?,
        })
    }
}

/// A builder and the variables it can see.
#[derive(Debug)]
pub struct Closure {
    node: NodeRef,
    env: Arc<Env>,
}

/// The expanded UI: what an adapter draws.
#[derive(Clone, Debug)]
pub enum Tree {
    /// A building block of the host.
    Widget(Arc<Widget>),
    HostWidget(Str),
    /// Drawn where something failed. The same error is in `Expansion::errors`.
    Error(Arc<ExpansionError>),
    Builder(Arc<PlacedBuilder>),
    /// Holds at least one entry that isn't a plain value.
    List(Vec<Tree>),
    Map(Map<Tree>),
    /// What a control fires: pass it to `Runtime::fire`.
    Handler(Value),
    /// A plain value.
    Value(Value),
}

#[derive(Debug)]
pub struct Widget {
    pub name: WidgetName,
    pub arguments: Map<Tree>,
}

/// A builder in the tree. `Runtime::expand_builder` makes the widget for an item.
#[derive(Debug)]
pub struct PlacedBuilder {
    closure: Value,
    pub path: Vec<Part>,
    depth: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ErrorKind {
    UnknownFunction,
    InvalidArgument,
    FunctionFailed,
    NotEvaluated,
    NotAWidget,
    RecursiveWidget,
    InvalidValue,
    /// The template's library has no permission for it.
    NotAllowed,
    NoState,
    DepthExceeded,
    StringTooLong,
    StepsExceeded,
    NodesExceeded,
    /// Only when firing: the setter's state is gone, or has no such key.
    UnknownState,
    /// Only when firing: state was not set to an absent value.
    AbsentValue,
}

impl ErrorKind {
    pub fn name(self) -> &'static str {
        match self {
            ErrorKind::UnknownFunction => "unknownFunction",
            ErrorKind::InvalidArgument => "invalidArgument",
            ErrorKind::FunctionFailed => "functionFailed",
            ErrorKind::NotEvaluated => "notEvaluated",
            ErrorKind::NotAWidget => "notAWidget",
            ErrorKind::RecursiveWidget => "recursiveWidget",
            ErrorKind::InvalidValue => "invalidValue",
            ErrorKind::NotAllowed => "notAllowed",
            ErrorKind::NoState => "noState",
            ErrorKind::DepthExceeded => "depthExceeded",
            ErrorKind::StringTooLong => "stringTooLong",
            ErrorKind::StepsExceeded => "stepsExceeded",
            ErrorKind::NodesExceeded => "nodesExceeded",
            ErrorKind::UnknownState => "unknownState",
            ErrorKind::AbsentValue => "absentValue",
        }
    }
}

impl From<&LimitError> for ErrorKind {
    fn from(error: &LimitError) -> Self {
        match error.limit {
            Limit::MaxStringBytes => ErrorKind::StringTooLong,
            _ => ErrorKind::DepthExceeded,
        }
    }
}

/// Something in a template failed. The rest of the UI still renders.
#[derive(Clone, Debug)]
pub struct ExpansionError {
    pub kind: ErrorKind,
    pub message: String,
    /// Where in the tree: argument names and list indexes from the root.
    pub path: Vec<Part>,
    /// The template whose body failed, and where in its source.
    pub template: Option<WidgetName>,
    pub position: Option<Position>,
}

impl fmt::Display for ExpansionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(template) = &self.template {
            write!(f, "{template}")?;
            if let Some(p) = self.position {
                write!(f, ", line {} column {}", p.line, p.column)?;
            }
            f.write_str(": ")?;
        }
        f.write_str(&self.message)
    }
}

/// The local state of one template instance, as it was when the tree was expanded.
#[derive(Clone, Debug)]
pub struct ExpandedState {
    pub owner: Arc<StateOwner>,
    pub value: Value,
}

/// One render.
#[derive(Clone, Debug)]
pub struct Expansion {
    pub root: Tree,
    pub states: Vec<ExpandedState>,
    pub errors: Vec<Arc<ExpansionError>>,
    pub steps: usize,
    pub nodes: usize,
}

/// Something for the host to act on.
#[derive(Clone, Debug)]
pub enum HostEvent {
    /// `event "name" {...}` in a template.
    Template { name: Str, arguments: Map<Value> },
    /// A handler that the host passed in as an argument.
    Handler { id: Str, arguments: Map<Value> },
}

#[derive(Clone, Debug)]
pub struct FireError {
    pub kind: ErrorKind,
    pub message: String,
}

/// What firing a handler did.
#[derive(Clone, Debug, Default)]
pub struct Fired {
    pub events: Vec<HostEvent>,
    pub errors: Vec<FireError>,
    /// The UI must be expanded again.
    pub state_changed: bool,
}

/// Whether firing `value` would do anything. A control whose handler wouldn't is disabled.
pub fn is_runnable(value: &Value) -> bool {
    match value {
        Value::List(items) => items.iter().any(is_runnable),
        Value::Special(special) => match &**special {
            Special::HostHandler(_) => true,
            Special::Handler(Handler::Call { handler, .. } | Handler::Sealed(handler)) => {
                is_runnable(handler)
            }
            Special::Handler(_) => true,
            _ => false,
        },
        _ => false,
    }
}

/// A place in the tree. Paths live on the stack while expanding, and are copied when kept.
#[derive(Clone, Copy)]
enum Path<'a> {
    Start(&'a [Part]),
    Key(&'a Path<'a>, &'a Str),
    Index(&'a Path<'a>, usize),
}

impl Path<'_> {
    fn to_vec(self) -> Vec<Part> {
        match self {
            Path::Start(parts) => parts.to_vec(),
            Path::Key(parent, key) => {
                let mut parts = parent.to_vec();
                parts.push(Part::Key(key.clone()));
                parts
            }
            Path::Index(parent, index) => {
                let mut parts = parent.to_vec();
                parts.push(Part::Index(index as i64));
                parts
            }
        }
    }
}

/// An error on its way to the nearest widget, which it replaces.
#[derive(Clone, Debug)]
struct Failure {
    kind: ErrorKind,
    message: String,
    /// The body it happened in.
    env: Option<Arc<Env>>,
    position: Option<Position>,
}

impl Failure {
    /// Records the innermost place that has a position, in the body the error happened in.
    fn locate(&mut self, env: &Arc<Env>, node: Option<&Node>) {
        let scope = self.env.get_or_insert_with(|| env.clone());
        if self.position.is_none()
            && scope.library == env.library
            && scope.declaration == env.declaration
        {
            self.position = node.and_then(|n| n.position);
        }
    }
}

/// Why evaluating stopped.
#[derive(Debug)]
enum Raised {
    /// One widget fails; an error takes its place.
    Failure(Box<Failure>),
    /// The whole render is over its budget.
    Stop(Box<FireError>),
}

type Eval<T> = Result<T, Raised>;

fn fail<T>(kind: ErrorKind, message: String) -> Eval<T> {
    Err(Raised::Failure(Box::new(Failure {
        kind,
        message,
        env: None,
        position: None,
    })))
}

fn located<T>(result: Eval<T>, env: &Arc<Env>, node: Option<&Node>) -> Eval<T> {
    result.map_err(|mut raised| {
        if let Raised::Failure(failure) = &mut raised {
            failure.locate(env, node);
        }
        raised
    })
}

/// A path such as `state.a.b`, shortened for messages.
fn written(head: &str, parts: &[Part]) -> String {
    let mut text = head.to_owned();
    for part in parts.iter().take(4) {
        text.push('.');
        text.push_str(&truncated_to(&part.to_string(), 20));
    }
    if parts.len() > 4 {
        text.push_str(&format!(".… ({} parts)", parts.len()));
    }
    text
}

/// The state of one template instance.
struct Instance {
    owner: Arc<StateOwner>,
    declaration: Arc<Declaration>,
    generation: u64,
    value: Value,
    /// How many nodes `value` has, once a setter has counted them.
    nodes: Option<usize>,
}

/// Where `evaluate` reads what an expression refers to.
#[derive(Clone, Debug, Default)]
pub struct Scope {
    pub declaration: Option<Str>,
    pub arguments: Map<Value>,
    pub data: Value,
    pub state: Value,
    pub media: Option<Media>,
}

/// Evaluates one expression, as if it were written in `library`: for tools and tests.
pub fn evaluate(
    registry: Registry,
    node: &NodeRef,
    library: &LibraryName,
    scope: Scope,
) -> Result<Value, FireError> {
    let name = scope.declaration.clone().unwrap_or_default();
    let widget = WidgetName {
        library: library.clone(),
        widget: name.clone(),
    };
    let mut runtime = Runtime::new(registry, library.clone(), &name);
    runtime.set_media(scope.media);
    let declaration = Arc::new(Declaration {
        name,
        exported: false,
        initial_state: None,
        root: node.clone(),
    });
    let owner = runtime
        .enter(Vec::new(), &widget, &declaration, &Map::new())
        .owner
        .clone();
    if let Some(instance) = runtime.instance_mut(owner.id) {
        instance.value = scope.state;
    }
    let arguments = scope.arguments.iter();
    let arguments = arguments.map(|(k, v)| (k.clone(), Argument::ready(v.clone())));
    let env = Arc::new(Env {
        declaration: scope.declaration,
        arguments: Arc::new(arguments.collect()),
        owner: Some(owner),
        ..(*Env::outside(library.clone())).clone()
    });
    let mut pass = Pass::new(&mut runtime, scope.data);
    pass.is_expression = true;
    pass.eval(node, &env).map_err(|raised| match raised {
        Raised::Stop(stop) => *stop,
        Raised::Failure(f) => FireError {
            kind: f.kind,
            message: f.message,
        },
    })
}

/// What a handler's payload refers to, found once per node.
struct References {
    reads_event: bool,
    /// The arguments it reads: `None` stands for all of them.
    arguments: Vec<Option<Str>>,
    units: usize,
}

/// One surface: a template with its inputs and its local state.
pub struct Runtime {
    registry: Registry,
    library: LibraryName,
    widget: Str,
    arguments: Result<Map<Value>, LimitError>,
    data: Result<Value, LimitError>,
    media: Option<Media>,
    media_value: Value,
    states: HashMap<(Vec<Part>, WidgetName), Instance>,
    /// The key in `states` of each live owner.
    owners: HashMap<u64, (Vec<Part>, WidgetName)>,
    next_owner: u64,
    /// By the payload's address. The node is kept alive, so its address is not reused.
    references: HashMap<usize, (NodeRef, Arc<References>)>,
    /// What each call does, by the address of its node, which is kept alive too.
    calls: HashMap<usize, KnownCall>,
}

/// What a call does, and where: a library can be registered under two names.
struct KnownCall {
    _node: NodeRef,
    library: LibraryName,
    declaration: Option<Str>,
    kind: Arc<CallKind>,
}

fn host_value(value: Value, limits: &Limits) -> Result<Value, LimitError> {
    check_value(&value, limits, &mut |_| {})?;
    Ok(value)
}

impl Runtime {
    /// A surface that shows the template `widget` of `library`.
    pub fn new(registry: Registry, library: LibraryName, widget: &str) -> Self {
        Runtime {
            registry,
            library,
            widget: widget.into(),
            arguments: Ok(Map::new()),
            data: Ok(Value::Missing),
            media: None,
            media_value: Value::Missing,
            states: HashMap::new(),
            owners: HashMap::new(),
            next_owner: 0,
            references: HashMap::new(),
            calls: HashMap::new(),
        }
    }

    pub fn registry(&self) -> &Registry {
        &self.registry
    }

    /// Uses the libraries of `registry` from now on. State of templates that were registered again
    /// starts over; other state is kept.
    pub fn set_registry(&mut self, registry: Registry) {
        self.registry = registry;
        self.references.clear();
        self.calls.clear();
        let registry = &self.registry;
        self.states
            .retain(|(_, widget), i| i.generation == registry.generation(&widget.library));
        self.forget_owners();
    }

    /// Sets the root template's arguments. They may hold host handlers and widgets.
    pub fn set_arguments(&mut self, arguments: Map<Value>) {
        let checked = host_value(Value::map(arguments.clone()), self.registry.limits());
        self.arguments = checked.map(|_| arguments);
    }

    /// Sets what `data` reads.
    pub fn set_data(&mut self, data: Value) {
        self.data = host_value(data, self.registry.limits());
    }

    /// Sets what `media` reads. False if that is what it was, and nothing needs to render.
    pub fn set_media(&mut self, media: Option<Media>) -> bool {
        if media == self.media {
            return false;
        }
        self.media_value = media.as_ref().map_or(Value::Missing, Media::to_value);
        self.media = media;
        true
    }

    fn forget_owners(&mut self) {
        self.owners = self
            .states
            .iter()
            .map(|(key, instance)| (instance.owner.id, key.clone()))
            .collect();
    }

    fn inputs(&self) -> Result<(Map<Value>, Value), LimitError> {
        Ok((self.arguments.clone()?, self.data.clone()?))
    }

    /// Renders: evaluates the template into a tree of building blocks.
    pub fn expand(&mut self) -> Expansion {
        let (arguments, data) = match self.inputs() {
            Ok(inputs) => inputs,
            Err(error) => {
                let stop = FireError {
                    kind: ErrorKind::from(&error),
                    message: format!("The host input: {}", error.message),
                };
                return stopped(stop, &[], 0, 0);
            }
        };
        let mut pass = Pass::new(self, data);
        pass.depth = 1;
        let root = pass.expand_root(arguments);
        let (seen, builders) = (
            std::mem::take(&mut pass.seen),
            std::mem::take(&mut pass.builders),
        );
        let expansion = pass.finish(root, &[]);
        if !matches!(&expansion.root, Tree::Error(e) if is_budget(e)) {
            // State belongs to a position: what left the tree starts over when it comes back.
            // Below a builder, only the host knows which items are left.
            let before = self.states.len();
            self.states.retain(|key, _| {
                seen.contains(key) || (1..=key.0.len()).any(|n| builders.contains(&key.0[..n]))
            });
            if self.states.len() != before {
                self.forget_owners();
            }
        }
        expansion
    }

    /// Makes the widget of `builder` for one item. `key` is an index or an id of the item.
    pub fn expand_builder(&mut self, builder: &PlacedBuilder, key: Part, item: Value) -> Expansion {
        let mut start = builder.path.clone();
        start.push(key);
        let (item, data) = match host_value(item, self.registry.limits())
            .and_then(|item| Ok((item, self.data.clone()?)))
        {
            Ok(inputs) => inputs,
            Err(error) => {
                let stop = FireError {
                    kind: ErrorKind::from(&error),
                    message: format!("The host input: {}", error.message),
                };
                return stopped(stop, &start, 0, 0);
            }
        };
        let mut pass = Pass::new(self, data);
        pass.depth = builder.depth;
        let path = Path::Start(&start);
        let root = pass.guard(path, |pass| pass.expand_item(&builder.closure, item, path));
        pass.finish(root, &start)
    }

    /// Fires a handler from the tree with the event's arguments, such as `{value: "text"}`.
    pub fn fire(&mut self, handler: &Value, arguments: Map<Value>) -> Fired {
        let limits = self.registry.limits();
        if let Err(error) = host_value(Value::map(arguments.clone()), limits) {
            return Fired {
                errors: vec![FireError {
                    kind: ErrorKind::from(&error),
                    message: error.message,
                }],
                ..Fired::default()
            };
        }
        let mut firing = Firing {
            pass: Pass::new(self, Value::Missing),
            fired: Fired::default(),
            changes: HashMap::new(),
        };
        if let Err(stop) = firing.run(handler, &arguments, &Map::new()) {
            return Fired {
                errors: vec![*stop],
                ..Fired::default()
            };
        }
        let Firing {
            mut fired, changes, ..
        } = firing;
        fired.state_changed = !changes.is_empty();
        for (owner, (value, nodes)) in changes {
            if let Some(instance) = self.instance_mut(owner) {
                instance.value = value;
                instance.nodes = Some(nodes);
            }
        }
        fired
    }

    fn instance(&self, owner: u64) -> Option<&Instance> {
        self.states.get(self.owners.get(&owner)?)
    }

    fn instance_mut(&mut self, owner: u64) -> Option<&mut Instance> {
        self.states.get_mut(self.owners.get(&owner)?)
    }

    /// The instance at `path`: the one that was there, or a new one with the initial state.
    fn enter(
        &mut self,
        path: Vec<Part>,
        widget: &WidgetName,
        declaration: &Arc<Declaration>,
        initial: &Map<NodeRef>,
    ) -> &Instance {
        let generation = self.registry.generation(&widget.library);
        let key = (path, widget.clone());
        let is_current = self.states.get(&key).is_some_and(|i| {
            i.generation == generation && Arc::ptr_eq(&i.declaration, declaration)
        });
        if !is_current {
            let owner = Arc::new(StateOwner {
                id: self.next_owner,
                path: key.0.clone(),
                widget: widget.clone(),
            });
            self.next_owner += 1;
            self.owners.insert(owner.id, key.clone());
            let instance = Instance {
                owner,
                declaration: declaration.clone(),
                generation,
                value: plain_map(initial),
                nodes: None,
            };
            if let Some(old) = self.states.insert(key.clone(), instance) {
                self.owners.remove(&old.owner.id);
            }
        }
        &self.states[&key]
    }

    fn references(&mut self, payload: &NodeRef) -> Arc<References> {
        let entry = self.references.entry(Arc::as_ptr(payload) as usize);
        let (_, found) =
            entry.or_insert_with(|| (payload.clone(), Arc::new(References::of(payload))));
        found.clone()
    }

    /// What `call`, at `node`, does in the body that `env` is of.
    fn classify(&mut self, call: &Call, node: &NodeRef, env: &Env) -> Arc<CallKind> {
        let address = Arc::as_ptr(node) as usize;
        if let Some(known) = self.calls.get(&address) {
            if known.library == env.library && known.declaration == env.declaration {
                return known.kind.clone();
            }
        }
        let declaration = env.declaration.as_deref();
        let kind = self
            .registry
            .classify(&call.name, &env.library, declaration);
        let known = KnownCall {
            _node: node.clone(),
            library: env.library.clone(),
            declaration: env.declaration.clone(),
            kind: Arc::new(kind),
        };
        let kind = known.kind.clone();
        self.calls.insert(address, known);
        kind
    }
}

fn is_budget(error: &ExpansionError) -> bool {
    matches!(
        error.kind,
        ErrorKind::StepsExceeded | ErrorKind::NodesExceeded
    ) && error.path.is_empty()
}

impl References {
    /// Everything `handler`'s payload refers to.
    fn of(handler: &NodeRef) -> Self {
        let mut found = References {
            reads_event: false,
            arguments: Vec::new(),
            units: 0,
        };
        let mut visited = HashSet::new();
        let mut pending: Vec<&NodeRef> = Vec::new();
        payload_nodes(handler, &mut pending);
        while let Some(node) = pending.pop() {
            if !visited.insert(Arc::as_ptr(node)) {
                continue;
            }
            // A setter names its target with a reference, but doesn't read it.
            let is_setter = matches!(node.kind, Kind::SetState { .. });
            if let Some(parts) = node.kind.parts().filter(|_| !is_setter) {
                found.units += 1 + parts.len();
                found.reads_event |= matches!(node.kind, Kind::Event(_));
                if let Kind::Args(parts) = &node.kind {
                    match parts.first() {
                        None => found.arguments.push(None),
                        Some(Part::Key(name)) => found.arguments.push(Some(name.clone())),
                        Some(Part::Index(_)) => {}
                    }
                }
            }
            node.kind.for_each_child(|c| pending.push(c));
        }
        found
    }
}

/// The nodes that make up what `handler` carries.
fn payload_nodes<'a>(handler: &'a Node, nodes: &mut Vec<&'a NodeRef>) {
    match &handler.kind {
        Kind::EventHandler { arguments, .. } => nodes.extend(arguments.values()),
        Kind::SetState { value, .. } => nodes.push(value),
        Kind::Call(call) => nodes.extend(call.arguments.get("arguments")),
        _ => {}
    }
}

fn stopped(stop: FireError, path: &[Part], steps: usize, nodes: usize) -> Expansion {
    let error = Arc::new(ExpansionError {
        kind: stop.kind,
        message: stop.message,
        path: path.to_vec(),
        template: None,
        position: None,
    });
    Expansion {
        root: Tree::Error(error.clone()),
        states: Vec::new(),
        errors: vec![error],
        steps,
        nodes,
    }
}

/// One run of the evaluator, with its budget.
struct Pass<'r> {
    runtime: &'r mut Runtime,
    data: Value,
    media: Value,
    /// The event's arguments, while a handler fires.
    event: Option<Value>,
    errors: Vec<Arc<ExpansionError>>,
    states: Vec<ExpandedState>,
    seen: HashSet<(Vec<Part>, WidgetName)>,
    builders: HashSet<Vec<Part>>,
    depth: usize,
    steps: usize,
    nodes: usize,
    /// How far `steps` and `nodes` may go: less inside a library with limits.
    max_steps: usize,
    max_nodes: usize,
    is_in_share: bool,
    /// Set while evaluating a single expression, whose budget is for functions only.
    is_expression: bool,
}

impl<'r> Pass<'r> {
    fn new(runtime: &'r mut Runtime, data: Value) -> Self {
        let media = runtime.media_value.clone();
        let limits = runtime.registry.limits();
        let (max_steps, max_nodes) = (limits.max_steps, limits.max_nodes);
        Pass {
            runtime,
            data,
            media,
            event: None,
            errors: Vec::new(),
            states: Vec::new(),
            seen: HashSet::new(),
            builders: HashSet::new(),
            depth: 0,
            steps: 0,
            nodes: 0,
            max_steps,
            max_nodes,
            is_in_share: false,
            is_expression: false,
        }
    }

    fn finish(self, root: Eval<Tree>, path: &[Part]) -> Expansion {
        match root {
            Ok(root) => Expansion {
                root,
                states: self.states,
                errors: self.errors,
                steps: self.steps,
                nodes: self.nodes,
            },
            Err(Raised::Stop(stop)) => stopped(*stop, path, self.steps, self.nodes),
            // `guard` has turned every failure into an error node.
            Err(Raised::Failure(f)) => {
                let stop = FireError {
                    kind: f.kind,
                    message: f.message,
                };
                stopped(stop, path, self.steps, self.nodes)
            }
        }
    }

    // The budget.

    /// Pays for the evaluator's own work.
    fn charge(&mut self, steps: usize) -> Eval<()> {
        if self.is_expression {
            return Ok(());
        }
        self.spend(steps)
    }

    fn spend(&mut self, steps: usize) -> Eval<()> {
        self.steps = self.steps.saturating_add(steps);
        let max = self.max_steps;
        if self.steps > max {
            return Err(Raised::Stop(Box::new(FireError {
                kind: ErrorKind::StepsExceeded,
                message: format!("This took more than {max} steps."),
            })));
        }
        Ok(())
    }

    fn count_node(&mut self) -> Eval<()> {
        self.nodes += 1;
        let max = self.max_nodes;
        if self.nodes > max {
            return Err(Raised::Stop(Box::new(FireError {
                kind: ErrorKind::NodesExceeded,
                message: format!("The expansion has more than {max} nodes."),
            })));
        }
        Ok(())
    }

    fn deeper<T>(&mut self, body: impl FnOnce(&mut Self) -> T) -> T {
        self.depth += 1;
        let result = body(self);
        self.depth -= 1;
        result
    }

    /// Takes one step, one level deeper.
    fn evaluating<T>(&mut self, body: impl FnOnce(&mut Self) -> Eval<T>) -> Eval<T> {
        self.deeper(|pass| {
            pass.charge(1)?;
            let max = pass.runtime.registry.limits().max_depth;
            if pass.depth > max {
                return fail(
                    ErrorKind::DepthExceeded,
                    format!("A node is nested deeper than {max}."),
                );
            }
            body(pass)
        })
    }

    // Widgets.

    fn expand_root(&mut self, arguments: Map<Value>) -> Eval<Tree> {
        let path = Path::Start(&[]);
        let (library, name) = (self.runtime.library.clone(), self.runtime.widget.clone());
        let CallKind::Widget(widget) = self.runtime.registry.classify(&name, &library, None) else {
            return self.guard(path, |_| {
                fail(
                    ErrorKind::NotAWidget,
                    format!("{name} is not a widget visible from {library}."),
                )
            });
        };
        let site = Env::outside(widget.name.library.clone());
        let arguments = arguments
            .iter()
            .map(|(k, v)| (k.clone(), Argument::ready(v.clone())));
        let call = WidgetCall {
            widget,
            arguments: Arguments::Lazy(Arc::new(arguments.collect())),
            site,
            node: None,
        };
        self.expand_widget(&call, path)
    }

    /// Runs `expand`; if it fails, an error takes the widget's place.
    fn guard(&mut self, path: Path, expand: impl FnOnce(&mut Self) -> Eval<Tree>) -> Eval<Tree> {
        match expand(self) {
            Err(Raised::Failure(failure)) => {
                self.count_node()?;
                let error = Arc::new(ExpansionError {
                    kind: failure.kind,
                    message: failure.message,
                    path: path.to_vec(),
                    template: failure.env.and_then(|e| e.template()),
                    position: failure.position,
                });
                self.errors.push(error.clone());
                Ok(Tree::Error(error))
            }
            result => result,
        }
    }

    fn expand_widget(&mut self, call: &WidgetCall, path: Path) -> Eval<Tree> {
        self.guard(path, |pass| match &call.widget.declaration {
            None => pass.expand_primitive(call, path),
            // The root, and a library's own components, share the budget they are in.
            Some(declaration) if call.site.library == call.widget.name.library => {
                pass.expand_template(call, declaration, path)
            }
            Some(declaration) => pass.in_share(&call.widget.name.library, |pass| {
                pass.expand_template(call, declaration, path)
            }),
        })
    }

    /// Runs `expand` for a component of `library`. If the library has limits, the component gets a
    /// tenth of the budget, so that one that does too much fails alone.
    fn in_share(
        &mut self,
        library: &LibraryName,
        expand: impl FnOnce(&mut Self) -> Eval<Tree>,
    ) -> Eval<Tree> {
        if self.is_in_share || self.runtime.registry.permissions(library).is_none() {
            return expand(self);
        }
        let (max_steps, max_nodes) = (self.max_steps, self.max_nodes);
        self.max_steps = max_steps.min(self.steps + max_steps / 10);
        self.max_nodes = max_nodes.min(self.nodes + max_nodes / 10);
        self.is_in_share = true;
        let result = expand(self);
        // What it was stopped at is what it used.
        self.steps = self.steps.min(self.max_steps);
        self.nodes = self.nodes.min(self.max_nodes);
        let is_all = self.steps == max_steps || self.nodes == max_nodes;
        self.max_steps = max_steps;
        self.max_nodes = max_nodes;
        self.is_in_share = false;
        match result {
            Err(Raised::Stop(stop)) if !is_all => fail(
                stop.kind,
                format!("{library} used more than its share. {}", stop.message),
            ),
            result => result,
        }
    }

    fn expand_primitive(&mut self, call: &WidgetCall, path: Path) -> Eval<Tree> {
        let arguments = match &call.arguments {
            Arguments::Nodes(node) => {
                let Kind::Call(Call { arguments, .. }) = &node.kind else {
                    unreachable!("a widget call's node is a call");
                };
                let values = arguments.try_map(|n| self.eval(n, &call.site));
                located(values, &call.site, call.node.as_deref())?
            }
            Arguments::Lazy(arguments) => arguments.try_map(|a| self.read_argument(a))?,
        };
        let arguments = self.deeper(|pass| pass.place_entries(&arguments, path))?;
        self.count_node()?;
        Ok(Tree::Widget(Arc::new(Widget {
            name: call.widget.name.clone(),
            arguments,
        })))
    }

    fn expand_template(
        &mut self,
        call: &WidgetCall,
        declaration: &Arc<Declaration>,
        path: Path,
    ) -> Eval<Tree> {
        let name = &call.widget.name;
        if call.site.is_expanding(declaration) {
            let recursive = fail(
                ErrorKind::RecursiveWidget,
                format!("{} is called inside its own expansion.", short_name(name)),
            );
            return located(recursive, &call.site, call.node.as_deref());
        }
        let mut owner = None;
        if let Some(initial) = &declaration.initial_state {
            let instance = self
                .runtime
                .enter(path.to_vec(), name, declaration, initial);
            let state = ExpandedState {
                owner: instance.owner.clone(),
                value: instance.value.clone(),
            };
            owner = Some(state.owner.clone());
            if self.seen.insert((state.owner.path.clone(), name.clone())) {
                self.states.push(state);
            }
        }
        let arguments = match &call.arguments {
            Arguments::Lazy(arguments) => arguments.clone(),
            Arguments::Nodes(_) => unreachable!("a template's arguments are lazy"),
        };
        let env = Arc::new(Env {
            library: name.library.clone(),
            declaration: Some(declaration.name.clone()),
            arguments,
            owner,
            chain: Some(Arc::new(Chain {
                declaration: declaration.clone(),
                outer: call.site.chain.clone(),
            })),
            loops: None,
            builders: None,
        });
        let root = self.eval(&declaration.root, &env)?;
        self.expand_result(&root, &env, &declaration.root, path, || {
            format!("The root of {} did not give a widget.", short_name(name))
        })
    }

    fn expand_item(&mut self, closure: &Value, item: Value, path: Path) -> Eval<Tree> {
        let Value::Special(special) = closure else {
            unreachable!("a placed builder holds a builder");
        };
        let Special::Builder(closure) = &**special else {
            unreachable!("a placed builder holds a builder");
        };
        let Kind::Builder { argument, widget } = &closure.node.kind else {
            unreachable!("a builder's node is a builder");
        };
        let env = Arc::new(Env {
            builders: Some(Arc::new(Bound {
                name: argument.clone(),
                value: item,
                outer: closure.env.builders.clone(),
            })),
            ..(*closure.env).clone()
        });
        let output = self.eval(widget, &env)?;
        self.expand_result(&output, &closure.env, widget, path, || {
            "The builder did not give a widget.".into()
        })
    }

    /// Expands the widget that a template's root or a builder gave.
    fn expand_result(
        &mut self,
        value: &Value,
        env: &Arc<Env>,
        node: &Node,
        path: Path,
        message: impl FnOnce() -> String,
    ) -> Eval<Tree> {
        if let Value::Special(special) = value {
            if let Special::Widget(call) = &**special {
                return self.deeper(|pass| pass.expand_widget(call, path));
            }
            if let Special::HostWidget(_) = &**special {
                return self.deeper(|pass| pass.place(value, path));
            }
        }
        located(fail(ErrorKind::NotAWidget, message()), env, Some(node))
    }

    /// Puts an evaluated argument into the tree, expanding the widgets in it.
    fn place(&mut self, value: &Value, path: Path) -> Eval<Tree> {
        if let Value::Special(special) = value {
            if let Special::Widget(call) = &**special {
                return self.expand_widget(call, path);
            }
        }
        self.count_node()?;
        match value {
            Value::List(items) => {
                let mut placed = Vec::with_capacity(items.len());
                self.deeper(|pass| {
                    for (i, item) in items.iter().enumerate() {
                        placed.push(pass.place(item, Path::Index(&path, i))?);
                    }
                    Ok(())
                })?;
                // Sharing the plain value lets the diff see at once that it hasn't changed.
                Ok(if placed.iter().all(|t| matches!(t, Tree::Value(_))) {
                    Tree::Value(value.clone())
                } else {
                    Tree::List(placed)
                })
            }
            Value::Map(map) => {
                let placed = self.deeper(|pass| pass.place_entries(map, path))?;
                Ok(if placed.values().all(|t| matches!(t, Tree::Value(_))) {
                    Tree::Value(value.clone())
                } else {
                    Tree::Map(placed)
                })
            }
            Value::Special(special) => match &**special {
                Special::HostWidget(id) => Ok(Tree::HostWidget(id.clone())),
                Special::Builder(_) => {
                    let path = path.to_vec();
                    self.builders.insert(path.clone());
                    Ok(Tree::Builder(Arc::new(PlacedBuilder {
                        closure: value.clone(),
                        path,
                        depth: self.depth,
                    })))
                }
                Special::Handler(handler) => {
                    self.count_handler(handler)?;
                    Ok(Tree::Handler(value.clone()))
                }
                Special::HostHandler(_) => Ok(Tree::Handler(value.clone())),
                Special::Widget(_) => unreachable!("expanded above"),
            },
            _ => Ok(Tree::Value(value.clone())),
        }
    }

    fn place_entries(&mut self, map: &Map<Value>, path: Path) -> Eval<Map<Tree>> {
        let mut placed = Map::with_capacity(map.len());
        for (key, value) in map.iter() {
            placed.insert(key.clone(), self.place(value, Path::Key(&path, key))?);
        }
        Ok(placed)
    }

    /// Counts what a handler carries, which the host may walk like the rest of the tree.
    fn count_handler(&mut self, handler: &Handler) -> Eval<()> {
        match handler {
            Handler::Event { arguments, .. } => self.count_payload(arguments),
            Handler::SetState { value, .. } => match value {
                Payload::Ready(value) => self.count_value(value),
                Payload::AtFire(_) => self.count_node(),
            },
            Handler::Call { handler, arguments } => {
                self.count_payload(arguments)?;
                self.count_fired(handler)
            }
            Handler::Sealed(handler) => self.count_fired(handler),
        }
    }

    fn count_payload(&mut self, payload: &Payload) -> Eval<()> {
        match payload {
            Payload::Ready(Value::Map(map)) => map.values().try_for_each(|v| self.count_value(v)),
            _ => self.count_node(),
        }
    }

    fn count_fired(&mut self, handler: &Value) -> Eval<()> {
        self.count_node()?;
        match handler {
            Value::Special(special) => match &**special {
                Special::Handler(handler) => self.count_handler(handler),
                _ => Ok(()),
            },
            Value::List(items) => items.iter().try_for_each(|h| self.count_fired(h)),
            _ => Ok(()),
        }
    }

    fn count_value(&mut self, value: &Value) -> Eval<()> {
        self.count_node()?;
        match value {
            Value::List(items) => items.iter().try_for_each(|v| self.count_value(v)),
            Value::Map(map) => map.values().try_for_each(|v| self.count_value(v)),
            _ => Ok(()),
        }
    }

    // Values.

    fn eval(&mut self, node: &NodeRef, env: &Arc<Env>) -> Eval<Value> {
        let result = self.evaluating(|pass| {
            let value = pass.eval_node(node, env)?;
            if pass.is_expression && node.kind.parts().is_some() {
                // `Runtime` checks its inputs as a whole; an expression only what it reads.
                if let Err(error) = check_value(&value, pass.runtime.registry.limits(), &mut |_| {})
                {
                    return fail(ErrorKind::from(&error), error.message);
                }
            }
            Ok(value)
        });
        located(result, env, Some(node))
    }

    fn eval_node(&mut self, node: &NodeRef, env: &Arc<Env>) -> Eval<Value> {
        if let Some(parts) = node.kind.parts().filter(|p| p.len() >= 16) {
            self.charge(parts.len() / 16)?;
        }
        Ok(match &node.kind {
            Kind::Missing => Value::Missing,
            Kind::Bool(b) => Value::Bool(*b),
            Kind::Int(i) => Value::Int(*i),
            Kind::Double(d) => Value::Double(*d),
            Kind::Str(s) => Value::Str(s.clone()),
            Kind::List(items) => {
                let mut result = Vec::with_capacity(items.len());
                for item in items {
                    self.add_element(&mut result, item, env)?;
                }
                Value::list(result)
            }
            Kind::Map(map) => Value::map(map.try_map(|n| self.eval(n, env))?),
            Kind::Args(parts) => self.read_arguments(parts, env)?,
            Kind::Data(parts) => self.read_data(parts, &env.library)?,
            Kind::Media(parts) => read_parts(&self.media, parts),
            Kind::State(parts) => {
                let owner = env.owner.as_ref();
                let instance = owner.and_then(|o| self.runtime.instance(o.id));
                instance.map_or(Value::Missing, |i| read_parts(&i.value, parts))
            }
            Kind::Event(parts) => match &self.event {
                Some(event) => read_parts(event, parts),
                None => {
                    return fail(
                        ErrorKind::InvalidValue,
                        format!(
                            "{} is read outside the payload of a handler.",
                            written("event", parts)
                        ),
                    )
                }
            },
            Kind::LoopVar { depth, parts } => match env.loop_item(*depth) {
                Some(item) => read_parts(item, parts),
                None => {
                    return fail(
                        ErrorKind::InvalidValue,
                        format!("loop{depth} has no enclosing loop."),
                    )
                }
            },
            Kind::BuilderArg { argument, parts } => match env.builder_argument(argument) {
                Some(value) => read_parts(value, parts),
                None => {
                    return fail(
                        ErrorKind::InvalidValue,
                        format!(
                            "{} is not the argument of an enclosing builder.",
                            truncated(argument)
                        ),
                    )
                }
            },
            Kind::Symbol { symbol, parts } => {
                self.runtime
                    .registry
                    .read_symbol(&env.library, symbol, parts)
            }
            Kind::Theme(parts) => {
                return fail(
                    ErrorKind::NotEvaluated,
                    format!(
                        "{} is not evaluated by this engine.",
                        written("theme", parts)
                    ),
                )
            }
            Kind::Loop { .. } => {
                return fail(
                    ErrorKind::InvalidValue,
                    "A loop cannot be evaluated outside a list.".into(),
                )
            }
            Kind::Call(call) => self.eval_call(call, node, env)?,
            Kind::Switch(switch) => self.eval_switch(switch, env)?,
            Kind::Builder { .. } => special(Special::Builder(Closure {
                node: node.clone(),
                env: env.clone(),
            })),
            Kind::EventHandler { name, .. } => {
                let permissions = self.runtime.registry.permissions(&env.library);
                if permissions.is_some_and(|p| !p.events.contains(name)) {
                    return fail(
                        ErrorKind::NotAllowed,
                        format!(
                            "{} may not send event \"{}\".",
                            env.library,
                            truncated(name)
                        ),
                    );
                }
                special(Special::Handler(Handler::Event {
                    name: name.clone(),
                    arguments: self.payload(node, env)?,
                }))
            }
            Kind::SetState { parts, .. } => {
                let Some(owner) = &env.owner else {
                    return fail(
                        ErrorKind::NoState,
                        format!(
                            "set {} is not in a template with initial state; state is only that \
                             of the template whose body reads it.",
                            written("state", parts)
                        ),
                    );
                };
                special(Special::Handler(Handler::SetState {
                    owner: owner.clone(),
                    parts: parts.clone(),
                    value: self.payload(node, env)?,
                }))
            }
        })
    }

    fn add_element(
        &mut self,
        result: &mut Vec<Value>,
        element: &NodeRef,
        env: &Arc<Env>,
    ) -> Eval<()> {
        let Kind::Loop { input, output } = &element.kind else {
            result.push(self.eval(element, env)?);
            return Ok(());
        };
        self.evaluating(|pass| {
            if let Value::List(items) = pass.eval(input, env)? {
                for item in items.iter() {
                    let env = Arc::new(Env {
                        loops: Some(Arc::new(Bound {
                            name: (),
                            value: item.clone(),
                            outer: env.loops.clone(),
                        })),
                        ..(**env).clone()
                    });
                    pass.add_element(result, output, &env)?;
                }
            }
            Ok(())
        })
    }

    fn eval_switch(&mut self, switch: &Switch, env: &Arc<Env>) -> Eval<Value> {
        let input = self.eval(&switch.input, env)?;
        self.check_plain(&input, false, &|| "The input of switch".into())?;
        let mut default = None;
        for (key, value) in &switch.cases {
            let Some(key) = key else {
                default = Some(value);
                continue;
            };
            let key = self.eval(key, env)?;
            self.check_plain(&key, false, &|| "A key of switch".into())?;
            self.charge(equality_units(&input, &key) / WorkMeter::UNITS_PER_STEP)?;
            if value_equals(&input, &key) {
                return self.eval(value, env);
            }
        }
        default.map_or(Ok(Value::Missing), |value| self.eval(value, env))
    }

    fn read_argument(&mut self, argument: &Argument) -> Eval<Value> {
        let outcome = match argument.outcome.get() {
            Some(outcome) => outcome.clone(),
            None => {
                let (node, env) = argument
                    .source
                    .as_ref()
                    .expect("a lazy argument has a source");
                let outcome = match self.eval(node, env) {
                    Ok(value) if argument.is_sealed && holds_special(&value) => Ok(sealed(&value)),
                    Ok(value) => Ok(value),
                    Err(Raised::Failure(failure)) => Err(failure),
                    Err(stop) => return Err(stop),
                };
                argument.outcome.get_or_init(|| outcome).clone()
            }
        };
        outcome.map_err(Raised::Failure)
    }

    fn read_arguments(&mut self, parts: &[Part], env: &Env) -> Eval<Value> {
        match parts.split_first() {
            None => {
                self.charge(env.arguments.len() / 16)?;
                let all = env.arguments.try_map(|a| self.read_argument(a))?;
                Ok(Value::map(all))
            }
            Some((Part::Key(name), rest)) => match env.arguments.get(name) {
                Some(argument) => Ok(read_parts(&self.read_argument(argument)?, rest)),
                None => Ok(Value::Missing),
            },
            Some((Part::Index(_), _)) => Ok(Value::Missing),
        }
    }

    /// Fails if `value` holds a widget, a builder or (unless `handlers`) a handler. Takes a step
    /// per node, because the caller is about to walk the value.
    fn check_plain(
        &mut self,
        value: &Value,
        handlers: bool,
        place: &dyn Fn() -> String,
    ) -> Eval<()> {
        self.charge(1)?;
        match value {
            Value::List(items) => items
                .iter()
                .try_for_each(|v| self.check_plain(v, handlers, place)),
            Value::Map(map) => map
                .values()
                .try_for_each(|v| self.check_plain(v, handlers, place)),
            Value::Special(special) => {
                let found = match &**special {
                    Special::Handler(_) | Special::HostHandler(_) if handlers => return Ok(()),
                    Special::Handler(_) | Special::HostHandler(_) => "a handler".into(),
                    Special::Widget(call) => {
                        format!("the widget {}", short_name(&call.widget.name))
                    }
                    Special::HostWidget(_) => "a host widget".into(),
                    Special::Builder(_) => "a widget builder".into(),
                };
                let wanted = if handlers { " or a handler" } else { "" };
                fail(
                    ErrorKind::InvalidValue,
                    format!("{} is {found}, but must be a value{wanted}.", place()),
                )
            }
            _ => Ok(()),
        }
    }

    // Calls.

    fn eval_call(&mut self, call: &Call, node: &NodeRef, env: &Arc<Env>) -> Eval<Value> {
        match &*self.runtime.classify(call, node, env) {
            CallKind::Absent => {
                check_arguments(call, &[])?;
                Ok(Value::Missing)
            }
            CallKind::HandlerCall => {
                check_arguments(call, &["handler", "arguments"])?;
                let handler = match call.arguments.get("handler") {
                    Some(node) => self.eval(node, env)?,
                    None => Value::Missing,
                };
                self.check_plain(&handler, true, &|| "The handler of call".into())?;
                Ok(special(Special::Handler(Handler::Call {
                    handler,
                    arguments: self.payload(node, env)?,
                })))
            }
            CallKind::Widget(widget) => {
                let arguments = if widget.declaration.is_none() {
                    Arguments::Nodes(node.clone())
                } else {
                    self.charge(call.arguments.len() / 16)?;
                    let library = &widget.name.library;
                    let is_sealed = *library != env.library
                        && self.runtime.registry.permissions(library).is_some();
                    let lazy = call.arguments.iter().map(|(name, node)| {
                        let argument = Argument::lazy(node.clone(), env.clone(), is_sealed);
                        (name.clone(), argument)
                    });
                    Arguments::Lazy(Arc::new(lazy.collect()))
                };
                Ok(special(Special::Widget(WidgetCall {
                    widget: widget.clone(),
                    arguments,
                    site: env.clone(),
                    node: Some(node.clone()),
                })))
            }
            CallKind::Function(function) => self.eval_function(call, function, env),
            CallKind::Unknown => fail(
                ErrorKind::UnknownFunction,
                unknown_call(&self.runtime.registry, &call.name, env),
            ),
        }
    }

    fn eval_function(&mut self, call: &Call, found: &Callable, env: &Arc<Env>) -> Eval<Value> {
        let parameters = &found.function.parameters;
        if let Some(unknown) = call
            .arguments
            .keys()
            .find(|k| !found.function.has_parameter(k))
        {
            let names: Vec<&str> = parameters.iter().map(|(n, _)| &**n).collect();
            return unknown_argument(&call.name, unknown, &names);
        }
        let mut given = Map::with_capacity(parameters.len());
        for (name, node) in call.arguments.iter() {
            let value = self.eval(node, env)?;
            self.check_plain(&value, false, &|| {
                format!(
                    "The argument {} of {}",
                    truncated(name),
                    truncated(&call.name)
                )
            })?;
            given.insert(name.clone(), value);
        }
        let mut arguments = Map::with_capacity(parameters.len());
        for (name, accepts) in parameters.iter() {
            let value = given.get(name).cloned().unwrap_or(Value::Missing);
            if !value.is_missing() && !accepts.accepts(&value) {
                return Ok(Value::Missing);
            }
            arguments.insert(name.clone(), value);
        }
        if found.introspection {
            let registry = &self.runtime.registry;
            return Ok(registry.introspect(&env.library, &found.key, &arguments));
        }

        let limits = self.runtime.registry.limits().clone();
        let steps = Cell::new(self.steps);
        let max_steps = self.max_steps;
        let mut charge = |more: usize| {
            steps.set(steps.get().saturating_add(more));
            if steps.get() > max_steps {
                return Err(FunctionError::OutOfSteps);
            }
            Ok(())
        };
        let result = (found.function.body)(
            &arguments,
            &mut Context {
                limits: &limits,
                charge: &mut charge,
            },
        );
        self.steps = steps.get();
        self.spend(0)?;
        let result = match result {
            Ok(value) => value,
            Err(FunctionError::InvalidArgument(m)) => return fail(ErrorKind::InvalidArgument, m),
            Err(FunctionError::StringTooLong(m)) => return fail(ErrorKind::StringTooLong, m),
            Err(FunctionError::DepthExceeded(m)) => return fail(ErrorKind::DepthExceeded, m),
            Err(FunctionError::Failed(m)) => {
                return fail(
                    ErrorKind::FunctionFailed,
                    format!("Function {} failed: {m}", found.key),
                )
            }
            Err(FunctionError::OutOfSteps) => {
                return self.spend(max_steps).map(|()| Value::Missing)
            }
        };
        let mut more = 0;
        let checked = check_value(&result, &limits, &mut |n| more += n);
        self.spend(more)?;
        match checked {
            Ok(()) if holds_special(&result) => fail(
                ErrorKind::FunctionFailed,
                format!("Function {} gave something that is not a value.", found.key),
            ),
            Ok(()) => Ok(result),
            Err(error) => fail(ErrorKind::from(&error), error.message),
        }
    }

    // Handlers.

    /// Evaluates what the handler at `node` carries, or defers it if it reads `event`.
    fn payload(&mut self, node: &NodeRef, env: &Arc<Env>) -> Eval<Payload> {
        let found = self.runtime.references(node);
        if !found.reads_event {
            return Ok(Payload::Ready(self.eval_payload(node, env)?));
        }
        self.charge(found.units / 16)?;
        // The arguments must be those of this render, so evaluate the ones it will read.
        for name in &found.arguments {
            let read = match name {
                None => {
                    self.charge(env.arguments.len() / 16)?;
                    let mut all = env.arguments.values();
                    all.try_for_each(|a| self.try_argument(a))
                }
                Some(name) => match env.arguments.get(name) {
                    Some(argument) => self.try_argument(argument),
                    None => Ok(()),
                },
            };
            read?;
        }
        Ok(Payload::AtFire(Box::new(Deferred {
            node: node.clone(),
            env: env.clone(),
            depth: self.depth,
            data: self.data.clone(),
            media: self.media.clone(),
        })))
    }

    /// Reads `data` for a template of `library`.
    fn read_data(&self, parts: &[Part], library: &LibraryName) -> Eval<Value> {
        let Some(permissions) = self.runtime.registry.permissions(library) else {
            return Ok(read_parts(&self.data, parts));
        };
        match (parts.first(), &self.data) {
            (Some(Part::Key(key)), _) if permissions.data.contains(key) => {
                Ok(read_parts(&self.data, parts))
            }
            (Some(_), _) => fail(
                ErrorKind::NotAllowed,
                format!("{library} may not read {}.", written("data", parts)),
            ),
            // All of `data`: only what the library may read is in it.
            (None, Value::Map(data)) => {
                let mut allowed = Map::new();
                for (key, value) in data.iter().filter(|(k, _)| permissions.data.contains(*k)) {
                    allowed.insert(key.clone(), value.clone());
                }
                Ok(Value::map(allowed))
            }
            (None, _) => Ok(Value::Missing),
        }
    }

    /// Evaluates an argument. If it fails, that matters only once the handler reads it.
    fn try_argument(&mut self, argument: &Argument) -> Eval<()> {
        match self.read_argument(argument) {
            Err(Raised::Failure(_)) | Ok(_) => Ok(()),
            Err(stop) => Err(stop),
        }
    }

    fn eval_payload(&mut self, handler: &NodeRef, env: &Arc<Env>) -> Eval<Value> {
        match &handler.kind {
            Kind::EventHandler { name, arguments } => {
                let value = Value::map(arguments.try_map(|n| self.eval(n, env))?);
                self.check_plain(&value, false, &|| {
                    format!("An argument of event \"{}\"", truncated(name))
                })?;
                Ok(value)
            }
            Kind::SetState { parts, value } => {
                let value = self.eval(value, env)?;
                self.check_plain(&value, false, &|| {
                    format!("The value of set {}", written("state", parts))
                })?;
                Ok(value)
            }
            Kind::Call(call) => {
                let value = match call.arguments.get("arguments") {
                    Some(node) => self.eval(node, env)?,
                    None => Value::map(Map::new()),
                };
                self.check_plain(&value, false, &|| "An argument of call".into())?;
                if !matches!(value, Value::Map(_)) {
                    return fail(
                        ErrorKind::InvalidValue,
                        "The arguments of call are not a map.".into(),
                    );
                }
                Ok(value)
            }
            _ => unreachable!("only handlers have payloads"),
        }
    }
}

fn special(special: Special) -> Value {
    Value::Special(Arc::new(special))
}

fn short_name(name: &WidgetName) -> String {
    format!(
        "{}::{}",
        truncated(&name.library.0),
        truncated(&name.widget)
    )
}

fn check_arguments(call: &Call, parameters: &[&str]) -> Eval<()> {
    match call.arguments.keys().find(|k| !parameters.contains(&&***k)) {
        Some(unknown) => unknown_argument(&call.name, unknown, parameters),
        None => Ok(()),
    }
}

fn unknown_argument<T>(function: &str, argument: &str, parameters: &[&str]) -> Eval<T> {
    let takes = if parameters.is_empty() {
        "It takes none.".to_owned()
    } else {
        format!("It takes {}.", parameters.join(", "))
    };
    fail(
        ErrorKind::InvalidArgument,
        format!(
            "{} has no argument named {}. {takes}",
            truncated(function),
            truncated(argument)
        ),
    )
}

/// Says why `name` can't be called, and what to write instead where that is known.
fn unknown_call(registry: &Registry, name: &str, env: &Env) -> String {
    let library = &env.library;
    let short = truncated(name);
    let is_itself = env.declaration.as_deref().is_some_and(|declaration| {
        name == declaration || name == format!("{library}::{declaration}")
    });
    if is_itself {
        return format!(
            "{short} calls itself, but a declaration cannot: its own name never resolves to it, \
             so templates are not recursive."
        );
    }
    let hint = match registry.resolve(library, name, env.declaration.as_deref()) {
        Err(UnresolvedReason::NotQualified) => {
            " An imported library has it: write its name first, as in library::Name."
        }
        Err(UnresolvedReason::NotExported) => {
            " It is private to its library: declare it as \"export widget\"."
        }
        Err(UnresolvedReason::NotImported) => " Import its library first.",
        _ => "",
    };
    let refused = registry.refused_imports(library);
    if !refused.is_empty() {
        let refused = truncated(&refused.join(", "));
        return format!(
            "{short} is neither a widget nor a function callable from {library}. The app doesn't \
             let {library} import {refused}: it can trust or limit the library."
        );
    }
    format!("{short} is neither a widget nor a function callable from {library}.{hint}")
}

/// One event on its way through a handler. State changes apply together at the end, so handlers
/// in a list don't see each other's.
struct Firing<'r> {
    pass: Pass<'r>,
    fired: Fired,
    /// The new state of each owner, and its size.
    changes: HashMap<u64, (Value, usize)>,
}

type Fire<T> = Result<T, Box<FireError>>;

/// A setter's failure, or the end of the whole firing.
enum SetError {
    Refused(FireError),
    Stop(Box<FireError>),
}

impl From<Box<FireError>> for SetError {
    fn from(stop: Box<FireError>) -> Self {
        SetError::Stop(stop)
    }
}

impl Firing<'_> {
    fn step(&mut self, count: usize) -> Fire<()> {
        self.pass.charge(count).map_err(|raised| match raised {
            Raised::Stop(stop) => stop,
            Raised::Failure(f) => Box::new(FireError {
                kind: f.kind,
                message: f.message,
            }),
        })
    }

    /// Fires `handler`. `added` is what a library with limits gave a sealed handler: `arguments`,
    /// and what the handler has of its own, go before it.
    fn run(&mut self, handler: &Value, arguments: &Map<Value>, added: &Map<Value>) -> Fire<()> {
        self.step(1)?;
        let special = match handler {
            Value::List(items) => {
                return items.iter().try_for_each(|h| self.run(h, arguments, added));
            }
            Value::Special(special) => special,
            _ => return Ok(()),
        };
        let all = if added.is_empty() {
            Cow::Borrowed(arguments)
        } else {
            self.step(size_of_map(added))?;
            Cow::Owned(merged(added, arguments))
        };
        match &**special {
            Special::HostHandler(id) => {
                self.step(size_of_map(arguments))?;
                self.fired.events.push(HostEvent::Handler {
                    id: id.clone(),
                    arguments: all.into_owned(),
                });
            }
            Special::Handler(Handler::Event {
                name,
                arguments: own,
            }) => {
                if let Some(own) = self.payload_map(own, &all)? {
                    let units = utf16_len(name) >> 4;
                    self.step(units + size_of_map(&own) + size_of_map(arguments))?;
                    let mut sent = merged(&own, arguments);
                    if !added.is_empty() {
                        sent = merged(added, &sent);
                    }
                    self.fired.events.push(HostEvent::Template {
                        name: name.clone(),
                        arguments: sent,
                    });
                }
            }
            Special::Handler(Handler::SetState {
                owner,
                parts,
                value,
            }) => match self.set(owner, parts, value, &all) {
                Ok(()) => {}
                Err(SetError::Refused(error)) => self.fired.errors.push(error),
                Err(SetError::Stop(stop)) => return Err(stop),
            },
            Special::Handler(Handler::Call {
                handler,
                arguments: own,
            }) => {
                if let Some(own) = self.payload_map(own, &all)? {
                    self.step(size_of_map(arguments) + size_of_map(&own))?;
                    self.run(handler, &merged(arguments, &own), added)?;
                }
            }
            Special::Handler(Handler::Sealed(handler)) => {
                self.run(handler, &Map::new(), &all)?;
            }
            _ => {}
        }
        Ok(())
    }

    fn payload_map(
        &mut self,
        payload: &Payload,
        event: &Map<Value>,
    ) -> Fire<Option<Arc<Map<Value>>>> {
        match self.payload(payload, event)? {
            Ok(Value::Map(map)) => Ok(Some(map)),
            Ok(_) => Ok(None),
            Err(error) => {
                self.fired.errors.push(error);
                Ok(None)
            }
        }
    }

    fn payload(&mut self, payload: &Payload, event: &Map<Value>) -> Fire<Result<Value, FireError>> {
        let deferred = match payload {
            Payload::Ready(value) => return Ok(Ok(value.clone())),
            Payload::AtFire(deferred) => deferred,
        };
        let pass = &mut self.pass;
        pass.event = Some(Value::map(event.clone()));
        pass.data = deferred.data.clone();
        pass.media = deferred.media.clone();
        pass.depth = deferred.depth;
        match pass.eval_payload(&deferred.node, &deferred.env) {
            Ok(value) => Ok(Ok(value)),
            Err(Raised::Failure(failure)) => Ok(Err(FireError {
                kind: failure.kind,
                message: failure.message,
            })),
            Err(Raised::Stop(stop)) => Err(stop),
        }
    }

    fn set(
        &mut self,
        owner: &StateOwner,
        parts: &[Part],
        value: &Payload,
        event: &Map<Value>,
    ) -> Result<(), SetError> {
        let refuse = |kind, message| Err(SetError::Refused(FireError { kind, message }));
        if self.pass.runtime.instance(owner.id).is_none() {
            return refuse(
                ErrorKind::UnknownState,
                "The template instance is no longer expanded.".into(),
            );
        }
        let value = self.payload(value, event)?.map_err(SetError::Refused)?;
        if value.is_missing() {
            return refuse(
                ErrorKind::AbsentValue,
                format!(
                    "{} was not set to an absent value.",
                    written("state", parts)
                ),
            );
        }
        let (old, old_nodes) = match self.changes.get(&owner.id) {
            Some((value, nodes)) => (value.clone(), Some(*nodes)),
            None => {
                let instance = self.pass.runtime.instance(owner.id);
                let instance = instance.expect("checked above");
                (instance.value.clone(), instance.nodes)
            }
        };
        let mut sizes = (0, 0, 0);
        let replaced = if parts.is_empty() {
            None
        } else {
            self.replace(&old, parts, &value, &mut sizes)?
        };
        let Some(state) = replaced else {
            return refuse(
                ErrorKind::UnknownState,
                format!("{} does not name existing state.", written("state", parts)),
            );
        };
        let (removed, added, depth) = sizes;
        let old_nodes = match old_nodes {
            Some(nodes) => nodes,
            None => count_nodes(&old),
        };
        let limits = self.pass.runtime.registry.limits();
        let nodes = old_nodes - removed + added;
        if nodes > limits.max_nodes {
            let message = format!("The state would have more than {} nodes.", limits.max_nodes);
            return refuse(ErrorKind::NodesExceeded, message);
        }
        if parts.len() + depth > limits.max_depth {
            let message = format!(
                "The state would be nested deeper than {}.",
                limits.max_depth
            );
            return refuse(ErrorKind::DepthExceeded, message);
        }
        self.changes.insert(owner.id, (state, nodes));
        Ok(())
    }

    /// A copy of `current` with `value` at `parts`, or `None` if nothing is there to replace.
    /// `sizes` becomes the nodes removed, the nodes added and the depth of `value`.
    fn replace(
        &mut self,
        current: &Value,
        parts: &[Part],
        value: &Value,
        sizes: &mut (usize, usize, usize),
    ) -> Fire<Option<Value>> {
        let Some((part, rest)) = parts.split_first() else {
            let (removed, _) = self.measure(current)?;
            let (added, depth) = self.measure(value)?;
            *sizes = (removed, added, depth);
            return Ok(Some(value.clone()));
        };
        match (current, part) {
            (Value::Map(map), Part::Key(key)) => {
                let Some(old) = map.get(key) else {
                    return Ok(None);
                };
                let Some(new) = self.replace(old, rest, value, sizes)? else {
                    return Ok(None);
                };
                self.step(map.len())?;
                let mut map = (**map).clone();
                map.insert(key.clone(), new);
                Ok(Some(Value::map(map)))
            }
            (Value::List(list), Part::Index(i)) => {
                let index = usize::try_from(*i).ok().filter(|i| *i < list.len());
                let Some(index) = index else {
                    return Ok(None);
                };
                let Some(new) = self.replace(&list[index], rest, value, sizes)? else {
                    return Ok(None);
                };
                self.step(list.len())?;
                let mut list = (**list).clone();
                list[index] = new;
                Ok(Some(Value::list(list)))
            }
            _ => Ok(None),
        }
    }

    /// The nodes and the depth of `value`, at a step per node.
    fn measure(&mut self, value: &Value) -> Fire<(usize, usize)> {
        self.step(1)?;
        let (mut nodes, mut deepest) = (1, 0);
        let mut add = |(n, d): (usize, usize)| {
            nodes += n;
            deepest = deepest.max(d);
        };
        match value {
            Value::List(items) => {
                for item in items.iter() {
                    add(self.measure(item)?);
                }
            }
            Value::Map(map) => {
                for item in map.values() {
                    add(self.measure(item)?);
                }
            }
            _ => {}
        }
        Ok((nodes, deepest + 1))
    }
}

/// `value` with its handlers sealed.
fn sealed(value: &Value) -> Value {
    match value {
        Value::List(items) => Value::list(items.iter().map(sealed).collect()),
        Value::Map(map) => Value::map(map.iter().map(|(k, v)| (k.clone(), sealed(v))).collect()),
        Value::Special(found) => match &**found {
            Special::Handler(Handler::Sealed(_)) => value.clone(),
            Special::Handler(_) | Special::HostHandler(_) => {
                Value::Special(Arc::new(Special::Handler(Handler::Sealed(value.clone()))))
            }
            _ => value.clone(),
        },
        _ => value.clone(),
    }
}

/// Whether `value` is or holds something that only the runtime makes.
fn holds_special(value: &Value) -> bool {
    match value {
        Value::List(items) => items.iter().any(holds_special),
        Value::Map(map) => map.values().any(holds_special),
        Value::Special(_) => true,
        _ => false,
    }
}

fn count_nodes(value: &Value) -> usize {
    1 + match value {
        Value::List(items) => items.iter().map(count_nodes).sum(),
        Value::Map(map) => map.values().map(count_nodes).sum(),
        _ => 0,
    }
}

/// `base`, with the entries of `over` added or replaced.
fn merged(base: &Map<Value>, over: &Map<Value>) -> Map<Value> {
    let mut all = base.clone();
    for (key, value) in over.iter() {
        all.insert(key.clone(), value.clone());
    }
    all
}

/// The steps that passing on `map` takes: one per value, and one per 16 characters.
fn size_of_map(map: &Map<Value>) -> usize {
    map.iter()
        .map(|(key, value)| (utf16_len(key) >> 4) + size_of(value))
        .sum()
}

fn size_of(value: &Value) -> usize {
    1 + match value {
        Value::Str(text) => utf16_len(text) >> 4,
        Value::List(items) => items.iter().map(size_of).sum(),
        Value::Map(map) => size_of_map(map),
        _ => 0,
    }
}
