//! What stands out in a picture (a person, an animal, a building), cut out
//! of it, so something can be drawn behind it: the widgets in depth.
//!
//! A small neural network (U²-Net's light version, `assets/models`) runs on
//! this computer. It takes a few seconds, once for each wallpaper: what it
//! finds is kept on disk. The user can choose the front instead, painting
//! over the picture (`Choice`).

mod choice;
mod kept;
mod net;
mod soft;

use std::sync::{Mutex, PoisonError};

pub use choice::{Choice, Stroke};
use kept::Key;
use soft::{Edges, Guide, between, place, smooth};

use crate::icons::IconImage;

static MODEL: &[u8] = include_bytes!("../../../../assets/models/u2netp.onnx");

/// The network sees pictures of this side.
const SIDE: usize = 320;

/// A part of a picture, in its pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Part {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

/// Where a picture's subject is. Only a small mask is kept: the cut out
/// picture can be as large as the screen, and goes once it is on the
/// graphics card.
#[derive(Debug)]
pub struct Subject {
    pub width: u32,
    pub height: u32,
    /// The part of the picture it is in.
    pub part: Part,
    /// 255 on the subject, 0 off it, `columns` a row.
    mask: Vec<u8>,
    columns: usize,
    rows: usize,
    /// That part cut out, until it is taken.
    cut: Mutex<Option<IconImage>>,
}

/// What the user chose for `image` on screen `screen` (0 = main); by default,
/// what was chosen for it on the main one, or what is found in it.
#[must_use]
pub fn choice(image: &IconImage, screen: u32) -> Choice {
    if whole(image) {
        kept::choice(Key::of(&Guide::of(image)), screen)
    } else {
        Choice::default()
    }
}

/// The name (with no extension) of the file that choice is in, if the user
/// made one. Another screen's is in a folder with its number: `1/name`.
#[must_use]
pub fn choice_name(image: &IconImage, screen: u32) -> Option<String> {
    whole(image)
        .then(|| kept::choice_name(Key::of(&Guide::of(image)), screen))
        .flatten()
}

/// Keeps it for the next time `image` is that screen's wallpaper.
pub fn keep_choice(image: &IconImage, choice: &Choice, screen: u32) -> std::io::Result<()> {
    if whole(image) {
        kept::keep_choice(Key::of(&Guide::of(image)), choice, screen)
    } else {
        Ok(())
    }
}

fn whole(image: &IconImage) -> bool {
    let (w, h) = (image.width as usize, image.height as usize);
    w >= 2 && h >= 2 && image.bgra.len() >= w * h * 4
}

impl Subject {
    /// The front of `image`, found or chosen. `None` when nothing stands
    /// out, or nearly everything does: there would be no depth to show.
    #[must_use]
    pub fn of(image: &IconImage, choice: &Choice) -> Option<Self> {
        if !whole(image) {
            return None;
        }
        let guide = Guide::of(image);
        let found = if choice.custom && !choice.from_found {
            None
        } else {
            found(image, &guide)
        };
        let mask = if choice.custom {
            choice::mask(&guide, found.as_deref(), &choice.strokes)
        } else {
            found?
        };
        let subject = Self::from_mask(image, &guide, &mask)?;
        let cut = subject.cut(image, &guide);
        *subject.cut.lock().unwrap_or_else(PoisonError::into_inner) = cut;
        Some(subject)
    }

    fn from_mask(image: &IconImage, guide: &Guide, mask: &[f32]) -> Option<Self> {
        let mask: Vec<u8> = mask.iter().map(|v| (v * 255.0).round() as u8).collect();
        let size = (image.width, image.height);
        Self::new(size, mask, (guide.w, guide.h))
    }

