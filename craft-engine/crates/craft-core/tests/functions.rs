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

//! The standard functions: the regex dialect, text, numbers and dates, and what they cost.

use std::time::{Duration, Instant};

use craft_core::functions::{Context, FunctionError};
use craft_core::limits::Limits;
use craft_core::map::Map;
use craft_core::regex::{Pattern, MAX_PATTERN_LENGTH, MAX_SIZE};
use craft_core::standard::{media_functions, number_to_display_string, standard_functions};
use craft_core::value::{value_equals, Value};

// --- Helpers --------------------------------------------------------------------------------------

/// Calls a function as the evaluator does, with `max_steps` to spend. Gives the steps it charged.
fn call_within(
    name: &str,
    arguments: &[(&str, Value)],
    limits: &Limits,
) -> (Result<Value, FunctionError>, usize) {
    let mut functions = standard_functions();
    for (key, function) in media_functions().iter() {
        functions.insert(key.clone(), function.clone());
    }
    let function = functions.get(name).expect("a function");
    for (given, _) in arguments {
        assert!(function.has_parameter(given), "{name} has no {given}");
    }
    let mut filled = Map::new();
    for (parameter, kind) in function.parameters.iter() {
        let given = arguments.iter().find(|(name, _)| **name == **parameter);
        let value = given.map_or(Value::Missing, |(_, value)| value.clone());
        if !value.is_missing() && !kind.accepts(&value) {
            return (Ok(Value::Missing), 0);
        }
        filled.insert(parameter.clone(), value);
    }
    let mut steps = 0;
    let mut charge = |more| {
        steps += more;
        if steps > limits.max_steps {
            Err(FunctionError::OutOfSteps)
        } else {
            Ok(())
        }
    };
    let mut context = Context {
        limits,
        charge: &mut charge,
    };
    let result = (function.body)(&filled, &mut context);
    (result, steps)
}

fn try_call(name: &str, arguments: &[(&str, Value)]) -> Result<Value, FunctionError> {
    call_within(name, arguments, &Limits::default()).0
}

/// The result as text that tells `1` from `1.0`, and `0.0` from `-0.0`.
fn call(name: &str, arguments: &[(&str, Value)]) -> String {
    match try_call(name, arguments) {
        Ok(value) => show(&value),
        Err(error) => panic!("{name} failed: {error:?}"),
    }
}

fn show(value: &Value) -> String {
    match value {
        Value::Missing => "missing".into(),
        Value::Bool(value) => value.to_string(),
        Value::Int(value) => value.to_string(),
        Value::Double(value) => format!("{value:?}"),
        Value::Str(text) => format!("{text:?}"),
        Value::List(items) => {
            let items: Vec<_> = items.iter().map(show).collect();
            format!("[{}]", items.join(", "))
        }
        other => format!("{other:?}"),
    }
}

fn s(text: &str) -> Value {
    Value::str(text)
}

fn i(number: i64) -> Value {
    Value::Int(number)
}

fn d(number: f64) -> Value {
    Value::Double(number)
}

fn two(name: &str, a: Value, b: Value) -> String {
    call(name, &[("a", a), ("b", b)])
}

fn one(name: &str, value: Value) -> String {
    call(name, &[("value", value)])
}

fn on_list(name: &str, list: Vec<Value>, value: Value) -> String {
    call(name, &[("list", Value::list(list)), ("value", value)])
}

fn search(name: &str, value: &str, pattern: &str) -> String {
    call(name, &[("value", s(value)), ("pattern", s(pattern))])
}

fn regex_replace(value: &str, pattern: &str, replacement: &str) -> String {
    let replacement = ("replacement", s(replacement));
    call(
        "regexReplace",
        &[("value", s(value)), ("pattern", s(pattern)), replacement],
    )
}

// --- The set of functions -------------------------------------------------------------------------

#[test]
fn the_functions_are_the_ones_the_blueprint_lists() {
    let functions = standard_functions();
    let names: Vec<&str> = functions.keys().map(|name| &**name).collect();
    let expected = "add subtract multiply divide mod min max abs round floor ceil greaterThan \
        lessThan greaterThanOrEqual lessThanOrEqual equals notEquals and or not concat trim length \
        contains listWith listWithout isSet orElse split join replace regex regexFind regexCapture \
        regexReplace toInt toNumber dateToDays daysToDate daysBetween";
    assert_eq!(names.join(" "), expected);
}

