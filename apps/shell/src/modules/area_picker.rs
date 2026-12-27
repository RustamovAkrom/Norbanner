//! Native screen-region selector used by the Screen Recorder: drag over the
//! part to record and let go. Escape or the right button cancels.
//!
//! Coordinates are physical virtual-screen pixels. A selection is constrained
//! to the monitor on which the drag begins, because one WGC item represents
//! one monitor.

use norbanner_core::geom::Rect;
use windows::{
    Win32::{
        Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
        Graphics::Gdi::{
            BeginPaint, CreateSolidBrush, DeleteObject, EndPaint, FillRect, FrameRect,
            GetMonitorInfoW, HDC, HMONITOR, InvalidateRect, MONITOR_DEFAULTTONEAREST, MONITORINFO,
            MonitorFromPoint, PAINTSTRUCT,
        },
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            Input::KeyboardAndMouse::{
                ReleaseCapture, SetCapture, SetFocus, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent,
                VK_ESCAPE,
            },
            WindowsAndMessaging::{
                CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GWLP_USERDATA,
                GetCursorPos, GetMessageW, GetSystemMetrics, GetWindowLongPtrW, IDC_CROSS,
                LWA_ALPHA, LWA_COLORKEY, LoadCursorW, RegisterClassW, SM_CXVIRTUALSCREEN,
                SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, SW_SHOW, SetCursor,
                SetForegroundWindow, SetLayeredWindowAttributes, SetWindowLongPtrW, ShowWindow,
                WM_DESTROY, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_PAINT,
                WM_RBUTTONDOWN, WM_SETCURSOR, WNDCLASSW, WS_EX_LAYERED, WS_EX_TOOLWINDOW,
                WS_EX_TOPMOST, WS_POPUP,
            },
        },
    },
    core::w,
};

const MIN_SELECTION: f32 = 8.0;
/// How much the screen around the selection dims (of 255).
const DIM: u8 = 100;
/// Painted where the screen shows through untouched: the selection.
const CLEAR: COLORREF = COLORREF(0x00FF_00FF);

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RegionSelection {
    /// Raw HMONITOR handle, valid for the current Windows session.
    pub monitor: isize,
    /// Physical monitor bounds in virtual-screen coordinates.
    pub monitor_rect: RECT,
    /// Selected rectangle in physical virtual-screen coordinates.
    pub rect: Rect,
}

struct PickerState {
    hwnd: HWND,
    virtual_screen: RECT,
    selection: Rect,
    drag_start: Option<(f32, f32)>,
    previous_front: HWND,
    capture_monitor: Option<(HMONITOR, RECT)>,
    running: bool,
    confirmed: bool,
}

