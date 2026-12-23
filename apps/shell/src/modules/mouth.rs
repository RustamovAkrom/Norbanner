//! A mouth that sings along: fangs, a tongue inside, no lips and an eye above, in ink and
//! colour over black. The whole of it says the words of what plays: it
//! shuts between syllables, with only its fangs out, drops its jaw with the voice, rounds for dark
//! vowels (o, u) and stretches for clear ones (e, i).
//!
//! Everything is drawn from curves in the mouth's own measure: −1 to 1 from
//! corner to corner, 0 at the corners' height, downwards positive.

use std::f32::consts::PI;

use norbanner_core::geom::Rect;
use norbanner_theme::Color;

use crate::ui::Ui;

/// How the mouth is at a moment.
pub struct Pose {
    /// 0 the teeth together – 1 wide open.
    pub open: f32,
    /// 0 round – 1 stretched.
    pub wide: f32,
    pub tongue: Color,
    /// Only its line, in this colour, with nothing behind it.
    pub line: Option<Color>,
    /// That line as a neon tube, brighter with the voice.
    pub neon: bool,
    /// With an eye above it.
    pub eye: Option<Eye>,
}

/// The eye above the mouth at a moment.
#[derive(Clone, Copy)]
pub struct Eye {
    /// 0 its lids together – 1 wide open.
    pub open: f32,
    /// Where it looks: −1 left – 1 right, and −1 up – 1 down.
    pub to: (f32, f32),
    /// How large its pupil is, 0–1.
    pub pupil: f32,
}

impl Eye {
    /// It blinks now and then; its pupil beats with the sound. It looks `to`
    /// where it is told, and its lids go with it.
    pub fn new(level: f32, beat: f32, clock: f32, to: (f32, f32)) -> Self {
        let awake = (level * 6.0).clamp(0.0, 1.0);
        let lids = 0.8 + 0.14 * awake + 0.04 * beat - 0.16 * to.1.max(0.0) - 0.06 * to.1.min(0.0);
        Self {
            open: lids * (1.0 - blink(clock)),
            // While it is awake it is never quite still.
            to: (to.0 + awake * 0.03 * (clock * 1.7).sin(), to.1),
            pupil: 0.15 + 0.1 * (clock * 0.8).sin() + 0.6 * awake * beat,
        }
    }
}

/// Seconds in which there is one blink, or two in a row.
const BLINK_EVERY: f32 = 4.0;
/// How long one takes.
const BLINK: f32 = 0.34;

/// Where the blinks start in the turn of `clock`: never at the same time.
fn blinks(turn: f32) -> [f32; 2] {
    let chance = |n: f32| ((turn * 12.9898 + n * 78.233).sin() * 43_758.547).rem_euclid(1.0);
    let first = turn * BLINK_EVERY + 0.3 + chance(1.0) * 2.4;
    // Sometimes it blinks again at once.
    let second = if chance(2.0) > 0.72 {
        first + 0.44
    } else {
        first
    };
    [first, second]
}

/// How shut the lids are at `clock`: quick to fall, slower to rise.
fn blink(clock: f32) -> f32 {
    let ease = |t: f32| t * t * (3.0 - 2.0 * t);
    blinks((clock / BLINK_EVERY).floor())
        .into_iter()
        .map(|start| match clock - start {
            t if (0.0..0.09).contains(&t) => ease(t / 0.09),
            t if (0.09..0.13).contains(&t) => 1.0,
            t if (0.13..BLINK).contains(&t) => 1.0 - ease((t - 0.13) / (BLINK - 0.13)),
            _ => 0.0,
        })
        .fold(0.0, f32::max)
}

/// Seconds until the next blink; 0 during one.
pub fn until_blink(clock: f32) -> f32 {
    let turn = (clock / BLINK_EVERY).floor();
    blinks(turn)
        .into_iter()
        .chain(blinks(turn + 1.0))
        // A frame more, to leave the eye open.
        .filter(|start| clock < start + BLINK + 0.08)
        .map(|start| (start - clock).max(0.0))
        .fold(f32::MAX, f32::min)
}

type Point = (f32, f32);

/// Folds in each cheek.
const FOLDS: usize = 15;

const INK: Color = Color::rgba(0.045, 0.03, 0.045, 1.0);
/// The right half of the upper edge, from the middle to the corner.
const UPPER: [Point; 6] = [
    (0.0, -0.325),
    (0.24, -0.32),
    (0.42, -0.28),
    (0.62, -0.17),
    (0.82, -0.04),
    (1.0, 0.0),
];
const LOWER: [Point; 7] = [
    (0.0, 0.58),
    (0.22, 0.555),
    (0.42, 0.48),
    (0.6, 0.38),
    (0.74, 0.25),
    (0.9, 0.09),
    (1.0, 0.01),
];
/// Upper teeth, right side: where each starts and ends on the edge, and its
/// free end, from the inside out.
const TEETH: [(f32, f32, &[Point]); 5] = [
    (
        0.004,
        0.2,
        &[
            (0.008, -0.12),
            (0.03, -0.1),
            (0.1, -0.092),
            (0.17, -0.1),
            (0.196, -0.12),
        ],
    ),
    (
        0.208,
        0.37,
        &[
            (0.212, -0.13),
            (0.23, -0.108),
            (0.29, -0.1),
            (0.35, -0.108),
            (0.368, -0.13),
        ],
    ),
    (
        0.38,
        0.53,
        &[
            (0.378, -0.1),
            (0.392, 0.0),
            (0.415, 0.1),
            (0.47, 0.02),
            (0.52, -0.07),
        ],
    ),
    (0.54, 0.64, &[(0.535, -0.09), (0.56, -0.01), (0.61, -0.05)]),
    (0.65, 0.74, &[(0.63, -0.05), (0.66, 0.02), (0.72, -0.02)]),
];
/// Where the upper fangs start.
const FANG: f32 = 0.38;
/// Lower teeth, right side, the same way: they stand on the lower edge.
const FEET: [(f32, f32, &[Point]); 6] = [
    (
        0.004,
        0.13,
        &[(0.008, 0.45), (0.03, 0.43), (0.1, 0.43), (0.127, 0.45)],
    ),
    (
        0.137,
        0.265,
        &[(0.14, 0.44), (0.16, 0.42), (0.235, 0.41), (0.262, 0.43)],
    ),
    (
        0.272,
        0.395,
        &[(0.275, 0.42), (0.295, 0.395), (0.365, 0.38), (0.392, 0.4)],
    ),
    (
        0.41,
        0.575,
        &[(0.41, 0.36), (0.45, 0.27), (0.48, 0.2), (0.53, 0.27)],
    ),
    (0.59, 0.67, &[(0.565, 0.27), (0.6, 0.21), (0.655, 0.25)]),
    (0.68, 0.755, &[(0.655, 0.2), (0.69, 0.14), (0.735, 0.18)]),
];

