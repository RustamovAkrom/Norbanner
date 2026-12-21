//! The official Caelestia bongo cat, embedded in the shell and shown on the
//! dashboard and as a desktop widget. The original GIF is decoded once with
//! WIC on a worker thread; its frames keep their own transparency and delays.

use std::{
    path::Path,
    sync::{Mutex, OnceLock},
    thread,
    time::{Duration, Instant},
};

use norbanner_core::geom::Rect;
use norbanner_shell::icons::IconImage;
use windows::{
    Win32::{
        Graphics::Imaging::{
            CLSID_WICImagingFactory, GUID_WICPixelFormat32bppPBGRA, IWICImagingFactory,
            IWICMetadataQueryReader, WICBitmapDitherTypeNone, WICBitmapPaletteTypeCustom,
            WICDecodeMetadataCacheOnDemand,
        },
        System::{
            Com::{
                CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
                StructuredStorage::{PROPVARIANT, PropVariantClear},
            },
            Variant::{VT_I2, VT_I4, VT_UI1, VT_UI2, VT_UI4},
        },
        UI::Shell::SHCreateMemStream,
    },
    core::HSTRING,
};

use crate::{state, ui::Ui};

/// The original Caelestia `assets/bongocat.gif` (200 x 126, two frames).
const GIF: &[u8] = include_bytes!("../../../../assets/bongo/bongocat.gif");

/// Width divided by height of the original animation.
pub const ASPECT: f32 = 200.0 / 126.0;

struct Frame {
    image: IconImage,
    delay: Duration,
}

static FRAMES: OnceLock<Vec<Frame>> = OnceLock::new();
static STARTED: OnceLock<()> = OnceLock::new();
static EPOCH: OnceLock<Instant> = OnceLock::new();

/// Starts decoding once on a worker and never waits on the UI thread.
/// Until WIC finishes, the dashboard simply skips the image for that frame.
fn frames() -> Option<&'static [Frame]> {
    if let Some(frames) = FRAMES.get() {
        return Some(frames);
    }
    STARTED.get_or_init(|| {
        thread::spawn(|| {
            // SAFETY: This worker owns its COM apartment until it exits.
            unsafe {
                let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            }
            let _ = FRAMES.set(decode());
        });
    });
    FRAMES.get().map(Vec::as_slice)
}

fn gif_delay(hundredths: u32) -> Duration {
    Duration::from_millis(u64::from(if hundredths <= 1 { 10 } else { hundredths }) * 10)
}

fn number(reader: &IWICMetadataQueryReader, name: &str) -> u32 {
    let mut value = PROPVARIANT::default();
    // SAFETY: Reads one value into a local PROPVARIANT, takes the member its
    // type names, then frees it.
    unsafe {
        if reader
            .GetMetadataByName(&HSTRING::from(name), &raw mut value)
            .is_err()
        {
            return 0;
        }
        let inner = &value.Anonymous.Anonymous;
        let number = match inner.vt {
            VT_UI1 => u32::from(inner.Anonymous.bVal),
            VT_UI2 => u32::from(inner.Anonymous.uiVal),
            VT_UI4 => inner.Anonymous.ulVal,
            VT_I2 => inner.Anonymous.iVal.max(0) as u32,
            VT_I4 => inner.Anonymous.lVal.max(0) as u32,
            _ => 0,
        };
        let _ = PropVariantClear(&raw mut value);
        number
    }
}

