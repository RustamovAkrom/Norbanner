//! Turns what she looks like into triangles over the pictures of her pieces:
//! each piece is a grid whose corners the pose has moved.

use crate::{
    art::{Art, Piece},
    rig::{Draw, Pass, Stage},
};

/// A corner of a triangle.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vertex {
    /// In her own units.
    pub at: [f32; 2],
    /// In the piece's picture, 0–1.
    pub uv: [f32; 2],
    /// In the mask's picture.
    pub mask: [f32; 2],
    pub alpha: f32,
    /// How far above where nothing shows.
    pub floor: f32,
}

/// One piece's triangles.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Call {
    pub piece: usize,
    pub pass: Pass,
    /// The piece whose picture hides the rest, and whether it is what falls
    /// outside that shows.
    pub mask: Option<(usize, bool)>,
    pub first: u32,
    pub count: u32,
}

/// Everything to draw, from back to front.
#[derive(Clone, Debug, Default)]
pub struct Frame {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u16>,
    pub calls: Vec<Call>,
}

/// How much the white border and the dark contour add around a piece.
#[must_use]
pub fn border(piece: &Piece, pass: Pass) -> f64 {
    match pass {
        Pass::White if piece.sign => 9.0,
        Pass::White => 21.0,
        Pass::Dark => 7.5,
        Pass::Whole => 0.0,
    }
}

/// The box a piece's picture covers: left, top, width, height.
#[must_use]
pub fn picture_box(piece: &Piece, pass: Pass) -> [f64; 4] {
    let more = border(piece, pass) / 2.0 + 2.5;
    let [l, t, r, b] = piece.bounds;
    [l - more, t - more, r - l + 2.0 * more, b - t + 2.0 * more]
}

/// How far apart the corners are: closer on what bends most.
fn spacing(piece: &str) -> f64 {
    if piece.starts_with("brazo2") || piece == "manga" {
        4.0
    } else if piece.starts_with("pierna") {
        7.0
    } else if piece.starts_with("iris") || piece.starts_with("sombra") {
        6.0
    } else if piece.starts_with("falda") || piece == "cara" {
        12.0
    } else {
        15.0
    }
}

/// Beyond the picture's edge there is nothing: no need of more.
fn near(v: f64) -> f32 {
    v.clamp(-4.0, 5.0) as f32
}

impl Stage for Frame {
    fn draw(&mut self, draw: Draw) {
        let art = Art::get();
        let Some(id) = art.find(draw.piece) else {
            debug_assert!(false, "no piece called {}", draw.piece);
            return;
        };
        let piece = &art.pieces[id];
        let [l, t, w, h] = picture_box(piece, draw.pass);
        let (nx, ny) = if draw.warp.is_none() && draw.mask.is_none() {
            (1, 1)
        } else {
            let step = spacing(draw.piece);
            let cells = |size: f64| (size / step).ceil().clamp(1.0, 60.0) as usize;
            (cells(w), cells(h))
        };
        let mask = draw.mask.and_then(|mask| {
            let id = art.find(mask.piece)?;
            Some((mask, id, picture_box(&art.pieces[id], Pass::Whole)))
        });
        let corners = (nx + 1) * (ny + 1);
        // Indices are small: a frame that outgrew them would lose a piece.
        let start = self.vertices.len();
        let Ok(base) = u16::try_from(start + corners).map(|_| start as u16) else {
            debug_assert!(false, "too many corners");
            return;
        };
        for j in 0..=ny {
            for i in 0..=nx {
                let uv = [i as f64 / nx as f64, j as f64 / ny as f64];
                let p = [l + uv[0] * w, t + uv[1] * h];
                let at = draw.mat.at(draw.warp.map_or(p, |warp| warp(p)));
                let hidden = mask.as_ref().map_or([0.0; 2], |(mask, _, b)| {
                    let q = (mask.undo)(mask.mat.back(at));
                    [near((q[0] - b[0]) / b[2]), near((q[1] - b[1]) / b[3])]
                });
                self.vertices.push(Vertex {
                    at: [at[0] as f32, at[1] as f32],
                    uv: [uv[0] as f32, uv[1] as f32],
                    mask: hidden,
                    alpha: draw.alpha as f32,
                    floor: draw.floor.map_or(1000.0, |f| (f - at[1]) as f32),
                });
            }
        }
        let first = self.indices.len() as u32;
        let row = (nx + 1) as u16;
        for j in 0..ny as u16 {
            for i in 0..nx as u16 {
                let a = base + j * row + i;
                self.indices
                    .extend([a, a + 1, a + row, a + 1, a + row + 1, a + row]);
            }
        }
        self.calls.push(Call {
            piece: id,
            pass: draw.pass,
            mask: mask.map(|(mask, id, _)| (id, mask.outside)),
            first,
            count: (nx * ny * 6) as u32,
        });
    }
}
