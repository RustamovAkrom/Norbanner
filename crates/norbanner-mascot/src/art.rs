//! Her drawing: the pieces she is made of, each a list of curves, as
//! `scripts/mascot/export.mjs` packs them from the prototype.

use std::{collections::HashMap, sync::OnceLock};

/// One step of a path, in the piece's own units.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    Move([f64; 2]),
    Line([f64; 2]),
    Quad([[f64; 2]; 2]),
    Cubic([[f64; 2]; 3]),
    Close,
}

pub type Path = Vec<Step>;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Paint {
    Rgb([u8; 3]),
    /// One of the hair's, the eyes' or the tail's: which.
    Shade(Shade),
}

/// A gradient from top to bottom.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shade {
    Hair,
    Tips,
    Iris,
    Tail,
}

impl Shade {
    /// Where it starts and ends, and its colours on the way.
    #[must_use]
    pub fn stops(self) -> (f64, f64, &'static [(f32, u32)]) {
        match self {
            Shade::Hair => (
                90.0,
                390.0,
                &[
                    (0.0, 0x504d5a),
                    (0.5, 0x423f4b),
                    (0.85, 0x383440),
                    (1.0, 0x472a38),
                ],
            ),
            Shade::Tips => (
                330.0,
                424.0,
                &[(0.0, 0x3a2632), (0.45, 0x8d2a40), (1.0, 0xcf3f55)],
            ),
            Shade::Iris => (
                296.0,
                345.0,
                &[
                    (0.0, 0x5a0c1e),
                    (0.35, 0xb01c36),
                    (0.68, 0xe8354a),
                    (0.9, 0xff6f66),
                    (1.0, 0xffab8c),
                ],
            ),
            Shade::Tail => (300.0, 570.0, &[(0.0, 0x4a4853), (1.0, 0x3c3a45)]),
        }
    }
}

/// How a soft spot fades from its middle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Glow {
    Rgb([u8; 3]),
    Blush,
    /// Her shadow on the ground.
    Ground,
}

impl Glow {
    /// Colour and opacity on the way out from the middle (0) to the edge.
    #[must_use]
    pub fn stops(self) -> Vec<(f32, [u8; 3], f32)> {
        match self {
            Glow::Rgb(c) => vec![
                (0.0, c, 1.0),
                (0.45, c, 0.55),
                (0.75, c, 0.16),
                (1.0, c, 0.0),
            ],
            Glow::Blush => vec![
                (0.0, [255, 140, 138], 0.75),
                (0.5, [255, 160, 152], 0.4),
                (1.0, [255, 179, 170], 0.0),
            ],
            Glow::Ground => vec![
                (0.0, [20, 8, 28], 0.5),
                (0.6, [20, 8, 28], 0.22),
                (1.0, [20, 8, 28], 0.0),
            ],
        }
    }
}

#[derive(Clone, Debug)]
pub enum Shape {
    Fill {
        path: Path,
        paint: Paint,
        /// Where the path covers itself, it is empty.
        even_odd: bool,
    },
    Stroke {
        path: Path,
        color: [u8; 3],
        width: f64,
        dash: Vec<f64>,
    },
    Glow {
        at: [f64; 2],
        rx: f64,
        ry: f64,
        glow: Glow,
    },
}

#[derive(Clone, Debug)]
pub struct Item {
    pub shape: Shape,
    pub opacity: f64,
    /// Which of the piece's `clips` holds it in.
    pub clip: Option<usize>,
}

/// One piece of her.
#[derive(Clone, Debug)]
pub struct Piece {
    pub name: String,
    /// Not a part of her but a sign beside her (a heart, a note).
    pub sign: bool,
    /// What is left of it, if it is bitten.
    pub cut: Option<Path>,
    pub clips: Vec<Path>,
    pub items: Vec<Item>,
    /// Left, top, right, bottom, without the borders.
    pub bounds: [f64; 4],
}

/// All her pieces.
pub struct Art {
    pub pieces: Vec<Piece>,
    names: HashMap<String, usize>,
}

