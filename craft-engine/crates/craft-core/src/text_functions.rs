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

//! The standard functions on text, on numbers in text and on dates.

use crate::functions::{ArgType, Context, Function, FunctionError, WorkMeter};
use crate::limits::truncated;
use crate::map::Map;
use crate::regex::{Pattern, Regex};
use crate::standard::{argument, display_string, simple, string};
use crate::value::{utf16_len, Value};

type Result<T> = std::result::Result<T, FunctionError>;

pub(crate) fn text_functions() -> [(&'static str, Function); 12] {
    [
        ("split", metered(["value", "separator"], split)),
        ("join", join()),
        (
            "replace",
            metered(["value", "search", "replacement"], replace),
        ),
        ("regex", regex_function(["value", "pattern"], regex_matches)),
        (
            "regexFind",
            regex_function(["value", "pattern"], regex_find),
        ),
        (
            "regexCapture",
            regex_function(["value", "pattern"], regex_capture),
        ),
        (
            "regexReplace",
            regex_function(["value", "pattern", "replacement"], regex_replace),
        ),
        (
            "toInt",
            metered(["value"], |[text], _| {
                let integer = Decimal::parse(text).and_then(|d| d.to_integer());
                Ok(integer.map_or(Value::Missing, Value::Int))
            }),
        ),
        (
            "toNumber",
            metered(["value"], |[text], work| match Decimal::parse(text) {
                Some(decimal) => decimal.to_number(work),
                None => Ok(Value::Missing),
            }),
        ),
        ("dateToDays", date_to_days()),
        ("daysToDate", days_to_date()),
        ("daysBetween", days_between()),
    ]
}

// --- Work -----------------------------------------------------------------------------------------

/// Counts the work of one call.
struct Work<'a, 'c> {
    meter: WorkMeter,
    context: &'a mut Context<'c>,
}

impl<'a, 'c> Work<'a, 'c> {
    fn new(context: &'a mut Context<'c>) -> Self {
        Work {
            meter: WorkMeter::default(),
            context,
        }
    }

    fn count(&mut self, units: usize) -> Result<()> {
        self.meter.count(units, self.context)
    }
}

fn string_parameters<const N: usize>(names: [&'static str; N]) -> [(&'static str, ArgType); N] {
    names.map(|name| (name, ArgType::String))
}

/// The string arguments called `names`, or `None` if any is missing.
fn strings<'a, const N: usize>(
    arguments: &'a Map<Value>,
    names: [&str; N],
) -> Option<[&'a str; N]> {
    let mut values = [""; N];
    for (value, name) in values.iter_mut().zip(names) {
        *value = string(arguments, name)?;
    }
    Some(values)
}

