//! The audio visualizer: the sound playing (whatever plays it) as bars, a
//! wave, a ring, liquid, a few pills or a pulse. In the cover's colour
//! unless the user picked another; it breathes quietly in silence.
//!
//! The user chooses how many bars, where the low end is and which way it
//! spreads from there, what the bars grow from, how much they move and what
//! they bring out ([`Visual`]). The song's volume does not matter: a soft
//! one fills the same room.

use std::f32::consts::{PI, TAU};

use norbanner_config::{Visual, Widget};
use norbanner_core::geom::Rect;
use norbanner_shell::spectrum::{BANDS, Frame};
use norbanner_theme::Color;

use super::{
    mouth,
    widgets::{accent, anim_time},
};
use crate::{icons, strings::word, ui::Ui};

/// The choice's name in the menu and the inspector.
pub fn name(visual: Visual) -> &'static str {
    word(match visual {
        Visual::Bars => "vis_bars",
        Visual::Flow => "vis_flow",
        Visual::Grow => "vis_grow",
        Visual::Sense => "vis_sense",
        Visual::Tone => "vis_tone",
        Visual::Look => "vis_look",
        Visual::Blend => "vis_blend",
        Visual::Hair => "hair",
    })
}

pub fn glyph(visual: Visual) -> char {
    match visual {
        Visual::Bars | Visual::Tone => icons::GRAPHIC_EQ,
        Visual::Flow => icons::PLAY_ARROW,
        Visual::Grow => icons::EXPAND_LESS,
        Visual::Sense => icons::VOLUME_UP,
        Visual::Look => icons::BRUSH,
        Visual::Blend => icons::IMAGE,
        Visual::Hair => icons::MOOD,
    }
}

/// What `choice` is called: a number of bars is itself.
pub fn choice_name(visual: Visual, choice: &'static str) -> &'static str {
    if visual == Visual::Bars && choice != "0" {
        return choice;
    }
    word(match choice {
        "0" => "vis_0",
        "right" => "vis_right",
        "left" => "vis_left",
        "center" => "vis_center",
        "edges" => "vis_edges",
        "bottom" => "vis_bottom",
        "middle" => "vis_middle",
        "top" => "vis_top",
        "low" => "vis_low",
        "high" => "vis_high",
        "even" => "vis_even",
        "bass" => "vis_bass",
        "voice" => "vis_voice",
        "treble" => "vis_treble",
        "color" => "vis_color",
        "line" => "vis_line",
        "neon" => "vis_neon",
        "none" => "vis_none",
        "soft" => "vis_soft",
        "strong" => "vis_strong",
        "clips" => "hair_clips",
        "brooch" => "hair_brooch",
        "band" => "hair_band",
        "bow" => "hair_bow",
        "fin" => "hair_fin",
        "bare" => "hair_bare",
        _ => "vis_normal",
    })
}

/// Which way the sound spreads: from where the low end is to the highs.
#[derive(Clone, Copy, PartialEq)]
enum Flow {
    Right,
    Left,
    Center,
    Edges,
}

impl Flow {
    /// How far from where it starts (0–1) is `t`, from left to right.
    fn at(self, t: f32) -> f32 {
        match self {
            Self::Right => t,
            Self::Left => 1.0 - t,
            Self::Center => (2.0 * t - 1.0).abs(),
            Self::Edges => 1.0 - (2.0 * t - 1.0).abs(),
        }
    }

    /// The same without a corner in the middle, for lines.
    fn round(self, t: f32) -> f32 {
        let from_middle = ((2.0 * t - 1.0).powi(2) + 0.02).sqrt();
        match self {
            Self::Center => from_middle,
            Self::Edges => 1.0 - from_middle,
            _ => self.at(t),
        }
    }

    /// It is the same at both sides.
    fn mirrored(self) -> bool {
        matches!(self, Self::Center | Self::Edges)
    }
}

/// The sound as a widget's choices show it.
pub struct Sound<'a> {
    frame: &'a Frame,
    flow: Flow,
    /// Added so that a soft song fills the same room as a loud one.
    lift: f32,
    gain: f32,
    /// How much the lows, the middle and the highs count.
    tone: [f32; 3],
}

