//! What the user chose for her, in `%APPDATA%\Norbanner\plugins\mascot.json`.

use std::{collections::BTreeMap, fs, path::PathBuf};

use norbanner_mascot::{
    Outfit,
    dye::{Dyes, Zone},
    roam::Mood,
    words::Lang,
};
use serde::{Deserialize, Serialize};

use super::theme::read_color;

/// Her sizes: their names and how tall her place is, in logical pixels.
pub const SIZES: [(&str, f64); 4] = [
    ("small", 200.0),
    ("medium", 290.0),
    ("large", 400.0),
    ("huge", 560.0),
];
/// The pictures of her hair's accessories, by their names here.
pub const HAIR: [(&str, Option<&str>); 6] = [
    ("clips", Some("ganchos")),
    ("brooch", Some("broche")),
    ("band", Some("diadema")),
    ("bow", Some("mono_acc")),
    ("fin", Some("aleta_acc")),
    ("bare", None),
];
pub const CLOTHES: [(&str, Outfit); 2] = [("shirt", Outfit::Shirt), ("jacket", Outfit::Jacket)];
pub const MOODS: [(&str, Mood); 3] = [
    ("calm", Mood::Calm),
    ("playful", Mood::Playful),
    ("naughty", Mood::Naughty),
];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    pub size: String,
    pub clothes: String,
    pub hair: String,
    /// The zones of another colour, by their names: `#rrggbb`.
    pub colors: BTreeMap<String, String>,
    pub mood: String,
    pub talks: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            size: "medium".into(),
            clothes: "shirt".into(),
            hair: "band".into(),
            colors: BTreeMap::new(),
            mood: "playful".into(),
            talks: true,
        }
    }
}

/// The one called `name`, or the `usual` one.
fn find<T: Copy>(all: &[(&str, T)], name: &str, usual: usize) -> T {
    all.iter()
        .find(|(n, _)| *n == name)
        .unwrap_or(&all[usual])
        .1
}

fn norbanner() -> PathBuf {
    PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join("Norbanner")
}

impl Settings {
    /// Another place in `NORBANNER_MASCOT_SETTINGS`, to try things.
    fn file() -> PathBuf {
        std::env::var_os("NORBANNER_MASCOT_SETTINGS")
            .map_or_else(|| norbanner().join("plugins/mascot.json"), PathBuf::from)
    }

    pub fn load() -> Self {
        fs::read(Self::file())
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    /// Through a temporary file, so a crash halfway leaves the old one.
    pub fn save(&self) {
        let file = Self::file();
        let temporary = file.with_extension("tmp");
        let Ok(bytes) = serde_json::to_vec_pretty(self) else {
            return;
        };
        if let Some(folder) = file.parent()
            && fs::create_dir_all(folder).is_ok()
            && fs::write(&temporary, bytes).is_ok()
        {
            let _ = fs::rename(temporary, file);
        }
    }

    pub fn tall(&self) -> f64 {
        find(&SIZES, &self.size, 1)
    }

    pub fn outfit(&self) -> Outfit {
        find(&CLOTHES, &self.clothes, 0)
    }

    pub fn accessory(&self) -> Option<&'static str> {
        find(&HAIR, &self.hair, 2)
    }

    pub fn dyes(&self) -> Dyes {
        let mut dyes = Dyes::default();
        for (name, color) in &self.colors {
            if let Some(zone) = Zone::named(name) {
                dyes.set(zone, read_color(color));
            }
        }
        dyes
    }

    pub fn mood(&self) -> Mood {
        find(&MOODS, &self.mood, 1)
    }
}

/// The language chosen in Norbanner, or Windows'.
pub fn language() -> Lang {
    let chosen = fs::read(norbanner().join("shell.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
        .and_then(|all| Some(all.get("general")?.get("language")?.as_str()?.to_owned()))
        .filter(|code| code != "system");
    match chosen {
        Some(code) => Lang::of(&code),
        None => {
            let mut name = [0_u16; 85];
            // SAFETY: The buffer is as long as Windows asks for.
            let length =
                unsafe { windows::Win32::Globalization::GetUserDefaultLocaleName(&mut name) };
            Lang::of(&String::from_utf16_lossy(
                &name[..usize::try_from(length).unwrap_or(0)],
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_not_known_is_the_usual() {
        let odd: Settings = serde_json::from_str(r#"{"size":"vast","mood":"evil","hair":"bare"}"#)
            .unwrap_or_default();
        assert_eq!(odd.tall(), 290.0);
        assert_eq!(odd.mood(), Mood::Playful);
        assert_eq!(odd.accessory(), None);
        assert!(odd.talks);
        assert_eq!(odd.dyes(), Dyes::default());
    }

    #[test]
    fn colours_are_kept() {
        let some: Settings = serde_json::from_str(
            r##"{"colors":{"skirt":"#102030","tail":"blue","wings":"#ffffff"}}"##,
        )
        .unwrap_or_default();
        let dyes = some.dyes();
        assert_eq!(dyes.get(Zone::Skirt), Some([0x10, 0x20, 0x30]));
        assert_eq!(dyes.get(Zone::Tail), None);
    }

    #[test]
    fn every_accessory_has_a_picture() {
        let art = norbanner_mascot::art::Art::get();
        for piece in HAIR.iter().filter_map(|(_, piece)| *piece) {
            assert!(art.pieces.iter().any(|p| p.name == piece), "{piece}");
        }
    }
}
