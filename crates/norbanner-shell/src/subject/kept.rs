//! What was found and what was chosen for each picture, on disk: a picture
//! is looked at once, and the user's strokes wait for it.

use std::{
    fs,
    path::{Path, PathBuf},
};

use super::{Choice, soft::Guide};

/// Pictures whose found masks are kept.
const MOST: usize = 60;
/// Two pictures this close are the same one, read at another size.
const SAME: u32 = 10;
const VERSION: u8 = 1;

/// A picture's look in 256 bits, which its size does not change: whether
/// each of its parts is lighter than the one before.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Key([u8; 32]);

impl Key {
    pub fn of(guide: &Guide) -> Self {
        let mean = |x: usize, y: usize| {
            let part = |n: usize, of: usize, size: usize| {
                let first = n * size / of;
                first..((n + 1) * size / of).max(first + 1).min(size)
            };
            let (columns, rows) = (part(x, 17, guide.w), part(y, 16, guide.h));
            let count = (columns.len() * rows.len()).max(1) as f32;
            let sum: f32 = rows
                .map(|row| {
                    guide.light[row * guide.w..][columns.clone()]
                        .iter()
                        .sum::<f32>()
                })
                .sum();
            sum / count
        };
        let mut bits = [0; 32];
        for n in 0..256 {
            let (x, y) = (n % 16, n / 16);
            if mean(x + 1, y) > mean(x, y) + 0.004 {
                bits[n / 8] |= 1 << (n % 8);
            }
        }
        Self(bits)
    }

    fn name(self) -> String {
        self.0.iter().map(|b| format!("{b:02x}")).collect()
    }

    fn read(name: &str) -> Option<Self> {
        if name.len() != 64 || !name.is_ascii() {
            return None;
        }
        let mut bits = [0; 32];
        for (n, bit) in bits.iter_mut().enumerate() {
            *bit = u8::from_str_radix(&name[n * 2..n * 2 + 2], 16).ok()?;
        }
        Some(Self(bits))
    }

    fn apart(self, other: Self) -> u32 {
        self.0
            .iter()
            .zip(other.0)
            .map(|(a, b)| (a ^ b).count_ones())
            .sum()
    }
}

fn folder(root: &str) -> PathBuf {
    PathBuf::from(std::env::var_os(root).unwrap_or_default())
        .join("Norbanner")
        .join("depth")
}

/// The file of the picture `key` in `folder`, whichever size it had then.
fn file(folder: &Path, key: Key, extension: &str) -> Option<PathBuf> {
    fs::read_dir(folder)
        .ok()?
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|x| x == extension))
        .filter_map(|path| {
            let apart = Key::read(path.file_stem()?.to_str()?)?.apart(key);
            (apart <= SAME).then_some((apart, path))
        })
        .min_by_key(|(apart, _)| *apart)
        .map(|(_, path)| path)
}

/// The mask found for a picture (`Some(None)`: nothing stands out in it).
#[allow(clippy::option_option)]
pub fn found(key: Key, size: (usize, usize)) -> Option<Option<Vec<f32>>> {
    let bytes = fs::read(file(&folder("LOCALAPPDATA"), key, "mask")?).ok()?;
    unpack(&bytes, size)
}

#[allow(clippy::option_option)]
fn unpack(bytes: &[u8], (w, h): (usize, usize)) -> Option<Option<Vec<f32>>> {
    let (head, mask) = bytes.split_at_checked(5)?;
    if head[0] != VERSION {
        return None;
    }
    if mask.is_empty() {
        return Some(None);
    }
    let side = |n: usize| usize::from(u16::from_le_bytes([head[n], head[n + 1]]));
    (side(1) == w && side(3) == h && mask.len() == w * h)
        .then(|| Some(mask.iter().map(|v| f32::from(*v) / 255.0).collect()))
}

fn pack(mask: Option<&[f32]>, (w, h): (usize, usize)) -> Vec<u8> {
    let mut bytes = vec![VERSION];
    bytes.extend((w as u16).to_le_bytes());
    bytes.extend((h as u16).to_le_bytes());
    bytes.extend(
        mask.into_iter()
            .flatten()
            .map(|v| (v * 255.0).round() as u8),
    );
    bytes
}

