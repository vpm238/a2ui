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

//! The engine for Swift and Kotlin. UniFFI generates both languages' bindings from this file.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use craft_core::bridge;

uniffi::setup_scaffolding!("craft");

#[derive(Debug, uniffi::Error)]
#[uniffi(flat_error)]
pub enum CraftError {
    Failed(String),
}

impl std::fmt::Display for CraftError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let CraftError::Failed(message) = self;
        f.write_str(message)
    }
}

impl std::error::Error for CraftError {}

impl From<String> for CraftError {
    fn from(message: String) -> Self {
        CraftError::Failed(message)
    }
}

type Result<T> = std::result::Result<T, CraftError>;

/// A function of the app's that templates can call.
#[uniffi::export(with_foreign)]
pub trait HostFunction: Send + Sync {
    /// Takes the arguments as a JSON object, and returns JSON.
    fn call(&self, arguments: String) -> Result<String>;
}

impl From<uniffi::UnexpectedUniFFICallbackError> for CraftError {
    fn from(error: uniffi::UnexpectedUniFFICallbackError) -> Self {
        CraftError::Failed(error.reason)
    }
}

/// The registered templates, building blocks and functions.
#[derive(uniffi::Object)]
pub struct CraftEngine {
    engine: Mutex<bridge::Engine>,
}

#[uniffi::export]
impl CraftEngine {
    #[uniffi::constructor]
    pub fn new() -> Arc<Self> {
        Arc::new(CraftEngine {
            engine: Mutex::default(),
        })
    }

    /// An engine with other limits, a JSON object such as `{"maxSteps": 50000}`.
    #[uniffi::constructor]
    pub fn with_limits(limits: String) -> Result<Arc<Self>> {
        let engine = bridge::Engine::new(&limits)?;
        Ok(Arc::new(CraftEngine {
            engine: Mutex::new(engine),
        }))
    }

    /// Declares the app's building blocks: a JSON object from each name to its metadata.
    pub fn set_building_blocks(&self, library: String, widgets: String) -> Result<()> {
        Ok(self.lock().set_building_blocks(&library, &widgets)?)
    }

    /// Registers the source of a template library.
    pub fn add_source(&self, library: String, source: String) -> Result<()> {
        Ok(self.lock().add_source(&library, &source)?)
    }

    /// Registers a compiled template library, which loads faster.
    pub fn add_compiled(&self, library: String, blob: Vec<u8>) -> Result<()> {
        Ok(self.lock().add_compiled(&library, &blob)?)
    }

    /// Registers a function that templates call as `library::name`. `parameters` is a JSON object
    /// from each parameter to its type: number, string, boolean, list or any.
    pub fn set_function(
        &self,
        library: String,
        name: String,
        parameters: String,
        function: Arc<dyn HostFunction>,
    ) -> Result<()> {
        let body = move |arguments| function.call(arguments).map_err(|e| e.to_string());
        Ok(self
            .lock()
            .set_function(&library, &name, &parameters, Arc::new(body))?)
    }

    /// Opens a surface that shows a template.
    pub fn open(&self, library: String, widget: String) -> Arc<CraftSurface> {
        Arc::new(CraftSurface {
            surface: Mutex::new(self.lock().open(&library, &widget)),
        })
    }
}

impl CraftEngine {
    fn lock(&self) -> MutexGuard<'_, bridge::Engine> {
        self.engine.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// One template on screen. After any `set...`, call `render`. Patches and reactions are JSON; see
/// docs/patch-format.md.
#[derive(uniffi::Object)]
pub struct CraftSurface {
    surface: Mutex<bridge::SurfaceHandle>,
}

#[uniffi::export]
impl CraftSurface {
    /// Sets the template's arguments, a JSON object.
    pub fn set_arguments(&self, arguments: String) -> Result<()> {
        Ok(self.lock().set_arguments(&arguments)?)
    }

    /// Sets what `data.…` reads.
    pub fn set_data(&self, data: String) -> Result<()> {
        Ok(self.lock().set_data(&data)?)
    }

    /// Sets the surface's size in points or dp. True if the surface must render again.
    pub fn set_media(
        &self,
        width: f64,
        height: f64,
        platform: String,
        reduced_motion: bool,
    ) -> Result<bool> {
        Ok(self
            .lock()
            .set_media(width, height, &platform, reduced_motion)?)
    }

    /// Uses what `engine` has now.
    pub fn reload(&self, engine: Arc<CraftEngine>) {
        self.lock().reload(&engine.lock());
    }

    /// Renders, and returns a patch.
    pub fn render(&self) -> String {
        self.lock().render()
    }

    /// Fires a handler, and returns a reaction.
    pub fn fire(&self, handler: u32, arguments: String) -> Result<String> {
        Ok(self.lock().fire(handler, &arguments)?)
    }

    /// Returns a patch that shows one item of a builder. `key` is a JSON string or integer.
    pub fn build(&self, builder: u32, key: String, item: String) -> Result<String> {
        Ok(self.lock().build(builder, &key, &item)?)
    }

    /// Returns a patch that lets go of one item of a builder.
    pub fn release(&self, builder: u32, key: String) -> Result<String> {
        Ok(self.lock().release(builder, &key)?)
    }
}

impl CraftSurface {
    fn lock(&self) -> MutexGuard<'_, bridge::SurfaceHandle> {
        self.surface.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Compiles a template library to the binary format.
#[uniffi::export]
pub fn compile(source: String) -> Result<Vec<u8>> {
    Ok(bridge::compile(&source)?)
}