/// `y` of the edge at `x` (its right half; the left is the same).
fn edge(line: &[Point], x: f32) -> f32 {
    let x = x.abs().clamp(0.0, 1.0);
    let i = line
        .windows(2)
        .position(|w| x <= w[1].0)
        .unwrap_or(line.len() - 2);
    let (a, b) = (line[i], line[i + 1]);
    let t = ((x - a.0) / (b.0 - a.0)).clamp(0.0, 1.0);
    // Through the points with the slope of their neighbours.
    let slope = |i: usize| {
        let (p, n) = (line[i.saturating_sub(1)], line[(i + 1).min(line.len() - 1)]);
        if i == 0 {
            0.0
        } else {
            (n.1 - p.1) / (n.0 - p.0)
        }
    };
    let (m0, m1) = (slope(i) * (b.0 - a.0), slope(i + 1) * (b.0 - a.0));
    let (t2, t3) = (t * t, t * t * t);
    a.1 * (2.0 * t3 - 3.0 * t2 + 1.0)
        + m0 * (t3 - 2.0 * t2 + t)
        + b.1 * (3.0 * t2 - 2.0 * t3)
        + m1 * (t3 - t2)
}

/// A soft line through `points`, `steps` between each two.
fn soft(points: &[Point], steps: usize) -> Vec<Point> {
    let at = |i: isize| points[i.clamp(0, points.len() as isize - 1) as usize];
    let mut out = Vec::with_capacity(points.len() * steps);
    for i in 0..points.len() as isize - 1 {
        let (a, b, c, d) = (at(i - 1), at(i), at(i + 1), at(i + 2));
        for n in 0..steps {
            let t = n as f32 / steps as f32;
            let mix = |a: f32, b: f32, c: f32, d: f32| {
                0.5 * (2.0 * b
                    + (c - a) * t
                    + (2.0 * a - 5.0 * b + 4.0 * c - d) * t * t
                    + (3.0 * b - a - 3.0 * c + d) * t * t * t)
            };
            out.push((mix(a.0, b.0, c.0, d.0), mix(a.1, b.1, c.1, d.1)));
        }
    }
    out.extend(points.last());
    out
}

/// The mouth's measure in a pose, on the screen.
struct Jaw {
    cx: f32,
    cy: f32,
    unit: f32,
    /// How stretched it is, how far the upper edge rises and the jaw drops.
    wide: f32,
    up: f32,
    down: f32,
    /// How high the tongue lies on the jaw.
    tongue: f32,
    /// 1 with both edges together – 0 once it is open.
    shut: f32,
    /// How marked the furrows beside it are.
    smile: f32,
}

impl Jaw {
    fn new(r: Rect, pose: &Pose) -> Self {
        let open = pose.open.clamp(0.0, 1.0);
        let round = 1.0 - pose.wide.clamp(0.0, 1.0);
        // The widest and the most open it gets fit in the widget.
        // An eye needs its own room above.
        let above = if pose.eye.is_some() { 1.02 } else { 0.38 };
        let unit = (r.w / 2.28).min(r.h / (above + 0.79));
        // A shape shows the more, the more it is open.
        let shape = (open * 2.5).min(1.0);
        let apart = ((open - 0.03) / 0.25).clamp(0.0, 1.0);
        Self {
            shut: 1.0 - apart * apart * (3.0 - 2.0 * apart),
            cx: r.center().0,
            cy: r.y + (r.h - unit * (above + 0.74)) / 2.0 + unit * above,
            smile: shape * (0.35 + 0.65 * pose.wide.clamp(0.0, 1.0)),
            unit,
            wide: 0.93 + shape * (0.07 - 0.36 * round),
            up: 0.6 + 0.42 * open + 0.1 * shape * round,
            // A stretched mouth opens less than a round one.
            down: 0.2 + open * (0.86 + 0.16 * round),
            tongue: open * (0.26 - 0.1 * round),
        }
    }

    fn upper(&self, x: f32) -> f32 {
        self.closed(x, edge(&UPPER, x) * self.up)
    }

    fn lower(&self, x: f32) -> f32 {
        self.closed(x, edge(&LOWER, x) * self.down)
    }

    /// `y` of an edge at `x`, on its way to where both meet: a line nearly
    /// flat, a little higher in the middle, so it does not smile.
    fn closed(&self, x: f32, y: f32) -> f32 {
        let seam = 0.05 - 0.05 * (1.0 - x * x);
        y + (seam - y) * self.shut
    }

