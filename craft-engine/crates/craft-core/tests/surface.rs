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

//! Patches: applying them must always give what rendering from nothing gives.

use std::collections::HashMap;
use std::sync::Arc;

use craft_core::bridge::{compile, Engine, SurfaceHandle};
use serde_json::{json, Value as Json};

const UI: &str = include_str!("../../../examples/flight_card/ui.craft");
const TRAVEL: &str = include_str!("../../../examples/flight_card/travel.craft");
const BLOCKS: &str = include_str!("../../../examples/flight_card/blocks.json");
const FLIGHT: &str = include_str!("../../../examples/flight_card/arguments.json");

/// A minimal adapter: it keeps the nodes as JSON.
struct Screen {
    surface: SurfaceHandle,
    nodes: HashMap<u64, Json>,
    root: Option<u64>,
    items: HashMap<String, u64>,
}

impl Screen {
    fn new(engine: &Engine, library: &str, widget: &str) -> Self {
        Screen {
            surface: engine.open(library, widget),
            nodes: HashMap::new(),
            root: None,
            items: HashMap::new(),
        }
    }

    fn render(&mut self) -> Json {
        let patch = serde_json::from_str(&self.surface.render()).unwrap();
        self.apply(&patch);
        patch
    }

    fn fire(&mut self, handler: u64, arguments: Json) -> Json {
        let reaction = self.surface.fire(handler as u32, &arguments.to_string());
        let reaction: Json = serde_json::from_str(&reaction.unwrap()).unwrap();
        self.apply(&reaction["patch"]);
        reaction
    }

    fn build(&mut self, builder: u64, key: Json, item: Json) -> Json {
        let patch = self
            .surface
            .build(builder as u32, &key.to_string(), &item.to_string())
            .unwrap();
        let patch = serde_json::from_str(&patch).unwrap();
        self.apply(&patch);
        patch
    }

    fn apply(&mut self, patch: &Json) {
        for change in patch["changes"].as_array().unwrap() {
            let id = change["id"].as_u64().unwrap();
            match change["op"].as_str().unwrap() {
                "create" => {
                    self.check_references(&change["props"]);
                    let node = json!({ "type": change["type"], "props": change["props"] });
                    assert!(self.nodes.insert(id, node).is_none(), "{id} was there");
                }
                "update" => {
                    self.check_references(&change["set"]);
                    let node = self.nodes.get_mut(&id).unwrap();
                    let props = node["props"].as_object_mut().unwrap();
                    for (key, value) in change["set"].as_object().unwrap() {
                        assert_ne!(props.get(key), Some(value), "{key} did not change");
                        props.insert(key.clone(), value.clone());
                    }
                    for key in change["unset"].as_array().unwrap() {
                        assert!(props.shift_remove(key.as_str().unwrap()).is_some());
                    }
                }
                "root" => self.root = Some(id),
                "item" => {
                    let key = format!("{} {}", change["builder"], change["key"]);
                    self.items.insert(key, id);
                }
                other => panic!("unknown op {other}"),
            }
        }
        for id in patch["removed"].as_array().unwrap() {
            assert!(self.nodes.remove(&id.as_u64().unwrap()).is_some(), "{id}");
        }
    }

    fn check_references(&self, value: &Json) {
        match value {
            Json::Object(map) => {
                if let Some(id) = map.get("$node") {
                    assert!(self.nodes.contains_key(&id.as_u64().unwrap()), "{id}");
                }
                map.values().for_each(|v| self.check_references(v));
            }
            Json::Array(items) => items.iter().for_each(|v| self.check_references(v)),
            _ => {}
        }
    }

    /// What is on screen, without ids. Fails if a node is there but not shown.
    fn picture(&self) -> Json {
        let mut shown = 0;
        let picture = self.picture_of(self.root.unwrap(), &mut shown);
        for id in self.items.values().filter(|id| self.nodes.contains_key(id)) {
            self.picture_of(*id, &mut shown);
        }
        assert_eq!(shown, self.nodes.len(), "every node is shown once");
        picture
    }

    fn picture_of(&self, id: u64, shown: &mut usize) -> Json {
        *shown += 1;
        let node = &self.nodes[&id];
        json!({ "type": node["type"], "props": self.resolve(&node["props"], shown) })
    }

