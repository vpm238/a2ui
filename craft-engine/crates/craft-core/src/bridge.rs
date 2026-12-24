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

//! The engine as other languages see it: strings, bytes and JSON in, JSON out.
//!
//! The WebAssembly, Swift, Kotlin and Dart bindings are thin wrappers around these two types.

use std::sync::Arc;

use crate::functions::{ArgType, Function, FunctionError};
use crate::json;
use crate::limits::Limits;
use crate::map::Map;
use crate::media::Media;
use crate::model::{LibraryName, Part};
use crate::registry::{Permissions, Registry};
use crate::runtime::{Runtime, Special};
use crate::surface::Surface;
use crate::value::Value;
use crate::{binary, text};

/// The registered templates and building blocks. Surfaces are opened from it.
pub struct Engine {
    registry: Registry,
}

/// A host function: takes its arguments as a JSON object, and returns JSON or an error message.
pub type HostFunction = Arc<dyn Fn(String) -> Result<String, String> + Send + Sync>;

type Result<T, E = String> = std::result::Result<T, E>;

impl Default for Engine {
    fn default() -> Self {
        let mut registry = Registry::default();
        registry.close();
        Engine { registry }
    }
}

impl Engine {
    /// `limits` is a JSON object such as `{"maxSteps": 50000}`; `{}` keeps the defaults.
    pub fn new(limits: &str) -> Result<Self> {
        let mut checked = Limits::default();
        for (name, value) in object(limits)?.iter() {
            match value {
                Value::Int(value) => checked.set(name, *value)?,
                _ => return Err(format!("{name} must be an integer")),
            }
        }
        let mut registry = Registry::new(checked);
        registry.close();
        Ok(Engine { registry })
    }

    /// Declares the host's building blocks: a JSON object from each name to its metadata, such as
    /// `{"Text": {"args": {"text": true}}}`. Templates can ask about the metadata.
    pub fn set_building_blocks(&mut self, library: &str, widgets: &str) -> Result<()> {
        let widgets = (*object(widgets)?).clone();
        self.registry
            .set_primitives(LibraryName::new(library), widgets);
        Ok(())
    }

    /// Lets the templates of a library use everything, also when the library is replaced. For
    /// templates that the app's own team writes. A library that is neither trusted nor limited may
    /// use nothing, not even building blocks.
    pub fn trust_library(&mut self, library: &str) {
        self.registry.trust(LibraryName::new(library));
    }

    /// Limits what the templates of a library may use: a JSON object such as
    /// `{"data": ["flight"], "events": ["changeFlight"], "imports": ["core"]}`. They may use nothing
    /// that is not in it.
    pub fn limit_library(&mut self, library: &str, permissions: &str) -> Result<()> {
        let mut allowed = Permissions::default();
        for (kind, names) in object(permissions)?.iter() {
            let set = match &**kind {
                "data" => &mut allowed.data,
                "events" => &mut allowed.events,
                "imports" => &mut allowed.imports,
                _ => return Err(format!("Unknown permission: {kind}")),
            };
            let Value::List(names) = names else {
                return Err(format!("{kind} must be a list of names"));
            };
            for name in names.iter() {
                let Value::Str(name) = name else {
                    return Err(format!("{kind} must be a list of names"));
                };
                set.insert(name.clone());
            }
        }
        self.registry
            .set_permissions(LibraryName::new(library), allowed);
        Ok(())
    }

    /// Registers the source of a template library.
    pub fn add_source(&mut self, library: &str, source: &str) -> Result<()> {
        let parsed = text::parse_library(source, self.registry.limits())
            .map_err(|e| format!("{library}: {e}"))?;
        self.add(library, parsed)
    }

    /// Registers a compiled template library, which loads faster.
    pub fn add_compiled(&mut self, library: &str, blob: &[u8]) -> Result<()> {
        let decoded = binary::decode_library(blob, self.registry.limits())
            .map_err(|e| format!("{library}: {e}"))?;
        self.add(library, decoded)
    }

    fn add(&mut self, library: &str, parsed: crate::model::Library) -> Result<()> {
        self.registry
            .set_library(LibraryName::new(library), parsed)
            .map_err(|e| format!("{library}: {e}"))
    }

