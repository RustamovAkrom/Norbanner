//! Windows' administrator prompt (UAC), kept in front.
//!
//! Windows only shows the prompt at once when the program that asks for it is
//! in the foreground. Otherwise it leaves it minimised, blinking in the
//! taskbar, which Norbanner hides: the prompt then waits where nobody sees it.

use std::{
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::Duration,
};

use windows::{
    Win32::{
        Foundation::{HWND, POINT},
        UI::WindowsAndMessaging::{
            CreateWindowExW, DestroyWindow, GetCursorPos, GetForegroundWindow, IsWindow,
            WS_EX_LAYERED, WS_EX_TOOLWINDOW, WS_POPUP, WS_VISIBLE,
        },
    },
    core::w,
};

use crate::{launcher::bring_to_front, tracker::class_name};

/// The window `consent.exe` leaves minimised in the taskbar while the prompt
/// waits to be looked at; bringing it to the front shows the prompt.
const WAITING_PROMPT: &str = "$$$Secure UAP Dummy Window Class For Interim Dialog";
const RAISE_TRIES: u32 = 5;
const RAISE_PAUSE: Duration = Duration::from_millis(150);

/// A prompt is being brought to the front right now.
static RAISING: AtomicBool = AtomicBool::new(false);

/// Brings `hwnd` to the front if it is an administrator prompt waiting in
/// the taskbar, whichever program asked for it. Does not wait.
pub fn raise_if_prompt(hwnd: HWND) {
    if class_name(hwnd) != WAITING_PROMPT || RAISING.swap(true, Ordering::AcqRel) {
        return;
    }
    let raw = hwnd.0 as isize;
    let started = thread::Builder::new()
        .name("norbanner-uac".into())
        .spawn(move || {
            crate::log::line("administrator prompt waiting in the taskbar; bringing it up");
            let hwnd = HWND(raw as *mut _);
            for _ in 0..RAISE_TRIES {
                // SAFETY: Calls on another process's window; they fail
                // without effect once it is gone.
                unsafe {
                    if !IsWindow(Some(hwnd)).as_bool()
                        || GetForegroundWindow() == hwnd
                        || bring_to_front(hwnd)
                    {
                        break;
                    }
                }
                thread::sleep(RAISE_PAUSE);
            }
            RAISING.store(false, Ordering::Release);
        });
    if started.is_err() {
        RAISING.store(false, Ordering::Release);
    }
}

/// An invisible window of the calling thread, in the foreground while it
/// lives. The shell's own windows never take the focus, so a program is
/// started as administrator on behalf of this one and its prompt shows at
/// once.
pub struct Asker(HWND);

impl Asker {
    #[must_use]
    pub fn new() -> Option<Self> {
        let mut at = POINT::default();
        // SAFETY: A one-pixel layered popup of a system class, never given
        // any content; destroyed in Drop, on this same thread.
        unsafe {
            // On the monitor being used.
            let _ = GetCursorPos(&raw mut at);
            let hwnd = CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_LAYERED,
                w!("Static"),
                w!("Norbanner"),
                WS_POPUP | WS_VISIBLE,
                at.x,
                at.y,
                1,
                1,
                None,
                None,
                None,
                None,
            )
            .ok()?;
            bring_to_front(hwnd);
            Some(Self(hwnd))
        }
    }

    #[must_use]
    pub fn hwnd(&self) -> HWND {
        self.0
    }
}

impl Drop for Asker {
    fn drop(&mut self) {
        // SAFETY: Destroys our own window.
        unsafe {
            let _ = DestroyWindow(self.0);
        }
    }
}
