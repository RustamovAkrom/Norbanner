//! Window procedures and hooks only record what happened; the main loop
//! handles it afterwards. That keeps every handler free of re-entrancy:
//! Windows calls window procedures from inside many APIs the shell uses
//! (focusing, showing, resizing windows).

use std::{cell::RefCell, collections::VecDeque};

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    MouseMove {
        hwnd: isize,
        x: i32,
        y: i32,
    },
    MouseDown {
        hwnd: isize,
        x: i32,
        y: i32,
        right: bool,
    },
    MouseUp {
        hwnd: isize,
        x: i32,
        y: i32,
        right: bool,
    },
    Wheel {
        hwnd: isize,
        x: i32,
        y: i32,
        delta: i32,
    },
    MouseLeave {
        hwnd: isize,
    },
    Key {
        vk: u16,
        ctrl: bool,
        shift: bool,
        win: bool,
    },
    Char(char),
    Deactivated {
        hwnd: isize,
    },
    Command(String),
    /// A service posted its message (see `app::WM_*`).
    Service(u32),
    SettingChange {
        action: u32,
        area: String,
    },
    DisplayChange,
    Timer(usize),
    /// The Windows key was tapped on its own.
    SuperTap,
    /// Win+digit, if the settings say so: go to this desktop (0-based) while
    /// the Windows key is still held.
    Hop(usize),
    /// Ctrl+Win+digit: switch to this workspace (0-based).
    Workspace(usize),
    /// Win+digit: the bar's app with that place (0-based); with Shift,
    /// another window of it.
    AppKey {
        index: usize,
        new: bool,
    },
    /// The Windows key went down or up.
    WinKey(bool),
    /// Win+Space: the next keyboard language (+1), or the previous (−1).
    LanguageKey(i32),
    /// A volume key the shell took from Windows: +1, −1, or 0 for mute.
    VolumeKey(i32),
    Hotkey(i32),
    Foreground,
    /// The mouse moved somewhere on the screen (raw input): time to look
    /// where the pointer is.
    PointerMoved,
    /// Files dragged from another program are over the dashboard, or left.
    FilesOver(bool),
    /// Files, a picture or text were let go on the dashboard.
    FilesDropped(crate::draft::Taken),
    /// Something dragged from another program is over a desktop window, at a
    /// point of it (its pixels); `None`: it left.
    DeskDragged {
        hwnd: isize,
        at: Option<(i32, i32)>,
    },
    /// It was let go there, and Windows takes it to the Desktop folder. The
    /// files it had, if they are files.
    DeskDropped {
        hwnd: isize,
        at: (i32, i32),
        files: Vec<std::path::PathBuf>,
    },
    /// Files, a picture or text were let go on the mascot.
    MascotFed(crate::draft::Taken),
    WindowsChanged,
    /// The order of the windows on the screen changed.
    Reordered,
    TaskbarCreated,
    /// Time to see whether the graphics card is still there.
    CheckGpu,
    Quit,
}

thread_local! {
    static QUEUE: RefCell<VecDeque<Event>> = const { RefCell::new(VecDeque::new()) };
}

pub fn push(event: Event) {
    QUEUE.with(|q| {
        let mut q = q.borrow_mut();
        // Coalesce pointer motion: only the latest position matters.
        if let Event::MouseMove { hwnd, .. } = event
            && let Some(Event::MouseMove { hwnd: last, .. }) = q.back()
            && *last == hwnd
        {
            q.pop_back();
        }
        if matches!(
            event,
            Event::WindowsChanged | Event::Foreground | Event::Reordered
        ) && q.contains(&event)
        {
            return;
        }
        q.push_back(event);
    });
}

pub fn pop() -> Option<Event> {
    QUEUE.with(|q| q.borrow_mut().pop_front())
}
