//! Her skeleton: from her numbers and how she looks to every piece in its
//! place, bent as it has to be. Arms have two bones of a fixed length, an
//! elbow and a wrist; hips and chest move apart; the head turns by sliding
//! its pieces over each other.

use std::f64::consts::{PI, TAU};

use crate::values::{K, Values, clamp, mix, smooth};

/// A place, a turn and a size: `[a, b, c, d, e, f]`, as a canvas has them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mat(pub [f64; 6]);

impl Mat {
    pub const ID: Mat = Mat([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);

    /// `other`, then this.
    #[must_use]
    pub fn times(self, other: [f64; 6]) -> Mat {
        let (m, b) = (self.0, other);
        Mat([
            m[0] * b[0] + m[2] * b[1],
            m[1] * b[0] + m[3] * b[1],
            m[0] * b[2] + m[2] * b[3],
            m[1] * b[2] + m[3] * b[3],
            m[0] * b[4] + m[2] * b[5] + m[4],
            m[1] * b[4] + m[3] * b[5] + m[5],
        ])
    }

    #[must_use]
    pub fn shift(self, x: f64, y: f64) -> Mat {
        self.times([1.0, 0.0, 0.0, 1.0, x, y])
    }

    #[must_use]
    pub fn scale(self, x: f64, y: f64) -> Mat {
        self.times([x, 0.0, 0.0, y, 0.0, 0.0])
    }

    #[must_use]
    pub fn turn(self, r: f64) -> Mat {
        let (s, c) = r.sin_cos();
        self.times([c, s, -s, c, 0.0, 0.0])
    }

    #[must_use]
    pub fn at(self, [x, y]: [f64; 2]) -> [f64; 2] {
        let m = self.0;
        [m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5]]
    }

    /// The way back.
    #[must_use]
    pub fn back(self, [x, y]: [f64; 2]) -> [f64; 2] {
        let m = self.0;
        let det = m[0] * m[3] - m[1] * m[2];
        if det.abs() < 1e-9 {
            return [f64::MIN, f64::MIN];
        }
        let (x, y) = (x - m[4], y - m[5]);
        [(m[3] * x - m[2] * y) / det, (m[0] * y - m[1] * x) / det]
    }
}

/// She is drawn three times: the white border of a sticker, the dark contour
/// over it, and herself.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Pass {
    White,
    Dark,
    Whole,
}

/// Moves a point of a piece where the pose bends it.
pub type Warp<'a> = &'a dyn Fn([f64; 2]) -> [f64; 2];

/// What a piece shows only inside of (or outside of).
#[derive(Clone, Copy)]
pub struct Mask<'a> {
    pub piece: &'static str,
    pub outside: bool,
    pub mat: Mat,
    /// From where a point is, undone `mat`, to where the mask was drawn.
    pub undo: Warp<'a>,
}

/// One piece to draw.
#[derive(Clone, Copy)]
pub struct Draw<'a> {
    pub piece: &'static str,
    pub pass: Pass,
    pub mat: Mat,
    /// `None`: as it is, only moved by `mat`.
    pub warp: Option<Warp<'a>>,
    pub alpha: f64,
    pub mask: Option<Mask<'a>>,
    /// Nothing shows below this height.
    pub floor: Option<f64>,
}

/// Whatever draws the pieces.
pub trait Stage {
    fn draw(&mut self, draw: Draw);
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Outfit {
    /// White shirt with rolled sleeves, navy skirt and dark tights.
    #[default]
    Shirt,
    Jacket,
}

/// What a hand does, and the way it points when it is not the arm's.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hand(pub &'static str, pub Option<f64>);

pub const OPEN: Hand = Hand("abierta", None);
pub const LOOSE: Hand = Hand("suelta", None);
pub const FIST: Hand = Hand("puno", None);

/// A sign beside her: which, its place (0–4) and its size.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sign(pub &'static str, pub usize, pub f64);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Lying {
    #[default]
    No,
    Floor,
    Pillow,
}

/// How she looks, besides her numbers.
#[derive(Clone, Debug)]
pub struct Look {
    pub eyes: &'static str,
    pub mouth: &'static str,
    /// The eye that winks.
    pub wink: Option<usize>,
    pub hands: [Option<Hand>; 2],
    pub prop: Option<&'static str>,
    /// The arms go over the head and what she holds.
    pub front: bool,
    pub candy: bool,
    pub pocket: bool,
    pub mic: bool,
    pub tear: bool,
    pub glasses: bool,
    pub ice: bool,
    pub cloud: bool,
    /// Seen from behind.
    pub back: bool,
    pub lying: Lying,
    /// How far down she hides behind an edge.
    pub peek: f64,
    pub board: bool,
    /// How much of a whole turn she has made.
    pub spin: Option<f64>,
    pub signs: Vec<Sign>,
    /// Bites taken from what she eats, how far it is raised, and its crumbs'
    /// way (0–1).
    pub bites: Option<u8>,
    pub raised: f64,
    pub crumbs: f64,
    pub folder: bool,
    pub outfit: Outfit,
    pub hair: Option<&'static str>,
    /// The white border around her.
    pub sticker: bool,
    /// Her feet are over nothing: she casts no shadow.
    pub aloft: bool,
}

impl Default for Look {
    fn default() -> Self {
        Self {
            eyes: "open",
            mouth: "seria",
            wink: None,
            hands: [None; 2],
            prop: None,
            front: false,
            candy: false,
            pocket: false,
            mic: false,
            tear: false,
            glasses: false,
            ice: false,
            cloud: false,
            back: false,
            lying: Lying::No,
            peek: 0.0,
            board: false,
            spin: None,
            signs: Vec::new(),
            bites: None,
            raised: 0.0,
            crumbs: 0.0,
            folder: false,
            outfit: Outfit::Shirt,
            hair: None,
            sticker: true,
            aloft: false,
        }
    }
}

/// The elbows, kept between frames so they never jump: which side each bends
/// to, where it was, and the time since.
#[derive(Clone, Debug, Default)]
pub struct Elbows {
    pub side: [Option<f64>; 2],
    pub wanted: [Option<f64>; 2],
    at: [Option<[f64; 2]>; 2],
    pub since: [f64; 2],
}