    fn new(
        (width, height): (u32, u32),
        mask: Vec<u8>,
        (columns, rows): (usize, usize),
    ) -> Option<Self> {
        // The edges are looked for a little around it.
        const AROUND: usize = 5;
        let on = |i: usize| mask[i] > 2;
        let row = |y: usize| (0..columns).any(|x| on(y * columns + x));
        let column = |x: usize| (0..rows).any(|y| on(y * columns + x));
        let span = |first: usize, last: usize, of: usize, size: u32| {
            let scale = f64::from(size) / of as f64;
            let from = (first.saturating_sub(AROUND) as f64 * scale).floor() as u32;
            let to = ((last + 1 + AROUND).min(of) as f64 * scale).ceil() as u32;
            (from, to.min(size) - from)
        };
        let (x, w) = span(
            (0..columns).find(|x| column(*x))?,
            (0..columns).rfind(|x| column(*x))?,
            columns,
            width,
        );
        let (y, h) = span(
            (0..rows).find(|y| row(*y))?,
            (0..rows).rfind(|y| row(*y))?,
            rows,
            height,
        );
        Some(Self {
            width,
            height,
            part: Part {
                x,
                y,
                width: w,
                height: h,
            },
            mask,
            columns,
            rows,
            cut: Mutex::new(None),
        })
    }

    /// Its part of `image`, the one it was found in, with everything but the
    /// subject see-through (premultiplied).
    #[must_use]
    pub fn cut_out(&self, image: &IconImage) -> Option<IconImage> {
        if (image.width, image.height) != (self.width, self.height) || !whole(image) {
            return None;
        }
        let ready = self
            .cut
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        ready.or_else(|| self.cut(image, &Guide::of(image)))
    }

    fn cut(&self, image: &IconImage, guide: &Guide) -> Option<IconImage> {
        if (guide.w, guide.h) != (self.columns, self.rows) {
            return None;
        }
        let mask: Vec<f32> = self.mask.iter().map(|v| f32::from(*v) / 255.0).collect();
        let edges = Edges::new(guide, &mask, 2, 4.0e-4);
        let (iw, ih) = (self.width as usize, self.height as usize);
        let Part {
            x,
            y,
            width,
            height,
        } = self.part;
        let columns: Vec<_> = (x..x + width)
            .map(|x| place(x as usize, iw, guide.w))
            .collect();
        let line = width as usize * 4;
        let mut bgra = vec![0; line * height as usize];
        for (to, row) in bgra.chunks_exact_mut(line).zip(y as usize..) {
            let from = &image.bgra[(row * iw + x as usize) * 4..][..line];
            let (y0, y1, fy) = place(row, ih, guide.h);
            let (top, bottom) = (y0 * guide.w, y1 * guide.w);
            for ((to, from), &(x0, x1, fx)) in to
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
                .zip(from.as_chunks::<4>().0)
                .zip(&columns)
            {
                let at = [top + x0, top + x1, bottom + x0, bottom + x1];
                // Far from its edges, which is nearly everywhere.
                let near = at.map(|i| mask[i]);
                let flat = at.iter().all(|i| edges.slope[*i].abs() < 1.0e-3);
                if flat && near == [0.0; 4] {
                    continue;
                }
                if flat && near == [1.0; 4] {
                    *to = [from[0], from[1], from[2], 255];
                    continue;
                }
                let light = soft::light([from[2], from[1], from[0]].map(|c| f32::from(c) / 255.0));
                let slope = between(at.map(|i| edges.slope[i]), fx, fy);
                let base = between(at.map(|i| edges.base[i]), fx, fy);
                let k = smooth(0.04, 0.96, slope * light + base);
                for (to, from) in to.iter_mut().zip([from[0], from[1], from[2], 255]) {
                    *to = (f32::from(from) * k).round() as u8;
                }
            }
        }
        Some(IconImage {
            width,
            height,
            bgra,
        })
    }

    /// Whether the subject is at pixel `(x, y)` of the picture.
    #[must_use]
    pub fn is_at(&self, x: usize, y: usize) -> bool {
        let (w, h) = (self.width as usize, self.height as usize);
        if x >= w || y >= h {
            return false;
        }
        self.mask[(y * self.rows / h) * self.columns + x * self.columns / w] > 96
    }

