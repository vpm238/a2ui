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

//! Runs the engine on random templates, and prints each case and what came of it as a line of JSON.
//! `proof/check.sh` runs the model in `proof/` on the same cases.
//!
//! `cargo run --release --example model_cases -- 1000 0` prints 1000 cases, starting at seed 0.

use std::io::Write;

use craft_core::functions::{ArgType, Function};
use craft_core::map::Map;
use craft_core::media::Media;
use craft_core::model::{Kind, Library, LibraryName, NodeRef, Part};
use craft_core::registry::{Permissions, Registry};
use craft_core::runtime::{Fired, Handler, HostEvent, Payload, Runtime, Special, Tree};
use craft_core::text::{parse_data, parse_library};
use craft_core::value::Value;
use serde_json::{json, Value as Json};

#[derive(Default)]
struct Random {
    state: u64,
    // What can be read where the generator is now.
    loops: usize,
    builders: usize,
    payloads: usize,
}

impl Random {
    fn next(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    fn below(&mut self, limit: usize) -> usize {
        usize::try_from(self.next() % limit as u64).unwrap()
    }

    fn pick<'a>(&mut self, items: &[&'a str]) -> &'a str {
        items[self.below(items.len())]
    }

    fn some<'a>(&mut self, items: &[&'a str]) -> Vec<&'a str> {
        let is_chosen = |_: &&&str| self.below(3) > 0;
        items.iter().filter(is_chosen).copied().collect()
    }

    // Templates.

    fn path(&mut self) -> String {
        if self.loops > 0 && self.below(3) == 0 {
            let name = format!("loop{}", self.below(self.loops));
            return if self.below(2) == 0 {
                name
            } else {
                format!("{name}.a")
            };
        }
        let root = match self.below(12) {
            0..=3 => "args",
            4 | 5 => "data",
            6 | 7 => "state",
            8 => "media",
            9 if self.builders > 0 => "item",
            10 | 11 if self.payloads > 0 => "event",
            _ => "args",
        };
        let first = self.pick(&["a", "b", "x", "on", "w", "row", "n", "width", "value"]);
        match self.below(6) {
            0 | 1 => format!("{root}.{first}.{}", self.pick(&["0", "1", "a", "value"])),
            _ => format!("{root}.{first}"),
        }
    }

    /// Something that is evaluated when a handler fires.
    fn payload(&mut self, depth: usize) -> String {
        self.payloads += 1;
        let value = self.value(depth);
        self.payloads -= 1;
        value
    }

    fn builder(&mut self, depth: usize) -> String {
        // A handler around the builder doesn't make `event` readable in it when it is built.
        self.builders += 1;
        let widget = self.call(depth);
        self.builders -= 1;
        format!("(item) => {widget}")
    }

    fn repeated(&mut self, depth: usize) -> String {
        let (list, last) = (self.value(depth), self.value(depth));
        let name = format!("loop{}", self.loops);
        self.loops += 1;
        let output = self.value(depth);
        self.loops -= 1;
        format!("[...for {name} in {list}: {output}, {last}]")
    }

    fn literal(&mut self) -> &'static str {
        self.pick(&[
            "absent",
            "true",
            "false",
            "0",
            "1",
            "2",
            "\"x\"",
            "\"y\"",
            "[]",
            "[1, \"x\"]",
            "{ a: 1 }",
        ])
    }

    /// A list or a map can't be a key.
    fn case_key(&mut self) -> String {
        match self.below(3) {
            0 => self.path(),
            _ => self
                .pick(&["true", "false", "0", "1", "2", "\"x\"", "\"y\""])
                .into(),
        }
    }

    fn value(&mut self, depth: usize) -> String {
        if depth == 0 {
            return if self.below(3) == 0 {
                self.literal().into()
            } else {
                self.path()
            };
        }
        let d = depth - 1;
        match self.below(16) {
            0..=3 => self.path(),
            4 => format!(
                "orElse(value: {}, otherwise: {})",
                self.value(d),
                self.value(d)
            ),
            5 => format!("equals(a: {}, b: {})", self.value(d), self.value(d)),
            6 => format!(
                "{}(value: {})",
                self.pick(&["length", "isSet", "not"]),
                self.value(d)
            ),
            7 => format!("[{}, {}]", self.value(d), self.value(d)),
            8 => self.repeated(d),
            9 => format!("{{ a: {}, value: {} }}", self.value(d), self.value(d)),
            10 => format!(
                "switch {} {{ {}: {}, {}: {}, default: {} }}",
                self.value(d),
                self.case_key(),
                self.value(d),
                self.case_key(),
                self.value(d),
                self.value(d)
            ),
            11 => format!("bank::pin(given: {})", self.value(d)),
            12 => self.widget(d),
            13 => self.builder(d),
            _ => self.handler(d),
        }
    }

    fn handler(&mut self, depth: usize) -> String {
        let d = depth.saturating_sub(1);
        match self.below(8) {
            0..=2 => format!(
                "event \"{}\" {{ a: {}, x: {} }}",
                self.pick(&["pay", "open"]),
                self.payload(d),
                self.payload(d)
            ),
            3 | 4 => format!(
                "set state.{} = {}",
                self.pick(&["n", "x", "x.0", "a"]),
                self.payload(d)
            ),
            5 => format!(
                "call args.on {{ x: {}, b: {} }}",
                self.payload(d),
                self.payload(d)
            ),
            6 => format!("[{}, {}]", self.handler(d), self.handler(d)),
            _ => "args.on".into(),
        }
    }

    fn arguments(&mut self, depth: usize) -> String {
        let mut all = Vec::new();
        for name in ["a", "b", "x", "on", "w", "row"] {
            if self.below(2) == 0 {
                let value = match name {
                    "on" => self.handler(depth),
                    "w" => self.widget(depth.saturating_sub(1)),
                    "row" if self.below(2) == 0 => self.builder(depth.saturating_sub(1)),
                    _ => self.value(depth),
                };
                all.push(format!("{name}: {value}"));
            }
        }
        all.join(", ")
    }

    fn widget(&mut self, depth: usize) -> String {
        if self.below(8) == 0 {
            return "args.w".into();
        }
        self.call(depth)
    }

    fn call(&mut self, depth: usize) -> String {
        let d = depth.saturating_sub(1);
        match self.below(10) {
            0 | 1 => format!("Text(text: {}, on: {})", self.value(d), self.handler(d)),
            2 | 3 => format!(
                "Column(children: [{}, {}], a: {})",
                self.widget(d.min(2)),
                self.value(d),
                self.value(d)
            ),
            4 => format!(
                "switch {} {{ {}: {}, default: {} }}",
                self.value(d),
                self.case_key(),
                self.call(d),
                self.call(d)
            ),
            5 => format!("seal::Secret(value: {})", self.value(d)),
            _ => {
                let name = self.pick(&[
                    "One",
                    "Two",
                    "Hidden",
                    "a::One",
                    "a::Two",
                    "b::One",
                    "b::Hidden",
                    "c::One",
                    "c::Two",
                ]);
                if depth == 0 {
                    "Text(text: args.a)".into()
                } else {
                    format!("{name}({})", self.arguments(d))
                }
            }
        }
    }

    fn library(&mut self) -> String {
        let imports: String = ["core", "seal", "bank", "a", "b", "c"]
            .iter()
            .filter(|_| self.below(5) > 0)
            .map(|name| format!("import {name}; "))
            .collect();
        format!(
            "{imports} export widget One = {}; export widget Two {{ n: 1, x: [1, \"s\"], b: {{ a: 2 }} }} = {}; \
             widget Hidden {{ n: \"h\" }} = {};",
            self.call(3), self.call(4), self.call(2)
        )
    }
}

