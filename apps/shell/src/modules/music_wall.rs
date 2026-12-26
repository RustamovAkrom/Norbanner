//! The musical wallpaper: the word being sung, as large as the screen lets
//! it be, over a gradient of one colour. Each beat swaps the two looks:
//! bright letters over the dark, and dark ones over the light. What the
//! user keeps in front of the wallpaper stays in front of all of it.

use std::time::{Duration, Instant};

use norbanner_config::MusicLook;
use norbanner_core::geom::Rect;
use norbanner_shell::spectrum::Frame;
use norbanner_theme::{Color, Palette};

use crate::{
    actions::{Action, Desk},
    render::paint::TextStyle,
    state::SystemState,
    strings::{text, word},
    ui::Ui,
};

/// How long one look takes to give way to the other.
const TURN: Duration = Duration::from_millis(60);
/// The least time between two swaps: at most three times there and back in
/// a second. More, on a whole screen, can bring on a seizure.
const APART: Duration = Duration::from_millis(170);
/// After this long without a swap, a light hit is enough for one.
const PATIENCE: Duration = Duration::from_millis(300);
/// How long a hit pushes the letters and the light.
const PUSH: Duration = Duration::from_millis(190);
/// How long a new word takes to settle.
const POP: Duration = Duration::from_millis(110);
/// How much taller than drawn the letters may get to fill the screen.
const STRETCH: f32 = 1.45;
const SILENCE: &str = "...";
/// What the inspector's wheel picks for, instead of a widget: the colour at
/// the left; the next one, at the right.
pub const WALL: usize = usize::MAX - 1;

/// The panel its colours are chosen in.
#[derive(Clone, Debug, PartialEq)]
pub struct Panel {
    /// The screen it is on.
    pub screen: u32,
    /// The colour at the right is the one being chosen.
    pub right: bool,
    /// Where the user left it.
    pub at: Option<(f32, f32)>,
    /// Where it is held from, while it is dragged.
    pub held: Option<(f32, f32)>,
}

impl Panel {
    pub fn on(screen: u32) -> Self {
        Self {
            screen,
            right: true,
            at: None,
            held: None,
        }
    }
}

/// What can be pressed in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choose {
    /// Nothing: a place to hold it from.
    Hold,
    /// The colour at the left, or at the right.
    Side(bool),
    Song,
    Theme,
    Own,
    Done,
}

/// Which of the two looks shows, and since when.
#[derive(Clone, Copy, Debug, Default)]
pub struct Beats {
    second: bool,
    turned: Option<Instant>,
    /// The last hit: how strong, and when.
    push: Option<(f32, Instant)>,
    hits: u32,
}

impl Beats {
    /// Takes the sound of this moment: the looks swap with its hits, and
    /// the ones too light or too soon for it only push.
    pub fn hear(&mut self, sound: &Frame, now: Instant) {
        // Counted from none again when the sound is listened to anew.
        let new = sound.hits > self.hits;
        self.hits = sound.hits;
        if new {
            self.hit(sound.hit, now);
        }
    }

    pub fn hit(&mut self, strength: f32, now: Instant) {
        self.push = Some((strength, now));
        let least = if strength >= 0.7 { APART } else { PATIENCE };
        if self
            .turned
            .is_none_or(|at| now.saturating_duration_since(at) >= least)
        {
            self.second = !self.second;
            self.turned = Some(now);
        }
    }

    /// How far the look showing has taken over, from 0 to 1.
    fn turn(&self, now: Instant) -> f32 {
        self.turned.map_or(1.0, |at| through(at, TURN, now))
    }

    /// How much of the last hit is left, from 1 to 0.
    fn pushed(&self, now: Instant) -> f32 {
        self.push.map_or(0.0, |(strength, at)| {
            strength * (1.0 - through(at, PUSH, now)).powi(2)
        })
    }
}