#[test]
fn no_function_fails_without_arguments() {
    for name in standard_functions().keys() {
        assert!(try_call(name, &[]).is_ok(), "{name}");
    }
}

// --- Numbers --------------------------------------------------------------------------------------

#[test]
fn integer_results_are_exact_or_missing() {
    assert_eq!(two("add", i(2), i(3)), "5");
    assert_eq!(two("add", i(i64::MAX), i(1)), "missing");
    assert_eq!(two("subtract", i(-i64::MAX), i(1)), i64::MIN.to_string());
    assert_eq!(two("subtract", i(-i64::MAX), i(2)), "missing");
    assert_eq!(two("multiply", i(1 << 32), i(1 << 32)), "missing");
    assert_eq!(one("abs", i(i64::MIN)), "missing");
    assert_eq!(one("abs", d(i64::MIN as f64)), "9.223372036854776e18");
}

#[test]
fn a_double_operand_gives_a_finite_double() {
    assert_eq!(two("add", i(2), d(2.0)), "4.0");
    assert_eq!(two("add", d(0.1), d(0.2)), "0.30000000000000004");
    assert_eq!(two("multiply", d(1e308), d(10.0)), "missing");
    assert_eq!(two("min", d(f64::INFINITY), d(f64::INFINITY)), "missing");
    assert_eq!(two("min", d(f64::INFINITY), i(5)), "5");
    assert_eq!(two("divide", i(20), i(5)), "4.0");
    assert_eq!(two("divide", i(1), i(0)), "missing");
    assert_eq!(two("divide", i(0), d(-0.0)), "missing");
}

#[test]
fn mod_is_never_negative() {
    assert_eq!(two("mod", i(-7), i(3)), "2");
    assert_eq!(two("mod", i(-7), i(-3)), "2");
    assert_eq!(two("mod", i(i64::MIN), i(-1)), "0");
    assert_eq!(two("mod", i(1), i(0)), "missing");
    assert_eq!(two("mod", d(-5.5), i(2)), "0.5");
    assert_eq!(two("mod", d(-4.0), i(2)), "0.0");
    assert_eq!(two("mod", d(-1e-30), i(1)), "1.0");
    assert_eq!(two("mod", i(-1), d(f64::INFINITY)), "missing");
    assert_eq!(two("mod", d(1.0), i(0)), "missing");
}

#[test]
fn rounding_gives_integers_in_range() {
    assert_eq!(one("round", d(2.5)), "3");
    assert_eq!(one("round", d(-0.5)), "-1");
    assert_eq!(one("round", d(0.499_999_999_999_999_94)), "0");
    assert_eq!(one("floor", d(-1.5)), "-2");
    assert_eq!(one("ceil", d(-1.5)), "-1");
    for name in ["round", "floor", "ceil"] {
        assert_eq!(one(name, i(i64::MAX)), i64::MAX.to_string());
        assert_eq!(one(name, d(-(2f64.powi(63)))), i64::MIN.to_string());
        assert_eq!(one(name, d(2f64.powi(63))), "missing");
        assert_eq!(one(name, d(f64::NAN)), "missing");
    }
}

#[test]
fn numbers_compare_by_exact_value() {
    let (big, double) = (i(9_007_199_254_740_993), d(9_007_199_254_740_992.0));
    assert_eq!(two("greaterThan", big.clone(), double.clone()), "true");
    assert_eq!(two("equals", big, double), "false");
    assert_eq!(two("lessThanOrEqual", d(2.0), i(2)), "true");
    assert_eq!(two("lessThan", s("1"), i(2)), "missing");
    assert_eq!(two("greaterThan", d(f64::NAN), i(1)), "missing");
}

#[test]
fn doubles_display_as_in_javascript() {
    for (number, text) in [
        (4.0, "4"),
        (2.5, "2.5"),
        (-0.0, "0"),
        (1e20, "100000000000000000000"),
        (1e21, "1e+21"),
        (-1.5e300, "-1.5e+300"),
        (0.000_001, "0.000001"),
        (1e-7, "1e-7"),
        (123e-20, "1.23e-18"),
        (5e-324, "5e-324"),
        // Halfway between two shortest forms: the even one.
        (1_323_488_303_902_942.0 + 0.25, "1323488303902942.2"),
        (2f64.powi(-25), "2.9802322387695312e-8"),
        (f64::MAX, "1.7976931348623157e+308"),
        (f64::NEG_INFINITY, "-Infinity"),
        (f64::NAN, "NaN"),
    ] {
        assert_eq!(number_to_display_string(number), text);
    }
    assert_eq!(
        two("concat", i(i64::MIN), d(4.0)),
        "\"-92233720368547758084\""
    );
}