/// The fastest an elbow goes, in units a second.
const FASTEST: f64 = 1050.0;

impl Elbows {
    fn hold(&mut self, i: usize, to: [f64; 2]) -> [f64; 2] {
        let Some(from) = self.at[i] else {
            self.at[i] = Some(to);
            return to;
        };
        if self.since[i] <= 0.0 {
            return from;
        }
        let most = std::mem::take(&mut self.since[i]) * FASTEST;
        let (dx, dy) = (to[0] - from[0], to[1] - from[1]);
        let d = dx.hypot(dy);
        let k = if d > most { most / d } else { 1.0 };
        let at = [from[0] + dx * k, from[1] + dy * k];
        self.at[i] = Some(at);
        at
    }
}

/// The arm's and the forearm's length.
const UPPER: f64 = 48.0;
const LOWER: f64 = 47.0;

/// An arm's two bones: from the shoulder to the elbow and the wrist.
#[derive(Clone, Copy)]
struct Arm {
    shoulder: [f64; 2],
    elbow: [f64; 2],
    wrist: [f64; 2],
    a: f64,
    b: f64,
    u: [f64; 2],
    v: [f64; 2],
    bend: f64,
}

fn arm(
    from: [f64; 2],
    to: [f64; 2],
    out: f64,
    down: f64,
    elbows: Option<(&mut Elbows, usize)>,
) -> Arm {
    let (dx, dy) = (to[0] - from[0], to[1] - from[1]);
    let d = nonzero(dx.hypot(dy));
    let (ux, uy) = (dx / d, dy / d);
    let reach = (UPPER + LOWER) * 0.995;
    let d2 = if d > reach {
        reach + ((d - reach) * 0.35).min(9.0)
    } else {
        d.max(14.0)
    };
    let stretch = (d2 / reach).max(1.0);
    let (a, b) = (UPPER * stretch, LOWER * stretch);
    let p = (a * a - b * b + d2 * d2) / (2.0 * d2);
    let wanted =
        (((-uy * out + ux * down) / out.hypot(down) / 0.75).clamp(-1.0, 1.0) * PI / 2.0).sin();
    let q = (a * a - p * p).max(0.0).sqrt();
    let (nx, ny) = (-uy, ux);
    let at = |side: f64| {
        [
            from[0] + ux * p + nx * q * side,
            from[1] + uy * p + ny * q * side,
        ]
    };
    let elbow = match elbows {
        Some((elbows, i)) => {
            let side = *elbows.side[i].get_or_insert(wanted);
            elbows.wanted[i] = Some(wanted);
            elbows.hold(i, at(side))
        }
        None => at(wanted),
    };
    let wrist = [from[0] + ux * d2, from[1] + uy * d2];
    let la = nonzero((elbow[0] - from[0]).hypot(elbow[1] - from[1]));
    let lb = nonzero((wrist[0] - elbow[0]).hypot(wrist[1] - elbow[1]));
    let u = [(elbow[0] - from[0]) / la, (elbow[1] - from[1]) / la];
    let v = [(wrist[0] - elbow[0]) / lb, (wrist[1] - elbow[1]) / lb];
    let cross = u[0] * v[1] - u[1] * v[0];
    let along = u[0] * v[0] + u[1] * v[1];
    let bend = if along < 0.0 {
        if cross < 0.0 { -1.0 } else { 1.0 }
    } else {
        cross
    };
    Arm {
        shoulder: from,
        elbow,
        wrist,
        a: la,
        b: lb,
        u,
        v,
        bend,
    }
}

fn nonzero(v: f64) -> f64 {
    if v == 0.0 { 1.0 } else { v }
}

/// A straight sleeve or forearm along the bone from `at` to `u`.
fn along_bone(
    at: [f64; 2],
    u: [f64; 2],
    length: f64,
    flip: f64,
    size: f64,
    p: [f64; 2],
) -> [f64; 2] {
    let s = p[0] * size * length / 50.0;
    let y = p[1] * flip;
    [at[0] + u[0] * s - u[1] * y, at[1] + u[1] * s + u[0] * y]
}

/// A whole arm's skin, round at the elbow by `r`.
fn around_elbow(k: &Arm, flip: f64, r: f64, p: [f64; 2]) -> [f64; 2] {
    let s = if p[0] < 50.0 {
        p[0] * k.a / 50.0
    } else {
        k.a + (p[0] - 50.0) * k.b / 50.0
    };
    let o = s - k.a;
    let mut y = p[1] * flip;
    if y * k.bend > 0.0 {
        y *= 1.0 - 0.7 * k.bend.abs() * (1.0 - (o / r / 1.7).powi(2)).max(0.0);
    } else if r <= 12.0 {
        y *= 1.0 - 0.38 * k.bend.abs() * (1.0 - (o / r / 2.2).powi(2)).max(0.0);
    }
    let e = k.elbow;
    let ([px, py], [tx, ty]) = if o < -r {
        ([e[0] + k.u[0] * o, e[1] + k.u[1] * o], k.u)
    } else if o > r {
        ([e[0] + k.v[0] * o, e[1] + k.v[1] * o], k.v)
    } else {
        let t = (o + r) / 2.0 / r;
        let q = 1.0 - t;
        let at = |i: usize| e[i] - k.u[i] * r * q * q + k.v[i] * r * t * t;
        let (tx, ty) = (k.u[0] * q + k.v[0] * t, k.u[1] * q + k.v[1] * t);
        let m = nonzero(tx.hypot(ty));
        ([at(0), at(1)], [tx / m, ty / m])
    };
    [px - ty * y, py + tx * y]
}

/// How far down the whole body is: sitting, and with the knees bent.
#[must_use]
pub fn drop_of(v: &Values) -> f64 {
    36.0 + v[K::Sit] * 36.0
}

/// How much something in the head's middle slides as it turns.
fn roundness(x: f64) -> f64 {
    1.0 - ((x - 330.0) / 190.0).powi(2).min(1.0)
}