// The case as JSON.

fn parts(parts: &[Part]) -> Json {
    let part = |p: &Part| match p {
        Part::Key(key) => json!(&**key),
        Part::Index(i) => json!(i),
    };
    parts.iter().map(part).collect()
}

fn entries(map: &Map<NodeRef>) -> Json {
    map.iter()
        .map(|(k, n)| json!([&**k, expression(n)]))
        .collect()
}

fn expression(node: &NodeRef) -> Json {
    match &node.kind {
        Kind::Missing => json!(["missing"]),
        Kind::Bool(b) => json!(["bool", b]),
        Kind::Int(i) => json!(["int", i]),
        Kind::Str(s) => json!(["str", &**s]),
        Kind::List(items) => json!(["list", items.iter().map(expression).collect::<Json>()]),
        Kind::Map(map) => json!(["map", entries(map)]),
        Kind::Loop { input, output } => json!(["loop", expression(input), expression(output)]),
        Kind::Switch(switch) => {
            let case = |(k, v): &(Option<NodeRef>, NodeRef)| {
                json!([k.as_ref().map(expression), expression(v)])
            };
            let cases: Json = switch.cases.iter().map(case).collect();
            json!(["switch", expression(&switch.input), cases])
        }
        Kind::Call(call) => json!(["call", &*call.name, entries(&call.arguments)]),
        Kind::Builder { argument, widget } => json!(["builder", &**argument, expression(widget)]),
        Kind::Args(p) => json!(["args", parts(p)]),
        Kind::Data(p) => json!(["data", parts(p)]),
        Kind::Media(p) => json!(["media", parts(p)]),
        Kind::Event(p) => json!(["event", parts(p)]),
        Kind::State(p) => json!(["state", parts(p)]),
        Kind::BuilderArg { argument, parts: p } => json!(["builderArg", &**argument, parts(p)]),
        Kind::LoopVar { depth, parts: p } => json!(["loopVar", depth, parts(p)]),
        Kind::EventHandler { name, arguments } => json!(["event!", &**name, entries(arguments)]),
        Kind::SetState { parts: p, value } => json!(["set!", parts(p), expression(value)]),
        kind => panic!("not in the model: {kind:?}"),
    }
}

