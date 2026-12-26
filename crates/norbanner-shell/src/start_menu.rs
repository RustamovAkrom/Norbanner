//! Windows' Start menu, put out of sight while Norbanner's launcher takes
//! its place, and given back when the shell stops.
//!
//! Start is one window that Windows keeps, cloaked, between uses. Made fully
//! transparent and click-through (as the taskbar is), it shows nothing
//! whatever opens it. Nothing is saved to disk and no policy is changed: a
//! new sign-in, or Start's own restart, has it back as it was.
//!
//! Changing another program's window waits for that program, and Windows may
//! have Start suspended: it is always done from a thread of its own.

use std::{sync::mpsc, thread, time::Duration};

use windows::{
    Win32::{
        Foundation::{COLORREF, CloseHandle, HWND},
        System::Threading::{
            OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
            QueryFullProcessImageNameW,
        },
        UI::WindowsAndMessaging::{
            FindWindowExW, GWL_EXSTYLE, GetLayeredWindowAttributes, GetWindowLongPtrW,
            GetWindowThreadProcessId, LWA_ALPHA, SetLayeredWindowAttributes, SetWindowLongPtrW,
            WS_EX_LAYERED, WS_EX_TRANSPARENT,
        },
    },
    core::{PWSTR, w},
};

const HOST: &str = "\\startmenuexperiencehost.exe";
const HIDDEN: isize = (WS_EX_LAYERED.0 | WS_EX_TRANSPARENT.0) as isize;
/// How long a shell that is closing waits for Start to be given back.
const PATIENCE: Duration = Duration::from_millis(1500);

/// Start's window, once Windows has made it.
#[must_use]
pub fn window() -> Option<HWND> {
    let mut previous = None;
    // SAFETY: Read-only window lookups with valid static strings.
    while let Ok(hwnd) =
        unsafe { FindWindowExW(None, previous, w!("Windows.UI.Core.CoreWindow"), None) }
    {
        if is_start(hwnd) {
            return Some(hwnd);
        }
        previous = Some(hwnd);
    }
    None
}

fn is_start(hwnd: HWND) -> bool {
    let mut pid = 0;
    let mut path = [0u16; 1024];
    let mut len = path.len() as u32;
    // SAFETY: Read-only queries; the handle is closed before returning.
    unsafe {
        GetWindowThreadProcessId(hwnd, Some(&raw mut pid));
        let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return false;
        };
        let read = QueryFullProcessImageNameW(
            process,
            PROCESS_NAME_WIN32,
            PWSTR(path.as_mut_ptr()),
            &raw mut len,
        );
        let _ = CloseHandle(process);
        read.is_ok()
            && String::from_utf16_lossy(&path[..len as usize])
                .to_lowercase()
                .ends_with(HOST)
    }
}

/// Whether `hwnd` shows nothing.
fn is_hidden(hwnd: HWND) -> bool {
    let (mut alpha, mut flags) = (255, Default::default());
    // SAFETY: Read-only queries; a window that is gone fails them.
    unsafe {
        GetWindowLongPtrW(hwnd, GWL_EXSTYLE) & HIDDEN == HIDDEN
            && GetLayeredWindowAttributes(hwnd, None, Some(&raw mut alpha), Some(&raw mut flags))
                .is_ok()
            && alpha == 0
            && flags.contains(LWA_ALPHA)
    }
}

fn change(hwnd: HWND, hide: bool) {
    // SAFETY: Style changes on another program's window, found just now; if
    // it is gone they do nothing.
    unsafe {
        let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        if hide {
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, style | HIDDEN);
            if SetLayeredWindowAttributes(hwnd, COLORREF(0), 0, LWA_ALPHA).is_err() {
                // Never left there taking no clicks.
                SetWindowLongPtrW(hwnd, GWL_EXSTYLE, style);
            }
        } else if style & HIDDEN != 0 {
            let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA);
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, style & !HIDDEN);
        }
    }
}

/// Changes Start if it needs it, and says when it is done.
fn work(hide: bool) -> mpsc::Receiver<()> {
    let (done, wait) = mpsc::channel();
    let _ = thread::Builder::new()
        .name("norbanner-start".into())
        .spawn(move || {
            if let Some(hwnd) = window()
                && (!hide || !is_hidden(hwnd))
            {
                change(hwnd, hide);
            }
            let _ = done.send(());
        });
    wait
}

/// Whether Windows made a Start that can still be seen.
#[must_use]
pub fn needs_hiding() -> bool {
    window().is_some_and(|hwnd| !is_hidden(hwnd))
}

/// Puts Start out of sight. It can be asked again at any time.
pub fn hide() {
    drop(work(true));
}

/// Gives Start back as Windows had it, waiting for it a moment: for a shell
/// that is closing, and for its watchdog.
pub fn give_back() {
    let _ = work(false).recv_timeout(PATIENCE);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_that_is_not_start_is_left_alone() {
        assert!(!is_start(HWND::default()));
        assert!(!is_hidden(HWND::default()));
    }

    /// `cargo test -p norbanner-shell -- --ignored start_goes`: with the
    /// shell closed or not, Start ends as it was.
    #[test]
    #[ignore = "Changes the user's Start menu for a moment"]
    fn start_goes_and_comes_back() {
        let Some(hwnd) = window() else {
            panic!("Start has no window");
        };
        let style = || unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) };
        let (before, was) = (style(), is_hidden(hwnd));
        assert!(work(true).recv_timeout(PATIENCE).is_ok());
        assert!(is_hidden(hwnd) && !needs_hiding());
        if !was {
            give_back();
            assert_eq!(style(), before);
        }
    }
}