/// Around the nose, which sticks out.
fn nose(x: f64, y: f64) -> f64 {
    (-((y - 345.0) / 24.0).powi(2) - ((x - 330.0) / 42.0).powi(2)).exp()
}

/// Draws into `stage`, keeping the place as a canvas does.
struct Pen<'s> {
    stage: &'s mut dyn Stage,
    pass: Pass,
    mat: Mat,
    kept: Vec<Mat>,
    floor: Option<f64>,
}

impl Pen<'_> {
    fn save(&mut self) {
        self.kept.push(self.mat);
    }

    fn restore(&mut self) {
        if let Some(mat) = self.kept.pop() {
            self.mat = mat;
        }
    }

    fn shift(&mut self, x: f64, y: f64) {
        self.mat = self.mat.shift(x, y);
    }

    fn scale(&mut self, x: f64, y: f64) {
        self.mat = self.mat.scale(x, y);
    }

    /// Scales around a point.
    fn scale_at(&mut self, x: f64, y: f64, sx: f64, sy: f64) {
        self.mat = self.mat.shift(x, y).scale(sx, sy).shift(-x, -y);
    }

    fn whole(&self) -> bool {
        self.pass == Pass::Whole
    }

    fn piece(&mut self, piece: &'static str) {
        self.full(piece, None, 1.0, None);
    }

    fn bent(&mut self, piece: &'static str, warp: Warp) {
        self.full(piece, Some(warp), 1.0, None);
    }

    fn full(&mut self, piece: &'static str, warp: Option<Warp>, alpha: f64, mask: Option<Mask>) {
        if self.pass != Pass::Whole && alpha < 0.5 {
            return;
        }
        self.stage.draw(Draw {
            piece,
            pass: self.pass,
            mat: self.mat,
            warp,
            alpha,
            mask,
            floor: self.floor,
        });
    }

    /// A piece drawn around its own middle, turned and scaled.
    fn at(&mut self, piece: &'static str, x: f64, y: f64, r: f64, s: f64) {
        self.save();
        self.mat = self.mat.shift(x, y).turn(r).scale(s, s);
        self.piece(piece);
        self.restore();
    }
}

/// The two names of a piece both outfits have.
fn worn(outfit: Outfit, jacket: &'static str, shirt: &'static str) -> &'static str {
    match outfit {
        Outfit::Jacket => jacket,
        Outfit::Shirt => shirt,
    }
}

/// Draws her. `clock` is in seconds, and `wag` how far the tail's own swing
/// has come.
pub fn character(
    stage: &mut dyn Stage,
    v: &Values,
    look: &Look,
    hands_speed: [[f64; 2]; 2],
    mut elbows: Option<&mut Elbows>,
    wag: f64,
    clock: f64,
) {
    let passes: &[Pass] = if look.sticker {
        &[Pass::White, Pass::Dark, Pass::Whole]
    } else {
        &[Pass::Dark, Pass::Whole]
    };
    let mut look = look.clone();
    let turn = look.spin.map(|s| s * TAU);
    let behind = turn.is_some_and(|t| t.cos() < 0.0);
    if behind && !look.back {
        look.back = true;
        look.front = false;
        look.candy = false;
    }
    for (n, &pass) in passes.iter().enumerate() {
        let mut pen = Pen {
            stage: &mut *stage,
            pass,
            mat: Mat::ID,
            kept: Vec::new(),
            floor: None,
        };
        Body {
            v,
            o: &look,
            turn,
            behind,
            wag,
            clock,
            speed: hands_speed,
        }
        .draw(&mut pen, elbows.as_deref_mut(), n == 0);
    }
}

struct Body<'a> {
    v: &'a Values,
    o: &'a Look,
    turn: Option<f64>,
    behind: bool,
    wag: f64,
    clock: f64,
    speed: [[f64; 2]; 2],
}

/// The armhole: the sleeve does not go over the chest.
const ARMHOLE: &str = "sisa_mask";

