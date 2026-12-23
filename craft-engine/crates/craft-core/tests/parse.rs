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

//! Runs the parsing cases of the conformance suites, and tests what they don't cover.

mod common;

use std::sync::Arc;

use craft_core::limits::{Limit, Limits};
use craft_core::model::{Kind, Library, Node, NodeRef, Position};
use craft_core::text::{parse_data, parse_library, ParseError};
use serde_json::{json, Value as Json};

use common::{
    canonical_equals, canonical_library, canonical_node, canonical_value, load_suite, suites,
};

fn library(source: &str) -> Library {
    parse_library(source, &Limits::default()).unwrap_or_else(|e| panic!("{source}: {e}"))
}

fn error(source: &str) -> ParseError {
    match parse_library(source, &Limits::default()) {
        Err(e) => e,
        Ok(_) => panic!("{source} parsed"),
    }
}

fn argument<'a>(library: &'a Library, name: &str) -> &'a NodeRef {
    match &library.widgets[0].root.kind {
        Kind::Call(call) => call.arguments.get(name).expect("the argument"),
        _ => panic!("the root is not a call"),
    }
}

/// Runs every case that `run` accepts, and returns how many ran. Fails with all failures at once.
fn run_cases(run: impl Fn(&Json) -> Option<Result<(), String>>) -> usize {
    let mut count = 0;
    let mut failures = Vec::new();
    for suite in suites() {
        for case in load_suite(&suite) {
            let name = format!("{suite}#{}", case["name"].as_str().expect("a name"));
            if let Some(result) = run(&case) {
                count += 1;
                failures.extend(result.err().map(|e| format!("{name}: {e}")));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    count
}

fn check_parse(kind: &str, source: &str, expected: &Json) -> Result<(), String> {
    let limits = Limits::default();
    let actual = match kind {
        "library" => parse_library(source, &limits).map(|l| canonical_library(&l)),
        _ => parse_data(source, &limits).map(|d| canonical_value(&d)),
    };
    let Some(error) = expected.get("error") else {
        let actual = json!({ kind: actual.map_err(|e| e.to_string())? });
        return match canonical_equals(&actual, expected) {
            true => Ok(()),
            false => Err(format!("{source}\nexpected {expected}\nbut got  {actual}")),
        };
    };
    let Err(actual) = actual else {
        return Err(format!("{source}\nparsed"));
    };
    let matches = |key: &str, actual: u32| {
        actual >= 1 && error.get(key).is_none_or(|expected| *expected == actual)
    };
    if matches("line", actual.line) && matches("column", actual.column) {
        Ok(())
    } else {
        Err(format!("{source}\nexpected {error}\nbut got  {actual}"))
    }
}

#[test]
fn conformance() {
    let count = run_cases(|case| {
        let kind = match case["action"].as_str()? {
            "parse_library" => "library",
            "parse_data" => "data",
            _ => return None,
        };
        let sources = match &case["sources"] {
            Json::Array(sources) => sources.clone(),
            _ => vec![case["source"].clone()],
        };
        Some(sources.iter().try_for_each(|source| {
            check_parse(kind, source.as_str().expect("a source"), &case["expect"])
        }))
    });
    assert_eq!(count, 134);
}

#[test]
fn conformance_of_limits() {
    let count = run_cases(|case| {
        let input = case["input"].as_str()?;
        if case["action"] != "check_limits" || !input.starts_with("parse_") {
            return None;
        }
        let mut limits = Limits::default();
        for (name, value) in case["limits"].as_object().expect("limits") {
            limits
                .set(name, value.as_i64().expect("an integer"))
                .unwrap();
        }
        let parse = |entry: &Json| {
            let source = entry
                .as_str()
                .or(entry["source"].as_str())
                .expect("a source");
            match input {
                "parse_library" => parse_library(source, &limits).map(drop),
                _ => parse_data(source, &limits).map(drop),
            }
        };
        let entries = |key| case.get(key).and_then(Json::as_array).into_iter().flatten();
        for entry in entries("within") {
            if let Err(e) = parse(entry) {
                return Some(Err(format!("{entry}: {e}")));
            }
        }
        for entry in entries("beyond") {
            let Err(e) = parse(entry) else {
                return Some(Err(format!("{entry} parsed")));
            };
            let limit = e.limit.map(|l| l.name());
            if json!(limit) != case["expect"]["limit"] || json!(e.line) != entry["line"] {
                return Some(Err(format!("{entry}: {limit:?}, {e}")));
            }
        }
        Some(Ok(()))
    });
    assert!(count > 0);
}

#[test]
fn messages() {
    let cases = [
        (
            "widget W = let a = 1 in let b = 2 in Text(text: b);",
            "let can only start the body of a widget declaration, once, with its bindings \
             separated by commas: let a = 1, b = 2 in ... at line 1 column 28.",
        ),
        (
            "widget W = Box(b: (it) => Text(text: it));",
            "The builder argument it must be read with parts, as in it.name; unlike a loop \
             variable it cannot be used whole at line 1 column 40.",
        ),
        (
            "widget W = T(a: switch 1 { 1e21: 2, 1e21: 3 });",
            "Switch has duplicate cases for key 1e+21 at line 1 column 41.",
        ),
        (
            "widget W = T(a: (x) => [1, 2.0, {a: data.b.0}, set state.c = \"d\"]);",
            "Expecting a switch or constructor call got [1, 2.0, {a: data.b.0}, set state.c = d] \
             at line 1 column 24.",
        ),
        (
            "widget W = T(a: 99999999999999999999999);",
            "The integer 99999999999999999999... (23 digits) is outside the range of 64-bit \
             integers at line 1 column 40.",
        ),
        (
            "widget W\t",
            "Unexpected character U+0009 inside identifier at line 1 column 9.",
        ),
        (
            "widget W = \r\n é",
            "Unexpected character U+00E9 (\"é\") at line 2 column 2.",
        ),
        (
            "widget W = T(",
            "Expected string but found <EOF> at line 1 column 13.",
        ),
    ];
    for (source, message) in cases {
        assert_eq!(error(source).to_string(), message, "{source}");
    }
}

#[test]
fn let_followed_by_a_parenthesis_is_a_call() {
    library("widget W = Column(children: [let(x: 1)]);");
    library("widget W = let(x: 1);");
}

#[test]
fn a_binding_is_shared_by_its_uses() {
    let library = library("widget W = let a = [1] in T(x: a, y: a);");
    assert!(Arc::ptr_eq(
        argument(&library, "x"),
        argument(&library, "y")
    ));
}

#[test]
fn positions_count_lines_and_code_points() {
    let library = library(
        "widget root = A(\r\n  e: \"\u{1F600}\u{1F600}\", b: B(),\n  f: \"\u{1F600}\"\n  , c: C(), d: [1]);",
    );
    let at = |node: &Node| node.position.map(|p| (p.line, p.column));
    assert_eq!(at(&library.widgets[0].root), Some((1, 15)));
    assert_eq!(at(argument(&library, "b")), Some((2, 15)));
    assert_eq!(at(argument(&library, "c")), Some((4, 8)));
    assert_eq!(at(argument(&library, "d")), None);
}

#[test]
fn a_conditional_element_has_the_position_of_its_parts() {
    let library = library("widget W = T(a: [\n  ...if args.b: C()]);");
    let Kind::List(items) = &argument(&library, "a").kind else {
        panic!("not a list");
    };
    let Kind::Loop { input, .. } = &items[0].kind else {
        panic!("not a loop");
    };
    assert_eq!(items[0].position, Some(Position { line: 2, column: 3 }));
    assert_eq!(input.position, Some(Position { line: 2, column: 9 }));
    assert_eq!(canonical_node(input)["cases"][1]["default"], json!(true));
}

#[test]
fn surrogate_escapes_must_be_pairs() {
    let limits = Limits::default();
    let data = parse_data(r#"{a: "\uD83D\uDE00"}"#, &limits).unwrap();
    assert_eq!(canonical_value(&data), json!({ "a": "\u{1F600}" }));
    for (source, column) in [
        (r#"{a: "\uD83D"}"#, 11),
        (r#"{a: "\uDE00\uD83D"}"#, 11),
        (r#"{a: "\uD83D\u0041"}"#, 11),
        (r#"{a: "\uD83D\n"}"#, 11),
    ] {
        let error = parse_data(source, &limits).unwrap_err();
        assert!(error.message.starts_with("Unpaired surrogate"), "{error}");
        assert_eq!((error.line, error.column), (1, column), "{source}");
    }
}

#[test]
fn plain_values_have_no_builders() {
    let limits = Limits::default();
    assert!(parse_data("{a: (x) => T()}", &limits).is_err());
    assert_eq!(
        error("widget W {a: (x) => T()} = T();").message,
        "Unexpected ("
    );
}

const REPRESENTATIVE: &str = r#"import core; import a.b;
/* a **comment* */ export widget W { a: -1, b: [0x1F, 1.5e-3, true], "c": {} } =
  let x = [1], y = switch args.a { 1: x, 'é\u00E9\uD83D\uDE00': T(), default: absent } in // end
  a.b::Card(
    a: [...for i in data.l.0."k": ...if i.x: [i, y], (r) => T(t: r.name)],
    b: set state.a = event.v, c: event "e" { k: theme.c }, d: call args.h { v: null },
    e: Icons.add, f: a::B.c, g: media.width,
  );
"#;

/// Nothing to check but that it returns.
fn parse_anything(source: &str) {
    let limits = Limits::default();
    let _ = parse_library(source, &limits);
    let _ = parse_data(source, &limits);
    if let Some((_, state)) = source.split_once("export widget W ") {
        let _ = parse_data(state, &limits);
    }
}

#[test]
fn no_prefix_panics() {
    library(REPRESENTATIVE);
    for (end, _) in REPRESENTATIVE.char_indices() {
        parse_anything(&REPRESENTATIVE[..end]);
    }
}

#[test]
fn no_mutation_panics() {
    let replacements = b"\0\t\n\r \"'()*,-./0:;<=>9E[\\]_aeux{}\xC3\xFF";
    for i in 0..REPRESENTATIVE.len() {
        for &replacement in replacements {
            let mut bytes = REPRESENTATIVE.as_bytes().to_vec();
            bytes[i] = replacement;
            parse_anything(&String::from_utf8_lossy(&bytes));
        }
        let mut bytes = REPRESENTATIVE.as_bytes().to_vec();
        bytes.remove(i);
        parse_anything(&String::from_utf8_lossy(&bytes));
    }
}

#[test]
fn deep_nesting_does_not_overflow_the_stack() {
    parse_nested_in_every_way(&Limits::default());
}

/// Unoptimized code takes up to 10 KB of stack per level: more than a test thread has.
#[test]
fn the_deepest_nesting_the_engine_supports_parses() {
    let parse = || {
        parse_nested_in_every_way(&Limits {
            max_depth: Limits::MAX_DEPTH_CEILING,
            ..Limits::default()
        })
    };
    std::thread::Builder::new()
        .stack_size(16 << 20)
        .spawn(parse)
        .unwrap()
        .join()
        .unwrap();
}

fn parse_nested_in_every_way(limits: &Limits) {
    for (open, middle, close) in [
        ("[", "1", "]"),
        ("{a: ", "1", "}"),
        ("T(a: ", "1", ")"),
        ("(x) => T(a: ", "1", ")"),
        ("switch 1 { default: ", "1", "}"),
        ("switch ", "1", "{}"),
        ("call ", "1", "{}"),
        ("call 1 {a: ", "1", "}"),
        ("set state.a = ", "1", ""),
        ("event 'a' {a: ", "1", "}"),
        ("[...for i in ", "1", ": 1]"),
        ("[...if ", "1", ": 1]"),
        ("[...if 1: ", "1", "]"),
    ] {
        let source = |depth| {
            let nested = [&*open.repeat(depth), middle, &*close.repeat(depth)].concat();
            format!("widget W = T(a: {nested});")
        };
        // The most levels that one way of nesting takes per repetition is 4.
        parse_library(&source(limits.max_depth / 4 - 1), limits).unwrap();
        for depth in [limits.max_depth, 20_000] {
            let error = parse_library(&source(depth), limits).unwrap_err();
            assert_eq!(error.limit, Some(Limit::MaxDepth), "{open}");
        }
    }
    let lists = |depth| format!("{{a: {}{}}}", "[".repeat(depth), "]".repeat(depth));
    assert!(parse_data(&lists(limits.max_depth - 1), limits).is_ok());
    assert!(parse_data(&lists(limits.max_depth), limits).is_err());
}

/// Each of these is long enough that a quadratic step makes this test stand out.
#[test]
fn parsing_takes_linear_time() {
    let limits = Limits {
        max_source_bytes: usize::MAX,
        max_nodes: usize::MAX,
        max_declarations: usize::MAX,
        ..Limits::default()
    };
    let many = |f: &dyn Fn(usize) -> String| (0..50_000).map(f).collect::<String>();
    let sources = [
        format!("widget W = T({});", many(&|i| format!("a{i}: 1, "))),
        format!(
            "widget W = switch 1 {{{}}};",
            many(&|i| format!("{i}: 1, "))
        ),
        format!(
            "widget W = let {} b = 1 in T();",
            many(&|i| format!("a{i} = 1, "))
        ),
        many(&|i| format!("import a{i};")),
        many(&|i| format!("widget A{i} = T();")),
        many(&|_| "/* * */ // \n".into()),
        format!("widget W = T(a: {});", "7".repeat(500_000)),
        format!("widget W = T(a: \"{}\");", "\\n".repeat(250_000)),
        format!("widget W = {}();", "a".repeat(500_000)),
        format!("widget W = a{}();", ".a".repeat(250_000)),
        ":".repeat(500_000),
    ];
    for source in sources {
        let _ = parse_library(&source, &limits);
    }
}
