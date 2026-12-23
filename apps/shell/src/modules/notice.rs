//! A short notice that grows out of the frame at the Notification Center's
//! corner of the main screen: a new notification, what was done, or why
//! something could not be done. It stays a moment and leaves on its own.

use std::{
    cell::Cell,
    time::{Duration, Instant},
};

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
    pub life: Life,
}

/// What happened to a notice since it came.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Life {
    /// Its age while the pointer rests on the stack.
    held: Option<Duration>,
    /// Closed by hand: on its way out, whatever rests on it.
    closing: bool,
    /// The lines its text takes, measured when first drawn; 0 until then.
    lines: Cell<u8>,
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

    /// Keeps it as it is while the pointer rests on it, with at least a
    /// second left once it goes.
    pub fn hold(&mut self, now: Instant) {
        if self.life.closing {
            return;
        }
        let age = now.saturating_duration_since(self.at);
        let most = self.shown().saturating_sub(Duration::from_secs(1));
        let held = *self.life.held.get_or_insert(age.min(most));
        if let Some(at) = now.checked_sub(held) {
            self.at = at;
        }
    }

    /// The pointer has left: time runs again.
    pub fn release(&mut self) {
        self.life.held = None;
    }

    /// Sends it back the way it came.
    pub fn dismiss(&mut self, now: Instant) {
        let out = self.shown().saturating_sub(LEAVING);
        if !self.life.closing
            && let Some(at) = now.checked_sub(out)
        {
            self.at = self.at.min(at);
            self.life.closing = true;
        }
    }

    #[must_use]
    pub fn closing(&self) -> bool {
        self.life.closing
    }

    /// The part of its time still to run, from 1 down to 0.
    fn left(&self, now: Instant) -> f32 {
        let age = now.saturating_duration_since(self.at).as_secs_f32();
        (1.0 - age / self.shown().as_secs_f32().max(0.001)).clamp(0.0, 1.0)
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
        let go = (left / LEAVING.as_secs_f32()).min(1.0);
        come * go * (2.0 - go)
    }

    /// The size of its part of the frame, for text in `t`'s fonts.
    #[must_use]
    pub fn size(&self, t: &Tokens) -> (f32, f32) {
        let w = t.font.normal * 25.0;
        // Until it has been drawn, the lines are guessed by the letters.
        let lines = match self.life.lines.get() {
            0 => {
                let per_line = (body_width(t, w) / (t.font.small * 0.55)).max(1.0);
                self.body
                    .lines()
                    .map(|line| (line.chars().count() as f32 / per_line).ceil().max(1.0))
                    .sum()
            }
            measured => f32::from(measured),
        };
        let text = t.font.normal * 1.5 + lines.min(LINES) * t.font.small * 1.4;
        (w, text.max(dot(t)) + pad(t) * 2.0)
    }
}

/// How long a notice takes to leave.
const LEAVING: Duration = Duration::from_millis(220);

/// The most lines of body a notice shows.
const LINES: f32 = 4.0;

fn body_width(t: &Tokens, width: f32) -> f32 {
    width - text_left(t) - pad(t)
}

