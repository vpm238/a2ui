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

//! The engine's C interface. `include/craft.h` describes it for callers.
//!
//! All the engine's `unsafe` code is in this file. Text goes in as a pointer and a length in UTF-8,
//! and every call that gives something back returns a `CraftResult`, which the caller frees.
#![allow(unsafe_code)]

use std::cell::{RefCell, RefMut};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::ptr;
use std::sync::Arc;

#[cfg(feature = "source")]
use craft_core::bridge::compile;
use craft_core::bridge::{Engine, SurfaceHandle};

/// What a call gave: a payload, or an error message.
#[repr(C)]
pub struct CraftResult {
    /// 1 if the call worked, 0 if `data` is an error message.
    ok: u32,
    data: *mut u8,
    length: usize,
}

impl CraftResult {
    fn boxed(ok: bool, bytes: Vec<u8>) -> *mut CraftResult {
        let bytes = bytes.into_boxed_slice();
        let length = bytes.len();
        Box::into_raw(Box::new(CraftResult {
            ok: ok.into(),
            data: Box::into_raw(bytes).cast(),
            length,
        }))
    }

    /// # Safety
    /// `result` must come from `boxed`, and not be used again.
    unsafe fn take(result: *mut CraftResult) -> (bool, Vec<u8>) {
        let result = Box::from_raw(result);
        let bytes = ptr::slice_from_raw_parts_mut(result.data, result.length);
        (result.ok != 0, Box::from_raw(bytes).into_vec())
    }
}

/// Runs `body`, and turns a panic, which must not cross into C, into an error.
fn call<T: Into<Vec<u8>>>(body: impl FnOnce() -> Result<T, String>) -> *mut CraftResult {
    match catch_unwind(AssertUnwindSafe(body)) {
        Ok(Ok(output)) => CraftResult::boxed(true, output.into()),
        Ok(Err(message)) => CraftResult::boxed(false, message.into()),
        Err(_) => CraftResult::boxed(false, "The Craft engine failed; this is a bug.".into()),
    }
}

/// # Safety
/// `data` must point to `length` readable bytes, or be null with a `length` of 0.
unsafe fn bytes<'a>(data: *const u8, length: usize) -> &'a [u8] {
    if length == 0 {
        &[]
    } else {
        std::slice::from_raw_parts(data, length)
    }
}

/// # Safety
/// As for `bytes`.
unsafe fn text<'a>(data: *const u8, length: usize) -> Result<&'a str, String> {
    std::str::from_utf8(bytes(data, length)).map_err(|e| format!("The text is not UTF-8: {e}"))
}

// Memory.

/// Gives `length` bytes for the host to write its input into. The host frees them.
#[no_mangle]
pub extern "C" fn craft_alloc(length: usize) -> *mut u8 {
    Box::into_raw(vec![0u8; length].into_boxed_slice()).cast()
}

/// # Safety
/// `data` must come from `craft_alloc(length)`.
#[no_mangle]
pub unsafe extern "C" fn craft_free(data: *mut u8, length: usize) {
    drop(Box::from_raw(ptr::slice_from_raw_parts_mut(data, length)));
}

/// Makes a result for a host function to return.
///
/// # Safety
/// `data` must point to `length` bytes.
#[no_mangle]
pub unsafe extern "C" fn craft_result_new(
    ok: u32,
    data: *const u8,
    length: usize,
) -> *mut CraftResult {
    CraftResult::boxed(ok != 0, bytes(data, length).to_vec())
}

/// # Safety
/// `result` must come from this library, and not be used again.
#[no_mangle]
pub unsafe extern "C" fn craft_result_free(result: *mut CraftResult) {
    if !result.is_null() {
        drop(CraftResult::take(result));
    }
}

// The engine.

#[no_mangle]
pub extern "C" fn craft_engine_new() -> *mut Engine {
    Box::into_raw(Box::default())
}

/// Replaces the engine with a new one that has these limits.
///
/// # Safety
/// `engine` must be live, and the text valid.
#[no_mangle]
pub unsafe extern "C" fn craft_engine_set_limits(
    engine: *mut Engine,
    limits: *const u8,
    limits_length: usize,
) -> *mut CraftResult {
    call(|| {
        *engine = Engine::new(text(limits, limits_length)?)?;
        Ok("")
    })
}

/// # Safety
/// `engine` must come from `craft_engine_new`, and not be used again.
#[no_mangle]
pub unsafe extern "C" fn craft_engine_free(engine: *mut Engine) {
    drop(Box::from_raw(engine));
}