/// A function of strings, missing unless every one is given, that pays for their length first.
fn metered<const N: usize>(
    names: [&'static str; N],
    body: fn([&str; N], &mut Work) -> Result<Value>,
) -> Function {
    Function::new(&string_parameters(names), move |arguments, context| {
        let Some(values) = strings(arguments, names) else {
            return Ok(Value::Missing);
        };
        let mut work = Work::new(context);
        work.count(values.iter().map(|value| utf16_len(value)).sum())?;
        body(values, &mut work)
    })
}

/// A string built from left to right. Each piece is paid for, and fails if it makes the string
/// longer than `max_string_bytes`, before it is copied.
#[derive(Default)]
struct Output {
    text: String,
}

impl Output {
    fn write(&mut self, piece: &str, work: &mut Work) -> Result<()> {
        work.count(utf16_len(piece))?;
        let limit = work.context.limits.max_string_bytes;
        if self.text.len() + piece.len() > limit {
            return Err(FunctionError::StringTooLong(format!(
                "A function result is longer than {limit} bytes."
            )));
        }
        self.text.push_str(piece);
        Ok(())
    }

    fn finish(self) -> Value {
        Value::str(self.text)
    }
}

// --- Split, join, replace -------------------------------------------------------------------------

// The standard library's search is linear, whatever the strings: it is safe on hostile input.

fn split([value, separator]: [&str; 2], work: &mut Work) -> Result<Value> {
    let mut parts = Vec::new();
    let mut add = |part: &str| {
        work.count(utf16_len(part))?;
        parts.push(Value::str(part));
        Ok(())
    };
    if separator.is_empty() {
        // Into characters. `str::split` would also give an empty part at each end.
        for c in value.chars() {
            add(c.encode_utf8(&mut [0; 4]))?;
        }
    } else {
        value.split(separator).try_for_each(add)?;
    }
    Ok(Value::list(parts))
}

fn join() -> Function {
    let parameters = [("list", ArgType::List), ("separator", ArgType::String)];
    Function::new(&parameters, |arguments, context| {
        let (Value::List(list), Some(separator)) =
            (argument(arguments, "list"), string(arguments, "separator"))
        else {
            return Ok(Value::Missing);
        };
        let mut work = Work::new(context);
        work.count(utf16_len(separator))?;
        let mut output = Output::default();
        for (i, item) in list.iter().enumerate() {
            if i > 0 {
                output.write(separator, &mut work)?;
            }
            output.write(&display_string(item), &mut work)?;
        }
        Ok(output.finish())
    })
}

/// An empty `search` is found before every character and at the end.
fn replace([value, search, replacement]: [&str; 3], work: &mut Work) -> Result<Value> {
    let mut output = Output::default();
    let mut copied = 0;
    for (start, found) in value.match_indices(search) {
        output.write(&value[copied..start], work)?;
        output.write(replacement, work)?;
        copied = start + found.len();
    }
    output.write(&value[copied..], work)?;
    Ok(output.finish())
}

// --- Regex ----------------------------------------------------------------------------------------

/// A compiled pattern that pays for its searches.
struct Search<'p> {
    pattern: &'p Pattern,
    regex: Regex<'p>,
}

impl Search<'_> {
    /// Pays for a search through text of `length` UTF-16 units that reports `groups` groups.
    fn count(&self, length: usize, groups: usize, work: &mut Work) -> Result<()> {
        let units = (self.pattern.size() + 1)
            .saturating_mul(groups + 1)
            .saturating_mul(length + 1);
        work.count(units)
    }
}

/// A function of strings that include a `pattern`. A malformed pattern fails even if another
/// argument is missing.
fn regex_function<const N: usize>(
    names: [&'static str; N],
    body: fn(&Search, [&str; N], &mut Work) -> Result<Value>,
) -> Function {
    Function::new(&string_parameters(names), move |arguments, context| {
        let Some(source) = string(arguments, "pattern") else {
            return Ok(Value::Missing);
        };
        let pattern = Pattern::parse(source).map_err(|error| {
            FunctionError::InvalidArgument(format!(
                "The pattern \"{}\" is not in the regex dialect: {error}",
                truncated(source)
            ))
        })?;
        let mut work = Work::new(context);
        work.count(pattern.size() + 1 + pattern.class_ranges())?;
        let Some(values) = strings(arguments, names) else {
            return Ok(Value::Missing);
        };
        let search = Search {
            regex: pattern.compile(),
            pattern: &pattern,
        };
        body(&search, values, &mut work)
    })
}

fn regex_matches(search: &Search, [value, _]: [&str; 2], work: &mut Work) -> Result<Value> {
    search.count(utf16_len(value), 0, work)?;
    Ok(Value::Bool(search.regex.is_match(value, 0)))
}

fn regex_find(search: &Search, [value, _]: [&str; 2], work: &mut Work) -> Result<Value> {
    search.count(utf16_len(value), 0, work)?;
    let found = search.regex.find(value, 0);
    Ok(found.map_or(Value::Missing, |found| Value::str(&value[found])))
}

fn regex_capture(search: &Search, [value, _]: [&str; 2], work: &mut Work) -> Result<Value> {
    search.count(utf16_len(value), search.pattern.group_count(), work)?;
    let Some(captures) = search.regex.captures(value, 0) else {
        return Ok(Value::Missing);
    };
    // The first is the whole match.
    let groups = captures.into_iter().skip(1);
    Ok(Value::list(
        groups
            .map(|group| group.map_or(Value::Missing, |group| Value::str(&value[group])))
            .collect(),
    ))
}

fn regex_replace(
    search: &Search,
    [value, _, replacement]: [&str; 3],
    work: &mut Work,
) -> Result<Value> {
    let mut output = Output::default();
    let mut copied = 0;
    let mut start = 0;
    let mut units_left = utf16_len(value);
    loop {
        search.count(units_left, 0, work)?;
        let Some(found) = search.regex.find(value, start) else {
            break;
        };
        output.write(&value[copied..found.start], work)?;
        output.write(replacement, work)?;
        copied = found.end;
        // After an empty match, the next search starts one character further.
        let mut next = found.end;
        if found.is_empty() {
            let Some(c) = value[found.end..].chars().next() else {
                break;
            };
            next += c.len_utf8();
        }
        units_left -= utf16_len(&value[start..next]);
        start = next;
    }
    output.write(&value[copied..], work)?;
    Ok(output.finish())
}

// --- Numbers in text ------------------------------------------------------------------------------

/// A decimal number as written: `[+-]digits[.digits][e[+-]digits]`.
struct Decimal {
    negative: bool,
    /// The significant digits, without zeros at either end; empty for zero.
    digits: String,
    /// The power of ten that `digits`, read as an integer, is multiplied by.
    exponent: i64,
    /// Whether it is written without a point or an exponent.
    is_integer: bool,
}

/// Splits `text` after its leading ASCII digits.
fn split_digits(text: &str) -> (&str, &str) {
    let end = text.bytes().take_while(u8::is_ascii_digit).count();
    text.split_at(end)
}

/// Splits an optional sign off `text`; the flag is whether it is `-`.
fn split_sign(text: &str) -> (bool, &str) {
    match text.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, text.strip_prefix('+').unwrap_or(text)),
    }
}

