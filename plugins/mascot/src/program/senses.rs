//! What she notices: the windows and the screens, the music, the battery,
//! the weather Norbanner knows, and whether anybody is there.

use std::{
    mem::size_of,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU32, Ordering},
    },
    time::Duration,
};

use norbanner_mascot::{
    World,
    roam::{Area, Ledge, Window, ledges},
};
use windows::{
    Media::Control::{
        GlobalSystemMediaTransportControlsSessionManager as Manager,
        GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
    },
    Win32::{
        Foundation::{HWND, LPARAM, RECT, WPARAM},
        Graphics::{
            Dwm::{DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute},
            Gdi::{
                EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITOR_DEFAULTTONEAREST,
                MONITORINFO, MonitorFromPoint, MonitorFromWindow,
            },
        },
        System::{
            DataExchange::COPYDATASTRUCT,
            Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS},
            SystemInformation::{GetLocalTime, GetTickCount},
            Threading::GetCurrentProcessId,
            WinRT::{RO_INIT_MULTITHREADED, RoInitialize},
        },
        UI::{
            HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI},
            Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO},
            Shell::{QUNS_RUNNING_D3D_FULL_SCREEN, SHQueryUserNotificationState},
            WindowsAndMessaging::{
                EnumWindows, FindWindowW, GWL_EXSTYLE, GWL_STYLE, GetClassNameW, GetWindowLongPtrW,
                GetWindowThreadProcessId, IsIconic, IsWindowVisible, IsZoomed, SMTO_ABORTIFHUNG,
                SendMessageTimeoutW, WM_COPYDATA, WS_CAPTION, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
                WS_EX_TOPMOST, WS_EX_TRANSPARENT,
            },
        },
    },
    core::{BOOL, w},
};

/// Every screen without its bars.
pub fn areas() -> Vec<Area> {
    unsafe extern "system" fn each(monitor: HMONITOR, _: HDC, _: *mut RECT, all: LPARAM) -> BOOL {
        // SAFETY: `all` is the list below, which outlives the enumeration.
        let all = unsafe { &mut *(all.0 as *mut Vec<Area>) };
        if let Some(info) = info(monitor) {
            all.push(area(info.rcWork));
        }
        true.into()
    }
    let mut all: Vec<Area> = Vec::new();
    // SAFETY: The callback only fills `all`.
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(each), LPARAM(&raw mut all as isize));
    }
    all
}

fn area(r: RECT) -> Area {
    Area {
        left: f64::from(r.left),
        top: f64::from(r.top),
        right: f64::from(r.right),
        bottom: f64::from(r.bottom),
    }
}

fn info(monitor: HMONITOR) -> Option<MONITORINFO> {
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: The size is set, and the out-pointer is a local.
    unsafe { GetMonitorInfoW(monitor, &mut info) }
        .as_bool()
        .then_some(info)
}

/// How much larger things are on the screen at a point.
pub fn scale_at([x, y]: [f64; 2]) -> f64 {
    let point = windows::Win32::Foundation::POINT {
        x: x as i32,
        y: y as i32 - 1,
    };
    let (mut dpi, mut other) = (96, 96);
    // SAFETY: Read-only queries with valid out-pointers.
    unsafe {
        let monitor = MonitorFromPoint(point, MONITOR_DEFAULTTONEAREST);
        let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut other);
    }
    f64::from(dpi) / 96.0
}

/// Where a window shows, without the shadow around it.
fn frame(hwnd: HWND) -> Option<RECT> {
    let mut r = RECT::default();
    // SAFETY: The attribute is a rectangle, as large as told.
    unsafe {
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            (&raw mut r).cast(),
            size_of::<RECT>() as u32,
        )
    }
    .ok()?;
    (r.right > r.left && r.bottom > r.top).then_some(r)
}

/// Where a window is now, to follow the one she stands on.
pub fn window_at(id: isize) -> Option<[i32; 4]> {
    let r = frame(HWND(id as *mut _))?;
    Some([r.left, r.top, r.right, r.bottom])
}

/// The windows there are.
#[derive(Debug, Default)]
pub struct Windows {
    /// Their edges, where nothing hides them.
    pub ledges: Vec<Ledge>,
    /// The screens that a game, a film or a presentation fills.
    pub filled: Vec<Area>,
}

