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

//! Turns renders into patches: the few changes an adapter must make to the native UI.

use std::sync::Arc;

use foldhash::{HashMap, HashMapExt};

use crate::json;
use crate::map::{Map, Str};
use crate::model::Part;
use crate::runtime::{
    is_runnable, Expansion, ExpansionError, FireError, HostEvent, PlacedBuilder, Runtime, Tree,
};
use crate::value::{value_equals, Value};

/// The type of the node drawn where a template failed. Its props are `kind` and `message`.
pub const ERROR_TYPE: &str = "craft::Error";
/// The type of the node that stands for a widget of the host's. Its prop is its `id`.
pub const HOST_TYPE: &str = "craft::Host";

/// Identifies a native view for as long as it is on screen.
pub type NodeId = u32;

/// One instruction to an adapter. A node is created before anything refers to it.
#[derive(Clone, Debug)]
pub enum Change {
    Create {
        id: NodeId,
        /// The building block, such as `core::Text`.
        kind: Str,
        props: Map<Prop>,
    },
    Update {
        id: NodeId,
        set: Map<Prop>,
        unset: Vec<Str>,
    },
    /// Shows this node at the top of the surface.
    Root(NodeId),
    /// Shows this node for an item of a builder, such as a row of a lazy list.
    Item {
        builder: NodeId,
        key: Part,
        id: NodeId,
    },
}

/// The value of a property.
#[derive(Clone, Debug)]
pub enum Prop {
    Value(Value),
    Node(NodeId),
    /// Pass this id to `Surface::fire` when the event happens.
    Handler(u32),
    /// Pass this id to `Surface::build` for each item in view.
    Builder(u32),
    List(Vec<Prop>),
    Map(Map<Prop>),
}

/// What changed since the last patch, and what failed.
#[derive(Clone, Debug, Default)]
pub struct Patch {
    /// To apply in order.
    pub changes: Vec<Change>,
    /// Nodes and builders that are gone once the changes are applied.
    pub removed: Vec<NodeId>,
    pub errors: Vec<Arc<ExpansionError>>,
}

/// What firing a handler did.
#[derive(Clone, Debug, Default)]
pub struct Reaction {
    pub events: Vec<HostEvent>,
    pub errors: Vec<FireError>,
    /// The new UI, if the handler changed local state.
    pub patch: Patch,
}

/// A property as it is on screen.
#[derive(Debug)]
enum Slot {
    Value(Value),
    Node(Shown),
    Handler(u32),
    Builder(u32),
    List(Vec<Slot>),
    Map(Map<Slot>),
}

/// A node on screen.
#[derive(Debug)]
struct Shown {
    id: NodeId,
    kind: Str,
    props: Map<Slot>,
}

struct ShownBuilder {
    placed: Arc<PlacedBuilder>,
    items: Vec<ShownItem>,
}

struct ShownItem {
    key: Part,
    /// The item as the adapter has it: see `Surface::restore`.
    argument: Value,
    slot: Slot,
}

/// A template on screen.
pub struct Surface {
    runtime: Runtime,
    root: Option<Slot>,
    next_id: u32,
    handlers: HashMap<u32, Value>,
    builders: HashMap<u32, ShownBuilder>,
    /// Names of building blocks, so that each is one shared string.
    kinds: HashMap<crate::model::WidgetName, Str>,
}

impl Surface {
    pub fn new(runtime: Runtime) -> Self {
        Surface {
            runtime,
            root: None,
            next_id: 1,
            handlers: HashMap::new(),
            builders: HashMap::new(),
            kinds: HashMap::new(),
        }
    }

    /// The runtime, for setting inputs. Call `render` after a change.
    pub fn runtime(&mut self) -> &mut Runtime {
        &mut self.runtime
    }

    /// Renders, and returns what changed on screen.
    pub fn render(&mut self) -> Patch {
        let mut patch = Patch::default();
        let expansion = self.runtime.expand();
        let old = self.root.take();
        let (slot, id) = self.show(old, expansion, &mut patch);
        if let Some(id) = id {
            patch.changes.push(Change::Root(id));
        }
        self.root = Some(slot);
        self.refresh_items(&mut patch);
        patch
    }

    /// Renders the items that adapters have asked for, which may have changed too.
    fn refresh_items(&mut self, patch: &mut Patch) {
        let mut pending: Vec<u32> = self.builders.keys().copied().collect();
        pending.sort_unstable();
        while let Some(id) = pending.pop() {
            // Showing an item can remove a builder inside its old content.
            let Some(builder) = self.builders.get_mut(&id) else {
                continue;
            };
            let placed = builder.placed.clone();
            for item in std::mem::take(&mut builder.items) {
                let shown =
                    self.show_item(id, &placed, item.key, item.argument, Some(item.slot), patch);
                if let Some(builder) = self.builders.get_mut(&id) {
                    builder.items.push(shown);
                }
            }
        }
    }