impl Decimal {
    /// Exponents are clamped here, far beyond those of any double.
    const MAX_EXPONENT: i64 = 1_000_000_000;

    /// How many digits the reference engine keeps; no more than 767 can decide how a double rounds.
    const MAX_DIGITS: usize = 800;

    fn parse(text: &str) -> Option<Self> {
        let (negative, rest) = split_sign(text);
        let (whole, rest) = split_digits(rest);
        let (fraction, rest) = match rest.strip_prefix('.') {
            Some(rest) => split_digits(rest),
            None => ("", rest),
        };
        if whole.is_empty() && fraction.is_empty() {
            return None;
        }
        let mut exponent = 0;
        if let Some(rest) = rest.strip_prefix(['e', 'E']) {
            let (negative, digits) = split_sign(rest);
            if digits.is_empty() || !split_digits(digits).1.is_empty() {
                return None;
            }
            exponent = digits.bytes().fold(0, |value, digit| {
                (value * 10 + i64::from(digit - b'0')).min(Self::MAX_EXPONENT)
            });
            if negative {
                exponent = -exponent;
            }
        } else if !rest.is_empty() {
            return None;
        }

        let all = [whole, fraction].concat();
        let significant = all.trim_end_matches('0');
        exponent += (all.len() - significant.len()) as i64 - fraction.len() as i64;
        let digits = significant.trim_start_matches('0').to_owned();
        Some(Decimal {
            negative,
            exponent: if digits.is_empty() { 0 } else { exponent },
            digits,
            is_integer: text.bytes().all(|b| !matches!(b, b'.' | b'e' | b'E')),
        })
    }

    /// The number of digits before the point, negative for a fraction that starts with zeros.
    fn magnitude(&self) -> i64 {
        self.digits.len() as i64 + self.exponent
    }

    /// The value, if it is written as an integer and fits in an `i64`.
    fn to_integer(&self) -> Option<i64> {
        if !self.is_integer || self.magnitude() > 19 {
            return None;
        }
        if self.digits.is_empty() {
            return Some(0);
        }
        // At most 19 digits, so this cannot overflow.
        let digits: i128 = self.digits.parse().ok()?;
        let value = digits * 10_i128.pow(u32::try_from(self.exponent).ok()?);
        i64::try_from(if self.negative { -value } else { value }).ok()
    }

