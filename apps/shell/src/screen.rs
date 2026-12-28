//! One monitor's shell: a click-through, always-on-top window covering the
//! monitor, the frame and bar drawn around its edge and the drawers that
//! grow out of it.
//!
//! Input reaches the window only where the surface is: everywhere else the
//! window is made transparent to the mouse (`WS_EX_TRANSPARENT`), so
//! clicks go straight to the applications underneath.

use std::time::Instant;

use anyhow::Result;
use norbanner_config::{Config, Side};
use norbanner_core::{
    anim::{Anim, Curve},
    geom::Rect,
    sdf::{Blob, Scene},
};
use norbanner_theme::{Color, Palette};
use windows::{
    Win32::{
        Foundation::{COLORREF, HANDLE, HWND, LPARAM, LRESULT, RECT, WPARAM},
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            Input::KeyboardAndMouse::{
                GetKeyState, ReleaseCapture, SetCapture, TME_LEAVE, TRACKMOUSEEVENT,
                TrackMouseEvent, VK_CONTROL, VK_LWIN, VK_RWIN, VK_SHIFT,
            },
            WindowsAndMessaging::{
                CS_HREDRAW, CS_VREDRAW, CreateWindowExW, DefWindowProcW, DestroyWindow,
                GWL_EXSTYLE, GetWindowLongPtrW, GetWindowRect, HWND_TOPMOST, IDC_ARROW, LWA_ALPHA,
                LoadCursorW, MA_NOACTIVATE, RegisterClassW, SW_HIDE, SW_SHOWNOACTIVATE,
                SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW, SetLayeredWindowAttributes,
                SetPropW, SetWindowLongPtrW, SetWindowPos, ShowWindow, WA_INACTIVE, WM_ACTIVATE,
                WM_CHAR, WM_CLOSE, WM_DPICHANGED, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP,
                WM_MOUSEACTIVATE, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_RBUTTONDOWN, WM_RBUTTONUP,
                WM_SYSKEYDOWN, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE,
                WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT,
                WS_POPUP,
            },
        },
    },
    core::w,
};

use crate::{
    events::{self, Event},
    modules::{
        Drawer, Edge, Placement,
        bar::{self, BarState},
        battery, bluetooth,
        dashboard::{self, DashState},
        launcher::{self, LauncherState},
        lyrics, mixer,
        osd::{self, OsdState},
        place,
        session::{self, SessionState},
        tray, update, wifi, window_list,
    },
    render::{BlobScene, Gpu, Liquid, Picture, Surface},
    state::SystemState,
    tokens::Tokens,
    ui::{Ctx, Hit, HitKind, Ui},
};

/// Builds dashboard-specific tokens and caps their effective density to
/// the available monitor area. Layout and painting call the same helper so
/// measured geometry always matches the typography and spacing being drawn.
fn dashboard_tokens(
    config: &Config,
    screen_scale: f32,
    available: Rect,
    state: &SystemState,
) -> Tokens {
    let requested = Tokens::for_dashboard(config, screen_scale);
    let requested_ctx = Ctx {
        t: &requested,
        config,
        state,
    };
    let (width, height) = dashboard::size(&requested_ctx);
    let fit = (available.w * 0.96 / width.max(1.0))
        .min(available.h * 0.90 / height.max(1.0))
        .min(1.0);
    Tokens::with_density(
        config,
        crate::tokens::density(screen_scale) * config.dashboard.scale * fit,
    )
}

pub(crate) const CLASS: windows::core::PCWSTR = w!("NorbannerShellSurface");
/// Not in `WindowsAndMessaging` (it lives with the common controls).
const WM_MOUSELEAVE: u32 = 0x02A3;

/// Tells Windows that a window covering its whole monitor is not a
/// full-screen app. Otherwise it reports one (SHQueryUserNotificationState)
/// for as long as the shell runs, and wallpaper programs such as Wallpaper
/// Engine pause themselves for that. Set it before the window is shown.
fn not_a_full_screen_app(hwnd: HWND) {
    // SAFETY: Sets a property on our own window; Windows drops it with the
    // window.
    if let Err(e) = unsafe { SetPropW(hwnd, w!("NonRudeHWND"), Some(HANDLE(1 as _))) } {
        eprintln!("norbanner: the shell may count as a full-screen app: {e}");
    }
}

/// `depth` (logical) of the frame or the bar in whole pixels of a screen at
/// `scale`. What is drawn and what is reserved for the windows both use it:
/// at 125 % a frame of 10 is 12.5 pixels, and drawn like that beside windows
/// that end at 13 it left a line of wallpaper between them.
pub(crate) fn edge_px(depth: f32, scale: f32) -> i32 {
    (depth * scale).round() as i32
}

/// The hole for the windows in a `w`×`h` screen, with a bar `bar` deep on
/// `side` and a frame of `border` on the other edges.
fn hole(w: f32, h: f32, side: Side, bar: f32, border: f32) -> Rect {
    let on = |edge: Side| if side == edge { bar } else { border };
    let (left, top) = (on(Side::Left), on(Side::Top));
    Rect::new(
        left,
        top,
        (w - left - on(Side::Right)).max(0.0),
        (h - top - on(Side::Bottom)).max(0.0),
    )
}

/// How far past the screen the hole of a frame that does not show ends.
const FAR: f32 = 4000.0;

/// Between a panel and the screen's edge where there is no frame.
const PANEL_GAP: f32 = 8.0;

/// The middle of something `size` long as near to `along` as it can be
/// without leaving [`start`, `end`].
fn keep_within(start: f32, end: f32, along: f32, size: f32) -> f32 {
    let (low, high) = (start + size / 2.0, end - size / 2.0);
    if low > high {
        (start + end) / 2.0
    } else {
        along.clamp(low, high)
    }
}

/// A panel's shape without what is under the bar, which would show between
/// the pieces of a bar with no frame. `None` while none of it is out.
fn clear_of_bar(mut blob: Blob, bar: Side, inner: Rect) -> Option<Blob> {
    let r = &mut blob.rect;
    let (right, bottom) = (r.right(), r.bottom());
    match bar {
        Side::Left => {
            r.x = r.x.max(inner.x);
            r.w = right - r.x;
        }
        Side::Top => {
            r.y = r.y.max(inner.y);
            r.h = bottom - r.y;
        }
        Side::Right => r.w = right.min(inner.right()) - r.x,
        Side::Bottom => r.h = bottom.min(inner.bottom()) - r.y,
    }
    (r.w >= 1.0 && r.h >= 1.0).then_some(blob)
}

/// Whether Windows has `hwnd` somewhere other than `rect`: it moves and
/// resizes windows by itself as displays come, go, sleep or change scale.
pub(crate) fn out_of_place(hwnd: HWND, rect: RECT) -> bool {
    let mut now = RECT::default();
    // SAFETY: Reads our own window's rectangle into a local.
    unsafe { GetWindowRect(hwnd, &raw mut now) }.is_ok() && now != rect
}

fn lo(lparam: LPARAM) -> i32 {
    i32::from((lparam.0 & 0xffff) as u16 as i16)
}