    fn on(&self, (x, y): Point) -> Point {
        (self.cx + x * self.wide * self.unit, self.cy + y * self.unit)
    }

    /// A tooth's outline: along its edge, then around its free end, which
    /// never leaves the mouth.
    fn tooth(&self, from: f32, to: f32, end: &[Point], above: bool, side: f32) -> Vec<Point> {
        let line = if above { &UPPER[..] } else { &LOWER[..] };
        let root = |x: f32| if above { self.upper(x) } else { self.lower(x) };
        // Shut, the upper fangs come out over the lower edge.
        let out_by = if above && from == FANG {
            self.shut
        } else {
            0.0
        };
        let mut out: Vec<Point> = (0..=4)
            .map(|n| {
                let x = to + (from - to) * n as f32 / 4.0;
                (x, root(x))
            })
            .collect();
        // Its length is its own, however open the mouth is.
        let mut free = vec![(from, root(from))];
        free.extend(end.iter().map(|&(x, y)| {
            let y = root(x) + (y - edge(line, x)) * (0.94 - 0.3 * out_by);
            let y = y.clamp(
                self.upper(x) + 0.012,
                (self.lower(x) - 0.012).max(self.upper(x) + 0.013) + out_by * 0.4,
            );
            (x, y)
        }));
        free.push((to, root(to)));
        out.extend(soft(&free, 5));
        out.into_iter()
            .map(|(x, y)| self.on((x * side, y)))
            .collect()
    }

    /// Whether the tooth that starts at `from` is behind the edges.
    fn hides(&self, from: f32) -> bool {
        self.shut > 0.97 && from != FANG
    }

    /// A fold of a cheek, `n` from the inside to the corner.
    fn fold(&self, n: usize, side: f32) -> Vec<Point> {
        let x = 0.63 + 0.024 * n as f32;
        let (top, bottom) = (self.upper(x), self.lower(x));
        // Not all as long, as by hand.
        let short = 0.05 + 0.13 * ((n * 7 % 5) as f32 / 5.0);
        let high = bottom - top;
        let fold = [
            (x, top + high * short * 0.4),
            (x - 0.012 * (high * 2.5).min(1.0), top + high * 0.5),
            (x, bottom - high * short),
        ]
        .map(|(x, y)| self.on((x * side, y)));
        soft(&fold, 4)
    }
}

impl Jaw {
    /// The furrows its expression leaves in the face: around each corner, and
    /// one under it. How strong each is goes with it.
    fn furrows(&self) -> Vec<(Vec<Point>, f32)> {
        let mut out = Vec::with_capacity(8);
        if self.smile < 0.05 {
            return out;
        }
        for side in [-1.0, 1.0] {
            for n in 0..3 {
                let n = n as f32;
                // Pushed out, and longer, the more it stretches.
                let x = 1.02 + (0.022 + 0.024 * self.smile) * (n + 0.4);
                let long = (0.09 + 0.1 * self.smile) * (1.0 - 0.24 * n);
                let bend = 0.055 - 0.008 * n;
                let line = [
                    (x - bend, -long * 1.1),
                    (x - bend * 0.2, -long * 0.45),
                    (x, 0.02),
                    (x - bend * 0.3, long * 0.6),
                    (x - bend * 1.3, long * 1.25),
                ]
                .map(|(x, y)| self.on((x * side, y)));
                out.push((soft(&line, 4), self.smile * (1.0 - 0.27 * n)));
            }
            let under = [0.56, 0.64, 0.72, 0.8].map(|x| self.on((x * side, self.lower(x) + 0.06)));
            out.push((soft(&under, 4), self.smile * 0.8));
        }
        out
    }