pub fn windows() -> Windows {
    #[derive(Default)]
    struct Seen {
        all: Vec<Window>,
        /// Each screen's first large window, and whether it fills it.
        large: Vec<(isize, bool, RECT)>,
    }
    unsafe extern "system" fn each(hwnd: HWND, seen: LPARAM) -> BOOL {
        // SAFETY: `seen` is the one below, which outlives the enumeration.
        let seen = unsafe { &mut *(seen.0 as *mut Seen) };
        let Some(window) = window(hwnd) else {
            return true.into();
        };
        // SAFETY: Read-only query.
        let monitor = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) };
        let known = seen.large.iter().any(|(m, ..)| *m == monitor.0 as isize);
        if !known && let Some(info) = info(monitor) {
            let m = area(info.rcMonitor);
            let wide = window.right.min(m.right) - window.left.max(m.left);
            let high = window.bottom.min(m.bottom) - window.top.max(m.top);
            let part =
                wide.max(0.0) * high.max(0.0) / ((m.right - m.left) * (m.bottom - m.top)).max(1.0);
            if part > 0.5 {
                let fills = part > 0.999 && fills(hwnd);
                (seen.large).push((monitor.0 as isize, fills, info.rcMonitor));
            }
        }
        seen.all.push(window);
        true.into()
    }
    let mut seen = Seen::default();
    // SAFETY: The callback only fills `seen`.
    unsafe {
        let _ = EnumWindows(Some(each), LPARAM(&raw mut seen as isize));
    }
    Windows {
        ledges: ledges(&seen.all),
        filled: (seen.large.into_iter())
            .filter(|(_, fills, _)| *fills)
            .map(|(.., r)| area(r))
            .collect(),
    }
}

/// Whether a window as large as its screen is a film or a game: not one
/// only made as large as it goes, nor the desktop.
fn fills(hwnd: HWND) -> bool {
    let mut class = [0_u16; 32];
    // SAFETY: Read-only queries on a window's handle.
    let (large, length) = unsafe {
        let style = GetWindowLongPtrW(hwnd, GWL_STYLE) as u32;
        (
            IsZoomed(hwnd).as_bool() && style & WS_CAPTION.0 == WS_CAPTION.0,
            GetClassNameW(hwnd, &mut class),
        )
    };
    let class = String::from_utf16_lossy(&class[..usize::try_from(length).unwrap_or(0)]);
    // Norbanner's own desktop too.
    !large && !matches!(class.as_str(), "Progman" | "WorkerW") && !class.starts_with("Norbanner")
}

/// Whether a game has a screen for itself.
pub fn game() -> bool {
    // SAFETY: No arguments.
    unsafe { SHQueryUserNotificationState() }.is_ok_and(|s| s == QUNS_RUNNING_D3D_FULL_SCREEN)
}

fn window(hwnd: HWND) -> Option<Window> {
    // SAFETY: Read-only queries on a window's handle.
    let (style, extra) = unsafe {
        if !IsWindowVisible(hwnd).as_bool() || IsIconic(hwnd).as_bool() {
            return None;
        }
        let mut pid = 0;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == GetCurrentProcessId() {
            return None;
        }
        (
            GetWindowLongPtrW(hwnd, GWL_STYLE) as u32,
            GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32,
        )
    };
    let has = |bits: u32| extra & bits != 0;
    // Norbanner's frame, other overlays, tooltips: nothing to stand on.
    if has(WS_EX_TRANSPARENT.0)
        || (has(WS_EX_TOPMOST.0) && has(WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0))
    {
        return None;
    }
    let mut cloaked = 0_u32;
    // SAFETY: The attribute is a number, as large as told.
    unsafe {
        let _ = DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED,
            (&raw mut cloaked).cast(),
            size_of::<u32>() as u32,
        );
    }
    if cloaked != 0 {
        return None;
    }
    let r = frame(hwnd)?;
    let firm = !has(WS_EX_TOOLWINDOW.0)
        && style & WS_CAPTION.0 != 0
        && r.right - r.left > 160
        && r.bottom - r.top > 80;
    Some(Window {
        id: hwnd.0 as isize,
        left: f64::from(r.left),
        top: f64::from(r.top),
        right: f64::from(r.right),
        bottom: f64::from(r.bottom),
        firm,
    })
}