impl Body<'_> {
    #[allow(clippy::too_many_lines)]
    fn draw(&self, pen: &mut Pen, mut elbows: Option<&mut Elbows>, first: bool) {
        let (v, o, wagp) = (self.v, self.o, self.wag);
        let behind = self.behind;
        let shirt = o.outfit == Outfit::Shirt;
        let (gx, gy, gb) = match self.turn {
            Some(t) => {
                let g = (-t.sin() * 1.2).clamp(-1.0, 1.0) * if behind { -1.0 } else { 1.0 };
                (g, 0.0, g)
            }
            None => (v[K::Gx], v[K::Gy], v[K::Gb]),
        };
        let slide = |x: f64| x + gx * 23.0 * roundness(x);
        let narrow = |x: f64| 1.0 - gx * 0.0026 * (x - 330.0);
        let face = |[x, y]: [f64; 2]| [slide(x), y + gy * 8.0];
        let torso = |x: f64, a: f64| x + gb * a * (1.0 - ((x - 330.0) / 62.0).powi(2)).max(0.0);

        let lying = o.lying != Lying::No;
        let low = if lying { 1.0 } else { 0.0 };
        let peek = o.peek;
        let hides = peek != 0.0;
        let drop = if lying || hides {
            0.0
        } else {
            drop_of(v) + v[K::Dip]
        };

        if !hides && first && !o.aloft {
            let w = (if lying { 215.0 } else { 135.0 }) * (1.0 - v[K::Jump] / 400.0);
            let x = 344.0 + v[K::Px] - 14.0 * (1.0 - v[K::Tail]) / 2.0 * 1.6;
            let mat = pen.mat.shift(x, 690.0).scale(w / 100.0, w * 0.12 / 100.0);
            pen.stage.draw(Draw {
                piece: "sombra",
                pass: Pass::Whole,
                mat,
                warp: None,
                alpha: (1.0 - v[K::Jump] / 200.0).max(0.0),
                mask: None,
                floor: None,
            });
        }
        pen.save();
        if hides {
            pen.floor = Some(660.0);
        }
        pen.shift(330.0 + v[K::Px], 686.0 - v[K::Jump]);
        let thin = self.turn.map_or(1.0, |t| 0.76 + 0.24 * t.cos().abs());
        pen.scale((1.0 + v[K::Squash]) * thin, 1.0 - v[K::Squash]);
        pen.mat = pen.mat.turn(v[K::Lean]);
        pen.shift(-330.0, -686.0);

        let tail_warp = |x: f64, y: f64| {
            let (dx, dy) = (x - 396.0, y - 515.0);
            let t = smooth(dx.hypot(dy) / 300.0);
            let w = 1.15 * (1.0 - (-v[K::Wag] * 1.1).exp());
            let a = ((wagp - t * 1.7).sin() * 0.17 * w + (wagp * 0.5 - t).sin() * 0.05 * w
                - v[K::Sway2] * 0.1
                + 0.2
                + v[K::Sit] * 0.07)
                * t
                + if lying { -0.34 * t } else { 0.0 };
            let z = 0.76;
            let (s, c) = a.sin_cos();
            [
                388.0 + (8.0 + dx * c - dy * s) * z,
                520.0 + (-5.0 + dx * s + dy * c) * z,
            ]
        };
        let chest_r = v[K::ChestR] + ((v[K::Ry] - v[K::Ly]) / 150.0).clamp(-1.0, 1.0) * 0.085;
        // From the hips to the chest, each with its own shift and lean.
        let spine = |[x, y]: [f64; 2]| {
            let t = smooth((500.0 - y) / 85.0);
            [
                torso(x, 8.0) + mix(v[K::HipX], v[K::ChestX], t),
                y + (x - 330.0) * mix(v[K::HipR], chest_r, t),
            ]
        };
        let hips = |[x, y]: [f64; 2]| [x + v[K::HipX], y + (x - 330.0) * v[K::HipR]];
        let hair_warp = |x: f64, y: f64| {
            let y = if lying && y > 372.0 {
                372.0 + (y - 372.0) * 0.6
            } else {
                y
            };
            let t = clamp((y - 250.0) / 150.0);
            let u = clamp((y - 300.0) / 90.0);
            [
                x + (v[K::Sway] * 15.0
                    + (wagp * 0.8 + x * 0.023).sin() * 2.2 * (v[K::Wag] + 0.15).min(1.2))
                    * t
                    * t
                    + (v[K::Sway2] * 13.0
                        + (wagp * 1.1 + x * 0.06).sin() * 1.5 * v[K::Wag].min(1.0))
                        * u
                        * u,
                y - v[K::Sway2].abs() * 5.0 * u * u,
            ]
        };
        let hair = |a: f64, b: f64| {
            move |[x, y]: [f64; 2]| {
                let q = hair_warp(x, y);
                [q[0] + gx * a * (0.15 + 0.85 * roundness(x)), q[1] + gy * b]
            }
        };
        let body = |pen: &mut Pen| {
            pen.save();
            pen.shift(low * 74.0, drop + low * 102.0);
        };
        let head = |pen: &mut Pen| {
            pen.save();
            pen.shift(
                330.0 + v[K::Hx] + if lying { 0.0 } else { v[K::ChestX] }
                    - low * if o.lying == Lying::Pillow { 24.0 } else { 46.0 },
                400.0 + v[K::Hy] + drop + low * 262.0 + peek,
            );
            pen.mat = pen
                .mat
                .turn(v[K::Tilt] * PI / 180.0 + if lying { 0.0 } else { chest_r * 0.45 });
            pen.shift(-330.0, -400.0);
        };
        let below = o
            .prop
            .filter(|p| ["caja", "regalo", "manta", "manta_alta"].contains(p));
        let mut arms = |pen: &mut Pen| {
            for side in 0..2 {
                let elbows = elbows.as_deref_mut().map(|e| (e, side));
                self.arm(pen, side, &spine, elbows);
            }
        };

        if o.prop == Some("caja") {
            pen.piece("caja_atras");
        }
        // The tail, on whichever side the turn has it.
        let side = match self.turn {
            None => v[K::Tail],
            Some(_) => {
                let p = o.spin.unwrap_or(0.0).rem_euclid(1.0);
                if p < 0.25 {
                    1.0
                } else if p < 0.5 {
                    mix(1.0, 0.35, smooth((p - 0.25) * 4.0))
                } else if p < 0.75 {
                    mix(0.35, -1.0, smooth((p - 0.5) * 4.0))
                } else {
                    mix(-1.0, 1.0, smooth((p - 0.75) * 4.0))
                }
            }
        };
        let tail = |pen: &mut Pen| {
            if hides {
                return;
            }
            pen.save();
            if self.turn.is_some() || v[K::Tail] < 0.999 {
                pen.shift(330.0, 0.0);
                pen.scale(side, 1.0);
                let back = if behind {
                    -34.0 * (1.0 - side.abs())
                } else {
                    0.0
                };
                pen.shift(-330.0 + back - gb * side * 7.0, 0.0);
            } else {
                pen.shift(-gb * 7.0, 0.0);
            }
            body(pen);
            let warp = |x: f64, y: f64| {
                let (mut x, mut y) = (x, y);
                if behind {
                    // Seen whole, it starts round on her back.
                    let k = smooth(clamp((x - 392.0) / 56.0));
                    y = 506.0 + (y - 506.0) * mix(0.3, 1.0, k);
                    x -= (1.0 - k) * 10.0;
                }
                let q = tail_warp(x, y);
                [q[0] + v[K::HipX], q[1] + 60.0 * v[K::HipR]]
            };
            pen.bent("cola", &|[x, y]| warp(x, y));
            if pen.whole() {
                // Its letters read the right way on either side.
                let turned = side < 0.0;
                pen.bent("letra", &|[x, y]| {
                    warp(if turned { 1012.0 - x } else { x }, y)
                });
                if shirt {
                    pen.bent("grafiti", &|[x, y]| {
                        warp(if turned { 908.0 - x } else { x }, y)
                    });
                }
            }
            pen.restore();
            pen.restore();
        };
        if !behind {
            tail(pen);
        }
        if lying {
            pen.piece(worn(o.outfit, "lomo", "lomo2"));
        }
        if !o.back {
            head(pen);
            pen.bent("pelo_atras", &hair(-7.0, -3.0));
            pen.restore();
        }
        if !lying && !hides {
            body(pen);
            self.legs(pen, gb, drop, &hips);
            let skirt = |[x, y]: [f64; 2]| {
                let t = clamp((y - 478.0) / 90.0);
                let wag = v[K::Wag].min(1.0);
                [
                    330.0
                        + gb * (7.0 + 3.0 * t) * (1.0 - ((x - 330.0) / 70.0).powi(2)).max(0.0)
                        + v[K::HipX] * (1.0 - 0.25 * t)
                        + (x - 330.0) * (1.0 + 0.16 * t * v[K::Sit])
                        + ((wagp * 0.7 + y * 0.05 + x * 0.02).sin() * 2.0 * wag
                            + v[K::Sway2] * 7.0)
                            * t,
                    y + (x - 330.0) * v[K::HipR] + (wagp + x * 0.05).sin() * 1.2 * t * wag,
                ]
            };
            if behind {
                arms(pen);
            }
            if !shirt {
                pen.bent("falda", &skirt);
            }
            pen.bent("cuello", &spine);
            let breathing = |[x, y]: [f64; 2]| {
                let t = clamp(1.0 - (y - 440.0).abs() / 70.0);
                spine([
                    x + (x - 330.0) * 0.02 * v[K::Breath] * t,
                    y - v[K::Breath] * 1.6 * clamp((510.0 - y) / 80.0),
                ])
            };
            let shirt_piece = if behind {
                "dorso2"
            } else {
                worn(o.outfit, "camisa", "camisa2")
            };
            pen.bent(shirt_piece, &breathing);
            if shirt {
                pen.bent("falda2", &skirt);
                if behind {
                    pen.bent("cinto", &|[x, y]| {
                        [torso(x, 8.0) + v[K::HipX], y + (x - 330.0) * v[K::HipR]]
                    });
                }
            } else {
                pen.bent(
                    if behind { "dorso" } else { "chaqueta" },
                    &|[x, y]: [f64; 2]| {
                        let q = breathing([x, y]);
                        let t = clamp((y - 440.0) / 80.0);
                        [q[0] + v[K::Sway2] * 5.0 * t * t, q[1]]
                    },
                );
            }
            if !o.front && !behind {
                arms(pen);
            }
            if let Some(prop) = o.prop.filter(|_| below.is_none() && !o.front) {
                pen.piece(prop);
            }
            pen.restore();
        }
        if behind {
            tail(pen);
        }
        if o.lying == Lying::Pillow {
            pen.piece("almohada");
        }
        head(pen);
        if o.back {
            pen.bent("nuca", &hair(18.0, 0.0));
        } else {
            self.face(pen, (gx, gy), &face, &slide, &narrow, &hair(13.0, 5.0));
        }
        pen.restore();
        if o.front && !lying && !hides {
            body(pen);
            if let Some(prop) = o.prop.filter(|_| below.is_none()) {
                self.held(pen, prop);
            }
            arms(pen);
            pen.restore();
        }
        if o.crumbs > 0.0 && o.crumbs < 1.0 && pen.whole() {
            self.crumbs(pen, drop);
        }
        if let Some(prop) = below {
            pen.piece(prop);
        }
        pen.restore();
        pen.floor = None;
        if lying && o.lying != Lying::Pillow {
            let c = 284.0 + v[K::Hx] * 0.3;
            for s in [1.0, -1.0] {
                pen.save();
                pen.shift(c, 687.0 - if s > 0.0 { 5.0 } else { 0.0 });
                pen.scale(-s, 1.0);
                pen.piece(worn(o.outfit, "brazo_piso", "brazo_piso2"));
                pen.at("m_suelta", 33.0, -15.0, -0.04, 1.2);
                pen.restore();
            }
        } else if lying {
            for x in [240.0, 372.0] {
                pen.at("garra", x, 683.0, 0.0, 1.15);
            }
        }
        if hides {
            pen.piece(if o.board { "tabla" } else { "borde" });
            if !o.back {
                for x in [214.0, 446.0] {
                    pen.at("garra", x, 662.0, 0.0, 1.15);
                }
            }
        }
    }

    fn arm(&self, pen: &mut Pen, side: usize, spine: Warp, elbows: Option<(&mut Elbows, usize)>) {
        let (v, o) = (self.v, self.o);
        let right = side == 1;
        let (mut to, flip, out) = if right {
            ([v[K::Rx], v[K::Ry]], -1.0, 1.0)
        } else {
            ([v[K::Lx], v[K::Ly]], 1.0, -1.0)
        };
        let s = spine([330.0 + out * 47.0, 415.0 - v[K::Breath] * 1.4]);
        // The hand goes around the shoulder, not through it.
        to[1] +=
            46.0 * (-(((to[0] - s[0]) / 23.0).powi(2) + ((to[1] - s[1]) / 34.0).powi(2))).exp();
        let h = nonzero((to[0] - s[0]).hypot(to[1] - s[1]));
        let far = clamp((h - 70.0) / 50.0);
        let from = [
            s[0] + (to[0] - s[0]) / h * 6.0 * far,
            s[1] + ((to[1] - s[1]) / h).min(0.0) * 9.0 * far + 1.0,
        ];
        let k = arm(from, to, out, 0.55, elbows);
        let b = k.wrist;
        let Hand(kind, fixed) = o.hands[side].unwrap_or(if o.candy && right {
            FIST
        } else if o.pocket || b[1] > 400.0 {
            LOOSE
        } else {
            OPEN
        });
        let speed = self.speed[side];
        let mut r = fixed.unwrap_or_else(|| k.v[1].atan2(k.v[0]));
        // The hand lags behind the wrist.
        r -= ((r.cos() * speed[1] - r.sin() * speed[0]) * 0.0011).clamp(-0.45, 0.45);
        let (ty, tx) = r.sin_cos();
        let dot = (ty * flip * -out * 0.8 + tx * flip) * 4.0;
        let m = if dot < 0.0 { -1.0 } else { 1.0 } * dot.abs().clamp(0.6, 1.0);
        let near = clamp(1.0 - (b[0] - 330.0).abs() / 70.0) * clamp((b[1] - 380.0) / 30.0);
        let shirt = o.outfit == Outfit::Shirt;
        let hand = |pen: &mut Pen| {
            if o.pocket && !shirt {
                return;
            }
            let (x, y) = (b[0] - tx * 5.0, b[1] - ty * 5.0);
            let z = 1.14 + 0.05 * near;
            if right && (o.candy || o.mic) {
                let (piece, r, s) = if o.mic {
                    ("micro", -0.95, 1.05)
                } else {
                    ("paleta", 0.16 + v[K::Tilt] * 0.01, 1.35)
                };
                pen.at(piece, x + tx * 13.0, y + ty * 13.0, r, s);
            }
            pen.save();
            pen.mat = pen.mat.shift(x, y).turn(r).scale(z, z).scale(1.0, flip * m);
            pen.piece(match kind {
                "abierta" => "m_abierta",
                "puno" => "m_puno",
                "v" => "m_v",
                _ => "m_suelta",
            });
            pen.restore();
        };
        let mirror = |x: f64| if right { 660.0 - x } else { x };
        let seam = |[x, y]: [f64; 2]| spine([mirror(x), y]);
        // Close to where it was, a few steps find the way back.
        let undo = |p: [f64; 2]| {
            let mut q = p;
            for _ in 0..4 {
                let w = spine(q);
                q = [q[0] + p[0] - w[0], q[1] + p[1] - w[1]];
            }
            [mirror(q[0]), q[1]]
        };
        let sleeve = |pen: &mut Pen, piece: &'static str, warp: Warp| {
            if !pen.whole() {
                pen.bent(piece, warp);
                return;
            }
            let mask = Mask {
                piece: ARMHOLE,
                outside: true,
                mat: pen.mat,
                undo: &undo,
            };
            pen.full(piece, Some(warp), 1.0, Some(mask));
            pen.bent(worn(o.outfit, "sisa", "sisa2"), &seam);
        };
        let round = |most: f64| (k.a * 0.7).min(k.b * 0.7).min(most);
        if !shirt {
            hand(pen);
            let r = round(26.0);
            sleeve(pen, "manga", &|p| around_elbow(&k, flip, r, p));
            return;
        }
        let along = k.u[0] * k.v[0] + k.u[1] * k.v[1];
        let folded = smooth(0.35 - along);
        let r = round(12.0);
        let skin = |p: [f64; 2]| around_elbow(&k, flip, r, p);
        let short = |p: [f64; 2]| along_bone(k.shoulder, k.u, k.a, flip, mix(0.84, 0.7, folded), p);
        if along < -0.1 {
            // Folded: the forearm comes in front of the sleeve.
            pen.bent("brazo2", &skin);
            sleeve(pen, "manga2", &short);
            hand(pen);
            pen.bent("ante2", &|[x, y]| {
                along_bone(k.elbow, k.v, k.b, flip, 1.0, [x - 50.0, y])
            });
        } else {
            hand(pen);
            pen.bent("brazo2", &skin);
            sleeve(pen, "manga2", &short);
        }
    }

    fn legs(&self, pen: &mut Pen, gb: f64, drop: f64, hips: Warp) {
        let v = self.v;
        let order = if gb > 0.3 { [1, 0] } else { [0, 1] };
        for s in order {
            let k = v[K::Sit];
            let right = s == 1;
            let (fx, fy, pitch, out) = if right {
                (v[K::Fr], v[K::Fry], v[K::Pr], 1.0)
            } else {
                (v[K::Fl], v[K::Fly], v[K::Pl], -1.0)
            };
            let x = fx + out * 6.0 * k + gb * if right { 1.0 } else { 3.0 };
            let y = fy - drop;
            let hip = hips([if right { 357.0 } else { 303.0 }, 532.0]);
            let d = (x - hip[0]).hypot(y - hip[1]);
            let whole = if d < 87.0 {
                d + (87.0 - d) * 0.4 + 5.0 * clamp((d - 70.0) / 17.0)
            } else {
                92.0
            };
            let length = mix(whole, d, k);
            let foot = [x, y];
            limb(
                pen,
                worn(self.o.outfit, "pierna", "pierna2"),
                hip,
                foot,
                length,
                (out, -0.2),
                -out,
            );
            let turn =
                (-(x - hip[0]) * 0.007).clamp(-0.4, 0.4) * (1.0 - k) + pitch - out * 0.16 * k;
            pen.save();
            pen.mat = pen
                .mat
                .shift(x + gb * 4.0, y - 7.0)
                .turn(turn)
                .scale(-out * 1.34, 1.16);
            pen.bent(worn(self.o.outfit, "zapato", "zapato2"), &|[x, y]| {
                [x - out * gb * 7.0 * clamp((y + 4.0) / 16.0), y]
            });
            pen.restore();
        }
    }

    fn face(
        &self,
        pen: &mut Pen,
        (gx, gy): (f64, f64),
        face: Warp,
        slide: &dyn Fn(f64) -> f64,
        narrow: &dyn Fn(f64) -> f64,
        fringe: Warp,
    ) {
        let (v, o) = (self.v, self.o);
        pen.bent("cara", &|[x, y]| {
            let cheeks = if y > 300.0 {
                (x - 330.0) * 0.05 * v[K::Cheek] * clamp((y - 300.0) / 50.0)
            } else {
                0.0
            };
            let jaw = if y > 380.0 { v[K::Open] * 7.0 } else { 0.0 };
            [
                x + cheeks + gx * (12.0 * roundness(x) + 11.0 * nose(x, y)),
                y + jaw + gy * (3.0 + 5.0 * nose(x, y)),
            ]
        });
        if v[K::Gloom] > 0.02 {
            pen.full("sudor_cara", Some(face), v[K::Gloom], None);
        }
        pen.save();
        pen.shift(v[K::LookX] * 4.0, v[K::LookY] * 2.5);
        if v[K::Blush] > 0.02 {
            pen.full("sonrojo", Some(face), clamp(v[K::Blush]), None);
        }
        for m in 0..2 {
            self.eye(pen, m, gy, slide, narrow);
        }
        if v[K::Open] > 0.05 {
            let k = v[K::Open];
            pen.save();
            pen.shift(330.0 + gx * 25.0, 352.0 + gy * 8.0);
            pen.scale(0.55 + 0.45 * k, k);
            pen.shift(-330.0, -352.0);
            pen.piece("b_devora");
            pen.restore();
        } else {
            let pop = v[K::MouthPop];
            pen.save();
            pen.shift(331.0 + gx * 25.0, 370.0 + gy * 8.0);
            pen.scale((0.6 + 0.4 * pop) * (1.0 - 0.08 * gx.abs()), pop);
            pen.shift(-331.0, -370.0);
            pen.piece(mouth(o.mouth));
            pen.restore();
        }
        if o.tear {
            pen.full("lagrima", Some(face), clamp(v[K::Tear] * 1.5), None);
        }
        if o.glasses {
            pen.bent("lentes", face);
        }
        pen.restore();
        pen.save();
        pen.shift(v[K::LookX] * 2.0, v[K::LookY]);
        pen.bent("pelo_frente", fringe);
        if v[K::Phones] > 0.03 {
            pen.save();
            pen.shift(0.0, -60.0 * (1.0 - v[K::Phones]));
            let warp = |[x, y]: [f64; 2]| [x + gx * 4.0, y];
            pen.full("audifonos", Some(&warp), clamp(v[K::Phones] * 1.6), None);
            pen.restore();
        } else if let Some(hair) = o.hair {
            pen.bent(hair, &|[x, y]| {
                [x + gx * 13.0 * (0.15 + 0.85 * roundness(x)), y + gy * 5.0]
            });
        }
        // The brows show through the fringe.
        if pen.whole() {
            for m in 0..2 {
                let (cx, own, turn, piece) = if m == 1 {
                    (383.0, 390.0, -1.0, "ceja1")
                } else {
                    (277.0, 270.0, 1.0, "ceja0")
                };
                pen.save();
                pen.mat = pen
                    .mat
                    .shift(slide(cx), 288.0 + v[K::BrowY] * 0.8 + gy * 7.0)
                    .turn(turn * v[K::BrowA] * PI / 180.0)
                    .scale(0.8, 0.8)
                    .shift(-own, -272.0);
                pen.full(piece, None, 0.75, None);
                pen.restore();
            }
        }
        if o.ice {
            pen.bent("compresa", &|[x, y]| {
                [x + gx * 13.0 * roundness(x), y + gy * 5.0]
            });
        }
        pen.restore();
    }

    fn eye(
        &self,
        pen: &mut Pen,
        m: usize,
        gy: f64,
        slide: &dyn Fn(f64) -> f64,
        narrow: &dyn Fn(f64) -> f64,
    ) {
        let (v, o) = (self.v, self.o);
        let right = m == 1;
        let (s, cx, at) = if right {
            (-1.0, 390.0, 384.0)
        } else {
            (1.0, 270.0, 276.0)
        };
        let pick = |a: &'static str, b: &'static str| if right { b } else { a };
        let kind = if o.wink == Some(m) { "feliz" } else { o.eyes };
        pen.save();
        pen.shift(slide(at), 322.0 + gy * 8.0);
        pen.scale(0.97 * narrow(at), 0.97);
        pen.shift(-cx, -322.0);
        match kind {
            "open" => {
                let c = clamp(v[K::Lid]);
                let lid = |[x, y]: [f64; 2]| [x, if y < 338.0 { y + (338.0 - y) * c } else { y }];
                let white = pick("blanco0", "blanco1");
                pen.bent(white, &lid);
                let undo = |[x, y]: [f64; 2]| {
                    [
                        x,
                        if y < 338.0 {
                            (y - 338.0 * c) / (1.0 - c).max(1e-3)
                        } else {
                            y
                        },
                    ]
                };
                let mask = Mask {
                    piece: white,
                    outside: false,
                    mat: pen.mat,
                    undo: &undo,
                };
                let k = v[K::Iris];
                pen.save();
                pen.shift(cx + v[K::LookX] * 7.0, 321.0 + v[K::LookY] * 6.0);
                pen.scale(k, k);
                pen.shift(-cx, -320.0);
                pen.full(pick("iris0", "iris1"), None, 1.0, Some(mask));
                pen.restore();
                let shade = |[x, y]: [f64; 2]| [x, y - 7.0 + c * 31.0];
                pen.full(pick("sombra0", "sombra1"), Some(&shade), 0.3, Some(mask));
                pen.bent(pick("pestana0", "pestana1"), &|[x, y]| {
                    [x, y + c * (33.0 - (x - cx).abs() * 0.18)]
                });
                pen.piece(pick("bajo0", "bajo1"));
            }
            "feliz" => pen.piece(pick("feliz0", "feliz1")),
            "apretado" => pen.piece(pick("apretado0", "apretado1")),
            _ => pen.piece(pick("dormido0", "dormido1")),
        }
        pen.save();
        pen.mat = pen
            .mat
            .shift(cx, 274.0 + v[K::BrowY])
            .turn(s * v[K::BrowA] * PI / 180.0)
            .shift(-cx, -272.0);
        pen.piece(pick("ceja0", "ceja1"));
        pen.restore();
        pen.restore();
    }

    /// What she has in her hands, in front of her.
    fn held(&self, pen: &mut Pen, prop: &'static str) {
        let (v, o) = (self.v, self.o);
        pen.save();
        pen.scale_at(330.0, 480.0, v[K::Pop], v[K::Pop]);
        if prop == "panel" {
            pen.piece("panel");
            let turn = (self.clock * 10.0).floor() * PI / 4.0;
            pen.at("girando", 334.0, 496.0, turn, 1.1);
        } else if let Some(bites) = o.bites {
            pen.shift((v[K::Lx] + v[K::Rx]) / 2.0, v[K::Ly] + 5.0 - o.raised);
            if prop == "carpeta" {
                pen.scale(0.68, 0.7);
                pen.shift(-333.0, -526.0);
            } else {
                pen.scale(0.88, 0.88);
                pen.shift(-330.0, -478.0);
            }
            pen.piece(match (prop, bites) {
                ("carpeta", 0) => "carpeta",
                ("carpeta", 1) => "carpeta_1",
                ("carpeta", _) => "carpeta_2",
                (_, 0) => "archivo",
                (_, 1) => "archivo_1",
                _ => "archivo_2",
            });
        } else {
            pen.piece(prop);
        }
        pen.restore();
    }

    fn crumbs(&self, pen: &mut Pen, drop: f64) {
        let (v, u) = (self.v, self.o.crumbs);
        if u < 0.04 {
            return;
        }
        for i in 0..7 {
            let n = f64::from(i);
            let s = if i % 2 == 1 { 1.0 } else { -1.0 };
            let a = -PI / 2.0 + s * (0.75 + n * 0.13);
            let speed = 52.0 + f64::from(i * 37 % 23);
            let size = (3.4 + f64::from(i % 3) * 1.3) / 10.0;
            pen.save();
            pen.mat = pen
                .mat
                .shift(
                    331.0 + v[K::Hx] + s * 24.0 + a.cos() * speed * u * 1.7,
                    376.0 + drop + v[K::Hy] + a.sin() * speed * u * 1.1 + 130.0 * u * u,
                )
                .turn(n + u * 7.0)
                .scale(size, size);
            let piece = match (self.o.folder, i % 3 == 0) {
                (true, false) => "miga_c",
                (true, true) => "miga_d",
                (false, false) => "miga_a",
                (false, true) => "miga_b",
            };
            pen.full(piece, None, ((1.0 - u) * 2.2).min(1.0), None);
            pen.restore();
        }
    }
}

