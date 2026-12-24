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

//! Runs Craft's own conformance suites against this engine. The suites in `conformance/` are
//! copies of those in github.com/a2ui-project/labs, which the Dart engine passes as well.

mod common;

use std::collections::HashMap;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::Arc;

use craft_core::binary::{decode_data, decode_library, encode_data, encode_library, BlobError};
use craft_core::functions::{ArgType, Function, FunctionError};
use craft_core::limits::Limits;
use craft_core::map::Map;
use craft_core::media::Media;
use craft_core::model::{Kind, Library, LibraryName, NodeRef, Part};
use craft_core::registry::{
    Availability, CallKind, Dependencies, Registry, Requirement, Resolution,
};
use craft_core::runtime::{
    evaluate, is_runnable, Expansion, FireError, Handler, HostEvent, Payload, Runtime, Scope,
    Special, Tree,
};
use craft_core::text::{parse_data, parse_library};
use craft_core::value::Value;
use serde_json::{json, Map as JsonMap, Value as Json};

use common::*;

/// Cases that this engine doesn't pass, each with the reason.
const SKIPPED: &[(&str, &str)] = &[
    ("unpaired_surrogate_is_rejected", NO_SURROGATES),
    ("results_are_checked_as_they_are_built", NO_SURROGATES),
    ("split_into_code_points", NO_SURROGATES),
    ("regex_rejects_what_is_not_in_the_dialect", NO_SURROGATES),
    ("regex_empty_classes", NO_SURROGATES),
    ("regex_negated_sets_match_lone_surrogates", NO_SURROGATES),
];

const NO_SURROGATES: &str = "It writes half of a UTF-16 pair, such as \\uD800. Strings in this \
    engine are always valid Unicode, so the parser rejects that.";

/// Suites that this engine doesn't run, each with the reason.
const SKIPPED_SUITES: &[(&str, &str)] = &[(
    "craft_a2ui_integration.yaml",
    "The mapping between A2UI messages and templates isn't part of this prototype.",
)];

type Object = JsonMap<String, Json>;

#[test]
fn binary_format() {
    run("craft_binary_format.yaml");
}

#[test]
fn functions() {
    run("craft_functions.yaml");
}

#[test]
fn language_extensions() {
    run("craft_language_extensions.yaml");
}

#[test]
fn libraries_and_names() {
    run("craft_libraries_and_names.yaml");
}

#[test]
fn limits() {
    run("craft_limits.yaml");
}

#[test]
fn media_context() {
    run("craft_media_context.yaml");
}

#[test]
fn runtime() {
    run("craft_runtime.yaml");
}

#[test]
fn template_registry() {
    run("craft_template_registry.yaml");
}

#[test]
fn text_format() {
    run("craft_text_format.yaml");
}

#[test]
fn every_suite_runs_or_is_skipped() {
    let source = include_str!("conformance.rs");
    for suite in suites() {
        let is_run = source.contains(&format!("run(\"{suite}\")"));
        let is_skipped = SKIPPED_SUITES.iter().any(|(name, _)| *name == suite);
        assert!(is_run != is_skipped, "{suite}");
    }
}

fn run(suite: &str) {
    let cases = load_suite(suite);
    let mut failures = Vec::new();
    let mut skipped = 0;
    for case in &cases {
        let case = case.as_object().unwrap();
        let name = case["name"].as_str().unwrap();
        if let Some((_, reason)) = SKIPPED.iter().find(|(n, _)| *n == name) {
            println!("skipped {name}: {reason}");
            skipped += 1;
            continue;
        }
        let result = catch_unwind(AssertUnwindSafe(|| run_case(case)));
        if let Err(panic) = result {
            let message = panic
                .downcast_ref::<String>()
                .cloned()
                .or_else(|| panic.downcast_ref::<&str>().map(|s| (*s).to_owned()));
            failures.push(format!("{name}: {}", message.unwrap_or_default()));
        }
    }
    println!(
        "{suite}: {} passed, {skipped} skipped",
        cases.len() - skipped - failures.len()
    );
    assert!(
        failures.is_empty(),
        "{} of {} cases failed:\n\n{}",
        failures.len(),
        cases.len(),
        failures.join("\n\n")
    );
}

fn run_case(case: &Object) {
    let action = text(case, "action");
    match action {
        "parse_library" | "parse_data" => {
            for source in variants(case, "source", "sources") {
                parse(case, source, action == "parse_library");
            }
        }
        "evaluate" | "classify" => {
            let expressions = variants(case, "expression", "expressions");
            if expressions.is_empty() {
                evaluate_case(case, None, action == "classify");
            }
            for expression in expressions {
                evaluate_case(case, Some(expression), action == "classify");
            }
        }
        "decode_library" | "decode_data" => decode(case, action == "decode_library"),
        "encode_library" | "encode_data" => encode(case, action == "encode_library"),
        "resolve_names" => resolve_names(case),
        "parse_limits" => parse_limits(case),
        "check_limits" => check_limits(case),
        "media_map" => {
            let media = media(case.get("media"), case.get("size")).unwrap().unwrap();
            assert_json(&plain(&media.to_value()), &case["expect"]["map"], "map");
        }
        "media_sizes" => media_sizes(case),
        "evaluate_media" => evaluate_media(case),
        "expand_template" => expand_template(case),
        "update_registry" => update_registry(case),
        _ => panic!("unknown action {action}"),
    }
}