/// Composes every frame of the embedded GIF onto its canvas as browsers show
/// it, with transparent pixels letting the canvas show through.
fn decode() -> Vec<Frame> {
    // SAFETY: WIC objects live for this function; pixel buffers are sized for
    // exactly the rects copied.
    unsafe {
        let Ok(factory) = CoCreateInstance::<_, IWICImagingFactory>(
            &CLSID_WICImagingFactory,
            None,
            CLSCTX_INPROC_SERVER,
        ) else {
            return Vec::new();
        };
        let Some(stream) = SHCreateMemStream(Some(GIF)) else {
            return Vec::new();
        };
        let Ok(decoder) = factory.CreateDecoderFromStream(
            &stream,
            std::ptr::null(),
            WICDecodeMetadataCacheOnDemand,
        ) else {
            return Vec::new();
        };
        let Ok(count) = decoder.GetFrameCount() else {
            return Vec::new();
        };
        let Ok(first) = decoder.GetFrame(0) else {
            return Vec::new();
        };
        let (mut fw, mut fh) = (0, 0);
        if first.GetSize(&mut fw, &mut fh).is_err() || fw == 0 || fh == 0 {
            return Vec::new();
        }
        let (width, height) = (fw, fh);
        if u64::from(width) * u64::from(height) > 16_000_000 {
            return Vec::new();
        }
        let stride = width as usize * 4;
        let mut canvas = vec![0u8; stride * height as usize];
        let mut out = Vec::with_capacity(count as usize);
        for index in 0..count {
            let Ok(frame) = decoder.GetFrame(index) else {
                break;
            };
            let reader = frame.GetMetadataQueryReader().ok();
            let read = |name: &str| reader.as_ref().map_or(0, |r| number(r, name));
            let (left, top) = (read("/imgdesc/Left"), read("/imgdesc/Top"));
            let delay = gif_delay(read("/grctlext/Delay"));
            let disposal = read("/grctlext/Disposal");
            let (mut w, mut h) = (0, 0);
            if frame.GetSize(&mut w, &mut h).is_err() || w == 0 || h == 0 {
                break;
            }
            let Ok(converter) = factory.CreateFormatConverter() else {
                break;
            };
            if converter
                .Initialize(
                    &frame,
                    &GUID_WICPixelFormat32bppPBGRA,
                    WICBitmapDitherTypeNone,
                    None,
                    0.0,
                    WICBitmapPaletteTypeCustom,
                )
                .is_err()
            {
                break;
            }
            let mut pixels = vec![0u8; w as usize * h as usize * 4];
            if converter
                .CopyPixels(std::ptr::null(), w * 4, &mut pixels)
                .is_err()
            {
                break;
            }
            let previous = (disposal == 3).then(|| canvas.clone());
            for y in 0..h {
                let cy = top + y;
                if cy >= height {
                    break;
                }
                for x in 0..w {
                    let cx = left + x;
                    if cx >= width {
                        break;
                    }
                    let src = (y as usize * w as usize + x as usize) * 4;
                    if pixels[src + 3] == 0 {
                        continue;
                    }
                    let dst = cy as usize * stride + cx as usize * 4;
                    canvas[dst..dst + 4].copy_from_slice(&pixels[src..src + 4]);
                }
            }
            out.push(Frame {
                image: IconImage {
                    width,
                    height,
                    bgra: canvas.clone(),
                },
                delay,
            });
            match disposal {
                // Back to the background: the frame's rect is cleared.
                2 => {
                    for y in top..(top + h).min(height) {
                        let from = y as usize * stride + left.min(width) as usize * 4;
                        let to = y as usize * stride + (left + w).min(width) as usize * 4;
                        canvas[from..to].fill(0);
                    }
                }
                // Back to what was there before the frame.
                3 => {
                    if let Some(previous) = previous {
                        canvas = previous;
                    }
                }
                _ => {}
            }
        }
        out
    }
}

/// Index of the frame showing at `now`, honouring each frame's delay.
pub fn frame_at(now: Instant, animate: bool) -> Option<usize> {
    let frames = frames()?;
    if frames.is_empty() {
        return None;
    }
    if !animate || frames.len() == 1 {
        return Some(0);
    }
    let epoch = *EPOCH.get_or_init(|| now);
    let total: u128 = frames
        .iter()
        .map(|frame| frame.delay.as_millis().max(10))
        .sum();
    if total == 0 {
        return Some(0);
    }
    let mut at = now.saturating_duration_since(epoch).as_millis() % total;
    for (index, frame) in frames.iter().enumerate() {
        let delay = frame.delay.as_millis().max(10);
        if at < delay {
            return Some(index);
        }
        at -= delay;
    }
    Some(frames.len() - 1)
}