/// When the keyboard or the mouse was last used, and how long ago, in
/// milliseconds.
pub fn last_input() -> (u32, u32) {
    let mut last = LASTINPUTINFO {
        cbSize: size_of::<LASTINPUTINFO>() as u32,
        dwTime: 0,
    };
    // SAFETY: The size is set; the clock is the one of the answer.
    let now = unsafe {
        let _ = GetLastInputInfo(&mut last);
        GetTickCount()
    };
    (last.dwTime, now.wrapping_sub(last.dwTime))
}

/// The hour of the day.
pub fn hour() -> u16 {
    // SAFETY: No arguments.
    unsafe { GetLocalTime() }.wHour
}

fn weak() -> bool {
    let mut power = SYSTEM_POWER_STATUS::default();
    // SAFETY: Out-pointer to a local.
    let known = unsafe { GetSystemPowerStatus(&mut power) }.is_ok();
    // 255: no battery, or not known.
    known && power.ACLineStatus == 0 && power.BatteryLifePercent <= 20
}

/// Tells the running Norbanner something; its answer, 0 when it does not
/// know what that is. `None` without Norbanner.
pub fn norbanner(command: &str) -> Option<u32> {
    /// Marks the message as a command of its (`norbanner_shell::shell_link`).
    const TAG: usize = 0x4d55_454c;
    let bytes = command.as_bytes();
    let data = COPYDATASTRUCT {
        dwData: TAG,
        cbData: u32::try_from(bytes.len()).ok()?,
        lpData: bytes.as_ptr() as *mut core::ffi::c_void,
    };
    let mut answer = 0_usize;
    // SAFETY: The text outlives the call; Norbanner copies it.
    let sent = unsafe {
        let shell = FindWindowW(w!("NorbannerShellControl"), None).ok()?;
        SendMessageTimeoutW(
            shell,
            WM_COPYDATA,
            WPARAM(0),
            LPARAM(&raw const data as isize),
            SMTO_ABORTIFHUNG,
            1000,
            Some(&mut answer),
        )
    };
    (sent.0 != 0).then_some(answer as u32)
}

/// What goes on around her, looked at now and then from a thread of its own:
/// players and Norbanner may take their time to answer.
#[derive(Clone, Default)]
pub struct Around(Arc<(AtomicBool, AtomicU32)>);

/// What Norbanner answers to `weather now`: bits over the "done".
const RAINS: u32 = 2;
const COLD: u32 = 4;

impl Around {
    pub fn watch() -> Self {
        let around = Self::default();
        let there = around.clone();
        let _ = std::thread::Builder::new()
            .name("around".into())
            .stack_size(256 * 1024)
            .spawn(move || {
                // SAFETY: This thread's own, for as long as it runs.
                let _ = unsafe { RoInitialize(RO_INIT_MULTITHREADED) };
                let players = Manager::RequestAsync().and_then(|asked| asked.join());
                let mut turn = 0_u32;
                loop {
                    if let Ok(players) = &players {
                        there.0.0.store(playing(players), Ordering::Relaxed);
                    }
                    // The weather changes slowly: every ten minutes.
                    if turn % 200 == 2 {
                        let weather = norbanner("weather now").unwrap_or(0);
                        there.0.1.store(weather, Ordering::Relaxed);
                    }
                    turn = turn.wrapping_add(1);
                    std::thread::sleep(Duration::from_secs(3));
                }
            });
        around
    }

    pub fn world(&self) -> World {
        let weather = self.0.1.load(Ordering::Relaxed);
        World {
            music: self.0.0.load(Ordering::Relaxed),
            weak: weak(),
            raining: weather & RAINS != 0,
            cold: weather & COLD != 0,
            night: !(6..23).contains(&hour()),
        }
    }
}

fn playing(players: &Manager) -> bool {
    players.GetSessions().is_ok_and(|all| {
        all.into_iter().any(|player| {
            player
                .GetPlaybackInfo()
                .and_then(|info| info.PlaybackStatus())
                .is_ok_and(|status| status == Status::Playing)
        })
    })
}
