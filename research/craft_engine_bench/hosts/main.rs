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

use craft_bench::{Engine, Value};
use std::time::{Duration, Instant};

fn measure(mut body: impl FnMut()) -> f64 {
    let run = |ms, body: &mut dyn FnMut()| {
        let end = Instant::now() + Duration::from_millis(ms);
        let mut s = vec![];
        while Instant::now() < end {
            let t = Instant::now();
            body();
            s.push(t.elapsed().as_secs_f64() * 1e6);
        }
        s.sort_by(f64::total_cmp);
        s[s.len() / 2]
    };
    run(300, &mut body);
    run(600, &mut body)
}

fn main() {
    let dir = std::env::args().nth(1).expect("fixtures dir");
    let load = |n: &str| std::fs::read(format!("{dir}/{n}.bin")).unwrap();
    let template = load("template");
    for size in ["small", "large"] {
        let data = load(&format!("data_{size}"));
        let t0 = Instant::now();
        let mut e = Engine::new(&template, &data);
        e.render();
        let mut times = vec![t0.elapsed().as_secs_f64() * 1e6];
        let (mut ops, mut hashes) = (vec![e.cmd.count], vec![e.hash()]);
        e.set_item(3, "likes", Value::Int(999));
        e.render();
        ops.push(e.cmd.count);
        hashes.push(e.hash());
        e.set_media(840.0, 1200.0, "tablet", 2.0, true);
        e.render();
        ops.push(e.cmd.count);
        hashes.push(e.hash());
        times.push(measure(|| drop(Engine::new(&template, &data))));
        e.set_media(390.0, 844.0, "phone", 3.0, false);
        times.push(measure(|| {
            e.reset();
            e.render();
        }));
        let mut k = 0;
        times.push(measure(|| {
            e.set_item(3, "likes", Value::Int(k));
            k += 1;
            e.render();
        }));
        let mut wide = false;
        times.push(measure(|| {
            wide = !wide;
            if wide {
                e.set_media(840.0, 1200.0, "tablet", 2.0, true)
            } else {
                e.set_media(390.0, 844.0, "phone", 3.0, false)
            }
            e.render();
        }));
        let join = |v: Vec<String>, s| v.join(s);
        println!(
            "rust,{size},{},{},{}",
            join(times.iter().map(|t| format!("{t:.1}")).collect(), ","),
            join(ops.iter().map(u32::to_string).collect(), "/"),
            join(hashes.iter().map(|h| format!("{h:x}")).collect(), "/")
        );
    }
}