static AVATAR_REQUESTED: OnceLock<Mutex<String>> = OnceLock::new();
static AVATAR_IMAGE: OnceLock<Mutex<Option<(String, IconImage)>>> = OnceLock::new();

/// Loads a user-selected image off the render thread. The bundled animated
/// GIF remains the fallback when no custom avatar is configured.
fn custom_avatar(path: &str) -> Option<IconImage> {
    let requested = AVATAR_REQUESTED.get_or_init(|| Mutex::new(String::new()));
    let loaded = AVATAR_IMAGE.get_or_init(|| Mutex::new(None));
    let mut requested_path = requested.lock().ok()?;
    if requested_path.as_str() != path {
        *requested_path = path.to_owned();
        let path = path.to_owned();
        thread::spawn(move || {
            // SAFETY: WIC thumbnail decoding owns this worker's COM apartment.
            let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
            if let Some(image) = norbanner_shell::wallpaper::preview(Path::new(&path), 256)
                && let Ok(mut slot) = loaded.lock()
            {
                *slot = Some((path, image));
            }
        });
        return None;
    }
    drop(requested_path);
    let slot = loaded.lock().ok()?;
    let (loaded_path, image) = slot.as_ref()?;
    (loaded_path == path).then(|| image.clone())
}

/// Draws the selected avatar, or the bundled animated cat when no custom
/// image is configured. User image decoding never blocks the render thread.
pub fn draw(ui: &mut Ui, rect: Rect, animate: bool, avatar_path: &str) {
    if !avatar_path.is_empty()
        && let Some(image) = custom_avatar(avatar_path)
    {
        ui.p.image_fit(
            state::image_key(&format!("bongo-custom:{avatar_path}")),
            &image,
            rect,
        );
        return;
    }
    // Keep the bundled mascot visible while a custom image is loading or if
    // the selected file cannot be decoded.
    let Some(frames) = frames() else {
        return;
    };
    let Some(index) = frame_at(ui.now, animate) else {
        return;
    };
    let Some(frame) = frames.get(index) else {
        return;
    };
    ui.p.image_fit(
        state::image_key(&format!("bongo-frame-{index}")),
        &frame.image,
        rect,
    );
}

/// Whether the embedded animation decoded into at least one frame.
pub fn ready() -> bool {
    frames().is_some_and(|frames| !frames.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn delay_follows_the_gif_convention() {
        assert_eq!(gif_delay(0), Duration::from_millis(100));
        assert_eq!(gif_delay(1), Duration::from_millis(100));
        assert_eq!(gif_delay(10), Duration::from_millis(100));
        assert_eq!(gif_delay(25), Duration::from_millis(250));
    }

    #[test]
    fn the_embedded_asset_is_the_original_gif() {
        assert!(GIF.starts_with(b"GIF87a") || GIF.starts_with(b"GIF89a"));
        assert_eq!(u16::from_le_bytes([GIF[6], GIF[7]]), 200);
        assert_eq!(u16::from_le_bytes([GIF[8], GIF[9]]), 126);
        assert!((ASPECT - 200.0 / 126.0).abs() < f32::EPSILON);
    }

    #[test]
    fn the_gif_decodes_into_two_transparent_frames() {
        // SAFETY: One-time COM setup for this test's own apartment.
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let decoded = decode();
        assert_eq!(decoded.len(), 2);
        for frame in &decoded {
            assert_eq!((frame.image.width, frame.image.height), (200, 126));
            assert_eq!(frame.delay, Duration::from_millis(100));
            let pixels = frame.image.bgra.as_chunks::<4>().0;
            assert!(pixels.iter().any(|pixel| pixel[3] > 0));
            assert!(pixels.iter().any(|pixel| pixel[3] == 0));
        }
    }
}
