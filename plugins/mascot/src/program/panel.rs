//! What a right click on her opens: a small panel beside her, made like
//! Norbanner's own (the one that sets up a widget of the desktop). What is
//! chosen shows on her at once, so it stays open until it is dismissed.

use std::{f32::consts::TAU, time::Instant};

use anyhow::Result;
use norbanner_mascot::{
    dye::Zone,
    poses::Pose,
    words::{Lang, word},
};

use super::{
    gpu::{Canvas, Gpu},
    paper::{Paper, Rect, Style},
    settings::{CLOTHES, HAIR, MOODS, SIZES, Settings},
    theme::{Theme, faded, ink, read_color},
};

/// In logical pixels, as in Norbanner's panel.
const WIDTH: f32 = 304.0;
const PAD: f32 = 14.0;
const INNER: f32 = WIDTH - 2.0 * PAD;
const ROW: f32 = 28.0;
const WHEEL: f32 = 124.0;
/// Room for its shadow.
pub const SHADOW: f32 = 18.0;
/// The darkest the slider goes: in full black the hue would be lost.
const DARKEST: f32 = 0.08;
/// How long it takes to come in, in seconds, and from how far.
const COMES: f32 = 0.12;
const RISES: f32 = 6.0;

const CLOSE: char = '\u{e5cd}';
const FACE: char = '\u{ea22}';
const BYE: char = '\u{e9ba}';
const RESET: char = '\u{f053}';

/// What she can be asked to do.
const ASKS: [(&str, char, Choice); 12] = [
    ("come", '\u{e569}', Choice::Come),
    ("walk", '\u{e536}', Choice::Walk),
    ("wave", '\u{e766}', Choice::Do(Pose::Waving, 2.8)),
    ("dance", '\u{ea62}', Choice::Do(Pose::Dancing, 12.0)),
    ("sing", '\u{e31d}', Choice::Do(Pose::Singing, 10.0)),
    ("spin", '\u{e863}', Choice::Do(Pose::Spinning, 3.2)),
    ("jump", '\u{e5d8}', Choice::Do(Pose::Jumping, 2.1)),
    ("stretch", '\u{e92c}', Choice::Do(Pose::Stretching, 4.5)),
    ("cheer", '\u{ea65}', Choice::Do(Pose::Happy, 3.5)),
    ("love", '\u{e87e}', Choice::Do(Pose::Love, 3.5)),
    ("sit", '\u{efed}', Choice::Do(Pose::Sitting, 60.0)),
    ("sleep", '\u{f159}', Choice::Do(Pose::Sleeping, 300.0)),
];