    /// Registers a function that templates call as `library::name`. `parameters` is a JSON object
    /// from each parameter to its type: number, string, boolean, list or any.
    pub fn set_function(
        &mut self,
        library: &str,
        name: &str,
        parameters: &str,
        function: HostFunction,
    ) -> Result<()> {
        let parameters = object(parameters)?;
        let mut types = Vec::new();
        for (parameter, value) in parameters.iter() {
            let kind = match value {
                Value::Str(kind) => match &**kind {
                    "number" => ArgType::Number,
                    "string" => ArgType::String,
                    "boolean" => ArgType::Boolean,
                    "list" => ArgType::List,
                    "any" => ArgType::Any,
                    _ => return Err(format!("{parameter} has an unknown type: {kind}")),
                },
                _ => return Err(format!("The type of {parameter} must be a string")),
            };
            types.push((&**parameter, kind));
        }
        let body = Function::new(&types, move |arguments, _| {
            let mut input = String::new();
            json::write_map(arguments.iter(), &mut input, json::write);
            let output = function(input).map_err(FunctionError::Failed)?;
            json::parse(&output).map_err(FunctionError::Failed)
        });
        self.registry
            .add_function(LibraryName::new(library), name, body)
            .map_err(|e| e.to_string())
    }

    /// Opens a surface that shows a template.
    pub fn open(&self, library: &str, widget: &str) -> SurfaceHandle {
        let runtime = Runtime::new(self.registry.clone(), LibraryName::new(library), widget);
        SurfaceHandle {
            surface: Surface::new(runtime),
        }
    }
}

/// Compiles a template library to the binary format.
pub fn compile(source: &str) -> Result<Vec<u8>> {
    let library = text::parse_library(source, &Limits::default()).map_err(|e| e.to_string())?;
    binary::encode_library(&library).map_err(|e| e.to_string())
}

/// A template on screen. After any `set_...`, call `render`.
pub struct SurfaceHandle {
    surface: Surface,
}

impl SurfaceHandle {
    /// Sets the template's arguments, a JSON object. `{"$onHost": "id"}` stands for a handler of
    /// the host's: firing it gives `{"handler": "id"}`. `{"$hostWidget": "id"}` is a host view.
    pub fn set_arguments(&mut self, arguments: &str) -> Result<()> {
        let mut map = Map::new();
        for (name, value) in object(arguments)?.iter() {
            map.insert(name.clone(), host_argument(value));
        }
        self.surface.runtime().set_arguments(map);
        Ok(())
    }

    /// Sets what `data.…` reads.
    pub fn set_data(&mut self, data: &str) -> Result<()> {
        self.surface.runtime().set_data(json::parse(data)?);
        Ok(())
    }

    /// Sets the size of the surface in logical pixels, and what it runs on. True if that changes
    /// a size class, so that a render may give something new.
    pub fn set_media(
        &mut self,
        width: f64,
        height: f64,
        platform: &str,
        reduced_motion: bool,
    ) -> Result<bool> {
        let platform = Some(platform).filter(|p| !p.is_empty());
        let media = Media::from_size(width, height, platform, reduced_motion)?;
        Ok(self.surface.runtime().set_media(Some(media)))
    }

    /// Uses the libraries that `engine` has now, to reload templates that changed.
    pub fn reload(&mut self, engine: &Engine) {
        self.surface.runtime().set_registry(engine.registry.clone());
    }

    /// Renders, and returns the patch.
    pub fn render(&mut self) -> String {
        self.surface.render().to_json()
    }

    /// Fires a handler with the event's arguments, a JSON object such as `{"value": "text"}`.
    pub fn fire(&mut self, handler: u32, arguments: &str) -> Result<String> {
        let arguments = (*object(arguments)?).clone();
        Ok(self.surface.fire(handler, arguments).to_json())
    }

    /// Makes the view of a builder for one item. `key` is a JSON string or integer.
    pub fn build(&mut self, builder: u32, key: &str, item: &str) -> Result<String> {
        let patch = self
            .surface
            .build(builder, item_key(key)?, json::parse(item)?);
        Ok(patch.to_json())
    }

    /// Lets go of an item that is out of view.
    pub fn release(&mut self, builder: u32, key: &str) -> Result<String> {
        Ok(self.surface.release(builder, &item_key(key)?).to_json())
    }
}

fn object(text: &str) -> Result<Arc<Map<Value>>> {
    match json::parse(text)? {
        Value::Map(map) => Ok(map),
        _ => Err("Expected a JSON object".into()),
    }
}

fn item_key(key: &str) -> Result<Part> {
    match json::parse(key)? {
        Value::Str(key) => Ok(Part::Key(key)),
        Value::Int(i) => Ok(Part::Index(i)),
        _ => Err("An item's key must be a string or an integer".into()),
    }
}

/// Only a whole argument can stand for something of the host's: maps inside one may hold data
/// from an agent.
fn host_argument(value: &Value) -> Value {
    match value {
        Value::Map(map) if map.len() == 1 => match (map.get("$onHost"), map.get("$hostWidget")) {
            (Some(Value::Str(id)), _) => Special::host_handler(id),
            (_, Some(Value::Str(id))) => Special::host_widget(id),
            _ => value.clone(),
        },
        _ => value.clone(),
    }
}