// Reading cases.

fn text<'a>(object: &'a Object, key: &str) -> &'a str {
    object[key]
        .as_str()
        .unwrap_or_else(|| panic!("{key} is not a string"))
}

fn variants<'a>(case: &'a Object, one: &str, many: &str) -> Vec<&'a str> {
    match (case.get(one), case.get(many)) {
        (Some(one), _) => vec![one.as_str().unwrap()],
        (_, Some(many)) => strings(Some(many)),
        _ => Vec::new(),
    }
}

fn strings(list: Option<&Json>) -> Vec<&str> {
    let list = list.and_then(Json::as_array).into_iter().flatten();
    list.map(|s| s.as_str().unwrap()).collect()
}

fn entries(object: Option<&Json>) -> impl Iterator<Item = (&str, &Json)> {
    let entries = object.and_then(Json::as_object).into_iter().flatten();
    entries.map(|(name, value)| (name.as_str(), value))
}

fn assert_json(actual: &Json, expected: &Json, what: &str) {
    assert!(
        canonical_equals(actual, expected),
        "{what}:\n  actual   {actual}\n  expected {expected}"
    );
}

fn plain(value: &Value) -> Json {
    let mut out = String::new();
    craft_core::json::write(value, &mut out);
    serde_json::from_str(&out).unwrap()
}

fn library(source: &str) -> Library {
    parse_library(source, &Limits::default()).unwrap_or_else(|e| panic!("{e}\n{source}"))
}

fn data(source: Option<&Json>) -> Value {
    match source.and_then(Json::as_str) {
        Some(source) => parse_data(source, &Limits::default()).unwrap(),
        None => Value::Missing,
    }
}

fn entries_of(value: Value) -> Map<Value> {
    match value {
        Value::Map(map) => (*map).clone(),
        _ => Map::new(),
    }
}

fn case_limits(case: &Object) -> Limits {
    limits_from(case.get("limits")).unwrap()
}

fn limits_from(source: Option<&Json>) -> Result<Limits, String> {
    let mut limits = Limits::default();
    for (name, value) in entries(source) {
        let value = value.as_i64().ok_or(format!("{name} is not an integer"))?;
        limits.set(name, value)?;
    }
    Ok(limits)
}

fn unhex(hex: &str) -> Vec<u8> {
    let lines = hex.lines().map(|line| line.split('#').next().unwrap());
    lines
        .flat_map(str::split_whitespace)
        .map(|byte| u8::from_str_radix(byte, 16).unwrap())
        .collect()
}

fn media(media: Option<&Json>, size: Option<&Json>) -> Result<Option<Media>, String> {
    let platform = |m: &Json| m["platform"].as_str().map(str::to_owned);
    let reduced = |m: &Json| m["reducedMotion"].as_bool().unwrap_or(false);
    // YAML's .nan and .inf have no JSON form, so they are strings.
    let number = |n: &Json| {
        n.as_f64()
            .unwrap_or_else(|| n.as_str().unwrap().parse().unwrap())
    };
    if let Some(size) = size.filter(|s| s.is_object()) {
        let (width, height) = (number(&size["width"]), number(&size["height"]));
        return Media::from_size(width, height, platform(size).as_deref(), reduced(size)).map(Some);
    }
    let Some(media) = media.filter(|m| m.is_object()) else {
        return Ok(None);
    };
    let class = |name: &str| media[name].as_str().unwrap();
    Media::from_classes(
        class("width"),
        class("height"),
        class("orientation"),
        platform(media).as_deref(),
        reduced(media),
    )
    .map(Some)
}

// Text and binary formats.

fn parse(case: &Object, source: &str, is_library: bool) {
    let expected = &case["expect"];
    let limits = Limits::default();
    let parsed = if is_library {
        parse_library(source, &limits).map(|l| canonical_library(&l))
    } else {
        parse_data(source, &limits).map(|d| canonical_value(&d))
    };
    match (parsed, expected.get("error")) {
        (Err(error), Some(at)) => {
            for (key, actual) in [("line", error.line), ("column", error.column)] {
                if let Some(expected) = at.get(key) {
                    assert_eq!(json!(actual), *expected, "{key} of: {error}\n{source}");
                }
            }
        }
        (Err(error), None) => panic!("{error}\n{source}"),
        (Ok(actual), Some(_)) => panic!("parsed, but must fail: {source}\n{actual}"),
        (Ok(actual), None) => {
            let kind = if is_library { "library" } else { "data" };
            assert_json(&actual, &expected[kind], source);
        }
    }
    if case.get("binary_round_trip") == Some(&json!(true)) {
        let blob = encode_library(&library(source)).unwrap();
        let decoded = canonical_library(&decode_library(&blob, &limits).unwrap());
        assert_json(&decoded, &expected["library"], "binary round trip");
    }
}

fn decode_any(blob: &[u8], is_library: bool, limits: &Limits) -> Result<Json, BlobError> {
    if is_library {
        decode_library(blob, limits).map(|l| canonical_library(&l))
    } else {
        decode_data(blob, limits).map(|d| canonical_value(&d))
    }
}

fn parse_any(source: &str, is_library: bool) -> Json {
    if is_library {
        canonical_library(&library(source))
    } else {
        canonical_value(&parse_data(source, &Limits::default()).unwrap())
    }
}