#[derive(Clone, Debug, PartialEq)]
pub enum Choice {
    Do(Pose, f64),
    Walk,
    Come,
    Bye,
    /// The settings changed, for good or while something is still held.
    Change(Settings, Sure),
    Close,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sure {
    Kept,
    Trying,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tab {
    Ask,
    Dress,
    More,
}

const TABS: [(Tab, &str, char); 3] = [
    (Tab::Ask, "tab_ask", '\u{ea28}'),
    (Tab::Dress, "tab_dress", '\u{f19e}'),
    (Tab::More, "tab_more", '\u{e8b8}'),
];

/// What a press on something does.
#[derive(Clone, Debug, PartialEq)]
enum Press {
    Choose(Choice),
    Open(Tab),
    Zone(Zone),
    /// Held, they follow the pointer.
    Wheel,
    Light,
}

/// How something is drawn.
#[derive(Clone, Debug, PartialEq)]
enum Kind {
    Title,
    Name(&'static str),
    Hint(&'static str),
    Label(&'static str),
    /// What the segments over it stand on.
    Track,
    Segment(&'static str, bool),
    Tab(&'static str, char, bool),
    Ask(&'static str, char),
    Chip(&'static str, bool),
    Zone(&'static str, [u8; 3], bool),
    Switch(&'static str, bool),
    Button(&'static str, char),
    Bye,
    Close,
    Wheel,
    Light,
    Hex,
}

#[derive(Clone, Debug, PartialEq)]
struct Item {
    rect: Rect,
    kind: Kind,
    press: Option<Press>,
}

pub struct Panel {
    theme: Theme,
    lang: Lang,
    settings: Settings,
    tab: Tab,
    zone: Zone,
    /// The chosen zone's colour: hue, colourfulness and light, 0–1. Kept
    /// apart, as black has no hue to read back.
    hsv: [f32; 3],
    items: Vec<Item>,
    height: f32,
    tallest: f32,
    hover: Option<usize>,
    held: Option<usize>,
    /// Its card's corner on the desktop, and pixels to a logical one.
    at: [f64; 2],
    scale: f32,
    opened: Instant,
    /// Whether something changed since it was drawn.
    pub stale: bool,
    wheel: Vec<[u8; 4]>,
    wheel_side: u32,
}

/// Where it may be, all in pixels of the desktop: the screen's free part and
/// her own box (left, top, right, bottom).
pub struct Room {
    pub screen: [f64; 4],
    pub her: [f64; 4],
    pub scale: f64,
}

impl Panel {
    pub fn open(settings: &Settings, lang: Lang, theme: Theme, room: &Room) -> Self {
        let mut panel = Self {
            theme,
            lang,
            settings: settings.clone(),
            tab: Tab::Ask,
            zone: Zone::Hair,
            hsv: [0.0; 3],
            items: Vec::new(),
            height: 0.0,
            tallest: 0.0,
            hover: None,
            held: None,
            at: [0.0; 2],
            scale: 1.0,
            opened: Instant::now(),
            stale: true,
            wheel: Vec::new(),
            wheel_side: 0,
        };
        panel.tallest = TABS
            .iter()
            .map(|(tab, ..)| panel.lay(*tab).1)
            .fold(0.0, f32::max);
        panel.pick(Zone::Hair);
        panel.arrange();
        let [left, top, right, bottom] = room.screen;
        let gap = 8.0 * room.scale;
        // On a low screen, as large as it fits.
        let tall = f64::from(panel.tallest);
        let scale = room.scale.min((bottom - top - 2.0 * gap) / tall).max(0.5);
        let (width, tall) = (f64::from(WIDTH) * scale, tall * scale);
        let [her_left, her_top, her_right, _] = room.her;
        let x = if her_right + gap + width <= right {
            her_right + gap
        } else {
            her_left - gap - width
        };
        panel.scale = scale as f32;
        panel.at = [
            x.min(right - gap - width).max(left + gap).round(),
            her_top.min(bottom - gap - tall).max(top + gap).round(),
        ];
        panel
    }

    /// Its layer's size, in pixels: that of its largest page.
    pub fn size(&self) -> (u32, u32) {
        let side = |v: f32| ((v + 2.0 * SHADOW) * self.scale).ceil() as u32;
        (side(WIDTH), side(self.tallest))
    }

    /// Its layer's corner on the desktop, and how solid it is.
    pub fn place(&self, still: bool) -> ([f64; 2], f32) {
        let t = (self.opened.elapsed().as_secs_f32() / COMES).min(1.0);
        let come = if still { 1.0 } else { 1.0 - (1.0 - t).powi(3) };
        let shadow = f64::from(SHADOW * self.scale);
        let rise = f64::from((1.0 - come) * RISES * self.scale);
        let [x, y] = self.at;
        ([x - shadow, y - shadow - rise], come)
    }

    fn inside(&self, [x, y]: [f64; 2]) -> (f32, f32) {
        let scale = f64::from(self.scale);
        (
            ((x - self.at[0]) / scale) as f32,
            ((y - self.at[1]) / scale) as f32,
        )
    }

    pub fn holds(&self, at: [f64; 2]) -> bool {
        self.held.is_some() || Rect::new(0.0, 0.0, WIDTH, self.height).holds(self.inside(at))
    }

    /// Whether the pointer is on something to press.
    pub fn offers(&self) -> bool {
        self.held.or(self.hover).is_some()
    }

    fn item_at(&self, at: (f32, f32)) -> Option<usize> {
        self.items
            .iter()
            .rposition(|item| item.press.is_some() && item.rect.holds(at))
    }

    /// The pointer is somewhere else; `None`, away.
    pub fn pointer(&mut self, at: Option<[f64; 2]>) -> Option<Choice> {
        let at = at.map(|at| self.inside(at));
        if let (Some(held), Some(at)) = (self.held, at)
            && let Some(changed) = self.slide(held, at)
        {
            return changed;
        }
        let hover = at.and_then(|at| self.item_at(at));
        if hover != self.hover {
            self.hover = hover;
            self.stale = true;
        }
        None
    }

    pub fn press(&mut self, at: [f64; 2]) -> Option<Choice> {
        self.held = self.item_at(self.inside(at));
        self.stale = true;
        self.pointer(Some(at))
    }

    /// The button is let go of; `at` is `None` if it was taken away.
    pub fn release(&mut self, at: Option<[f64; 2]>) -> Option<Choice> {
        let held = self.held.take()?;
        self.stale = true;
        let item = self.items.get(held)?;
        match item.press.clone()? {
            Press::Wheel | Press::Light => Some(Choice::Change(self.settings.clone(), Sure::Kept)),
            _ if self.item_at(self.inside(at?)) != Some(held) => None,
            Press::Open(tab) => {
                self.tab = tab;
                self.arrange();
                None
            }
            Press::Zone(zone) => {
                self.pick(zone);
                self.arrange();
                None
            }
            Press::Choose(choice) => {
                if let Choice::Change(settings, _) = &choice {
                    self.settings = settings.clone();
                    self.pick(self.zone);
                    self.arrange();
                }
                Some(choice)
            }
        }
    }

    /// Follows the pointer over the wheel or the slider, if that is what is
    /// held; gives what changed.
    fn slide(&mut self, held: usize, (x, y): (f32, f32)) -> Option<Option<Choice>> {
        let item = self.items.get(held)?;
        let r = item.rect;
        let before = self.hsv;
        match item.press {
            Some(Press::Wheel) => {
                let (cx, cy) = r.center();
                let (dx, dy) = (x - cx, y - cy);
                self.hsv = [
                    (dy.atan2(dx) / TAU).rem_euclid(1.0),
                    (dx.hypot(dy) / (r.w / 2.0 - 7.0)).min(1.0),
                    self.hsv[2].max(DARKEST),
                ];
            }
            Some(Press::Light) => {
                let along = ((x - r.x - 7.0) / (r.w - 14.0)).clamp(0.0, 1.0);
                self.hsv[2] = DARKEST + along * (1.0 - DARKEST);
            }
            _ => return None,
        }
        if self.hsv == before {
            return Some(None);
        }
        let [r, g, b] = from_hsv(self.hsv);
        (self.settings.colors).insert(self.zone.name().into(), format!("#{r:02x}{g:02x}{b:02x}"));
        self.arrange();
        Some(Some(Choice::Change(self.settings.clone(), Sure::Trying)))
    }

    fn color(&self, zone: Zone) -> [u8; 3] {
        (self.settings.colors.get(zone.name()))
            .and_then(|c| read_color(c))
            .unwrap_or_else(|| zone.own(self.settings.outfit()))
    }

    fn shown(&self) -> Vec<Zone> {
        let (outfit, hair) = (self.settings.outfit(), self.settings.accessory());
        let all = Zone::ALL.iter().copied();
        all.filter(|z| z.worn(outfit, hair)).collect()
    }

    fn pick(&mut self, zone: Zone) {
        // What is no longer worn cannot be coloured.
        self.zone = if self.shown().contains(&zone) {
            zone
        } else {
            Zone::Hair
        };
        self.hsv = to_hsv(self.color(self.zone));
    }

    fn arrange(&mut self) {
        (self.items, self.height) = self.lay(self.tab);
        self.hover = None;
        self.stale = true;
    }

    /// Everything on a page, and how tall it is.
    fn lay(&self, tab: Tab) -> (Vec<Item>, f32) {
        let say = |key: &str| word(key, self.lang);
        let mut all = Page {
            items: Vec::new(),
            y: PAD,
        };
        all.put(Rect::new(PAD, PAD, INNER - 34.0, ROW), Kind::Title, None);
        all.put(
            Rect::new(WIDTH - PAD - 26.0, PAD + 1.0, 26.0, 26.0),
            Kind::Close,
            Some(Press::Choose(Choice::Close)),
        );
        all.y += ROW + 8.0;
        let tabs = TABS.map(|(one, key, glyph)| {
            let kind = Kind::Tab(say(key), glyph, one == tab);
            (kind, Press::Open(one))
        });
        all.track(32.0, tabs);
        all.y += 12.0;
        match tab {
            Tab::Ask => {
                let cells = ASKS
                    .into_iter()
                    .map(|(key, glyph, choice)| (Kind::Ask(say(key), glyph), Press::Choose(choice)))
                    .collect();
                all.grid(4, 56.0, 6.0, cells);
                all.y += 4.0;
                let bye = Rect::new(PAD, all.y, INNER, 30.0);
                all.put(bye, Kind::Bye, Some(Press::Choose(Choice::Bye)));
                all.y += 30.0;
            }
            Tab::Dress => self.wardrobe(&mut all),
            Tab::More => {
                let change = |key: &str, set: fn(&mut Settings, String)| {
                    let mut next = self.settings.clone();
                    set(&mut next, key.to_owned());
                    Press::Choose(Choice::Change(next, Sure::Kept))
                };
                all.name(say("mood"));
                let moods = MOODS.map(|(key, _)| {
                    let kind = Kind::Segment(say(key), *key == self.settings.mood);
                    (kind, change(key, |s, key| s.mood = key))
                });
                all.track(ROW, moods);
                let hint = match self.settings.mood.as_str() {
                    "calm" => "calm_hint",
                    "naughty" => "naughty_hint",
                    _ => "playful_hint",
                };
                all.y += 5.0;
                all.put(
                    Rect::new(PAD, all.y, INNER, 30.0),
                    Kind::Hint(say(hint)),
                    None,
                );
                all.y += 30.0 + 10.0;
                all.name(say("size"));
                let sizes = SIZES.map(|(key, _)| {
                    let kind = Kind::Segment(say(key), *key == self.settings.size);
                    (kind, change(key, |s, key| s.size = key))
                });
                all.track(ROW, sizes);
                all.y += 10.0;
                let mut next = self.settings.clone();
                next.talks = !next.talks;
                // The whole row answers.
                all.put(
                    Rect::new(PAD - 6.0, all.y, INNER + 12.0, ROW),
                    Kind::Switch(say("talks"), self.settings.talks),
                    Some(Press::Choose(Choice::Change(next, Sure::Kept))),
                );
                all.y += ROW;
            }
        }
        (all.items, all.y + PAD)
    }

    fn wardrobe(&self, all: &mut Page) {
        let say = |key: &str| word(key, self.lang);
        let now = &self.settings;
        let change = |set: &dyn Fn(&mut Settings)| {
            let mut next = now.clone();
            set(&mut next);
            Press::Choose(Choice::Change(next, Sure::Kept))
        };
        all.name(say("clothes"));
        let clothes = CLOTHES.map(|(key, _)| {
            let kind = Kind::Segment(say(key), *key == now.clothes);
            (kind, change(&|s| s.clothes = key.into()))
        });
        all.track(ROW, clothes);
        all.y += 10.0;
        all.name(say("hair"));
        let hair = HAIR
            .iter()
            .map(|(key, _)| {
                let kind = Kind::Chip(say(key), *key == now.hair);
                (kind, change(&|s| s.hair = (*key).into()))
            })
            .collect();
        all.grid(3, ROW, 5.0, hair);
        all.y += 5.0;
        all.name(say("colors"));
        let zones = self
            .shown()
            .into_iter()
            .map(|zone| {
                let kind = Kind::Zone(say(zone.name()), self.color(zone), zone == self.zone);
                (kind, Press::Zone(zone))
            })
            .collect();
        all.grid(3, ROW, 5.0, zones);
        // The wheel; at its right, the light, the colour's name, and back to
        // her own.
        all.y += 7.0;
        let y = all.y;
        let wheel = Rect::new(PAD, y, WHEEL, WHEEL);
        all.put(wheel, Kind::Wheel, Some(Press::Wheel));
        let left = wheel.right() + 16.0;
        let wide = PAD + INNER - left;
        all.put(
            Rect::new(left, y, wide, 16.0),
            Kind::Label(say("light")),
            None,
        );
        all.put(
            Rect::new(left, y + 19.0, wide, 24.0),
            Kind::Light,
            Some(Press::Light),
        );
        all.put(Rect::new(left, y + 52.0, wide, 18.0), Kind::Hex, None);
        if now.colors.contains_key(self.zone.name()) {
            all.put(
                Rect::new(left, y + WHEEL - ROW, wide, ROW),
                Kind::Button(say("original"), RESET),
                Some(change(&|s| {
                    s.colors.remove(self.zone.name());
                })),
            );
        }
        all.y += WHEEL;
    }

    /// Draws it all again.
    pub fn draw(&mut self, gpu: &Gpu, canvas: &Canvas) -> Result<()> {
        let side = (WHEEL * self.scale).ceil() as u32;
        if self.tab == Tab::Dress && self.wheel_side != side {
            (self.wheel, self.wheel_side) = (wheel(side), side);
        }
        Paper::draw(gpu, canvas, self.scale, |paper| self.paint(paper))?;
        self.stale = false;
        Ok(())
    }

    fn paint(&self, paper: &Paper) -> Result<()> {
        let t = &self.theme;
        let card = Rect::new(SHADOW, SHADOW, WIDTH, self.height);
        let radius = 22.0 * t.rounding;
        paper.glow(card, radius, faded(t.shadow, 0.55), SHADOW * 0.9)?;
        paper.rect(card, radius, faded(t.card, 0.98))?;
        // Lighter at the top, as Norbanner's menus.
        let light = (faded(t.ink, 0.07), faded(t.ink, 0.0));
        paper.gradient(card, radius, light, true)?;
        for (i, item) in self.items.iter().enumerate() {
            let hover = match (self.held, self.hover) {
                (Some(held), hover) if held == i && hover == Some(i) => 0.12,
                (None, Some(hover)) if hover == i => 0.08,
                _ => 0.0,
            };
            let r = item.rect;
            let r = Rect::new(r.x + SHADOW, r.y + SHADOW, r.w, r.h);
            self.item(paper, &item.kind, r, hover)?;
        }
        Ok(())
    }

    fn style(&self, size: f32, weight: f32) -> Style<'_> {
        Style {
            font: &self.theme.font,
            size,
            weight,
            center: false,
            wrap: false,
        }
    }

    #[allow(clippy::too_many_lines)]
    fn item(&self, paper: &Paper, kind: &Kind, r: Rect, hover: f32) -> Result<()> {
        let t = &self.theme;
        let round = 10.0 * t.rounding;
        let centered = |size: f32| Style {
            center: true,
            ..self.style(size, 600.0)
        };
        let quiet = faded(t.ink, 0.09);
        // What a pointer on it adds.
        let layer = |radius: f32, on| {
            if hover > 0.0 {
                paper.rect(r, radius, faded(on, hover))
            } else {
                Ok(())
            }
        };
        let (cx, cy) = r.center();
        match *kind {
            Kind::Title => {
                paper.icon(FACE, (r.x + 10.0, cy), 20.0, t.primary)?;
                paper.text(
                    word("name", self.lang),
                    Rect::new(r.x + 28.0, r.y, r.w - 28.0, r.h),
                    self.style(15.5, 700.0),
                    t.ink,
                )
            }
            Kind::Close => {
                layer(r.w / 2.0, t.ink)?;
                paper.icon(CLOSE, (cx, cy), 17.0, t.soft_ink)
            }
            Kind::Name(name) => {
                paper.text(&name.to_uppercase(), r, self.style(10.0, 700.0), t.soft_ink)
            }
            Kind::Label(name) => paper.text(name, r, self.style(11.5, 600.0), t.soft_ink),
            Kind::Hint(text) => {
                let style = Style {
                    wrap: true,
                    ..self.style(11.5, 500.0)
                };
                paper.text(text, r, style, t.soft_ink)
            }
            Kind::Track => paper.rect(r, round, quiet),
            Kind::Segment(name, on) => {
                let fg = if on { t.on_primary } else { t.ink };
                if on {
                    paper.rect(r.grown(-2.0), 8.0 * t.rounding, t.primary)?;
                }
                layer(round, fg)?;
                paper.text(name, r, centered(11.5), fg)
            }
            Kind::Tab(name, glyph, on) => {
                let fg = if on { t.on_primary } else { t.ink };
                if on {
                    paper.rect(r.grown(-2.0), 8.0 * t.rounding, t.primary)?;
                }
                layer(round, fg)?;
                // The icon and the name, together in the middle.
                let wide = super::paper::width(paper.gpu, name, self.style(11.5, 600.0))?;
                let left = cx - (wide + 20.0) / 2.0;
                paper.icon(glyph, (left + 8.0, cy), 16.0, fg)?;
                let words = Rect::new(left + 20.0, r.y, wide + 2.0, r.h);
                paper.text(name, words, self.style(11.5, 600.0), fg)
            }
            Kind::Ask(name, glyph) => {
                paper.rect(r, 12.0 * t.rounding, faded(t.ink, 0.06))?;
                layer(12.0 * t.rounding, t.ink)?;
                paper.icon(glyph, (cx, r.y + 21.0), 22.0, t.primary)?;
                let words = Rect::new(r.x + 2.0, r.y + 35.0, r.w - 4.0, 16.0);
                paper.text(name, words, centered(10.5), t.ink)
            }
            Kind::Chip(name, on) => {
                let (bg, fg) = if on {
                    (t.primary, t.on_primary)
                } else {
                    (quiet, t.ink)
                };
                paper.rect(r, round, bg)?;
                layer(round, fg)?;
                paper.text(name, r, centered(12.0), fg)
            }
            Kind::Zone(name, color, on) => {
                paper.rect(r, round, quiet)?;
                layer(round, t.ink)?;
                if on {
                    paper.outline(r, round, 1.6, t.primary)?;
                }
                let dot = (r.x + 15.0, cy);
                paper.circle(dot, 7.5, faded(t.ink, 0.35))?;
                paper.circle(dot, 6.5, ink(color))?;
                let words = Rect::new(r.x + 27.0, r.y, r.w - 30.0, r.h);
                paper.text(name, words, self.style(11.5, 600.0), t.ink)
            }
            Kind::Switch(name, on) => {
                layer(round, t.ink)?;
                let words = Rect::new(r.x + 6.0, r.y, r.w - 64.0, r.h);
                paper.text(name, words, self.style(12.5, 600.0), t.soft_ink)?;
                let track = Rect::new(r.right() - 48.0, r.y + 2.0, 42.0, 24.0);
                let (bg, knob) = if on {
                    (t.primary, t.on_primary)
                } else {
                    (faded(t.ink, 0.16), t.soft_ink)
                };
                paper.rect(track, 12.0, bg)?;
                let (x, size) = if on {
                    (track.right() - 12.0, 8.5)
                } else {
                    (track.x + 12.0, 7.0)
                };
                paper.circle((x, track.y + 12.0), size, knob)
            }
            Kind::Button(name, glyph) => {
                paper.rect(r, round, quiet)?;
                layer(round, t.ink)?;
                paper.icon(glyph, (r.x + 17.0, cy), 16.0, t.ink)?;
                let words = Rect::new(r.x + 31.0, r.y, r.w - 37.0, r.h);
                paper.text(name, words, self.style(12.0, 600.0), t.ink)
            }
            Kind::Bye => {
                paper.rect(r, round, faded(t.error, 0.9))?;
                layer(round, t.on_error)?;
                let name = word("bye", self.lang);
                let wide = super::paper::width(paper.gpu, name, self.style(12.0, 600.0))?;
                let left = cx - (wide + 22.0) / 2.0;
                paper.icon(BYE, (left + 8.0, cy), 16.0, t.on_error)?;
                let words = Rect::new(left + 22.0, r.y, wide + 2.0, r.h);
                paper.text(name, words, self.style(12.0, 600.0), t.on_error)
            }
            Kind::Wheel => {
                paper.round_picture(&self.wheel, self.wheel_side, r)?;
                let [hue, sat, light] = self.hsv;
                let radius = r.w / 2.0;
                // As dark as the colour is, so the point on it looks like it.
                paper.circle((cx, cy), radius, [0.0, 0.0, 0.0, 1.0 - light])?;
                paper.outline(r, radius, 1.0, faded(t.ink, 0.2))?;
                let (reach, turn) = (sat * (radius - 7.0), hue * TAU);
                let at = (cx + turn.cos() * reach, cy + turn.sin() * reach);
                self.knob(paper, at)
            }
            Kind::Light => {
                let [hue, sat, light] = self.hsv;
                let track = Rect::new(r.x, r.y + 5.0, r.w, 14.0);
                let ends = [DARKEST, 1.0].map(|v| ink(from_hsv([hue, sat, v])));
                paper.gradient(track, 7.0, (ends[0], ends[1]), false)?;
                paper.outline(track, 7.0, 1.0, faded(t.ink, 0.2))?;
                let along = ((light - DARKEST) / (1.0 - DARKEST)).clamp(0.0, 1.0);
                let x = track.x + 7.0 + along * (track.w - 14.0);
                self.knob(paper, (x, track.y + 7.0))
            }
            Kind::Hex => {
                let [red, green, blue] = self.color(self.zone);
                let name = format!("#{red:02x}{green:02x}{blue:02x}");
                paper.text(&name, r, self.style(12.0, 600.0), t.ink)
            }
        }
    }

    fn knob(&self, paper: &Paper, at: (f32, f32)) -> Result<()> {
        paper.circle(at, 9.0, [0.0, 0.0, 0.0, 0.35])?;
        paper.circle(at, 8.0, [1.0; 4])?;
        paper.circle(at, 5.5, ink(self.color(self.zone)))
    }
}

/// A page being laid out, from top to bottom.
struct Page {
    items: Vec<Item>,
    y: f32,
}

impl Page {
    fn put(&mut self, rect: Rect, kind: Kind, press: Option<Press>) {
        self.items.push(Item { rect, kind, press });
    }

    fn name(&mut self, name: &'static str) {
        self.put(Rect::new(PAD, self.y, INNER, 16.0), Kind::Name(name), None);
        self.y += 20.0;
    }

    /// A few choices side by side in one track.
    fn track<const N: usize>(&mut self, height: f32, cells: [(Kind, Press); N]) {
        let track = Rect::new(PAD, self.y, INNER, height);
        self.put(track, Kind::Track, None);
        let wide = INNER / N as f32;
        for (n, (kind, press)) in cells.into_iter().enumerate() {
            let cell = Rect::new(PAD + n as f32 * wide, self.y, wide, height);
            self.put(cell, kind, Some(press));
        }
        self.y += height;
    }

    fn grid(&mut self, columns: usize, height: f32, gap: f32, cells: Vec<(Kind, Press)>) {
        let wide = (INNER - gap * (columns - 1) as f32) / columns as f32;
        let rows = cells.len().div_ceil(columns);
        for (n, (kind, press)) in cells.into_iter().enumerate() {
            let (column, row) = ((n % columns) as f32, (n / columns) as f32);
            let cell = Rect::new(
                PAD + column * (wide + gap),
                self.y + row * (height + gap),
                wide,
                height,
            );
            self.put(cell, kind, Some(press));
        }
        self.y += rows as f32 * (height + gap);
    }
}

fn to_hsv(color: [u8; 3]) -> [f32; 3] {
    let [r, g, b] = color.map(|v| f32::from(v) / 255.0);
    let max = r.max(g).max(b);
    let spread = max - r.min(g).min(b);
    if spread <= 0.0 {
        return [0.0, 0.0, max];
    }
    let turn = if max == r {
        (g - b) / spread
    } else if max == g {
        (b - r) / spread + 2.0
    } else {
        (r - g) / spread + 4.0
    };
    [(turn / 6.0).rem_euclid(1.0), spread / max, max]
}

fn from_hsv([h, s, v]: [f32; 3]) -> [u8; 3] {
    [5.0, 3.0, 1.0].map(|n| {
        let k = (n + h * 6.0).rem_euclid(6.0);
        let light = v - v * s * k.min(4.0 - k).clamp(0.0, 1.0);
        (light * 255.0).round() as u8
    })
}

/// Every colour at its brightest, `side` pixels across, blue first.
fn wheel(side: u32) -> Vec<[u8; 4]> {
    let radius = side as f32 / 2.0;
    let mut pixels = Vec::with_capacity((side * side) as usize);
    for y in 0..side {
        for x in 0..side {
            let (dx, dy) = (x as f32 + 0.5 - radius, y as f32 + 0.5 - radius);
            // Full where the knob can reach, as it picks.
            let sat = (dx.hypot(dy) / (radius * (1.0 - 14.0 / WHEEL))).min(1.0);
            let hue = (dy.atan2(dx) / TAU).rem_euclid(1.0);
            let [r, g, b] = from_hsv([hue, sat, 1.0]);
            pixels.push([b, g, r, 255]);
        }
    }
    pixels
}

#[cfg(test)]
mod tests {
    use windows::Win32::Foundation::POINT;

    use super::{
        super::{paper, tests},
        *,
    };

    const SCREEN: [f64; 4] = [0.0, 0.0, 1920.0, 1040.0];

    fn opened(her: [f64; 4], scale: f64) -> Panel {
        let room = Room {
            screen: SCREEN,
            her,
            scale,
        };
        Panel::open(&Settings::default(), Lang::Es, Theme::load(), &room)
    }

    /// The middle of the first thing that is `kind`, on the desktop.
    fn middle(panel: &Panel, is: impl Fn(&Kind) -> bool) -> [f64; 2] {
        let item = panel.items.iter().find(|i| is(&i.kind));
        let (x, y) = item.map_or((-1.0, -1.0), |i| i.rect.center());
        let scale = f64::from(panel.scale);
        [
            panel.at[0] + f64::from(x) * scale,
            panel.at[1] + f64::from(y) * scale,
        ]
    }

    fn click(panel: &mut Panel, is: impl Fn(&Kind) -> bool) -> Option<Choice> {
        let at = middle(panel, is);
        panel.press(at);
        panel.release(Some(at))
    }

    /// Every page is drawn, and stays in its layer:
    /// `MASCOT_PICTURES=<folder>` keeps them.
    #[test]
    fn every_page_is_drawn() -> Result<()> {
        let gpu = Gpu::new()?;
        let mut panel = opened([0.0; 4], 1.5);
        for (n, (tab, ..)) in TABS.into_iter().enumerate() {
            panel.tab = tab;
            panel.pick(Zone::Tips);
            panel.arrange();
            // The second, or whatever is there, with the pointer on it.
            panel.hover = panel.items.iter().rposition(|i| i.press.is_some());
            let size = panel.size();
            let whole = (size.0 + 40, size.1 + 30);
            let texture = tests::texture(&gpu, whole, false)?;
            let canvas = Canvas {
                texture: &texture,
                at: POINT {
                    x: tests::AT.0,
                    y: tests::AT.1,
                },
                size,
            };
            panel.draw(&gpu, &canvas)?;
            assert!(!panel.stale);
            let all = tests::pixels(&gpu, &texture, whole)?;
            tests::save(&format!("panel-{n}"), whole, &all)?;
            let rect = canvas.rect();
            assert!(all.iter().filter(|p| p[3] > 200).count() > 100_000);
            for (i, pixel) in all.iter().enumerate() {
                let (x, y) = ((i % whole.0 as usize) as i32, (i / whole.0 as usize) as i32);
                let inside =
                    (rect.left..rect.right).contains(&x) && (rect.top..rect.bottom).contains(&y);
                assert!(inside || pixel[3] == 0, "page {n} at {x}, {y}");
            }
        }
        Ok(())
    }

    /// No word is cut, in any language.
    #[test]
    fn every_word_fits() -> Result<()> {
        let gpu = Gpu::new()?;
        for lang in [Lang::En, Lang::Es, Lang::Fr, Lang::Pt] {
            let room = Room {
                screen: SCREEN,
                her: [0.0; 4],
                scale: 1.0,
            };
            let panel = Panel::open(&Settings::default(), lang, Theme::load(), &room);
            for (tab, ..) in TABS {
                for Item { rect, kind, .. } in panel.lay(tab).0 {
                    let (name, size, room) = match kind {
                        Kind::Segment(name, _) => (name, 11.5, rect.w - 4.0),
                        Kind::Tab(name, ..) => (name, 11.5, rect.w - 26.0),
                        Kind::Ask(name, _) => (name, 10.5, rect.w - 4.0),
                        Kind::Chip(name, _) => (name, 12.0, rect.w - 4.0),
                        Kind::Zone(name, ..) => (name, 11.5, rect.w - 30.0),
                        Kind::Button(name, _) => (name, 12.0, rect.w - 37.0),
                        Kind::Label(name) => (name, 11.5, rect.w),
                        // Two lines of it.
                        Kind::Hint(name) => (name, 11.5, rect.w * 1.85),
                        _ => continue,
                    };
                    let wide = paper::width(&gpu, name, panel.style(size, 600.0))?;
                    assert!(wide <= room, "{lang:?}: {name} takes {wide} of {room}");
                }
            }
        }
        Ok(())
    }

    #[test]
    fn it_always_fits_on_the_screen() {
        for scale in [1.0, 1.5, 2.0, 3.0] {
            for her in [
                [0.0, 700.0, 200.0, 1040.0],
                [1720.0, 700.0, 1920.0, 1040.0],
                [900.0, 0.0, 1100.0, 200.0],
                [200.0, 100.0, 1700.0, 1040.0],
            ] {
                let panel = opened(her, scale);
                let [x, y] = panel.at;
                let (w, h) = (
                    f64::from(WIDTH * panel.scale),
                    f64::from(panel.tallest * panel.scale),
                );
                assert!(x >= 0.0 && x + w <= 1920.0, "{x} at {scale}");
                assert!(y >= 0.0 && y + h <= 1040.5, "{y} and {h} at {scale}");
            }
        }
    }

    #[test]
    fn nothing_covers_anything() {
        let panel = opened([0.0; 4], 1.0);
        for (tab, ..) in TABS {
            let (items, height) = panel.lay(tab);
            let pressed: Vec<_> = items.iter().filter(|i| i.press.is_some()).collect();
            for (i, a) in pressed.iter().enumerate() {
                let r = a.rect;
                assert!(r.x >= 0.0 && r.right() <= WIDTH && r.bottom() <= height);
                for b in &pressed[i + 1..] {
                    let o = b.rect;
                    let apart = r.right() <= o.x + 0.01
                        || o.right() <= r.x + 0.01
                        || r.bottom() <= o.y + 0.01
                        || o.bottom() <= r.y + 0.01;
                    assert!(apart, "{:?} and {:?}", a.kind, b.kind);
                }
            }
        }
    }

    #[test]
    fn a_colour_is_picked_and_taken_back() {
        let mut panel = opened([0.0; 4], 1.5);
        click(&mut panel, |k| matches!(k, Kind::Tab(_, '\u{f19e}', _)));
        assert_eq!(panel.tab, Tab::Dress);
        let skirt = word("skirt", Lang::Es);
        click(
            &mut panel,
            |k| matches!(k, Kind::Zone(name, ..) if *name == skirt),
        );
        assert_eq!(panel.zone, Zone::Skirt);
        // Held at the right edge of the wheel: red.
        let mut at = middle(&panel, |k| *k == Kind::Wheel);
        panel.press(at);
        at[0] += 400.0;
        let Some(Choice::Change(trying, Sure::Trying)) = panel.pointer(Some(at)) else {
            panic!("nothing changed");
        };
        let red = trying.dyes().get(Zone::Skirt).unwrap_or_default();
        assert!(red[0] > 60 && red[1] == 0 && red[2] == 0, "{red:?}");
        assert!(panel.holds(at), "it follows the pointer off it");
        assert_eq!(
            panel.release(Some(at)),
            Some(Choice::Change(trying, Sure::Kept))
        );
        let Some(Choice::Change(own, Sure::Kept)) =
            click(&mut panel, |k| matches!(k, Kind::Button(..)))
        else {
            panic!("it does not go back");
        };
        assert!(own.colors.is_empty());
    }

    #[test]
    fn a_press_that_slips_off_does_nothing() {
        let mut panel = opened([0.0; 4], 1.0);
        let at = middle(&panel, |k| matches!(k, Kind::Ask(..)));
        panel.press(at);
        assert_eq!(panel.release(Some([at[0] + 300.0, at[1]])), None);
        panel.press(at);
        assert_eq!(panel.release(None), None);
        panel.press(at);
        assert_eq!(panel.release(Some(at)), Some(Choice::Come));
    }

    #[test]
    fn what_is_not_worn_has_no_colour() {
        let mut panel = opened([0.0; 4], 1.0);
        assert!(panel.shown().contains(&Zone::Stockings));
        panel.pick(Zone::Stockings);
        panel.settings.clothes = "jacket".into();
        panel.settings.hair = "bare".into();
        panel.pick(panel.zone);
        assert_eq!(panel.zone, Zone::Hair);
        assert!(panel.shown().contains(&Zone::Jacket));
        assert!(!panel.shown().contains(&Zone::Lace));
    }

    #[test]
    fn colours_survive_the_wheel() {
        for color in [
            [255, 107, 107],
            [29, 209, 161],
            [255; 3],
            [34, 47, 62],
            [0; 3],
        ] {
            assert_eq!(from_hsv(to_hsv(color)), color);
        }
    }
}
