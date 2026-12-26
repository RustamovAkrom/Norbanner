//! Windows' own file picker, for choosing a program or shortcut to pin to
//! the bar (a game's launcher, a script).

use windows::{
    Win32::{
        Foundation::HWND,
        System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, CoTaskMemFree},
        UI::{
            Shell::{
                Common::COMDLG_FILTERSPEC, FILEOPENDIALOGOPTIONS, FOS_FILEMUSTEXIST,
                FOS_FORCEFILESYSTEM, FOS_NODEREFERENCELINKS, FOS_PICKFOLDERS, FileOpenDialog,
                IFileOpenDialog, SIGDN_FILESYSPATH,
            },
            WindowsAndMessaging::{
                CreateWindowExW, DestroyWindow, GetSystemMetrics, SM_CXSCREEN, SM_CYSCREEN,
                SetForegroundWindow, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
            },
        },
    },
    core::{HSTRING, PCWSTR, w},
};

/// Asks for a program or shortcut (`.exe`, `.lnk`, `.url`, `.bat`, `.cmd`)
/// and returns its path, or `None` when cancelled. A shortcut is returned
/// as itself, not what it points to, so its own icon and arguments are
/// kept. Blocks until the picker closes; needs COM on this thread.
pub fn program(title: &str) -> Option<String> {
    pick(
        title,
        w!("Programs and shortcuts"),
        w!("*.exe;*.lnk;*.url;*.bat;*.cmd"),
    )
}

/// Asks for a GIF or a video (an animated wallpaper) and returns its path,
/// or `None` when cancelled. Blocks until the picker closes; needs COM.
pub fn animation(title: &str) -> Option<String> {
    pick(
        title,
        w!("GIF and video"),
        w!("*.gif;*.mp4;*.m4v;*.webm;*.mkv;*.mov;*.wmv;*.avi"),
    )
}

/// Asks for an image to use as the dashboard mascot.
pub fn image(title: &str) -> Option<String> {
    pick(
        title,
        w!("Images and GIFs"),
        w!("*.png;*.jpg;*.jpeg;*.webp;*.bmp;*.gif"),
    )
}

/// Asks for a picture, a GIF or a video and returns its path, or `None` when
/// cancelled. Blocks until the picker closes; needs COM.
pub fn wallpaper(title: &str) -> Option<String> {
    pick(
        title,
        w!("Pictures and video"),
        w!("*.jpg;*.jpeg;*.png;*.bmp;*.webp;*.gif;*.mp4;*.m4v;*.webm;*.mkv;*.mov;*.wmv;*.avi"),
    )
}

/// Asks for a folder and returns its path, or `None` when cancelled. Blocks
/// until the picker closes; needs COM.
pub fn folder(title: &str) -> Option<String> {
    // SAFETY: A COM call on this (COM) thread.
    let dialog: IFileOpenDialog =
        unsafe { CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER) }.ok()?;
    show(&dialog, title, FOS_PICKFOLDERS)
}

fn pick(title: &str, kind: PCWSTR, spec: PCWSTR) -> Option<String> {
    // SAFETY: COM calls on this (COM) thread; the filter's strings are
    // constants.
    unsafe {
        let dialog: IFileOpenDialog =
            CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        let filters = [COMDLG_FILTERSPEC {
            pszName: kind,
            pszSpec: spec,
        }];
        dialog.SetFileTypes(&filters).ok()?;
        show(&dialog, title, FOS_FILEMUSTEXIST)
    }
}

/// Shows `dialog` and returns the path chosen.
fn show(dialog: &IFileOpenDialog, title: &str, extra: FILEOPENDIALOGOPTIONS) -> Option<String> {
    let title = HSTRING::from(title);
    // SAFETY: COM calls on this (COM) thread; the title outlives them and
    // the returned path is freed with CoTaskMemFree.
    unsafe {
        let options = dialog.GetOptions().ok()?;
        dialog
            .SetOptions(options | extra | FOS_FORCEFILESYSTEM | FOS_NODEREFERENCELINKS)
            .ok()?;
        dialog.SetTitle(PCWSTR(title.as_ptr())).ok()?;

        // Norbanner's surfaces are always on top: a picker behind them
        // cannot be used. It is owned by a window of its own that is on top
        // too, which carries it above them and in front.
        let owner = Owner::new()?;
        let shown = dialog.Show(Some(owner.0));
        shown.ok()?;
        let item = dialog.GetResult().ok()?;
        let name = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let path = name.to_string().ok();
        CoTaskMemFree(Some(name.0 as _));
        path.filter(|p| !p.is_empty())
    }
}

/// An unseen topmost window on this thread, for a picker to belong to.
struct Owner(HWND);

impl Owner {
    fn new() -> Option<Self> {
        // SAFETY: A plain window of a system class, destroyed on this same
        // thread when dropped.
        unsafe {
            // Where the picker opens from: left of and above the middle.
            let x = GetSystemMetrics(SM_CXSCREEN) / 4;
            let y = GetSystemMetrics(SM_CYSCREEN) / 6;
            let window = CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
                w!("STATIC"),
                None,
                WS_POPUP,
                x,
                y,
                0,
                0,
                None,
                None,
                None,
                None,
            )
            .ok()?;
            let _ = SetForegroundWindow(window);
            Some(Self(window))
        }
    }
}

impl Drop for Owner {
    fn drop(&mut self) {
        // SAFETY: Created in `new` on this thread.
        let _ = unsafe { DestroyWindow(self.0) };
    }
}