    /// The eye, above. It does not stretch with the mouth.
    fn eye(&self, eye: &Eye) -> EyeLines {
        const HALF: f32 = 0.5;
        const LEVEL: f32 = -0.6;
        let open = eye.open.clamp(0.0, 1.0);
        // An almond: round over the eyeball, fine at the corners, highest a
        // little to one side.
        let arch = |x: f32, side: f32, sharp: f32| {
            let t = (x / HALF).clamp(-1.0, 1.0);
            let t = t + side * (1.0 - t * t);
            (1.0 - t * t).max(0.0).powf(sharp)
        };
        // The corners are not level either.
        let tilt = |x: f32| LEVEL - 0.014 * x / HALF;
        // The lower lid rises a little as the upper one falls.
        let low = |x: f32| tilt(x) + 0.125 * arch(x, 0.07, 0.85) * (0.55 + 0.45 * open);
        let high = |x: f32| {
            let top = tilt(x) - 0.29 * arch(x, -0.06, 0.72);
            low(x) + (top - low(x)) * open
        };
        let on = |(x, y): Point| (self.cx + x * self.unit, self.cy + y * self.unit);
        let along = |from: f32, to: f32, y: &dyn Fn(f32) -> f32| -> Vec<Point> {
            (0..=32)
                .map(|n| {
                    // Closer together at the corners, where it bends.
                    let t = 0.5 - 0.5 * (n as f32 / 32.0 * PI).cos();
                    let x = from + (to - from) * t;
                    on((x, y(x)))
                })
                .collect()
        };
        let between = |(x, y): Point| (x, y.clamp(high(x), low(x)));
        // What a round thing leaves between the lids.
        let round = |x: f32, y: f32, radius: f32| -> Vec<Point> {
            (0..=40)
                .map(|n| {
                    let (sin, cos) = (n as f32 / 20.0 * PI).sin_cos();
                    on(between((x + cos * radius, y + sin * radius)))
                })
                .collect()
        };
        let inside = |(x, y): Point| x.abs() < HALF && y > high(x) + 0.004 && y < low(x) - 0.004;
        let (x, y) = (eye.to.0 * 0.21, LEVEL - 0.075 + eye.to.1 * 0.07);
        const IRIS: f32 = 0.18;
        let pupil = 0.078 + 0.03 * eye.pupil;
        // The threads of the iris, from the pupil out, none like the next.
        let mut threads = (Vec::new(), Vec::new());
        for n in 0..44 {
            let uneven = |k: f32| ((n as f32 * 7.13 + k) * 3.7).sin() * 0.5 + 0.5;
            let turn = (n as f32 + 0.5 * uneven(1.0)) / 44.0 * 2.0 * PI;
            let at = |far: f32, turn: f32| {
                let (sin, cos) = turn.sin_cos();
                (x + cos * far, y + sin * far)
            };
            let from = at(pupil + 0.006 + 0.012 * uneven(2.0), turn);
            let to = at(IRIS * (0.72 + 0.22 * uneven(3.0)), turn + 0.05);
            if inside(from) && inside(to) {
                let into = if n % 2 == 0 {
                    &mut threads.0
                } else {
                    &mut threads.1
                };
                into.push(vec![on(from), on(to)]);
            }
        }
        // Fine veins, from the corners in.
        let mut veins = Vec::new();
        for side in [-1.0, 1.0] {
            for (up, long, wave) in [
                (-0.05, 0.17, 0.012),
                (0.0, 0.22, -0.014),
                (0.045, 0.14, 0.01),
            ] {
                let start = HALF * 0.93;
                let vein: Vec<Point> = [0.0, 0.35, 0.7, 1.0]
                    .iter()
                    .enumerate()
                    .map(|(n, t)| {
                        let bend = if n % 2 == 1 { wave } else { -wave };
                        (
                            side * (start - long * t),
                            tilt(side * start) + up * (0.25 + t) + 0.02 * t + bend,
                        )
                    })
                    .collect();
                if vein.iter().all(|&p| inside(p)) {
                    veins.push(soft(&vein.into_iter().map(on).collect::<Vec<_>>(), 4));
                }
            }
        }
        // The shade its lid leaves on the eyeball.
        let shade = |deep: f32| -> Vec<Point> {
            let mut out = along(-HALF, HALF, &high);
            let mut back = along(-HALF, HALF, &|x| {
                (high(x) + deep * arch(x, 0.0, 0.5)).min(low(x))
            });
            back.reverse();
            out.extend(back);
            out
        };
        let glint = (x + 0.055, y - 0.06);
        let small = (x - 0.06, y + 0.065);
        let shine = |(x, y): Point, radius: f32| {
            (inside((x, y - radius)) && inside((x, y + radius))).then(|| round(x, y, radius))
        };
        let corner = |side: f32| {
            let y = tilt(side * HALF);
            let line = [
                (side * HALF, y),
                (side * (HALF + 0.035), y + 0.02),
                (side * (HALF + 0.07), y + 0.06),
            ];
            soft(&line.map(on), 4)
        };
        EyeLines {
            high: along(-HALF, HALF, &high),
            low: along(-HALF, HALF, &low),
            shades: [shade(0.1), shade(0.055)],
            iris: round(x, y, IRIS),
            ring: round(x, y, IRIS * 0.84),
            heart: round(x, y, pupil + 0.03),
            pupil: round(x, y, pupil),
            threads,
            veins,
            // Gone when a lid would cut them.
            glint: shine(glint, 0.032),
            small: shine(small, 0.015),
            // The folds over the lid, those under the eye and the corners.
            folds: vec![
                along(-HALF * 0.86, HALF * 0.8, &|x| high(x) - 0.05 - 0.012 * open),
                along(-HALF * 0.5, HALF * 0.35, &|x| high(x) - 0.095 - 0.01 * open),
                along(-HALF * 0.62, HALF * 0.5, &|x| low(x) + 0.045),
                along(-HALF * 0.3, HALF * 0.42, &|x| low(x) + 0.08),
                corner(-1.0),
                corner(1.0),
            ],
        }
    }
}

struct EyeLines {
    high: Vec<Point>,
    low: Vec<Point>,
    shades: [Vec<Point>; 2],
    /// From its edge in: the dark rim, the colour, and the light around the
    /// pupil.
    iris: Vec<Point>,
    ring: Vec<Point>,
    heart: Vec<Point>,
    pupil: Vec<Point>,
    /// The pale ones and the dark ones.
    threads: (Vec<Vec<Point>>, Vec<Vec<Point>>),
    veins: Vec<Vec<Point>>,
    glint: Option<Vec<Point>>,
    small: Option<Vec<Point>>,
    folds: Vec<Vec<Point>>,
}

/// Ink over the wallpaper itself, with a pale edge so a dark one shows it.
fn ink_over(ui: &mut Ui, lines: &[Vec<Point>], width: f32, strong: f32) {
    let pale = rgb(0.92, 0.9, 0.92).with_alpha(0.4 * strong);
    let ink = INK.with_alpha(strong);
    ui.p.polylines(lines, &[(width * 2.2, pale), (width, ink)]);
}