impl PickerState {
    fn new() -> Result<Self, windows::core::Error> {
        let instance = unsafe { GetModuleHandleW(None)? };
        let left = unsafe { GetSystemMetrics(SM_XVIRTUALSCREEN) };
        let top = unsafe { GetSystemMetrics(SM_YVIRTUALSCREEN) };
        let right = left + unsafe { GetSystemMetrics(SM_CXVIRTUALSCREEN) };
        let bottom = top + unsafe { GetSystemMetrics(SM_CYVIRTUALSCREEN) };
        let virtual_screen = RECT {
            left,
            top,
            right,
            bottom,
        };

        let class = WNDCLASSW {
            lpfnWndProc: Some(Self::wndproc),
            hInstance: instance.into(),
            lpszClassName: w!("NorbannerRegionPicker"),
            hCursor: unsafe { LoadCursorW(None, IDC_CROSS)? },
            ..Default::default()
        };
        unsafe { RegisterClassW(&class) };

        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_LAYERED,
                w!("NorbannerRegionPicker"),
                w!("Select recording region"),
                WS_POPUP,
                left,
                top,
                right - left,
                bottom - top,
                None,
                None,
                Some(instance.into()),
                None,
            )?
        };
        unsafe { SetLayeredWindowAttributes(hwnd, CLEAR, DIM, LWA_ALPHA | LWA_COLORKEY)? };

        Ok(Self {
            hwnd,
            virtual_screen,
            selection: Rect::default(),
            drag_start: None,
            previous_front: unsafe {
                windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow()
            },
            capture_monitor: None,
            running: true,
            confirmed: false,
        })
    }

    fn bounds(&self) -> RECT {
        self.capture_monitor
            .map_or(self.virtual_screen, |(_, rect)| rect)
    }

    fn pointer(&self) -> (f32, f32) {
        let mut point = POINT::default();
        if unsafe { GetCursorPos(&mut point) }.is_ok() {
            (point.x as f32, point.y as f32)
        } else {
            (-1.0, -1.0)
        }
    }

    fn start_drag(&mut self, x: f32, y: f32) {
        if self.capture_monitor.is_none() {
            let monitor = unsafe {
                MonitorFromPoint(
                    POINT {
                        x: x as i32,
                        y: y as i32,
                    },
                    MONITOR_DEFAULTTONEAREST,
                )
            };
            if monitor.0.is_null() {
                return;
            }
            let mut info = MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            if !unsafe { GetMonitorInfoW(monitor, &mut info) }.as_bool() {
                return;
            }
            self.capture_monitor = Some((monitor, info.rcMonitor));
        }

        self.selection = Rect::default();
        self.drag_start = Some((x, y));
    }

    fn drag_to(&mut self, x: f32, y: f32) {
        let Some((start_x, start_y)) = self.drag_start else {
            return;
        };
        let bounds = self.bounds();
        let inside = |x: f32, y: f32| {
            (
                x.clamp(bounds.left as f32, bounds.right as f32),
                y.clamp(bounds.top as f32, bounds.bottom as f32),
            )
        };
        let (sx, sy) = inside(start_x, start_y);
        let (x, y) = inside(x, y);
        self.selection = Rect::new(sx.min(x), sy.min(y), (x - sx).abs(), (y - sy).abs());
    }

    /// Lets go of the drag: a selection starts the recording, a mere click
    /// waits for another try.
    fn finish_drag(&mut self) {
        self.drag_start = None;
        self.confirm();
        if !self.confirmed {
            self.selection = Rect::default();
            self.capture_monitor = None;
            self.running = true;
        }
    }

    fn confirm(&mut self) {
        self.confirmed = self.capture_monitor.is_some()
            && self.selection.w >= MIN_SELECTION
            && self.selection.h >= MIN_SELECTION;
        self.running = false;
    }

    fn cancel(&mut self) {
        self.confirmed = false;
        self.running = false;
    }

    fn paint(&self, dc: HDC) {
        let width = self.virtual_screen.right - self.virtual_screen.left;
        let height = self.virtual_screen.bottom - self.virtual_screen.top;
        let shown = self.selection.w >= 1.0 && self.selection.h >= 1.0;
        let hole = if shown {
            let left = self.virtual_screen.left as f32;
            let top = self.virtual_screen.top as f32;
            RECT {
                left: (self.selection.x - left) as i32,
                top: (self.selection.y - top) as i32,
                right: (self.selection.right() - left) as i32,
                bottom: (self.selection.bottom() - top) as i32,
            }
        } else {
            RECT::default()
        };
        // Around the hole, never over it: nothing flickers while dragging.
        let band = |left, top, right, bottom| RECT {
            left,
            top,
            right,
            bottom,
        };
        let around = [
            band(0, 0, width, hole.top),
            band(0, hole.bottom, width, height),
            band(0, hole.top, hole.left, hole.bottom),
            band(hole.right, hole.top, width, hole.bottom),
        ];
        unsafe {
            let dim = CreateSolidBrush(COLORREF(0x0020_2024));
            for rect in &around {
                let _ = FillRect(dc, rect, dim);
            }
            let _ = DeleteObject(dim.into());

            if shown {
                let clear = CreateSolidBrush(CLEAR);
                let _ = FillRect(dc, &hole, clear);
                let _ = DeleteObject(clear.into());
                let outline = CreateSolidBrush(COLORREF(0x00E7_C56A));
                let _ = FrameRect(dc, &hole, outline);
                let inner = band(hole.left + 1, hole.top + 1, hole.right - 1, hole.bottom - 1);
                let _ = FrameRect(dc, &inner, outline);
                let _ = DeleteObject(outline.into());
            }
        }
    }

    fn close(&mut self) {
        if self.hwnd.0.is_null() {
            return;
        }
        unsafe {
            let _ = ReleaseCapture();
            let _ = SetWindowLongPtrW(self.hwnd, GWLP_USERDATA, 0);
            let _ = DestroyWindow(self.hwnd);
            if !self.previous_front.is_invalid() {
                let _ = SetForegroundWindow(self.previous_front);
            }
        }
        self.hwnd = HWND::default();
    }

    fn run(&mut self) -> Result<Option<RegionSelection>, windows::core::Error> {
        unsafe {
            SetWindowLongPtrW(self.hwnd, GWLP_USERDATA, self as *mut Self as isize);
            let _ = ShowWindow(self.hwnd, SW_SHOW);
            let _ = SetForegroundWindow(self.hwnd);
            let _ = SetFocus(Some(self.hwnd));
            SetCapture(self.hwnd);
        }

        let mut message = windows::Win32::UI::WindowsAndMessaging::MSG::default();
        loop {
            if !self.running {
                break;
            }
            let result = unsafe { GetMessageW(&mut message, None, 0, 0) };
            if result.0 <= 0 {
                break;
            }
            unsafe {
                let _ = windows::Win32::UI::WindowsAndMessaging::TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }

        let selected = if self.confirmed {
            self.capture_monitor
                .map(|(monitor, monitor_rect)| RegionSelection {
                    monitor: monitor.0 as isize,
                    monitor_rect,
                    rect: self.selection,
                })
        } else {
            None
        };
        self.close();
        Ok(selected)
    }

    unsafe extern "system" fn wndproc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        _lparam: LPARAM,
    ) -> LRESULT {
        let ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut PickerState };
        if ptr.is_null() {
            return unsafe { DefWindowProcW(hwnd, msg, wparam, _lparam) };
        }
        let state = unsafe { &mut *ptr };
        match msg {
            WM_MOUSEMOVE => {
                let mut track = TRACKMOUSEEVENT {
                    cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                unsafe {
                    let _ = TrackMouseEvent(&mut track);
                }
                if state.drag_start.is_some() {
                    let (x, y) = state.pointer();
                    state.drag_to(x, y);
                    unsafe {
                        let _ = InvalidateRect(Some(hwnd), None, false);
                    }
                }
                LRESULT(0)
            }
            WM_LBUTTONDOWN => {
                let (x, y) = state.pointer();
                state.start_drag(x, y);
                unsafe {
                    SetCapture(hwnd);
                    let _ = InvalidateRect(Some(hwnd), None, false);
                }
                LRESULT(0)
            }
            WM_LBUTTONUP => {
                if state.drag_start.is_some() {
                    let (x, y) = state.pointer();
                    state.drag_to(x, y);
                    state.finish_drag();
                    unsafe {
                        let _ = ReleaseCapture();
                        if state.running {
                            let _ = InvalidateRect(Some(hwnd), None, false);
                        } else {
                            let _ = DestroyWindow(hwnd);
                        }
                    }
                }
                LRESULT(0)
            }
            WM_RBUTTONDOWN => {
                state.cancel();
                unsafe {
                    let _ = DestroyWindow(hwnd);
                }
                LRESULT(0)
            }
            WM_KEYDOWN if wparam.0 as u32 == VK_ESCAPE.0 as u32 => {
                state.cancel();
                unsafe {
                    let _ = DestroyWindow(hwnd);
                }
                LRESULT(0)
            }
            WM_SETCURSOR => {
                if let Ok(cursor) = unsafe { LoadCursorW(None, IDC_CROSS) } {
                    unsafe {
                        SetCursor(Some(cursor));
                    }
                }
                LRESULT(1)
            }
            WM_PAINT => {
                let mut paint = PAINTSTRUCT::default();
                let dc = unsafe { BeginPaint(hwnd, &mut paint) };
                state.paint(dc);
                unsafe {
                    let _ = EndPaint(hwnd, &paint);
                }
                LRESULT(0)
            }
            WM_DESTROY => {
                // The active GetMessage loop observes this state immediately
                // after DispatchMessage returns. Do not post WM_QUIT here:
                // the same thread is reused by WGC after the picker closes.
                state.running = false;
                LRESULT(0)
            }
            _ => unsafe { DefWindowProcW(hwnd, msg, wparam, _lparam) },
        }
    }
}

impl Drop for PickerState {
    fn drop(&mut self) {
        self.close();
    }
}

/// Opens the native area selector; `None` when cancelled.
pub fn select_region() -> Result<Option<RegionSelection>, windows::core::Error> {
    PickerState::new()?.run()
}
