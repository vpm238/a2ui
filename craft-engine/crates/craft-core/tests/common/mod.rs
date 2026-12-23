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

//! What the conformance tests share: loading suites, and the canonical JSON form of parsed things.
#![allow(dead_code)]

use std::fs;
use std::path::Path;

use craft_core::map::Map;
use craft_core::model::{Kind, Library, Node, NodeRef, Part};
use craft_core::value::Value;
use serde_json::{json, Value as Json};

/// The cases of a suite, such as `craft_text_format.yaml`.
pub fn load_suite(file: &str) -> Vec<Json> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../conformance")
        .join(file);
    let text = fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let yaml = serde_yaml::from_str(&text).unwrap_or_else(|e| panic!("{file}: {e}"));
    match yaml_to_json(&yaml) {
        Json::Array(cases) => cases,
        _ => panic!("{file} must be a list of cases"),
    }
}

/// The names of all suites.
pub fn suites() -> Vec<String> {
    let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../conformance");
    let mut names: Vec<String> = fs::read_dir(directory)
        .expect("the conformance directory")
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .filter(|name| name.ends_with(".yaml"))
        .collect();
    names.sort();
    names
}

/// Converts YAML to JSON with string keys. Integers stay integers, and `1.0` stays a double.
pub fn yaml_to_json(yaml: &serde_yaml::Value) -> Json {
    use serde_yaml::Value as Yaml;
    match yaml {
        Yaml::Null => Json::Null,
        Yaml::Bool(b) => json!(b),
        Yaml::Number(n) => match (n.as_i64(), n.as_u64()) {
            (Some(i), _) => json!(i),
            (_, Some(u)) => json!(u),
            // JSON has no infinity or NaN: they become their names.
            _ => canonical_double(n.as_f64().unwrap())["value"].clone(),
        },
        Yaml::String(s) => json!(s),
        Yaml::Sequence(items) => items.iter().map(yaml_to_json).collect(),
        Yaml::Mapping(map) => Json::Object(
            map.iter()
                .map(|(key, value)| (yaml_key(key), yaml_to_json(value)))
                .collect(),
        ),
        Yaml::Tagged(tagged) => yaml_to_json(&tagged.value),
    }
}

fn yaml_key(key: &serde_yaml::Value) -> String {
    match yaml_to_json(key) {
        Json::String(s) => s,
        other => other.to_string(),
    }
}

/// Whether two canonical forms are equal. Numbers compare by value, but `-0.0` is not `0.0` where
/// it is the value of a `{$: double}`.
pub fn canonical_equals(a: &Json, b: &Json) -> bool {
    match (a, b) {
        (Json::Array(a), Json::Array(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(a, b)| canonical_equals(a, b))
        }
        (Json::Object(a), Json::Object(b)) => {
            let sign = |map: &serde_json::Map<String, Json>| {
                if map.get("$")? != "double" {
                    return None;
                }
                Some(map.get("value")?.as_f64()?.is_sign_negative())
            };
            if let (Some(a), Some(b)) = (sign(a), sign(b)) {
                if a != b {
                    return false;
                }
            }
            a.len() == b.len()
                && a.iter()
                    .all(|(k, v)| b.get(k).is_some_and(|w| canonical_equals(v, w)))
        }
        (Json::Number(a), Json::Number(b)) => match (a.as_i64(), b.as_i64()) {
            (Some(a), Some(b)) => a == b,
            _ => a.as_f64() == b.as_f64(),
        },
        _ => a == b,
    }
}

pub fn canonical_library(library: &Library) -> Json {
    let widgets = library.widgets.iter().map(|widget| {
        let mut form = json!({ "name": &*widget.name });
        if widget.exported {
            form["exported"] = json!(true);
        }
        if let Some(state) = &widget.initial_state {
            form["state"] = canonical_nodes(state);
        }
        form["root"] = canonical_node(&widget.root);
        form
    });
    json!({
        "imports": library.imports.iter().map(|i| i.to_string()).collect::<Vec<_>>(),
        "widgets": widgets.collect::<Vec<_>>(),
    })
}