fn hi(lparam: LPARAM) -> i32 {
    i32::from(((lparam.0 >> 16) & 0xffff) as u16 as i16)
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let id = hwnd.0 as isize;
    // Windows' own context menus (Open with, Send to) fill their submenus
    // from messages to their owner.
    if let Some(result) = crate::menu::forward(msg, wparam, lparam) {
        return result;
    }
    match msg {
        // The size comes from the monitor, not from what Windows suggests.
        WM_DPICHANGED => {
            events::push(Event::DisplayChange);
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let mut track = TRACKMOUSEEVENT {
                cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: hwnd,
                dwHoverTime: 0,
            };
            // SAFETY: Asks for WM_MOUSELEAVE on this window.
            unsafe {
                let _ = TrackMouseEvent(&mut track);
            }
            events::push(Event::MouseMove {
                hwnd: id,
                x: lo(lparam),
                y: hi(lparam),
            });
            LRESULT(0)
        }
        WM_LBUTTONDOWN | WM_RBUTTONDOWN => {
            // SAFETY: Keeps receiving the drag outside the window.
            unsafe { SetCapture(hwnd) };
            events::push(Event::MouseDown {
                hwnd: id,
                x: lo(lparam),
                y: hi(lparam),
                right: msg == WM_RBUTTONDOWN,
            });
            LRESULT(0)
        }
        WM_LBUTTONUP | WM_RBUTTONUP => {
            // SAFETY: Ends the capture begun on button down.
            unsafe {
                let _ = ReleaseCapture();
            }
            events::push(Event::MouseUp {
                hwnd: id,
                x: lo(lparam),
                y: hi(lparam),
                right: msg == WM_RBUTTONUP,
            });
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            events::push(Event::Wheel {
                hwnd: id,
                x: lo(lparam),
                y: hi(lparam),
                delta: i32::from(((wparam.0 >> 16) & 0xffff) as u16 as i16),
            });
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            events::push(Event::MouseLeave { hwnd: id });
            LRESULT(0)
        }
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        WM_KEYDOWN | WM_SYSKEYDOWN => {
            // SAFETY: Reads modifier state for this key message.
            let (ctrl, shift, win) = unsafe {
                (
                    GetKeyState(i32::from(VK_CONTROL.0)) < 0,
                    GetKeyState(i32::from(VK_SHIFT.0)) < 0,
                    GetKeyState(i32::from(VK_LWIN.0)) < 0 || GetKeyState(i32::from(VK_RWIN.0)) < 0,
                )
            };
            events::push(Event::Key {
                vk: wparam.0 as u16,
                ctrl,
                shift,
                win,
            });
            LRESULT(0)
        }
        WM_CHAR => {
            if let Some(c) = char::from_u32(wparam.0 as u32)
                && !c.is_control()
            {
                events::push(Event::Char(c));
            }
            LRESULT(0)
        }
        WM_ACTIVATE => {
            if (wparam.0 & 0xffff) as u32 == WA_INACTIVE {
                events::push(Event::Deactivated { hwnd: id });
            }
            LRESULT(0)
        }
        // Alt+F4 on a focused drawer must not close the shell.
        WM_CLOSE => LRESULT(0),
        // SAFETY: Default handling for everything else.
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

pub fn register_class() -> Result<()> {
    // SAFETY: Registers a window class with a static name and procedure.
    unsafe {
        let instance = GetModuleHandleW(None)?;
        let class = WNDCLASSW {
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(wndproc),
            hInstance: instance.into(),
            lpszClassName: CLASS,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            ..Default::default()
        };
        RegisterClassW(&class);
    }
    Ok(())
}

/// A drag in progress on a slider.
#[derive(Clone, Copy, Debug)]
pub struct Drag {
    pub rect: Rect,
    pub slider: crate::ui::Slider,
    /// The value follows the pointer's x instead of its y.
    pub horizontal: bool,
}

/// Where something dragged over the bar lands when let go.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BarDrop {
    /// Beside the pinned apps.
    Pins,
    /// In the app folder at this place.
    Folder(usize),
}

/// The screen edge the volume and brightness sliders use: the right one, or
/// the left one when the bar is on the right, so they never share a side.
#[must_use]
pub fn indicator_edge(bar: Side) -> Edge {
    if bar == Side::Right {
        Edge::Left
    } else {
        Edge::Right
    }
}

/// An app being dragged from the launcher, to be dropped on the bar.
#[derive(Clone, Debug)]
pub struct LaunchDrag {
    pub app_id: String,
    /// Where the press started, and where the pointer is now.
    pub from: (f32, f32),
    pub at: (f32, f32),
    /// Past the threshold: a drag, not a click.
    pub moving: bool,
}

/// A file pressed on the dashboard's shelf: moved a little, it is dragged
/// out of Norbanner.
#[derive(Clone, Debug)]
pub struct ShelfDrag {
    pub path: std::path::PathBuf,
    pub from: (f32, f32),
}

/// A pinned app being dragged along the bar to a new place.
#[derive(Clone, Copy, Debug)]
pub struct PinDrag {
    /// Its place among the bar's pins, as it moves.
    pub index: usize,
    /// Where the press started.
    pub from: (f32, f32),
    /// Past the threshold: a drag, not a click.
    pub moving: bool,
}

pub struct Screen {
    pub hwnd: HWND,
    pub monitor: isize,
    /// The monitor in physical virtual-screen pixels.
    pub rect: RECT,
    /// Physical pixels per logical pixel.
    pub scale: f32,
    surface: Surface,
    /// What was behind the window when a panel opened, for liquid glass.
    behind: Option<Picture>,
    /// A panel is open and what is behind it was looked at; and whether it
    /// shows live through the panel (under this veil) instead of as a
    /// picture.
    looked: bool,
    see_live: Option<f32>,
    pub dashboard: Drawer,
    pub launcher: Drawer,
    pub session: Drawer,
    pub osd: Drawer,
    /// The volume mixer, out of the OSD's side.
    pub mixer: Drawer,
    /// The small lyrics island at the top.
    pub lyrics: Drawer,
    /// The background apps bubble beside the tray button.
    pub tray: Drawer,
    /// The bubble about a newer version, at the bar's lower end.
    pub update: Drawer,
    /// The Wi-Fi panel beside the bar's network icon.
    pub wifi: Drawer,
    /// The Bluetooth panel beside the bar's Bluetooth icon.
    pub bluetooth: Drawer,
    /// The battery panel beside the bar's battery icon.
    pub battery: Drawer,
    /// The notification centre beside the bar's bell.
    pub inbox: Drawer,
    /// The keyboard languages beside the bar's indicator.
    pub keyboard: Drawer,
    /// Until when that bubble stays with the pointer elsewhere.
    pub keyboard_until: Option<Instant>,
    /// The panel listing an app's windows, beside its tile.
    pub windows: Drawer,
    /// Which app that panel lists, and the height it opens at.
    pub window_app: Option<(Rect, crate::state::DesktopApp)>,
    /// The bubble of an app folder, beside its tile.
    pub folder: Drawer,
    /// Independent floating panels activated by their own hover regions.
    pub quick_actions: Drawer,
    pub notifications: Drawer,
    pub quick_activation: crate::modules::panel_activation::PanelActivation,
    pub notification_activation: crate::modules::panel_activation::PanelActivation,
    /// The dashboard was opened by a shortcut or click, not hover: it stays
    /// until the pointer has been over it and left.
    pub dashboard_pinned: bool,
    /// The session bubble was opened by a click or a shortcut: it stays
    /// when the pointer leaves it.
    pub session_pinned: bool,
    /// The control centre was just closed by a click on its button: the
    /// pointer still over it does not open it again until it has left.
    pub session_dismissed: bool,
    /// A maximized window is on this screen.
    pub filled: bool,
    /// The screen's colour beside each corner of the windows' hole.
    pub corners: [[f32; 4]; 4],
    /// The intro or the Game Over covers the screen last frame.
    pub covered: bool,
    pub bar_state: BarState,
    pub dash_state: DashState,
    pub osd_state: OsdState,
    /// Another monitor continues past this edge: the pointer crosses it on
    /// its way there, so only resting on it opens something.
    pub right_shared: bool,
    pub left_shared: bool,
    /// Since when the pointer rests on the shared edge the sliders use.
    pub osd_dwell: Option<Instant>,
    /// The section's tab the pointer rests on, and since when.
    pub tab_dwell: Option<(crate::modules::dashboard::Page, Instant)>,
    /// The app the pointer rests on, and since when, before its windows' card.
    pub preview_dwell: Option<(String, Instant)>,
    pub top_shared: bool,
    /// Whether another monitor continues below.
    pub bottom_shared: bool,
    /// The bar's width while it slides in and out (non-persistent bar).
    bar_width: Anim,
    pub bar_hovered: bool,
    /// When the pointer left a bar that hides, until it goes.
    pub bar_left: Option<Instant>,
    /// Stable id of the monitor (device interface path), for `bar.monitors`.
    pub monitor_id: String,
    /// Whether Windows reports this as its main monitor.
    pub primary: bool,
    /// Whether this screen shows the bar (`bar.monitors`): without it, the
    /// frame fills the bar's edge and nothing of the bar is drawn or takes
    /// drops.
    pub show_bar: bool,
    /// 1 while a full-screen app is in front: the frame folds away.
    fullscreen: Anim,
    pub is_fullscreen: bool,
    pub hits: Vec<Hit>,
    /// The strips reserved along this monitor's edges.
    pub exclusive: crate::exclusive::Exclusive,
    /// Last frame's surface, in logical pixels, for hit testing.
    pub scene: Scene,
    pub placements: Placements,
    pub pointer: Option<(f32, f32)>,
    pub pressed: Option<crate::actions::Action>,
    pub drag: Option<Drag>,
    pub pin_drag: Option<PinDrag>,
    pub launch_drag: Option<LaunchDrag>,
    /// A file pressed on the shelf.
    pub shelf_drag: Option<ShelfDrag>,
    /// Something is held over the bar or a folder, which lights up.
    pub bar_drop: Option<BarDrop>,
    /// The desktop item held over the bar, and the pointer: it is drawn
    /// here, as the desktop itself is behind the bar.
    pub desk_ghost: Option<(String, (f32, f32))>,
    pub dirty: bool,
    /// Only what follows the music (the neon frame, the bar) has to be
    /// drawn again.
    pub tick: bool,
    transparent: bool,
    activatable: bool,
    hidden: bool,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Placements {
    pub dashboard: Placement,
    pub launcher: Placement,
    pub session: Placement,
    pub osd: Placement,
    pub mixer: Placement,
    pub lyrics: Placement,
    pub tray: Placement,
    pub update: Placement,
    pub wifi: Placement,
    pub bluetooth: Placement,
    pub battery: Placement,
    pub inbox: Placement,
    pub keyboard: Placement,
    pub windows: Placement,
    pub folder: Placement,
    /// Floating panels use the same liquid-glass backdrop and SDF surface path as drawers.
    pub quick_actions: Placement,
    pub notifications: Placement,
    /// The short notice, out of the Notification Center's corner.
    pub toast: Placement,
    /// Where each drawer would be fully open (for hover triggers).
    pub dashboard_open: Rect,
    pub osd_open: Rect,
    pub mixer_open: Rect,
    /// The same for the lyrics island, and for the second bar (the apps that
    /// do not fit) while it is the one to open.
    pub lyrics_open: Rect,
    pub strip_open: Option<Rect>,
    pub bar_width: f32,
    /// The screen without the bar and the frame: where the windows are.
    pub inner: Rect,
    pub border: f32,
    pub size: (f32, f32),
}

/// Places a floating panel in the shared SDF scene while it slides in/out.
fn floating_placement_from_corner(
    rect: Rect,
    progress: f32,
    radius: f32,
    corner: &str,
) -> Placement {
    let progress = progress.clamp(0.0, 1.0);
    if progress <= 0.001 || rect.w <= 1.0 || rect.h <= 1.0 {
        return Placement::default();
    }
    let width = rect.w * progress;
    let height = rect.h * progress;
    let x = if corner.ends_with("Left") {
        rect.x
    } else {
        rect.right() - width
    };
    let y = if corner.starts_with("top") {
        rect.y
    } else {
        rect.bottom() - height
    };
    Placement {
        content: rect,
        clip: rect,
        blob: Some(Blob {
            rect: Rect::new(x, y, width, height),
            radius: radius.min(width.min(height) * 0.5),
        }),
    }
}

impl Screen {
    /// Whether another panel that is out wants some of `rect`: a corner
    /// panel there gives way to it.
    pub fn another_panel_over(&self, rect: Rect) -> bool {
        let p = &self.placements;
        [
            (&self.dashboard, p.dashboard_open),
            (&self.launcher, p.launcher.content),
            (&self.session, p.session.content),
            (&self.osd, p.osd_open),
            (&self.mixer, p.mixer_open),
            (&self.tray, p.tray.content),
            (&self.wifi, p.wifi.content),
            (&self.bluetooth, p.bluetooth.content),
            (&self.battery, p.battery.content),
            (&self.windows, p.windows.content),
            (&self.folder, p.folder.content),
        ]
        .iter()
        .any(|(drawer, at)| drawer.wanted && at.w > 0.0 && at.intersects(rect))
    }

    /// Whether a point (logical) is over the bar's edge strip, where a
    /// dragged app is pinned. A bar that slides away still takes drops on
    /// its edge.
    pub fn over_bar(&self, x: f32, y: f32, side: norbanner_config::Side) -> bool {
        if !self.show_bar {
            return false;
        }
        let (w, h) = self.placements.size;
        let depth = self.placements.bar_width.max(32.0);
        match side {
            norbanner_config::Side::Left => x < depth,
            norbanner_config::Side::Right => x > w - depth,
            norbanner_config::Side::Top => y < depth,
            norbanner_config::Side::Bottom => y > h - depth,
        }
    }

    /// Whether the second bar, fully out, would be over `other`.
    pub fn strip_over(&self, other: Rect) -> bool {
        let gap = self.scene.smoothing;
        self.placements
            .strip_open
            .is_some_and(|strip| strip.intersects(other.inset(-gap)))
    }

    /// Whether a panel that is out leaves no place for the second bar.
    pub fn strip_blocked(&self) -> bool {
        let p = &self.placements;
        [
            (&self.dashboard, p.dashboard_open),
            (&self.osd, p.osd_open),
            (&self.mixer, p.mixer_open),
        ]
        .iter()
        .any(|(drawer, at)| drawer.wanted && self.strip_over(*at))
    }

    /// Where something let go at a logical point lands: a folder when over
    /// its tile or its open gallery, else the bar's pins. Nothing lands on
    /// a screen whose bar is hidden.
    pub fn drop_at(&self, x: f32, y: f32, side: Side) -> Option<BarDrop> {
        if !self.show_bar {
            return None;
        }
        let tile = self
            .bar_state
            .folder_tiles
            .iter()
            .find(|(r, k)| *k != bar::MORE && r.inset(-4.0).contains(x, y))
            .map(|(_, k)| *k);
        let gallery = self.bar_state.folder_open.filter(|&k| {
            k != bar::MORE && self.folder.wanted && self.placements.folder.clip.contains(x, y)
        });
        tile.or(gallery)
            .map(BarDrop::Folder)
            .or_else(|| self.over_bar(x, y, side).then_some(BarDrop::Pins))
    }

    pub fn new(gpu: &Gpu, monitor: isize, rect: RECT, scale: f32) -> Result<Self> {
        let width = rect.right - rect.left;
        let height = rect.bottom - rect.top;
        // SAFETY: Creates a top-level popup of our registered class; the
        // handle is destroyed in Drop.
        let hwnd = unsafe {
            let instance = GetModuleHandleW(None)?;
            let hwnd = CreateWindowExW(
                WS_EX_NOREDIRECTIONBITMAP
                    | WS_EX_TOOLWINDOW
                    | WS_EX_TOPMOST
                    | WS_EX_NOACTIVATE
                    | WS_EX_LAYERED
                    | WS_EX_TRANSPARENT,
                CLASS,
                w!("Norbanner"),
                WS_POPUP,
                rect.left,
                rect.top,
                width,
                height,
                None,
                None,
                Some(instance.into()),
                None,
            )?;
            // Layered (needed for click-through) at full opacity: what
            // shows is the composition swap chain's own alpha.
            SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA)?;
            not_a_full_screen_app(hwnd);
            hwnd
        };
        let surface = gpu.surface(hwnd, width as u32, height as u32)?;
        crate::dragdrop::register(hwnd);
        // SAFETY: Shows the window without taking the focus.
        unsafe {
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        }
        Ok(Self {
            hwnd,
            monitor,
            rect,
            scale,
            surface,
            behind: None,
            looked: false,
            see_live: None,
            dashboard: Drawer::default(),
            launcher: Drawer::default(),
            session: Drawer::default(),
            osd: Drawer::default(),
            mixer: Drawer::default(),
            wifi: Drawer::default(),
            bluetooth: Drawer::default(),
            battery: Drawer::default(),
            inbox: Drawer::default(),
            keyboard: Drawer::default(),
            keyboard_until: None,
            lyrics: Drawer::default(),
            tray: Drawer::default(),
            update: Drawer::default(),
            windows: Drawer::default(),
            folder: Drawer::default(),
            quick_actions: Drawer::default(),
            notifications: Drawer::default(),
            quick_activation: crate::modules::panel_activation::PanelActivation::default(),
            notification_activation: crate::modules::panel_activation::PanelActivation::default(),
            window_app: None,
            dashboard_pinned: false,
            session_pinned: false,
            session_dismissed: false,
            filled: false,
            corners: [[0.0; 4]; 4],
            covered: false,
            bar_state: BarState::default(),
            dash_state: DashState::default(),
            osd_state: OsdState::default(),
            right_shared: false,
            left_shared: false,
            osd_dwell: None,
            tab_dwell: None,
            preview_dwell: None,
            top_shared: false,
            bottom_shared: false,
            bar_width: Anim::new(-1.0),
            bar_hovered: false,
            bar_left: None,
            monitor_id: String::new(),
            primary: false,
            show_bar: true,
            fullscreen: Anim::new(0.0),
            is_fullscreen: false,
            hits: Vec::new(),
            exclusive: crate::exclusive::Exclusive::default(),
            scene: Scene::default(),
            placements: Placements::default(),
            pointer: None,
            pressed: None,
            drag: None,
            pin_drag: None,
            launch_drag: None,
            shelf_drag: None,
            bar_drop: None,
            desk_ghost: None,
            dirty: true,
            tick: false,
            transparent: true,
            activatable: false,
            hidden: false,
        })
    }

    pub fn id(&self) -> isize {
        self.hwnd.0 as isize
    }

    /// Moves to a new monitor rectangle and scale.
    pub fn relocate(&mut self, gpu: &Gpu, rect: RECT, scale: f32) -> Result<()> {
        self.rect = rect;
        self.scale = scale;
        let (w, h) = (rect.right - rect.left, rect.bottom - rect.top);
        // SAFETY: Moves our own window.
        unsafe {
            SetWindowPos(
                self.hwnd,
                Some(HWND_TOPMOST),
                rect.left,
                rect.top,
                w,
                h,
                SWP_NOACTIVATE,
            )?;
        }
        self.surface.resize(gpu, w as u32, h as u32)?;
        self.dirty = true;
        Ok(())
    }

    pub fn logical_size(&self) -> (f32, f32) {
        (
            (self.rect.right - self.rect.left) as f32 / self.scale,
            (self.rect.bottom - self.rect.top) as f32 / self.scale,
        )
    }

    /// Converts a point in this window's client pixels to logical pixels.
    pub fn to_logical(&self, x: i32, y: i32) -> (f32, f32) {
        (x as f32 / self.scale, y as f32 / self.scale)
    }

    pub fn set_fullscreen(&mut self, fullscreen: bool, anim_scale: f32, now: Instant) {
        if self.is_fullscreen == fullscreen {
            return;
        }
        self.is_fullscreen = fullscreen;
        self.fullscreen.set(
            if fullscreen { 1.0 } else { 0.0 },
            Curve::Emphasized,
            anim_scale,
            now,
        );
        if fullscreen {
            // The pointer is the game's from now on, not once the frame has
            // folded away: over a window of ours it would keep our arrow,
            // which a game that hides the pointer never takes off again.
            self.pressed = None;
            self.drag = None;
            self.update_transparency(None);
            self.set_activatable(false);
            self.dashboard.set(false, anim_scale, now);
            self.launcher.set(false, anim_scale, now);
            self.session.set(false, anim_scale, now);
            self.osd.set(false, anim_scale, now);
            self.mixer.set(false, anim_scale, now);
            self.lyrics.set(false, anim_scale, now);
            self.tray.set(false, anim_scale, now);
            self.update.set(false, anim_scale, now);
            self.wifi.set(false, anim_scale, now);
            self.bluetooth.set(false, anim_scale, now);
            self.battery.set(false, anim_scale, now);
            self.inbox.set(false, anim_scale, now);
            self.keyboard.set(false, anim_scale, now);
            self.keyboard_until = None;
            self.windows.set(false, anim_scale, now);
            self.folder.set(false, anim_scale, now);
            self.quick_actions.set(false, anim_scale, now);
            self.notifications.set(false, anim_scale, now);
            self.quick_activation.close();
            self.notification_activation.close();
        } else if self.hidden {
            // SAFETY: Shows our own window again without focusing it.
            unsafe {
                let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
            }
            self.hidden = false;
        }
        self.dirty = true;
    }

    /// Whether a panel is open. The lyrics and the update's bubble do not
    /// count: they may stay for hours.
    pub fn panel_wanted(&self) -> bool {
        [
            &self.dashboard,
            &self.launcher,
            &self.session,
            &self.osd,
            &self.mixer,
            &self.tray,
            &self.wifi,
            &self.bluetooth,
            &self.battery,
            &self.inbox,
            &self.keyboard,
            &self.windows,
            &self.folder,
            &self.quick_actions,
            &self.notifications,
        ]
        .iter()
        .any(|drawer| drawer.wanted)
    }

    /// Whether the window is still up over a full-screen app with nothing left
    /// to show: one more draw hides it, and the app is presented directly.
    pub fn lingers(&self, state: &SystemState, now: Instant) -> bool {
        self.is_fullscreen
            && !self.hidden
            && !self.osd.wanted
            && state.confirm_power.is_none()
            && !self.animating(now)
    }

    pub fn animating(&self, now: Instant) -> bool {
        self.dashboard.animating(now)
            || self.launcher.animating(now)
            || self.session.animating(now)
            || self.osd.animating(now)
            || self.mixer.animating(now)
            || self.lyrics.animating(now)
            || self.tray.animating(now)
            || self.update.animating(now)
            || self.wifi.animating(now)
            || self.bluetooth.animating(now)
            || self.battery.animating(now)
            || self.inbox.animating(now)
            || self.keyboard.animating(now)
            || self.windows.animating(now)
            || self.folder.animating(now)
            || self.quick_actions.animating(now)
            || self.notifications.animating(now)
            || self.dash_state.animating(now)
            || self.bar_width.animating(now)
            || self.fullscreen.animating(now)
            || self.bar_state.animating(now)
    }

    /// Whether logical `(x, y)` is on the bare frame (see
    /// [`norbanner_core::sdf::Scene::on_bare_frame`]).
    pub fn scene_bare_frame(&self, x: f32, y: f32) -> bool {
        !self.covered
            && self.scene.on_bare_frame(x, y)
            && !self.hits.iter().any(|h| h.rect.contains(x, y))
    }

    /// The point just inside the frame's hole nearest to logical `(x, y)`.
    pub fn scene_into_hole(&self, x: f32, y: f32) -> (f32, f32) {
        self.scene.into_hole(x, y, 3.0)
    }

    /// Whether the pointer at logical `(x, y)` belongs to the shell.
    pub fn owns(&self, x: f32, y: f32) -> bool {
        // The intro or the Game Over covers the whole screen. Under a
        // full-screen app nothing is the shell's. Floating panel triggers are
        // observed by the raw-pointer watcher: they stay click-through.
        self.covered
            || !self.is_fullscreen
                && (self.scene.contains(x, y) || self.hits.iter().any(|h| h.rect.contains(x, y)))
    }

    /// Whether this is Windows' main screen, where notices show.
    #[must_use]
    pub fn primary(&self) -> bool {
        self.rect.left == 0 && self.rect.top == 0
    }

    /// Whether the pointer rests on the short notice.
    #[must_use]
    pub fn notice_hovered(&self) -> bool {
        let toast = self.placements.toast;
        toast.blob.is_some()
            && self
                .pointer
                .is_some_and(|(x, y)| toast.content.contains(x, y))
    }

    /// Lets the mouse through everywhere except where the shell is.
    pub fn update_transparency(&mut self, cursor: Option<(f32, f32)>) {
        let owned = self.drag.is_some()
            || self.pressed.is_some()
            || cursor.is_some_and(|(x, y)| self.owns(x, y));
        let transparent = !owned;
        if transparent == self.transparent {
            return;
        }
        self.transparent = transparent;
        self.apply_styles();
    }

    /// Lets the window take the keyboard while the launcher or session
    /// menu is open.
    pub fn set_activatable(&mut self, activatable: bool) {
        if self.activatable == activatable {
            return;
        }
        self.activatable = activatable;
        self.apply_styles();
    }

    fn apply_styles(&self) {
        let mut style =
            WS_EX_NOREDIRECTIONBITMAP.0 | WS_EX_TOOLWINDOW.0 | WS_EX_TOPMOST.0 | WS_EX_LAYERED.0;
        if self.transparent {
            style |= WS_EX_TRANSPARENT.0;
        }
        if !self.activatable {
            style |= WS_EX_NOACTIVATE.0;
        }
        // SAFETY: Changes our own window's extended style.
        unsafe {
            if GetWindowLongPtrW(self.hwnd, GWL_EXSTYLE) as u32 != style {
                SetWindowLongPtrW(self.hwnd, GWL_EXSTYLE, style as isize);
            }
        }
    }

    /// Computes where everything goes this frame (logical pixels).
    pub fn layout(&mut self, ctx: &Ctx, launcher_state: &LauncherState, now: Instant) {
        let config = ctx.config;
        let t = ctx.t;
        let (w, h) = self.logical_size();
        let fs = self.fullscreen.value(now).clamp(0.0, 1.0);
        let whole = |depth: f32| edge_px(depth, self.scale) as f32 / self.scale;
        // A bar with a look of its own goes without the frame: the panels stand
        // beside it instead of growing out of it.
        let frameless = config.bar.frameless();
        let frame = config.frame_depth();
        let border = whole(frame * (1.0 - fs));
        if !self.show_bar {
            // No bar on this monitor: the hole closes to the frame alone
            // and none of the bar's old hit areas outlive it.
            self.bar_hovered = false;
            self.bar_state.clear();
        }
        let full_bar = bar::width_for(config, self.scale);
        let bar_target = if self.show_bar && (config.bar.persistent || self.bar_hovered) {
            full_bar
        } else {
            frame
        } * (1.0 - fs);
        if self.bar_width.target() < 0.0 || !self.show_bar {
            self.bar_width.snap(bar_target);
        } else {
            let curve = if bar_target > self.bar_width.target() {
                Curve::ExpressiveSlowEffects
            } else {
                Curve::Emphasized
            };
            self.bar_width
                .set(bar_target, curve, config.appearance.anim(), now);
        }
        let bar_w = whole(self.bar_width.value(now)).max(border);
        let inner = hole(w, h, config.bar.side, bar_w, border);
        let radius = t.rounding.extra_large;
        let k = config.border.smoothing;
        let bar_edge = Edge::from(config.bar.side);
        // `along` is a y on the left and right edges and an x on top and
        // bottom, so the middle of the hole flips axes with the bar.
        let center_along = match bar_edge {
            Edge::Left | Edge::Right => inner.y + inner.h / 2.0,
            Edge::Top | Edge::Bottom => inner.x + inner.w / 2.0,
        };
        // Keeps a bubble of `size` at `along` inside the frame, hugging the
        // hole's edges.
        let hug_along = |along: f32, size: f32| {
            let (start, end) = match bar_edge {
                Edge::Left | Edge::Right => (inner.y, inner.bottom()),
                Edge::Top | Edge::Bottom => (inner.x, inner.right()),
            };
            if frameless {
                // With no frame to hug, clear of the screen's edges.
                keep_within(start + PANEL_GAP, end - PANEL_GAP, along, size)
            } else {
                hug_range(start, end, along, size, radius)
            }
        };
        let melt = |placement: Placement, inner: Rect| {
            if frameless {
                placement
            } else {
                melt_into_frame(placement, inner)
            }
        };
        let along_of = |r: Rect| match bar_edge {
            Edge::Left | Edge::Right => r.center().1,
            Edge::Top | Edge::Bottom => r.center().0,
        };
        let hug = |r: Rect, size: f32| hug_along(along_of(r), size);
        // A bubble's extent along the bar: its height on a side bar, its
        // width on a top or bottom one.
        let across = |vertical: f32, horizontal: f32| match bar_edge {
            Edge::Left | Edge::Right => vertical,
            Edge::Top | Edge::Bottom => horizontal,
        };

        // The dashboard has its own density. Fit that density to the monitor
        // before measuring so the 70–150% Settings control never creates an
        // off-screen drawer on smaller displays.
        let dash_tokens = dashboard_tokens(config, self.scale, inner, ctx.state);
        let dash_ctx = Ctx {
            t: &dash_tokens,
            ..*ctx
        };
        let (dw, dh) = dashboard::animated_size(&dash_ctx, &self.dash_state, now);
        let (lw, lh) = launcher::size(ctx, launcher_state);
        let (sw, sh) = session::size(ctx, inner.h);
        let (ow, oh) = osd::size(ctx, self.monitor);
        let (yw, yh) = lyrics::size(ctx);
        let center_x = inner.x + inner.w / 2.0;
        let center_y = inner.y + inner.h / 2.0;
        let session_p = self.session.progress(now);
        // The session bubble comes out beside the power button; without one
        // in the bar, on the edge the sliders use.
        let side_edge = indicator_edge(config.bar.side);
        let (session_place, session_apart) = match self.bar_state.power {
            Some(button) => {
                let along = hug(button, across(sh, sw));
                (
                    melt(
                        place(inner, bar_edge, along, sw, sh, session_p, radius, k),
                        inner,
                    ),
                    false,
                )
            }
            None => (
                place(inner, side_edge, center_y, sw, sh, session_p, radius, k),
                true,
            ),
        };
        // The OSD sits beside a session menu on that edge when both are open.
        let session_room = if session_apart {
            sw * session_p.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let on_left = side_edge == Edge::Left;
        let osd_inner = Rect::new(
            if on_left {
                inner.x + session_room
            } else {
                inner.x
            },
            inner.y,
            inner.w - session_room,
            inner.h,
        );
        // The OSD, then the mixer out of its side toward the middle.
        // Where along the edge the sliders come out (the mixer beside them).
        let osd_y = match config.osd.position.as_str() {
            "top" => (inner.y + inner.h * 0.06 + oh / 2.0).min(center_y),
            "bottom" => (inner.bottom() - inner.h * 0.06 - oh / 2.0).max(center_y),
            _ => center_y,
        };
        let osd_place = place(
            osd_inner,
            side_edge,
            osd_y,
            ow,
            oh,
            self.osd.progress(now),
            radius,
            k,
        );
        let (mw, mh) = mixer::size(ctx);
        let osd_shown = if osd_place.blob.is_some() {
            osd_place.clip.w
        } else {
            0.0
        };
        let mixer_inner = Rect::new(
            if on_left {
                osd_inner.x + osd_shown
            } else {
                osd_inner.x
            },
            osd_inner.y,
            (osd_inner.w - osd_shown).max(0.0),
            osd_inner.h,
        );
        let mixer_place = place(
            mixer_inner,
            side_edge,
            osd_y,
            mw,
            mh,
            self.mixer.progress(now),
            radius,
            k,
        );
        // At the bar's far end, clear of the frame's corner.
        let update_place = {
            let (uw, uh) = update::size(ctx);
            let along = match bar_edge {
                Edge::Left | Edge::Right => inner.bottom() - radius - uh / 2.0,
                Edge::Top | Edge::Bottom => inner.right() - radius - uw / 2.0,
            };
            let progress = self.update.progress(now);
            place(inner, bar_edge, along, uw, uh, progress, radius, k)
        };
        // An app folder's gallery, or the second bar.
        let (folder_place, strip_open) = {
            let open = self.bar_state.folder_open;
            let anchor = open
                .and_then(|k| self.bar_state.folder_tiles.iter().find(|(_, n)| *n == k))
                .map_or(center_along, |(r, _)| along_of(*r));
            let progress = self.folder.progress(now);
            if open == Some(bar::MORE) {
                let upright = matches!(bar_edge, Edge::Left | Edge::Right);
                // Along all of the bar, clear of the frame's corners and of
                // the update's bubble, which may stay out for days.
                let span = |r: Rect| {
                    if upright {
                        (r.y, r.bottom())
                    } else {
                        (r.x, r.right())
                    }
                };
                let (start, mut end) = span(inner.inset(radius));
                let taken = update_place.blob.map(|_| span(update_place.content));
                if let Some((from, _)) = taken {
                    end = end.min(from - k);
                }
                let apps = self.bar_state.hidden.len();
                let room = (end - start).max(0.0);
                let (fw, fh) = crate::modules::folder::strip_size(ctx, apps, room, upright);
                let (size, thick) = if upright { (fh, fw) } else { (fw, fh) };
                // From its button on; back only as far as it has to.
                let from = anchor - thick / 2.0;
                let along = from.min(end - size).max(start) + size / 2.0;
                let at = |progress| {
                    let radius = radius.min(thick / 2.0);
                    place(inner, bar_edge, along, fw, fh, progress, radius, k)
                };
                (at(progress), Some(at(1.0).content))
            } else {
                let apps = open
                    .and_then(|k| config.bar.folders.get(k))
                    .map_or(0, |f| f.apps.len());
                let (fw, fh) = crate::modules::folder::size(ctx, apps);
                // Centred on its tile.
                let along = hug_along(anchor, across(fh, fw));
                let out = place(inner, bar_edge, along, fw, fh, progress, radius, k);
                (melt(out, inner), None)
            }
        };
        let corners = crate::modules::floating_panels::regions(
            (w, h),
            inner,
            &config.control_center,
            &ctx.state.notifications,
        );
        let floating_radius = ctx.t.rounding.large_increased;
        // The notice grows where the Notification Center does, over the
        // charger's and the timer's notices when those are in that corner.
        let primary = self.primary();
        let toast = match &ctx.state.notice {
            Some(notice) if primary => {
                use crate::modules::floating_panels::{in_corner, notice_corner};
                let corner = notice_corner(&config.control_center.corner);
                let lift = if corner != "bottomRight" {
                    0.0
                } else if ctx.state.timer_done.is_some() {
                    ctx.t.font.normal * 3.2 * 2.1 + 30.0
                } else if ctx
                    .state
                    .plug
                    .is_some_and(|(_, at)| at.elapsed() < battery::PLUG_SHOWN)
                {
                    ctx.t.font.normal * 2.9 + 30.0
                } else {
                    0.0
                };
                // As tall as the whole stack, and as far out as the one
                // that is furthest.
                let stack = || std::iter::once(notice).chain(&ctx.state.earlier);
                let (width, _) = notice.size(ctx.t);
                let (progress, shares) = crate::modules::notice::shares(stack(), now);
                let height = stack()
                    .zip(shares)
                    .map(|(n, share)| n.size(ctx.t).1 * share)
                    .sum();
                let rect = in_corner(inner, corner, (width, height), (0.0, lift));
                melt_into_frame(
                    floating_placement_from_corner(rect, progress, floating_radius, corner),
                    inner,
                )
            }
            _ => Placement::default(),
        };
        self.placements = Placements {
            toast,
            dashboard: {
                let edge = Edge::from(config.dashboard.side);
                let along = match edge {
                    Edge::Top | Edge::Bottom => center_x,
                    Edge::Left | Edge::Right => center_y,
                };
                place(
                    inner,
                    edge,
                    along,
                    dw,
                    dh,
                    self.dashboard.progress(now),
                    radius,
                    k,
                )
            },
            launcher: {
                let edge = Edge::from(config.launcher.side);
                let along = match edge {
                    Edge::Top | Edge::Bottom => center_x,
                    Edge::Left | Edge::Right => center_y,
                };
                place(
                    inner,
                    edge,
                    along,
                    lw,
                    lh,
                    self.launcher.progress(now),
                    radius,
                    k,
                )
            },
            session: session_place,
            tray: {
                let (tw, th) = tray::size(ctx);
                let along = hug_along(
                    self.bar_state.tray.map_or(center_along, along_of),
                    across(th, tw),
                );
                melt(
                    place(
                        inner,
                        bar_edge,
                        along,
                        tw,
                        th,
                        self.tray.progress(now),
                        radius,
                        k,
                    ),
                    inner,
                )
            },
            wifi: {
                let (fw, fh) = wifi::size(ctx);
                let along = hug_along(
                    self.bar_state
                        .network
                        .or(self.bar_state.power)
                        .map_or(center_along, along_of),
                    across(fh, fw),
                );
                melt(
                    place(
                        inner,
                        bar_edge,
                        along,
                        fw,
                        fh,
                        self.wifi.progress(now),
                        radius,
                        k,
                    ),
                    inner,
                )
            },
            bluetooth: {
                let (bw, bh) = bluetooth::size(ctx);
                let along = hug_along(
                    self.bar_state
                        .bluetooth
                        .or(self.bar_state.power)
                        .map_or(center_along, along_of),
                    across(bh, bw),
                );
                melt(
                    place(
                        inner,
                        bar_edge,
                        along,
                        bw,
                        bh,
                        self.bluetooth.progress(now),
                        radius,
                        k,
                    ),
                    inner,
                )
            },
            battery: {
                let (bw, bh) = battery::size(ctx);
                let along = hug_along(
                    self.bar_state.battery.map_or(center_along, along_of),
                    across(bh, bw),
                );
                melt(
                    place(
                        inner,
                        bar_edge,
                        along,
                        bw,
                        bh,
                        self.battery.progress(now),
                        radius,
                        k,
                    ),
                    inner,
                )
            },
            inbox: {
                let (bw, bh) = crate::modules::inbox::size(ctx);
                let along = hug_along(
                    self.bar_state.inbox.map_or(center_along, along_of),
                    across(bh, bw),
                );
                melt(
                    place(
                        inner,
                        bar_edge,
                        along,
                        bw,
                        bh,
                        self.inbox.progress(now),
                        radius,
                        k,
                    ),
                    inner,
                )
            },
            keyboard: {
                let (kw, kh) = crate::modules::keyboard::size(ctx);
                let along = hug_along(
                    self.bar_state.keyboard.map_or(center_along, along_of),
                    across(kh, kw),
                );
                melt(
                    place(
                        inner,
                        bar_edge,
                        along,
                        kw,
                        kh,
                        self.keyboard.progress(now),
                        radius,
                        k,
                    ),
                    inner,
                )
            },
            update: update_place,
            lyrics: place(
                inner,
                Edge::Top,
                center_x,
                yw.min(inner.w * 0.6),
                yh,
                self.lyrics.progress(now),
                yh / 2.0,
                k,
            ),
            windows: {
                let app = self.window_app.as_ref().map(|(_, app)| app);
                let (ww, wh) = window_list::size(ctx, app);
                // Centred on the app's tile.
                let along = hug_along(
                    self.window_app
                        .as_ref()
                        .map_or(center_along, |(r, _)| along_of(*r)),
                    across(wh, ww),
                );
                melt(
                    place(
                        inner,
                        bar_edge,
                        along,
                        ww,
                        wh,
                        self.windows.progress(now),
                        radius,
                        k,
                    ),
                    inner,
                )
            },
            folder: folder_place,
            osd: osd_place,
            mixer: mixer_place,
            quick_actions: melt_into_frame(
                floating_placement_from_corner(
                    corners.control,
                    self.quick_actions.progress(now),
                    floating_radius,
                    &config.control_center.corner,
                ),
                inner,
            ),
            notifications: melt_into_frame(
                floating_placement_from_corner(
                    corners.notices,
                    self.notifications.progress(now),
                    floating_radius,
                    crate::modules::floating_panels::notice_corner(&config.control_center.corner),
                ),
                inner,
            ),
            dashboard_open: match Edge::from(config.dashboard.side) {
                Edge::Top => Rect::new(center_x - dw / 2.0, inner.y, dw, dh),
                Edge::Bottom => Rect::new(center_x - dw / 2.0, inner.bottom() - dh, dw, dh),
                Edge::Left => Rect::new(inner.x, center_y - dh / 2.0, dw, dh),
                Edge::Right => Rect::new(inner.right() - dw, center_y - dh / 2.0, dw, dh),
            },
            osd_open: Rect::new(
                if on_left { inner.x } else { inner.right() - ow },
                osd_y - oh / 2.0,
                ow,
                oh,
            ),
            mixer_open: Rect::new(
                if on_left {
                    inner.x + ow
                } else {
                    inner.right() - ow - mw
                },
                (osd_y - mh / 2.0).clamp(inner.y, (inner.bottom() - mh).max(inner.y)),
                mw,
                mh,
            ),
            lyrics_open: {
                let lw = yw.min(inner.w * 0.6);
                Rect::new(center_x - lw / 2.0, inner.y, lw, yh)
            },
            strip_open,
            bar_width: bar_w,
            inner,
            border,
            size: (w, h),
        };
        if frameless {
            let p = &mut self.placements;
            for placement in [
                &mut p.dashboard,
                &mut p.launcher,
                &mut p.session,
                &mut p.osd,
                &mut p.mixer,
                &mut p.lyrics,
                &mut p.tray,
                &mut p.update,
                &mut p.wifi,
                &mut p.bluetooth,
                &mut p.battery,
                &mut p.inbox,
                &mut p.keyboard,
                &mut p.windows,
                &mut p.folder,
            ] {
                placement.blob = placement
                    .blob
                    .and_then(|blob| clear_of_bar(blob, config.bar.side, inner));
            }
        }
        let blobs: Vec<Blob> = [
            self.placements.dashboard,
            self.placements.launcher,
            self.placements.session,
            self.placements.osd,
            self.placements.mixer,
            self.placements.lyrics,
            self.placements.tray,
            self.placements.update,
            self.placements.wifi,
            self.placements.bluetooth,
            self.placements.battery,
            self.placements.inbox,
            self.placements.keyboard,
            self.placements.windows,
            self.placements.folder,
            self.placements.quick_actions,
            self.placements.notifications,
            self.placements.toast,
        ]
        .iter()
        .filter_map(|p| p.blob)
        .collect();
        self.scene = Scene {
            screen: Rect::new(0.0, 0.0, w, h),
            // Without a frame its hole is far past the screen on every side,
            // so neither it nor its edge, shadow or light ever shows.
            inner: if frameless {
                Rect::new(0.0, 0.0, w, h).inset(-FAR)
            } else {
                inner
            },
            inner_radius: if frameless {
                0.0
            } else {
                config.border.rounding * (1.0 - fs)
            },
            smoothing: k,
            blobs,
        };
    }

    /// Draws a frame.
    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &mut self,
        gpu: &Gpu,
        config: &Config,
        tokens: &Tokens,
        palette: &Palette,
        state: &SystemState,
        launcher_state: &LauncherState,
        session_state: &SessionState,
        now: Instant,
    ) -> Result<()> {
        let ctx = Ctx {
            t: tokens,
            config,
            state,
        };
        self.layout(&ctx, launcher_state, now);
        let fresh = self.dirty;
        self.dirty = false;
        self.tick = false;
        // Files can be let go anywhere on the open dashboard.
        let zone = self.placements.dashboard.clip.scale(self.scale);
        let (left, top) = (self.rect.left, self.rect.top);
        crate::dragdrop::set_zone(
            self.hwnd,
            (self.dashboard.wanted && zone.w > 1.0 && zone.h > 1.0).then(|| {
                [
                    left + zone.x as i32,
                    top + zone.y as i32,
                    left + zone.right() as i32,
                    top + zone.bottom() as i32,
                ]
            }),
        );

        let fs = self.fullscreen.value(now);
        let power_confirm = state.confirm_power.is_some();
        // What shows over a full-screen app too: the power confirmation, and
        // the sliders while the volume or the brightness changes.
        let over = power_confirm || self.osd.wanted;
        if self.is_fullscreen && fs >= 0.999 && !self.animating(now) && !over {
            if !self.hidden {
                // SAFETY: Hides our own window so the full-screen app can be
                // presented directly.
                unsafe {
                    let _ = ShowWindow(self.hwnd, SW_HIDE);
                }
                self.hidden = true;
            }
            return Ok(());
        }
        if over && self.hidden {
            // SAFETY: Shows our own window again without focusing it, over
            // an app that went topmost after it.
            unsafe {
                let _ = SetWindowPos(
                    self.hwnd,
                    Some(HWND_TOPMOST),
                    0,
                    0,
                    0,
                    0,
                    SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW,
                );
            }
            self.hidden = false;
        }

        let transparency = &config.appearance.transparency;
        let surface_alpha = if transparency.enabled {
            transparency.base
        } else {
            1.0
        };
        let surface = palette.surface.with_alpha(surface_alpha);
        let mut glass = crate::ui::glass(config, palette);
        let moving = crate::ui::desktop_moves(config, state);
        self.look_behind(gpu, glass.is_some(), moving);
        if let Some((look, _)) = &mut glass
            && crate::ui::still_wallpaper(config, state)
        {
            look.wallpaper =
                gpu.wallpaper_picture(&state.wallpaper, self.surface.width, self.surface.height);
        }
        let layer = card_layer(config, palette, state.backdrop.is_some(), glass.is_some());
        let s = self.scale;
        let physical = Scene {
            screen: self.scene.screen.scale(s),
            inner: self.scene.inner.scale(s),
            inner_radius: self.scene.inner_radius * s,
            smoothing: self.scene.smoothing * s,
            blobs: self
                .scene
                .blobs
                .iter()
                .map(|b| Blob {
                    rect: b.rect.scale(s),
                    radius: b.radius * s,
                })
                .collect(),
        };
        let blob_scene = BlobScene {
            scene: physical,
            color: surface,
            shadow: palette.shadow,
            shadow_size: 14.0 * s,
            shadow_alpha: 0.55 * (1.0 - fs),
            // Frosted glass: the blurred wallpaper under the theme's surface.
            glass: if config.appearance.glass() {
                state.backdrop.clone()
            } else {
                None
            },
            tint: 0.6,
            // A dark surface melts into dark windows and wallpapers: its edge
            // gets a thin line (light themes stand out on their own).
            outline: if is_dark(palette) {
                palette.outline_variant.fade(1.0 - fs)
            } else {
                palette.outline_variant.fade(0.0)
            },
            outline_width: (1.5 * s).max(1.0),
            neon: norbanner_theme::Color::rgba(0.0, 0.0, 0.0, 0.0),
            neon_width: 0.0,
            neon_reach: 0.0,
            filled: self.filled,
            corners: self.corners,
            liquid: glass.as_ref().map(|(look, _)| Liquid {
                behind: self.behind.clone(),
                veil: self.see_live.unwrap_or(0.0),
                // A frame the user wants solid stays so.
                shared: if look.solid < 0.95 {
                    self.openness()
                } else {
                    0.0
                },
                bezel: look.bezel * s,
                depth: look.depth * s,
                blur: look.blur * s,
                ..look.clone()
            }),
        };
        // The neon frame along the whole edge, bubbles included; not where
        // there is no frame around the windows.
        let mut blob_scene = blob_scene;
        if let Some(light) = crate::modules::neon::light(config, state, now)
            && self.scene.inner.w > 0.0
            && !(config.bar.frameless() && self.scene.blobs.is_empty())
        {
            // It goes with the frame, which a full-screen app has none of.
            blob_scene.neon = light.colour.fade(1.0 - fs);
            blob_scene.neon_width = (light.width * s).max(1.0);
            blob_scene.neon_reach = light.reach * s;
        }
        let parts = self.music_parts(config, state, &blob_scene, now);
        let in_parts = self.surface.in_parts(fresh, &parts);
        let placements = self.placements;
        // The main monitor sits at the virtual screen's origin.
        let primary = self.rect.left == 0 && self.rect.top == 0;
        // The area inside the frame, in logical pixels.
        let scene_inner = placements.inner;
        let dash_tokens = dashboard_tokens(config, self.scale, scene_inner, state);
        let bar_tokens = Tokens::for_bar(config, self.scale);
        let pointer = self.pointer;
        let pressed = self.pressed.is_some() || self.drag.is_some();
        let mut hits = Vec::new();
        let bar_state = &mut self.bar_state;
        let dash_state = &self.dash_state;
        let monitor = self.monitor;
        let show_bar = self.show_bar;
        let mixer_open = self.mixer.wanted;
        let window_app = self.window_app.clone();
        let open_folder = bar_state
            .folder_open
            .and_then(|k| config.bar.folders.get(k).cloned());
        let drop_hint = self.bar_drop;
        let ghost = self
            .launch_drag
            .as_ref()
            .filter(|d| d.moving)
            .map(|d| (d.app_id.clone(), d.at))
            .or_else(|| self.desk_ghost.clone());
        let quick_progress = self.quick_actions.progress(now);
        let notifications_progress = self.notifications.progress(now);
        let only = in_parts.then_some(parts.as_slice());
        gpu.frame(&mut self.surface, &blob_scene, 96.0 * s, only, |p| {
            p.glass = glass;
            let mut ui = Ui {
                p,
                pal: palette,
                t: tokens,
                config,
                state,
                hits: &mut hits,
                pointer,
                pressed,
                now,
                layer,
            };
            let (w, h) = placements.size;
            let bar_rect = match config.bar.side {
                Side::Left => Rect::new(0.0, 0.0, placements.bar_width, h),
                Side::Right => Rect::new(w - placements.bar_width, 0.0, placements.bar_width, h),
                Side::Top => Rect::new(0.0, 0.0, w, placements.bar_width),
                Side::Bottom => Rect::new(0.0, h - placements.bar_width, w, placements.bar_width),
            };
            if show_bar && placements.bar_width > config.frame_depth() + 1.0 {
                let full = bar::width(
                    bar_tokens.bar_inner,
                    config.frame_depth(),
                    bar_tokens.padding.small,
                );
                let reveal = ((placements.bar_width - config.frame_depth())
                    / (full - config.frame_depth()).max(1.0))
                .clamp(0.0, 1.0);
                ui.p.clip(bar_rect);
                let full_rect = match config.bar.side {
                    Side::Left => Rect::new(placements.bar_width - full, 0.0, full, h),
                    Side::Right => Rect::new(w - placements.bar_width, 0.0, full, h),
                    Side::Top => Rect::new(0.0, placements.bar_width - full, w, full),
                    Side::Bottom => Rect::new(0.0, h - placements.bar_width, w, full),
                };
                let before = ui.p.opacity;
                ui.p.opacity = before * reveal;
                let mut bar_ui = Ui {
                    p: &mut *ui.p,
                    pal: ui.pal,
                    t: &bar_tokens,
                    config: ui.config,
                    state: ui.state,
                    hits: &mut *ui.hits,
                    pointer: ui.pointer,
                    pressed: ui.pressed,
                    now: ui.now,
                    layer: ui.layer,
                };
                bar::draw(&mut bar_ui, full_rect, bar_state, monitor);
                ui.p.opacity = before;
                ui.p.unclip();
            } else {
                // Away: nothing of it is there to point at.
                bar_state.app_tiles.clear();
                bar_state.folder_tiles.clear();
            }
            // An app held over the bar: the bar lights up where it lands.
            if show_bar && drop_hint == Some(BarDrop::Pins) {
                let lit = bar_rect.inset(3.0);
                let radius = lit.w.min(lit.h) / 2.0;
                ui.p.glow(lit, radius, palette.primary.with_alpha(0.55), 14.0);
                ui.p.rect(lit, radius, palette.primary.with_alpha(0.14));
            }
            drawer(&mut ui, &placements.lyrics, lyrics::draw);
            // Under the other drawers: whatever opens over a corner panel
            // is seen and clicked first.
            {
                use crate::modules::floating_panels::{Panel, draw};
                for (panel, placement, progress) in [
                    (Panel::Control, placements.quick_actions, quick_progress),
                    (
                        Panel::Notices,
                        placements.notifications,
                        notifications_progress,
                    ),
                ] {
                    if let Some(blob) = placement.blob {
                        let shown = placement.clip.intersection(blob.rect);
                        draw(
                            &mut ui,
                            panel,
                            placement.content,
                            shown,
                            progress,
                            state,
                            &config.control_center,
                        );
                    }
                }
            }
            drawer(&mut ui, &placements.dashboard, |ui, r| {
                // Drawn with the dashboard's own size.
                let mut dash = Ui {
                    p: &mut *ui.p,
                    pal: ui.pal,
                    t: &dash_tokens,
                    config: ui.config,
                    state: ui.state,
                    hits: &mut *ui.hits,
                    pointer: ui.pointer,
                    pressed: ui.pressed,
                    now: ui.now,
                    layer: ui.layer,
                };
                dashboard::draw(&mut dash, r, dash_state);
            });
            if let Some(blob) = placements.launcher.blob {
                launcher::backdrop(&mut ui, blob, placements.launcher.content);
            }
            drawer(&mut ui, &placements.launcher, |ui, r| {
                launcher::draw(ui, r, launcher_state)
            });
            drawer(&mut ui, &placements.session, |ui, r| {
                session::draw(ui, r, session_state, monitor);
            });
            drawer(&mut ui, &placements.osd, |ui, r| {
                osd::draw(ui, r, monitor, mixer_open);
            });
            drawer(&mut ui, &placements.mixer, mixer::draw);
            drawer(&mut ui, &placements.update, update::draw);
            drawer(&mut ui, &placements.tray, tray::draw);
            drawer(&mut ui, &placements.wifi, wifi::draw);
            drawer(&mut ui, &placements.bluetooth, bluetooth::draw);
            drawer(&mut ui, &placements.battery, battery::draw);
            drawer(&mut ui, &placements.inbox, crate::modules::inbox::draw);
            drawer(
                &mut ui,
                &placements.keyboard,
                crate::modules::keyboard::draw,
            );
            let window_app = window_app.as_ref().map(|(_, app)| app);
            drawer(&mut ui, &placements.windows, |ui, r| {
                window_list::draw(ui, r, window_app, monitor);
            });
            drawer(&mut ui, &placements.folder, |ui, r| {
                if bar_state.folder_open == Some(bar::MORE) {
                    crate::modules::folder::draw_more(
                        ui,
                        r,
                        &bar_state.hidden,
                        matches!(config.bar.side, Side::Left | Side::Right),
                    );
                } else {
                    crate::modules::folder::draw(ui, r, open_folder.as_ref());
                }
            });
            // Held over a folder: its tile and its gallery light up.
            if let Some(BarDrop::Folder(k)) = drop_hint {
                if let Some((tile, _)) = bar_state.folder_tiles.iter().find(|(_, n)| *n == k) {
                    let radius = tile.w * 0.24;
                    ui.p.glow(*tile, radius, palette.primary.with_alpha(0.7), 10.0);
                    ui.p.outline(*tile, radius, 2.0, palette.primary);
                }
                if bar_state.folder_open == Some(k) {
                    let area = placements.folder.clip.inset(5.0);
                    let radius = tokens.rounding.large;
                    ui.p.rect(area, radius, palette.primary.with_alpha(0.12));
                    ui.p.outline(area, radius, 1.5, palette.primary.with_alpha(0.8));
                }
            }
            // The charger's notice, in the lower right corner of the main
            // screen.
            if primary {
                battery::plug_notice(&mut ui, scene_inner, now);
                session::timer_notice(&mut ui, scene_inner);
            }
            drawer(&mut ui, &placements.toast, crate::modules::notice::draw);
            // The app dragged out of the launcher follows the pointer.
            if let Some((app_id, (x, y))) = &ghost
                && let Some(image) = ui.state.icons.get(app_id)
            {
                let side = 44.0;
                let rect = Rect::new(x - side / 2.0, y - side / 2.0, side, side);
                ui.p.faded(0.85, |p| {
                    p.image_fit(crate::state::image_key(app_id), &image, rect);
                });
            }
            // The intro or the Game Over, over everything.
            if let Some(overlay) = state.overlay {
                let (w, h) = placements.size;
                crate::modules::overlay::draw(&mut ui, Rect::new(0.0, 0.0, w, h), overlay, now);
            }
            // The shut down / restart confirmation, over everything and with
            // the last hits, so it answers before the UI behind it. Every
            // screen dims; only the main screen shows the card with buttons.
            if let Some(confirm) = state.confirm_power {
                let (w, h) = placements.size;
                crate::modules::confirm::draw(
                    &mut ui,
                    Rect::new(0.0, 0.0, w, h),
                    confirm,
                    now,
                    self.primary,
                );
            }
        })?;
        self.hits = hits;
        Ok(())
    }

    /// The parts of the screen that follow the music, in physical pixels:
    /// the bar, and the frame's edge when its neon light is on. None while
    /// anything else shows or moves: then the whole screen is drawn.
    fn music_parts(
        &self,
        config: &Config,
        state: &SystemState,
        scene: &BlobScene,
        now: Instant,
    ) -> Vec<RECT> {
        let p = &self.placements;
        let busy = !self.scene.blobs.is_empty()
            || self.animating(now)
            || self.fullscreen.value(now) > 0.0
            || self.bar_drop.is_some()
            || self.desk_ghost.is_some()
            || self.launch_drag.is_some()
            || state.overlay.is_some()
            || state.confirm_power.is_some()
            || state.notice.is_some()
            || state.timer_done.is_some()
            || state
                .plug
                .is_some_and(|(_, at)| at.elapsed() < battery::PLUG_SHOWN * 2)
            || p.bar_width <= config.frame_depth() + 1.0;
        if busy {
            return Vec::new();
        }
        let (w, h) = p.size;
        let (wide, tall) = (self.surface.width as i32, self.surface.height as i32);
        let s = self.scale;
        // How far from the hole's edge the light reaches, to both sides.
        let clear = scene.liquid.as_ref().is_some_and(|l| l.clear);
        let light = if scene.neon.a <= 0.0 || config.bar.frameless() {
            None
        } else if clear {
            Some(scene.neon_width / s + 2.0)
        } else {
            // Falls off as e^-x: nothing is left of it there.
            Some(
                (6.0 + 10.0 * config.appearance.neon_expand.clamp(0.0, 3.0))
                    * config.appearance.neon_height.clamp(0.25, 4.0)
                    * 5.5,
            )
        };
        let inner = self.placements.inner;
        let bar = p.bar_width.ceil();
        let side = config.bar.side;
        // Each edge's strip, the round corners included.
        let deep = |outer: f32, edge: Side| {
            let lit = light.map_or(0.0, |l| outer + l + self.scene.inner_radius * 0.3 + 1.0);
            lit.max(if side == edge { bar } else { 0.0 })
        };
        let left = deep(inner.x, Side::Left);
        let top = deep(inner.y, Side::Top);
        let right = deep(w - inner.right(), Side::Right);
        let bottom = deep(h - inner.bottom(), Side::Bottom);
        let px = |v: f32| (v * s).ceil() as i32;
        let (l, t) = (px(left).min(wide), px(top).min(tall));
        let (r, b) = ((wide - px(right)).max(l), (tall - px(bottom)).max(t));
        let rect = |left, top, right, bottom| RECT {
            left,
            top,
            right,
            bottom,
        };
        [
            rect(0, 0, wide, t),
            rect(0, b, wide, tall),
            rect(0, t, l, b),
            rect(r, t, wide, b),
        ]
        .into_iter()
        .filter(|r| r.right > r.left && r.bottom > r.top)
        .collect()
    }

    /// Takes a picture of what is behind the window as a panel starts to
    /// open, before any of it shows, and drops it once all are closed. The
    /// lyrics and the update bubble stay for long: they are clear glass
    /// instead of an old picture. Over anything that may move (the wallpaper,
    /// an app) every panel shows it live: a picture would stand still.
    fn look_behind(&mut self, gpu: &Gpu, liquid: bool, moving: bool) {
        let panel = self.open_panels().next().map(|p| p.content);
        let Some(panel) = panel.filter(|_| liquid && !self.is_fullscreen) else {
            self.behind = None;
            self.looked = false;
            // The sliders over a full-screen app: it moves, so no picture.
            self.see_live = panel
                .filter(|_| liquid)
                .and_then(|_| crate::ui::live_veil(true, RECT::default()));
            return;
        };
        if !self.looked {
            self.looked = true;
            self.see_live = crate::ui::live_veil(moving, self.settled(panel));
        }
        if self.see_live.is_some() {
            self.behind = None;
        } else if self.behind.is_none() {
            self.behind = norbanner_shell::wallpaper::snapshot(self.rect)
                .and_then(|image| gpu.picture(&image, image.width, image.height));
        }
    }

    /// The panels that show now, closing ones too.
    fn open_panels(&self) -> impl Iterator<Item = &Placement> {
        let p = &self.placements;
        [
            &p.dashboard,
            &p.launcher,
            &p.session,
            &p.osd,
            &p.mixer,
            &p.tray,
            &p.wifi,
            &p.bluetooth,
            &p.battery,
            &p.inbox,
            &p.windows,
            &p.folder,
            &p.keyboard,
            &p.quick_actions,
            &p.notifications,
        ]
        .into_iter()
        .filter(|p| p.blob.is_some())
    }

    /// How far out the panel that is most open is, 0 to 1.
    fn openness(&self) -> f32 {
        self.open_panels()
            .filter(|p| p.content.w > 1.0 && p.content.h > 1.0)
            .map(|p| (p.clip.w * p.clip.h) / (p.content.w * p.content.h))
            .fold(0.0, f32::max)
            .clamp(0.0, 1.0)
    }

    /// Where the open panels show live what is behind them, in logical
    /// pixels: the desktop keeps its icons and widgets out of there, so
    /// their words do not mix with the panel's.
    pub fn see_through(&self) -> Vec<Rect> {
        if self.see_live.is_none() {
            return Vec::new();
        }
        let inner = self.placements.inner;
        self.open_panels()
            .filter_map(|p| p.blob)
            .filter_map(|blob| {
                let r = blob.rect;
                let (x, y) = (r.x.max(inner.x), r.y.max(inner.y));
                let (w, h) = (
                    r.right().min(inner.right()) - x,
                    r.bottom().min(inner.bottom()) - y,
                );
                (w > 1.0 && h > 1.0).then(|| Rect::new(x, y, w, h))
            })
            .collect()
    }

    /// Where a panel that is still coming out of the frame ends up, in screen
    /// pixels.
    fn settled(&self, panel: Rect) -> RECT {
        let inner = self.placements.inner;
        let (w, h) = (panel.w.min(inner.w), panel.h.min(inner.h));
        let x = panel.x.clamp(inner.x, (inner.right() - w).max(inner.x));
        let y = panel.y.clamp(inner.y, (inner.bottom() - h).max(inner.y));
        let at = Rect::new(x, y, w, h).scale(self.scale);
        RECT {
            left: self.rect.left + at.x as i32,
            top: self.rect.top + at.y as i32,
            right: self.rect.left + at.right() as i32,
            bottom: self.rect.top + at.bottom() as i32,
        }
    }

    /// The topmost hit region under the pointer.
    pub fn hit_at(&self, x: f32, y: f32, want: impl Fn(&HitKind) -> bool) -> Option<&Hit> {
        self.hits
            .iter()
            .rev()
            .find(|h| h.rect.contains(x, y) && want(&h.kind))
    }
}

/// Whether the theme is dark (its surface is), however the mode was chosen.
fn is_dark(palette: &Palette) -> bool {
    let s = palette.surface;
    0.2126 * s.r + 0.7152 * s.g + 0.0722 * s.b < 0.5
}

/// The colour of the cards inside drawers: opaque under liquid glass, faded
/// by the card opacity setting while transparency is on, and a little
/// see-through over the blurred wallpaper otherwise.
fn card_layer(config: &Config, palette: &Palette, backdrop: bool, glass: bool) -> Color {
    let transparency = &config.appearance.transparency;
    if glass {
        palette.surface_container_high
    } else if transparency.enabled {
        let card = if backdrop {
            palette.surface_container_highest
        } else {
            palette.surface_container
        };
        card.fade(transparency.layers)
    } else if backdrop {
        palette.surface_container_highest.fade(0.45)
    } else {
        palette.surface_container
    }
}

/// `along` kept inside [`start`, `end`] with room for `size`, melting into an
/// edge near its ends.
fn hug_range(start: f32, end: f32, along: f32, size: f32, radius: f32) -> f32 {
    let low = start + size / 2.0;
    let high = end - size / 2.0;
    if low > high {
        return start + (end - start) / 2.0;
    }
    let along = along.clamp(low, high);
    if along > high - radius * 1.5 {
        high
    } else if along < low + radius * 1.5 {
        low
    } else {
        along
    }
}

/// A side bubble that reaches the frame's top or bottom continues into it,
/// so the surface joins them with a smooth curve instead of a cut.
fn melt_into_frame(mut placement: Placement, inner: Rect) -> Placement {
    const REACH: f32 = 200.0;
    if let Some(blob) = &mut placement.blob {
        if blob.rect.bottom() >= inner.bottom() - 0.5 {
            blob.rect.h += REACH;
        }
        if blob.rect.y <= inner.y + 0.5 {
            blob.rect.y -= REACH;
            blob.rect.h += REACH;
        }
        if blob.rect.right() >= inner.right() - 0.5 {
            blob.rect.w += REACH;
        }
        if blob.rect.x <= inner.x + 0.5 {
            blob.rect.x -= REACH;
            blob.rect.w += REACH;
        }
    }
    placement
}

fn drawer(ui: &mut Ui, placement: &Placement, f: impl FnOnce(&mut Ui, Rect)) {
    if placement.blob.is_none() || placement.clip.w < 1.0 || placement.clip.h < 1.0 {
        return;
    }
    ui.p.clip(placement.clip);
    let hits_before = ui.hits.len();
    f(ui, placement.content);
    // Only what shows can be clicked.
    let clip = placement.clip;
    for hit in &mut ui.hits[hits_before..] {
        let r = hit.rect;
        let x = r.x.max(clip.x);
        let y = r.y.max(clip.y);
        let right = r.right().min(clip.right());
        let bottom = r.bottom().min(clip.bottom());
        hit.rect = Rect::new(x, y, (right - x).max(0.0), (bottom - y).max(0.0));
    }
    ui.p.unclip();
}

impl Drop for Screen {
    fn drop(&mut self) {
        crate::dragdrop::unregister(self.hwnd);
        // SAFETY: Destroys our own window.
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

#[cfg(test)]
mod perf;

#[cfg(test)]
mod preview;

#[cfg(test)]
mod tests {
    use super::*;

    /// Screens people have: sizes and Windows' scales, common and odd.
    const SIZES: [(i32, i32); 12] = [
        (1280, 720),
        (1366, 768),
        (1440, 900),
        (1536, 864),
        (1600, 900),
        (1920, 1080),
        (1920, 1200),
        (2256, 1504),
        (2560, 1600),
        (2880, 1800),
        (3440, 1440),
        (3840, 2160),
    ];
    const SCALES: [f32; 10] = [1.0, 1.1, 1.2, 1.25, 1.33, 1.5, 1.75, 2.0, 2.25, 3.0];
    const SIDES: [Side; 4] = [Side::Left, Side::Right, Side::Top, Side::Bottom];

    /// The hole in pixels, as `layout` and `draw` make it.
    fn hole_px(size: (i32, i32), scale: f32, side: Side, bar: f32, border: f32) -> Rect {
        let whole = |depth: f32| edge_px(depth, scale) as f32 / scale;
        let (w, h) = (size.0 as f32 / scale, size.1 as f32 / scale);
        hole(w, h, side, whole(bar), whole(border)).scale(scale)
    }

    #[test]
    fn the_frame_ends_where_the_windows_start_on_every_screen() {
        for size in SIZES {
            for scale in SCALES {
                for side in SIDES {
                    for depth in 4..=60 {
                        let (bar, border) = (depth as f32 * 1.37 + 40.0, depth as f32 * 0.5);
                        let r = hole_px(size, scale, side, bar, border);
                        let px = |edge| edge_px(if side == edge { bar } else { border }, scale);
                        let drawn = [r.x, r.y, r.right(), r.bottom()];
                        let reserved = [
                            px(Side::Left),
                            px(Side::Top),
                            size.0 - px(Side::Right),
                            size.1 - px(Side::Bottom),
                        ];
                        for (drawn, reserved) in drawn.into_iter().zip(reserved) {
                            assert!(
                                (drawn - reserved as f32).abs() < 0.01,
                                "{size:?} at {scale}, {side:?}: {drawn} for {reserved}"
                            );
                        }
                    }
                }
            }
        }
    }

    /// The same on the graphics card: every pixel from the screen's edge to
    /// the windows is covered.
    #[test]
    #[ignore = "draws at many screen sizes; needs a GPU"]
    fn no_wallpaper_shows_beside_the_frame() -> Result<()> {
        use windows::Win32::UI::WindowsAndMessaging::WINDOW_EX_STYLE;
        let gpu = Gpu::new()?;
        // SAFETY: A window of our own, never shown and destroyed here.
        let hwnd = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("Static"),
                w!("NorbannerTest"),
                WS_POPUP,
                0,
                0,
                10,
                10,
                None,
                None,
                None,
                None,
            )?
        };
        let mut surface = gpu.surface(hwnd, 10, 10)?;
        let mut see_through = |size: (i32, i32), inner: Rect, frame: [i32; 4]| -> Result<u8> {
            surface.resize(&gpu, size.0 as u32, size.1 as u32)?;
            let scene = BlobScene {
                scene: Scene {
                    screen: Rect::new(0.0, 0.0, size.0 as f32, size.1 as f32),
                    inner,
                    inner_radius: 20.0,
                    smoothing: 18.0,
                    blobs: Vec::new(),
                },
                color: norbanner_theme::Color::rgba(0.2, 0.2, 0.2, 1.0),
                ..BlobScene::default()
            };
            gpu.frame(&mut surface, &scene, 96.0, None, |_| {})?;
            // The frame drawn is the other buffer now.
            gpu.frame_parts(&mut surface, 96.0, &[], |_| {})?;
            let image = surface.pixels(&gpu)?;
            let alpha = |x: i32, y: i32| image.bgra[((y * size.0 + x) * 4 + 3) as usize];
            let (cx, cy) = (size.0 / 2, size.1 / 2);
            let [left, top, right, bottom] = frame;
            let across = (0..left).chain(right..size.0).map(|x| alpha(x, cy));
            let down = (0..top).chain(bottom..size.1).map(|y| alpha(cx, y));
            Ok(255 - across.chain(down).min().unwrap_or(255))
        };
        let mut count = 0;
        for size in SIZES {
            for scale in SCALES {
                for side in SIDES {
                    let (bar, border) = (58.3, 10.0);
                    let px = |edge| edge_px(if side == edge { bar } else { border }, scale);
                    let frame = [
                        px(Side::Left),
                        px(Side::Top),
                        size.0 - px(Side::Right),
                        size.1 - px(Side::Bottom),
                    ];
                    let gap = see_through(size, hole_px(size, scale, side, bar, border), frame)?;
                    assert!(gap <= 1, "{size:?} at {scale}, {side:?}: {gap}/255 shows");
                    count += 1;
                }
            }
        }
        // What it was before: the frame drawn at its fraction of a pixel.
        let size = (1920, 1080);
        let old = hole(1536.0, 864.0, Side::Left, 58.0, 10.0).scale(1.25);
        let gap = see_through(size, old, [73, 13, 1920 - 13, 1080 - 13])?;
        println!("{count} screens covered; unrounded at 125 %: {gap}/255 of the wallpaper shows");
        assert!(gap > 60);
        drop(surface);
        // SAFETY: The window made above.
        unsafe { DestroyWindow(hwnd)? };
        Ok(())
    }

    /// A panel or a menu looks like its theme whatever it opens over, an
    /// app's window or the desktop, live or as a picture: light in a light one, dark in a dark one.
    #[test]
    #[ignore = "draws every kind of glass; needs a GPU"]
    fn glass_keeps_the_themes_colour_over_anything() -> Result<()> {
        use norbanner_theme::{Theme, Variant};
        use windows::Win32::UI::WindowsAndMessaging::WINDOW_EX_STYLE;
        let gpu = Gpu::new()?;
        // SAFETY: A window of our own, never shown and destroyed here.
        let hwnd = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("Static"),
                w!("NorbannerTest"),
                WS_POPUP,
                0,
                0,
                10,
                10,
                None,
                None,
                None,
                None,
            )?
        };
        let (w, h) = (640_u32, 480_u32);
        let mut surface = gpu.surface(hwnd, w, h)?;
        let flat = |v: u8| norbanner_shell::icons::IconImage {
            width: 64,
            height: 64,
            bgra: [v, v, v, 255].repeat(64 * 64),
        };
        let panel = Rect::new(60.0, 160.0, 380.0, 150.0);
        let mut off_by = [0_u8; 2];
        for dark in [false, true] {
            for wall in [None, Some(0_u8), Some(255)] {
                let wallpaper = wall.and_then(|v| gpu.picture(&flat(v), w, h));
                for (style, tint, menu, behind) in ["soft", "pane", "clear"]
                    .into_iter()
                    .flat_map(|style| [0.0, 0.23, 1.0].map(|tint| (style, tint)))
                    .flat_map(|(style, tint)| [(style, tint, false), (style, tint, true)])
                    // Live, and over a picture of what is behind.
                    .flat_map(|kind| [None, Some(0), Some(128), Some(255)].map(|v| (kind, v)))
                    .map(|((style, tint, menu), behind)| (style, tint, menu, behind))
                {
                    let palette =
                        Theme::from_source(0x0030_60d0, dark, Variant::Monochrome).palette;
                    let look = Liquid {
                        clear: style == "clear",
                        frosted: style == "pane",
                        wallpaper: wallpaper.clone().filter(|_| !menu),
                        behind: behind.and_then(|v| gpu.picture(&flat(v), w, h)),
                        veil: if behind.is_none() {
                            crate::ui::VEIL
                        } else {
                            0.0
                        },
                        ..crate::ui::liquid(tint, palette.surface)
                    };
                    let scene = BlobScene {
                        scene: Scene {
                            screen: Rect::new(0.0, 0.0, w as f32, h as f32),
                            inner: Rect::new(60.0, 10.0, 570.0, 460.0),
                            inner_radius: 20.0,
                            smoothing: 18.0,
                            blobs: vec![norbanner_core::sdf::Blob {
                                rect: panel,
                                radius: 20.0,
                            }],
                        },
                        color: palette.surface,
                        liquid: Some(look.clone()),
                        ..BlobScene::default()
                    };
                    for _ in 0..2 {
                        if menu {
                            gpu.frame_clear(&mut surface, 96.0, |p| {
                                p.glass = Some((look.clone(), palette.surface));
                                p.lens(panel, 14.0);
                            })?;
                        } else {
                            gpu.frame(&mut surface, &scene, 96.0, None, |_| {})?;
                        }
                    }
                    let image = surface.pixels(&gpu)?;
                    let at = (235 * w + 250) as usize * 4;
                    let (seen, alpha) = (image.bgra[at + 1], image.bgra[at + 3]);
                    // Over a black window and over a white one.
                    let over = [seen, seen.saturating_add(255 - alpha)];
                    let theme = palette.surface.g * 255.0;
                    let worst = over
                        .map(|v| (f32::from(v) - theme).abs() as u8)
                        .into_iter()
                        .max()
                        .unwrap_or(0);
                    if worst > 30 {
                        println!(
                            "dark {dark} wall {wall:?} {style} {tint} menu {menu} behind {behind:?}: {over:?} theme {theme}"
                        );
                    }
                    let most = &mut off_by[usize::from(dark)];
                    *most = worst.max(*most);
                }
            }
        }
        println!(
            "furthest from the theme: light {}, dark {}",
            off_by[0], off_by[1]
        );
        drop(surface);
        // SAFETY: The window made above.
        unsafe { DestroyWindow(hwnd)? };
        assert!(off_by[0] <= 30 && off_by[1] <= 30, "{off_by:?}");
        Ok(())
    }

    #[test]
    fn the_shell_window_is_not_a_full_screen_app() -> Result<()> {
        use windows::Win32::UI::WindowsAndMessaging::{GetPropW, WINDOW_EX_STYLE};
        // SAFETY: A window of our own, never shown and destroyed here.
        unsafe {
            let hwnd = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("Static"),
                w!("NorbannerTest"),
                WS_POPUP,
                0,
                0,
                10,
                10,
                None,
                None,
                None,
                None,
            )?;
            not_a_full_screen_app(hwnd);
            assert!(!GetPropW(hwnd, w!("NonRudeHWND")).0.is_null());
            DestroyWindow(hwnd)?;
        }
        Ok(())
    }

    #[test]
    fn a_bubble_hugs_the_edges_of_its_axis() {
        // In the middle it stays; near an end it melts into the edge.
        assert_eq!(hug_range(0.0, 100.0, 50.0, 20.0, 10.0), 50.0);
        assert_eq!(hug_range(0.0, 100.0, 2.0, 20.0, 10.0), 10.0);
        assert_eq!(hug_range(0.0, 100.0, 98.0, 20.0, 10.0), 90.0);
        // A bubble bigger than the axis is centred.
        assert_eq!(hug_range(0.0, 100.0, 50.0, 200.0, 10.0), 50.0);
    }

    #[test]
    fn the_card_opacity_setting_reaches_the_cards_with_or_without_a_wallpaper() {
        let palette = Palette {
            surface_container: Color::rgba(0.1, 0.1, 0.1, 1.0),
            surface_container_high: Color::rgba(0.2, 0.2, 0.2, 1.0),
            surface_container_highest: Color::rgba(0.3, 0.3, 0.3, 1.0),
            ..Palette::default()
        };
        let mut config = Config::default();
        assert_eq!(
            card_layer(&config, &palette, false, false),
            palette.surface_container
        );
        assert_eq!(
            card_layer(&config, &palette, true, false),
            palette.surface_container_highest.fade(0.45)
        );
        config.appearance.transparency.enabled = true;
        config.appearance.transparency.layers = 0.1;
        assert_eq!(
            card_layer(&config, &palette, false, false),
            palette.surface_container.fade(0.1)
        );
        assert_eq!(
            card_layer(&config, &palette, true, false),
            palette.surface_container_highest.fade(0.1)
        );
        assert_eq!(
            card_layer(&config, &palette, true, true),
            palette.surface_container_high
        );
        assert_eq!(
            card_layer(&config, &palette, false, true),
            palette.surface_container_high
        );
    }
}
