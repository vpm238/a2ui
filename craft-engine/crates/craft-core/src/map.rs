// Copyright 2024 Google LLC
//
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//     http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

//! An insertion-ordered map from names to values.

use std::collections::HashMap;
use std::sync::Arc;

/// A shared, immutable string.
pub type Str = Arc<str>;

/// Maps longer than this get a hash index; shorter ones are scanned, which is faster.
const SCANNED: usize = 8;

/// An insertion-ordered map. Setting a key that is present keeps its position.
#[derive(Clone, Debug)]
pub struct Map<V> {
    entries: Vec<(Str, V)>,
    index: Option<HashMap<Str, usize>>,
}

impl<V> Default for Map<V> {
    fn default() -> Self {
        Self::new()
    }
}

impl<V> Map<V> {
    pub fn new() -> Self {
        Map {
            entries: Vec::new(),
            index: None,
        }
    }

    pub fn with_capacity(capacity: usize) -> Self {
        Map {
            entries: Vec::with_capacity(capacity),
            index: None,
        }
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    fn position(&self, key: &str) -> Option<usize> {
        match &self.index {
            Some(index) => index.get(key).copied(),
            None => self.entries.iter().position(|(k, _)| &**k == key),
        }
    }

    pub fn get(&self, key: &str) -> Option<&V> {
        self.position(key).map(|i| &self.entries[i].1)
    }

    pub fn get_mut(&mut self, key: &str) -> Option<&mut V> {
        self.position(key).map(|i| &mut self.entries[i].1)
    }

    pub fn contains_key(&self, key: &str) -> bool {
        self.position(key).is_some()
    }

    /// Sets `key`, and returns the value it had.
    pub fn insert(&mut self, key: Str, value: V) -> Option<V> {
        if let Some(i) = self.position(&key) {
            return Some(std::mem::replace(&mut self.entries[i].1, value));
        }
        if let Some(index) = &mut self.index {
            index.insert(key.clone(), self.entries.len());
        }
        self.entries.push((key, value));
        if self.index.is_none() && self.entries.len() > SCANNED {
            self.index = Some(
                self.entries
                    .iter()
                    .enumerate()
                    .map(|(i, (k, _))| (k.clone(), i))
                    .collect(),
            );
        }
        None
    }

    pub fn iter(&self) -> impl ExactSizeIterator<Item = (&Str, &V)> {
        self.entries.iter().map(|(k, v)| (k, v))
    }

    pub fn keys(&self) -> impl ExactSizeIterator<Item = &Str> {
        self.entries.iter().map(|(k, _)| k)
    }

    pub fn values(&self) -> impl ExactSizeIterator<Item = &V> {
        self.entries.iter().map(|(_, v)| v)
    }

    pub fn into_entries(self) -> impl Iterator<Item = (Str, V)> {
        self.entries.into_iter()
    }

    /// The same map, whose values can be taken out one by one.
    pub(crate) fn into_option_values(self) -> Map<Option<V>> {
        let entries = self.entries.into_iter();
        Map {
            entries: entries.map(|(k, v)| (k, Some(v))).collect(),
            index: self.index,
        }
    }

    /// The same keys, with each value converted.
    pub fn try_map<W, E>(&self, mut f: impl FnMut(&V) -> Result<W, E>) -> Result<Map<W>, E> {
        let mut entries = Vec::with_capacity(self.entries.len());
        for (k, v) in &self.entries {
            entries.push((k.clone(), f(v)?));
        }
        Ok(Map {
            entries,
            index: self.index.clone(),
        })
    }
}

impl<V> FromIterator<(Str, V)> for Map<V> {
    fn from_iter<I: IntoIterator<Item = (Str, V)>>(iter: I) -> Self {
        let mut map = Map::new();
        for (k, v) in iter {
            map.insert(k, v);
        }
        map
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_insertion_order_across_the_index_threshold() {
        let mut map = Map::new();
        for i in 0..20 {
            assert_eq!(map.insert(format!("k{i}").into(), i), None);
        }
        assert_eq!(map.insert("k3".into(), 99), Some(3));
        let keys: Vec<_> = map.keys().map(|k| k.to_string()).collect();
        assert_eq!(keys[3], "k3");
        assert_eq!(map.get("k3"), Some(&99));
        assert_eq!(map.get("k19"), Some(&19));
        assert_eq!(map.get("nope"), None);
    }
}