pub fn canonical_node(node: &Node) -> Json {
    match &node.kind {
        Kind::Missing => json!({ "$": "missing" }),
        Kind::Bool(b) => json!(b),
        Kind::Int(i) => json!({ "$": "int", "value": i }),
        Kind::Double(d) => canonical_double(*d),
        Kind::Str(s) => json!(&**s),
        Kind::List(items) => items.iter().map(|item| canonical_node(item)).collect(),
        Kind::Map(map) => canonical_nodes(map),
        Kind::Loop { input, output } => json!({
            "$": "loop",
            "input": canonical_node(input),
            "output": canonical_node(output),
        }),
        Kind::Switch(switch) => {
            let cases = switch.cases.iter().map(|(key, value)| match key {
                Some(key) => json!({ "key": canonical_node(key), "value": canonical_node(value) }),
                None => json!({ "default": true, "value": canonical_node(value) }),
            });
            json!({
                "$": "switch",
                "input": canonical_node(&switch.input),
                "cases": cases.collect::<Vec<_>>(),
            })
        }
        Kind::Call(call) => json!({
            "$": "call",
            "name": &*call.name,
            "args": canonical_nodes(&call.arguments),
        }),
        Kind::Builder { argument, widget } => json!({
            "$": "builder",
            "arg": &**argument,
            "widget": canonical_node(widget),
        }),
        Kind::Args(parts) => json!({ "$": "argsRef", "parts": canonical_parts(parts) }),
        Kind::Data(parts) => json!({ "$": "dataRef", "parts": canonical_parts(parts) }),
        Kind::Theme(parts) => json!({ "$": "themeRef", "parts": canonical_parts(parts) }),
        Kind::Media(parts) => json!({ "$": "mediaRef", "parts": canonical_parts(parts) }),
        Kind::Event(parts) => json!({ "$": "eventRef", "parts": canonical_parts(parts) }),
        Kind::State(parts) => json!({ "$": "stateRef", "parts": canonical_parts(parts) }),
        Kind::Symbol { symbol, parts } => json!({
            "$": "symbolRef",
            "symbol": &**symbol,
            "parts": canonical_parts(parts),
        }),
        Kind::BuilderArg { argument, parts } => json!({
            "$": "builderArgRef",
            "arg": &**argument,
            "parts": canonical_parts(parts),
        }),
        Kind::LoopVar { depth, parts } => json!({
            "$": "loopRef",
            "loop": depth,
            "parts": canonical_parts(parts),
        }),
        Kind::EventHandler { name, arguments } => json!({
            "$": "event",
            "name": &**name,
            "args": canonical_nodes(arguments),
        }),
        Kind::SetState { parts, value } => json!({
            "$": "setState",
            "target": { "$": "stateRef", "parts": canonical_parts(parts) },
            "value": canonical_node(value),
        }),
    }
}

/// The canonical form of a plain value.
pub fn canonical_value(value: &Value) -> Json {
    match value {
        Value::Missing => json!({ "$": "missing" }),
        Value::Bool(b) => json!(b),
        Value::Int(i) => json!({ "$": "int", "value": i }),
        Value::Double(d) => canonical_double(*d),
        Value::Str(s) => json!(&**s),
        Value::List(items) => items.iter().map(canonical_value).collect(),
        Value::Map(map) => object(map, canonical_value),
        Value::Special(_) => panic!("a special value has no canonical form"),
    }
}

/// JSON has no infinity or NaN: their value is their name, so that they are not `null`.
fn canonical_double(d: f64) -> Json {
    if d.is_finite() {
        json!({ "$": "double", "value": d })
    } else {
        json!({ "$": "double", "value": d.to_string() })
    }
}

fn canonical_nodes(map: &Map<NodeRef>) -> Json {
    object(map, |node| canonical_node(node))
}

fn object<V>(map: &Map<V>, convert: impl Fn(&V) -> Json) -> Json {
    Json::Object(
        map.iter()
            .map(|(key, value)| (key.to_string(), convert(value)))
            .collect(),
    )
}

fn canonical_parts(parts: &[Part]) -> Json {
    parts
        .iter()
        .map(|part| match part {
            Part::Key(key) => json!(&**key),
            Part::Index(index) => json!(index),
        })
        .collect()
}
