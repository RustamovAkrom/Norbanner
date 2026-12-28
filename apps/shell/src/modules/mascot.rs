//! The mascot on the desktop: how she is drawn as a widget and the only one
//! of her there is, whatever the widgets that show her. What she does and
//! how she moves are `norbanner_mascot`'s.

use std::{cell::RefCell, time::Instant};

use norbanner_config::{Appearance, Widget};
use norbanner_core::geom::Rect;
use norbanner_mascot::{Mascot, Outfit, Pace, STAGE, World, poses::Pose};

use crate::{state::SystemState, ui::Ui};

/// The kind of her widget.
pub const KIND: &str = "mascot";

/// What she can be asked to do: for how long, and what it is called.
pub const ASKS: [(Pose, f64, &str); 10] = [
    (Pose::Waving, 2.8, "ask_wave"),
    (Pose::Dancing, 12.0, "ask_dance"),
    (Pose::Singing, 10.0, "ask_sing"),
    (Pose::Spinning, 3.2, "ask_spin"),
    (Pose::Jumping, 2.1, "ask_jump"),
    (Pose::Stretching, 4.5, "ask_stretch"),
    (Pose::Walking, 9.2, "ask_walk"),
    (Pose::Love, 3.5, "ask_love"),
    (Pose::Sitting, 60.0, "ask_sit"),
    (Pose::Sleeping, 300.0, "ask_sleep"),
];

/// The pictures of her hair's accessories, by their names in the settings.
const HAIR: [(&str, &str); 5] = [
    ("clips", "ganchos"),
    ("brooch", "broche"),
    ("band", "diadema"),
    ("bow", "mono_acc"),
    ("fin", "aleta_acc"),
];

/// Her, and when she last moved.
pub struct Pet {
    /// Drawing her notes which way her elbows go.
    her: RefCell<Mascot>,
    last: Option<Instant>,
}

impl Default for Pet {
    fn default() -> Self {
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(1, |d| d.as_millis() as u64 | 1);
        Self {
            her: RefCell::new(Mascot::new(seed)),
            last: None,
        }
    }
}

impl Pet {
    pub fn her(&mut self) -> &mut Mascot {
        self.her.get_mut()
    }

    /// Milliseconds between her frames now.
    pub fn every(&self, appearance: &Appearance) -> u32 {
        match self.her.borrow().pace() {
            Pace::Lively => appearance.frame_ms(false),
            Pace::Calm => appearance.frame_ms(false).max(50),
            Pace::Drowsy => 90,
        }
    }

    /// Moves her on to `now`; `false` when it is too soon for another frame.
    pub fn advance(&mut self, now: Instant, every: u32) -> bool {
        let Some(last) = self.last else {
            self.last = Some(now);
            return true;
        };
        let gone = now.saturating_duration_since(last).as_secs_f64();
        // Timers come a little early or late.
        if gone * 1000.0 < f64::from(every) * 0.7 {
            return false;
        }
        self.last = Some(now);
        self.her.get_mut().pass(gone);
        true
    }
}

/// What goes on around her.
pub fn world(state: &SystemState) -> World {
    use crate::weather::Kind;
    let report = state.weather.report.as_ref();
    World {
        music: state.media.as_ref().is_some_and(|t| t.playing),
        weak: state
            .battery
            .as_ref()
            .is_some_and(|b| b.percent <= 20 && !b.charging),
        raining: report
            .is_some_and(|r| matches!(crate::weather::kind(r.code), Kind::Rain | Kind::Thunder)),
        cold: report.is_some_and(|r| {
            r.temperature < 8.0 || matches!(crate::weather::kind(r.code), Kind::Snow)
        }),
        night: state.clock.hour >= 23 || state.clock.hour < 6,
    }
}

/// Where her origin goes in a widget at `r`, and how many logical pixels a
/// unit of hers takes: she stands on its lower edge.
pub fn place(r: Rect) -> ((f32, f32), f32) {
    let (left, top, w, h) = STAGE;
    let scale = (r.w / w as f32).min(r.h / h as f32);
    let x = r.x + (r.w - w as f32 * scale) / 2.0 - left as f32 * scale;
    let y = r.bottom() - (h + top) as f32 * scale;
    ((x, y), scale)
}

/// A point of the desktop in her own units.
pub fn to_hers(r: Rect, (x, y): (f32, f32)) -> [f64; 2] {
    let (origin, scale) = place(r);
    [
        f64::from((x - origin.0) / scale),
        f64::from((y - origin.1) / scale),
    ]
}

pub fn draw(ui: &mut Ui, widget: &Widget, r: Rect) {
    let outfit = if widget.style == "jacket" {
        Outfit::Jacket
    } else {
        Outfit::Shirt
    };
    let hair = HAIR
        .iter()
        .find(|(name, _)| *name == widget.hair)
        .map(|(_, piece)| *piece);
    let mut her = ui.state.pet.her.borrow_mut();
    let look = her.look(outfit, hair, widget.shows("border"));
    let frame = her.frame(&look);
    let (origin, scale) = place(r);
    ui.p.puppet(&frame, origin, scale, r);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_point_of_the_desktop_is_found_on_her() {
        // Wider than she needs: she is in the middle, on the lower edge.
        let r = Rect::new(100.0, 50.0, 760.0, 376.0);
        let ((x, y), scale) = place(r);
        assert!((scale - 0.5).abs() < 1e-6);
        let (left, top, w, h) = STAGE;
        assert!((y + (top + h) as f32 * scale - r.bottom()).abs() < 1e-3);
        let middle = x + (left + w / 2.0) as f32 * scale;
        assert!((middle - (r.x + r.w / 2.0)).abs() < 1e-3);
        let [hx, hy] = to_hers(r, (x + 330.0 * scale, y + 260.0 * scale));
        assert!((hx - 330.0).abs() < 0.01 && (hy - 260.0).abs() < 0.01);
    }

    #[test]
    fn every_accessory_of_the_settings_has_a_picture() {
        let art = norbanner_mascot::art::Art::get();
        for choice in norbanner_config::Visual::Hair.choices() {
            let piece = HAIR.iter().find(|(name, _)| name == choice);
            assert_eq!(piece.is_none(), *choice == "bare", "{choice}");
            if let Some((_, piece)) = piece {
                assert!(art.pieces.iter().any(|p| p.name == *piece), "{piece}");
            }
        }
    }
}