/// Bends a straight piece from `a` to `b` through a curve that opens toward
/// `open`.
fn limb(
    pen: &mut Pen,
    piece: &'static str,
    a: [f64; 2],
    b: [f64; 2],
    length: f64,
    open: (f64, f64),
    flip: f64,
) {
    /// How long the piece was drawn.
    const DRAWN: f64 = 107.0;
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let d = nonzero(dx.hypot(dy));
    let out =
        (((length / 2.0).powi(2) - (d / 2.0).powi(2)).max(0.0).sqrt() * 1.25).min(d * 0.5 + 6.0);
    let (mut nx, mut ny) = (-dy / d, dx / d);
    if nx * open.0 + ny * open.1 < 0.0 {
        (nx, ny) = (-nx, -ny);
    }
    let c = [a[0] + dx / 2.0 + nx * out, a[1] + dy / 2.0 + ny * out];
    pen.bent(piece, &|[x, y]| {
        let k = clamp(x / DRAWN);
        let u = 1.0 - k;
        let t = |i: usize| 2.0 * u * (c[i] - a[i]) + 2.0 * k * (b[i] - c[i]);
        let m = nonzero(t(0).hypot(t(1)));
        let (tx, ty) = (t(0) / m, t(1) / m);
        let o = x - k * DRAWN;
        let y = y * flip;
        let p = |i: usize| u * u * a[i] + 2.0 * u * k * c[i] + k * k * b[i];
        [p(0) + tx * o - ty * y, p(1) + ty * o + tx * y]
    });
}

