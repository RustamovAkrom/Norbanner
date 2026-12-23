//! The one look Control Center and Notification Center share. By default it is
//! the shell's own theme (light, dark, liquid glass and all), so the panels
//! are cards in a drawer like every other; the variants lay a sheet of their
//! own colours under the same controls.

use norbanner_core::geom::Rect;
use norbanner_theme::{Color, Palette};

use crate::{actions::Action, icons, render::paint::TextStyle, ui::Ui};

/// Corner radius of a card.
pub const CARD: f32 = 18.0;
/// Corner radius of buttons and rows inside a card.
pub const RADIUS: f32 = 12.0;
/// Height of a text button.
pub const BUTTON: f32 = 36.0;
/// Between the content and the drawer's edge.
pub const EDGE: f32 = 12.0;
/// Inside a card.
pub const PAD: f32 = 14.0;
/// Between cards, and between controls.
pub const GAP: f32 = 8.0;
/// Side of the round badge that heads a card or a notification group.
pub const BADGE: f32 = 40.0;

/// The variants the configuration may name. `theme` follows Norbanner's own.
#[cfg(test)]
const STYLES: [&str; 5] = ["theme", "glassDark", "glassLight", "white", "neon"];

#[derive(Clone, Copy, Debug)]
pub struct Look {
    /// A sheet of the variant's own under the content; `None` for the theme.
    pub sheet: Option<Color>,
    pub card: Color,
    /// Resting controls inside a card.
    pub tile: Color,
    pub text: Color,
    pub dim: Color,
    /// Filled toggles and switches, and the ink on them.
    pub accent: Color,
    pub on_accent: Color,
    /// Quiet badges, and the ink on them.
    pub tonal: Color,
    pub on_tonal: Color,
    pub error: Color,
    pub on_error: Color,
}