/// The eye in ink and colour.
fn eye(ui: &mut Ui, jaw: &Jaw, look: &Eye, colour: Color, line: f32) {
    let all = jaw.eye(look);
    let thin = (line * 0.55).max(0.8);
    let (black, white) = (rgb(0.012, 0.01, 0.014), rgb(1.0, 1.0, 1.0));
    ink_over(ui, &all.folds[..1], thin, 0.9);
    ink_over(ui, &all.folds[1..], thin * 0.8, 0.6);
    ink_over(ui, &[all.high.clone(), all.low.clone()], line, 1.0);
    let mut ball = all.high.clone();
    ball.extend(all.low.iter().rev());
    ui.p.shape(&ball, rgb(0.86, 0.82, 0.8), rgb(0.98, 0.95, 0.92), None);
    let hair = (line * 0.3).max(0.5);
    ui.p.polylines(&all.veins, &[(hair, rgb(0.75, 0.2, 0.2).with_alpha(0.4))]);
    // The iris: dark at its rim, bright below, where the light gets through.
    let (deep, bright) = (colour.mix(black, 0.72), colour.mix(white, 0.22));
    ui.p.shape(&all.iris, colour.mix(black, 0.8), deep, None);
    ui.p.shape(&all.ring, colour.mix(black, 0.45), bright, None);
    ui.p.polylines(
        &all.threads.1,
        &[(hair * 1.5, colour.mix(black, 0.7).with_alpha(0.55))],
    );
    ui.p.polylines(
        &all.threads.0,
        &[(hair * 1.2, colour.mix(white, 0.55).with_alpha(0.6))],
    );
    let warm = colour.mix(rgb(1.0, 0.8, 0.45), 0.45).with_alpha(0.35);
    ui.p.shape(&all.heart, warm, warm, None);
    ui.p.shape(&all.pupil, black, black, None);
    for shade in &all.shades {
        let dark = rgb(0.1, 0.03, 0.06).with_alpha(0.22);
        ui.p.shape(shade, dark, dark, None);
    }
    if let Some(glint) = &all.glint {
        ui.p.shape(glint, white, white, None);
    }
    if let Some(small) = &all.small {
        let soft = white.with_alpha(0.5);
        ui.p.shape(small, soft, soft, None);
    }
    ui.p.polylines(&[all.low], &[(line * 0.7, INK)]);
    ui.p.polylines(&[all.high], &[(line * 1.6, INK)]);
}

fn rgb(r: f32, g: f32, b: f32) -> Color {
    Color::rgba(r, g, b, 1.0)
}

/// The mouth in `r`.
pub fn draw(ui: &mut Ui, r: Rect, pose: &Pose) {
    let mut jaw = Jaw::new(r, pose);
    let line = (jaw.unit * 0.017).clamp(1.2, 6.0);
    if pose.neon {
        // Its light fits in the widget too.
        jaw = Jaw::new(r.inset(reach(line)), pose);
    }
    let thin = (line * 0.55).max(0.8);
    let ink = Some((line, INK));
    if let Some(colour) = pose.line {
        return trace(ui, r, &jaw, pose, colour, line);
    }

    for (furrow, strong) in jaw.furrows() {
        ink_over(ui, &[furrow], thin, strong);
    }
    if let Some(look) = &pose.eye {
        eye(ui, &jaw, look, pose.tongue, line);
    }
    let edge = |y: &dyn Fn(f32) -> f32| -> Vec<Point> {
        (0..=40)
            .map(|n| n as f32 / 20.0 - 1.0)
            .map(|x| jaw.on((x, y(x))))
            .collect()
    };
    ink_over(
        ui,
        &[edge(&|x| jaw.upper(x)), edge(&|x| jaw.lower(x))],
        line,
        1.0,
    );

    // The inside, black.
    let across = |n: usize| n as f32 / 20.0 - 1.0;
    let mut inside: Vec<Point> = (0..=40)
        .map(|n| jaw.on((across(n), jaw.upper(across(n)))))
        .collect();
    inside.extend(
        (0..=40)
            .rev()
            .map(|n| jaw.on((across(n), jaw.lower(across(n))))),
    );
    let black = rgb(0.012, 0.01, 0.014);
    ui.p.shape(&inside, black, black, None);

    tongue(ui, &jaw, pose.tongue, line);

    // The cheeks, stretched from edge to edge, with their folds in ink.
    for side in [-1.0, 1.0] {
        let bend = |t: f32| 0.56 + 0.05 * (1.0 - (2.0 * t - 1.0).powi(2));
        let mut cheek: Vec<Point> = (0..=8)
            .map(|n| {
                let x = 0.58 + 0.42 * n as f32 / 8.0;
                (x, jaw.upper(x))
            })
            .collect();
        cheek.extend((0..=8).rev().map(|n| {
            let x = 0.58 + 0.42 * n as f32 / 8.0;
            (x, jaw.lower(x))
        }));
        cheek.extend((1..8).map(|n| {
            let t = 1.0 - n as f32 / 8.0;
            let x = bend(t);
            (x, jaw.upper(x) + (jaw.lower(x) - jaw.upper(x)) * t)
        }));
        let cheek: Vec<Point> = cheek.iter().map(|&(x, y)| jaw.on((x * side, y))).collect();
        ui.p.shape(&cheek, rgb(0.13, 0.12, 0.14), black, None);
        for n in 0..FOLDS {
            let fold = jaw.fold(n, side);
            // Lost in the dark towards the corner.
            let pale = (0.5 - 0.4 * n as f32 / 14.0) * (1.0 - jaw.shut);
            let pale = rgb(0.86, 0.84, 0.86).with_alpha(pale);
            ui.p.polyline(&fold, thin, pale);
        }
    }

    let (ivory, shade) = (rgb(1.0, 0.985, 0.94), rgb(0.79, 0.72, 0.66));
    let (back, back_shade) = (rgb(0.87, 0.81, 0.74), rgb(0.6, 0.5, 0.47));
    for side in [-1.0, 1.0] {
        for (n, (from, to, end)) in FEET.into_iter().enumerate().rev() {
            if jaw.hides(from) {
                continue;
            }
            let tooth = jaw.tooth(from, to, end, false, side);
            let (top, bottom) = if n < 4 {
                (ivory, shade)
            } else {
                (back, back_shade)
            };
            ui.p.shape(&tooth, top, bottom, ink);
        }
    }
    let rim: Vec<Point> = (0..=40)
        .map(|n| jaw.on((across(n), jaw.lower(across(n)))))
        .collect();
    ui.p.polyline(&rim, line, INK);

    // The upper teeth last: shut, they close over the lower ones.
    for side in [-1.0, 1.0] {
        for (n, (from, to, end)) in TEETH.into_iter().enumerate().rev() {
            if jaw.hides(from) {
                continue;
            }
            let tooth = jaw.tooth(from, to, end, true, side);
            let (top, bottom) = if n < 3 {
                (shade, ivory)
            } else {
                (back_shade, back)
            };
            ui.p.shape(&tooth, top, bottom, ink);
        }
    }
    let rim: Vec<Point> = (0..=40)
        .map(|n| jaw.on((across(n), jaw.upper(across(n)))))
        .collect();
    ui.p.polyline(&rim, line, INK);
}

