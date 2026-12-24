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

//! Runs cards.js in QuickJS, built natively, which is what an app without a browser would embed.
use rquickjs::{CatchResultExt, Context, Function, Runtime};
use std::time::Instant;

/// The median time and the memory of an interpreter for each author, sharing nothing.
fn separate() {
    let make = || {
        let runtime = Runtime::new().unwrap();
        let context = Context::full(&runtime).unwrap();
        context.with(|c| c.eval::<(), _>("globalThis.x = 1").unwrap());
        (context, runtime)
    };
    let mut times: Vec<f64> = (0..2000)
        .map(|_| {
            let start = Instant::now();
            drop(make());
            start.elapsed().as_secs_f64() * 1e6
        })
        .collect();
    times.sort_by(f64::total_cmp);
    let (_context, runtime) = make();
    println!(
        "QuickJS, a separate interpreter: {:.0} µs, {} KB",
        times[times.len() / 2],
        runtime.memory_usage().malloc_size / 1024
    );
}

fn main() {
    separate();
    let runtime = Runtime::new().unwrap();
    runtime.set_max_stack_size(4 * 1024 * 1024);
    let context = Context::full(&runtime).unwrap();
    let start = Instant::now();
    context.with(|c| {
        let ms = move || start.elapsed().as_secs_f64() * 1e3;
        let globals = c.globals();
        globals
            .set("now", Function::new(c.clone(), ms).unwrap())
            .unwrap();
        let print = |line: String| println!("{line}");
        globals
            .set("print", Function::new(c.clone(), print).unwrap())
            .unwrap();
        println!("QuickJS");
        let run = |source: String| c.eval::<(), _>(source).catch(&c).map_err(|e| e.to_string());
        let read = |path: &str| {
            std::fs::read_to_string(format!("{}/{path}", env!("CARGO_MANIFEST_DIR"))).unwrap()
        };
        run(read("cards.js")).unwrap();
        run("plain()".into()).unwrap();
        run("globalThis.began = now()".into()).unwrap();
        let result = run(read("node_modules/ses/dist/ses.umd.min.js"))
            .and_then(|()| run("lockdown({errorTaming: 'unsafe'})".into()))
            .and_then(|()| run("hardened(now() - began)".into()));
        if let Err(error) = result {
            println!("  stopped: {error}");
        }
    });
}
