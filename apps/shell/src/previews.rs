//! Small pictures of windows for the windows panel, taken when it opens.
//!
//! `PrintWindow` with full-content rendering asks each window to draw
//! itself (GPU-drawn apps included) into a bitmap, which is scaled down to
//! a thumbnail. It runs on a worker thread: a window that does not answer
//! delays only its own picture, never the shell.

use norbanner_shell::icons::IconImage;
use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, RECT},
        Graphics::Gdi::{
            BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleBitmap, CreateCompatibleDC,
            CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, GetMonitorInfoW,
            HALFTONE, HGDIOBJ, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow, ReleaseDC,
            SRCCOPY, SelectObject, SetStretchBltMode, StretchBlt,
        },
        Storage::Xps::{PRINT_WINDOW_FLAGS, PrintWindow},
        UI::WindowsAndMessaging::{EnumWindows, GetWindowRect, IsIconic, PW_RENDERFULLCONTENT},
    },
    core::BOOL,
};

/// Thumbnails are at most this wide and tall, in pixels.
const MAX_W: i32 = 360;
const MAX_H: i32 = 220;

/// Where a window stands, for the picture of a whole desktop.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    /// Left, top, width and height as fractions of its monitor.
    pub rect: [f32; 4],
    /// Its monitor's width over its height.
    pub aspect: f32,
    /// Windows in front have the lower numbers.
    pub order: u32,
}

/// Where each of `windows` stands; minimized ones stand nowhere.
pub fn places(windows: &[isize]) -> Vec<(isize, Place)> {
    let mut front: Vec<isize> = Vec::new();
    // SAFETY: The callback only pushes into the vector passed to it, which
    // outlives the call.
    let _ = unsafe { EnumWindows(Some(collect), LPARAM((&raw mut front) as isize)) };
    windows
        .iter()
        .filter_map(|&hwnd| {
            let window = HWND(hwnd as *mut _);
            let mut rect = RECT::default();
            let mut info = MONITORINFO {
                cbSize: size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            // SAFETY: Queries with out-pointers to locals; a handle that has
            // gone only makes them fail.
            unsafe {
                if IsIconic(window).as_bool() {
                    return None;
                }
                GetWindowRect(window, &raw mut rect).ok()?;
                let monitor = MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST);
                if !GetMonitorInfoW(monitor, &raw mut info).as_bool() {
                    return None;
                }
            }
            let order = front.iter().position(|w| *w == hwnd).unwrap_or(front.len());
            let place = within(rect, info.rcMonitor, order as u32)?;
            Some((hwnd, place))
        })
        .collect()
}

/// `window` as fractions of `monitor`, cut to what shows on it.
fn within(window: RECT, monitor: RECT, order: u32) -> Option<Place> {
    let (w, h) = (monitor.right - monitor.left, monitor.bottom - monitor.top);
    if w <= 0 || h <= 0 {
        return None;
    }
    let x = |v: i32| ((v - monitor.left) as f32 / w as f32).clamp(0.0, 1.0);
    let y = |v: i32| ((v - monitor.top) as f32 / h as f32).clamp(0.0, 1.0);
    let (left, top) = (x(window.left), y(window.top));
    let (right, bottom) = (x(window.right), y(window.bottom));
    (right > left && bottom > top).then(|| Place {
        rect: [left, top, right - left, bottom - top],
        aspect: w as f32 / h as f32,
        order,
    })
}

unsafe extern "system" fn collect(window: HWND, list: LPARAM) -> BOOL {
    // SAFETY: `list` is the vector `places` passed in.
    if let Some(list) = unsafe { (list.0 as *mut Vec<isize>).as_mut() } {
        list.push(window.0 as isize);
    }
    true.into()
}

/// A picture of `hwnd`, or `None` if it is minimized or cannot draw itself.
pub fn capture(hwnd: isize) -> Option<IconImage> {
    let window = HWND(hwnd as *mut _);
    // SAFETY: Plain GDI on objects created and released here; `bits` points
    // into the DIB section, which lives until it is deleted below.
    unsafe {
        if IsIconic(window).as_bool() {
            return None;
        }
        let mut rect = RECT::default();
        GetWindowRect(window, &raw mut rect).ok()?;
        let (w, h) = (rect.right - rect.left, rect.bottom - rect.top);
        if w < 8 || h < 8 || w > 16_384 || h > 16_384 {
            return None;
        }
        let scale = (MAX_W as f32 / w as f32)
            .min(MAX_H as f32 / h as f32)
            .min(1.0);
        let (tw, th) = (
            ((w as f32 * scale) as i32).max(1),
            ((h as f32 * scale) as i32).max(1),
        );

        let screen = GetDC(None);
        let full_dc = CreateCompatibleDC(Some(screen));
        let full = CreateCompatibleBitmap(screen, w, h);
        let small_dc = CreateCompatibleDC(Some(screen));
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: tw,
                // Negative: rows top to bottom.
                biHeight: -th,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut();
        let small = CreateDIBSection(
            Some(screen),
            &raw const info,
            DIB_RGB_COLORS,
            &raw mut bits,
            None,
            0,
        );

        let mut image = None;
        if let Ok(small) = small
            && !full.is_invalid()
            && !bits.is_null()
        {
            let old_full = SelectObject(full_dc, HGDIOBJ(full.0));
            let old_small = SelectObject(small_dc, HGDIOBJ(small.0));
            if PrintWindow(window, full_dc, PRINT_WINDOW_FLAGS(PW_RENDERFULLCONTENT)).as_bool() {
                SetStretchBltMode(small_dc, HALFTONE);
                if StretchBlt(small_dc, 0, 0, tw, th, Some(full_dc), 0, 0, w, h, SRCCOPY).as_bool()
                {
                    let len = (tw * th * 4) as usize;
                    let mut bgra = std::slice::from_raw_parts(bits.cast::<u8>(), len).to_vec();
                    // GDI leaves alpha undefined; a window is opaque.
                    for px in bgra.as_chunks_mut::<4>().0 {
                        px[3] = 255;
                    }
                    // A window that drew nothing comes back all black.
                    if bgra
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .any(|px| px[0] | px[1] | px[2] != 0)
                    {
                        image = Some(IconImage {
                            width: tw as u32,
                            height: th as u32,
                            bgra,
                        });
                    }
                }
            }
            SelectObject(full_dc, old_full);
            SelectObject(small_dc, old_small);
            let _ = DeleteObject(HGDIOBJ(small.0));
        }
        if !full.is_invalid() {
            let _ = DeleteObject(HGDIOBJ(full.0));
        }
        let _ = DeleteDC(small_dc);
        let _ = DeleteDC(full_dc);
        ReleaseDC(None, screen);
        image
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_is_placed_as_a_part_of_its_monitor() {
        let rect = |left, top, right, bottom| RECT {
            left,
            top,
            right,
            bottom,
        };
        let monitor = rect(1920, 0, 3840, 1080);
        let half = within(rect(1920, 0, 2880, 1080), monitor, 0);
        assert_eq!(half.map(|p| p.rect), Some([0.0, 0.0, 0.5, 1.0]));
        // Hanging over the edge, only what shows counts; wholly off, none.
        let over = within(rect(1440, 540, 2400, 2000), monitor, 0);
        assert_eq!(over.map(|p| p.rect), Some([0.0, 0.5, 0.25, 0.5]));
        assert_eq!(within(rect(0, 0, 100, 100), monitor, 0), None);
    }
}
