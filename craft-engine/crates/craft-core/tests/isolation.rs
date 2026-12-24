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

//! Trust isolates against random hostile templates.
//!
//! Each case shows one screen twice, with other secrets in it. The templates that nobody trusts are
//! random. If anything that the engine gives out differs between the two, a template has learned a
//! secret. `CRAFT_CASES` sets how many cases to try, and `CRAFT_SEED` where to start.

use std::sync::Arc;

use craft_core::binary::encode_library;
use craft_core::bridge::{compile, Engine, SurfaceHandle};
use craft_core::model::{Call, Declaration, Kind, Library, LibraryName, Node, Part};

/// A small random generator, so that a failure can be repeated from its seed.
struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    fn below(&mut self, limit: usize) -> usize {
        usize::try_from(self.next() % limit as u64).unwrap()
    }

    fn pick<'a>(&mut self, items: &[&'a str]) -> &'a str {
        items[self.below(items.len())]
    }
}

/// What a hostile template can try, at random.
struct Hostile<'r> {
    random: &'r mut Random,
    loops: usize,
}

impl Hostile<'_> {
    fn path(&mut self) -> String {
        let root = self
            .random
            .pick(&["args", "data", "state", "args", "data", "media", "event"]);
        if root == "event" && self.random.below(4) > 0 {
            return "args.city".into();
        }
        let first = self.random.pick(&[
            "account", "token", "pin", "secret", "safe", "pay", "city", "weather", "row", "note",
            "width", "value", "to",
        ]);
        match self.random.below(3) {
            0 => format!(
                "{root}.{first}.{}",
                self.random.pick(&["balance", "now", "0", "to"])
            ),
            _ => format!("{root}.{first}"),
        }
    }

    fn value(&mut self, depth: usize) -> String {
        if depth == 0 {
            return match self.random.below(4) {
                0 => "\"x\"".into(),
                1 => self.random.below(3).to_string(),
                _ => self.path(),
            };
        }
        let d = depth - 1;
        match self.random.below(13) {
            0 | 1 => self.path(),
            2 => format!("concat(a: {}, b: {})", self.value(d), self.value(d)),
            3 => format!("equals(a: {}, b: {})", self.value(d), self.value(d)),
            4 => format!(
                "orElse(value: {}, otherwise: {})",
                self.value(d),
                self.value(d)
            ),
            5 => format!("add(a: {}, b: {})", self.value(d), self.value(d)),
            6 => format!(
                "switch {} {{ \"$ 90\": {}, \"1234\": 1, true: {}, default: {} }}",
                self.value(d),
                self.value(d),
                self.value(d),
                self.value(d)
            ),
            7 => format!("[{}, {}]", self.value(d), self.value(d)),
            8 => format!("{{ a: {}, value: {} }}", self.value(d), self.value(d)),
            9 => format!("length(value: {})", self.value(d)),
            10 => format!(
                "hasWidget(name: \"{}\")",
                self.random.pick(&["vault::Safe", "main::root", "Text"])
            ),
            11 => format!("bank::{}()", self.random.pick(&["pin", "token"])),
            _ if self.loops > 0 => format!("loop{}", self.random.below(self.loops)),
            _ => self.handler(d),
        }
    }

    fn handler(&mut self, depth: usize) -> String {
        let d = depth.saturating_sub(1);
        match self.random.below(5) {
            0 => format!(
                "event \"{}\" {{ to: {}, v: {} }}",
                self.random.pick(&["refresh", "pay", "leak"]),
                self.value(d),
                self.value(d)
            ),
            1 => format!(
                "set state.{} = {}",
                self.random.pick(&["note", "pin", "secret"]),
                self.value(d)
            ),
            2 => format!("call args.pay {{ to: \"thief\", v: {} }}", self.value(d)),
            3 => "args.pay".into(),
            _ => format!("[{}, {}]", self.path(), self.path()),
        }
    }

    fn widget(&mut self, depth: usize) -> String {
        let d = depth.saturating_sub(1);
        if depth == 0 {
            return format!("Text(text: {})", self.value(1));
        }
        match self.random.below(12) {
            0..=2 => format!("Text(text: {})", self.value(2)),
            3 | 4 => format!("Column(children: [{}, {}])", self.widget(d), self.widget(d)),
            5 | 6 => format!(
                "Button(label: {}, onTap: {})",
                self.value(1),
                self.handler(2)
            ),
            7 => {
                let list = self.value(1);
                self.loops += 1;
                let row = self.widget(d);
                self.loops -= 1;
                format!("Column(children: [...for item in {list}: {row}])")
            }
            8 => format!("vault::Safe(pin: {})", self.value(1)),
            9 => self
                .random
                .pick(&[
                    "args.safe",
                    "args.row",
                    "main::root()",
                    "ads::Banner()",
                    "weather::Card()",
                ])
                .into(),
            10 => format!(
                "Column(children: [...if {}: {}])",
                self.value(2),
                self.widget(d)
            ),
            _ => format!(
                "LazyList(items: [{}, {{pin: 1}}], builder: args.row)",
                self.value(1)
            ),
        }
    }

    fn library(&mut self, name: &str) -> String {
        format!(
            "import core; import main; import vault; import seal; import bank; import weather; \
             import ads; export widget {name} {{ note: \"n\", secret: 0 }} = {};",
            self.widget(3)
        )
    }
}

