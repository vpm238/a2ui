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

//! Is "one sealed WebAssembly instance per author, or per component" affordable? Runs the unchanged
//! engine (craft.wasm) in two runtimes that need no JIT, and natively.
use craft_core::bridge::{compile, Engine};
use std::time::Instant;
const DIR: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../craft-engine/examples/flight_card/"
);
fn read(n: &str) -> String {
    std::fs::read_to_string(format!("{DIR}{n}")).unwrap()
}
fn flight(i: usize) -> String {
    format!(
        r#"{{"airline":"Airline {}","number":"A2 {i}","status":"onTime","from":{{"code":"SFO","city":"San Francisco"}},"to":{{"code":"JFK","city":"New York"}},"departs":"08:{}","arrives":"16:{}","terminal":"2","gate":"B{i}","seat":"12A"}}"#,
        i % 7,
        i % 60,
        i % 60
    )
}
fn args(ix: std::ops::Range<usize>) -> String {
    format!(
        r#"{{"title":"Flights","flights":[{}],"onChange":{{"$onHost":"change"}}}}"#,
        ix.map(flight).collect::<Vec<_>>().join(",")
    )
}
fn med(mut f: impl FnMut()) -> f64 {
    let s = Instant::now();
    let mut v = vec![];
    while s.elapsed().as_secs_f64() < 1.0 || v.len() < 5 {
        let b = Instant::now();
        f();
        v.push(b.elapsed().as_secs_f64() * 1e6)
    }
    v.sort_by(f64::total_cmp);
    v[v.len() / 2]
}
struct T {
    blocks: String,
    libs: Vec<(&'static str, Vec<u8>)>,
}
fn native(t: &T, ix: std::ops::Range<usize>) -> String {
    let mut e = Engine::default();
    e.set_building_blocks("core", &t.blocks).unwrap();
    for (n, b) in &t.libs {
        e.add_compiled(n, b).unwrap();
        e.trust_library(n);
    }
    let mut s = e.open("feed", "root");
    s.set_arguments(&args(ix)).unwrap();
    s.set_media(390., 844., "", false).unwrap();
    s.render()
}
/// What the two runtimes have in common.
trait Vm {
    fn raw(&mut self, f: &str, a: &[i64], kinds: &str) -> i32;
    fn mem(&mut self) -> &mut [u8];
    fn put(&mut self, b: &[u8]) -> (i64, i64) {
        let p = self.raw("craft_alloc", &[b.len() as i64], "i");
        self.mem()[p as usize..p as usize + b.len()].copy_from_slice(b);
        (p as i64, b.len() as i64)
    }
    fn text(&mut self, f: &str, first: Option<i32>, parts: &[&[u8]]) -> String {
        let mut a = vec![];
        let mut k = String::new();
        if let Some(p) = first {
            a.push(p as i64);
            k.push('i')
        }
        for b in parts {
            let (p, l) = self.put(b);
            a.push(p);
            a.push(l);
            k.push_str("ii")
        }
        let r = self.raw(f, &a, &k);
        self.out(f, r)
    }
    fn out(&mut self, f: &str, r: i32) -> String {
        let m = self.mem();
        let w = |o: usize| {
            u32::from_le_bytes(m[r as usize + o..r as usize + o + 4].try_into().unwrap()) as usize
        };
        let (ok, d, l) = (w(0), w(4), w(8));
        let s = String::from_utf8(m[d..d + l].to_vec()).unwrap();
        assert!(ok == 1, "{f}: {s}");
        s
    }
    fn setup(&mut self, t: &T) -> i32 {
        let e = self.raw("craft_engine_new", &[], "");
        self.text(
            "craft_engine_set_building_blocks",
            Some(e),
            &[b"core", t.blocks.as_bytes()],
        );
        for (n, b) in &t.libs {
            self.text("craft_engine_add_compiled", Some(e), &[n.as_bytes(), b]);
            self.text("craft_engine_trust_library", Some(e), &[n.as_bytes()]);
        }
        e
    }
    fn show(&mut self, e: i32, i: std::ops::Range<usize>) -> (i32, String) {
        let (a, al) = self.put(b"feed");
        let (b, bl) = self.put(b"root");
        let s = self.raw("craft_surface_open", &[e as i64, a, al, b, bl], "iiiii");
        self.text(
            "craft_surface_set_arguments",
            Some(s),
            &[args(i).as_bytes()],
        );
        let (p, pl) = self.put(b"web");
        let r = self.raw(
            "craft_surface_set_media",
            &[
                s as i64,
                390f64.to_bits() as i64,
                844f64.to_bits() as i64,
                p,
                pl,
                0,
            ],
            "iddiii",
        );
        self.out("media", r);
        let r = self.raw("craft_surface_render", &[s as i64], "i");
        (s, self.out("render", r))
    }
    fn again(&mut self, s: i32, i: usize) -> String {
        self.text(
            "craft_surface_set_arguments",
            Some(s),
            &[args(i..i + 1).as_bytes()],
        );
        let r = self.raw("craft_surface_render", &[s as i64], "i");
        self.out("render", r)
    }
}
struct Wi {
    s: wasmi::Store<()>,
    i: wasmi::Instance,
    m: wasmi::Memory,
}
impl Wi {
    fn new(e: &wasmi::Engine, m: &wasmi::Module) -> Self {
        let mut s = wasmi::Store::new(e, ());
        let mut l = wasmi::Linker::new(e);
        l.func_wrap(
            "craft",
            "craft_call_host",
            |_: i32, _: i32, _: i32| -> i32 { 0 },
        )
        .unwrap();
        let i = l.instantiate_and_start(&mut s, m).unwrap();
        let m = i.get_memory(&s, "memory").unwrap();
        Wi { s, i, m }
    }
}
impl Vm for Wi {
    fn mem(&mut self) -> &mut [u8] {
        self.m.data_mut(&mut self.s)
    }
    fn raw(&mut self, f: &str, a: &[i64], k: &str) -> i32 {
        let f = self.i.get_func(&self.s, f).unwrap();
        let v: Vec<_> = a
            .iter()
            .zip(k.chars())
            .map(|(x, k)| {
                if k == 'd' {
                    wasmi::Val::F64(f64::from_bits(*x as u64).into())
                } else {
                    wasmi::Val::I32(*x as i32)
                }
            })
            .collect();
        let mut o = vec![wasmi::Val::I32(0); f.ty(&self.s).results().len()];
        f.call(&mut self.s, &v, &mut o).unwrap();
        match o.first() {
            Some(wasmi::Val::I32(x)) => *x,
            _ => 0,
        }
    }
}
struct Wt {
    s: wasmtime::Store<()>,
    i: wasmtime::Instance,
    m: wasmtime::Memory,
}
impl Wt {
    fn new(e: &wasmtime::Engine, p: &wasmtime::InstancePre<()>) -> Self {
        let mut s = wasmtime::Store::new(e, ());
        let i = p.instantiate(&mut s).unwrap();
        let m = i.get_memory(&mut s, "memory").unwrap();
        Wt { s, i, m }
    }
}
impl Vm for Wt {
    fn mem(&mut self) -> &mut [u8] {
        self.m.data_mut(&mut self.s)
    }
    fn raw(&mut self, f: &str, a: &[i64], k: &str) -> i32 {
        let f = self.i.get_func(&mut self.s, f).unwrap();
        let v: Vec<_> = a
            .iter()
            .zip(k.chars())
            .map(|(x, k)| {
                if k == 'd' {
                    wasmtime::Val::F64(*x as u64)
                } else {
                    wasmtime::Val::I32(*x as i32)
                }
            })
            .collect();
        let mut o = vec![wasmtime::Val::I32(0); f.ty(&self.s).results().len()];
        f.call(&mut self.s, &v, &mut o).unwrap();
        match o.first() {
            Some(wasmtime::Val::I32(x)) => *x,
            _ => 0,
        }
    }
}
fn report<V: Vm>(name: &str, t: &T, new: &dyn Fn() -> V) {
    let mut one = new();
    let e = one.setup(t);
    let (s, out) = one.show(e, 0..1);
    assert_eq!(out, native(t, 0..1), "same patches as the native engine");
    let (mut all, bytes) = (vec![], one.mem().len());
    println!(
        "{name}: an instance {:.0} µs; instance+load {:.0} µs; memory {} KiB each",
        med(|| drop(new())),
        med(|| {
            let mut v = new();
            v.setup(t);
        }),
        bytes / 1024
    );
    let mut i = 0;
    println!(
        "  update of one card: {:.0} µs",
        med(|| {
            i += 1;
            one.again(s, i % 50);
        })
    );
    {
        let mut vs: Vec<(V, i32)> = (0..3)
            .map(|_| {
                let mut v = new();
                let e = v.setup(t);
                (v, e)
            })
            .collect();
        println!(
            "  20 cards of 3 authors, an instance per author, ready ahead: {:.0} µs",
            med(|| {
                for (a, (v, e)) in vs.iter_mut().enumerate() {
                    let (s, _) = v.show(*e, a * 7..(a * 7 + 7).min(20));
                    v.raw("craft_surface_free", &[s as i64], "i");
                }
            })
        );
    }
    for n in [5, 20] {
        println!("  {n} cards, an instance each, ready ahead: {:.0} µs", {
            for _ in all.len()..n {
                let mut v = new();
                let e = v.setup(t);
                all.push((v, e))
            }
            med(|| {
                for (i, (v, e)) in all.iter_mut().take(n).enumerate() {
                    let (s, _) = v.show(*e, i..i + 1);
                    v.raw("craft_surface_free", &[s as i64], "i");
                }
            })
        });
        println!(
            "  {n} cards, an instance each, from nothing: {:.0} µs",
            med(|| for i in 0..n {
                let mut v = new();
                let e = v.setup(t);
                v.show(e, i..i + 1);
            })
        );
    }
}
fn main() {
    let t = T {
        blocks: read("blocks.json"),
        libs: ["ui", "travel", "feed"]
            .map(|n| (n, compile(&read(&format!("{n}.craft"))).unwrap()))
            .to_vec(),
    };
    println!(
        "native, 20 cards of 3 authors, an engine per author: {:.0} µs",
        med(|| for a in 0..3 {
            native(&t, a * 7..(a * 7 + 7).min(20));
        })
    );
    for n in [1, 5, 20] {
        println!(
            "native, {n} cards in one engine with isolates: {:.0} µs; an engine per card: {:.0} µs",
            med(|| {
                native(&t, 0..n);
            }),
            med(|| for i in 0..n {
                native(&t, i..i + 1);
            })
        );
    }
    let w = std::fs::read(std::env::args().nth(1).unwrap()).unwrap();
    println!("engine as wasm: {} bytes", w.len());
    {
        let e = wasmi::Engine::default();
        println!(
            "wasmi module load {:.0} µs",
            med(|| drop(wasmi::Module::new(&e, &w).unwrap()))
        );
        let m = wasmi::Module::new(&e, &w).unwrap();
        report("wasmi", &t, &|| Wi::new(&e, &m));
    }
    {
        let mut c = wasmtime::Config::new();
        c.target("pulley64").unwrap();
        let e = wasmtime::Engine::new(&c).unwrap();
        let b = e.precompile_module(&w).unwrap();
        println!("pulley bytecode {} bytes", b.len());
        let m = unsafe { wasmtime::Module::deserialize(&e, &b).unwrap() };
        let mut l = wasmtime::Linker::new(&e);
        l.func_wrap(
            "craft",
            "craft_call_host",
            |_: i32, _: i32, _: i32| -> i32 { 0 },
        )
        .unwrap();
        let p = l.instantiate_pre(&m).unwrap();
        report("wasmtime pulley", &t, &|| Wt::new(&e, &p));
    }
}