// --- Equality, logic, strings, lists --------------------------------------------------------------

#[test]
fn equality_does_not_convert() {
    assert_eq!(two("equals", i(5), s("5")), "false");
    assert_eq!(two("equals", i(4), d(4.0)), "true");
    assert_eq!(two("equals", d(f64::NAN), d(f64::NAN)), "false");
    assert_eq!(two("equals", Value::Missing, Value::Missing), "true");
    assert_eq!(two("notEquals", Value::Missing, s("")), "true");
}

#[test]
fn logic_needs_both_operands() {
    let bool = Value::Bool;
    assert_eq!(two("and", bool(true), bool(false)), "false");
    assert_eq!(two("or", bool(true), Value::Missing), "missing");
    assert_eq!(one("not", bool(false)), "true");
    assert_eq!(one("not", i(0)), "missing");
}

#[test]
fn strings() {
    assert_eq!(two("concat", s("v:"), Value::Bool(true)), "\"v:true\"");
    assert_eq!(
        two("concat", Value::Missing, Value::list(vec![i(1)])),
        "\"\""
    );
    assert_eq!(
        one("trim", s("\u{FEFF}\u{85}\u{3000} a b\n\u{A0}")),
        "\"a b\""
    );
    // U+200B looks like whitespace, but isn't.
    assert_eq!(one("trim", s("\u{200B}x")), show(&s("\u{200B}x")));
    assert_eq!(one("length", s("a😀é")), "4");
    assert_eq!(one("length", Value::list(vec![Value::Missing])), "1");
    assert_eq!(one("length", i(5)), "missing");
}

#[test]
fn lists() {
    let missing = || Value::Missing;
    assert_eq!(on_list("contains", vec![i(4)], d(4.0)), "true");
    assert_eq!(on_list("contains", vec![missing()], missing()), "false");
    assert_eq!(on_list("contains", vec![d(f64::NAN)], d(f64::NAN)), "false");
    assert_eq!(on_list("listWith", vec![i(1)], i(2)), "[1, 2]");
    assert_eq!(on_list("listWith", vec![i(1)], d(1.0)), "[1]");
    assert_eq!(call("listWith", &[("value", s("x"))]), "[\"x\"]");
    assert_eq!(
        on_list("listWithout", vec![i(1), d(1.0), i(2)], i(1)),
        "[2]"
    );
    assert_eq!(
        on_list("listWithout", vec![missing(), i(1)], missing()),
        "[missing, 1]"
    );
}

#[test]
fn optional_values() {
    assert_eq!(one("isSet", s("")), "true");
    assert_eq!(one("isSet", Value::Missing), "false");
    let or_else = |value| call("orElse", &[("value", value), ("otherwise", i(1))]);
    assert_eq!(or_else(Value::Bool(false)), "false");
    assert_eq!(or_else(Value::Missing), "1");
}

#[test]
fn width_classes_are_ordered() {
    assert_eq!(two("atLeast", s("large"), s("medium")), "true");
    assert_eq!(two("atLeast", s("compact"), s("medium")), "false");
    assert_eq!(two("atLeast", s("huge"), s("medium")), "missing");
}

// --- Split, join, replace -------------------------------------------------------------------------