/// A shape that hides the lines behind it, and the box around it.
struct Front {
    outline: Vec<Point>,
    from: Point,
    to: Point,
}

impl Front {
    fn new(outline: Vec<Point>) -> Self {
        let far = (f32::MAX, f32::MIN);
        let (x, y) = outline.iter().fold((far, far), |(x, y), p| {
            ((x.0.min(p.0), x.1.max(p.0)), (y.0.min(p.1), y.1.max(p.1)))
        });
        Self {
            outline,
            from: (x.0, y.0),
            to: (x.1, y.1),
        }
    }

    fn hides(&self, (x, y): Point) -> bool {
        if x < self.from.0 || x > self.to.0 || y < self.from.1 || y > self.to.1 {
            return false;
        }
        let mut inside = false;
        let mut before = self.outline[self.outline.len() - 1];
        for &now in &self.outline {
            if (now.1 > y) != (before.1 > y)
                && x < (before.0 - now.0) * (y - now.1) / (before.1 - now.1) + now.0
            {
                inside = !inside;
            }
            before = now;
        }
        inside
    }
}

/// The parts of `line` that nothing in `fronts` hides.
fn seen(line: &[Point], fronts: &[Front]) -> Vec<Vec<Point>> {
    let hidden = |p: Point| fronts.iter().any(|f| f.hides(p));
    let mut parts = Vec::new();
    let mut part: Vec<Point> = Vec::new();
    let mut before: Option<(Point, bool)> = None;
    for &now in line {
        let covered = hidden(now);
        if let Some((last, was)) = before
            && was != covered
        {
            // Where it goes behind, or comes out: closer each time.
            let (mut out, mut under) = if covered { (last, now) } else { (now, last) };
            for _ in 0..6 {
                let middle = ((out.0 + under.0) / 2.0, (out.1 + under.1) / 2.0);
                if hidden(middle) {
                    under = middle;
                } else {
                    out = middle;
                }
            }
            part.push(out);
            if covered {
                parts.push(std::mem::take(&mut part));
            }
        }
        if !covered {
            part.push(now);
        }
        before = Some((now, covered));
    }
    parts.push(part);
    parts.retain(|p| p.len() > 1);
    parts
}

/// Points of a tooth's outline along its edge, before its free end.
const ROOT: usize = 4;

/// The mouth as a drawing in one colour, with nothing filled: what is
/// behind a tooth is left out, so no line crosses another.
fn trace(ui: &mut Ui, r: Rect, jaw: &Jaw, pose: &Pose, colour: Color, width: f32) {
    let teeth = |all: &[(f32, f32, &[Point])], above: bool| -> Vec<Front> {
        [-1.0, 1.0]
            .into_iter()
            .flat_map(|side| {
                all.iter()
                    .filter(|tooth| !jaw.hides(tooth.0))
                    .map(move |&(from, to, end)| jaw.tooth(from, to, end, above, side))
            })
            .map(Front::new)
            .collect()
    };
    let mut fronts = teeth(&TEETH, true);
    let feet = teeth(&FEET, false);
    let thin = (width * 0.55).max(0.8);
    let mut lines: Vec<Vec<Point>> = Vec::new();
    for tooth in &fronts {
        lines.push(tooth.outline[ROOT..].to_vec());
    }
    for tooth in &feet {
        lines.extend(seen(&tooth.outline[ROOT..], &fronts));
    }
    let upper = fronts.len();
    fronts.extend(feet);
    let across = |n: usize| n as f32 / 20.0 - 1.0;
    let rim = |y: &dyn Fn(f32) -> f32| -> Vec<Point> {
        (0..=40)
            .map(|n| jaw.on((across(n), y(across(n)))))
            .collect()
    };
    lines.push(rim(&|x| jaw.upper(x)));
    if jaw.shut < 1.0 {
        // The fangs come out over it as it shuts.
        lines.extend(seen(&rim(&|x| jaw.lower(x)), &fronts[..upper]));
    }
    let (mut tongue, mut furrow) = (Vec::new(), Vec::new());
    if jaw.tongue >= 0.03 {
        // Its top; the rest is behind the teeth.
        tongue = seen(&tongue_shape(jaw, 1.0)[..=32], &fronts);
        furrow = seen(&soft(&tongue_furrow(jaw), 8), &fronts);
    }
    // The eye's lines, those behind the glint left out.
    let mut faint = Vec::new();
    if let Some(eye) = &pose.eye {
        let eye = jaw.eye(eye);
        lines.extend([eye.high, eye.low, eye.iris]);
        faint = eye.folds;
        faint.extend(eye.threads.1);
        let glint: Vec<Front> = eye.glint.into_iter().map(Front::new).collect();
        lines.extend(seen(&eye.pupil, &glint));
        lines.extend(glint.into_iter().map(|g| g.outline));
    }
    let folds = |n: usize| -> Vec<Vec<Point>> {
        if jaw.shut > 0.9 {
            return Vec::new();
        }
        [-1.0, 1.0]
            .into_iter()
            .flat_map(|side| seen(&jaw.fold(n, side), &fronts))
            .collect()
    };
    ui.p.polylines(&faint, &[(thin, colour.with_alpha(0.75))]);
    for (furrow, strong) in jaw.furrows() {
        ui.p.polylines(&[furrow], &[(thin, colour.with_alpha(0.8 * strong))]);
    }
    if !pose.neon {
        for n in 0..FOLDS {
            let faint =
                colour.with_alpha((0.65 - 0.4 * n as f32 / FOLDS as f32) * (1.0 - jaw.shut));
            ui.p.polylines(&folds(n), &[(thin, faint)]);
        }
        ui.p.polylines(&furrow, &[(thin, colour.with_alpha(0.7))]);
        ui.p.polylines(&tongue, &[(width * 0.8, colour)]);
        ui.p.polylines(&lines, &[(width, colour)]);
        return;
    }
    // The tube: a pale core and its light around it, as far as it reaches.
    let power = 0.7 + 0.45 * pose.open;
    // A dark colour has no light to give: its core stays dark.
    let bright = colour.r.max(colour.g).max(colour.b);
    let core = colour.mix(rgb(1.0, 1.0, 1.0), 0.65 * bright);
    // Fewer folds, further apart: their light would fill the cheeks.
    let far: Vec<Vec<Point>> = (0..FOLDS)
        .step_by(2)
        .flat_map(folds)
        .chain(furrow)
        .collect();
    let faint = colour.with_alpha(0.6 * (1.0 - jaw.shut));
    ui.p.polylines(&far, &[(thin, faint)]);
    lines.extend(tongue);
    let light = (width * 2.0, colour.with_alpha((0.85 * power).min(1.0)));
    ui.p.glow_lines(&lines, r, reach(width) / 3.4, light);
    let near = colour.with_alpha((0.35 * power).min(1.0));
    ui.p.polylines(&lines, &[(width * 1.7, near), (width * 0.8, core)]);
}