    fn resolve(&self, value: &Json, shown: &mut usize) -> Json {
        match value {
            Json::Object(map) => {
                if let Some(id) = map.get("$node") {
                    return self.picture_of(id.as_u64().unwrap(), shown);
                }
                for key in ["$handler", "$builder"] {
                    if map.contains_key(key) {
                        return json!(key);
                    }
                }
                let entries = map.iter();
                entries
                    .map(|(k, v)| (k.clone(), self.resolve(v, shown)))
                    .collect()
            }
            Json::Array(items) => items.iter().map(|v| self.resolve(v, shown)).collect(),
            _ => value.clone(),
        }
    }

    /// The first value of `key` anywhere on screen that `test` accepts.
    fn find(&self, key: &str) -> Vec<Json> {
        let mut ids: Vec<_> = self.nodes.keys().collect();
        ids.sort();
        let props = ids
            .into_iter()
            .filter_map(|id| self.nodes[id]["props"].get(key));
        props.cloned().collect()
    }
}

fn engine(source: &str) -> Engine {
    let mut engine = Engine::default();
    engine.set_building_blocks("core", BLOCKS).unwrap();
    engine.add_source("main", source).unwrap();
    engine
}

fn flight_engine() -> Engine {
    let mut engine = Engine::default();
    engine.set_building_blocks("core", BLOCKS).unwrap();
    engine.add_source("ui", UI).unwrap();
    engine.add_source("travel", TRAVEL).unwrap();
    engine
}

fn flight() -> Screen {
    let mut screen = Screen::new(&flight_engine(), "travel", "FlightCard");
    screen.surface.set_arguments(FLIGHT).unwrap();
    screen
        .surface
        .set_media(390.0, 800.0, "ios", false)
        .unwrap();
    screen
}

fn main_screen(source: &str) -> Screen {
    let mut screen = Screen::new(&engine(source), "main", "root");
    screen.surface.set_data("{}").unwrap();
    screen
}

#[test]
fn a_flight_card_opens_its_details_and_reports_an_event() {
    let mut card = flight();
    let patch = card.render();
    assert_eq!(patch["errors"], json!([]));
    let closed = card.picture();
    assert_eq!(closed["type"], "core::Box");
    assert!(closed.to_string().contains("Show details"));
    assert!(!closed.to_string().contains("Gate"));

    let handlers = card.find("onPressed");
    let (toggle, change) = (&handlers[0]["$handler"], &handlers[1]["$handler"]);
    let reaction = card.fire(toggle.as_u64().unwrap(), json!({}));
    assert_eq!(reaction["events"], json!([]));
    let open = card.picture().to_string();
    assert!(open.contains("Hide details") && open.contains("F12") && open.contains("43 min"));

    let reaction = card.fire(change.as_u64().unwrap(), json!({}));
    assert_eq!(
        reaction["events"],
        json!([{ "handler": "changeFlight", "arguments": {} }])
    );
    assert_eq!(reaction["patch"]["changes"], json!([]));

    // The same handler id still toggles.
    card.fire(toggle.as_u64().unwrap(), json!({}));
    assert_eq!(card.picture(), closed);
}

