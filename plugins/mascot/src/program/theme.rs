//! Norbanner's look: its colours, its letter and how round it is, as it
//! writes them in `%LOCALAPPDATA%\Norbanner\look.json`. Without Norbanner,
//! the ones it starts with.

use std::{collections::HashMap, fs, path::PathBuf};

use serde::Deserialize;

/// Straight red, green, blue and opacity, 0–1.
pub type Ink = [f32; 4];

#[derive(Clone, Debug, PartialEq)]
pub struct Theme {
    pub card: Ink,
    pub ink: Ink,
    pub soft_ink: Ink,
    pub primary: Ink,
    pub on_primary: Ink,
    pub error: Ink,
    pub on_error: Ink,
    pub shadow: Ink,
    pub font: String,
    /// Multiplies every corner's radius.
    pub rounding: f32,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Written {
    font: Option<String>,
    rounding: Option<f32>,
    colors: HashMap<String, String>,
}

/// `#rrggbb`.
pub fn read_color(text: &str) -> Option<[u8; 3]> {
    let digits = text.strip_prefix('#').filter(|d| d.len() == 6)?;
    let [_, r, g, b] = u32::from_str_radix(digits, 16).ok()?.to_be_bytes();
    Some([r, g, b])
}

pub fn ink([r, g, b]: [u8; 3]) -> Ink {
    [
        f32::from(r) / 255.0,
        f32::from(g) / 255.0,
        f32::from(b) / 255.0,
        1.0,
    ]
}

/// The same colour, this solid.
pub fn faded([r, g, b, _]: Ink, a: f32) -> Ink {
    [r, g, b, a]
}

impl Theme {
    /// Another file in `NORBANNER_LOOK`, to try things.
    pub fn load() -> Self {
        let file = std::env::var_os("NORBANNER_LOOK").map_or_else(
            || {
                PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default())
                    .join("Norbanner/look.json")
            },
            PathBuf::from,
        );
        Self::read(&fs::read(file).unwrap_or_default())
    }

    fn read(bytes: &[u8]) -> Self {
        let written: Written = serde_json::from_slice(bytes).unwrap_or_default();
        let color = |name: &str, usual: [u8; 3]| {
            let own = written.colors.get(name).and_then(|c| read_color(c));
            ink(own.unwrap_or(usual))
        };
        Self {
            card: color("surfaceContainer", [0x1c, 0x20, 0x24]),
            ink: color("onSurface", [0xe0, 0xe2, 0xe8]),
            soft_ink: color("onSurfaceVariant", [0xc2, 0xc7, 0xcf]),
            primary: color("primary", [0x9c, 0xcb, 0xfb]),
            on_primary: color("onPrimary", [0x00, 0x33, 0x52]),
            error: color("error", [0xff, 0xb4, 0xab]),
            on_error: color("onError", [0x69, 0x00, 0x05]),
            shadow: color("shadow", [0, 0, 0]),
            font: written
                .font
                .filter(|f| !f.is_empty())
                .unwrap_or_else(|| "Rubik".into()),
            rounding: written.rounding.unwrap_or(1.0).clamp(0.0, 3.0),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_norbanner_does_not_say_is_the_usual() {
        let usual = Theme::read(b"");
        assert_eq!(usual, Theme::read(b"{\"rounding\":\"much\"}"));
        let some = Theme::read(
            br##"{"rounding":0.5,"font":"","colors":{"primary":"#ff0000","error":"red"}}"##,
        );
        assert_eq!(some.primary, [1.0, 0.0, 0.0, 1.0]);
        assert_eq!((some.error, some.rounding), (usual.error, 0.5));
        assert_eq!(some.font, "Rubik");
    }
}