/// How far the light of a neon line of `width` gets.
fn reach(width: f32) -> f32 {
    (width * 4.5).min(20.0)
}

/// The furrow along the tongue.
fn tongue_furrow(jaw: &Jaw) -> [Point; 2] {
    let top = jaw.lower(0.0) - 0.15 * jaw.down - jaw.tongue * 0.68;
    [(0.0, top), (0.0, jaw.lower(0.0) - 0.12)].map(|p| jaw.on(p))
}

/// Its outline, `scale` of its size.
fn tongue_shape(jaw: &Jaw, scale: f32) -> Vec<Point> {
    const HALF: f32 = 0.5;
    let mut out: Vec<Point> = (0..=32)
        .map(|n| {
            // Even around its sides, where it bends the most.
            let turn = PI * (1.0 - n as f32 / 32.0);
            let (sin, cos) = turn.sin_cos();
            let dome = sin.max(0.0).powf(0.6) - 0.13 * (1.0 - cos.abs()).powi(3);
            let x = cos * HALF * scale;
            let floor = jaw.lower(0.0) - 0.15 * jaw.down;
            (x, floor - jaw.tongue * dome * scale)
        })
        .collect();
    out.extend((0..=8).map(|n| {
        let x = HALF * scale * (1.0 - n as f32 / 4.0);
        (x, jaw.lower(x))
    }));
    out.into_iter().map(|p| jaw.on(p)).collect()
}

/// The tongue, lying on the jaw behind the lower teeth.
fn tongue(ui: &mut Ui, jaw: &Jaw, main: Color, line: f32) {
    if jaw.tongue < 0.03 {
        return;
    }
    let black = rgb(0.0, 0.0, 0.0);
    ui.p.shape(
        &tongue_shape(jaw, 1.0),
        main,
        main.mix(black, 0.45),
        Some((line * 0.8, INK)),
    );
    let light = main.mix(rgb(1.0, 1.0, 1.0), 0.3);
    ui.p.shape(
        &tongue_shape(jaw, 0.76),
        light.with_alpha(0.6),
        light.with_alpha(0.0),
        None,
    );
    let dark = main.mix(black, 0.55).with_alpha(0.6);
    ui.p.polyline(&tongue_furrow(jaw), line * 1.4, dark);
}

