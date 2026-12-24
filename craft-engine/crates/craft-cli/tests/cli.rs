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

use std::fs;
use std::process::{Command, Output};

const EXAMPLE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../examples/flight_card/travel.craft"
);

fn craft(arguments: &[&str]) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_craft"));
    command.args(arguments).output().unwrap()
}

#[test]
fn compiles_a_template() {
    let path = std::env::temp_dir().join(format!("craft-cli-{}.craftb", std::process::id()));
    let result = craft(&["compile", EXAMPLE, "-o", path.to_str().unwrap()]);
    assert!(result.status.success());
    let blob = fs::read(&path).unwrap();
    fs::remove_file(&path).unwrap();
    let mut engine = craft_core::bridge::Engine::default();
    engine.add_compiled("travel", &blob).unwrap();
    engine.trust_library("travel");
}

#[test]
fn reports_mistakes_with_their_place() {
    let path = std::env::temp_dir().join(format!("craft-cli-{}.craft", std::process::id()));
    fs::write(&path, "import core;\nwidget = ;").unwrap();
    let result = craft(&["check", EXAMPLE, path.to_str().unwrap()]);
    fs::remove_file(&path).unwrap();
    assert!(!result.status.success());
    let errors = String::from_utf8(result.stderr).unwrap();
    assert!(errors.contains("line 2"), "{errors}");
}