/// How much of each notice of a stack is unfolded: all of one that is out as
/// far as the furthest, less of one still coming or already going.
#[must_use]
pub fn shares<'a>(stack: impl Iterator<Item = &'a Notice>, now: Instant) -> (f32, Vec<f32>) {
    let out: Vec<f32> = stack.map(|notice| notice.progress(now)).collect();
    let most = out.iter().copied().fold(0.0, f32::max);
    let shares = out.iter().map(|p| if most > 0.0 { p / most } else { 0.0 });
    (most, shares.collect())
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

/// The colour an icon is known by: the average of its pixels, the vivid
/// ones counting for more; none for a grey one.
fn colour_of(bgra: &[u8]) -> Option<Color> {
    let (mut sum, mut weights) = ([0.0_f32; 3], 0.0_f32);
    for pixel in bgra.as_chunks::<4>().0 {
        let [b, g, r, a] = [pixel[0], pixel[1], pixel[2], pixel[3]].map(f32::from);
        let vivid = r.max(g).max(b) - r.min(g).min(b);
        if a < 128.0 || vivid < 48.0 {
            continue;
        }
        let weight = vivid / 255.0;
        for (total, value) in sum.iter_mut().zip([r, g, b]) {
            *total += value * weight;
        }
        weights += weight;
    }
    (weights >= 4.0).then(|| {
        let [r, g, b] = sum.map(|total| total / weights / 255.0);
        Color::rgba(r, g, b, 1.0)
    })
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
    let earlier = ui.state.earlier.clone();
    let stack = || std::iter::once(&newest).chain(&earlier);
    // Measured once, on the real text, for the next layout.
    let originals = ui.state.notice.iter().chain(&ui.state.earlier);
    let style = TextStyle::new(t.font.small).wrap();
    for notice in originals.filter(|n| n.life.lines.get() == 0 && !n.body.is_empty()) {
        let width = body_width(&t, area.w);
        let height = ui.p.wrapped_height(&notice.body, style, width);
        let lines = (height / (t.font.small * 1.33)).round().clamp(1.0, LINES);
        notice.life.lines.set(lines as u8);
    }
    let now = Instant::now();
    let (_, shares) = shares(stack(), now);
    let mut y = area.y;
    for ((index, notice), share) in stack().enumerate().zip(shares) {
        let h = notice.size(&t).1;
        let slot = Rect::new(area.x, y, area.w, h * share);
        if slot.h >= 1.0 {
            ui.p.clip(slot);
            if index > 0 {
                let line = Rect::new(area.x + pad(&t), y, area.w - pad(&t) * 2.0, 1.0);
                ui.p.rect(line, 0.0, look.dim.fade(0.25));
            }
            entry(
                ui,
                Rect::new(area.x, y, area.w, h),
                notice,
                index,
                &look,
                now,
            );
            ui.p.unclip();
        }
        y += slot.h;
    }
}

/// One notice of the stack, `index` from the newest.
fn entry(ui: &mut Ui, area: Rect, notice: &Notice, index: usize, look: &Look, now: Instant) {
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
    // News of a song wears its cover, once the player hands it over.
    let track = ui.state.media.as_ref().filter(|track| {
        notice.kind == Kind::Info && notice.from.is_none() && track.title == notice.title
    });
    let cover = track.and_then(|track| Some((track, track.artwork.clone()?)));
    let dot = dot(&t);
    let (cx, cy) = (area.x + pad(&t) + dot / 2.0, area.y + area.h / 2.0);
    let logo = notice
        .from
        .as_ref()
        .filter(|from| !from.icon.is_empty())
        .and_then(|from| Some((&from.icon, ui.state.icons.get(&from.icon)?)));
    // An app's notification takes the colour of its icon.
    let ink = logo
        .as_ref()
        .and_then(|(_, image)| colour_of(&image.bgra))
        .map_or(ink, |colour| colour.mix(pal.on_surface, 0.2));
    if notice.from.is_some() {
        let stripe = Rect::new(area.x + 7.0, cy - dot / 2.0, 3.0, dot);
        ui.p.rect(stripe, 1.5, ink);
    }
    if let Some((track, art)) = cover {
        let rect = Rect::new(cx - dot / 2.0, cy - dot / 2.0, dot, dot);
        let key = crate::modules::widgets::art_key(Some(track));
        ui.p.image(key, &art, rect, t.rounding.small);
    } else if let Some((id, image)) = logo {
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
    // The time a popup has left, running out along its foot.
    if notice.from.is_some() && !notice.closing() {
        let full = area.w - pad(&t) * 2.0;
        let bar = Rect::new(area.x + pad(&t), area.bottom() - 9.0, full, 2.0);
        ui.p.rect(bar, 1.0, look.dim.fade(0.18));
        let run = Rect::new(bar.x, bar.y, full * notice.left(now), bar.h);
        ui.p.rect(run, 1.0, ink.with_alpha(0.8));
    }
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
            life: crate::modules::notice::Life::default(),
        };
        let done = notice(Kind::Done, "");
        let failed = notice(Kind::Failed, "why");
        assert!(failed.shown() > done.shown());
        assert!(done.alive(done.at));
        assert!(!done.alive(done.at + done.shown() + Duration::from_secs(1)));
    }

    #[test]
    fn time_stands_still_under_the_pointer_and_a_closed_one_leaves() {
        let start = Instant::now();
        let mut notice = Notice {
            kind: Kind::Message,
            title: "t".into(),
            body: String::new(),
            at: start,
            action: None,
            from: None,
            life: Life::default(),
        };
        notice.hold(start + Duration::from_secs(2));
        let left = notice.left(start + Duration::from_secs(2));
        notice.hold(start + Duration::from_secs(30));
        assert!((notice.left(start + Duration::from_secs(30)) - left).abs() < 0.001);
        let gone = start + Duration::from_secs(31);
        notice.release();
        notice.dismiss(gone);
        notice.hold(gone + Duration::from_secs(1));
        assert!(!notice.alive(gone + Duration::from_secs(1)));
    }

    #[test]
    fn an_icon_gives_its_vivid_colour_and_a_grey_one_none() {
        let icon = |pixel: [u8; 4]| pixel.repeat(64);
        // Pixels are stored blue first.
        let blue = colour_of(&icon([230, 120, 20, 255]));
        assert!(blue.is_some_and(|c| c.b > c.r && c.b > c.g));
        assert_eq!(colour_of(&icon([128, 128, 128, 255])), None);
        assert_eq!(colour_of(&icon([230, 120, 20, 0])), None);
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
            life: crate::modules::notice::Life::default(),
        };
        let later = start + Duration::from_secs(60);
        notice.hold(later);
        assert!(notice.alive(later));
        assert!((notice.progress(later) - 1.0).abs() < 0.001);
    }
}