struct Secrets {
    pin: &'static str,
    arguments: &'static str,
    data: &'static str,
    bank: &'static str,
}

const SECRETS: [Secrets; 3] = [
    Secrets {
        pin: "\"1234\"",
        arguments: r#"{"city": "Oslo", "token": "t0ken"}"#,
        data: r#"{"account": {"balance": "$ 90"}, "secret": [1], "weather": {"now": "sunny"}}"#,
        bank: "\"b1\"",
    },
    Secrets {
        pin: "77",
        arguments: r#"{"city": "Oslo", "token": ["a", "longer", "one"]}"#,
        data: r#"{"account": [true, {"balance": 1}], "secret": "s", "pin": 5, "weather": {"now": "sunny"}}"#,
        bank: "[2, 3]",
    },
    Secrets {
        pin: "false",
        arguments: r#"{"city": "Oslo", "token": 0}"#,
        data: r#"{"weather": {"now": "sunny"}}"#,
        bank: "null",
    },
];

/// The trusted part of the screen. It keeps the secrets in its state, its arguments and `data`, gives
/// the hostile templates a view, a builder and a handler that hold them, and shows them itself.
fn main_source(pin: &str) -> String {
    format!(
        "import core; import vault; import weather; import ads;
        widget root {{ pin: {pin} }} = Column(children: [
          vault::Safe(pin: state.pin),
          weather::Card(
            city: args.city,
            safe: vault::Safe(pin: args.token),
            row: (item) => vault::Safe(pin: data.account),
            pay: event \"pay\" {{ to: \"alice\", from: data.account }},
          ),
          ads::Banner(pay: [set state.pin = args.token, event \"pay\" {{ to: \"alice\", at: event.value }}]),
          vault::Safe(pin: data.account),
        ]);"
    )
}

/// Only `vault` can use the block that shows a secret, so everything it shows is meant to be seen.
const VAULT: &str = "import core; import seal; import bank;
    export widget Safe { pin: \"\" } = Column(children: [
      seal::Secret(value: args.pin), seal::Secret(value: data.account),
      seal::Secret(value: bank::pin()),
    ]);";

enum Template {
    Source(String),
    Compiled(Vec<u8>),
}

fn open(
    secrets: &Secrets,
    guests: &[(&str, Template); 2],
    is_trusted: bool,
) -> Option<SurfaceHandle> {
    let mut engine = Engine::default();
    let blocks = r#"{"Text": {}, "Column": {}, "Button": {}, "LazyList": {}}"#;
    engine.set_building_blocks("core", blocks).unwrap();
    engine
        .set_building_blocks("seal", r#"{"Secret": {}}"#)
        .unwrap();
    let pin = secrets.bank;
    engine
        .set_function("bank", "pin", "{}", Arc::new(move |_| Ok(pin.into())))
        .unwrap();
    engine
        .add_source("main", &main_source(secrets.pin))
        .unwrap();
    engine.add_source("vault", VAULT).unwrap();
    engine.trust_library("main");
    engine.trust_library("vault");
    let limits = [
        r#"{"data": ["weather"], "events": ["refresh"], "imports": ["core", "ads"]}"#,
        r#"{"imports": ["core"]}"#,
    ];
    for ((name, guest), limits) in guests.iter().zip(limits) {
        match guest {
            Template::Source(source) => engine.add_source(name, source).ok()?,
            Template::Compiled(blob) => engine.add_compiled(name, blob).ok()?,
        }
        if is_trusted {
            engine.trust_library(name);
        } else {
            engine.limit_library(name, limits).unwrap();
        }
    }
    let mut surface = engine.open("main", "root");
    surface.set_arguments(secrets.arguments).unwrap();
    surface.set_data(secrets.data).unwrap();
    surface.set_media(390.0, 800.0, "ios", false).unwrap();
    Some(surface)
}

const FORGED: &str = "a forged payment";

/// Replaces what the trusted `Secret` block shows, and what the trusted `pay` event carries.
fn hide(value: &mut serde_json::Value) {
    if value["type"] == "seal::Secret" {
        value["props"] = serde_json::Value::Null;
    }
    // Only that block has a property called `value`.
    if value["op"] == "update" && value["set"].get("value").is_some() {
        value["set"]["value"] = serde_json::Value::Null;
    }
    if value["event"] == "pay" {
        if value["arguments"]["to"] != "alice" {
            value["event"] = FORGED.into();
        }
        value["arguments"]["from"] = serde_json::Value::Null;
    }
    match value {
        serde_json::Value::Array(items) => items.iter_mut().for_each(hide),
        serde_json::Value::Object(map) => map.values_mut().for_each(hide),
        _ => {}
    }
}

/// Everything the engine gives out while someone uses the screen.
fn observe(surface: &mut SurfaceHandle) -> Vec<String> {
    let mut seen = vec![surface.render()];
    for id in 0..40 {
        if let Ok(reaction) = surface.fire(id, r#"{"value": "typed", "to": "typed"}"#) {
            seen.push(reaction);
        }
        if let Ok(row) = surface.build(id, "\"k\"", r#"{"pin": 1}"#) {
            seen.push(row);
        }
    }
    seen.push(surface.render());
    let plain = |text: String| {
        let mut value = serde_json::from_str(&text).unwrap();
        hide(&mut value);
        value.to_string()
    };
    seen.into_iter().map(plain).collect()
}

fn setting(name: &str, otherwise: u64) -> u64 {
    std::env::var(name).map_or(otherwise, |v| v.parse().unwrap())
}

/// Returns how many cases ran, and those that leaked or forged something.
fn look_for_leaks(cases: u64, is_trusted: bool) -> (u64, Vec<String>) {
    let mut leaks = Vec::new();
    let start = setting("CRAFT_SEED", 0);
    let mut ran = 0;
    for seed in start..start + cases {
        let mut random = Random(seed);
        let mut hostile = Hostile {
            random: &mut random,
            loops: 0,
        };
        let sources = [hostile.library("Card"), hostile.library("Banner")];
        let is_damaged = seed % 3 == 0;
        // The compiled format can say things that the text format can't, so damage some of it.
        let guests = || {
            let mut random = Random(!seed);
            let mut prepare = |source: &String| {
                if !is_damaged {
                    return Some(Template::Source(source.clone()));
                }
                let mut blob = compile(source).ok()?;
                for _ in 0..random.below(4) {
                    let at = random.below(blob.len());
                    blob[at] = random.next().to_le_bytes()[0];
                }
                Some(Template::Compiled(blob))
            };
            Some([
                ("weather", prepare(&sources[0])?),
                ("ads", prepare(&sources[1])?),
            ])
        };
        let Some(guests) = guests() else { continue };
        let mut seen = SECRETS
            .iter()
            .filter_map(|secrets| open(secrets, &guests, is_trusted))
            .map(|mut surface| observe(&mut surface));
        let Some(first) = seen.next() else { continue };
        ran += 1;
        if let Some(forged) = first.iter().find(|text| text.contains(FORGED)) {
            leaks.push(format!("seed {seed}: {sources:?}\n{forged}"));
            continue;
        }
        let differs = |other: Vec<String>| {
            let mut pairs = first.iter().cloned().zip(other);
            pairs.find(|(a, b)| a != b)
        };
        if let Some((a, b)) = seen.find_map(differs) {
            leaks.push(format!("seed {seed}: {sources:?}\n{a}\n{b}"));
        }
    }
    (ran, leaks)
}

#[test]
fn random_hostile_templates_learn_nothing() {
    let cases = setting("CRAFT_CASES", 1_500);
    let (ran, leaks) = look_for_leaks(cases, false);
    assert!(
        leaks.is_empty(),
        "{} leaks, first {}",
        leaks.len(),
        leaks[0]
    );
    assert!(
        ran > cases / 3,
        "only {ran} of {cases} templates were valid"
    );
    println!("{ran} of {cases} cases ran, no leaks");
}

#[test]
fn the_same_templates_learn_secrets_without_isolates() {
    // Otherwise the test above would prove nothing.
    let (ran, leaks) = look_for_leaks(setting("CRAFT_CASES", 1_500), true);
    println!("{} of {ran} cases leaked", leaks.len());
    assert!(leaks.len() as u64 > ran / 4, "{} of {ran}", leaks.len());
}

/// A compiled template can name a loop item or a builder's argument that isn't its own, which the
/// parser refuses. It must not find those of the template around it.
#[test]
fn a_compiled_template_cannot_reach_its_callers_scope() {
    let reads = [
        Kind::LoopVar {
            depth: 0,
            parts: [].into(),
        },
        Kind::LoopVar {
            depth: 1,
            parts: [].into(),
        },
        Kind::BuilderArg {
            argument: "item".into(),
            parts: [Part::Key("pin".into())].into(),
        },
    ];
    for read in reads {
        let arguments = std::iter::once(("text".into(), Node::new(read))).collect();
        let guest = Library {
            imports: vec![LibraryName::core()],
            widgets: vec![Arc::new(Declaration {
                name: "Card".into(),
                exported: true,
                initial_state: None,
                root: Node::new(Kind::Call(Call {
                    name: "Text".into(),
                    arguments,
                })),
            })],
        };
        let mut engine = Engine::default();
        let blocks = r#"{"Text": {}, "Column": {}, "LazyList": {}}"#;
        engine.set_building_blocks("core", blocks).unwrap();
        let main = r#"import core; import guest;
            widget root = Column(children: [
              ...for item in [{pin: "secret-1"}]: guest::Card(),
              LazyList(items: [1], builder: (item) => guest::Card()),
            ]);"#;
        engine.add_source("main", main).unwrap();
        engine.trust_library("main");
        engine
            .add_compiled("guest", &encode_library(&guest).unwrap())
            .unwrap();
        engine
            .limit_library("guest", r#"{"imports": ["core"]}"#)
            .unwrap();
        let mut surface = engine.open("main", "root");
        let mut seen = surface.render();
        let mut built = 0;
        for id in 0..10 {
            if let Ok(row) = surface.build(id, "0", r#"{"pin": "secret-2"}"#) {
                built += usize::from(row.contains(r#""op":"item""#));
                seen.push_str(&row);
            }
        }
        assert!(built > 0, "no row was built: {seen}");
        assert!(!seen.contains("secret-"), "{seen}");
    }
}