impl<'a> Sound<'a> {
    pub fn new(frame: &'a Frame, widget: Option<&Widget>) -> Self {
        let choice = |f: fn(&Widget) -> &str| widget.map_or("", f);
        Self {
            frame,
            flow: match choice(Widget::flow) {
                "left" => Flow::Left,
                "center" => Flow::Center,
                "edges" => Flow::Edges,
                _ => Flow::Right,
            },
            lift: if frame.top > 0.05 {
                (0.92 - frame.top).clamp(0.0, 0.35)
            } else {
                0.0
            },
            gain: match choice(|w| &w.sense) {
                "low" => 0.65,
                "high" => 1.35,
                _ => 1.0,
            },
            tone: match choice(|w| &w.tone) {
                "bass" => [1.2, 0.7, 0.45],
                "voice" => [0.5, 1.2, 0.65],
                "treble" => [0.45, 0.8, 1.35],
                _ => [1.0; 3],
            },
        }
    }

    /// A band's height as drawn, `u` (0–1) from low to high.
    fn shown(&self, band: f32, u: f32) -> f32 {
        // What is barely heard stays down.
        let lifted = band + self.lift * (band * 5.0).min(1.0);
        let punch = ((lifted - 0.12) / 0.88).max(0.0).powf(1.35);
        let [low, middle, high] = self.tone;
        let tone = if u < 0.5 {
            low + (middle - low) * u * 2.0
        } else {
            middle + (high - middle) * (u - 0.5) * 2.0
        };
        (punch * self.gain * tone).min(1.0)
    }

    /// `bands` around `u`, `half` to each side: the loudest of the ones it
    /// takes in, or smoothly between two.
    fn read(&self, bands: &[f32; BANDS], u: f32, half: f32) -> f32 {
        let last = BANDS - 1;
        let u = u.clamp(0.0, 1.0);
        // The very top of the scale is empty in most songs.
        let place = |u: f32| u * 0.95 * BANDS as f32;
        let (from, to) = (place(u - half), place(u + half));
        let band = if to - from > 2.5 {
            let from = (from.max(0.0) as usize).min(last);
            let to = (to.ceil() as usize).clamp(from + 1, BANDS);
            bands[from..to].iter().copied().fold(0.0, f32::max)
        } else {
            let x = (place(u) - 0.5).clamp(0.0, last as f32);
            let (i, part) = (x as usize, x.fract());
            let part = part * part * (3.0 - 2.0 * part);
            bands[i] + (bands[(i + 1).min(last)] - bands[i]) * part
        };
        self.shown(band, u)
    }

    /// Where bar `i` of `n` is on the scale, and half its share of it.
    fn place(&self, i: usize, n: usize) -> (f32, f32) {
        let n = n.max(1) as f32;
        let share = if self.flow.mirrored() { 1.0 } else { 0.5 };
        (self.flow.at((i as f32 + 0.5) / n), share / n)
    }

    /// How high bar `i` of `n` is, 0–1.
    pub fn bar(&self, i: usize, n: usize) -> f32 {
        let (u, half) = self.place(i, n);
        self.read(&self.frame.bands, u, half)
    }

    fn peak(&self, i: usize, n: usize) -> f32 {
        let (u, half) = self.place(i, n);
        self.read(&self.frame.peaks, u, half)
    }

    /// The sound around `u` without its detail, for lines and liquid.
    fn swell(&self, u: f32) -> f32 {
        (-4..=4)
            .map(|n| self.read(&self.frame.bands, u + n as f32 * 0.02, 0.0))
            .sum::<f32>()
            / 9.0
    }

    fn quiet(&self) -> bool {
        self.frame.level < 0.01
    }
}

/// How many bars: the user's, as far as they can be told apart in `room`,
/// or one every `each`.
fn count(widget: &Widget, room: f32, each: f32, least: usize) -> usize {
    let most = ((room / 3.0) as usize).max(least);
    match widget.bars as usize {
        0 => ((room / each) as usize).clamp(least, 128),
        n => n,
    }
    .min(most)
}