/// # Safety
/// `engine` must be live, and the texts valid.
#[no_mangle]
pub unsafe extern "C" fn craft_engine_set_building_blocks(
    engine: *mut Engine,
    library: *const u8,
    library_length: usize,
    widgets: *const u8,
    widgets_length: usize,
) -> *mut CraftResult {
    call(|| {
        let library = text(library, library_length)?;
        (*engine).set_building_blocks(library, text(widgets, widgets_length)?)?;
        Ok("")
    })
}

/// # Safety
/// `engine` must be live, and the text valid.
#[no_mangle]
pub unsafe extern "C" fn craft_engine_trust_library(
    engine: *mut Engine,
    library: *const u8,
    library_length: usize,
) -> *mut CraftResult {
    call(|| {
        (*engine).trust_library(text(library, library_length)?);
        Ok("")
    })
}

/// # Safety
/// `engine` must be live, and the texts valid.
#[no_mangle]
pub unsafe extern "C" fn craft_engine_limit_library(
    engine: *mut Engine,
    library: *const u8,
    library_length: usize,
    permissions: *const u8,
    permissions_length: usize,
) -> *mut CraftResult {
    call(|| {
        let library = text(library, library_length)?;
        (*engine).limit_library(library, text(permissions, permissions_length)?)?;
        Ok("")
    })
}

/// # Safety
/// `engine` must be live, and the texts valid.
#[cfg(feature = "source")]
#[no_mangle]
pub unsafe extern "C" fn craft_engine_add_source(
    engine: *mut Engine,
    library: *const u8,
    library_length: usize,
    source: *const u8,
    source_length: usize,
) -> *mut CraftResult {
    call(|| {
        let library = text(library, library_length)?;
        (*engine).add_source(library, text(source, source_length)?)?;
        Ok("")
    })
}

/// # Safety
/// `engine` must be live, and the inputs valid.
#[no_mangle]
pub unsafe extern "C" fn craft_engine_add_compiled(
    engine: *mut Engine,
    library: *const u8,
    library_length: usize,
    blob: *const u8,
    blob_length: usize,
) -> *mut CraftResult {
    call(|| {
        let library = text(library, library_length)?;
        (*engine).add_compiled(library, bytes(blob, blob_length))?;
        Ok("")
    })
}

/// Runs a host function: takes `context` and the arguments as JSON, and returns the result of
/// `craft_result_new`.
#[cfg(not(target_arch = "wasm32"))]
pub type CraftHostFunction =
    unsafe extern "C" fn(context: usize, arguments: *const u8, length: usize) -> *mut CraftResult;

// On the web, every host function is this import, and `context` tells them apart.
#[cfg(target_arch = "wasm32")]
#[link(wasm_import_module = "craft")]
extern "C" {
    fn craft_call_host(context: usize, arguments: *const u8, length: usize) -> *mut CraftResult;
}

/// # Safety
/// `engine` must be live, the texts valid, and `function` callable from any thread for as long as
/// the engine and its surfaces live.
#[no_mangle]
pub unsafe extern "C" fn craft_engine_set_function(
    engine: *mut Engine,
    library: *const u8,
    library_length: usize,
    name: *const u8,
    name_length: usize,
    parameters: *const u8,
    parameters_length: usize,
    #[cfg(not(target_arch = "wasm32"))] function: CraftHostFunction,
    context: usize,
) -> *mut CraftResult {
    call(|| {
        let library = text(library, library_length)?;
        let name = text(name, name_length)?;
        let parameters = text(parameters, parameters_length)?;
        let host = move |arguments: String| {
            #[cfg(target_arch = "wasm32")]
            let result = unsafe { craft_call_host(context, arguments.as_ptr(), arguments.len()) };
            #[cfg(not(target_arch = "wasm32"))]
            let result = unsafe { function(context, arguments.as_ptr(), arguments.len()) };
            if result.is_null() {
                return Err("it gave no result".into());
            }
            let (ok, bytes) = unsafe { CraftResult::take(result) };
            let output = String::from_utf8(bytes).map_err(|e| e.to_string())?;
            if ok {
                Ok(output)
            } else {
                Err(output)
            }
        };
        (*engine).set_function(library, name, parameters, Arc::new(host))?;
        Ok("")
    })
}

/// Compiles the source of a template library to the binary format.
///
/// # Safety
/// The text must be valid.
#[cfg(feature = "source")]
#[no_mangle]
pub unsafe extern "C" fn craft_compile(source: *const u8, length: usize) -> *mut CraftResult {
    call(|| compile(text(source, length)?))
}

