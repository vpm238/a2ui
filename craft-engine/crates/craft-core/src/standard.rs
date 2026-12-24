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

//! The functions every template can call.

use std::borrow::Cow;
use std::cmp::Ordering;

use crate::functions::{equality_units, ArgType, Context, Function, FunctionError, WorkMeter};
use crate::map::Map;
use crate::text_functions::text_functions;
use crate::value::{compare_numbers, utf16_len, value_equals, Value};

/// The standard functions, by name, in the order the reference engine lists them.
pub fn standard_functions() -> Map<Function> {
    let functions = [
        ("add", arithmetic(i64::checked_add, |a, b| a + b)),
        ("subtract", arithmetic(i64::checked_sub, |a, b| a - b)),
        ("multiply", arithmetic(i64::checked_mul, |a, b| a * b)),
        ("divide", divide()),
        ("mod", modulo()),
        ("min", pick(Ordering::is_le)),
        ("max", pick(Ordering::is_ge)),
        ("abs", abs()),
        ("round", to_integer(f64::round)),
        ("floor", to_integer(f64::floor)),
        ("ceil", to_integer(f64::ceil)),
        ("greaterThan", comparison(Ordering::is_gt)),
        ("lessThan", comparison(Ordering::is_lt)),
        ("greaterThanOrEqual", comparison(Ordering::is_ge)),
        ("lessThanOrEqual", comparison(Ordering::is_le)),
        ("equals", equality(true)),
        ("notEquals", equality(false)),
        ("and", logic(|a, b| a && b)),
        ("or", logic(|a, b| a || b)),
        ("not", not()),
        ("concat", concat()),
        ("trim", trim()),
        ("length", length()),
        ("contains", contains()),
        ("listWith", list_with()),
        ("listWithout", list_without()),
        ("isSet", is_set()),
        ("orElse", or_else()),
    ];
    named(functions.into_iter().chain(text_functions()))
}

/// The functions on media values, such as `atLeast(a: media.width, b: "medium")`.
pub fn media_functions() -> Map<Function> {
    let at_least = simple(
        &[("a", ArgType::String), ("b", ArgType::String)],
        |arguments| match (width_rank(arguments, "a"), width_rank(arguments, "b")) {
            (Some(a), Some(b)) => Value::Bool(a >= b),
            _ => Value::Missing,
        },
    );
    named([("atLeast", at_least)])
}

fn named(functions: impl IntoIterator<Item = (&'static str, Function)>) -> Map<Function> {
    functions
        .into_iter()
        .map(|(name, function)| (name.into(), function))
        .collect()
}

fn width_rank(arguments: &Map<Value>, name: &str) -> Option<usize> {
    let class = string(arguments, name)?;
    ["compact", "medium", "expanded", "large", "extraLarge"]
        .iter()
        .position(|c| *c == class)
}

// --- Helpers --------------------------------------------------------------------------------------

/// A function that cannot fail and does a constant amount of work.
pub(crate) fn simple(
    parameters: &[(&str, ArgType)],
    body: impl Fn(&Map<Value>) -> Value + Send + Sync + 'static,
) -> Function {
    Function::new(parameters, move |arguments, _| Ok(body(arguments)))
}

pub(crate) fn argument<'a>(arguments: &'a Map<Value>, name: &str) -> &'a Value {
    arguments.get(name).unwrap_or(&Value::Missing)
}

pub(crate) fn string<'a>(arguments: &'a Map<Value>, name: &str) -> Option<&'a str> {
    match argument(arguments, name) {
        Value::Str(text) => Some(text),
        _ => None,
    }
}

/// How `concat` and `join` show a value: lists, maps and missing values show as nothing.
pub fn display_string(value: &Value) -> Cow<'_, str> {
    match value {
        Value::Str(text) => Cow::Borrowed(text),
        Value::Int(number) => Cow::Owned(number.to_string()),
        Value::Double(number) => Cow::Owned(number_to_display_string(*number)),
        Value::Bool(true) => Cow::Borrowed("true"),
        Value::Bool(false) => Cow::Borrowed("false"),
        Value::Missing | Value::List(_) | Value::Map(_) | Value::Special(_) => Cow::Borrowed(""),
    }
}

/// Shows a double as JavaScript does, with the fewest digits that read back as the same number.
pub fn number_to_display_string(number: f64) -> String {
    if number.is_nan() {
        "NaN".into()
    } else if number.is_infinite() {
        let text = if number > 0.0 {
            "Infinity"
        } else {
            "-Infinity"
        };
        text.into()
    } else if number == 0.0 {
        // Also for negative zero.
        "0".into()
    } else if (1e-6..1e21).contains(&number.abs()) {
        let shortest = number.to_string();
        match decimals(&shortest) {
            0 => shortest,
            decimals => even_of_two(number, shortest, format!("{number:.decimals$}")),
        }
    } else {
        let shortest = format!("{number:e}");
        let decimals = decimals(&shortest);
        let text = even_of_two(number, shortest, format!("{number:.decimals$e}"));
        if text.contains("e-") {
            text
        } else {
            text.replace('e', "e+")
        }
    }
}