fn mouth(name: &str) -> &'static str {
    match name {
        "gato" => "b_gato",
        "risa" => "b_risa",
        "grito" => "b_grito",
        "o" => "b_o",
        "triste" => "b_triste",
        "onda" => "b_onda",
        "duerme" => "b_duerme",
        "bostezo" => "b_bostezo",
        "mastica" => "b_mastica",
        _ => "b_seria",
    }
}

/// Where signs go around her.
const PLACES: [[f64; 2]; 5] = [
    [520.0, 120.0],
    [140.0, 140.0],
    [560.0, 220.0],
    [108.0, 236.0],
    [470.0, 66.0],
];

/// Draws the signs beside her, and her cloud.
pub fn signs(stage: &mut dyn Stage, v: &Values, look: &Look, clock: f64) {
    let mut pen = Pen {
        stage,
        pass: Pass::Whole,
        mat: Mat::ID,
        kept: Vec::new(),
        floor: None,
    };
    if look.cloud {
        let x = 330.0 + v[K::Hx] + clock.sin() * 8.0;
        pen.at("nube", x, 130.0, 0.0, 1.4);
    }
    let lying = look.lying != Lying::No;
    let down = if lying || look.peek != 0.0 {
        0.0
    } else {
        drop_of(v)
    } + if lying { 230.0 } else { 0.0 }
        + look.peek
        + v[K::Hy].min(30.0)
        - v[K::Jump];
    let aside = if lying { -20.0 } else { 0.0 } + v[K::Px];
    for (i, &Sign(kind, place, size)) in look.signs.iter().enumerate() {
        let n = i as f64;
        let p = PLACES[place.min(PLACES.len() - 1)];
        let b = clock * 2.2 + n * 1.7;
        let (mut x, mut y) = (p[0] + aside, p[1] + down + b.sin() * 6.0);
        let mut turn = (b * 0.8).sin() * 0.1;
        let (mut q, mut alpha) = (size, 1.0_f64);
        match kind {
            "zeta" | "nota" | "corazon" => {
                let u = (clock * 0.45 + n * 0.37).rem_euclid(1.0);
                y = p[1] + down + 24.0 - u * 60.0;
                x += b.sin() * 8.0;
                q = size * (0.7 + 0.5 * u);
                alpha = (u * 6.0).min((1.0 - u) * 4.0).min(1.0);
            }
            "vena" => q = size * (1.0 + 0.12 * (clock * 9.0).sin()),
            "gotas" => y = p[1] + down + (clock * 1.1 + n * 0.4).rem_euclid(1.0) * 18.0,
            "lio" => turn = clock * 0.8,
            _ => {}
        }
        if look.sticker && alpha > 0.5 {
            pen.pass = Pass::White;
            pen.at(kind, x, y, turn, q);
            pen.pass = Pass::Whole;
        }
        pen.save();
        pen.mat = pen.mat.shift(x, y).turn(turn).scale(q, q);
        pen.full(kind, None, alpha, None);
        pen.restore();
    }
}
