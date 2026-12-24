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

//! The surface a template renders on, as templates see it: `media.width`, `media.platform`, ...

use crate::map::Map;
use crate::value::Value;

/// Width classes, smallest first. `atLeast` compares them in this order.
pub const WIDTH_CLASSES: [&str; 5] = ["compact", "medium", "expanded", "large", "extraLarge"];
const HEIGHT_CLASSES: [&str; 3] = ["compact", "medium", "expanded"];
const ORIENTATIONS: [&str; 2] = ["portrait", "landscape"];
/// Beyond Craft's own seven, the engine knows the platforms it was built to reach.
const PLATFORMS: [&str; 11] = [
    "android", "fuchsia", "ios", "linux", "macos", "web", "windows", "watchos", "tvos", "visionos",
    "wearos",
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Media {
    pub width: &'static str,
    pub height: &'static str,
    pub orientation: &'static str,
    pub platform: Option<&'static str>,
    pub reduced_motion: bool,
}

fn known(names: &[&'static str], name: &str) -> Option<&'static str> {
    names.iter().find(|n| **n == name).copied()
}

impl Media {
    /// The media of a surface of `width` by `height` logical pixels.
    pub fn from_size(
        width: f64,
        height: f64,
        platform: Option<&str>,
        reduced_motion: bool,
    ) -> Result<Self, String> {
        for (name, value) in [("width", width), ("height", height)] {
            if value.is_nan() || value < 0.0 {
                return Err(format!(
                    "The {name} must be a number of at least 0: {value}"
                ));
            }
        }
        let class = |value: f64, bounds: &[f64]| bounds.iter().filter(|b| value >= **b).count();
        Ok(Media {
            width: WIDTH_CLASSES[class(width, &[600.0, 840.0, 1200.0, 1600.0])],
            height: HEIGHT_CLASSES[class(height, &[480.0, 900.0])],
            orientation: ORIENTATIONS[usize::from(width > height)],
            platform: Self::platform(platform)?,
            reduced_motion,
        })
    }

    pub fn from_classes(
        width: &str,
        height: &str,
        orientation: &str,
        platform: Option<&str>,
        reduced_motion: bool,
    ) -> Result<Self, String> {
        let find = |names, name: &str| known(names, name).ok_or(format!("Unknown class: {name}"));
        Ok(Media {
            width: find(&WIDTH_CLASSES, width)?,
            height: find(&HEIGHT_CLASSES, height)?,
            orientation: find(&ORIENTATIONS, orientation)?,
            platform: Self::platform(platform)?,
            reduced_motion,
        })
    }

    fn platform(name: Option<&str>) -> Result<Option<&'static str>, String> {
        name.map(|n| known(&PLATFORMS, n).ok_or(format!("Unknown platform: {n}")))
            .transpose()
    }

    pub fn to_value(&self) -> Value {
        let mut map = Map::new();
        map.insert("width".into(), Value::str(self.width));
        map.insert("height".into(), Value::str(self.height));
        map.insert("orientation".into(), Value::str(self.orientation));
        if let Some(platform) = self.platform {
            map.insert("platform".into(), Value::str(platform));
        }
        map.insert("reducedMotion".into(), Value::Bool(self.reduced_motion));
        Value::map(map)
    }
}