fn template(library: &Library) -> Json {
    let widgets = library.widgets.iter().map(|d| {
        json!({
            "name": &*d.name,
            "exported": d.exported,
            "state": d.initial_state.as_ref().map(entries),
            "root": expression(&d.root),
        })
    });
    json!({
        "imports": library.imports.iter().map(|i| i.0.to_string()).collect::<Vec<_>>(),
        "widgets": widgets.collect::<Vec<_>>(),
    })
}

// What came of it as JSON.

fn value(v: &Value) -> Json {
    match v {
        Value::Missing => Json::Null,
        Value::Bool(b) => json!(b),
        Value::Int(i) => json!(i),
        Value::Str(s) => json!(&**s),
        Value::List(items) => items.iter().map(value).collect(),
        Value::Map(map) => map_value(map),
        Value::Special(special) => match &**special {
            Special::Handler(h) => handler(h),
            Special::HostHandler(id) => json!({"$host": &**id}),
            _ => panic!("not in a tree: {v:?}"),
        },
        Value::Double(_) => panic!("not in the model: {v:?}"),
    }
}

fn map_value(map: &Map<Value>) -> Json {
    Json::Object(map.iter().map(|(k, v)| (k.to_string(), value(v))).collect())
}

fn payload(p: &Payload) -> Json {
    match p {
        Payload::Ready(v) => value(v),
        Payload::AtFire(_) => json!("$atFire"),
    }
}

fn handler(h: &Handler) -> Json {
    match h {
        Handler::Event { name, arguments } => {
            json!({"$event": &**name, "with": payload(arguments)})
        }
        Handler::SetState {
            owner,
            parts: p,
            value,
        } => json!({
            "$set": [parts(&owner.path), owner.widget.to_string(), parts(p)], "with": payload(value)
        }),
        Handler::Call { handler, arguments } => {
            json!({"$call": value(handler), "with": payload(arguments)})
        }
        Handler::Sealed(handler) => json!({"$sealed": value(handler)}),
    }
}

fn tree(t: &Tree) -> Json {
    match t {
        Tree::Widget(widget) => json!({
            "$widget": widget.name.to_string(),
            "with": tree_map(&widget.arguments),
        }),
        Tree::HostWidget(id) => json!({"$hostWidget": &**id}),
        Tree::Error(error) => json!({"$error": error.kind.name()}),
        Tree::Builder(_) => json!("$builder"),
        Tree::List(items) => items.iter().map(tree).collect(),
        Tree::Map(map) => tree_map(map),
        Tree::Handler(v) | Tree::Value(v) => value(v),
    }
}

fn tree_map(map: &Map<Tree>) -> Json {
    Json::Object(map.iter().map(|(k, v)| (k.to_string(), tree(v))).collect())
}

/// The handlers and builders in the order of their names, which the model uses too.
fn find<'a>(t: &'a Tree, found: &mut Vec<&'a Tree>) {
    let mut in_map = |map: &'a Map<Tree>| {
        let mut all: Vec<_> = map.iter().collect();
        all.sort_by(|a, b| a.0.cmp(b.0));
        all.into_iter().for_each(|(_, t)| find(t, found));
    };
    match t {
        Tree::Widget(widget) => in_map(&widget.arguments),
        Tree::Map(map) => in_map(map),
        Tree::List(items) => items.iter().for_each(|t| find(t, found)),
        Tree::Handler(_) | Tree::Builder(_) => found.push(t),
        _ => {}
    }
}

fn fired(f: &Fired) -> Json {
    let event = |e: &HostEvent| match e {
        HostEvent::Template { name, arguments } => json!([&**name, map_value(arguments)]),
        HostEvent::Handler { id, arguments } => json!([format!("host {id}"), map_value(arguments)]),
    };
    json!({
        "events": f.events.iter().map(event).collect::<Json>(),
        "errors": f.errors.iter().map(|e| e.kind.name()).collect::<Vec<_>>(),
    })
}

fn library_name(name: &str) -> LibraryName {
    LibraryName::new(name)
}