    /// Makes the widget of a builder for one item, or updates it for a new `argument`: the item as
    /// it was in a patch, whose references to handlers stand for the handlers.
    pub fn build(&mut self, builder: u32, key: Part, argument: Value) -> Patch {
        let mut patch = Patch::default();
        let Some(shown) = self.builders.get_mut(&builder) else {
            return patch;
        };
        let placed = shown.placed.clone();
        let old = shown.items.iter().position(|i| i.key == key);
        let old = old.map(|i| shown.items.swap_remove(i).slot);
        let item = self.show_item(builder, &placed, key, argument, old, &mut patch);
        if let Some(shown) = self.builders.get_mut(&builder) {
            shown.items.push(item);
        }
        patch
    }

    /// Lets go of an item that has scrolled out of view. Its local state is kept.
    pub fn release(&mut self, builder: u32, key: &Part) -> Patch {
        let mut patch = Patch::default();
        if let Some(shown) = self.builders.get_mut(&builder) {
            if let Some(i) = shown.items.iter().position(|i| i.key == *key) {
                let item = shown.items.swap_remove(i);
                self.remove(item.slot, &mut patch);
            }
        }
        patch
    }

    fn show_item(
        &mut self,
        builder: u32,
        placed: &PlacedBuilder,
        key: Part,
        argument: Value,
        old: Option<Slot>,
        patch: &mut Patch,
    ) -> ShownItem {
        let restored = self.restore(&argument);
        let expansion = self.runtime.expand_builder(placed, key.clone(), restored);
        let (slot, id) = self.show(old, expansion, patch);
        if let Some(id) = id {
            patch.changes.push(Change::Item {
                builder,
                key: key.clone(),
                id,
            });
        }
        ShownItem {
            key,
            argument,
            slot,
        }
    }

    /// Undoes what writing a value to a patch did: puts handlers in the place of references to
    /// them, and takes the `$` off escaped keys. An item can't bring widgets or builders along.
    fn restore(&self, value: &Value) -> Value {
        match value {
            Value::List(items) => Value::list(items.iter().map(|v| self.restore(v)).collect()),
            Value::Map(map) => {
                if let Some(Value::Int(id)) = map.get("$handler") {
                    let handler = u32::try_from(*id)
                        .ok()
                        .and_then(|id| self.handlers.get(&id));
                    return handler.cloned().unwrap_or(Value::Missing);
                }
                if map.contains_key("$node") || map.contains_key("$builder") {
                    return Value::Missing;
                }
                let entries = map.iter().map(|(key, value)| {
                    let key = match key.strip_prefix("$$") {
                        Some(rest) => format!("${rest}").into(),
                        None => key.clone(),
                    };
                    (key, self.restore(value))
                });
                Value::map(entries.collect())
            }
            _ => value.clone(),
        }
    }

    /// Runs the handler with this id. An id that is gone does nothing.
    pub fn fire(&mut self, handler: u32, arguments: Map<Value>) -> Reaction {
        let Some(handler) = self.handlers.get(&handler).cloned() else {
            return Reaction::default();
        };
        let fired = self.runtime.fire(&handler, arguments);
        Reaction {
            events: fired.events,
            errors: fired.errors,
            patch: if fired.state_changed {
                self.render()
            } else {
                Patch::default()
            },
        }
    }

    /// Shows an expansion where `old` was; also returns its node's id if that is a new one.
    fn show(
        &mut self,
        old: Option<Slot>,
        expansion: Expansion,
        patch: &mut Patch,
    ) -> (Slot, Option<NodeId>) {
        patch.errors.extend(expansion.errors);
        let (slot, changed) = self.reconcile(old, &expansion.root, patch);
        let id = match &slot {
            Slot::Node(node) if changed => Some(node.id),
            _ => None,
        };
        (slot, id)
    }