fn decode(case: &Object, is_library: bool) {
    let expected = &case["expect"];
    let result = decode_any(&unhex(text(case, "hex")), is_library, &Limits::default());
    if let Some(error) = expected.get("error") {
        let actual = result.expect_err("must fail");
        assert_eq!(json!(actual.kind.name()), error["kind"], "{actual}");
        for (key, value) in [
            ("offset", json!(actual.offset)),
            ("version", json!(actual.version)),
            ("tag", json!(actual.tag)),
        ] {
            assert_eq!(
                &value,
                error.get(key).unwrap_or(&Json::Null),
                "{key}: {actual}"
            );
        }
    } else {
        let expected = match expected.get("source") {
            Some(source) => parse_any(source.as_str().unwrap(), is_library),
            None => expected[if is_library { "library" } else { "data" }].clone(),
        };
        assert_json(&result.unwrap(), &expected, "decoded");
    }
}

fn encode(case: &Object, is_library: bool) {
    let source = text(case, "source");
    let expected = &case["expect"];
    let limits = Limits::default();
    let blob = if is_library {
        encode_library(&library(source))
    } else {
        encode_data(&parse_data(source, &limits).unwrap())
    };
    if expected.get("error").is_some() {
        assert!(blob.is_err());
        return;
    }
    let bytes = unhex(expected["hex"].as_str().unwrap());
    assert_eq!(blob.unwrap(), bytes, "bytes");
    let kind = if is_library { "library" } else { "data" };
    let decoded = match expected.get("decoded") {
        Some(decoded) => decoded[kind].clone(),
        None => parse_any(source, is_library),
    };
    let actual = decode_any(&bytes, is_library, &limits).unwrap();
    assert_json(&actual, &decoded, "round trip");
    let again = if is_library {
        encode_library(&decode_library(&bytes, &limits).unwrap())
    } else {
        encode_data(&decode_data(&bytes, &limits).unwrap())
    };
    assert_eq!(again.unwrap(), bytes, "encoding the decoded blob");
}

// Names, functions and media.

/// Primitives as `{core: {Text: metadata}}` or `{core: [Text]}`.
fn primitives(source: &Json) -> Map<Value> {
    match source {
        Json::Array(_) => {
            let names = strings(Some(source));
            let empty = || Value::map(Map::new());
            names.into_iter().map(|n| (n.into(), empty())).collect()
        }
        _ => entries(Some(source))
            .map(|(name, meta)| (name.into(), host_value(meta)))
            .collect(),
    }
}

fn host_value(json: &Json) -> Value {
    match json {
        Json::Null => Value::map(Map::new()),
        _ => craft_core::json::parse(&json.to_string()).unwrap(),
    }
}

fn resolution(resolution: &Resolution) -> Json {
    match resolution {
        Ok(found) => json!({
            "library": found.name.library.to_string(),
            "name": &*found.name.widget,
            "kind": if found.declaration.is_none() { "primitive" } else { "template" },
        }),
        Err(reason) => json!({ "error": reason.name() }),
    }
}

fn resolve_names(case: &Object) {
    let mut registry = Registry::default();
    for (name, source) in entries(case.get("libraries")) {
        let library = library(source.as_str().unwrap());
        registry
            .set_library(LibraryName::new(name), library)
            .unwrap();
    }
    for (name, widgets) in entries(case.get("primitives")) {
        registry.set_primitives(LibraryName::new(name), primitives(widgets));
    }
    for query in case["queries"].as_array().unwrap() {
        let get = |key: &str| query.get(key).and_then(Json::as_str).unwrap_or("");
        let (from, name) = (LibraryName::new(get("from")), get("name"));
        let functions = strings(query.get("functions"));
        let actual = match get("query") {
            "resolve" => {
                let excluding = query.get("excluding").and_then(Json::as_str);
                resolution(&registry.resolve(&from, name, excluding))
            }
            "resolveImported" => resolution(&registry.resolve_imported(&from, name)),
            "catalogComponent" => {
                let catalog = LibraryName::new(get("catalog"));
                resolution(&registry.resolve_component(&catalog, name))
            }
            "functionKey" => {
                let key = registry.function_key(&from, name, &|k| functions.contains(&k));
                json!({ "key": key.as_deref() })
            }
            "visibleFunctions" => {
                let visible = registry.visible_functions(&from, &functions);
                let visible = visible.iter();
                Json::Object(visible.map(|(k, v)| (k.to_string(), json!(&**v))).collect())
            }
            "visibleNames" => {
                let visible = registry.visible_names(&from);
                let visible = visible.iter();
                Json::Object(
                    visible
                        .map(|(k, v)| (k.to_string(), resolution(v)))
                        .collect(),
                )
            }
            other => panic!("unknown query {other}"),
        };
        assert_eq!(actual, query["expect"], "{query}");
    }
}

fn call_kind(kind: &CallKind) -> Json {
    match kind {
        CallKind::Absent => json!("absent"),
        CallKind::HandlerCall => json!("handler"),
        CallKind::Widget(widget) => json!({ "widget": widget.name.to_string() }),
        CallKind::Function(function) => json!({ "function": &*function.key }),
        CallKind::Unknown => json!("unknown"),
    }
}

