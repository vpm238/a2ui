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

//! `craft check` finds mistakes in templates, and `craft compile` makes the bytes that apps load.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use craft_core::bridge::compile;

const USAGE: &str = "\
Usage:
  craft check <file.craft>...              Reports mistakes
  craft compile <file.craft> [-o <file>]   Writes the compiled library, by default <file>.craftb";

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
    let outcome = match arguments.as_slice() {
        ["check", files @ ..] if !files.is_empty() => check(files),
        ["compile", input] => compile_to(input, &Path::new(input).with_extension("craftb")),
        ["compile", input, "-o", output] => compile_to(input, &PathBuf::from(output)),
        _ => Err(vec![USAGE.into()]),
    };
    match outcome {
        Ok(message) => {
            println!("{message}");
            ExitCode::SUCCESS
        }
        Err(problems) => {
            problems.iter().for_each(|problem| eprintln!("{problem}"));
            ExitCode::FAILURE
        }
    }
}

fn compile_file(input: &str) -> Result<Vec<u8>, String> {
    let source = fs::read_to_string(input).map_err(|e| format!("{input}: {e}"))?;
    compile(&source).map_err(|e| format!("{input}: {e}"))
}

fn check(files: &[&str]) -> Result<String, Vec<String>> {
    let results = files.iter().map(|file| compile_file(file));
    let problems: Vec<String> = results.filter_map(Result::err).collect();
    if problems.is_empty() {
        Ok(format!("{} checked, no mistakes", files.len()))
    } else {
        Err(problems)
    }
}

fn compile_to(input: &str, output: &Path) -> Result<String, Vec<String>> {
    let blob = compile_file(input).map_err(|e| vec![e])?;
    fs::write(output, &blob).map_err(|e| vec![format!("{}: {e}", output.display())])?;
    Ok(format!("{}: {} bytes", output.display(), blob.len()))
}