#[test]
fn a_change_of_one_argument_changes_only_its_views() {
    let mut card = flight();
    card.render();
    let mut arguments: Json = serde_json::from_str(FLIGHT).unwrap();
    arguments["status"] = json!("boarding");
    card.surface.set_arguments(&arguments.to_string()).unwrap();
    let patch = card.render();
    // The badge's text and its color.
    let set: Vec<_> = patch["changes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| &c["set"])
        .collect();
    assert_eq!(
        json!(set),
        json!([{ "text": "Boarding" }, { "color": "#FF137333" }])
    );
    assert_eq!(patch["removed"], json!([]));
    assert_eq!(card.render()["changes"], json!([]), "nothing changed");
}

#[test]
fn a_resize_matters_only_across_a_size_class() {
    let mut card = flight();
    card.render();
    assert!(!card.surface.set_media(420.0, 800.0, "ios", false).unwrap());
    let narrow = card.picture();
    assert!(card.surface.set_media(700.0, 800.0, "ios", false).unwrap());
    card.render();
    let wide = card.picture();
    assert!(wide.to_string().contains("arrowForward"));
    assert!(!narrow.to_string().contains("arrowForward"));
}

#[test]
fn a_compiled_library_renders_the_same() {
    let mut engine = Engine::default();
    engine.set_building_blocks("core", BLOCKS).unwrap();
    engine.add_compiled("ui", &compile(UI).unwrap()).unwrap();
    engine
        .add_compiled("travel", &compile(TRAVEL).unwrap())
        .unwrap();
    let mut compiled = Screen::new(&engine, "travel", "FlightCard");
    compiled.surface.set_arguments(FLIGHT).unwrap();
    compiled
        .surface
        .set_media(390.0, 800.0, "ios", false)
        .unwrap();
    compiled.render();
    let mut card = flight();
    card.render();
    assert_eq!(compiled.picture(), card.picture());
}

/// Walks through many states. After each patch the screen must equal a fresh render.
#[test]
fn patches_add_up_to_a_fresh_render() {
    let source = r#"
        import core;
        widget Item { open: false } = Box(child: switch state.open {
          true: Text(text: args.label),
          default: Button(child: Text(text: args.label), onPressed: set state.open = true),
        });
        widget root = Column(
          gap: data.gap,
          children: [
            ...for item in data.items: switch item.kind {
              "text": Text(text: item.label, color: item.color),
              "row": Row(children: [Text(text: item.label), Divider()]),
              "item": Item(label: item.label),
              "bad": Text(text: fmt::nothing()),
              default: Icon(name: item.label),
            },
            ...if isSet(value: data.extra): Box(border: {width: data.extra, nested: [Text(text: "in"), data.extra]}),
          ],
        );
    "#;
    let engine = engine(source);
    let mut screen = Screen::new(&engine, "main", "root");
    // A small generator, so that the walk is the same each time.
    let mut seed = 12345u64;
    let mut random = move |below: u64| {
        seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (seed >> 33) % below
    };
    for step in 0..400 {
        let count = random(7);
        let items: Vec<Json> = (0..count)
            .map(|_| {
                let kind = ["text", "row", "item", "bad", "icon"][random(5) as usize];
                let mut item = json!({ "kind": kind, "label": format!("l{}", random(4)) });
                if random(2) == 0 {
                    item["color"] = json!(random(3));
                }
                item
            })
            .collect();
        let mut data = json!({ "items": items });
        if random(2) == 0 {
            data["gap"] = json!(random(3));
        }
        if random(3) == 0 {
            data["extra"] = json!(random(3));
        }
        screen.surface.set_data(&data.to_string()).unwrap();
        screen.render();
        let mut fresh = Screen::new(&engine, "main", "root");
        fresh.surface.set_data(&data.to_string()).unwrap();
        fresh.render();
        assert_eq!(screen.picture(), fresh.picture(), "step {step}: {data}");
    }
}

#[test]
fn a_failure_is_shown_where_it_happened() {
    let mut screen = main_screen(
        "import core;\nwidget root = Column(children: [\n  Text(text: nope()),\n  Text(text: \"fine\"),\n]);",
    );
    let patch = screen.render();
    let picture = screen.picture();
    let children = &picture["props"]["children"];
    assert_eq!(children[0]["type"], "craft::Error");
    assert_eq!(children[1]["props"]["text"], "fine");
    let message = patch["errors"][0]["message"].as_str().unwrap();
    assert!(
        message.starts_with("main::root, line 3 column 14: nope is neither"),
        "{message}"
    );
}

#[test]
fn data_cannot_pass_for_a_handler() {
    let mut screen = main_screen("import core;\nwidget root = Box(border: data.border);");
    screen
        .surface
        .set_data(r#"{"border": {"$handler": 1, "$node": 1, "$$x": 2}}"#)
        .unwrap();
    screen.render();
    assert_eq!(
        screen.nodes.values().next().unwrap()["props"]["border"],
        json!({ "$$handler": 1, "$$node": 1, "$$$x": 2 })
    );
}

#[test]
fn a_lazy_list_builds_updates_and_releases_rows() {
    let mut screen = main_screen(
        r#"
        import core;
        widget Row1 { on: false } = Box(child: Button(
          child: Text(text: switch state.on { true: "on", default: args.label }),
          onPressed: set state.on = true,
        ));
        widget root = LazyList(
          items: data.items,
          builder: (item) => Row1(label: concat(a: data.prefix, b: item.name)),
        );
        "#,
    );
    screen
        .surface
        .set_data(r#"{"items": [], "prefix": "a "}"#)
        .unwrap();
    screen.render();
    let builder = screen.find("builder")[0]["$builder"].as_u64().unwrap();
    let patch = screen.build(builder, json!("x"), json!({ "name": "X" }));
    assert_eq!(
        patch["changes"].as_array().unwrap().last().unwrap()["op"],
        "item"
    );
    screen.build(builder, json!(2), json!({ "name": "Two" }));
    assert_eq!(screen.find("text"), [json!("a X"), json!("a Two")]);

    // A change of data reaches the rows that are built.
    screen
        .surface
        .set_data(r#"{"items": [], "prefix": "b "}"#)
        .unwrap();
    screen.render();
    assert_eq!(screen.find("text"), [json!("b X"), json!("b Two")]);

    // So does local state, which survives scrolling away and back.
    let handler = screen.find("onPressed")[0]["$handler"].as_u64().unwrap();
    screen.fire(handler, json!({}));
    assert_eq!(screen.find("text"), [json!("on"), json!("b Two")]);
    let released = screen.surface.release(builder as u32, "\"x\"").unwrap();
    screen.apply(&serde_json::from_str(&released).unwrap());
    assert_eq!(screen.find("text"), [json!("b Two")]);
    screen.build(builder, json!("x"), json!({ "name": "X" }));
    assert_eq!(screen.find("text"), [json!("b Two"), json!("on")]);
    screen.picture();
}

#[test]
fn a_host_function_computes_a_value() {
    let mut engine = Engine::default();
    engine.set_building_blocks("core", BLOCKS).unwrap();
    let price = |arguments: String| {
        let arguments: Json = serde_json::from_str(&arguments).unwrap();
        match arguments["cents"].as_i64() {
            Some(cents) => Ok(json!(format!("${}.{:02}", cents / 100, cents % 100)).to_string()),
            None => Err("cents is not an integer".to_owned()),
        }
    };
    let parameters = r#"{"cents": "number"}"#;
    engine
        .set_function("fmt", "price", parameters, Arc::new(price))
        .unwrap();
    let source =
        "import core;\nimport fmt;\nwidget root = Text(text: fmt::price(cents: args.cents));";
    engine.add_source("main", source).unwrap();
    let mut screen = Screen::new(&engine, "main", "root");
    screen.surface.set_arguments(r#"{"cents": 1999}"#).unwrap();
    screen.render();
    assert_eq!(screen.find("text"), [json!("$19.99")]);
    screen.surface.set_arguments(r#"{"cents": 1.5}"#).unwrap();
    assert_eq!(screen.render()["errors"][0]["kind"], "functionFailed");
}

#[test]
fn reloading_a_library_shows_the_new_template() {
    let mut engine = engine("import core;\nwidget root { n: 1 } = Text(text: state.n);");
    let mut screen = Screen::new(&engine, "main", "root");
    screen.render();
    engine
        .add_source(
            "main",
            "import core;\nwidget root { n: 1 } = Text(text: \"new\");",
        )
        .unwrap();
    assert_eq!(
        screen.render()["changes"],
        json!([]),
        "a surface keeps its templates"
    );
    screen.surface.reload(&engine);
    screen.render();
    assert_eq!(screen.picture()["props"]["text"], "new");
}

#[test]
fn wrong_input_is_an_error_and_not_a_crash() {
    let mut engine = engine("import core;\nwidget root = Text(text: \"x\");");
    assert!(engine
        .add_source("bad", "widget")
        .unwrap_err()
        .contains("bad:"));
    assert!(engine.add_compiled("bad", b"nope").is_err());
    assert!(engine.set_building_blocks("core", "[]").is_err());
    assert!(Engine::new(r#"{"maxSteps": "x"}"#).is_err());
    assert!(Engine::new(r#"{"nope": 1}"#).is_err());
    let mut surface = engine.open("main", "nope");
    assert!(surface.render().contains("notAWidget"));
    assert!(surface.set_arguments("[]").is_err());
    assert!(surface.set_data("{").is_err());
    assert!(surface.set_media(f64::NAN, 1.0, "", false).is_err());
    assert!(surface.set_media(1.0, 1.0, "toaster", false).is_err());
    assert!(surface.fire(99, "{}").unwrap().contains(r#""events":[]"#));
    assert!(surface.build(99, "true", "1").is_err());
    assert!(surface
        .build(99, "1", "1")
        .unwrap()
        .contains(r#""changes":[]"#));
}