// Surfaces.

/// A surface, and whether a call is using it.
pub type Surface = RefCell<SurfaceHandle>;

/// # Safety
/// `surface` must be live.
unsafe fn using<'a>(surface: *mut Surface) -> Result<RefMut<'a, SurfaceHandle>, String> {
    let surface = (*surface).try_borrow_mut();
    surface.map_err(|_| "A host function can't use the surface that called it".into())
}

/// Null if a name is not UTF-8.
///
/// # Safety
/// `engine` must be live, and the texts valid.
#[no_mangle]
pub unsafe extern "C" fn craft_surface_open(
    engine: *const Engine,
    library: *const u8,
    library_length: usize,
    widget: *const u8,
    widget_length: usize,
) -> *mut Surface {
    match (text(library, library_length), text(widget, widget_length)) {
        (Ok(library), Ok(widget)) => {
            Box::into_raw(Box::new(RefCell::new((*engine).open(library, widget))))
        }
        _ => ptr::null_mut(),
    }
}

/// # Safety
/// `surface` must come from `craft_surface_open`, and not be used again.
#[no_mangle]
pub unsafe extern "C" fn craft_surface_free(surface: *mut Surface) {
    if !surface.is_null() {
        drop(Box::from_raw(surface));
    }
}

/// # Safety
/// `surface` must be live, and the text valid.
#[no_mangle]
pub unsafe extern "C" fn craft_surface_set_arguments(
    surface: *mut Surface,
    arguments: *const u8,
    length: usize,
) -> *mut CraftResult {
    call(|| {
        using(surface)?.set_arguments(text(arguments, length)?)?;
        Ok("")
    })
}

/// # Safety
/// `surface` must be live, and the text valid.
#[no_mangle]
pub unsafe extern "C" fn craft_surface_set_data(
    surface: *mut Surface,
    data: *const u8,
    length: usize,
) -> *mut CraftResult {
    call(|| {
        using(surface)?.set_data(text(data, length)?)?;
        Ok("")
    })
}

/// Gives `true` or `false`: whether the surface must render again.
///
/// # Safety
/// `surface` must be live, and the text valid.
#[no_mangle]
pub unsafe extern "C" fn craft_surface_set_media(
    surface: *mut Surface,
    width: f64,
    height: f64,
    platform: *const u8,
    platform_length: usize,
    reduced_motion: u32,
) -> *mut CraftResult {
    call(|| {
        let platform = text(platform, platform_length)?;
        let changed = using(surface)?.set_media(width, height, platform, reduced_motion != 0)?;
        Ok(changed.to_string())
    })
}

/// # Safety
/// `surface` and `engine` must be live.
#[no_mangle]
pub unsafe extern "C" fn craft_surface_reload(
    surface: *mut Surface,
    engine: *const Engine,
) -> *mut CraftResult {
    call(|| {
        using(surface)?.reload(&*engine);
        Ok("")
    })
}

/// Gives a patch.
///
/// # Safety
/// `surface` must be live.
#[no_mangle]
pub unsafe extern "C" fn craft_surface_render(surface: *mut Surface) -> *mut CraftResult {
    call(|| Ok(using(surface)?.render()))
}

/// Gives a reaction: events, errors and a patch.
///
/// # Safety
/// `surface` must be live, and the text valid.
#[no_mangle]
pub unsafe extern "C" fn craft_surface_fire(
    surface: *mut Surface,
    handler: u32,
    arguments: *const u8,
    length: usize,
) -> *mut CraftResult {
    call(|| using(surface)?.fire(handler, text(arguments, length)?))
}

/// Gives a patch that shows one item of a builder.
///
/// # Safety
/// `surface` must be live, and the texts valid.
#[no_mangle]
pub unsafe extern "C" fn craft_surface_build(
    surface: *mut Surface,
    builder: u32,
    key: *const u8,
    key_length: usize,
    item: *const u8,
    item_length: usize,
) -> *mut CraftResult {
    call(|| using(surface)?.build(builder, text(key, key_length)?, text(item, item_length)?))
}

/// Gives a patch that lets go of one item of a builder.
///
/// # Safety
/// `surface` must be live, and the text valid.
#[no_mangle]
pub unsafe extern "C" fn craft_surface_release(
    surface: *mut Surface,
    builder: u32,
    key: *const u8,
    key_length: usize,
) -> *mut CraftResult {
    call(|| using(surface)?.release(builder, text(key, key_length)?))
}