/// Whether it has an eye that follows the pointer.
pub fn has_eye(widget: &Widget) -> bool {
    widget.kind == "visualizer" && widget.style == "mouth" && widget.shows("eye")
}

/// The visualizer in `r`, over the wallpaper that covers `bounds`.
pub fn draw(ui: &mut Ui, widget: &Widget, r: Rect, bounds: Rect) {
    let state = ui.state;
    let sound = Sound::new(&state.spectrum, Some(widget));
    let (picked, _, _) = accent(ui, widget);
    let main = if widget.color == "primary" {
        state.cover_color.unwrap_or(picked)
    } else {
        picked
    };
    let light = main.mix(Color::rgba(1.0, 1.0, 1.0, 1.0), 0.35);
    let look = Look {
        sound,
        clock: anim_time(ui.now),
        main,
        light,
    };
    match widget.style.as_str() {
        "wave" => wave(ui, r, &look),
        "circle" => circle(ui, widget, r, &look),
        "fluid" => fluid(ui, widget, r, &look),
        "minimal" => minimal(ui, widget, r, &look),
        "pulse" => pulse(ui, r, &look),
        "mouth" => sing(ui, widget, r, bounds, &look),
        _ => bars(ui, widget, r, &look),
    }
}

/// What every style draws with.
struct Look<'a> {
    sound: Sound<'a>,
    clock: f32,
    main: Color,
    light: Color,
}

impl Look<'_> {
    /// The least a bar shows at `u`: in silence a slow ripple that leaves
    /// from where the sound does.
    fn idle(&self, u: f32) -> f32 {
        if self.sound.quiet() {
            0.05 + 0.035 * (self.clock * 1.7 - u * 9.0).sin()
        } else {
            0.0
        }
    }

    fn bar(&self, i: usize, n: usize) -> f32 {
        self.sound
            .bar(i, n)
            .max(self.idle(self.sound.place(i, n).0))
    }
}

fn bars(ui: &mut Ui, widget: &Widget, r: Rect, look: &Look) {
    let n = count(widget, r.w, 11.0, 12);
    let slot = r.w / n as f32;
    let bw = (slot * 0.62).max(1.5);
    let peaks = widget.shows("peaks");
    let cap = (bw * 0.3).clamp(1.5, 3.0);
    // Room for the peaks past the highest bar.
    let room = if peaks { r.h - cap * 2.0 } else { r.h };
    let middle = widget.grow == "middle";
    let place = |i: usize, h: f32| {
        let x = r.x + slot * i as f32 + (slot - bw) / 2.0;
        let y = match widget.grow.as_str() {
            "top" => r.y,
            "middle" => r.y + (r.h - h) / 2.0,
            _ => r.bottom() - h,
        };
        Rect::new(x, y, bw, h)
    };
    let least = bw.min(6.0);
    let all: Vec<Rect> = (0..n)
        .map(|i| place(i, (look.bar(i, n) * room).max(least)))
        .collect();
    let soft = look.main.with_alpha(0.55);
    let (top, bottom) = match widget.grow.as_str() {
        "top" => (soft, look.light),
        "middle" => (look.light, look.main.with_alpha(0.75)),
        _ => (look.light, soft),
    };
    ui.p.bars_vgradient(&all, top, bottom);
    if !peaks || look.sound.quiet() {
        return;
    }
    let c = look.light.with_alpha(0.9);
    for i in 0..n {
        let v = look.sound.peak(i, n);
        if v < 0.02 {
            continue;
        }
        let far = place(
            i,
            (v * room).max(least) + cap * if middle { 4.0 } else { 2.0 },
        );
        if widget.grow != "top" {
            ui.p.rect(Rect::new(far.x, far.y, bw, cap), cap / 2.0, c);
        }
        if widget.grow != "bottom" {
            let y = far.bottom() - cap;
            ui.p.rect(Rect::new(far.x, y, bw, cap), cap / 2.0, c);
        }
    }
}