    /// One from its shape, both ways from 0 to 1 (for tests).
    #[must_use]
    pub fn from_shape(width: u32, height: u32, inside: impl Fn(f32, f32) -> bool) -> Option<Self> {
        let (w, h) = soft::size(width as usize, height as usize);
        let along = |n: usize, of: usize| (n as f32 + 0.5) / of as f32;
        let mask = (0..w * h)
            .map(|n| u8::from(inside(along(n % w, w), along(n / w, h))) * 255)
            .collect();
        Self::new((width, height), mask, (w, h))
    }
}

/// The mask of what stands out in `image`, from disk or looked for now.
fn found(image: &IconImage, guide: &Guide) -> Option<Vec<f32>> {
    let key = Key::of(guide);
    if let Some(kept) = kept::found(key, (guide.w, guide.h)) {
        return kept;
    }
    let mask = look(image, guide)?;
    kept::keep_found(key, mask.as_deref(), (guide.w, guide.h));
    mask
}

/// Looks for it: first in the whole picture, then only around what it found,
/// which the network then sees larger. `None` when it cannot run.
#[allow(clippy::option_option)]
fn look(image: &IconImage, guide: &Guide) -> Option<Option<Vec<f32>>> {
    let all = Part {
        x: 0,
        y: 0,
        width: image.width,
        height: image.height,
    };
    let run = |part: Part| {
        let mask = net::run(MODEL, shrink(image, part), SIDE);
        if mask.is_none() {
            crate::log::line("could not look for the wallpaper's subject");
        }
        mask
    };
    let Some(first) = stretch(&run(all)?) else {
        return Some(None);
    };
    let size = (guide.w, guide.h);
    let mut mask = soft::resize(&first, (SIDE, SIDE), size);
    if let Some(part) = around(&mask, size, all)
        && let Some(closer) = run(part).and_then(|mask| stretch(&mask))
    {
        closer_look(&mut mask, size, all, part, &closer);
    }
    let fitted = Edges::new(guide, &mask, 6, 1.0e-3).fitted(guide);
    Some(Some(
        fitted.into_iter().map(|v| smooth(0.2, 0.8, v)).collect(),
    ))
}

/// The part of the picture around its subject, with some room; `None` when
/// that is most of it already.
fn around(mask: &[f32], (w, h): (usize, usize), all: Part) -> Option<Part> {
    let mask = mask
        .iter()
        .map(|v| (v * 255.0) as u8)
        .map(|v| if v > 76 { v } else { 0 });
    let part = Subject::new((all.width, all.height), mask.collect(), (w, h))?.part;
    let room = part.width.max(part.height) / 8;
    let (x, y) = (part.x.saturating_sub(room), part.y.saturating_sub(room));
    let part = Part {
        x,
        y,
        width: (part.x + part.width + room).min(all.width) - x,
        height: (part.y + part.height + room).min(all.height) - y,
    };
    let share = |p: Part| f64::from(p.width) * f64::from(p.height);
    (share(part) < share(all) * 0.65).then_some(part)
}

/// Takes the closer look at `part` in, if it is of the same thing.
fn closer_look(mask: &mut [f32], (w, h): (usize, usize), all: Part, part: Part, closer: &[f32]) {
    let span = |first: u32, size: u32, of: u32, n: usize| {
        let scale = n as f64 / f64::from(of);
        let from = (f64::from(first) * scale).round() as usize;
        let to = (f64::from(first + size) * scale).round() as usize;
        from..to.min(n)
    };
    let columns = span(part.x, part.width, all.width, w);
    let rows = span(part.y, part.height, all.height, h);
    let size = (columns.len(), rows.len());
    if size.0 < 2 || size.1 < 2 {
        return;
    }
    let closer = soft::resize(closer, (SIDE, SIDE), size);
    let (mut both, mut either) = (0.0, 0.0);
    for (line, y) in closer.chunks_exact(size.0).zip(rows.clone()) {
        for (new, old) in line.iter().zip(&mask[y * w..][columns.clone()]) {
            both += new.min(*old);
            either += new.max(*old);
        }
    }
    if both < either * 0.6 {
        return;
    }
    for (line, y) in closer.chunks_exact(size.0).zip(rows) {
        mask[y * w..][columns.clone()].copy_from_slice(line);
    }
}