struct Reader(&'static [u8]);

impl Reader {
    fn take<const N: usize>(&mut self) -> Option<[u8; N]> {
        let (head, rest) = self.0.split_first_chunk::<N>()?;
        self.0 = rest;
        Some(*head)
    }

    fn u8(&mut self) -> Option<u8> {
        self.take::<1>().map(|[b]| b)
    }

    fn u16(&mut self) -> Option<usize> {
        self.take().map(|b| u16::from_le_bytes(b).into())
    }

    fn f32(&mut self) -> Option<f64> {
        self.take().map(|b| f32::from_le_bytes(b).into())
    }

    fn point(&mut self) -> Option<[f64; 2]> {
        let mut one = || Some(f64::from(i16::from_le_bytes(self.take()?)) / 32.0);
        Some([one()?, one()?])
    }

    fn path(&mut self) -> Option<Path> {
        let n = self.u16()?;
        let (verbs, rest) = self.0.split_at_checked(n)?;
        self.0 = rest;
        verbs
            .iter()
            .map(|verb| {
                Some(match verb {
                    0 => Step::Move(self.point()?),
                    1 => Step::Line(self.point()?),
                    2 => Step::Quad([self.point()?, self.point()?]),
                    3 => Step::Cubic([self.point()?, self.point()?, self.point()?]),
                    _ => Step::Close,
                })
            })
            .collect()
    }

    fn item(&mut self) -> Option<Item> {
        let kind = self.u8()?;
        let clip = usize::from(self.u8()?).checked_sub(1);
        let opacity = self.f32()?;
        let [tag, rgb @ ..] = self.take::<4>()?;
        let shape = if kind == 3 {
            Shape::Glow {
                glow: match tag {
                    5 => Glow::Blush,
                    6 => Glow::Ground,
                    _ => Glow::Rgb(rgb),
                },
                at: [self.f32()?, self.f32()?],
                rx: self.f32()?,
                ry: self.f32()?,
            }
        } else if kind == 2 {
            Shape::Stroke {
                color: rgb,
                width: self.f32()?,
                dash: (0..self.u8()?).map(|_| self.f32()).collect::<Option<_>>()?,
                path: self.path()?,
            }
        } else {
            Shape::Fill {
                paint: match tag {
                    1 => Paint::Shade(Shade::Hair),
                    2 => Paint::Shade(Shade::Tips),
                    3 => Paint::Shade(Shade::Iris),
                    4 => Paint::Shade(Shade::Tail),
                    _ => Paint::Rgb(rgb),
                },
                even_odd: kind == 1,
                path: self.path()?,
            }
        };
        Some(Item {
            shape,
            opacity,
            clip,
        })
    }

    fn piece(&mut self) -> Option<Piece> {
        let n = self.u8()?.into();
        let (name, rest) = self.0.split_at_checked(n)?;
        self.0 = rest;
        let sign = self.u8()? != 0;
        let cut = if self.u8()? != 0 {
            Some(self.path()?)
        } else {
            None
        };
        let clips = (0..self.u8()?)
            .map(|_| self.path())
            .collect::<Option<Vec<_>>>()?;
        let items = (0..self.u16()?)
            .map(|_| self.item())
            .collect::<Option<Vec<_>>>()?;
        let bounds = bounds(&items, cut.as_ref());
        Some(Piece {
            name: String::from_utf8_lossy(name).into_owned(),
            sign,
            cut,
            clips,
            items,
            bounds,
        })
    }
}

/// The points a path goes through or toward.
pub fn points(path: &[Step]) -> impl Iterator<Item = [f64; 2]> + '_ {
    path.iter().flat_map(|step| {
        let (all, n) = match step {
            Step::Move(p) | Step::Line(p) => ([*p, *p, *p], 1),
            Step::Quad([a, b]) => ([*a, *b, *b], 2),
            Step::Cubic(all) => (*all, 3),
            Step::Close => ([[0.0; 2]; 3], 0),
        };
        all.into_iter().take(n)
    })
}

/// The box around what is not held in by a clip (the rest is inside it).
fn bounds(items: &[Item], cut: Option<&Path>) -> [f64; 4] {
    let mut b = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
    let mut add = |[x, y]: [f64; 2]| {
        b = [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)];
    };
    for item in items.iter().filter(|i| i.clip.is_none()) {
        match &item.shape {
            Shape::Fill { path, .. } => points(path).for_each(&mut add),
            Shape::Stroke { path, width, .. } => points(path).for_each(|[x, y]| {
                add([x - width / 2.0, y - width / 2.0]);
                add([x + width / 2.0, y + width / 2.0]);
            }),
            Shape::Glow { at, rx, ry, .. } => {
                add([at[0] - rx, at[1] - ry]);
                add([at[0] + rx, at[1] + ry]);
            }
        }
    }
    if let Some(cut) = cut {
        let top = points(cut).map(|p| p[1]).fold(f64::MAX, f64::min);
        b[1] = b[1].max(top);
    }
    b
}

impl Art {
    /// Her drawing, read once.
    #[must_use]
    pub fn get() -> &'static Art {
        static ART: OnceLock<Art> = OnceLock::new();
        ART.get_or_init(|| {
            let mut reader = Reader(include_bytes!("../art/mascot.bin"));
            // Written with this file: a test reads it whole.
            let n = reader.u16().unwrap_or(0);
            let pieces: Vec<Piece> = (0..n).map_while(|_| reader.piece()).collect();
            let names = pieces
                .iter()
                .enumerate()
                .map(|(i, p)| (p.name.clone(), i))
                .collect();
            Art { pieces, names }
        })
    }

    #[must_use]
    pub fn find(&self, name: &str) -> Option<usize> {
        self.names.get(name).copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_whole_drawing_is_read() {
        let art = Art::get();
        assert_eq!(art.pieces.len(), 127);
        for piece in &art.pieces {
            assert!(!piece.items.is_empty(), "{}", piece.name);
            let [l, t, r, b] = piece.bounds;
            assert!(l < r && t < b, "{}", piece.name);
            for item in &piece.items {
                assert!(item.clip.is_none_or(|c| c < piece.clips.len()));
            }
        }
        assert!(art.find("cara").is_some() && art.find("nobody").is_none());
    }
}
