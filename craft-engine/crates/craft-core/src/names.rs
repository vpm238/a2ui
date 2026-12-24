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

//! Which names mean what: identifiers, reserved words, and how a library's names resolve.

/// The names of the calls that `absent` and `call` parse to. They never name a widget.
pub const CONSTRUCTS: [&str; 2] = ["absent", "call"];

/// Words that no loop variable, `let` name or builder argument may take.
pub const RESERVED_WORDS: [&str; 11] = [
    "absent", "args", "call", "data", "event", "false", "media", "set", "state", "theme", "true",
];

const KEYWORDS: [&str; 7] = ["default", "for", "import", "in", "null", "widget", "switch"];

/// Whether `name` cannot stand in a qualified name, because it starts some other construct.
pub fn is_excluded_from_qualified_names(name: &str) -> bool {
    RESERVED_WORDS.contains(&name) || KEYWORDS.contains(&name)
}

pub fn is_identifier(name: &str) -> bool {
    let mut chars = name.bytes();
    chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == b'_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == b'_')
}

fn is_name_part(part: &str) -> bool {
    is_identifier(part) && !is_excluded_from_qualified_names(part)
}

/// Whether a source can write `name` as a call: an identifier, or one qualified such as `a.b::C`.
pub fn is_call_name(name: &str) -> bool {
    match name.split_once("::") {
        None => is_identifier(name),
        Some((qualifier, member)) => qualifier.split('.').all(is_name_part) && is_name_part(member),
    }
}