/// Three strands that swell with the sound and travel the way it spreads.
fn wave(ui: &mut Ui, r: Rect, look: &Look) {
    let (_, cy) = r.center();
    let steps = ((r.w / 5.0) as usize).clamp(48, 200);
    let beat = look.sound.frame.beat;
    let quiet = look.sound.quiet();
    // Where each point is and how far it can go, for every strand.
    let along: Vec<(f32, f32, f32)> = (0..=steps)
        .map(|i| {
            let t = i as f32 / steps as f32;
            let u = look.sound.flow.at(t);
            let swell = if quiet {
                0.12
            } else {
                0.06 + 0.94 * look.sound.swell(u * 0.8)
            };
            // Both ends rest on the line.
            let edge = (t * PI).sin().max(0.0).powf(0.7);
            (t, look.sound.flow.round(t), swell * edge)
        })
        .collect();
    let turns = (r.w / 130.0).clamp(1.5, 7.0);
    let strands = [
        (0.55, 1.7, 0.6, 1.4, look.main.with_alpha(0.35)),
        (-0.75, 1.25, 0.8, 1.6, look.main.with_alpha(0.6)),
        (1.0, 1.0, 1.0, 2.4, look.light),
    ];
    for (n, (high, quick, pace, width, colour)) in strands.into_iter().enumerate() {
        let points: Vec<(f32, f32)> = along
            .iter()
            .map(|&(t, from, swell)| {
                let phase = from * turns * quick * TAU - look.clock * 4.2 * pace;
                let y = phase.sin() * swell * high * (0.92 + 0.08 * beat);
                (r.x + r.w * t, cy - y * r.h * 0.48)
            })
            .collect();
        if n == 2 {
            ui.p.polyline(&points, 7.0, look.main.with_alpha(0.16));
        }
        ui.p.polyline(&points, width, colour);
    }
}

fn circle(ui: &mut Ui, widget: &Widget, r: Rect, look: &Look) {
    let (cx, cy) = r.center();
    let side = r.w.min(r.h);
    let beat = look.sound.frame.beat;
    let base = side * 0.27 * (1.0 + beat * 0.06);
    let reach = side * 0.2;
    let n = count(widget, TAU * base, 5.4, 48);
    let width = (TAU * base / n as f32 * 0.55).max(1.2);
    ui.p.radial(
        cx,
        cy,
        base,
        &[
            (0.0, look.main.with_alpha(0.16 + 0.26 * beat)),
            (1.0, look.main.with_alpha(0.0)),
        ],
    );
    let peaks = widget.shows("peaks") && !look.sound.quiet();
    let mirrored = look.sound.flow.mirrored();
    // The middle of a mirrored sound is at the top, where the rest start.
    let start = if mirrored { PI / 2.0 } else { -PI / 2.0 };
    for i in 0..n {
        let t = (i as f32 + 0.5) / n as f32;
        // Clockwise from the top. Its two ends meet there: the last few
        // bars go over to the first.
        let (from, over) = if mirrored {
            (i, 0.0)
        } else {
            match look.sound.flow {
                Flow::Left => (i, ((0.08 - t) / 0.08).max(0.0)),
                _ => (i, ((t - 0.92) / 0.08).max(0.0)),
            }
        };
        let first = if look.sound.flow == Flow::Left {
            n - 1
        } else {
            0
        };
        let join = |v: f32, other: f32| v + (other - v) * over * over * (3.0 - 2.0 * over);
        let v = join(look.bar(from, n), look.bar(first, n));
        let angle = t * TAU + start;
        let (c, s) = (angle.cos(), angle.sin());
        let at = |far: f32| (cx + c * far, cy + s * far);
        // It grows outwards, and a little inwards.
        ui.p.line(
            at(base - v * reach * 0.3),
            at(base + 2.0 + v * reach),
            width,
            look.main.mix(look.light, v),
        );
        if peaks {
            let v = join(look.sound.peak(from, n), look.sound.peak(first, n));
            let (x, y) = at(base + 6.0 + width + v * reach);
            let c = look.light.with_alpha(0.85);
            ui.p.circle(x, y, (width * 0.4).max(0.9), c);
        }
    }
    let inner = base - reach * 0.42;
    ui.p.outline(
        Rect::new(cx - inner, cy - inner, inner * 2.0, inner * 2.0),
        inner,
        1.2,
        look.light.with_alpha(0.25 + 0.35 * beat),
    );
}