fn check_value(result: Result<Value, FireError>, expected: &Json, what: &str) {
    match (result, expected.get("error")) {
        (Err(error), Some(kind)) => assert_eq!(error.kind.name(), kind, "{what}: {error:?}"),
        (Err(error), None) => panic!("{what}: {error:?}"),
        (Ok(value), Some(kind)) => panic!("{what}: gave {value:?}, but expected {kind}"),
        (Ok(value), None) => assert_json(&canonical_value(&value), &expected["value"], what),
    }
}

fn add_test_functions(registry: &mut Registry) {
    use ArgType::*;
    let kinds = [
        ("n", Number),
        ("s", String),
        ("b", Boolean),
        ("l", List),
        ("x", Any),
    ];
    let functions = [
        (
            "echo",
            Function::new(&[("value", Any)], |a, _| {
                Ok(a.get("value").unwrap().clone())
            }),
        ),
        (
            "kinds",
            Function::new(&kinds, |a, _| Ok(Value::map(a.clone()))),
        ),
        (
            "fail",
            Function::new(&[("n", Number)], |_, _| {
                Err(FunctionError::Failed("fails".into()))
            }),
        ),
        // In Dart a function can return an object that is no value. Here it can only return one
        // of the runtime's own.
        (
            "bad",
            Function::new(&[("nested", Boolean)], |a, _| {
                let bad = Special::host_handler("x");
                Ok(match a.get("nested") {
                    Some(Value::Bool(true)) => Value::list(vec![Value::Int(1), bad]),
                    _ => bad,
                })
            }),
        ),
        ("nothing", Function::new(&[], |_, _| Ok(Value::Missing))),
        (
            "nulls",
            Function::new(&[], |_, _| {
                let map = [("a".into(), Value::Missing)].into_iter().collect();
                Ok(Value::list(vec![Value::Missing, Value::map(map)]))
            }),
        ),
        (
            "Badge",
            Function::new(&[("value", Any)], |_, _| Ok(Value::str("function"))),
        ),
    ];
    let functions = functions.into_iter().map(|(n, f)| (n.into(), f)).collect();
    registry
        .set_functions(LibraryName::new("fmt"), functions)
        .unwrap();
}

fn argument(node: &NodeRef, name: &str) -> NodeRef {
    match &node.kind {
        Kind::Call(call) => call.arguments.get(name).unwrap().clone(),
        _ => panic!("the root is not a call"),
    }
}

fn evaluate_case(case: &Object, expression: Option<&str>, classify: bool) {
    let source = match (case.get("source"), expression) {
        (Some(source), _) => source.as_str().unwrap().to_owned(),
        (None, Some(expression)) => {
            let core = if case.get("core") == Some(&json!(false)) {
                None
            } else {
                Some("core")
            };
            let imports = core.into_iter().chain(strings(case.get("imports")));
            let imports: String = imports.map(|i| format!("import {i};\n")).collect();
            format!("{imports}widget test = Result(value: {expression});")
        }
        _ => panic!("no source"),
    };
    let name = case
        .get("library_name")
        .map_or("test", |n| n.as_str().unwrap());
    let name = LibraryName::new(name);
    let parsed = library(&source);
    let mut registry = Registry::default();
    let default = json!({ "core": ["Text", "Column"], "fmt": ["Badge"] });
    for (library, widgets) in entries(case.get("primitives").or(Some(&default))) {
        registry.set_primitives(LibraryName::new(library), primitives(widgets));
    }
    add_test_functions(&mut registry);
    let declaration = case
        .get("declaration")
        .map_or("test", |d| d.as_str().unwrap());
    let root = &parsed
        .widgets
        .iter()
        .find(|w| &*w.name == declaration)
        .unwrap()
        .root;
    let node = match case.get("evaluate") {
        Some(_) => root.clone(),
        None => argument(root, "value"),
    };
    registry.set_library(name.clone(), parsed).unwrap();
    if classify {
        let Kind::Call(call) = &node.kind else {
            panic!("not a call");
        };
        let kind = registry.classify(&call.name, &name, Some(declaration));
        assert_eq!(call_kind(&kind), case["expect"]["classify"]);
        return;
    }
    let scope = Scope {
        declaration: Some(declaration.into()),
        arguments: entries_of(data(case.get("args"))),
        data: data(case.get("data")),
        state: data(case.get("state")),
        media: None,
    };
    check_value(
        evaluate(registry, &node, &name, scope),
        &case["expect"],
        &source,
    );
}

fn media_sizes(case: &Object) {
    let expected = &case["expect"];
    for (i, size) in case["sizes"].as_array().unwrap().iter().enumerate() {
        let size = json!({
            "width": size[0],
            "height": size[1],
            "platform": case.get("platform"),
            "reducedMotion": case.get("reducedMotion"),
        });
        match (media(None, Some(&size)), expected.get("maps")) {
            (Ok(media), Some(maps)) => {
                assert_json(&plain(&media.unwrap().to_value()), &maps[i], "map");
            }
            (Err(_), None) => {}
            (result, _) => panic!("{size}: {result:?}"),
        }
    }
}

fn evaluate_media(case: &Object) {
    let has_core = case.get("core") != Some(&json!(false));
    let import = if has_core { "import core;\n" } else { "" };
    let source = format!(
        "{import}widget test = Result(value: {});",
        text(case, "expression")
    );
    let parsed = library(&source);
    let node = argument(&parsed.widgets[0].root, "value");
    let mut registry = Registry::default();
    registry.set_primitives(LibraryName::core(), primitives(&json!(["Text"])));
    let name = LibraryName::new("test");
    registry.set_library(name.clone(), parsed).unwrap();
    let scope = Scope {
        declaration: Some("test".into()),
        media: media(case.get("media"), case.get("size")).unwrap(),
        ..Scope::default()
    };
    check_value(
        evaluate(registry, &node, &name, scope),
        &case["expect"],
        &source,
    );
}