    fn new_id(&mut self) -> u32 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    /// Makes `old` show `new`. Returns the new slot, and whether the property that holds it
    /// changed: a node that only changed inside is still the same property.
    fn reconcile(&mut self, old: Option<Slot>, new: &Tree, patch: &mut Patch) -> (Slot, bool) {
        if let Some(handler) = as_handler(new) {
            if !is_runnable(&handler) {
                return self.reconcile_value(old, &Value::Missing, patch);
            }
            let (id, changed) = match old {
                Some(Slot::Handler(id)) => (id, false),
                old => {
                    self.discard(old, patch);
                    (self.new_id(), true)
                }
            };
            self.handlers.insert(id, handler);
            return (Slot::Handler(id), changed);
        }
        match new {
            Tree::Value(value) => self.reconcile_value(old, value, patch),
            Tree::Handler(_) => unreachable!("handled above"),
            Tree::Widget(widget) => {
                let kind = match self.kinds.get(&widget.name) {
                    Some(kind) => kind.clone(),
                    None => {
                        let kind = Str::from(widget.name.to_string());
                        self.kinds.insert(widget.name.clone(), kind.clone());
                        kind
                    }
                };
                self.reconcile_node(old, kind, &widget.arguments, patch)
            }
            Tree::HostWidget(id) => {
                let id = Tree::Value(Value::Str(id.clone()));
                let props = [("id".into(), id)].into_iter().collect();
                self.reconcile_node(old, HOST_TYPE.into(), &props, patch)
            }
            Tree::Error(error) => {
                let text = |text: &str| Tree::Value(Value::str(text));
                let props = [
                    ("kind".into(), text(error.kind.name())),
                    ("message".into(), text(&error.to_string())),
                ];
                self.reconcile_node(old, ERROR_TYPE.into(), &props.into_iter().collect(), patch)
            }
            Tree::Builder(placed) => {
                let (id, changed) = match old {
                    Some(Slot::Builder(id)) => (id, false),
                    old => {
                        self.discard(old, patch);
                        (self.new_id(), true)
                    }
                };
                match self.builders.get_mut(&id) {
                    Some(shown) => shown.placed = placed.clone(),
                    None => {
                        let shown = ShownBuilder {
                            placed: placed.clone(),
                            items: Vec::new(),
                        };
                        self.builders.insert(id, shown);
                    }
                }
                (Slot::Builder(id), changed)
            }
            Tree::List(items) => {
                let old = match old {
                    Some(Slot::List(old)) => old,
                    old => {
                        self.discard(old, patch);
                        Vec::new()
                    }
                };
                let mut changed = old.len() != items.len();
                // What follows an inserted or removed item keeps its views.
                let is_match = |(slot, item): &(&Slot, &Tree)| self.is_same_kind(slot, item);
                let start = old.iter().zip(items).take_while(is_match).count();
                let rest = old.len().min(items.len()) - start;
                let end = old.iter().rev().zip(items.iter().rev());
                let end = end.take(rest).take_while(is_match).count();
                let (old_middle, new_middle) = (old.len() - end, items.len() - end);

                let mut old: Vec<Option<Slot>> = old.into_iter().map(Some).collect();
                let mut slots = Vec::with_capacity(items.len());
                for (i, item) in items.iter().enumerate() {
                    let before = if i >= new_middle {
                        old[i - new_middle + old_middle].take()
                    } else if i < old_middle {
                        old[i].take()
                    } else {
                        None
                    };
                    let (slot, moved) = self.reconcile(before, item, patch);
                    changed |= moved;
                    slots.push(slot);
                }
                old.into_iter().for_each(|slot| self.discard(slot, patch));
                (Slot::List(slots), changed)
            }
            Tree::Map(map) => {
                let mut old = match old {
                    Some(Slot::Map(old)) => old.into_option_values(),
                    old => {
                        self.discard(old, patch);
                        Map::new()
                    }
                };
                let mut changed = old.len() != map.len();
                let mut slots = Map::with_capacity(map.len());
                for (key, item) in map.iter() {
                    let before = old.get_mut(key).and_then(Option::take);
                    let (slot, moved) = self.reconcile(before, item, patch);
                    changed |= moved;
                    slots.insert(key.clone(), slot);
                }
                self.remove_rest(old, patch);
                (Slot::Map(slots), changed)
            }
        }
    }

    /// Whether the view in `slot` can show `item`.
    fn is_same_kind(&self, slot: &Slot, item: &Tree) -> bool {
        match (slot, item) {
            (Slot::Node(node), Tree::Widget(widget)) => {
                self.kinds.get(&widget.name) == Some(&node.kind)
            }
            (Slot::Node(node), Tree::Error(_)) => &*node.kind == ERROR_TYPE,
            (Slot::Node(node), Tree::HostWidget(_)) => &*node.kind == HOST_TYPE,
            (Slot::Node(_), _) => false,
            (_, item) => !matches!(item, Tree::Widget(_) | Tree::Error(_) | Tree::HostWidget(_)),
        }
    }