/// A part of the picture at the network's size, as it was taught to see them: each
/// colour on its own plane, red first, centred on the usual photograph's.
fn shrink(image: &IconImage, part: Part) -> Vec<f32> {
    let across = image.width as usize;
    let (left, top) = (part.x as usize, part.y as usize);
    let (w, h) = (part.width as usize, part.height as usize);
    let mut out = vec![0.0; SIDE * SIDE * 3];
    let mut brightest = 1.0_f32;
    for y in 0..SIDE {
        let rows = y * h / SIDE..((y + 1) * h / SIDE).max(y * h / SIDE + 1);
        for x in 0..SIDE {
            let columns = x * w / SIDE..((x + 1) * w / SIDE).max(x * w / SIDE + 1);
            let count = (rows.len() * columns.len()) as f32;
            let mut sum = [0.0_f32; 3];
            for row in rows.clone() {
                for column in columns.clone() {
                    let px = &image.bgra[((top + row) * across + left + column) * 4..][..3];
                    for (s, c) in sum.iter_mut().zip(px.iter().rev()) {
                        *s += f32::from(*c);
                    }
                }
            }
            for (plane, s) in sum.iter().enumerate() {
                let v = s / count;
                brightest = brightest.max(v);
                out[plane * SIDE * SIDE + y * SIDE + x] = v;
            }
        }
    }
    for (plane, (mean, spread)) in [(0.485, 0.229), (0.456, 0.224), (0.406, 0.225)]
        .into_iter()
        .enumerate()
    {
        for v in &mut out[plane * SIDE * SIDE..][..SIDE * SIDE] {
            *v = (*v / brightest - mean) / spread;
        }
    }
    out
}

