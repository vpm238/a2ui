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

//! What a function is, and the table of functions a template can call.

use std::fmt;
use std::sync::Arc;

use crate::limits::Limits;
use crate::map::{Map, Str};
use crate::value::{utf16_len, Value};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArgType {
    Number,
    String,
    Boolean,
    List,
    Any,
}

impl ArgType {
    pub fn accepts(self, value: &Value) -> bool {
        match self {
            ArgType::Number => value.is_number(),
            ArgType::String => matches!(value, Value::Str(_)),
            ArgType::Boolean => matches!(value, Value::Bool(_)),
            ArgType::List => matches!(value, Value::List(_)),
            ArgType::Any => true,
        }
    }
}

/// Why a function call failed. A function that merely has no answer returns `Value::Missing`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FunctionError {
    /// An argument the function rejects, such as a malformed regular expression.
    InvalidArgument(String),
    /// The function itself failed.
    Failed(String),
    /// The result would be longer than `max_string_bytes`.
    StringTooLong(String),
    /// The result would be nested deeper than `max_depth`.
    DepthExceeded(String),
    /// The render has used up its steps.
    OutOfSteps,
}

/// What a function may use while it runs.
pub struct Context<'a> {
    pub limits: &'a Limits,
    /// Counts steps of work against the render's budget; fails when it is used up.
    pub charge: &'a mut dyn FnMut(usize) -> Result<(), FunctionError>,
}

/// Counts work in units (characters looked at), and charges one step per 16 of them.
#[derive(Default)]
pub struct WorkMeter {
    units: usize,
}

impl WorkMeter {
    pub const UNITS_PER_STEP: usize = 16;

    pub fn count(&mut self, units: usize, context: &mut Context) -> Result<(), FunctionError> {
        let before = self.units / Self::UNITS_PER_STEP;
        self.units = self.units.saturating_add(units);
        let steps = self.units / Self::UNITS_PER_STEP - before;
        if steps > 0 {
            (context.charge)(steps)?;
        }
        Ok(())
    }
}

/// How many characters comparing `a` and `b` looks at.
pub fn equality_units(a: &Value, b: &Value) -> usize {
    match (a, b) {
        (Value::Str(a), Value::Str(b)) => utf16_len(a).min(utf16_len(b)),
        (Value::List(a), Value::List(b)) => a
            .iter()
            .zip(b.iter())
            .map(|(a, b)| equality_units(a, b))
            .sum(),
        (Value::Map(a), Value::Map(b)) => a
            .iter()
            .filter_map(|(k, v)| b.get(k).map(|w| utf16_len(k) + equality_units(v, w)))
            .sum(),
        _ => 0,
    }
}

/// A function's body. `arguments` holds every declared parameter: `Value::Missing` when not given.
pub type Body =
    dyn Fn(&Map<Value>, &mut Context) -> Result<Value, FunctionError> + Send + Sync + 'static;

/// A function that templates can call.
#[derive(Clone)]
pub struct Function {
    pub parameters: Arc<[(Str, ArgType)]>,
    pub body: Arc<Body>,
}

impl Function {
    pub fn new(
        parameters: &[(&str, ArgType)],
        body: impl Fn(&Map<Value>, &mut Context) -> Result<Value, FunctionError> + Send + Sync + 'static,
    ) -> Self {
        Function {
            parameters: parameters.iter().map(|(n, t)| ((*n).into(), *t)).collect(),
            body: Arc::new(body),
        }
    }

    pub fn has_parameter(&self, name: &str) -> bool {
        self.parameters.iter().any(|(n, _)| &**n == name)
    }
}

impl fmt::Debug for Function {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Function").field(&self.parameters).finish()
    }
}