    fn reconcile_value(
        &mut self,
        old: Option<Slot>,
        value: &Value,
        patch: &mut Patch,
    ) -> (Slot, bool) {
        let changed = match &old {
            Some(Slot::Value(old)) => !is_same(old, value),
            _ => true,
        };
        self.discard(old, patch);
        (Slot::Value(value.clone()), changed)
    }

    fn reconcile_node(
        &mut self,
        old: Option<Slot>,
        kind: Str,
        arguments: &Map<Tree>,
        patch: &mut Patch,
    ) -> (Slot, bool) {
        let old = match old {
            Some(Slot::Node(old)) if old.kind == kind => Some(old),
            old => {
                self.discard(old, patch);
                None
            }
        };
        let is_new = old.is_none();
        let (id, mut old_props) = match old {
            Some(old) => (old.id, old.props.into_option_values()),
            None => (self.new_id(), Map::new()),
        };
        let mut props = Map::with_capacity(arguments.len());
        let mut set = Map::new();
        let mut unset = Vec::new();
        for (key, argument) in arguments.iter() {
            let before = old_props.get_mut(key).and_then(Option::take);
            let was_there = before.is_some();
            let (slot, changed) = self.reconcile(before, argument, patch);
            if matches!(slot, Slot::Value(Value::Missing)) {
                // An absent argument is the same as none.
                if was_there {
                    unset.push(key.clone());
                }
                continue;
            }
            if changed {
                set.insert(key.clone(), slot.prop());
            }
            props.insert(key.clone(), slot);
        }
        for (key, slot) in old_props.iter() {
            if slot.is_some() {
                unset.push(key.clone());
            }
        }
        self.remove_rest(old_props, patch);
        if is_new {
            patch.changes.push(Change::Create {
                id,
                kind: kind.clone(),
                props: set,
            });
        } else if !set.is_empty() || !unset.is_empty() {
            patch.changes.push(Change::Update { id, set, unset });
        }
        (Slot::Node(Shown { id, kind, props }), is_new)
    }

    fn discard(&mut self, old: Option<Slot>, patch: &mut Patch) {
        if let Some(old) = old {
            self.remove(old, patch);
        }
    }

    fn remove_rest(&mut self, rest: Map<Option<Slot>>, patch: &mut Patch) {
        for (_, slot) in rest.into_entries() {
            self.discard(slot, patch);
        }
    }

    /// Takes `slot` off the screen, with everything in it.
    fn remove(&mut self, slot: Slot, patch: &mut Patch) {
        match slot {
            Slot::Value(_) => {}
            Slot::Handler(id) => {
                self.handlers.remove(&id);
            }
            Slot::Builder(id) => {
                patch.removed.push(id);
                let builder = self.builders.remove(&id);
                for item in builder.into_iter().flat_map(|b| b.items) {
                    self.remove(item.slot, patch);
                }
            }
            Slot::List(slots) => slots.into_iter().for_each(|s| self.remove(s, patch)),
            Slot::Map(slots) => {
                for (_, slot) in slots.into_entries() {
                    self.remove(slot, patch);
                }
            }
            Slot::Node(node) => {
                patch.removed.push(node.id);
                for (_, slot) in node.props.into_entries() {
                    self.remove(slot, patch);
                }
            }
        }
    }
}

/// The handler that `tree` is: one, or a list of them that fire in order.
fn as_handler(tree: &Tree) -> Option<Value> {
    match tree {
        Tree::Handler(handler) => Some(handler.clone()),
        Tree::List(items) => {
            let handlers = items.iter().map(|item| match item {
                Tree::Value(Value::Missing) => Some(Value::Missing),
                item => as_handler(item),
            });
            handlers.collect::<Option<Vec<_>>>().map(Value::list)
        }
        _ => None,
    }
}

/// Whether showing `new` instead of `old` changes nothing. Shared values are compared by address.
fn is_same(old: &Value, new: &Value) -> bool {
    match (old, new) {
        (Value::Str(a), Value::Str(b)) => Arc::ptr_eq(a, b) || a == b,
        (Value::List(a), Value::List(b)) if Arc::ptr_eq(a, b) => true,
        (Value::Map(a), Value::Map(b)) if Arc::ptr_eq(a, b) => true,
        _ => value_equals(old, new),
    }
}

impl Slot {
    fn prop(&self) -> Prop {
        match self {
            Slot::Value(value) => Prop::Value(value.clone()),
            Slot::Node(node) => Prop::Node(node.id),
            Slot::Handler(id) => Prop::Handler(*id),
            Slot::Builder(id) => Prop::Builder(*id),
            Slot::List(slots) => Prop::List(slots.iter().map(Slot::prop).collect()),
            Slot::Map(slots) => {
                Prop::Map(slots.iter().map(|(k, s)| (k.clone(), s.prop())).collect())
            }
        }
    }
}

