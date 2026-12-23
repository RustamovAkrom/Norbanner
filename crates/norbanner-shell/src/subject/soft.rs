//! Soft masks over a picture: made smaller or larger, and fitted to the
//! edges the picture itself has.

use crate::icons::IconImage;

/// Longest side of a picture as the masks see it. Fine enough for the edges
/// of a figure, whose last pixels `Edges` takes from the whole picture.
const LONG: usize = 640;

/// A picture made small, its colours from 0 to 1.
pub struct Guide {
    pub w: usize,
    pub h: usize,
    pub rgb: Vec<[f32; 3]>,
    pub light: Vec<f32>,
}

pub fn light([r, g, b]: [f32; 3]) -> f32 {
    0.299 * r + 0.587 * g + 0.114 * b
}

/// The size masks of a picture of `w`×`h` have.
pub fn size(w: usize, h: usize) -> (usize, usize) {
    let scale = (LONG as f32 / w.max(h) as f32).min(1.0);
    let side = |n: usize| ((n as f32 * scale).round() as usize).max(2);
    (side(w), side(h))
}

impl Guide {
    pub fn of(image: &IconImage) -> Self {
        let (iw, ih) = (image.width as usize, image.height as usize);
        let (w, h) = size(iw, ih);
        let mut rgb = Vec::with_capacity(w * h);
        for y in 0..h {
            let rows = y * ih / h..((y + 1) * ih / h).max(y * ih / h + 1);
            for x in 0..w {
                let columns = x * iw / w..((x + 1) * iw / w).max(x * iw / w + 1);
                let mut sum = [0_u32; 3];
                for row in rows.clone() {
                    let line = &image.bgra[(row * iw + columns.start) * 4..][..columns.len() * 4];
                    for px in line.as_chunks::<4>().0 {
                        sum[0] += u32::from(px[2]);
                        sum[1] += u32::from(px[1]);
                        sum[2] += u32::from(px[0]);
                    }
                }
                let count = (rows.len() * columns.len()) as f32 * 255.0;
                rgb.push(sum.map(|s| s as f32 / count));
            }
        }
        let light = rgb.iter().map(|c| light(*c)).collect();
        Self { w, h, rgb, light }
    }
}

/// Where point `v` of `to` falls among `from` points: the two around it, and
/// how far it is from the first.
pub fn place(v: usize, to: usize, from: usize) -> (usize, usize, f32) {
    let p = ((v as f32 + 0.5) * from as f32 / to as f32 - 0.5).clamp(0.0, from as f32 - 1.0);
    let first = p as usize;
    (first, (first + 1).min(from - 1), p - first as f32)
}

/// Smoothly between four points, two above two.
pub fn between([a, b, c, d]: [f32; 4], fx: f32, fy: f32) -> f32 {
    let (top, bottom) = (a + (b - a) * fx, c + (d - c) * fx);
    top + (bottom - top) * fy
}

/// `map`, of `w`×`h`, at another size.
pub fn resize(map: &[f32], (w, h): (usize, usize), (to_w, to_h): (usize, usize)) -> Vec<f32> {
    let columns: Vec<_> = (0..to_w).map(|x| place(x, to_w, w)).collect();
    let mut out = Vec::with_capacity(to_w * to_h);
    for y in 0..to_h {
        let (y0, y1, fy) = place(y, to_h, h);
        let (a, b) = (&map[y0 * w..][..w], &map[y1 * w..][..w]);
        out.extend(
            columns
                .iter()
                .map(|&(x0, x1, fx)| between([a[x0], a[x1], b[x0], b[x1]], fx, fy)),
        );
    }
    out
}

pub fn smooth(from: f32, to: f32, v: f32) -> f32 {
    let t = ((v - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The mean of the square of side `2r + 1` around each point.
fn blur(map: &[f32], w: usize, h: usize, r: usize) -> Vec<f32> {
    let mut across = vec![0.0; w * h];
    for (out, line) in across.chunks_exact_mut(w).zip(map.chunks_exact(w)) {
        let mut sum: f64 = line.iter().take(r).map(|v| f64::from(*v)).sum();
        for x in 0..w {
            if x + r < w {
                sum += f64::from(line[x + r]);
            }
            if x > r {
                sum -= f64::from(line[x - r - 1]);
            }
            let count = (x + r).min(w - 1) - x.saturating_sub(r) + 1;
            out[x] = (sum / count as f64) as f32;
        }
    }
    let mut sums = vec![0.0_f64; w];
    for line in across.chunks_exact(w).take(r) {
        for (s, v) in sums.iter_mut().zip(line) {
            *s += f64::from(*v);
        }
    }
    let mut out = vec![0.0; w * h];
    for y in 0..h {
        if y + r < h {
            for (s, v) in sums.iter_mut().zip(&across[(y + r) * w..][..w]) {
                *s += f64::from(*v);
            }
        }
        if y > r {
            for (s, v) in sums.iter_mut().zip(&across[(y - r - 1) * w..][..w]) {
                *s -= f64::from(*v);
            }
        }
        let count = ((y + r).min(h - 1) - y.saturating_sub(r) + 1) as f64;
        for (o, s) in out[y * w..][..w].iter_mut().zip(&sums) {
            *o = (*s / count) as f32;
        }
    }
    out
}

/// How a mask follows the light of its picture around each point (a guided
/// filter): `mask = slope × light + base`. True at any size of the picture,
/// so the edges come as sharp as the picture has them.
pub struct Edges {
    pub slope: Vec<f32>,
    pub base: Vec<f32>,
}

impl Edges {
    /// `reach`: how far around it looks. `least`: the smallest change of
    /// light that counts as an edge, squared.
    pub fn new(guide: &Guide, mask: &[f32], reach: usize, least: f32) -> Self {
        let (w, h) = (guide.w, guide.h);
        let mean = |map: &[f32]| blur(map, w, h, reach);
        let times =
            |a: &[f32], b: &[f32]| -> Vec<f32> { a.iter().zip(b).map(|(a, b)| a * b).collect() };
        let (light, of) = (mean(&guide.light), mean(mask));
        let both = mean(&times(&guide.light, mask));
        let square = mean(&times(&guide.light, &guide.light));
        let slope: Vec<f32> = (0..w * h)
            .map(|i| (both[i] - light[i] * of[i]) / (square[i] - light[i] * light[i] + least))
            .collect();
        let base: Vec<f32> = (0..w * h).map(|i| of[i] - slope[i] * light[i]).collect();
        Self {
            slope: mean(&slope),
            base: mean(&base),
        }
    }

    /// The mask fitted to the edges, at its own size.
    pub fn fitted(&self, guide: &Guide) -> Vec<f32> {
        self.slope
            .iter()
            .zip(&self.base)
            .zip(&guide.light)
            .map(|((a, b), l)| (a * l + b).clamp(0.0, 1.0))
            .collect()
    }
}