#[test]
fn split() {
    let split =
        |value, separator| call("split", &[("value", s(value)), ("separator", s(separator))]);
    assert_eq!(split("a,b,,c", ","), r#"["a", "b", "", "c"]"#);
    assert_eq!(split("", ","), r#"[""]"#);
    assert_eq!(split("aaa", "aa"), r#"["", "a"]"#);
    assert_eq!(split("a😀b", ""), r#"["a", "😀", "b"]"#);
    assert_eq!(split("", ""), "[]");
}

#[test]
fn join() {
    let items = vec![i(1), d(2.5), Value::Bool(true), Value::Missing, s("s")];
    let arguments = [("list", Value::list(items)), ("separator", s("|"))];
    assert_eq!(call("join", &arguments), "\"1|2.5|true||s\"");
}

#[test]
fn replace() {
    let replace = |value, search, replacement| {
        let replacement = ("replacement", s(replacement));
        call(
            "replace",
            &[("value", s(value)), ("search", s(search)), replacement],
        )
    };
    assert_eq!(replace("a.b.c", ".", "-"), "\"a-b-c\"");
    assert_eq!(replace("aaa", "aa", "b"), "\"ba\"");
    assert_eq!(replace("a😀", "", "-"), "\"-a-😀-\"");
    assert_eq!(replace("", "", "-"), "\"-\"");
    assert_eq!(replace("ab", "a", "$&$1"), "\"$&$1b\"");
}

// --- The regex dialect ----------------------------------------------------------------------------

#[test]
fn the_dialect_accepts() {
    for (value, pattern) in [
        ("b", "a|b"),
        ("x.y", r"x\.y"),
        ("a1", r"^\w\d$"),
        ("-", "[-a]"),
        ("-", "[a-]"),
        ("-", r"[\d-]"),
        ("-", r"[a\-z]"),
        ("\t\n\u{B}\u{C}\r", r"^\t\n\v\f\r$"),
        ("\0", r"\0"),
        ("AA", r"^\x41\u0041$"),
        ("😀", r"^\u{01F600}$"),
        ("😀", "^.$"),
        (r"^$\.*+?()[]{}|/", r"^\^\$\\\.\*\+\?\(\)\[\]\{\}\|\/$"),
        ("aaa", "^a{2,}$"),
        ("aa", "^a{1,3}$"),
        ("", "a|"),
        ("", "(?:)"),
        ("aa", "(a+)*"),
        ("a", "a{0}a"),
        ("\n", "[^]"),
        ("a\nb", r"^a\nb$"),
    ] {
        assert_eq!(search("regex", value, pattern), "true", "{pattern}");
    }
    for (value, pattern) in [("a", "[]"), ("A", "a"), ("a\nb", "^b"), ("a\n", "a$")] {
        assert_eq!(search("regex", value, pattern), "false", "{pattern}");
    }
}

#[test]
fn the_dialect_rejects() {
    for pattern in [
        // Repeating what can match nothing.
        "(a*)*",
        "(a|)+",
        "(?:)?",
        r"(\b)*",
        "(a?){2}",
        // What needs backtracking, and other extensions.
        r"(a)\1",
        r"\k<a>",
        "(?=a)",
        "(?<!a)",
        "(?<n>a)",
        "(?i)a",
        r"\p{L}",
        r"\cA",
        r"\a",
        r"\-",
        // Unbalanced or misplaced syntax.
        ")",
        "a)",
        "]",
        "{",
        "}",
        "a{",
        "a{1",
        "a{,2}",
        "a{3,2}",
        "a{1,2",
        "*a",
        "a|*",
        "^*",
        r"\b+",
        "a**",
        "a???",
        "(",
        "(a",
        "[a",
        "[a-",
        "[b-a]",
        r"[\d-z]",
        r"[a-\d]",
        r"[\b]",
        // Malformed escapes.
        r"\uD83D\uDE00",
        r"\u{D800}",
        r"\u{110000}",
        r"\u{}",
        r"\u{1",
        r"\x4",
        r"\u12",
        r"\00",
        "\\",
    ] {
        let result = try_call("regex", &[("value", s("a")), ("pattern", s(pattern))]);
        assert!(
            matches!(result, Err(FunctionError::InvalidArgument(_))),
            "{pattern}: {result:?}"
        );
    }
}

#[test]
fn a_rejection_says_where() {
    let error = Pattern::parse("ab(?=c)").unwrap_err();
    assert_eq!(error.position, 2);
    assert!(error
        .to_string()
        .starts_with("Invalid pattern at code point 2: "));
}

#[test]
fn a_malformed_pattern_fails_even_without_a_value() {
    let result = try_call("regex", &[("pattern", s("("))]);
    assert!(matches!(result, Err(FunctionError::InvalidArgument(_))));
    assert_eq!(call("regex", &[("pattern", s("a"))]), "missing");
    assert_eq!(
        call("regex", &[("value", i(1)), ("pattern", s("("))]),
        "missing"
    );
}

#[test]
fn pattern_length_is_limited() {
    for c in ["a", "😀"] {
        assert!(Pattern::parse(&c.repeat(MAX_PATTERN_LENGTH)).is_ok());
        let error = Pattern::parse(&c.repeat(MAX_PATTERN_LENGTH + 1)).unwrap_err();
        assert_eq!(error.position, MAX_PATTERN_LENGTH);
    }
}

#[test]
fn pattern_size_is_limited() {
    let pattern = Pattern::parse("(a)(?:b|c)*(d{2})").unwrap();
    assert_eq!(pattern.group_count(), 2);
    // (a): 2; (?:b|c)*: (3 + 1) * 1 + 1 = 5; (d{2}): (1 * 2 + 1) + 1 = 4.
    assert_eq!(pattern.size(), 11);

    for largest in [
        "b{999}",
        "c{0,998}b",
        "b{998,}",
        "x(?:a|b){249}yz",
        "(?:b{497})+[bc]",
        "(?:b{996}){0}b",
        "(?:(b){496})?bbbbb",
    ] {
        let pattern = Pattern::parse(largest).unwrap();
        assert_eq!(pattern.size(), MAX_SIZE, "{largest}");
        assert!(!pattern.compile().is_match("a", 0));
    }
    for too_large in [
        "b{1000}",
        "c{0,999}b",
        "b{999,}",
        "(?:b{498})+",
        "(?:b{997}){0}b",
        // The sizes of these overflow 64 bits.
        "(?:(?:(?:a{55109}){55109}){55109}){55109}",
        "(?:(?:(?:(?:(?:a{99999}){99999}){99999}){99999}){99999})+",
        "(((a{100000}){100000}){100000}){99999999999999999999}",
    ] {
        assert!(Pattern::parse(too_large).is_err(), "{too_large}");
    }
}

#[test]
fn nested_groups_fit_in_a_small_stack() {
    let deepest = [
        "(".repeat(MAX_PATTERN_LENGTH),
        "(".repeat(128) + &")".repeat(128),
        "(".repeat(85) + "a" + &"+)".repeat(85),
    ];
    let thread = std::thread::Builder::new().stack_size(256 * 1024);
    let check = move || {
        for pattern in deepest {
            if let Ok(pattern) = Pattern::parse(&pattern) {
                pattern.compile().captures("aaa", 0);
            }
        }
    };
    thread.spawn(check).unwrap().join().unwrap();
}

#[test]
fn a_search_finds_what_backtracking_finds_first() {
    for (value, pattern, found) in [
        ("ba", "a|b", "b"),
        ("abc", "a|ab", "a"),
        ("abc", "ab|a", "ab"),
        ("aaa", "a+?", "a"),
        ("<a><b>", "<.+>", "<a><b>"),
        ("<a><b>", "<.+?>", "<a>"),
        ("xaay", "a*?y", "aay"),
        ("abc", "x*", ""),
        ("\n\r\u{2028}\u{2029}x", ".", "x"),
        ("\u{85}\u{180E}\u{3000}", r"\s", "\u{3000}"),
        ("é1", r"\b1", "1"),
        ("ab", r"\Bb", "b"),
    ] {
        assert_eq!(
            search("regexFind", value, pattern),
            show(&s(found)),
            "{pattern}"
        );
    }
    assert_eq!(search("regexFind", "abc", "x"), "missing");
}

#[test]
fn groups_hold_their_last_iteration() {
    for (value, pattern, groups) in [
        (
            "2026-12-02",
            r"^(\d{4})-(\d{2})-(\d{2})$",
            r#"["2026", "12", "02"]"#,
        ),
        ("b", "(a)?b", "[missing]"),
        ("abc", r"(\w)+", r#"["c"]"#),
        ("abc", "(a|ab)(c|bcd)", r#"["ab", "c"]"#),
        ("ab", "(a(b))", r#"["ab", "b"]"#),
        // Each iteration clears the groups inside it.
        ("ab", "(?:(a)|b)+", "[missing]"),
        ("ab", "((a)|b)+", r#"["b", missing]"#),
        ("abc", "b", "[]"),
        ("abc", "(x)", "missing"),
    ] {
        assert_eq!(search("regexCapture", value, pattern), groups, "{pattern}");
    }
}

#[test]
fn regex_replace_goes_on_after_each_match() {
    for (value, pattern, result) in [
        ("a1b22c", r"\d+", "a-b-c"),
        ("abc", "b*", "-a--c-"),
        ("aaa", "a*", "--"),
        ("", "x*", "-"),
        ("😀a", "", "-😀-a-"),
        ("b😀", r"\B", "b😀-"),
        // Assertions see the text before the start of a later search.
        ("aa", "^a", "-a"),
        ("aaa", r"\Ba", "a--"),
    ] {
        assert_eq!(
            regex_replace(value, pattern, "-"),
            show(&s(result)),
            "{pattern}"
        );
    }
    assert_eq!(regex_replace("ab", "(a)", "$&$1"), "\"$&$1b\"");
}

// --- Numbers in text ------------------------------------------------------------------------------

#[test]
fn to_int_reads_only_integers() {
    for (text, integer) in [
        ("42", "42"),
        ("+7", "7"),
        ("-007", "-7"),
        ("-0", "0"),
        ("0001000000", "1000000"),
        ("9223372036854775807", "9223372036854775807"),
        ("-9223372036854775808", "-9223372036854775808"),
    ] {
        assert_eq!(one("toInt", s(text)), integer);
    }
    for text in [
        " 1",
        "1 ",
        "1.0",
        "1e3",
        "1.",
        ".5",
        "",
        "+",
        "+-1",
        "0x10",
        "1_000",
        "\u{661}",
        "9223372036854775808",
        "-9223372036854775809",
        "99999999999999999999999",
        "Infinity",
    ] {
        assert_eq!(one("toInt", s(text)), "missing", "{text}");
    }
}

#[test]
fn to_number_rounds_to_the_nearest_double() {
    let long_tie = format!("1.{}1", "0".repeat(2000));
    for (text, number) in [
        ("-7", "-7"),
        ("1.", "1.0"),
        (".5", "0.5"),
        ("+125e-9", "1.25e-7"),
        ("-0.0", "-0.0"),
        ("-1e-400", "-0.0"),
        ("9223372036854775808", "9.223372036854776e18"),
        ("2.4703282292062328e-324", "5e-324"),
        ("2.4703282292062327e-324", "0.0"),
        ("1e-99999999999999999999", "0.0"),
        (&long_tie, "1.0"),
    ] {
        assert_eq!(one("toNumber", s(text)), number, "{text}");
    }
    for text in [
        "1e309",
        "-1e99999999999999999999",
        ".",
        "e5",
        "1e",
        "1e+",
        "1.5.",
        "NaN",
        "inf",
    ] {
        assert_eq!(one("toNumber", s(text)), "missing", "{text}");
    }
}

// --- Dates ----------------------------------------------------------------------------------------

#[test]
fn each_day_gives_its_date_and_back() {
    let functions = standard_functions();
    let limits = Limits::default();
    let convert = |name: &str, value: Value| {
        let arguments: Map<Value> = [("value".into(), value)].into_iter().collect();
        let mut context = Context {
            limits: &limits,
            charge: &mut |_| Ok(()),
        };
        (functions.get(name).unwrap().body)(&arguments, &mut context).unwrap()
    };
    let (mut year, mut month, mut day) = (0, 1, 1);
    // 800 years: the calendar repeats every 400.
    let first = -719_528;
    for number in first..first + 2 * 146_097 {
        let date = s(&format!("{year:04}-{month:02}-{day:02}"));
        assert!(
            value_equals(&convert("daysToDate", i(number)), &date),
            "{number}"
        );
        assert!(
            value_equals(&convert("dateToDays", date), &i(number)),
            "{number}"
        );
        day += 1;
        let is_leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
        let february = if is_leap { 29 } else { 28 };
        let lengths = [31, february, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
        if day > lengths[month - 1] {
            (month, day) = (month + 1, 1);
        }
        if month > 12 {
            (year, month) = (year + 1, 1);
        }
    }
    assert_eq!((year, month, day), (800, 1, 1));
}

#[test]
fn other_text_and_numbers_are_not_dates() {
    for text in [
        "2026-02-29",
        "1900-02-29",
        "2026-2-01",
        "2026/01/01",
        "2026-00-10",
        "2026-13-01",
        "2026-01-00",
        "+026-01-01",
        "2026-01-01 ",
        "202é-1-01",
        "",
    ] {
        assert_eq!(one("dateToDays", s(text)), "missing", "{text}");
    }
    assert_eq!(one("dateToDays", s("9999-12-31")), "2932896");
    assert_eq!(one("daysToDate", i(2_932_896)), "\"9999-12-31\"");
    assert_eq!(one("daysToDate", d(-1.0)), "\"1969-12-31\"");
    for number in [
        d(1.5),
        i(-719_529),
        i(2_932_897),
        d(f64::INFINITY),
        i(i64::MAX),
    ] {
        assert_eq!(one("daysToDate", number), "missing");
    }
    let between = |from, to| call("daysBetween", &[("from", s(from)), ("to", s(to))]);
    assert_eq!(between("2024-01-01", "2025-01-01"), "366");
    assert_eq!(between("2024-01-01", "tomorrow"), "missing");
}

// --- Cost -----------------------------------------------------------------------------------------

#[test]
fn functions_charge_a_step_for_every_16_units() {
    let steps = |name, arguments: &[(&str, Value)]| {
        let (result, steps) = call_within(name, arguments, &Limits::default());
        result.unwrap();
        steps
    };
    let long = || s(&"é".repeat(32));
    assert_eq!(
        steps("concat", &[("a", s("0123456")), ("b", s("01234567"))]),
        0
    );
    assert_eq!(
        steps("concat", &[("a", s("01234567")), ("b", s("01234567"))]),
        1
    );
    assert_eq!(steps("trim", &[("value", long())]), 2);
    assert_eq!(steps("equals", &[("a", long()), ("b", long())]), 2);
    // Every item, even after one that is equal.
    let list = Value::list(vec![long(), long()]);
    assert_eq!(steps("contains", &[("list", list), ("value", long())]), 4);
    // Compiling: 16 units; searching: (15 + 1) * (15 + 1) = 256.
    let value = s(&"a".repeat(15));
    assert_eq!(
        steps("regex", &[("value", value), ("pattern", s("b{14}"))]),
        17
    );
    // 6 units of text, and 323 for the power of ten.
    assert_eq!(steps("toNumber", &[("value", s("1e-323"))]), 20);
}

#[test]
fn a_result_that_grows_too_long_fails() {
    let limits = Limits {
        max_string_bytes: 5,
        ..Limits::default()
    };
    let join = |items: Vec<Value>| {
        let arguments = [("list", Value::list(items)), ("separator", s("-"))];
        call_within("join", &arguments, &limits).0
    };
    // Counted in UTF-8 bytes.
    assert!(join(vec![s("éé"), s("")]).is_ok());
    assert!(matches!(
        join(vec![s("éé"), s("a")]),
        Err(FunctionError::StringTooLong(_))
    ));
}

/// Runs `work`, which must take a small fraction of what a backtracking or quadratic one would.
fn fast<T>(work: impl FnOnce() -> T) -> T {
    let start = Instant::now();
    let result = work();
    assert!(
        start.elapsed() < Duration::from_secs(5),
        "{:?}",
        start.elapsed()
    );
    result
}

#[test]
fn catastrophic_patterns_take_linear_time() {
    let text = "a".repeat(20_000) + "!";
    for source in ["(a+)+$", "(a|aa)+$", "(?:a|a)*b", r"^(\w+\s?)*$"] {
        let pattern = Pattern::parse(source).unwrap();
        let regex = pattern.compile();
        assert_eq!(fast(|| regex.captures(&text, 0)), None, "{source}");
    }
}

#[test]
fn a_hostile_search_runs_out_of_steps() {
    let arguments = [
        ("value", s(&"a".repeat(60_000))),
        ("pattern", s("(a{1,400}){1,2}b")),
    ];
    let result = fast(|| try_call("regexCapture", &arguments));
    assert_eq!(result.unwrap_err(), FunctionError::OutOfSteps);

    // One search for each of 60,000 matches.
    let arguments = [
        ("value", s(&"a".repeat(60_000))),
        ("pattern", s("a")),
        ("replacement", s("")),
    ];
    let result = fast(|| try_call("regexReplace", &arguments));
    assert_eq!(result.unwrap_err(), FunctionError::OutOfSteps);
}

#[test]
fn searching_for_a_string_takes_linear_time() {
    // A naive search compares half of the needle at each position.
    let value = "a".repeat(40_000);
    let needle = "a".repeat(20_000) + "b";
    let split = [("value", s(&value)), ("separator", s(&needle))];
    assert_eq!(fast(|| call("split", &split)), format!("[{value:?}]"));
    let replace = [
        ("value", s(&value)),
        ("search", s(&needle)),
        ("replacement", s("x")),
    ];
    assert_eq!(fast(|| call("replace", &replace)), format!("{value:?}"));
}