// Limits.

fn parse_limits(case: &Object) {
    for invalid in case
        .get("invalid")
        .and_then(Json::as_array)
        .into_iter()
        .flatten()
    {
        assert!(limits_from(Some(invalid)).is_err(), "{invalid}");
    }
    let limits = limits_from(case.get("limits_json")).unwrap();
    let expected = limits_from(case["expect"].get("json")).unwrap();
    assert_eq!(format!("{limits:?}"), format!("{expected:?}"));
}

/// The name of the limit or error that `input` runs into, and where.
fn beyond_limit(case: &Object, input: &Json, limits: &Limits) -> Option<(String, Json)> {
    let source = input.get("source").or(input.get("hex")).unwrap_or(input);
    let source = source.as_str().unwrap();
    match text(case, "input") {
        kind @ ("parse_library" | "parse_data") => {
            let error = if kind == "parse_library" {
                parse_library(source, limits).err()?
            } else {
                parse_data(source, limits).err()?
            };
            let limit = error.limit.map_or("none", |l| l.name());
            Some((limit.to_owned(), json!({ "line": error.line })))
        }
        kind @ ("decode_library" | "decode_data") => {
            let bytes = unhex(source);
            let error = decode_any(&bytes, kind == "decode_library", limits).err()?;
            assert_eq!(error.kind.name(), "limitExceeded", "{error}");
            let limit = error.limit.map_or("none", |l| l.name());
            Some((limit.to_owned(), json!({ "offset": error.offset })))
        }
        "register" => {
            let mut registry = Registry::new(limits.clone());
            let result = registry.set_library(LibraryName::new("main"), library(source));
            match result.err()? {
                craft_core::limits::LibraryError::Limit(e) => {
                    Some((e.limit.name().to_owned(), json!({})))
                }
                error => panic!("{error}"),
            }
        }
        "evaluate" => {
            let parsed = library(&format!("widget test = Result(value: {source});"));
            let node = argument(&parsed.widgets[0].root, "value");
            let scope = Scope {
                data: data(case.get("data")),
                ..Scope::default()
            };
            let registry = Registry::new(limits.clone());
            let result = evaluate(registry, &node, &LibraryName::new("test"), scope);
            Some((result.err()?.kind.name().to_owned(), json!({})))
        }
        other => panic!("unknown input {other}"),
    }
}

fn check_limits(case: &Object) {
    let limits = case_limits(case);
    let list = |key: &str| case.get(key).and_then(Json::as_array).into_iter().flatten();
    for within in list("within") {
        let error = beyond_limit(case, within, &limits);
        assert!(error.is_none(), "within: {within}: {error:?}");
    }
    let expected = &case["expect"];
    let expected = expected.get("limit").or(expected.get("error")).unwrap();
    for beyond in list("beyond") {
        let (limit, at) = beyond_limit(case, beyond, &limits)
            .unwrap_or_else(|| panic!("beyond, but accepted: {beyond}"));
        assert_eq!(json!(limit), *expected, "{beyond}");
        for (key, value) in at.as_object().unwrap() {
            if let Some(expected) = beyond.get(key) {
                assert_eq!(value, expected, "{key} of {beyond}");
            }
        }
    }
}

// Expansion.

struct Engine {
    registry: Registry,
    runtime: Runtime,
    current: Option<Expansion>,
    previous: Option<Expansion>,
    builds: HashMap<String, Expansion>,
}

fn register(registry: &mut Registry, libraries: Option<&Json>) {
    for (name, source) in entries(libraries) {
        let library = library(source.as_str().unwrap());
        registry
            .set_library(LibraryName::new(name), library)
            .unwrap();
    }
}

fn host_arguments(step: &Object) -> Map<Value> {
    let mut arguments = entries_of(data(step.get("args")));
    for (name, id) in entries(step.get("host_handlers")) {
        arguments.insert(name.into(), Special::host_handler(id.as_str().unwrap()));
    }
    for (name, ids) in entries(step.get("host_widgets")) {
        let widget = match ids {
            Json::String(id) => Special::host_widget(id),
            _ => Value::list(
                strings(Some(ids))
                    .into_iter()
                    .map(Special::host_widget)
                    .collect(),
            ),
        };
        arguments.insert(name.into(), widget);
    }
    arguments
}