    /// An integer if it is one, otherwise the nearest double, or missing when that is infinite.
    fn to_number(&self, work: &mut Work) -> Result<Value> {
        if let Some(integer) = self.to_integer() {
            return Ok(Value::Int(integer));
        }
        let signed = |number: f64| Value::Double(if self.negative { -number } else { number });
        if self.digits.is_empty() || self.magnitude() < -324 {
            return Ok(signed(0.0));
        }
        if self.magnitude() > 310 {
            return Ok(Value::Missing);
        }
        // The reference engine drops digits that can't decide the rounding (a 1 stands for them),
        // and charges for the power of ten it then scales by.
        let dropped = self.digits.len().saturating_sub(Self::MAX_DIGITS + 1);
        work.count((self.exponent + dropped as i64).unsigned_abs() as usize)?;
        // The standard library rounds correctly, whatever the number of digits.
        let number = format!("{}e{}", self.digits, self.exponent).parse::<f64>();
        Ok(match number {
            Ok(number) if number.is_finite() => signed(number),
            _ => Value::Missing,
        })
    }
}

// --- Dates ----------------------------------------------------------------------------------------

/// The day numbers of 0000-01-01 and 9999-12-31, counted from 1970-01-01.
const FIRST_DAY: i64 = -719_528;
const LAST_DAY: i64 = 2_932_896;

const DAYS_PER_ERA: i64 = 146_097;
/// From 0000-03-01, where the first era starts, to 1970-01-01.
const EPOCH: i64 = 719_468;

fn date_to_days() -> Function {
    simple(&[("value", ArgType::String)], |arguments| {
        let days = string(arguments, "value").and_then(parse_date);
        days.map_or(Value::Missing, Value::Int)
    })
}

fn days_to_date() -> Function {
    simple(&[("value", ArgType::Number)], |arguments| {
        let days = match argument(arguments, "value") {
            Value::Int(days) => *days,
            // The cast saturates, which is still outside the range of dates.
            Value::Double(days) if days.trunc() == *days => *days as i64,
            _ => return Value::Missing,
        };
        if (FIRST_DAY..=LAST_DAY).contains(&days) {
            Value::str(format_date(days))
        } else {
            Value::Missing
        }
    })
}

fn days_between() -> Function {
    let parameters = string_parameters(["from", "to"]);
    simple(&parameters, |arguments| {
        let day = |name| string(arguments, name).and_then(parse_date);
        match (day("from"), day("to")) {
            (Some(from), Some(to)) => Value::Int(to - from),
            _ => Value::Missing,
        }
    })
}

/// The day number of a `YYYY-MM-DD` date that exists.
fn parse_date(text: &str) -> Option<i64> {
    let bytes = text.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return None;
    }
    let number = |digits: &[u8]| {
        digits.iter().try_fold(0, |value, byte| {
            byte.is_ascii_digit()
                .then(|| value * 10 + i64::from(byte - b'0'))
        })
    };
    let (year, month, day) = (
        number(&bytes[..4])?,
        number(&bytes[5..7])?,
        number(&bytes[8..])?,
    );
    let is_leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let month_length = match month {
        2 if is_leap => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        1..=12 => 31,
        _ => return None,
    };
    (1..=month_length)
        .contains(&day)
        .then(|| days_from_civil(year, month, day))
}

// Howard Hinnant's algorithms, https://howardhinnant.github.io/date_algorithms.html. Years start in
// March, so that a leap day is the last day of its year; an era is 400 years.

fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let year_of_era = year.rem_euclid(400);
    let day_of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * DAYS_PER_ERA + day_of_era - EPOCH
}

fn format_date(days: i64) -> String {
    let days = days + EPOCH;
    let era = days.div_euclid(DAYS_PER_ERA);
    let day_of_era = days.rem_euclid(DAYS_PER_ERA);
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_from_march = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_from_march + 2) / 5 + 1;
    let month = (month_from_march + 2) % 12 + 1;
    let year = era * 400 + year_of_era + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}")
}
