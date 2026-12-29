//! The plugins known to go well with Norbanner: the list that comes with
//! it, or a newer one from its repository.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::{
    Source,
    readme::{RAW, fetch},
};

const OWN: &str = include_str!("../../../../plugins/catalog.json");
const NEWER: &str = "/RustamovAkrom/Norbanner/HEAD/plugins/catalog.json";
const MAX: usize = 512 * 1024;

/// One plugin of the list.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Entry {
    /// As [`super::Plugin::id`].
    pub id: String,
    pub name: String,
    /// `companion`, `tool`, `widget`, `media` or `launcher`.
    pub kind: String,
    /// Made by who makes Norbanner.
    pub official: bool,
    /// Meant to be there always: it opens with Norbanner unless told not to.
    pub stays: bool,
    /// What it uses of Norbanner: `shelf`, `weather`, `language`…
    pub uses: Vec<String>,
    /// Its picture, a file of the plugin; empty: none.
    pub icon: String,
    /// By language; English at least.
    pub description: BTreeMap<String, String>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct List {
    plugins: Vec<Entry>,
}

fn read(bytes: &[u8]) -> Option<Vec<Entry>> {
    let list: List = serde_json::from_slice(bytes).ok()?;
    let good: Vec<Entry> = (list.plugins.into_iter())
        .filter(|e| !e.name.is_empty() && Source::parse(&e.id).is_some_and(|s| s.id() == e.id))
        .collect();
    (!good.is_empty()).then_some(good)
}

/// The list Norbanner comes with.
#[must_use]
pub fn catalogue() -> Vec<Entry> {
    read(OWN.as_bytes()).unwrap_or_default()
}

/// The list as it is now in Norbanner's repository, or the one it comes with.
#[must_use]
pub fn newest() -> Vec<Entry> {
    fetch(RAW, NEWER, MAX)
        .ok()
        .and_then(|bytes| read(&bytes))
        .unwrap_or_else(catalogue)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_that_comes_with_norbanner_is_whole() {
        let list = catalogue();
        assert!(list.len() >= 2);
        for entry in list {
            for lang in ["en", "es", "fr", "pt", "zh", "hi", "ar", "bn"] {
                assert!(entry.description.contains_key(lang), "{} {lang}", entry.id);
            }
        }
    }

    #[test]
    fn a_broken_list_or_entry_is_left_out() {
        assert_eq!(read(b"<html>"), None);
        assert_eq!(read(br#"{"plugins":[{"id":"../x","name":"X"}]}"#), None);
        let one = br#"{"plugins":[{"id":"o/r","name":"X"},{"id":"o","name":"Y"}]}"#;
        assert_eq!(read(one).map(|l| l.len()), Some(1));
    }
}