fn fluid(ui: &mut Ui, widget: &Widget, r: Rect, look: &Look) {
    let beat = look.sound.frame.beat;
    let steps = ((r.w / 7.0) as usize).clamp(40, 160);
    let along: Vec<(f32, f32, f32)> = (0..=steps)
        .map(|i| {
            let t = i as f32 / steps as f32;
            let u = look.sound.flow.at(t);
            let v = look.sound.swell(u).max(look.idle(u));
            (t, look.sound.flow.round(t), v)
        })
        .collect();
    let layers = [
        (look.main, 0.5, 0.0),
        (look.light, 0.35, 1.7),
        (ui.pal.tertiary.mix(look.main, 0.5), 0.28, 3.1),
    ];
    for (k, (colour, alpha, phase)) in layers.into_iter().enumerate() {
        let k = k as f32;
        let crest: Vec<(f32, f32)> = along
            .iter()
            .map(|&(t, from, v)| {
                // The swell leaves from where the sound does.
                let phase = from * TAU * (1.4 + k * 0.4) - look.clock * (1.1 + k * 0.4) + phase;
                let h =
                    r.h * (0.12 + 0.68 * v + 0.05 * phase.sin() + 0.06 * beat) * (1.0 - k * 0.18);
                (r.x + r.w * t, h.clamp(4.0, r.h))
            })
            .collect();
        let (strong, faint) = (colour.with_alpha(alpha), colour.with_alpha(alpha * 0.15));
        let side = |y: &dyn Fn(f32) -> f32| -> Vec<(f32, f32)> {
            crest.iter().map(|&(x, h)| (x, y(h))).collect()
        };
        let (points, top, bottom) = match widget.grow.as_str() {
            "top" => {
                let mut points = side(&|h| r.y + h);
                points.extend([(r.right(), r.y), (r.x, r.y)]);
                (points, faint, strong)
            }
            "middle" => {
                let cy = r.y + r.h / 2.0;
                let mut points = side(&|h| cy - h / 2.0);
                points.extend(side(&|h| cy + h / 2.0).into_iter().rev());
                (points, strong, colour.with_alpha(alpha * 0.55))
            }
            _ => {
                let mut points = side(&|h| r.bottom() - h);
                points.extend([(r.right(), r.bottom()), (r.x, r.bottom())]);
                (points, strong, faint)
            }
        };
        ui.p.shape(&points, top, bottom, None);
    }
}

/// A few round pills, from the middle.
fn minimal(ui: &mut Ui, widget: &Widget, r: Rect, look: &Look) {
    let (cx, cy) = r.center();
    let wide = (r.h * 0.13).clamp(5.0, 14.0);
    let n = match widget.bars {
        0 => 5,
        _ => count(widget, r.w, 11.0, 5),
    };
    // As they are designed, or thinner when they are many.
    let slot = (wide * 1.8).min((r.w + wide * 0.8) / n as f32);
    let bw = slot / 1.8;
    let left = cx - (slot * n as f32 - bw * 0.8) / 2.0;
    for i in 0..n {
        let v = look.bar(i, n);
        let h = (bw + v * (r.h - bw)).min(r.h);
        ui.p.rect(
            Rect::new(left + i as f32 * slot, cy - h / 2.0, bw, h),
            bw / 2.0,
            look.main.mix(look.light, v),
        );
    }
}