fn through(since: Instant, takes: Duration, now: Instant) -> f32 {
    (now.saturating_duration_since(since).as_secs_f32() / takes.as_secs_f32()).min(1.0)
}

/// Whether it is between two looks, or a word is settling.
pub fn moves(state: &SystemState, now: Instant) -> bool {
    state.beats.turn(now) < 1.0
        || state.beats.pushed(now) > 0.0
        || word_since(state).is_some_and(|at| through(at, POP, now) < 1.0)
}

fn word_since(state: &SystemState) -> Option<Instant> {
    let view = state.lyrics.as_ref()?;
    Some(view.word_changed.max(view.changed))
}

/// The word being sung now; `None` while nobody sings.
fn sung(state: &SystemState) -> Option<&str> {
    if !state.media.as_ref().is_some_and(|track| track.playing) {
        return None;
    }
    let view = state.lyrics.as_ref()?;
    let at = view.current?;
    let line = view.lines.get(at)?;
    if line.text.trim().is_empty() {
        return None;
    }
    let (line, words) = if view.words > 0 {
        (line, view.words)
    } else {
        // The line has begun and its first word has not: the last one stays.
        let before = view.lines.get(at.checked_sub(1)?)?;
        (before, before.words.len())
    };
    let end = line.words.get(words.checked_sub(1)?)?.end;
    let word = line.text.get(..end)?.split_whitespace().next_back()?;
    let bare = word.trim_matches(|c: char| {
        !c.is_alphanumeric() && !matches!(c, '!' | '?' | '¡' | '¿' | '$' | '&' | '%' | '+')
    });
    (!bare.is_empty()).then_some(bare)
}

/// `c` as lively as it gets with the same hue; a grey, black too, is as
/// light as it gets: over the dark, anything less would not be seen.
fn lively(c: Color) -> Color {
    if c.r.max(c.g).max(c.b) < 0.04 {
        return WHITE;
    }
    let most = c.r.max(c.g).max(c.b).max(0.001);
    let least = c.r.min(c.g).min(c.b);
    let spread = (most - least) / most;
    let part = |v: f32| {
        let v = v / most;
        if spread < 0.12 {
            v * 0.95
        } else {
            // The weakest of the three at a tenth of the strongest.
            let low = least / most;
            let k = ((v - low) / (1.0 - low)).clamp(0.0, 1.0);
            let floor = low.min(0.1);
            (floor + (1.0 - floor) * k) * 0.95
        }
    };
    Color::rgba(part(c.r), part(c.g), part(c.b), 1.0)
}

const WHITE: Color = Color::rgba(0.95, 0.95, 0.95, 1.0);

fn dimmed(c: Color, by: f32) -> Color {
    Color::rgba(c.r * by, c.g * by, c.b * by, 1.0)
}

/// Whether the colours are the user's own.
pub fn own(chosen: MusicLook) -> bool {
    chosen.color == "own"
}

/// The colour its two come from, unless they are the user's own: the song's
/// cover's or the theme's.
fn base(chosen: MusicLook, state: &SystemState, pal: &Palette) -> Color {
    lively(match chosen.color {
        "theme" => pal.primary,
        _ => match state.cover_color {
            Some(colour) => colour,
            // A cover with no colour, in black and white.
            None if state.ambient.is_some() => WHITE,
            None => pal.primary,
        },
    })
}

/// Whether what plays has a white cover: its black and white starts from the
/// white.
fn white_cover(chosen: MusicLook, state: &SystemState) -> bool {
    let Some((_, wash)) = &state.ambient else {
        return false;
    };
    if state.cover_color.is_some() || own(chosen) || chosen.color == "theme" {
        return false;
    }
    let pixels = wash.bgra.as_chunks::<4>().0;
    let sum: u32 = pixels
        .iter()
        .map(|p| u32::from(p[0]) + u32::from(p[1]) + u32::from(p[2]))
        .sum();
    sum as f32 > pixels.len() as f32 * 3.0 * 255.0 * 0.55
}

