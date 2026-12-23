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

//! The values templates compute with.

use std::cmp::Ordering;
use std::sync::Arc;

use crate::map::{Map, Str};
use crate::runtime::Special;

/// A value. Cloning is cheap: strings, lists and maps are shared.
#[derive(Clone, Debug, Default)]
pub enum Value {
    /// Craft's `absent`: a value that isn't there.
    #[default]
    Missing,
    Bool(bool),
    Int(i64),
    Double(f64),
    Str(Str),
    List(Arc<Vec<Value>>),
    Map(Arc<Map<Value>>),
    /// Something only the runtime makes or takes: a widget, a handler, a builder.
    Special(Arc<Special>),
}

impl Value {
    pub fn str(text: impl Into<Str>) -> Self {
        Value::Str(text.into())
    }

    pub fn list(items: Vec<Value>) -> Self {
        Value::List(Arc::new(items))
    }

    pub fn map(map: Map<Value>) -> Self {
        Value::Map(Arc::new(map))
    }

    pub fn is_missing(&self) -> bool {
        matches!(self, Value::Missing)
    }

    pub fn is_number(&self) -> bool {
        match self {
            Value::Int(_) => true,
            Value::Double(d) => !d.is_nan(),
            _ => false,
        }
    }
}

/// The length in UTF-16 code units, which is how Craft counts a string's length.
pub fn utf16_len(text: &str) -> usize {
    // Every character but those of four bytes is one unit. Written so that it vectorizes: this
    // runs on every string that templates touch.
    let count = |test: fn(u8) -> bool| text.bytes().map(|b| usize::from(test(b))).sum::<usize>();
    count(|b| b & 0xC0 != 0x80) + count(|b| b >= 0xF0)
}

/// Equality as `equals` and `switch` see it: numbers compare by value, whatever their kind.
/// Special values are never equal to anything.
pub fn value_equals(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Missing, Value::Missing) => true,
        (Value::Bool(a), Value::Bool(b)) => a == b,
        (Value::Str(a), Value::Str(b)) => a == b,
        (Value::List(a), Value::List(b)) => {
            a.len() == b.len() && a.iter().zip(b.iter()).all(|(a, b)| value_equals(a, b))
        }
        (Value::Map(a), Value::Map(b)) => {
            a.len() == b.len()
                && a.iter()
                    .all(|(k, v)| b.get(k).is_some_and(|w| value_equals(v, w)))
        }
        _ => a.is_number() && b.is_number() && compare_numbers(a, b) == Ordering::Equal,
    }
}

/// Orders two numbers by exact value: `9007199254740993` is greater than `9007199254740992.0`.
/// Anything that isn't a number compares equal; callers check first.
pub fn compare_numbers(a: &Value, b: &Value) -> Ordering {
    match (a, b) {
        (Value::Int(a), Value::Int(b)) => a.cmp(b),
        (Value::Double(a), Value::Double(b)) => a.partial_cmp(b).unwrap_or(Ordering::Equal),
        (Value::Double(d), Value::Int(i)) => compare_double_int(*d, *i),
        (Value::Int(i), Value::Double(d)) => compare_double_int(*d, *i).reverse(),
        _ => Ordering::Equal,
    }
}

fn compare_double_int(d: f64, i: i64) -> Ordering {
    const TWO_63: f64 = 9_223_372_036_854_775_808.0;
    if d >= TWO_63 {
        return Ordering::Greater;
    }
    if d < -TWO_63 {
        return Ordering::Less;
    }
    let floor = d.floor();
    (floor as i64).cmp(&i).then(if d > floor {
        Ordering::Greater
    } else {
        Ordering::Equal
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_compare_exactly() {
        let big = Value::Int(9_007_199_254_740_993);
        let double = Value::Double(9_007_199_254_740_992.0);
        assert_eq!(compare_numbers(&big, &double), Ordering::Greater);
        assert!(value_equals(&Value::Int(1), &Value::Double(1.0)));
        assert!(!value_equals(
            &Value::Double(f64::NAN),
            &Value::Double(f64::NAN)
        ));
        assert_eq!(
            compare_numbers(&Value::Int(-3), &Value::Double(-2.5)),
            Ordering::Less
        );
    }

    #[test]
    fn length_counts_utf16_units() {
        assert_eq!(utf16_len("a😀é"), 4);
    }
}
