//! What the user chose as the front of a picture, painted over it, and how
//! that becomes a mask: each stroke takes with it what looks alike around
//! it, up to the picture's edges.

use serde::{Deserialize, Serialize};

use super::soft::{Edges, Guide, smooth};

/// One pass of the brush. Places are fractions of the picture's size.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Stroke {
    /// It paints the front, or the back.
    pub front: bool,
    /// It reaches the edges of what it touches; else it is only itself.
    pub fit: bool,
    /// The brush's width, as a fraction of the picture's.
    pub size: f32,
    pub points: Vec<[f32; 2]>,
}

/// How the front of one picture is told from its back.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Choice {
    /// The user's choice is used, not only what was found.
    pub custom: bool,
    /// The strokes go over what was found, or over nothing.
    pub from_found: bool,
    pub strokes: Vec<Stroke>,
}

impl Default for Choice {
    fn default() -> Self {
        Self {
            custom: false,
            from_found: true,
            strokes: Vec::new(),
        }
    }
}

/// How far a stroke carries over what is all alike, as a fraction of the
/// picture's longest side; a change of colour uses it up sooner.
const CARRY: f32 = 0.14;

#[derive(Clone, Copy, PartialEq)]
struct Painted {
    front: bool,
    fit: bool,
}

/// The mask of `strokes` over `found` (nothing in front when `None`).
pub fn mask(guide: &Guide, found: Option<&[f32]>, strokes: &[Stroke]) -> Vec<f32> {
    let (w, h) = (guide.w, guide.h);
    let found = found.map_or_else(|| vec![0.0; w * h], <[f32]>::to_vec);
    if strokes.is_empty() {
        return found;
    }
    let painted = paint(w, h, strokes);
    // How far each point is from the front's strokes and from the back's:
    // the nearer one has it. What was found starts further than any stroke.
    let far = |side: bool| -> Vec<f32> {
        painted
            .iter()
            .zip(&found)
            .map(|(p, found)| match p {
                Some(p) if p.fit && p.front == side => 0.0,
                _ => CARRY * (2.0 - if side { *found } else { 1.0 - *found }),
            })
            .collect()
    };
    let (mut front, mut back) = (far(true), far(false));
    spread(guide, &mut front);
    spread(guide, &mut back);
    let hard: Vec<f32> = (0..w * h)
        .map(|i| {
            if let Some(p) = painted[i] {
                return f32::from(u8::from(p.front));
            }
            let is_front = front[i] < back[i];
            // Untouched, its edge stays as soft as it was found.
            if is_front == (found[i] > 0.5) {
                found[i]
            } else {
                f32::from(u8::from(is_front))
            }
        })
        .collect();
    let soft = Edges::new(guide, &hard, 2, 1.0e-3).fitted(guide);
    soft.iter()
        .zip(&painted)
        .map(|(v, p)| match p {
            Some(p) => f32::from(u8::from(p.front)),
            None => smooth(0.15, 0.85, *v),
        })
        .collect()
}

/// The strokes over the points they cover, the last ones on top.
fn paint(w: usize, h: usize, strokes: &[Stroke]) -> Vec<Option<Painted>> {
    let mut out = vec![None; w * h];
    for stroke in strokes {
        let r = (stroke.size * w as f32 / 2.0).max(0.8);
        let at = |p: &[f32; 2]| (p[0] * w as f32, p[1] * h as f32);
        let mut dot = |(x, y): (f32, f32)| {
            let range = |c: f32, n: usize| {
                let first = (c - r).floor().clamp(0.0, n as f32) as usize;
                first..((c + r).ceil().clamp(0.0, n as f32) as usize).max(first)
            };
            for row in range(y, h) {
                for column in range(x, w) {
                    let (dx, dy) = (column as f32 + 0.5 - x, row as f32 + 0.5 - y);
                    if dx * dx + dy * dy <= r * r {
                        out[row * w + column] = Some(Painted {
                            front: stroke.front,
                            fit: stroke.fit,
                        });
                    }
                }
            }
        };
        let mut last = None;
        for point in &stroke.points {
            let to = at(point);
            let from: (f32, f32) = last.unwrap_or(to);
            let steps = ((to.0 - from.0).hypot(to.1 - from.1) / (r * 0.5))
                .ceil()
                .clamp(1.0, 4096.0);
            for n in 1..=steps as usize {
                let t = n as f32 / steps;
                dot((from.0 + (to.0 - from.0) * t, from.1 + (to.1 - from.1) * t));
            }
            last = Some(to);
        }
    }
    out
}

/// Lets the distances in `far` travel over the picture: a step costs its
/// length and the change of colour it crosses.
fn spread(guide: &Guide, far: &mut [f32]) {
    // Grain and gradients cost nothing.
    const GRAIN: f32 = 0.012;
    let (w, h) = (guide.w as i32, guide.h as i32);
    let unit = 1.0 / guide.w.max(guide.h) as f32;
    let step = |far: &mut [f32], x: i32, y: i32, around: [(i32, i32, f32); 4]| {
        let i = (y * w + x) as usize;
        let here = guide.rgb[i];
        let mut best = far[i];
        for (dx, dy, length) in around {
            let (nx, ny) = (x + dx, y + dy);
            if nx < 0 || ny < 0 || nx >= w || ny >= h {
                continue;
            }
            let n = (ny * w + nx) as usize;
            if far[n] >= best {
                continue;
            }
            let there = guide.rgb[n];
            let change = here
                .iter()
                .zip(there)
                .map(|(a, b)| (a - b).abs())
                .fold(0.0, f32::max);
            best = best.min(far[n] + length * unit + (change - GRAIN).max(0.0));
        }
        far[i] = best;
    };
    const SLANT: f32 = std::f32::consts::SQRT_2;
    for _ in 0..3 {
        for y in 0..h {
            for x in 0..w {
                let before = [(-1, 0, 1.0), (-1, -1, SLANT), (0, -1, 1.0), (1, -1, SLANT)];
                step(far, x, y, before);
            }
        }
        for y in (0..h).rev() {
            for x in (0..w).rev() {
                let after = [(1, 0, 1.0), (1, 1, SLANT), (0, 1, 1.0), (-1, 1, SLANT)];
                step(far, x, y, after);
            }
        }
    }
}