/// The two colours of the gradient, at the left and at the right.
pub fn pair(chosen: MusicLook, state: &SystemState, pal: &Palette) -> (Color, Color) {
    let base = base(chosen, state, pal);
    let (left, right) = (dimmed(base, 0.12), base);
    if !own(chosen) {
        return (left, right);
    }
    let of = |hex: &str, other| norbanner_config::parse_hex(hex).map_or(other, Color::from_u32);
    (of(chosen.left, left), of(chosen.right, right))
}

/// One of the two: its gradient, from the left to the right, and its letters.
#[derive(Clone, Copy, Debug)]
struct Look {
    left: Color,
    right: Color,
    ink: Color,
    /// Their edge, where no colour reads on both ends of the gradient.
    rim: Option<Color>,
}

/// How light `c` is to the eye, from 0 to 1.
fn light(c: Color) -> f32 {
    let part = |v: f32| v.clamp(0.0, 1.0).powf(2.2);
    0.2126 * part(c.r) + 0.7152 * part(c.g) + 0.0722 * part(c.b)
}

/// How well `ink` reads all along a gradient: the least contrast on it.
fn reads(ink: Color, left: Color, right: Color) -> f32 {
    let ink = light(ink) + 0.05;
    [left, left.mix(right, 0.5), right]
        .map(|ground| {
            let ground = light(ground) + 0.05;
            ink.max(ground) / ink.min(ground)
        })
        .into_iter()
        .fold(f32::MAX, f32::min)
}

/// The two looks. Of one colour: the light over the dark, and the dark over
/// the light. Of the user's own two: the gradient as it is, and as dark (or,
/// if it is dark already, as light) as makes a difference; the letters of
/// each are the ones of its colours that read well.
fn looks(chosen: MusicLook, state: &SystemState, pal: &Palette) -> [Look; 2] {
    if !own(chosen) {
        let base = base(chosen, state, pal);
        let mut looks = [
            Look {
                left: dimmed(base, 0.03),
                right: dimmed(base, 0.36),
                ink: base,
                rim: None,
            },
            Look {
                left: dimmed(base, 0.62),
                right: base,
                ink: dimmed(base, 0.07),
                rim: None,
            },
        ];
        if white_cover(chosen, state) {
            looks.reverse();
            looks[0].left = dimmed(base, 0.8);
        }
        return looks;
    }
    let (left, right) = pair(chosen, state, pal);
    let dressed = |left: Color, right: Color| {
        // The livelier end's colour, and what is left of it in the extremes.
        let main = lively(if light(right) >= light(left) {
            right
        } else {
            left
        });
        let other = lively(if light(right) >= light(left) {
            left
        } else {
            right
        });
        let white = Color::rgba(1.0, 1.0, 1.0, 1.0);
        let inks = [dimmed(main, 0.07), main, other, white.mix(main, 0.12)];
        let ink = inks
            .into_iter()
            .find(|ink| reads(*ink, left, right) >= 4.0)
            .or_else(|| {
                let least = |ink: &Color| reads(*ink, left, right);
                inks.into_iter()
                    .max_by(|a, b| least(a).total_cmp(&least(b)))
            })
            .unwrap_or(white);
        let rim = (reads(ink, left, right) < 3.0).then(|| {
            // Against the letters, whichever they are.
            if light(ink) > 0.18 { inks[0] } else { inks[3] }
        });
        Look {
            left,
            right,
            ink,
            rim,
        }
    };
    let dark = light(left).max(light(right)) < 0.06;
    let second = if dark {
        dressed(lively(left), lively(right))
    } else {
        dressed(dimmed(left, 0.22), dimmed(right, 0.3))
    };
    [dressed(left, right), second]
}

