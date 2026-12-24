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

//! Calls the C interface as another language does.
#![allow(unsafe_code)]

use craft::*;

/// `CraftResult` as include/craft.h declares it.
#[repr(C)]
struct View {
    ok: u32,
    data: *const u8,
    length: usize,
}

fn read(result: *mut CraftResult) -> Result<String, String> {
    unsafe {
        let view = &*result.cast::<View>();
        let bytes = std::slice::from_raw_parts(view.data, view.length).to_vec();
        let ok = view.ok == 1;
        craft_result_free(result);
        let text = String::from_utf8(bytes).unwrap();
        if ok {
            Ok(text)
        } else {
            Err(text)
        }
    }
}

/// Passes a string as a pointer and a length.
macro_rules! call {
    ($function:ident($first:expr $(, $text:expr)*)) => {
        read(unsafe { $function($first $(, $text.as_ptr(), $text.len())*) })
    };
}

unsafe extern "C" fn price(
    context: usize,
    arguments: *const u8,
    length: usize,
) -> *mut CraftResult {
    let arguments = std::slice::from_raw_parts(arguments, length);
    let (ok, output) = match arguments {
        br#"{"cents":1999}"# => (1, format!("\"{context} coins\"")),
        _ => (0, "too cheap".to_string()),
    };
    craft_result_new(ok, output.as_ptr(), output.len())
}

#[test]
fn shows_a_template_and_calls_the_host() {
    let engine = craft_engine_new();
    let blocks = r#"{"Text":{},"Button":{}}"#;
    call!(craft_engine_set_building_blocks(engine, "core", blocks)).unwrap();
    let (library, name, parameters) = ("fmt", "price", r#"{"cents":"number"}"#);
    read(unsafe {
        craft_engine_set_function(
            engine,
            library.as_ptr(),
            library.len(),
            name.as_ptr(),
            name.len(),
            parameters.as_ptr(),
            parameters.len(),
            price,
            20,
        )
    })
    .unwrap();
    let source = r#"
        import core; import fmt;
        widget root { on: false } = Button(
          child: Text(text: fmt::price(cents: args.cents)),
          onPressed: [set state.on = not(value: state.on), event "pressed" {on: state.on}],
        );"#;
    call!(craft_engine_add_source(engine, "main", source)).unwrap();
    call!(craft_engine_trust_library(engine, "main")).unwrap();

    let (library, widget) = ("main", "root");
    let surface = unsafe {
        let (library, length) = (library.as_ptr(), library.len());
        craft_surface_open(engine, library, length, widget.as_ptr(), widget.len())
    };
    // The surface has what it needs of the engine.
    unsafe { craft_engine_free(engine) };

    call!(craft_surface_set_arguments(surface, r#"{"cents":1999}"#)).unwrap();
    let patch = call!(craft_surface_render(surface)).unwrap();
    assert!(patch.contains(r#""text":"20 coins""#), "{patch}");
    let handler = patch.split(r#"{"$handler":"#).nth(1).unwrap();
    let handler: u32 = handler.split('}').next().unwrap().parse().unwrap();
    let arguments = "{}";
    let reaction =
        read(unsafe { craft_surface_fire(surface, handler, arguments.as_ptr(), arguments.len()) });
    assert!(reaction.unwrap().contains(r#""event":"pressed""#));

    call!(craft_surface_set_arguments(surface, r#"{"cents":1}"#)).unwrap();
    let patch = call!(craft_surface_render(surface)).unwrap();
    assert!(patch.contains("too cheap"), "{patch}");
    unsafe { craft_surface_free(surface) };
}

#[test]
fn bad_input_gives_an_error() {
    let engine = craft_engine_new();
    let not_utf8 = [0xffu8];
    let error = call!(craft_engine_add_source(engine, "main", not_utf8));
    assert!(error.unwrap_err().contains("UTF-8"));
    let error = call!(craft_engine_add_compiled(engine, "main", b"nonsense"));
    assert!(error.is_err());
    assert!(call!(craft_engine_set_limits(engine, "[]")).is_err());
    let surface = unsafe { craft_surface_open(engine, not_utf8.as_ptr(), 1, not_utf8.as_ptr(), 1) };
    assert!(surface.is_null());
    unsafe { craft_surface_free(surface) };
    unsafe { craft_engine_free(engine) };
}

unsafe extern "C" fn nested(surface: usize, _: *const u8, _: usize) -> *mut CraftResult {
    let surface = *(surface as *const *mut Surface);
    let error = read(craft_surface_render(surface)).unwrap_err();
    craft_result_new(0, error.as_ptr(), error.len())
}

#[test]
fn a_nested_call_gives_an_error() {
    let engine = craft_engine_new();
    let mut surface: *mut Surface = std::ptr::null_mut();
    let place = &raw mut surface;
    call!(craft_engine_set_building_blocks(engine, "core", "{}")).unwrap();
    let (name, none) = ("f", "{}");
    read(unsafe {
        let name = (name.as_ptr(), name.len());
        let place = place as usize;
        craft_engine_set_function(
            engine,
            name.0,
            name.1,
            name.0,
            name.1,
            none.as_ptr(),
            2,
            nested,
            place,
        )
    })
    .unwrap();
    let source = "import core; import f; widget f = f::f();";
    call!(craft_engine_add_source(engine, "main", source)).unwrap();
    call!(craft_engine_trust_library(engine, "main")).unwrap();
    unsafe {
        *place = craft_surface_open(engine, "main".as_ptr(), 4, name.as_ptr(), 1);
        let patch = read(craft_surface_render(*place)).unwrap();
        assert!(patch.contains("can't use the surface"), "{patch}");
        craft_surface_free(*place);
        craft_engine_free(engine);
    }
}
