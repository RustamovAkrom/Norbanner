//! The shell's look, written down for the plugins that want to match it:
//! `%LOCALAPPDATA%\Norbanner\look.json` (see `plugins/README.md`).

use std::{collections::BTreeMap, fs, io, path::PathBuf};

use norbanner_config::Appearance;
use norbanner_theme::Theme;
use serde::Serialize;

#[derive(Debug, PartialEq, Serialize)]
struct Look<'a> {
    dark: bool,
    font: &'a str,
    /// Multiplies every corner's radius.
    rounding: f32,
    /// `#rrggbb` for each role of the scheme.
    colors: BTreeMap<&'static str, String>,
}

fn look<'a>(theme: &Theme, appearance: &'a Appearance) -> Look<'a> {
    let p = &theme.palette;
    let roles = [
        ("primary", p.primary),
        ("onPrimary", p.on_primary),
        ("primaryContainer", p.primary_container),
        ("onPrimaryContainer", p.on_primary_container),
        ("secondary", p.secondary),
        ("onSecondary", p.on_secondary),
        ("tertiary", p.tertiary),
        ("onTertiary", p.on_tertiary),
        ("error", p.error),
        ("onError", p.on_error),
        ("surface", p.surface),
        ("surfaceContainerLow", p.surface_container_low),
        ("surfaceContainer", p.surface_container),
        ("surfaceContainerHigh", p.surface_container_high),
        ("surfaceContainerHighest", p.surface_container_highest),
        ("onSurface", p.on_surface),
        ("onSurfaceVariant", p.on_surface_variant),
        ("outline", p.outline),
        ("outlineVariant", p.outline_variant),
        ("shadow", p.shadow),
    ];
    Look {
        dark: theme.dark,
        font: &appearance.font.family.sans,
        rounding: appearance.rounding.scale,
        // Liquid glass has see-through roles: as they look over the surface.
        colors: roles
            .into_iter()
            .map(|(name, colour)| (name, format!("#{}", p.solid(colour).hex())))
            .collect(),
    }
}

/// Writes it down, if it is not what is there already.
pub fn publish(theme: &Theme, appearance: &Appearance) {
    let folder =
        PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join("Norbanner");
    let file = folder.join("look.json");
    let write = || -> io::Result<()> {
        let text = serde_json::to_vec_pretty(&look(theme, appearance))?;
        if fs::read(&file).is_ok_and(|now| now == text) {
            return Ok(());
        }
        // Through another file: who reads it never finds half of it.
        let temporary = folder.join("look.tmp");
        fs::create_dir_all(&folder)?;
        fs::write(&temporary, text)?;
        fs::rename(&temporary, &file)
    };
    if let Err(error) = write() {
        norbanner_shell::log::line(&format!("could not write look.json: {error}"));
    }
}

#[cfg(test)]
mod tests {
    use norbanner_theme::{Custom, Variant};

    use super::*;

    #[test]
    fn every_role_is_a_plain_colour() -> Result<(), serde_json::Error> {
        let appearance = Appearance::default();
        for theme in [
            Theme::default(),
            Theme::from_source(0x00e0_4060, false, Variant::Monochrome),
            Theme::default().liquid(&Custom::default()),
        ] {
            let look = look(&theme, &appearance);
            assert_eq!((look.font, look.rounding), ("Rubik", 1.0));
            for (name, colour) in &look.colors {
                assert!(
                    norbanner_config::parse_hex(colour).is_some(),
                    "{name}: {colour}"
                );
            }
            // The words read on the cards, glass or not.
            assert_ne!(look.colors["onSurface"], look.colors["surfaceContainer"]);
            assert!(serde_json::to_string(&look)?.contains("\"onPrimary\""));
        }
        Ok(())
    }
}