/// The whole of it over `bounds`, instead of the wallpaper.
pub fn draw(ui: &mut Ui, bounds: Rect) {
    let beats = ui.state.beats;
    let (turn, push) = (beats.turn(ui.now), beats.pushed(ui.now));
    let [first, second] = looks(
        ui.config.desktop.music_look(ui.state.screen),
        ui.state,
        ui.pal,
    );
    let (now, before) = if beats.second {
        (second, first)
    } else {
        (first, second)
    };
    let mut letters = now.ink;
    if turn < 1.0 {
        ui.p.rect_hgradient(bounds, 0.0, before.left, before.right);
        letters = before.ink.mix(now.ink, turn);
    }
    ui.p.faded(turn, |p| p.rect_hgradient(bounds, 0.0, now.left, now.right));
    if push > 0.0 {
        // The light at the right reaches further in with each hit.
        let lit = lively(if light(now.right) >= light(now.left) {
            now.right
        } else {
            now.left
        });
        let amount = if light(now.ink) > light(now.right) {
            0.22
        } else {
            0.5
        };
        ui.p.faded(push * amount, |p| {
            p.rect_hgradient(bounds, 0.0, lit.with_alpha(0.15), lit);
        });
    }

    let state = ui.state;
    let shown = sung(state).map_or_else(|| SILENCE.to_string(), str::to_uppercase);
    let settle = word_since(state).map_or(1.0, |at| through(at, POP, ui.now));
    let grow = 0.9 + 0.1 * (1.0 - (1.0 - settle).powi(3)) + 0.07 * push;
    let (cx, cy) = bounds.center();
    let (w, h) = (bounds.w * 0.88 * grow, bounds.h * 0.6 * grow);
    let area = Rect::new(cx - w / 2.0, cy - h / 2.0, w, h);
    ui.p.text_filling(
        &shown,
        TextStyle::new(200.0).weight(400.0).face("Impact"),
        area,
        STRETCH,
        letters,
        now.rim,
    );
    super::depth::subject_over(ui, bounds, bounds);
}

