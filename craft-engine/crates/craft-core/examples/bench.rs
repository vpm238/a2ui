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

//! Times the engine as an adapter uses it: JSON in, JSON patches out.
//!
//! The workload is that of the Dart measurements in docs/why-rust.md: a feed of flight cards.
//! Prints label, cards, load, mount, update, resize (all in µs) and the number of nodes.

use std::fs;
use std::time::Instant;

use craft_core::bridge::{compile, Engine, SurfaceHandle};

const STATUSES: [&str; 4] = ["onTime", "boarding", "delayed", "cancelled"];

struct Feed {
    engine: Engine,
    surface: SurfaceHandle,
    flights: Vec<String>,
    tick: usize,
}

fn flight(i: usize, status: &str) -> String {
    format!(
        r#"{{"airline":"Airline {}","number":"A2 {i}","status":"{status}","from":{{"code":"SFO","city":"San Francisco"}},"to":{{"code":"JFK","city":"New York"}},"departs":"08:{}","arrives":"16:{}","terminal":"2","gate":"B{i}","seat":"12A"}}"#,
        i % 7,
        i % 60,
        i % 60
    )
}

impl Feed {
    fn new(templates: &[(&str, Vec<u8>)], blocks: &str, count: usize) -> Self {
        let mut engine = Engine::default();
        engine.set_building_blocks("core", blocks).unwrap();
        for (name, blob) in templates {
            engine.add_compiled(name, blob).unwrap();
            engine.trust_library(name);
        }
        let mut surface = engine.open("feed", "root");
        surface.set_media(390.0, 844.0, "", false).unwrap();
        let mut feed = Feed {
            engine,
            surface,
            flights: (0..count).map(|i| flight(i, "onTime")).collect(),
            tick: 0,
        };
        feed.set_arguments();
        feed
    }

    fn set_arguments(&mut self) {
        let arguments = format!(
            r#"{{"title":"Flights","flights":[{}],"onChange":{{"$onHost":"change"}}}}"#,
            self.flights.join(",")
        );
        self.surface.set_arguments(&arguments).unwrap();
    }

    /// One flight's status changes, as an update from an agent does.
    fn update(&mut self) -> String {
        self.tick += 1;
        self.flights[3] = flight(3, STATUSES[self.tick % 4]);
        self.set_arguments();
        self.surface.render()
    }

    /// The surface crosses from compact to medium width, or back.
    fn resize(&mut self) -> String {
        self.tick += 1;
        let width = if self.tick % 2 == 0 { 390.0 } else { 840.0 };
        assert!(self.surface.set_media(width, 844.0, "", false).unwrap());
        self.surface.render()
    }
}

/// The median time of `body` in microseconds.
fn measure(mut body: impl FnMut()) -> f64 {
    let run = |seconds: f64, body: &mut dyn FnMut()| {
        let start = Instant::now();
        let mut samples = Vec::new();
        while start.elapsed().as_secs_f64() < seconds || samples.len() < 5 {
            let before = Instant::now();
            body();
            samples.push(before.elapsed().as_secs_f64() * 1e6);
        }
        samples.sort_by(f64::total_cmp);
        samples[samples.len() / 2]
    };
    run(0.2, &mut body);
    run(0.5, &mut body)
}

fn main() {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/flight_card/");
    let read = |name: &str| fs::read_to_string(format!("{folder}{name}")).unwrap();
    let blocks = read("blocks.json");
    let templates = ["ui", "travel", "feed"]
        .map(|name| (name, compile(&read(&format!("{name}.craft"))).unwrap()));
    for count in [5, 50] {
        let load = measure(|| drop(Feed::new(&templates, &blocks, 0).engine));
        let mount = measure(|| {
            Feed::new(&templates, &blocks, count).surface.render();
        });
        let mut feed = Feed::new(&templates, &blocks, count);
        let first = feed.surface.render();
        assert!(first.ends_with(r#""errors":[]}"#), "{first}");
        let nodes = first.matches(r#""op":"create""#).count();
        let update = measure(|| drop(feed.update()));
        feed.tick = 0;
        let resize = measure(|| drop(feed.resize()));
        println!("rust-native,{count},{load:.0},{mount:.0},{update:.0},{resize:.0},{nodes}");
    }
}