/// A mouth that says the words of the song. Its tongue is red unless the user
/// picked a colour.
fn sing(ui: &mut Ui, widget: &Widget, r: Rect, bounds: Rect, look: &Look) {
    let frame = look.sound.frame;
    let pose = mouth::Pose {
        open: mouth::opening(frame.voice, look.sound.gain),
        wide: frame.wide,
        tongue: if widget.color == "primary" {
            Color::rgba(0.9, 0.29, 0.36, 1.0)
        } else {
            look.main
        },
        // In the colour of the theme that was chosen, or the user's own.
        line: (widget.look != "color").then(|| accent(ui, widget).0),
        neon: widget.look == "neon",
        eye: has_eye(widget).then(|| {
            // How far aside and down the pointer is: near it turns little.
            let to = ui.state.gaze.map_or((0.0, 0.0), |(x, y)| {
                let (dx, dy) = (x - r.center().0, y - (r.y + r.h * 0.3));
                let far = dx.hypot(dy) + r.h * 0.6;
                (dx / far, dy / far)
            });
            mouth::Eye::new(frame.level, frame.beat, look.clock, to)
        }),
    };
    // How much of the light, and how solid it stays.
    let (much, solid) = match widget.blend.as_str() {
        "soft" => (0.6, 0.96),
        "strong" => (0.95, 0.86),
        _ => return mouth::draw(ui, r, &pose),
    };
    let place = ui.p.whole_pixels(r);
    let gain = crate::ui::still_wallpaper(ui.config, ui.state)
        .then(|| light_gain(ui, place, bounds))
        .flatten();
    let Some((gain, layer)) = gain.and_then(|gain| Some((gain, ui.p.begin_layer(place)?))) else {
        return mouth::draw(ui, r, &pose);
    };
    mouth::draw(ui, r, &pose);
    let drawing = ui.p.end_layer(layer);
    let Some(layer) = ui.p.begin_layer(place) else {
        ui.p.show_layer(&drawing, place);
        return;
    };
    super::widgets::wallpaper(ui, bounds);
    let light = ui.p.end_layer(layer);
    ui.p.lit_layer(&drawing, &light, place, gain, much, solid);
}

/// How much the wallpaper under `r` is lifted so that its usual light leaves
/// a drawing as it is: only its shades and its shines change it.
fn light_gain(ui: &Ui, r: Rect, bounds: Rect) -> Option<f32> {
    const LOOKS: usize = 20;
    let (_, wall) = ui.state.wallpaper.as_ref()?;
    let size = (wall.width, wall.height);
    let mut sum = 0.0;
    for n in 0..LOOKS * LOOKS {
        let along = |n: usize| (n as f32 + 0.5) / LOOKS as f32;
        let at = (r.x + r.w * along(n % LOOKS), r.y + r.h * along(n / LOOKS));
        let [x, y] = super::depth::in_picture(size, bounds, at);
        let pixel = |v: f32, most: u32| ((v * most as f32) as usize).min(most as usize - 1);
        let i = (pixel(y, size.1) * size.0 as usize + pixel(x, size.0)) * 4;
        let [b, g, r] = wall.bgra.get(i..i + 3)?.try_into().ok()?;
        sum += (f32::from(r) * 0.3 + f32::from(g) * 0.59 + f32::from(b) * 0.11) / 255.0;
    }
    // A dark corner stays darker: it is in the shade.
    Some((0.8 / (sum / (LOOKS * LOOKS) as f32).max(0.01)).clamp(1.0, 2.6))
}