fn case(seed: u64) -> Option<Json> {
    let mut random = Random {
        state: seed,
        ..Random::default()
    };
    let mut registry = Registry::default();
    registry.close();
    let mut libraries = Vec::new();
    let mut permissions = Vec::new();
    for name in ["a", "b", "c"] {
        let library = parse_library(&random.library(), registry.limits()).ok()?;
        libraries.push(json!([name, template(&library)]));
        registry.set_library(library_name(name), library).ok()?;
        // Trusted, limited, or neither.
        match random.below(6) {
            0 | 1 => {
                registry.trust(library_name(name));
                permissions.push(json!([name, null]));
            }
            2..=4 => {
                let data = random.some(&["a", "b", "x"]);
                let events = random.some(&["pay", "open"]);
                let imports = random.some(&["core", "core", "seal", "bank", "a", "b", "c"]);
                permissions
                    .push(json!([name, {"data": data, "events": events, "imports": imports}]));
                let set = |names: Vec<&str>| names.into_iter().map(Into::into).collect();
                let allowed = Permissions {
                    data: set(data),
                    events: set(events),
                    imports: set(imports),
                };
                registry.set_permissions(library_name(name), allowed);
            }
            _ => {}
        }
    }
    for (name, widgets) in [("core", &["Text", "Column"][..]), ("seal", &["Secret"])] {
        let all = widgets
            .iter()
            .map(|w| ((*w).into(), Value::map(Map::new())));
        registry.set_primitives(library_name(name), all.collect());
        libraries.push(json!([name, {"primitives": widgets}]));
    }
    let pin = Function::new(&[("given", ArgType::Any)], |arguments, _| {
        let given = arguments.get("given").cloned().unwrap_or(Value::Missing);
        Ok(Value::list(vec![Value::str("pin"), given]))
    });
    let functions = std::iter::once(("pin".into(), pin)).collect();
    registry
        .set_functions(library_name("bank"), functions)
        .ok()?;

    let data = parse_data(
        r#"{ a: 1, b: [{ a: "x" }, 2], x: "x", secret: 3 }"#,
        registry.limits(),
    )
    .ok()?;
    let media = Media::from_size(390.0, 800.0, Some("ios"), false).ok()?;
    let mut arguments: Map<Value> = Map::new();
    arguments.insert("a".into(), Value::str("x"));
    arguments.insert("b".into(), Value::list(vec![Value::Int(1), Value::Int(2)]));
    arguments.insert("on".into(), Special::host_handler("on"));
    arguments.insert("w".into(), Special::host_widget("w"));

    let (library, widget) = (random.pick(&["a", "b", "c"]), random.pick(&["One", "Two"]));
    let open = || {
        let mut runtime = Runtime::new(registry.clone(), library_name(library), widget);
        runtime.set_arguments(arguments.clone());
        runtime.set_data(data.clone());
        runtime.set_media(Some(media.clone()));
        let expansion = runtime.expand();
        (runtime, expansion)
    };
    let (_, first) = open();
    let mut found = Vec::new();
    find(&first.root, &mut found);
    let mut steps = Vec::new();
    for i in 0..found.len().min(12) {
        // Each on a fresh screen.
        let (mut runtime, expansion) = open();
        let mut found = Vec::new();
        find(&expansion.root, &mut found);
        steps.push(match found[i] {
            Tree::Handler(h) => {
                let mut event = Map::new();
                event.insert("value".into(), Value::str("typed"));
                event.insert("a".into(), Value::str("typed"));
                let result = fired(&runtime.fire(h, event));
                json!({"fired": result, "after": tree(&runtime.expand().root)})
            }
            Tree::Builder(builder) => {
                let mut item = Map::new();
                item.insert("a".into(), Value::str("item"));
                let built = runtime.expand_builder(builder, Part::Index(0), Value::map(item));
                json!({"built": tree(&built.root)})
            }
            _ => unreachable!("only handlers and builders are found"),
        });
    }
    Some(json!({
        "seed": seed,
        "libraries": libraries,
        "permissions": permissions,
        "root": [library, widget],
        "data": value(&data),
        "media": value(&media.to_value()),
        "tree": tree(&first.root),
        "steps": steps,
    }))
}

fn main() {
    let mut numbers = std::env::args()
        .skip(1)
        .map(|a| a.parse().expect("a number"));
    let count: u64 = numbers.next().unwrap_or(1_000);
    let start: u64 = numbers.next().unwrap_or(0);
    let mut out = std::io::BufWriter::new(std::io::stdout().lock());
    for case in (start..start + count).filter_map(case) {
        writeln!(out, "{case}").expect("stdout takes the cases");
    }
}