fn luminance(c: Color) -> f32 {
    let linear = |v: f32| {
        if v <= 0.040_45 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * linear(c.r) + 0.7152 * linear(c.g) + 0.0722 * linear(c.b)
}

/// The WCAG contrast of two opaque colours, 1 to 21.
#[must_use]
pub fn contrast(a: Color, b: Color) -> f32 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// Black or white, whichever reads better on `ground`.
fn ink_on(ground: Color) -> Color {
    let (black, white) = (
        Color::rgba(0.02, 0.03, 0.05, 1.0),
        Color::rgba(1.0, 1.0, 1.0, 1.0),
    );
    if contrast(black, ground) > contrast(white, ground) {
        black
    } else {
        white
    }
}

impl Look {
    /// `layer` is the colour the shell's drawers give their cards.
    #[must_use]
    pub fn new(style: &str, pal: &Palette, layer: Color) -> Self {
        let rgb = |r, g, b, a| Color::rgba(r, g, b, a);
        let white = |a| rgb(1.0, 1.0, 1.0, a);
        let ink = |a| rgb(0.05, 0.08, 0.14, a);
        // Sheet, card, tile, text, second text, accent.
        let (sheet, card, tile, text, dim, accent) = match style {
            "glassDark" => (
                rgb(0.10, 0.11, 0.14, 0.90),
                white(0.06),
                white(0.09),
                rgb(0.94, 0.96, 0.99, 1.0),
                rgb(0.71, 0.75, 0.81, 1.0),
                rgb(0.68, 0.78, 0.98, 1.0),
            ),
            "glassLight" => (
                rgb(0.92, 0.95, 0.98, 0.92),
                white(0.66),
                ink(0.07),
                rgb(0.08, 0.11, 0.16, 1.0),
                rgb(0.26, 0.31, 0.39, 1.0),
                rgb(0.11, 0.32, 0.72, 1.0),
            ),
            "white" => (
                rgb(0.99, 0.99, 1.0, 1.0),
                rgb(0.945, 0.955, 0.975, 1.0),
                ink(0.07),
                rgb(0.07, 0.09, 0.12, 1.0),
                rgb(0.29, 0.32, 0.37, 1.0),
                rgb(0.11, 0.32, 0.72, 1.0),
            ),
            "neon" => (
                rgb(0.025, 0.03, 0.075, 0.95),
                rgb(0.20, 0.55, 1.0, 0.10),
                rgb(0.30, 0.65, 1.0, 0.18),
                rgb(0.92, 0.97, 1.0, 1.0),
                rgb(0.63, 0.79, 0.93, 1.0),
                rgb(0.25, 0.80, 1.0, 1.0),
            ),
            _ => {
                // Light liquid glass fills with thin white light, which is
                // nothing on a white pane: shade with the ink instead.
                let pale_glass =
                    pal.surface_container_highest.a < 1.0 && luminance(pal.on_surface) < 0.2;
                let (card, tile) = if pale_glass {
                    (
                        pal.on_surface.with_alpha(0.05),
                        pal.on_surface.with_alpha(0.10),
                    )
                } else {
                    (layer, pal.surface_container_highest)
                };
                return Self {
                    sheet: None,
                    card,
                    tile,
                    text: pal.on_surface,
                    dim: pal.on_surface_variant,
                    accent: pal.primary,
                    on_accent: pal.on_primary,
                    tonal: pal.secondary_container,
                    on_tonal: pal.on_secondary_container,
                    error: pal.error,
                    on_error: pal.on_error,
                };
            }
        };
        let error = if luminance(sheet) < 0.18 {
            rgb(1.0, 0.70, 0.67, 1.0)
        } else {
            rgb(0.70, 0.10, 0.10, 1.0)
        };
        Self {
            sheet: Some(sheet),
            card,
            tile,
            text,
            dim,
            accent,
            on_accent: ink_on(accent),
            tonal: accent.with_alpha(0.18),
            on_tonal: text,
            error,
            on_error: ink_on(error),
        }
    }

    /// Lays the variant's sheet, if it has one, in a drawer at `drawer`; the
    /// content area within it.
    pub fn area(&self, ui: &mut Ui<'_, '_>, drawer: Rect) -> Rect {
        if let Some(fill) = self.sheet {
            ui.p.rect(drawer.inset(4.0), CARD + 6.0, fill);
        }
        drawer.inset(EDGE)
    }

    pub fn card(&self, ui: &mut Ui<'_, '_>, rect: Rect) {
        ui.p.rect(rect, CARD, self.card);
    }

    /// The round badge of a card or group.
    pub fn badge(&self, ui: &mut Ui<'_, '_>, rect: Rect, glyph: char, active: bool) {
        let (fill, ink) = if active {
            (self.accent, self.on_accent)
        } else {
            (self.tonal, self.on_tonal)
        };
        ui.p.rect(rect, rect.h / 2.0, fill);
        let (x, y) = rect.center();
        ui.p.icon(glyph, x, y, rect.h * 0.5, 1.0, ink);
    }

    /// An on/off switch; `rect` is its track and its hit region.
    pub fn switch(&self, ui: &mut Ui<'_, '_>, rect: Rect, on: bool, action: Action) {
        let radius = rect.h / 2.0;
        ui.p.rect(rect, radius, if on { self.accent } else { self.tile });
        let knob = rect.h - if on { 6.0 } else { 10.0 };
        let cx = if on {
            rect.right() - radius
        } else {
            rect.x + radius
        };
        ui.p.rect(
            Rect::new(cx - knob / 2.0, rect.y + (rect.h - knob) / 2.0, knob, knob),
            knob / 2.0,
            if on { self.on_accent } else { self.dim },
        );
        ui.button(rect, radius, self.text, action);
    }

    /// A round button holding one icon, on `fill`.
    pub fn round(
        &self,
        ui: &mut Ui<'_, '_>,
        rect: Rect,
        glyph: char,
        fill: Color,
        ink: Color,
        action: Action,
    ) {
        let radius = rect.h / 2.0;
        ui.p.rect(rect, radius, fill);
        ui.button(rect, radius, ink, action);
        let (x, y) = rect.center();
        ui.p.icon(glyph, x, y, rect.h * 0.55, 1.0, ink);
    }

    /// A pill with a centred label and perhaps an icon.
    pub fn button(
        &self,
        ui: &mut Ui<'_, '_>,
        rect: Rect,
        glyph: Option<char>,
        label: &str,
        action: Action,
    ) {
        let radius = rect.h / 2.0;
        ui.p.rect(rect, radius, self.tile);
        ui.button(rect, radius, self.text, action);
        let style = TextStyle::new(ui.t.font.small * 0.92).weight(600.0);
        let (text_w, _) = ui.p.measure(label, style);
        let icon_w = if glyph.is_some() { 22.0 } else { 0.0 };
        let width = (text_w.ceil() + 1.0 + icon_w).min(rect.w - 12.0);
        let x = rect.x + (rect.w - width) / 2.0;
        if let Some(glyph) = glyph {
            ui.p.icon(glyph, x + 8.0, rect.y + rect.h / 2.0, 17.0, 1.0, self.text);
        }
        ui.p.text(
            label,
            Rect::new(x + icon_w, rect.y, (width - icon_w).max(1.0), rect.h),
            style,
            self.text,
        );
    }

    /// A small close cross, its own hit region.
    pub fn close(&self, ui: &mut Ui<'_, '_>, rect: Rect, action: Action) {
        ui.icon_button(rect, icons::CLOSE, 14.0, 0.0, None, self.dim, action);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use norbanner_theme::{Theme, Variant};

    fn opaque(c: Color) -> Color {
        Color::rgba(c.r, c.g, c.b, 1.0)
    }

    #[test]
    fn every_variant_keeps_its_words_readable_in_both_themes() {
        for dark in [true, false] {
            let pal = Theme::from_source(0x0030_60d0, dark, Variant::Fidelity).palette;
            for style in STYLES {
                let look = Look::new(style, &pal, pal.surface_container);
                let ground = opaque(look.sheet.unwrap_or(pal.surface));
                for (name, colour) in [("text", look.text), ("dim", look.dim)] {
                    let ratio = contrast(colour, ground);
                    assert!(ratio >= 4.4, "{style} dark={dark} {name}: {ratio}");
                }
                let ratio = contrast(look.on_accent, opaque(look.accent));
                assert!(ratio >= 3.0, "{style} dark={dark} on accent: {ratio}");
            }
        }
    }

    #[test]
    fn controls_show_on_light_liquid_glass() {
        let pal = Theme::from_source(0x0030_60d0, false, Variant::Fidelity)
            .palette
            .liquid(false);
        let look = Look::new("theme", &pal, pal.surface_container);
        assert!(luminance(look.tile) < 0.2, "tiles are shaded with ink");
        assert!(look.tile.a > look.card.a);
    }

    #[test]
    fn the_theme_brings_no_colours_of_its_own() {
        let pal = Theme::from_source(0x0030_60d0, false, Variant::Fidelity).palette;
        for style in ["theme", "unknown"] {
            let look = Look::new(style, &pal, pal.surface_container_low);
            assert!(look.sheet.is_none());
            assert_eq!(look.card, pal.surface_container_low);
            assert_eq!(look.accent, pal.primary);
        }
    }
}