fn expand_template(case: &Object) {
    let mut registry = Registry::new(case_limits(case));
    let default = json!({
        "core": { "Column": null, "Row": null, "Text": null, "Button": null, "Box": null, "List": null }
    });
    for (name, widgets) in entries(case.get("primitives").or(Some(&default))) {
        registry.set_primitives(LibraryName::new(name), primitives(widgets));
    }
    let fail = Function::new(&[], |_, _| {
        Err(FunctionError::Failed("fmt::fail always fails".into()))
    });
    registry
        .add_function(LibraryName::new("fmt"), "fail", fail)
        .unwrap();
    register(&mut registry, case.get("libraries"));
    let root = case.get("root");
    let root = |key: &str| root.and_then(|r| r.get(key)).and_then(Json::as_str);
    let library = LibraryName::new(root("library").unwrap_or("main"));
    let mut runtime = Runtime::new(registry.clone(), library, root("widget").unwrap_or("root"));
    runtime.set_arguments(host_arguments(case));
    runtime.set_data(match case.get("data_json") {
        Some(Json::Null) => Value::Missing,
        Some(json) => host_value(json),
        None => data(case.get("data")),
    });
    runtime.set_media(media(case.get("media"), case.get("size")).unwrap());
    let mut engine = Engine {
        registry,
        runtime,
        current: None,
        previous: None,
        builds: HashMap::new(),
    };
    engine.check_root(&case["expect"], "initial expansion");
    let steps = case.get("steps").and_then(Json::as_array);
    for (i, step) in steps.into_iter().flatten().enumerate() {
        engine.step(step.as_object().unwrap(), &format!("step {}", i + 1));
    }
}

impl Engine {
    fn step(&mut self, step: &Object, label: &str) {
        let expected = &step["expect"];
        let path = |key: &str| step[key].as_array().unwrap().as_slice();
        let mut notified = true;
        if step.contains_key("fire") {
            let from = if step.get("in") == Some(&json!("previous")) {
                &self.previous
            } else {
                &self.current
            };
            let handler = self.at(path("fire"), from.as_ref().unwrap());
            let handler = tree_value(&handler);
            let arguments = entries_of(data(step.get("event_args")));
            let fired = self.runtime.fire(&handler, arguments);
            notified = fired.state_changed;
            let events: Json = fired.events.iter().map(event).collect();
            let none = json!([]);
            let expected_events = expected.get("events").unwrap_or(&none);
            assert_json(&events, expected_events, &format!("{label}: events"));
            let errors: Json = fired.errors.iter().map(|e| json!(e.kind.name())).collect();
            let expected_errors = expected.get("fire_errors").unwrap_or(&none);
            assert_eq!(&errors, expected_errors, "{label}: {:?}", fired.errors);
        } else if step.contains_key("build") {
            let current = self.current.as_ref().unwrap();
            let Tree::Builder(builder) = self.at(path("build"), current) else {
                panic!("{label}: not a builder");
            };
            let key = &step["key"];
            let item = data(step.get("arg"));
            let output = self.runtime.expand_builder(&builder, part(key), item);
            check_expansion(&output, expected, label);
            self.builds.insert(build_key(&builder.path, key), output);
            return;
        } else if step.contains_key("runnable") {
            let value = self.at(path("runnable"), self.current.as_ref().unwrap());
            assert_eq!(
                json!(is_runnable(&tree_value(&value))),
                expected["runnable"]
            );
            return;
        } else if step.contains_key("data") {
            self.runtime.set_data(data(step.get("data")));
        } else if step.contains_key("args") {
            self.runtime.set_arguments(host_arguments(step));
        } else if step.contains_key("register") {
            register(&mut self.registry, step.get("register"));
            self.runtime.set_registry(self.registry.clone());
        } else {
            let media = media(step.get("media"), step.get("size")).unwrap();
            notified = self.runtime.set_media(media);
        }
        if let Some(expected) = expected.get("notified") {
            assert_eq!(json!(notified), *expected, "{label}: notified");
        }
        self.check_root(expected, label);
    }

    fn check_root(&mut self, expected: &Json, label: &str) {
        self.previous = self.current.take();
        let expansion = self.runtime.expand();
        check_expansion(&expansion, expected, label);
        self.current = Some(expansion);
    }

    fn at(&self, path: &[Json], from: &Expansion) -> Tree {
        let mut current = from.root.clone();
        for step in path {
            let next = match &current {
                Tree::Widget(widget) => widget.arguments.get(step.as_str().unwrap()).cloned(),
                Tree::List(items) => items.get(index(step)).cloned(),
                Tree::Map(map) => map.get(step.as_str().unwrap()).cloned(),
                Tree::Builder(builder) => {
                    let build = self.builds.get(&build_key(&builder.path, step));
                    build.map(|e| e.root.clone())
                }
                Tree::Value(Value::List(items)) => items.get(index(step)).cloned().map(Tree::Value),
                Tree::Value(Value::Map(map)) => {
                    map.get(step.as_str().unwrap()).cloned().map(Tree::Value)
                }
                _ => None,
            };
            current = next.unwrap_or_else(|| panic!("nothing at {path:?}"));
        }
        current
    }
}

fn index(step: &Json) -> usize {
    step.as_u64().unwrap() as usize
}

fn part(key: &Json) -> Part {
    match key {
        Json::String(key) => Part::Key(key.as_str().into()),
        _ => Part::Index(key.as_i64().unwrap()),
    }
}

fn build_key(path: &[Part], key: &Json) -> String {
    format!("{path:?} {key}")
}

/// The value that a handler in the tree stands for, or a list of them.
fn tree_value(tree: &Tree) -> Value {
    match tree {
        Tree::Handler(value) | Tree::Value(value) => value.clone(),
        Tree::List(items) => Value::list(items.iter().map(tree_value).collect()),
        _ => Value::Missing,
    }
}

fn event(event: &HostEvent) -> Json {
    match event {
        HostEvent::Template { name, arguments } => json!({
            "event": &**name,
            "args": canonical_value(&Value::map(arguments.clone())),
        }),
        HostEvent::Handler { id, arguments } => json!({
            "hostHandler": &**id,
            "args": canonical_value(&Value::map(arguments.clone())),
        }),
    }
}