/// How many digits follow the point.
fn decimals(number: &str) -> usize {
    let fraction = number.split_once('.').map_or("", |(_, fraction)| fraction);
    fraction.bytes().take_while(u8::is_ascii_digit).count()
}

/// Two results can be equally short and equally near, as for 1323488303902942.25. JavaScript takes
/// the even one, which rounding to as many digits gives, but the standard library may not.
fn even_of_two(number: f64, shortest: String, rounded: String) -> String {
    if rounded.parse() == Ok(number) {
        rounded
    } else {
        shortest
    }
}

// --- Numbers --------------------------------------------------------------------------------------

const TWO_NUMBERS: &[(&str, ArgType)] = &[("a", ArgType::Number), ("b", ArgType::Number)];
const ONE_NUMBER: &[(&str, ArgType)] = &[("value", ArgType::Number)];

fn to_double(value: &Value) -> Option<f64> {
    match value {
        Value::Int(number) => Some(*number as f64),
        Value::Double(number) => Some(*number),
        _ => None,
    }
}

/// A double, or missing when it is infinite or NaN.
fn finite(number: f64) -> Value {
    if number.is_finite() {
        Value::Double(number)
    } else {
        Value::Missing
    }
}

/// `double` of two numbers, both converted to doubles.
fn on_doubles(a: &Value, b: &Value, double: fn(f64, f64) -> f64) -> Value {
    match (to_double(a), to_double(b)) {
        (Some(a), Some(b)) => finite(double(a, b)),
        _ => Value::Missing,
    }
}

/// `int` of two integers, which gives `None` when the result doesn't fit; otherwise `double`.
fn arithmetic(int: fn(i64, i64) -> Option<i64>, double: fn(f64, f64) -> f64) -> Function {
    simple(TWO_NUMBERS, move |arguments| {
        match (argument(arguments, "a"), argument(arguments, "b")) {
            (Value::Int(a), Value::Int(b)) => int(*a, *b).map_or(Value::Missing, Value::Int),
            (a, b) => on_doubles(a, b, double),
        }
    })
}

/// Dividing by zero is infinite or NaN, and so missing.
fn divide() -> Function {
    simple(TWO_NUMBERS, |arguments| {
        on_doubles(
            argument(arguments, "a"),
            argument(arguments, "b"),
            |a, b| a / b,
        )
    })
}

/// The remainder that is never negative.
fn modulo() -> Function {
    arithmetic(
        |a, b| (b != 0).then(|| a.wrapping_rem_euclid(b)),
        // Adding zero turns a remainder of -0.0 into 0.0.
        |a, b| a.rem_euclid(b) + 0.0,
    )
}

/// `a` if it compares to `b` as `prefers_a` says, otherwise `b`.
fn pick(prefers_a: fn(Ordering) -> bool) -> Function {
    simple(TWO_NUMBERS, move |arguments| {
        let (a, b) = (argument(arguments, "a"), argument(arguments, "b"));
        if !a.is_number() || !b.is_number() {
            return Value::Missing;
        }
        match if prefers_a(compare_numbers(a, b)) {
            a
        } else {
            b
        } {
            Value::Double(number) => finite(*number),
            number => number.clone(),
        }
    })
}

fn abs() -> Function {
    simple(ONE_NUMBER, |arguments| match argument(arguments, "value") {
        Value::Int(number) => number.checked_abs().map_or(Value::Missing, Value::Int),
        Value::Double(number) => finite(number.abs()),
        _ => Value::Missing,
    })
}

fn to_integer(round: fn(f64) -> f64) -> Function {
    /// The first double above the range of an `i64`.
    const TWO_63: f64 = 9_223_372_036_854_775_808.0;
    simple(ONE_NUMBER, move |arguments| {
        match argument(arguments, "value") {
            Value::Int(number) => Value::Int(*number),
            Value::Double(number) => {
                let rounded = round(*number);
                if (-TWO_63..TWO_63).contains(&rounded) {
                    Value::Int(rounded as i64)
                } else {
                    Value::Missing
                }
            }
            _ => Value::Missing,
        }
    })
}

fn comparison(test: fn(Ordering) -> bool) -> Function {
    simple(TWO_NUMBERS, move |arguments| {
        let (a, b) = (argument(arguments, "a"), argument(arguments, "b"));
        if a.is_number() && b.is_number() {
            Value::Bool(test(compare_numbers(a, b)))
        } else {
            Value::Missing
        }
    })
}

