//! A short notice that grows out of the frame at the Notification Center's
//! corner of the main screen: a new notification, what was done, or why
//! something could not be done. It stays a moment and leaves on its own.

use std::time::{Duration, Instant};

use norbanner_core::geom::Rect;
use norbanner_theme::Color;

use crate::{
    actions::Action, icons, modules::floating_panels::style::Look, render::paint::TextStyle,
    tokens::Tokens, ui::Ui,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Done,
    /// Nothing is wrong, but the user should know.
    Info,
    /// Another app's notification.
    Message,
    Failed,
}

/// The levels a discharging battery is warned at, lowest first.
const BATTERY_LEVELS: [u8; 3] = [5, 10, 20];

/// The level just reached: on falling past it, or on unplugging below it.
/// Each is `(percent, charging)`.
#[must_use]
pub fn battery_warning(before: (u8, bool), after: (u8, bool)) -> Option<u8> {
    let (percent, charging) = after;
    if charging {
        return None;
    }
    let level = BATTERY_LEVELS.into_iter().find(|&l| percent <= l)?;
    (before.1 || before.0 > level).then_some(level)
}

/// The app a notification popup speaks for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Source {
    /// Its name, as the Notification Center shows it.
    pub app: String,
    /// Its icon's key among the shell's app icons; empty when unknown.
    pub icon: String,
    /// The notifications that have no room to show.
    pub more: usize,
    /// How long its popup stays.
    pub stay: Duration,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Notice {
    pub kind: Kind,
    pub title: String,
    /// One or two lines under the title; empty for none.
    pub body: String,
    pub at: Instant,
    /// What a click on it does.
    pub action: Option<Action>,
    /// Set for another app's notification.
    pub from: Option<Source>,
}

impl Notice {
    /// How long it stays: long enough to be read.
    pub fn shown(&self) -> Duration {
        if let Some(from) = &self.from {
            return from.stay;
        }
        match (self.kind, self.body.is_empty()) {
            (Kind::Failed, _) => Duration::from_millis(7000),
            (Kind::Message, _) => Duration::from_millis(7000),
            (_, false) => Duration::from_millis(5000),
            _ => Duration::from_millis(2800),
        }
    }

    /// Keeps it up, as long as the pointer rests on it.
    pub fn hold(&mut self, now: Instant) {
        if let Some(fresh) = now.checked_sub(Duration::from_secs(1)) {
            self.at = self.at.max(fresh);
        }
    }

    /// Whether it still shows (with a frame to spare, which clears it).
    pub fn alive(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.at) < self.shown() + Duration::from_millis(150)
    }
}

impl Notice {
    /// How far it is out: it grows from its corner and goes back into it.
    #[must_use]
    pub fn progress(&self, now: Instant) -> f32 {
        let age = now.saturating_duration_since(self.at).as_secs_f32();
        let left = (self.shown().as_secs_f32() - age).max(0.0);
        let come = 1.0 - (1.0 - (age / 0.32).min(1.0)).powi(3);
        let go = (left / 0.22).min(1.0);
        come * go * (2.0 - go)
    }

    /// The size of its part of the frame, for text in `t`'s fonts.
    #[must_use]
    pub fn size(&self, t: &Tokens) -> (f32, f32) {
        let w = t.font.normal * 25.0;
        // Without a painter the lines are counted by their letters.
        let per_line = ((w - text_left(t) - pad(t)) / (t.font.small * 0.55)).max(1.0);
        let lines: f32 = self
            .body
            .lines()
            .map(|line| (line.chars().count() as f32 / per_line).ceil().max(1.0))
            .sum();
        let text = t.font.normal * 1.5 + lines.min(4.0) * t.font.small * 1.4;
        (w, text.max(dot(t)) + pad(t) * 2.0)
    }
}

fn pad(t: &Tokens) -> f32 {
    t.font.normal * 1.1
}

fn dot(t: &Tokens) -> f32 {
    t.font.normal * 2.3
}

fn text_left(t: &Tokens) -> f32 {
    pad(t) * 2.0 + dot(t)
}

/// Draws the notices into their part of the frame, which is their
/// background: the newest on top, the earlier ones under it.
pub fn draw(ui: &mut Ui, area: Rect) {
    let Some(newest) = ui.state.notice.clone() else {
        return;
    };
    let t = *ui.t;
    let pal = *ui.pal;
    // The colours of the Notification Center's style, chosen in Settings.
    let look = Look::new(&ui.config.control_center.style, &pal, ui.layer);
    let plate = area.inset(3.0);
    if let Some(sheet) = look.sheet {
        ui.p.rect(plate, t.rounding.large, sheet);
    } else if ui.config.theme.liquid_glass {
        // Glass lets whatever is behind through, and a message has to be
        // read: the theme's colour, part see-through, dark under light ink
        // and light under dark.
        let ink = pal.on_surface;
        let light_ink = 0.2126 * ink.r + 0.7152 * ink.g + 0.0722 * ink.b > 0.5;
        let base = Color::from_u32(if light_ink { 0x1c_20_2a } else { 0xf6_f7_fb });
        let tint = base.mix(pal.primary.with_alpha(1.0), 0.22);
        ui.p.rect(plate, t.rounding.large, tint.with_alpha(0.72));
        ui.p.outline(plate, t.rounding.large, 1.5, pal.primary.with_alpha(0.6));
    }
    let mut y = area.y;
    let earlier = ui.state.earlier.clone();
    for (index, notice) in std::iter::once(&newest).chain(&earlier).enumerate() {
        let h = notice.size(&t).1;
        if index > 0 {
            let line = Rect::new(area.x + pad(&t), y, area.w - pad(&t) * 2.0, 1.0);
            ui.p.rect(line, 0.0, look.dim.fade(0.25));
        }
        entry(ui, Rect::new(area.x, y, area.w, h), notice, index, &look);
        y += h;
    }
}