/// The mask from 0 to 1 with firmer edges, if there is a subject in it.
fn stretch(mask: &[f32]) -> Option<Vec<f32>> {
    if mask.len() < SIDE * SIDE {
        return None;
    }
    let mask = &mask[..SIDE * SIDE];
    let low = mask.iter().copied().fold(f32::INFINITY, f32::min);
    let high = mask.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    // Nowhere is it sure of a subject.
    if !(high > 0.5 && high - low > 0.25) {
        return None;
    }
    let out: Vec<f32> = mask
        .iter()
        .map(|v| {
            let t = (((v - low) / (high - low) - 0.1) / 0.8).clamp(0.0, 1.0);
            t * t * (3.0 - 2.0 * t)
        })
        .collect();
    let share = out.iter().sum::<f32>() / out.len() as f32;
    (0.005..0.85).contains(&share).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mask_without_a_subject_is_none() {
        assert!(stretch(&vec![0.01; SIDE * SIDE]).is_none());
        // Everything is the subject: nothing could go behind it.
        let mut full = vec![1.0; SIDE * SIDE];
        full[0] = 0.0;
        assert!(stretch(&full).is_none());
    }

    fn flat(width: u32, height: u32, colour: impl Fn(u32, u32) -> [u8; 3]) -> IconImage {
        let mut bgra = Vec::new();
        for y in 0..height {
            for x in 0..width {
                let [r, g, b] = colour(x, y);
                bgra.extend([b, g, r, 255]);
            }
        }
        IconImage {
            width,
            height,
            bgra,
        }
    }

    #[test]
    fn only_the_subjects_part_is_cut_out() {
        let mut mask = vec![0.0; SIDE * SIDE];
        for row in mask.as_chunks_mut::<SIDE>().0 {
            row[SIDE / 2..].fill(1.0);
        }
        assert!(stretch(&mask).is_some(), "half of it is the subject");
        let Some(subject) = Subject::from_shape(1000, 100, |x, _| x > 0.5) else {
            panic!("no subject");
        };
        assert!(!subject.is_at(10, 50) && subject.is_at(990, 50));
        assert!(!subject.is_at(1000, 50), "outside the picture");
        let part = subject.part;
        assert!((480..500).contains(&part.x) && part.x + part.width == 1000);
        assert_eq!((part.y, part.height), (0, 100));
        let white = flat(1000, 100, |_, _| [255; 3]);
        let Some(cut) = subject.cut_out(&white) else {
            panic!("no picture");
        };
        assert_eq!((cut.width, cut.height), (part.width, part.height));
        let line = cut.width as usize * 4;
        assert_eq!(cut.bgra[50 * line..][..4], [0; 4]);
        assert_eq!(cut.bgra[51 * line - 4..][..4], [255; 4]);
        // Another picture than the one it was found in.
        let other = IconImage { width: 10, ..white };
        assert!(subject.cut_out(&other).is_none());
        assert!(Subject::from_shape(100, 100, |_, _| false).is_none());
    }

    #[test]
    fn a_stroke_takes_what_it_touches_up_to_its_edges() {
        // Two boxes on grey.
        let boxes = flat(640, 360, |x, y| match (x, y) {
            (100..200, 100..260) => [220, 60, 40],
            (400..500, 100..260) => [40, 90, 220],
            _ => [120, 120, 120],
        });
        let guide = Guide::of(&boxes);
        let stroke = |front, fit, points: &[[f32; 2]]| Stroke {
            front,
            fit,
            size: 0.02,
            points: points.to_vec(),
        };
        let at = |mask: &[f32], x: usize, y: usize| mask[y * guide.w + x];
        let red = stroke(true, true, &[[0.2, 0.4], [0.26, 0.6]]);
        // Over nothing: the whole box it touches, and no more.
        let mask = choice::mask(&guide, None, std::slice::from_ref(&red));
        for (x, y) in [(104, 104), (150, 180), (195, 255)] {
            assert!(at(&mask, x, y) > 0.9, "{x} {y}: {}", at(&mask, x, y));
        }
        for (x, y) in [(90, 180), (150, 90), (210, 255), (450, 180)] {
            assert!(at(&mask, x, y) < 0.1, "{x} {y}: {}", at(&mask, x, y));
        }
        // Not fitted, only where it went.
        let exact = Stroke { fit: false, ..red };
        let mask = choice::mask(&guide, None, std::slice::from_ref(&exact));
        assert!(at(&mask, 130, 145) > 0.9 && at(&mask, 104, 250) < 0.1);
        // Taken off what was found, and the rest of it stays.
        let found: Vec<f32> = guide
            .rgb
            .iter()
            .map(|c| f32::from(u8::from((c[0] - c[1]).abs() > 0.1)))
            .collect();
        let off = stroke(false, true, &[[0.7, 0.5]]);
        let mask = choice::mask(&guide, Some(&found), &[off]);
        assert!(at(&mask, 450, 180) < 0.1 && at(&mask, 405, 105) < 0.1);
        assert!(at(&mask, 150, 180) > 0.9);
        // The last stroke wins; without any, all is as found.
        let back = Stroke {
            front: false,
            ..exact.clone()
        };
        let mask = choice::mask(&guide, None, &[exact, back]);
        assert!(at(&mask, 130, 145) < 0.1);
        assert_eq!(choice::mask(&guide, Some(&found), &[]), found);
    }

    /// The network works: a bright disc on black is found where it is.
    #[test]
    #[ignore = "runs the network (slow without optimizations)"]
    fn finds_a_disc() {
        let image = flat(640, 360, |x, y| {
            let (dx, dy) = (x as i32 - 320, y as i32 - 180);
            if dx * dx + dy * dy < 90 * 90 {
                [250, 120, 60]
            } else {
                [12, 14, 20]
            }
        });
        let guide = Guide::of(&image);
        let began = std::time::Instant::now();
        let mask = look(&image, &guide).flatten();
        println!("{:?}", began.elapsed());
        assert!(mask.is_some(), "a subject");
        let Some(mask) = mask else { return };
        let at = |x: usize, y: usize| mask[y * guide.w + x];
        assert!(at(320, 180) > 0.9 && at(320, 100) > 0.8, "{}", at(320, 100));
        assert!(at(20, 20) < 0.1 && at(320, 80) < 0.2, "{}", at(320, 80));
    }
}