// --- Equality and logic ---------------------------------------------------------------------------

const TWO_VALUES: &[(&str, ArgType)] = &[("a", ArgType::Any), ("b", ArgType::Any)];

fn equality(wanted: bool) -> Function {
    Function::new(TWO_VALUES, move |arguments, context| {
        let (a, b) = (argument(arguments, "a"), argument(arguments, "b"));
        WorkMeter::default().count(equality_units(a, b), context)?;
        Ok(Value::Bool(value_equals(a, b) == wanted))
    })
}

fn logic(combine: fn(bool, bool) -> bool) -> Function {
    simple(
        &[("a", ArgType::Boolean), ("b", ArgType::Boolean)],
        move |arguments| match (argument(arguments, "a"), argument(arguments, "b")) {
            (Value::Bool(a), Value::Bool(b)) => Value::Bool(combine(*a, *b)),
            _ => Value::Missing,
        },
    )
}

fn not() -> Function {
    simple(&[("value", ArgType::Boolean)], |arguments| {
        match argument(arguments, "value") {
            Value::Bool(value) => Value::Bool(!value),
            _ => Value::Missing,
        }
    })
}

// --- Strings --------------------------------------------------------------------------------------

fn concat() -> Function {
    Function::new(TWO_VALUES, |arguments, context| {
        let a = display_string(argument(arguments, "a"));
        let b = display_string(argument(arguments, "b"));
        WorkMeter::default().count(utf16_len(&a) + utf16_len(&b), context)?;
        Ok(Value::str([a, b].concat()))
    })
}

fn trim() -> Function {
    Function::new(&[("value", ArgType::String)], |arguments, context| {
        let Some(text) = string(arguments, "value") else {
            return Ok(Value::Missing);
        };
        WorkMeter::default().count(utf16_len(text), context)?;
        // The byte order mark isn't whitespace in Unicode, but is in the reference engine.
        Ok(Value::str(text.trim_matches(|c: char| {
            c.is_whitespace() || c == '\u{FEFF}'
        })))
    })
}

fn length() -> Function {
    simple(&[("value", ArgType::Any)], |arguments| {
        let length = match argument(arguments, "value") {
            Value::Str(text) => utf16_len(text),
            Value::List(items) => items.len(),
            _ => return Value::Missing,
        };
        Value::Int(length as i64)
    })
}

// --- Lists ----------------------------------------------------------------------------------------

const LIST_AND_VALUE: &[(&str, ArgType)] = &[("list", ArgType::List), ("value", ArgType::Any)];

/// The `list` argument, empty when missing, and the `value` argument, once comparing them is paid
/// for.
fn list_and_value<'a>(
    arguments: &'a Map<Value>,
    context: &mut Context,
) -> Result<(&'a [Value], &'a Value), FunctionError> {
    let list = match argument(arguments, "list") {
        Value::List(items) => items.as_slice(),
        _ => &[],
    };
    let value = argument(arguments, "value");
    let mut meter = WorkMeter::default();
    for item in list {
        meter.count(equality_units(item, value), context)?;
    }
    Ok((list, value))
}

/// A missing value is in no list, even one with missing items.
fn is_in(list: &[Value], value: &Value) -> bool {
    !value.is_missing() && list.iter().any(|item| value_equals(item, value))
}

fn contains() -> Function {
    Function::new(LIST_AND_VALUE, |arguments, context| {
        let (list, value) = list_and_value(arguments, context)?;
        Ok(Value::Bool(is_in(list, value)))
    })
}

fn list_with() -> Function {
    Function::new(LIST_AND_VALUE, |arguments, context| {
        let (list, value) = list_and_value(arguments, context)?;
        let mut result = list.to_vec();
        if !value.is_missing() && !is_in(list, value) {
            result.push(value.clone());
        }
        Ok(Value::list(result))
    })
}

fn list_without() -> Function {
    Function::new(LIST_AND_VALUE, |arguments, context| {
        let (list, value) = list_and_value(arguments, context)?;
        let keeps = |item: &&Value| value.is_missing() || !value_equals(item, value);
        Ok(Value::list(list.iter().filter(keeps).cloned().collect()))
    })
}

// --- Optional values ------------------------------------------------------------------------------

fn is_set() -> Function {
    simple(&[("value", ArgType::Any)], |arguments| {
        Value::Bool(!argument(arguments, "value").is_missing())
    })
}

fn or_else() -> Function {
    simple(
        &[("value", ArgType::Any), ("otherwise", ArgType::Any)],
        |arguments| match argument(arguments, "value") {
            Value::Missing => argument(arguments, "otherwise").clone(),
            value => value.clone(),
        },
    )
}