/// How open it is with a voice this strong: shut without one.
pub fn opening(voice: f32, gain: f32) -> f32 {
    (voice * gain).clamp(0.0, 1.0).powf(0.85)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn jaw(open: f32, wide: f32) -> Jaw {
        let pose = Pose {
            open,
            wide,
            tongue: INK,
            line: None,
            neon: false,
            eye: None,
        };
        Jaw::new(Rect::new(0.0, 0.0, 360.0, 220.0), &pose)
    }

    #[test]
    fn it_stays_in_its_place() {
        for open in [0.0, 0.5, 1.0] {
            for wide in [0.0, 1.0] {
                let jaw = jaw(open, wide);
                let mut all: Vec<Point> = UPPER
                    .iter()
                    .map(|&(x, _)| jaw.on((x, jaw.upper(x))))
                    .collect();
                all.extend(LOWER.iter().map(|&(x, _)| jaw.on((x, jaw.lower(x)))));
                for (x, y) in all {
                    assert!((0.0..=360.0).contains(&x), "x {x} at {open} {wide}");
                    assert!((0.0..=220.0).contains(&y), "y {y} at {open} {wide}");
                }
            }
        }
    }

    #[test]
    fn teeth_never_leave_the_mouth() {
        for open in [0.3, 1.0] {
            let jaw = jaw(open, 0.5);
            for (x, y) in TEETH.into_iter().flat_map(|(_, _, end)| end) {
                assert!(jaw.upper(*x) < jaw.lower(*x), "{x} {y} {open}");
            }
            for (from, to, end) in TEETH {
                for (_, y) in jaw.tooth(from, to, end, true, 1.0) {
                    let low = jaw.on((0.0, jaw.lower(0.0))).1;
                    assert!(y.is_finite() && y < low);
                }
            }
        }
    }

    /// A point that is not a number would leave the whole of it out.
    #[test]
    fn the_tongue_lies_inside() {
        for (open, wide) in [(0.2, 0.5), (1.0, 0.0), (1.0, 1.0)] {
            let jaw = jaw(open, wide);
            let (top, bottom) = (
                jaw.on((0.0, jaw.upper(0.0))).1,
                jaw.on((0.0, jaw.lower(0.0))).1,
            );
            for (x, y) in tongue_shape(&jaw, 1.0) {
                assert!(x.is_finite() && y > top && y <= bottom + 0.01, "{x} {y}");
            }
        }
    }

    /// A line that goes behind a square comes out at its other side.
    #[test]
    fn what_is_behind_is_left_out() {
        let square = Front::new(vec![(2.0, -1.0), (4.0, -1.0), (4.0, 1.0), (2.0, 1.0)]);
        let line: Vec<Point> = (0..=6).map(|x| (x as f32, 0.0)).collect();
        let parts = seen(&line, &[square]);
        assert_eq!(parts.len(), 2, "{parts:?}");
        let (end, start) = (parts[0][parts[0].len() - 1].0, parts[1][0].0);
        assert!((end - 2.0).abs() < 0.05 && (start - 4.0).abs() < 0.05);
        assert_eq!(seen(&line, &[]), vec![line]);
    }

    /// In silence both edges are one line that does not smile, and only the
    /// upper fangs come out.
    #[test]
    fn shut_only_the_fangs_show() {
        let jaw = jaw(opening(0.0, 1.0), 0.5);
        for n in 0..=20 {
            let x = n as f32 / 20.0;
            assert!((jaw.upper(x) - jaw.lower(x)).abs() < 1e-5);
            assert!(jaw.upper(x) <= jaw.upper(1.0) + 1e-5, "smiles at {x}");
        }
        let left: Vec<f32> = TEETH
            .iter()
            .map(|t| t.0)
            .chain(FEET.iter().map(|t| t.0))
            .filter(|&from| !jaw.hides(from))
            .collect();
        assert_eq!(left, [FANG]);
        let (from, to, end) = TEETH[2];
        let tip = jaw
            .tooth(from, to, end, true, 1.0)
            .iter()
            .fold(f32::MIN, |low, p| low.max(p.1));
        assert!(tip > jaw.on((0.0, jaw.lower(0.4))).1 + 0.15 * jaw.unit);
    }

    /// The eye and the furrows stay in the widget, shut or open.
    #[test]
    fn the_eye_and_the_furrows_fit() {
        for (level, clock) in [(0.0, 0.0), (1.0, 0.12), (1.0, 2.0), (0.5, 3.3)] {
            for open in [0.0, 1.0] {
                let eye = Eye::new(level, 1.0, clock, (1.0, -1.0));
                let pose = Pose {
                    open,
                    wide: 1.0,
                    tongue: INK,
                    line: None,
                    neon: false,
                    eye: Some(eye),
                };
                let jaw = Jaw::new(Rect::new(0.0, 0.0, 180.0, 120.0), &pose);
                let lines = jaw.eye(&eye);
                let mut all = lines.folds;
                all.extend([lines.high, lines.low, lines.iris, lines.pupil]);
                all.extend(jaw.furrows().into_iter().map(|f| f.0));
                for (x, y) in all.into_iter().flatten() {
                    assert!((0.0..=180.0).contains(&x), "x {x}");
                    assert!((0.0..=120.0).contains(&y), "y {y}");
                }
                // Nothing marks a face at rest.
                assert_eq!(jaw.furrows().is_empty(), open == 0.0);
            }
        }
        // It blinks at rest too: it shuts, opens again, and it is known when.
        let mut clock = 0.0;
        for _ in 0..20 {
            clock += until_blink(clock) + 0.1;
            assert!(Eye::new(0.0, 0.0, clock, (0.0, 0.0)).open < 0.02);
            clock += BLINK;
            while until_blink(clock) == 0.0 {
                clock += 0.02;
            }
            assert!(Eye::new(0.0, 0.0, clock, (0.0, 0.0)).open > 0.6);
        }
    }

    /// Each vowel has its own shape.
    #[test]
    fn it_says_the_vowels() {
        let size = |open: f32, wide: f32| {
            let jaw = jaw(open, wide);
            let across = jaw.on((1.0, 0.0)).0 - jaw.on((-1.0, 0.0)).0;
            (across, (jaw.lower(0.0) - jaw.upper(0.0)) * jaw.unit)
        };
        let (shut, a, e, o) = (
            size(0.0, 0.5),
            size(1.0, 0.6),
            size(0.4, 1.0),
            size(0.7, 0.0),
        );
        assert!(a.1 > shut.1 * 2.5, "a opens: {a:?} {shut:?}");
        assert!(e.0 > o.0 * 1.3, "e is wide, o is round: {e:?} {o:?}");
        assert!(o.1 > e.1, "o is taller than e");
    }

    #[test]
    fn a_voice_opens_it() {
        assert!(opening(0.0, 1.0) == 0.0);
        assert!(opening(0.8, 1.0) > 0.7);
        assert!(opening(0.4, 1.35) > opening(0.4, 0.65));
    }
}