/// One notice of the stack, `index` from the newest.
fn entry(ui: &mut Ui, area: Rect, notice: &Notice, index: usize, look: &Look) {
    let t = *ui.t;
    let pal = *ui.pal;
    let (glyph, ink) = match notice.kind {
        Kind::Done => (icons::CHECK, pal.primary),
        Kind::Info => (icons::WALLPAPER, pal.tertiary),
        Kind::Message => (icons::CHAT, pal.primary),
        Kind::Failed => (icons::ERROR, pal.error),
    };
    if let Some(action) = notice.action.clone() {
        ui.click(area, action);
    }
    let dot = dot(&t);
    let (cx, cy) = (area.x + pad(&t) + dot / 2.0, area.y + area.h / 2.0);
    let logo = notice
        .from
        .as_ref()
        .filter(|from| !from.icon.is_empty())
        .and_then(|from| Some((&from.icon, ui.state.icons.get(&from.icon)?)));
    if let Some((id, image)) = logo {
        let rect = Rect::new(cx - dot / 2.0, cy - dot / 2.0, dot, dot);
        ui.p.image_fit(crate::state::image_key(id), &image, rect);
    } else {
        ui.p.circle(cx, cy, dot / 2.0, ink.with_alpha(0.16));
        ui.p.icon(glyph, cx, cy, dot * 0.6, 1.0, ink);
    }
    // Close it, and for an app's notification, stop that app's popups.
    let side = t.font.normal * 1.7;
    let mut right = area.right() - pad(&t) / 2.0;
    let mute = notice.from.as_ref().map(|from| {
        (
            icons::VOLUME_OFF,
            Action::MuteNotifications(from.app.clone()),
        )
    });
    for (glyph, action) in [Some((icons::CLOSE, Action::CloseNotice(index))), mute]
        .into_iter()
        .flatten()
    {
        let rect = Rect::new(right - side, area.y + pad(&t) * 0.6, side, side);
        ui.button(rect, side / 2.0, look.text, action);
        let (bx, by) = rect.center();
        ui.p.icon(glyph, bx, by, side * 0.6, 0.0, look.dim);
        right -= side;
    }
    let x = area.x + text_left(&t);
    let w = area.right() - pad(&t) - x;
    let title_h = t.font.normal * 1.5;
    let body_h = area.h - pad(&t) * 2.0 - title_h;
    let y = area.y + pad(&t);
    let y = if notice.body.is_empty() {
        area.y + (area.h - title_h) / 2.0
    } else {
        y
    };
    ui.p.text(
        &notice.title,
        Rect::new(x, y, right - x - 4.0, title_h),
        TextStyle::new(t.font.normal).weight(650.0),
        look.text,
    );
    if !notice.body.is_empty() {
        ui.p.text(
            &notice.body,
            Rect::new(x, y + title_h, w, body_h + 4.0),
            TextStyle::new(t.font.small).wrap(),
            look.dim,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_battery_is_warned_once_at_each_level() {
        assert_eq!(battery_warning((21, false), (20, false)), Some(20));
        assert_eq!(battery_warning((20, false), (19, false)), None);
        assert_eq!(battery_warning((21, false), (9, false)), Some(10));
        assert_eq!(battery_warning((8, true), (8, false)), Some(10));
        assert_eq!(battery_warning((6, false), (5, true)), None);
        assert_eq!(battery_warning((90, false), (89, false)), None);
    }

    #[test]
    fn failures_stay_longer_than_plain_news() {
        let notice = |kind, body: &str| Notice {
            kind,
            title: "t".into(),
            body: body.into(),
            at: Instant::now(),
            action: None,
            from: None,
        };
        let done = notice(Kind::Done, "");
        let failed = notice(Kind::Failed, "why");
        assert!(failed.shown() > done.shown());
        assert!(done.alive(done.at));
        assert!(!done.alive(done.at + done.shown() + Duration::from_secs(1)));
    }

    #[test]
    fn a_notice_under_the_pointer_stays() {
        let start = Instant::now();
        let mut notice = Notice {
            kind: Kind::Message,
            title: "t".into(),
            body: String::new(),
            at: start,
            action: None,
            from: None,
        };
        let later = start + Duration::from_secs(60);
        notice.hold(later);
        assert!(notice.alive(later));
        assert!((notice.progress(later) - 1.0).abs() < 0.001);
    }
}