// The JSON that adapters read.

impl Patch {
    /// See docs/patch-format.md.
    pub fn to_json(&self) -> String {
        let mut out = String::new();
        self.write(&mut out);
        out
    }

    fn write(&self, out: &mut String) {
        out.push_str("{\"changes\":");
        json::write_list(self.changes.iter(), out, |change, out| change.write(out));
        out.push_str(",\"removed\":");
        json::write_list(self.removed.iter(), out, |id, out| {
            out.push_str(&id.to_string())
        });
        out.push_str(",\"errors\":");
        json::write_list(self.errors.iter(), out, |error, out| {
            write_error(error.kind.name(), &error.to_string(), out);
        });
        out.push('}');
    }
}

fn write_error(kind: &str, message: &str, out: &mut String) {
    json::write_map(
        [("kind", kind), ("message", message)].into_iter(),
        out,
        json::write_string,
    );
}

impl Change {
    fn write(&self, out: &mut String) {
        match self {
            Change::Create { id, kind, props } => {
                out.push_str(&format!("{{\"op\":\"create\",\"id\":{id},\"type\":"));
                json::write_string(kind, out);
                out.push_str(",\"props\":");
                json::write_map(props.iter(), out, |p, out| p.write(out));
            }
            Change::Update { id, set, unset } => {
                out.push_str(&format!("{{\"op\":\"update\",\"id\":{id},\"set\":"));
                json::write_map(set.iter(), out, |p, out| p.write(out));
                out.push_str(",\"unset\":");
                json::write_list(unset.iter(), out, |k, out| json::write_string(k, out));
            }
            Change::Root(id) => out.push_str(&format!("{{\"op\":\"root\",\"id\":{id}")),
            Change::Item { builder, key, id } => {
                out.push_str(&format!("{{\"op\":\"item\",\"builder\":{builder},\"key\":"));
                match key {
                    Part::Key(key) => json::write_string(key, out),
                    Part::Index(i) => out.push_str(&i.to_string()),
                }
                out.push_str(&format!(",\"id\":{id}"));
            }
        }
        out.push('}');
    }
}

impl Prop {
    fn write(&self, out: &mut String) {
        match self {
            Prop::Value(value) => write_plain(value, out),
            Prop::Node(id) => out.push_str(&format!("{{\"$node\":{id}}}")),
            Prop::Handler(id) => out.push_str(&format!("{{\"$handler\":{id}}}")),
            Prop::Builder(id) => out.push_str(&format!("{{\"$builder\":{id}}}")),
            Prop::List(props) => json::write_list(props.iter(), out, |p, out| p.write(out)),
            Prop::Map(props) => write_escaped(props, out, Prop::write),
        }
    }
}

fn write_plain(value: &Value, out: &mut String) {
    match value {
        Value::List(items) => json::write_list(items.iter(), out, write_plain),
        Value::Map(map) => write_escaped(map, out, write_plain),
        _ => json::write(value, out),
    }
}

/// Writes a map with `$` before each key that starts with one, so that data from an agent can't
/// pass for a reference such as `{"$handler": 3}`.
fn write_escaped<T>(map: &Map<T>, out: &mut String, write: impl FnMut(&T, &mut String)) {
    let entries = map.iter().map(|(key, value)| {
        let key = if key.starts_with('$') {
            format!("${key}").into()
        } else {
            key.clone()
        };
        (key, value)
    });
    json::write_map(entries, out, write);
}

impl Reaction {
    pub fn to_json(&self) -> String {
        let mut out = String::from("{\"events\":");
        json::write_list(self.events.iter(), &mut out, |event, out| {
            let (kind, name, arguments) = match event {
                HostEvent::Template { name, arguments } => ("event", name, arguments),
                HostEvent::Handler { id, arguments } => ("handler", id, arguments),
            };
            out.push_str(&format!("{{\"{kind}\":"));
            json::write_string(name, out);
            out.push_str(",\"arguments\":");
            json::write_map(arguments.iter(), out, json::write);
            out.push('}');
        });
        out.push_str(",\"errors\":");
        json::write_list(self.errors.iter(), &mut out, |error, out| {
            write_error(error.kind.name(), &error.message, out);
        });
        out.push_str(",\"patch\":");
        self.patch.write(&mut out);
        out.push('}');
        out
    }
}
