//! Cropping the empty margins of pictures.

/// Crops the transparent margins of `frames`, each `width` by `height`
/// premultiplied BGRA pixels, and makes them one square around the centre of
/// what any of them shows: with `cover` the longer side is cropped, else the
/// shorter one is padded with transparency. Gives the new width and height
/// with the frames. Frames with nothing to show, or not all of that size, are
/// left as they are.
#[must_use]
pub fn squared(
    width: u32,
    height: u32,
    frames: Vec<Vec<u8>>,
    cover: bool,
) -> (u32, u32, Vec<Vec<u8>>) {
    let (w, h) = (width as usize, height as usize);
    let size = w.checked_mul(h).and_then(|pixels| pixels.checked_mul(4));
    if frames.iter().any(|bgra| Some(bgra.len()) != size) {
        return (width, height, frames);
    }
    let alpha = |x: usize, y: usize| {
        frames
            .iter()
            .map(|bgra| bgra[(y * w + x) * 4 + 3])
            .max()
            .unwrap_or(0)
    };
    let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0, 0);
    for y in 0..h {
        for x in 0..w {
            if alpha(x, y) > 24 {
                x0 = x0.min(x);
                y0 = y0.min(y);
                x1 = x1.max(x);
                y1 = y1.max(y);
            }
        }
    }
    if x0 > x1 || y0 > y1 {
        return (width, height, frames);
    }
    let (cw, ch) = (x1 - x0 + 1, y1 - y0 + 1);
    let side = if cover { cw.min(ch) } else { cw.max(ch) };
    // What is copied, and where it lands in the square.
    let (nw, nh) = (cw.min(side), ch.min(side));
    let (from_x, from_y) = (x0 + (cw - nw) / 2, y0 + (ch - nh) / 2);
    let (to_x, to_y) = ((side - nw) / 2, (side - nh) / 2);
    let frames = frames
        .into_iter()
        .map(|from| {
            let mut bgra = vec![0u8; side * side * 4];
            for row in 0..nh {
                let at = ((from_y + row) * w + from_x) * 4;
                let to = ((to_y + row) * side + to_x) * 4;
                bgra[to..to + nw * 4].copy_from_slice(&from[at..at + nw * 4]);
            }
            bgra
        })
        .collect();
    (side as u32, side as u32, frames)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(width: usize, height: usize, opaque: &[(usize, usize)]) -> Vec<u8> {
        let mut bgra = vec![0u8; width * height * 4];
        for &(x, y) in opaque {
            bgra[(y * width + x) * 4..][..4].copy_from_slice(&[255; 4]);
        }
        bgra
    }

    fn opaque(width: usize, bgra: &[u8]) -> Vec<(usize, usize)> {
        bgra.chunks(4)
            .enumerate()
            .filter(|(_, pixel)| pixel[3] > 0)
            .map(|(i, _)| (i % width, i / width))
            .collect()
    }

    #[test]
    fn the_crop_keeps_what_any_frame_shows() {
        let frames = vec![frame(8, 8, &[(2, 2)]), frame(8, 8, &[(5, 3)])];
        let (width, height, cropped) = squared(8, 8, frames, false);
        assert_eq!((width, height), (4, 4));
        assert_eq!(opaque(4, &cropped[0]), [(0, 1)]);
        assert_eq!(opaque(4, &cropped[1]), [(3, 2)]);
    }

    #[test]
    fn a_picture_fills_its_square_or_shows_whole() {
        let all: Vec<_> = (0..4).flat_map(|y| (0..8).map(move |x| (x, y))).collect();
        let mut wide = frame(8, 4, &all);
        for x in 0..8 {
            wide[x * 4] = x as u8;
        }
        let (width, height, filled) = squared(8, 4, vec![wide.clone()], true);
        assert_eq!((width, height), (4, 4));
        assert_eq!(opaque(4, &filled[0]).len(), 16);
        // The middle of it: columns 2 to 5.
        assert_eq!((filled[0][0], filled[0][3 * 4]), (2, 5));
        let (width, height, whole) = squared(8, 4, vec![wide], false);
        assert_eq!((width, height), (8, 8));
        let shown = opaque(8, &whole[0]);
        assert_eq!((shown.len(), shown[0], shown[31]), (32, (0, 2), (7, 5)));
    }

    #[test]
    fn every_cropped_frame_has_the_same_size() {
        let frames = vec![
            frame(6, 4, &[(1, 1)]),
            frame(6, 4, &[]),
            frame(6, 4, &[(4, 2)]),
        ];
        let (width, height, cropped) = squared(6, 4, frames, false);
        assert_eq!(cropped.len(), 3);
        for bgra in &cropped {
            assert_eq!(bgra.len(), width as usize * height as usize * 4);
        }
    }

    #[test]
    fn a_wholly_transparent_picture_is_left_as_it_is() {
        let frames = vec![frame(5, 3, &[]), frame(5, 3, &[])];
        assert_eq!(squared(5, 3, frames.clone(), false), (5, 3, frames));
    }

    #[test]
    fn no_frames_stay_no_frames() {
        assert_eq!(squared(5, 3, Vec::new(), false), (5, 3, Vec::new()));
    }

    #[test]
    fn frames_of_the_wrong_size_are_left_as_they_are() {
        let frames = vec![frame(4, 4, &[(1, 1)]), vec![255; 8]];
        assert_eq!(squared(4, 4, frames.clone(), false), (4, 4, frames));
    }
}
