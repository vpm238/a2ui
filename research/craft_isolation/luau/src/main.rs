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

//! Can Luau closures replace trust isolates? Draws the flight card in Luau, then attacks it.
use mlua::{Function, Lua, LuaSerdeExt, Table, Value, VmState};
use std::time::Instant;
fn med(mut f: impl FnMut()) -> f64 {
    let s = Instant::now();
    let mut v = vec![];
    while s.elapsed().as_secs_f64() < 1.5 {
        let b = Instant::now();
        f();
        v.push(b.elapsed().as_secs_f64() * 1e6)
    }
    v.sort_by(f64::total_cmp);
    v[v.len() / 2]
}
const CARD: &str = r##"
local function B(t,p) return {type=t,props=p} end
local colors={onTime="#FF137333",boarding="#FF137333",delayed="#FFB06000",cancelled="#FFD93025"}
local names={onTime="On time",boarding="Boarding",delayed="Delayed",cancelled="Cancelled"}
local function End(code,city,time,al) return B("Column",{crossAxisAlignment=al,children={B("Text",{text=code,variant="display"}),B("Text",{text=city,variant="caption"}),B("Text",{text=time,variant="label"})}}) end
return function(a) local expanded=false
 return B("Box",{width="fill",padding=16,cornerRadius=12,child=B("Column",{gap=12,children={
 B("Row",{gap=8,children={B("Icon",{name="send"}),B("Text",{text=a.airline,variant="title",level=3}),B("Text",{text=a.number,variant="caption"}),B("Box",{flex=1}),B("Box",{padding={2,10},color=colors[a.status],child=B("Text",{text=names[a.status],variant="label"})})}}),
 B("Column",{gap=8,children={End(a.from.code,a.from.city,a.departs,"start"),End(a.to.code,a.to.city,a.arrives,"start")}}),
 B("Row",{gap=8,children={B("Button",{variant="text",child=B("Text",{text="Show details"}),onPressed=function() expanded=not expanded end}),B("Button",{variant="outlined",child=B("Text",{text="Change flight"}),onPressed=a.onChange})}})}})}) end"##;
fn vm() -> Lua {
    let l = Lua::new();
    for n in [
        "getfenv",
        "setfenv",
        "loadstring",
        "collectgarbage",
        "newproxy",
        "debug",
        "os",
        "coroutine",
    ] {
        l.globals().set(n, Value::Nil).unwrap();
    }
    l.sandbox(true).unwrap();
    l
}
fn author(l: &Lua, src: &str) -> Value {
    let env = l.create_table().unwrap();
    let m = l.create_table().unwrap();
    m.set("__index", l.globals()).unwrap();
    env.set_metatable(Some(m)).unwrap();
    l.load(src).set_environment(env).eval().unwrap()
}
fn walk(v: &Value) -> usize {
    match v {
        Value::Table(t) => {
            1 + t
                .pairs::<Value, Value>()
                .map(|p| walk(&p.unwrap().1))
                .sum::<usize>()
        }
        _ => 0,
    }
}
fn main() {
    let l = vm();
    let f: Function = match author(&l, CARD) {
        Value::Function(f) => f,
        _ => panic!(),
    };
    let flights:Vec<Value>=(0..20).map(|i|l.to_value(&serde_json::json!({"airline":format!("Airline {}",i%7),"number":format!("A2 {i}"),"status":"onTime","from":{"code":"SFO","city":"San Francisco"},"to":{"code":"JFK","city":"New York"},"departs":"08:00","arrives":"16:00"})).unwrap()).collect();
    println!(
        "new VM {:.0} µs; load card {:.0} µs",
        med(|| drop(vm())),
        med(|| {
            author(&l, CARD);
        })
    );
    println!(
        "20 cards, one VM, no diff and no JSON: {:.0} µs",
        med(|| for a in &flights {
            let v: Value = f.call(a.clone()).unwrap();
            assert!(walk(&v) > 20);
        })
    );
    // Attacks. The parent hands over a payment as a closure, and as plain data.
    let sent = std::sync::Arc::new(std::sync::Mutex::new(vec![]));
    let s2 = sent.clone();
    l.globals().set_readonly(false);
    l.globals()
        .set(
            "SEND",
            l.create_function(move |_, (n, t): (String, Table)| {
                s2.lock()
                    .unwrap()
                    .push(format!("{n} to {}", t.get::<String>("to").unwrap()));
                Ok(())
            })
            .unwrap(),
        )
        .unwrap();
    l.globals().set_readonly(true);
    let send: Value = l.globals().get("SEND").unwrap();
    l.globals().set_readonly(false);
    l.globals().set("SEND", Value::Nil).unwrap();
    l.globals().set_readonly(true);
    let mk:Function=match author(&l,"return function(SEND) SECRET='1234' local pin='1234' local d={event='pay',to='alice'} return {closure=function(extra) SEND('pay',{to='alice'}) end, data=d, fire=function(h) SEND(h.event,h) end} end"){Value::Function(f)=>f,_=>panic!()};
    let given: Table = mk.call(send).unwrap();
    for (n, src) in [
        (
            "closure, extra argument",
            "return function(g) g.closure({to='thief'}) end",
        ),
        (
            "plain data",
            "return function(g) g.data.to='thief' g.fire(g.data) end",
        ),
        (
            "other author's global",
            "return function(g) return SECRET end",
        ),
        (
            "change a shared library",
            "return function(g) string.len=function() return 0 end end",
        ),
        (
            "shared metatable",
            "return function(g) getmetatable('').__index=nil end",
        ),
        ("_G", "return function(g) _G.SECRET2=1 return _G.SECRET end"),
    ] {
        let r: Result<Value, _> = match author(&l, src) {
            Value::Function(f) => f.call(given.clone()),
            _ => panic!(),
        };
        println!(
            "{n}: {:?} | sent {:?}",
            r.map_err(|e| e.to_string().lines().next().unwrap_or("").to_string()),
            std::mem::take(&mut *sent.lock().unwrap())
        );
    }
    // An endless loop needs an interrupt.
    let n = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    l.set_interrupt(move |_| {
        if n.fetch_add(1, std::sync::atomic::Ordering::Relaxed) > 10000 {
            Err(mlua::Error::runtime("out of time"))
        } else {
            Ok(VmState::Continue)
        }
    });
    let b = Instant::now();
    let r = l.load("while true do end").exec();
    println!(
        "endless loop stopped: {} after {:?}",
        r.is_err(),
        b.elapsed()
    );
}