fn path_json(path: &[Part]) -> Json {
    path.iter()
        .map(|part| match part {
            Part::Key(key) => json!(&**key),
            Part::Index(i) => json!(i),
        })
        .collect()
}

fn canonical_tree(tree: &Tree) -> Json {
    match tree {
        Tree::Widget(widget) => json!({
            "$": "widget",
            "name": widget.name.to_string(),
            "args": Json::Object(
                widget.arguments.iter().map(|(k, v)| (k.to_string(), canonical_tree(v))).collect(),
            ),
        }),
        Tree::HostWidget(id) => json!({ "$": "hostWidget", "id": &**id }),
        Tree::Error(error) => json!({ "$": "error", "kind": error.kind.name() }),
        Tree::Builder(_) => json!({ "$": "builder" }),
        Tree::List(items) => items.iter().map(canonical_tree).collect(),
        Tree::Map(map) => Json::Object(
            map.iter()
                .map(|(k, v)| (k.to_string(), canonical_tree(v)))
                .collect(),
        ),
        Tree::Handler(value) | Tree::Value(value) => canonical_special(value),
    }
}

fn canonical_special(value: &Value) -> Json {
    let special = match value {
        Value::Special(special) => special,
        Value::List(items) => return items.iter().map(canonical_special).collect(),
        _ => return canonical_value(value),
    };
    let payload = |payload: &Payload| match payload {
        Payload::Ready(value) => canonical_value(value),
        Payload::AtFire(_) => json!({ "$": "fireTime" }),
    };
    match &**special {
        Special::HostHandler(id) => json!({ "$": "hostHandler", "id": &**id }),
        Special::HostWidget(id) => json!({ "$": "hostWidget", "id": &**id }),
        Special::Handler(Handler::Event { name, arguments }) => json!({
            "$": "event",
            "name": &**name,
            "args": payload(arguments),
        }),
        Special::Handler(Handler::SetState {
            owner,
            parts,
            value,
        }) => json!({
            "$": "setState",
            "state": { "at": path_json(&owner.path), "widget": owner.widget.to_string() },
            "parts": path_json(parts),
            "value": payload(value),
        }),
        Special::Handler(Handler::Sealed(_)) => unreachable!("no case has a library with limits"),
        Special::Handler(Handler::Call { handler, arguments }) => json!({
            "$": "call",
            "handler": canonical_special(handler),
            "args": payload(arguments),
        }),
        Special::Widget(_) | Special::Builder(_) => panic!("not expanded"),
    }
}

fn check_expansion(expansion: &Expansion, expected: &Json, label: &str) {
    if let Some(tree) = expected.get("tree") {
        assert_json(
            &canonical_tree(&expansion.root),
            tree,
            &format!("{label}: tree"),
        );
    }
    let states = expansion.states.iter().map(|state| {
        json!({
            "at": path_json(&state.owner.path),
            "widget": state.owner.widget.to_string(),
            "value": canonical_value(&state.value),
        })
    });
    let none = json!([]);
    let expected_states = expected.get("states").unwrap_or(&none);
    assert_json(
        &states.collect(),
        expected_states,
        &format!("{label}: states"),
    );
    let expected = expected.get("errors").unwrap_or(&none).as_array().unwrap();
    let summary: Vec<String> = expansion.errors.iter().map(|e| e.to_string()).collect();
    assert_eq!(
        expansion.errors.len(),
        expected.len(),
        "{label}: errors {summary:?}"
    );
    for (actual, expected) in expansion.errors.iter().zip(expected) {
        assert_eq!(path_json(&actual.path), expected["at"], "{label}: {actual}");
        assert_eq!(
            json!(actual.kind.name()),
            expected["kind"],
            "{label}: {actual}"
        );
        if let Some(template) = expected.get("template") {
            let actual = actual.template.as_ref().map(|t| t.to_string());
            assert_eq!(json!(actual), *template, "{label}: template");
        }
        if let Some(line) = expected.get("line") {
            let actual = actual.position.map(|p| p.line);
            assert_eq!(json!(actual), *line, "{label}: line");
        }
    }
}

// The registry.

fn update_registry(case: &Object) {
    let mut registry = Registry::default();
    let mut roots: HashMap<(String, String), NodeRef> = HashMap::new();
    let changes = case.get("changes").and_then(Json::as_array);
    for step in [&case["register"]]
        .into_iter()
        .chain(changes.into_iter().flatten())
    {
        registry_step(&mut registry, step, &mut roots);
    }
}