/// The panel where its colours are chosen, over the wallpaper itself: where
/// they come from, the gradient with its two ends, and the wheel for the one
/// chosen.
pub fn panel(ui: &mut Ui, bounds: Rect, panel: &Panel) {
    use super::inspector::{INNER, PAD, WHEEL, WIDTH, chip, knob, picker};
    let p = *ui.pal;
    let height = PAD * 2.0 + 28.0 + 38.0 + 46.0 + 42.0 + WHEEL + 32.0 + 32.0;
    let safe = super::widgets::safe_area(ui.config, ui.t, bounds);
    let (x, y) = panel
        .at
        .unwrap_or((safe.x + 24.0, safe.y + (safe.h - height) / 2.0));
    let r = Rect::new(
        x.clamp(safe.x, (safe.right() - WIDTH).max(safe.x)),
        y.clamp(safe.y, (safe.bottom() - height).max(safe.y)),
        WIDTH,
        height,
    );
    let round = 20.0 * ui.config.appearance.rounding.scale;
    ui.p.glow(r, round, Color::rgba(0.0, 0.0, 0.0, 0.45), 18.0);
    ui.p.rect(r, round, p.solid(p.surface_container));
    ui.p.outline(r, round, 1.0, p.on_surface.with_alpha(0.12));
    let act = |choose| Action::Desk(Desk::Wall(choose));
    ui.click(r, act(Choose::Hold));

    let x = r.x + PAD;
    let mut y = r.y + PAD;
    ui.p.text(
        word("wall_colours"),
        Rect::new(x, y, INNER, 18.0),
        TextStyle::new(13.5).weight(700.0),
        p.on_surface,
    );
    y += 28.0;
    let chosen = ui.config.desktop.music_look(panel.screen);
    let mine = own(chosen);
    let theme = !mine && chosen.color == "theme";
    let each = (INNER - 12.0) / 3.0;
    for (n, (name, on, choose)) in [
        ("wall_song", !mine && !theme, Choose::Song),
        ("wall_theme", theme, Choose::Theme),
        ("wall_own", mine, Choose::Own),
    ]
    .into_iter()
    .enumerate()
    {
        let at = Rect::new(x + n as f32 * (each + 6.0), y, each, 28.0);
        chip(ui, at, word(name), on, act(choose));
    }
    y += 38.0;

    let (left, right) = pair(chosen, ui.state, ui.pal);
    let strip = Rect::new(x, y, INNER, 34.0);
    ui.p.rect_hgradient(strip, 12.0, left, right);
    ui.p.outline(strip, 12.0, 1.0, p.on_surface.with_alpha(0.2));
    let middle = strip.center().1;
    for (end, c, cx) in [
        (false, left, strip.x + 17.0),
        (true, right, strip.right() - 17.0),
    ] {
        if panel.right == end {
            ui.p.circle(cx, middle, 12.0, Color::rgba(1.0, 1.0, 1.0, 0.55));
        }
        knob(ui, cx, middle, c);
        let half = Rect::new(
            if end { strip.center().0 } else { strip.x },
            strip.y,
            strip.w / 2.0,
            strip.h,
        );
        ui.click(half, act(Choose::Side(end)));
    }
    y += 46.0;
    let half = (INNER - 6.0) / 2.0;
    for (n, (name, end)) in [("wall_left", false), ("wall_right", true)]
        .into_iter()
        .enumerate()
    {
        let at = Rect::new(x + n as f32 * (half + 6.0), y, half, 28.0);
        chip(
            ui,
            at,
            word(name),
            panel.right == end,
            act(Choose::Side(end)),
        );
    }
    y += 42.0;
    let (index, c) = if panel.right {
        (WALL + 1, right)
    } else {
        (WALL, left)
    };
    picker(ui, x, y, index, c);
    y += WHEEL + 12.0;
    ui.p.text(
        word("wall_letters"),
        Rect::new(x, y, INNER, 16.0),
        TextStyle::new(11.5),
        p.on_surface_variant,
    );
    y += 24.0;
    let done = Rect::new(x, y, INNER, 28.0);
    chip(ui, done, text().desk_done, true, act(Choose::Done));
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    fn singing(lrc: &str, current: usize, words: usize) -> SystemState {
        let now = Instant::now();
        let mut track = crate::media::Track::default();
        track.playing = true;
        SystemState {
            media: Some(track),
            lyrics: Some(crate::state::LyricsView {
                lines: Arc::new(norbanner_core::lyrics::parse(lrc)),
                current: Some(current),
                previous: None,
                changed: now,
                words,
                previous_words: 0,
                word_changed: now,
                offset_ms: 0,
                offset_changed: None,
            }),
            ..Default::default()
        }
    }

    #[test]
    fn shows_only_the_word_being_sung() {
        let lrc = "[00:01.00]Oye, (mi) amor!\n[00:04.00]\n[00:06.00]Ven aquí";
        let word = |line, words| sung(&singing(lrc, line, words)).map(str::to_string);
        assert_eq!(word(0, 1).as_deref(), Some("Oye"));
        assert_eq!(word(0, 2).as_deref(), Some("mi"));
        assert_eq!(word(0, 3).as_deref(), Some("amor!"));
        assert_eq!(word(0, 0), None);
        assert_eq!(word(1, 0), None);
        assert_eq!(word(2, 0), None);
        assert_eq!(word(2, 2).as_deref(), Some("aquí"));
        let mut paused = singing(lrc, 0, 1);
        paused.media = None;
        assert_eq!(sung(&paused), None);
    }

    #[test]
    fn a_line_yet_to_start_keeps_the_last_word() {
        let state = singing("[00:01.00]uno dos\n[00:04.00]tres", 1, 0);
        assert_eq!(sung(&state), Some("dos"));
    }

    #[test]
    fn hits_swap_the_looks_but_never_flash() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let mut beats = Beats::default();
        let mut sound = Frame::default();
        beats.hear(&sound, at(0));
        assert!(!beats.second);
        (sound.hits, sound.hit) = (1, 1.0);
        beats.hear(&sound, at(20));
        assert!(beats.second && beats.pushed(at(20)) > 0.9);
        // The same hit, looked at again.
        beats.hear(&sound, at(400));
        assert!(beats.second);
        // A hit every sixty milliseconds: never more than three times there
        // and back in a second.
        let mut turns = 0;
        for n in 0..50 {
            let before = beats.second;
            beats.hit(1.0, at(1000 + n * 60));
            turns += u32::from(beats.second != before);
        }
        assert!((12..=18).contains(&turns), "{turns}");
        // A light one waits longer, but pushes at once.
        let before = beats.second;
        beats.hit(1.0, at(5000));
        beats.hit(0.4, at(5200));
        assert!(beats.second != before && beats.pushed(at(5200)) > 0.3);
        beats.hit(0.4, at(5320));
        assert!(beats.second == before);
        // Listened to anew, the count starts again.
        sound.hits = 0;
        beats.hear(&sound, at(6000));
        assert!(beats.second == before);
    }

    #[test]
    fn letters_read_on_any_two_colours() {
        let pal = Palette::default();
        let state = SystemState::default();
        for (left, right) in [
            ("#000000", "#d01010"),
            ("#101014", "#2a0a30"),
            ("#ff8800", "#8800ff"),
            ("#ffffff", "#ffe0f0"),
            ("#0030a0", "#00c0ff"),
        ] {
            let desktop = norbanner_config::Desktop {
                music_color: "own".into(),
                music_left: left.into(),
                music_right: right.into(),
                ..Default::default()
            };
            let [first, second] = looks(desktop.music_look(0), &state, &pal);
            // Seen as chosen.
            assert_eq!(format!("#{}", first.left.hex()), left);
            assert_eq!(format!("#{}", first.right.hex()), right);
            for look in [first, second] {
                let reads = reads(look.ink, look.left, look.right);
                assert!(
                    reads >= 3.0 || look.rim.is_some(),
                    "{left} {right}: {reads}"
                );
            }
        }
    }

    /// A white cover, a black one and a black theme all show their letters.
    #[test]
    fn covers_without_colour_are_black_and_white() {
        let black = Color::rgba(0.0, 0.0, 0.0, 1.0);
        let pal = Palette {
            primary: black,
            ..Default::default()
        };
        let desktop = |from: &str| norbanner_config::Desktop {
            music_color: from.into(),
            ..Default::default()
        };
        let playing = |shade: u8| {
            let cover = norbanner_shell::icons::IconImage {
                width: 40,
                height: 40,
                bgra: [shade, shade, shade, 255].repeat(1600),
            };
            let wash = crate::backdrop::ambient(&cover);
            SystemState {
                cover_color: crate::backdrop::cover_color(&wash),
                ambient: Some((1, Arc::new(wash))),
                ..Default::default()
            }
        };
        let (white, dark) = (playing(250), playing(8));
        for (from, state) in [
            ("song", &white),
            ("song", &dark),
            ("theme", &white),
            ("song", &SystemState::default()),
        ] {
            for look in looks(desktop(from).music_look(0), state, &pal) {
                let reads = reads(look.ink, look.left, look.right);
                assert!(reads > 4.0, "{from}: {reads}");
            }
        }
        // The white one rests on white, the black one on black.
        assert!(light(looks(desktop("song").music_look(0), &white, &pal)[0].left) > 0.5);
        assert!(light(looks(desktop("song").music_look(0), &dark, &pal)[0].left) < 0.05);
    }

    #[test]
    fn colours_keep_their_hue() {
        let dull = lively(Color::from_u32(0x7a_4a_48));
        assert!(dull.r > 0.9 && dull.g < 0.2 && dull.b < 0.2);
        let grey = lively(Color::from_u32(0x80_80_80));
        assert!((grey.r - grey.b).abs() < 0.01);
    }
}