/// A drop that beats and takes the sound's shape, with rings leaving it.
fn pulse(ui: &mut Ui, r: Rect, look: &Look) {
    let (cx, cy) = r.center();
    let side = r.w.min(r.h);
    let base = side * 0.17;
    let (beat, level) = (look.sound.frame.beat, look.sound.frame.level);
    ui.p.radial(
        cx,
        cy,
        side * 0.5 * (0.7 + 0.3 * beat),
        &[
            (0.0, look.main.with_alpha(0.35 + 0.3 * beat)),
            (1.0, look.main.with_alpha(0.0)),
        ],
    );
    for k in 0..3 {
        let phase = (look.clock * 0.55 + k as f32 / 3.0).fract();
        // Quick at first, slower as it goes.
        let gone = 1.0 - (1.0 - phase).powi(2);
        let radius = base + gone * side * 0.32;
        ui.p.outline(
            Rect::new(cx - radius, cy - radius, radius * 2.0, radius * 2.0),
            radius,
            2.2 - 1.4 * phase,
            look.light
                .with_alpha((1.0 - phase) * (0.18 + 0.6 * level).min(0.8)),
        );
    }
    // The lows push three wide lobes, the voice five and the highs eight.
    let (low, middle, high) = (
        look.sound.swell(0.1),
        look.sound.swell(0.42),
        look.sound.swell(0.75),
    );
    let drop = |scale: f32, much: f32, turn: f32| -> Vec<(f32, f32)> {
        const POINTS: usize = 96;
        (0..POINTS)
            .map(|i| {
                let angle = i as f32 / POINTS as f32 * TAU;
                let lobes = 0.22 * low * (angle * 3.0 + turn).cos()
                    + 0.14 * middle * (angle * 5.0 - turn * 1.7).cos()
                    + 0.08 * high * (angle * 8.0 + turn * 2.3).cos();
                let radius = base * scale * (1.0 + 0.25 * beat + 0.2 * low + much * lobes);
                (cx + angle.cos() * radius, cy + angle.sin() * radius)
            })
            .collect()
    };
    let turn = look.clock * 1.1;
    let soft = look.main.with_alpha(0.45);
    ui.p.shape(&drop(1.12, 1.3, -turn), soft, soft, None);
    ui.p.shape(&drop(0.85, 0.8, turn), look.light, look.main, None);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn widget(style: &str, flow: &str) -> Widget {
        Widget {
            kind: "visualizer".into(),
            style: style.into(),
            flow: flow.into(),
            ..Widget::default()
        }
    }

    /// Only the low end sounds.
    fn lows() -> Frame {
        let mut frame = Frame {
            level: 0.5,
            top: 0.9,
            ..Frame::default()
        };
        frame.bands[..12].fill(0.9);
        frame
    }

    #[test]
    fn the_sound_leaves_from_the_chosen_side() {
        let frame = lows();
        let n = 32;
        for (flow, loud, still) in [
            ("right", vec![0], vec![15, 31]),
            ("left", vec![31], vec![0, 15]),
            ("center", vec![15, 16], vec![0, 31]),
            ("edges", vec![0, 31], vec![15, 16]),
        ] {
            let widget = widget("bars", flow);
            let sound = Sound::new(&frame, Some(&widget));
            for i in loud {
                assert!(sound.bar(i, n) > 0.6, "{flow}: {i} should be up");
            }
            for i in still {
                assert!(sound.bar(i, n) < 0.05, "{flow}: {i} should be down");
            }
        }
    }

    /// A point that is not a number would leave the whole line out.
    #[test]
    fn everything_can_be_drawn() {
        let frame = lows();
        for flow in ["right", "left", "center", "edges"] {
            let widget = widget("wave", flow);
            let sound = Sound::new(&frame, Some(&widget));
            for t in [0.0, 0.5, 1.0] {
                let u = sound.flow.at(t);
                assert!(sound.swell(u).is_finite() && sound.flow.round(t).is_finite());
                assert!((t * PI).sin().max(0.0).powf(0.7).is_finite());
            }
        }
    }

    #[test]
    fn a_soft_song_fills_as_much() {
        let widget = widget("bars", "right");
        let at = |loud: f32| {
            let frame = Frame {
                level: 0.3,
                bands: [loud; BANDS],
                top: loud,
                ..Frame::default()
            };
            Sound::new(&frame, Some(&widget)).bar(4, 32)
        };
        assert!((at(0.92) - at(0.65)).abs() < 0.02);
        // But silence is not lifted.
        assert!(at(0.03) < 0.01);
    }

    #[test]
    fn bars_never_run_into_each_other() {
        let mut widget = widget("bars", "right");
        assert_eq!(count(&widget, 352.0, 11.0, 12), 32);
        // Stretched: more bars, not wider ones.
        assert_eq!(count(&widget, 1200.0, 11.0, 12), 109);
        widget.bars = 128;
        assert_eq!(count(&widget, 1200.0, 11.0, 12), 128);
        assert_eq!(count(&widget, 150.0, 11.0, 12), 50);
    }
}