pub fn keep_found(key: Key, mask: Option<&[f32]>, size: (usize, usize)) {
    let folder = folder("LOCALAPPDATA");
    let path = file(&folder, key, "mask").unwrap_or_else(|| folder.join(key.name() + ".mask"));
    let written = fs::create_dir_all(&folder).and_then(|()| fs::write(path, pack(mask, size)));
    if let Err(error) = written {
        crate::log::line(&format!("could not keep the wallpaper's subject: {error}"));
    }
    forget_oldest(&folder);
}

/// Keeps only the newest masks: any of them can be found again.
fn forget_oldest(folder: &Path) {
    let Ok(entries) = fs::read_dir(folder) else {
        return;
    };
    let mut files: Vec<_> = entries
        .flatten()
        .filter(|entry| entry.path().extension().is_some_and(|x| x == "mask"))
        .filter_map(|entry| Some((entry.metadata().ok()?.modified().ok()?, entry.path())))
        .collect();
    files.sort();
    for (_, path) in files.iter().take(files.len().saturating_sub(MOST)) {
        let _ = fs::remove_file(path);
    }
}

/// Where the choices made on a screen are: the main one's in the folder
/// itself.
fn choices(screen: u32) -> PathBuf {
    let folder = folder("APPDATA");
    match screen {
        0 => folder,
        n => folder.join(n.to_string()),
    }
}

/// The user's choice for a picture on a screen: that screen's, or else the
/// main one's.
fn chosen(key: Key, screen: u32) -> Option<(u32, PathBuf)> {
    let of = |n| Some((n, file(&choices(n), key, "json")?));
    of(screen).or_else(|| of(0).filter(|_| screen > 0))
}

/// The name the user's choice for a picture is kept by, if there is one.
pub fn choice_name(key: Key, screen: u32) -> Option<String> {
    let (screen, path) = chosen(key, screen)?;
    let name = path.file_stem()?.to_str()?;
    Some(match screen {
        0 => name.to_string(),
        n => format!("{n}/{name}"),
    })
}

pub fn choice(key: Key, screen: u32) -> Choice {
    chosen(key, screen)
        .map(|(_, path)| path)
        .and_then(|path| fs::read(path).ok())
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

pub fn keep_choice(key: Key, choice: &Choice, screen: u32) -> std::io::Result<()> {
    let folder = choices(screen);
    let path = file(&folder, key, "json").unwrap_or_else(|| folder.join(key.name() + ".json"));
    fs::create_dir_all(&folder)?;
    fs::write(path, serde_json::to_vec(choice)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::icons::IconImage;

    fn picture(w: u32, h: u32, light: impl Fn(f32, f32) -> f32) -> IconImage {
        let mut bgra = Vec::new();
        for y in 0..h {
            for x in 0..w {
                let v = light(x as f32 / w as f32, y as f32 / h as f32);
                bgra.extend([(v * 255.0) as u8, (v * 255.0) as u8, (v * 255.0) as u8, 255]);
            }
        }
        IconImage {
            width: w,
            height: h,
            bgra,
        }
    }

    #[test]
    fn a_picture_is_known_at_any_size() {
        let hills = |x: f32, y: f32| 0.5 + 0.4 * (x * 17.0 + y * 5.0).sin() * (y * 9.0).cos();
        let key = |w, h| Key::of(&Guide::of(&picture(w, h, hills)));
        let (large, small) = (key(1920, 1080), key(1366, 768));
        assert!(large.apart(small) <= SAME, "{}", large.apart(small));
        let other = Key::of(&Guide::of(&picture(1920, 1080, |x, y| hills(y, x))));
        assert!(large.apart(other) > SAME * 3, "{}", large.apart(other));
        assert_eq!(Key::read(&large.name()), Some(large));
        assert_eq!(Key::read("notes"), None);
    }

    #[test]
    fn a_mask_is_read_as_it_was_kept() {
        let mask = vec![0.0, 1.0, 0.2, 0.8, 0.0, 1.0];
        assert_eq!(unpack(&pack(Some(&mask), (3, 2)), (3, 2)), Some(Some(mask)));
        assert_eq!(unpack(&pack(None, (3, 2)), (3, 2)), Some(None));
        // Of another size, or no mask at all.
        assert_eq!(unpack(&pack(Some(&[1.0; 6]), (3, 2)), (2, 3)), None);
        assert_eq!(unpack(&[9, 0, 0, 0, 0], (3, 2)), None);
        assert_eq!(unpack(&[], (3, 2)), None);
    }
}