fn registry_step(
    registry: &mut Registry,
    step: &Json,
    roots: &mut HashMap<(String, String), NodeRef>,
) {
    // This engine has no listeners: a call that changed something says so instead.
    let mut results: Vec<Result<bool, String>> = Vec::new();
    for (name, widgets) in entries(step.get("primitives")) {
        registry.set_primitives(LibraryName::new(name), primitives(widgets));
        results.push(Ok(true));
    }
    for (name, functions) in entries(step.get("functions")) {
        let functions = entries(Some(functions)).map(|(name, parameters)| {
            let parameters: Vec<_> = entries(Some(parameters))
                .map(|(n, kind)| (n, arg_type(kind.as_str().unwrap())))
                .collect();
            let function = Function::new(&parameters, |_, _| Ok(Value::Missing));
            (name.into(), function)
        });
        let result = registry.set_functions(LibraryName::new(name), functions.collect());
        results.push(result.map(|()| true).map_err(|e| e.to_string()));
    }
    for (name, source) in entries(step.get("libraries")) {
        let parsed = library(source.as_str().unwrap());
        let needs = dependencies(step.get("dependencies").and_then(|d| d.get(name)));
        let widgets = parsed.widgets.clone();
        let result = registry.set_library_with(LibraryName::new(name), parsed, needs);
        if result.is_ok() {
            for widget in widgets {
                let key = (name.to_owned(), widget.name.to_string());
                roots.insert(key, widget.root.clone());
            }
        }
        results.push(result.map(|()| true).map_err(|e| e.to_string()));
    }
    for name in strings(step.get("remove_libraries")) {
        results.push(Ok(registry.remove_library(&LibraryName::new(name))));
    }
    for name in strings(step.get("remove_functions")) {
        results.push(Ok(registry.remove_functions(&LibraryName::new(name))));
    }
    if let Some(version) = step.get("app_version").and_then(Json::as_str) {
        results.push(Ok(registry.set_app_version(version)));
    }
    if step.get("rejected") == Some(&json!(true)) {
        assert!(matches!(results[..], [Err(_)]), "{results:?}");
    } else {
        assert!(results.iter().all(Result::is_ok), "{results:?}");
    }
    if let Some(expected) = step.get("notifications") {
        let changes = results.iter().filter(|r| **r == Ok(true)).count();
        assert_eq!(json!(changes), *expected, "changes");
    }
    for query in step
        .get("queries")
        .and_then(Json::as_array)
        .into_iter()
        .flatten()
    {
        registry_query(registry, query, roots);
    }
}

fn registry_query(registry: &Registry, query: &Json, roots: &HashMap<(String, String), NodeRef>) {
    let expected = &query["expect"];
    let get = |key: &str| query.get(key).and_then(Json::as_str);
    if let Some(name) = get("evaluate") {
        let declaration = get("declaration").unwrap_or("probe");
        let node = argument(&roots[&(name.to_owned(), declaration.to_owned())], "value");
        let library = LibraryName::new(name);
        if let Some(kind) = expected.get("classify") {
            let Kind::Call(call) = &node.kind else {
                panic!("not a call");
            };
            let actual = registry.classify(&call.name, &library, Some(declaration));
            assert_eq!(call_kind(&actual), *kind, "{query}");
            return;
        }
        let scope = Scope {
            declaration: Some(declaration.into()),
            ..Scope::default()
        };
        let result = evaluate(registry.clone(), &node, &library, scope);
        check_value(result, expected, &query.to_string());
    } else if let Some(name) = get("availability") {
        let availability = registry.availability(&LibraryName::new(name));
        let actual = availability.map(|a| {
            let mut json = availability_json(&a.library);
            let components = a.components.iter();
            json["components"] = Json::Object(
                components
                    .map(|(name, a)| (name.to_string(), availability_json(a)))
                    .collect(),
            );
            json
        });
        assert_eq!(json!(actual), *expected, "{query}");
    } else {
        let availability = registry.availability(&LibraryName::new(get("offered").unwrap()));
        let components = availability.into_iter().flat_map(|a| a.components);
        let offered: Vec<_> = components
            .filter(|(_, a)| a.available)
            .map(|(name, _)| name.to_string())
            .collect();
        assert_eq!(json!(offered), *expected, "{query}");
    }
}

fn availability_json(availability: &Availability) -> Json {
    let unmet = availability.unmet.iter().map(|requirement| {
        let (kind, name, arg) = match requirement {
            Requirement::Import(library) => return json!({ "import": library.to_string() }),
            Requirement::Widget { name, arg } => ("widget", name, arg),
            Requirement::Function { name, arg } => ("function", name, arg),
        };
        let mut json = json!({ kind: &**name });
        if let Some(arg) = arg {
            json["arg"] = json!(&**arg);
        }
        json
    });
    json!({ "available": availability.available, "unmet": unmet.collect::<Json>() })
}

fn arg_type(name: &str) -> ArgType {
    match name {
        "number" => ArgType::Number,
        "string" => ArgType::String,
        "boolean" => ArgType::Boolean,
        "list" => ArgType::List,
        "any" => ArgType::Any,
        _ => panic!("unknown type {name}"),
    }
}

fn dependencies(source: Option<&Json>) -> Dependencies {
    let Some(source) = source else {
        return Dependencies::default();
    };
    Dependencies {
        optional: strings(source.get("optional"))
            .into_iter()
            .map(LibraryName::new)
            .collect(),
        requires: requirements(source.get("requires")),
        components: entries(source.get("components"))
            .map(|(name, needs)| (Arc::from(name), requirements(Some(needs))))
            .collect(),
    }
}

fn requirements(source: Option<&Json>) -> Vec<Requirement> {
    let list = source.and_then(Json::as_array).into_iter().flatten();
    list.map(|requirement| {
        let get = |key: &str| requirement.get(key).and_then(Json::as_str).map(Arc::from);
        match get("widget") {
            Some(name) => Requirement::Widget {
                name,
                arg: get("arg"),
            },
            None => Requirement::Function {
                name: get("function").unwrap(),
                arg: get("arg"),
            },
        }
    })
    .collect()
}
