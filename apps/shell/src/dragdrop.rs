//! Files dragged between Norbanner and other programs, through Windows' own
//! drag and drop: any program that takes files from File Explorer takes
//! them from the shelf, and the other way round.

use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    os::windows::ffi::{OsStrExt, OsStringExt},
    path::PathBuf,
};

use norbanner_shell::desktop_items;
use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, POINT, POINTL, WPARAM},
        System::{
            Com::{
                CLSCTX_INPROC_SERVER, CoCreateInstance, CoTaskMemFree, DVASPECT_CONTENT, FORMATETC,
                IDataObject, TYMED_HGLOBAL,
            },
            Ole::{
                CF_HDROP, DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_LINK, DROPEFFECT_NONE,
                IDropSource, IDropTarget, IDropTarget_Impl, RegisterDragDrop, ReleaseStgMedium,
                RevokeDragDrop,
            },
            SystemServices::MODIFIERKEYS_FLAGS,
        },
        UI::{
            Input::KeyboardAndMouse::{GetAsyncKeyState, VK_ESCAPE},
            Shell::{
                BHID_DataObject, CLSID_DragDropHelper, Common::ITEMIDLIST, DragQueryFileW, HDROP,
                IDropTargetHelper, SHCreateShellItemArrayFromIDLists, SHDoDragDrop,
                SHParseDisplayName,
            },
            WindowsAndMessaging::{KillTimer, PostMessageW, SetTimer, WM_NULL},
        },
    },
    core::{PCWSTR, Ref, Result, implement},
};

use crate::events::{self, Event};

/// The place of the desktop where the mascot is, among [`set_places`]'s: what
/// is let go on her goes to the shelf, not to the Desktop folder.
pub const MASCOT: &str = "norbanner:mascot";

type Beat = (unsafe fn(*mut ()), *mut ());

/// A rectangle on the screen (left, top, right, bottom) and what is there.
type Place = ([i32; 4], String);

thread_local! {
    /// Where files may be let go, per window: left, top, right, bottom in
    /// screen pixels.
    static ZONES: RefCell<HashMap<isize, [i32; 4]>> = RefCell::new(HashMap::new());
    /// The folders and the bin each desktop window shows, in screen pixels:
    /// what is let go on one goes into it.
    static PLACES: RefCell<HashMap<isize, Vec<Place>>> = RefCell::new(HashMap::new());
    /// The desktop's own items are what is being dragged: over a desktop
    /// they only change place.
    static OWN_ITEMS: Cell<bool> = const { Cell::new(false) };
    /// What keeps the shell alive while Windows runs a drag.
    static BEAT: Cell<Option<Beat>> = const { Cell::new(None) };
}

/// Where this window takes files from now on (`None`: nowhere).
pub fn set_zone(hwnd: HWND, zone: Option<[i32; 4]>) {
    ZONES.with_borrow_mut(|zones| match zone {
        Some(zone) => zones.insert(hwnd.0 as isize, zone),
        None => zones.remove(&(hwnd.0 as isize)),
    });
}

/// The folders and the bin this desktop window shows now.
pub fn set_places(hwnd: HWND, places: Vec<([i32; 4], String)>) {
    PLACES.with_borrow_mut(|all| all.insert(hwnd.0 as isize, places));
}

/// Whether the drag about to start (or just over) is of the desktop's items.
pub fn set_own_items(own: bool) {
    OWN_ITEMS.set(own);
}

fn place_at(hwnd: isize, at: &POINTL) -> Option<String> {
    PLACES.with_borrow(|all| {
        all.get(&hwnd)?
            .iter()
            .find(|(r, _)| at.x >= r[0] && at.y >= r[1] && at.x < r[2] && at.y < r[3])
            .map(|(_, id)| id.clone())
    })
}

/// A message of the window's own, to get the main loop going: the calls of
/// a drag arrive inside Windows' message handling.
fn wake(hwnd: isize) {
    // SAFETY: Posting to our own window.
    unsafe {
        let _ = PostMessageW(Some(HWND(hwnd as *mut _)), WM_NULL, WPARAM(0), LPARAM(0));
    }
}

fn in_zone(hwnd: isize, at: &POINTL) -> bool {
    ZONES.with_borrow(|zones| {
        zones
            .get(&hwnd)
            .is_some_and(|z| at.x >= z[0] && at.y >= z[1] && at.x < z[2] && at.y < z[3])
    })
}

#[implement(IDropTarget)]
struct Target {
    hwnd: isize,
    /// What is being dragged is something the shelf keeps.
    files: Cell<bool>,
    over: Cell<bool>,
}

impl Target_Impl {
    /// Tells the shell whether files are over its zone.
    fn tell(&self, over: bool) {
        if self.over.replace(over) != over {
            events::push(Event::FilesOver(over));
            wake(self.hwnd);
        }
    }

    /// What letting go here would do. Never a move: the source would delete
    /// its file.
    fn answer(&self, at: &POINTL, effect: *mut DROPEFFECT) -> bool {
        let over = self.files.get() && in_zone(self.hwnd, at);
        // SAFETY: OLE hands a valid in-out effect.
        unsafe {
            let allowed = *effect;
            *effect = if !over {
                DROPEFFECT_NONE
            } else if allowed.contains(DROPEFFECT_COPY) {
                DROPEFFECT_COPY
            } else {
                allowed & DROPEFFECT_LINK
            };
        }
        over
    }
}

impl IDropTarget_Impl for Target_Impl {
    fn DragEnter(
        &self,
        data: Ref<IDataObject>,
        _keys: MODIFIERKEYS_FLAGS,
        at: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> Result<()> {
        self.files.set(
            data.as_ref()
                .is_some_and(|data| holds_files(data) || crate::draft::holds_any(data)),
        );
        let over = self.answer(at, effect);
        self.tell(over);
        Ok(())
    }

    fn DragOver(
        &self,
        _keys: MODIFIERKEYS_FLAGS,
        at: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> Result<()> {
        let over = self.answer(at, effect);
        self.tell(over);
        Ok(())
    }

    fn DragLeave(&self) -> Result<()> {
        self.tell(false);
        Ok(())
    }

    fn Drop(
        &self,
        data: Ref<IDataObject>,
        _keys: MODIFIERKEYS_FLAGS,
        at: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> Result<()> {
        if self.answer(at, effect)
            && let Some(data) = data.as_ref()
        {
            let taken = crate::draft::take(data);
            if !taken.is_empty() {
                events::push(Event::FilesDropped(taken));
                wake(self.hwnd);
            }
        }
        self.tell(false);
        Ok(())
    }
}

/// A desktop window takes what Explorer's desktop takes, and Explorer's own
/// code does the work: files are moved or copied (Ctrl, Shift and Alt choose
/// as always), an app leaves a shortcut, a browser's picture is saved.
#[implement(IDropTarget)]
struct DeskTarget {
    hwnd: isize,
    /// What is being dragged, while it is over the window.
    data: RefCell<Option<IDataObject>>,
    /// Who takes it at this point: the item's id (`None`: the desktop
    /// itself), and Explorer's code for it.
    inner: RefCell<Option<(Option<String>, IDropTarget)>>,
    /// Draws the picture of what is dragged over the window.
    picture: Option<IDropTargetHelper>,
}

/// Where the pointer is, as the picture's helper wants it.
fn point(at: &POINTL) -> POINT {
    POINT { x: at.x, y: at.y }
}

impl DeskTarget_Impl {
    fn tell(&self, at: Option<&POINTL>) {
        events::push(Event::DeskDragged {
            hwnd: self.hwnd,
            at: at.map(|at| self.inside(at)),
        });
        wake(self.hwnd);
    }

    /// A point of the screen in the window's pixels.
    fn inside(&self, at: &POINTL) -> (i32, i32) {
        let mut r = windows::Win32::Foundation::RECT::default();
        // SAFETY: Our own window and a local out-pointer.
        unsafe {
            let _ = windows::Win32::UI::WindowsAndMessaging::GetWindowRect(
                HWND(self.hwnd as *mut _),
                &mut r,
            );
        }
        (at.x - r.left, at.y - r.top)
    }

    /// Asks whoever is at this point what letting go there would do, telling
    /// the last one that the pointer left it.
    fn ask(&self, keys: MODIFIERKEYS_FLAGS, at: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        // SAFETY: OLE hands a valid in-out effect; the targets are used on
        // the thread they were made on, in the order OLE uses them.
        unsafe {
            if OWN_ITEMS.get() {
                *effect &= DROPEFFECT_LINK;
                return Ok(());
            }
            let id = place_at(self.hwnd, at);
            if id.as_deref() == Some(MASCOT) {
                if let Some((_, last)) = self.inner.take() {
                    let _ = last.DragLeave();
                }
                let takes = (self.data.borrow().as_ref())
                    .is_some_and(|data| holds_files(data) || crate::draft::holds_any(data));
                // Never a move: the source would delete its file.
                *effect = match *effect {
                    _ if !takes => DROPEFFECT_NONE,
                    allowed if allowed.contains(DROPEFFECT_COPY) => DROPEFFECT_COPY,
                    allowed => allowed & DROPEFFECT_LINK,
                };
                return Ok(());
            }
            let same = self
                .inner
                .borrow()
                .as_ref()
                .is_some_and(|(now, _)| *now == id);
            if same {
                let inner = self.inner.borrow().as_ref().map(|(_, t)| t.clone());
                return match inner {
                    Some(inner) => inner.DragOver(keys, *at, effect),
                    None => Ok(()),
                };
            }
            if let Some((_, last)) = self.inner.take() {
                let _ = last.DragLeave();
            }
            let place = id.clone().or_else(|| {
                desktop_items::folders()
                    .first()
                    .map(|folder| folder.to_string_lossy().into_owned())
            });
            let next = place.as_deref().and_then(desktop_items::drop_target);
            let data = self.data.borrow().clone();
            let (Some(next), Some(data)) = (next, data) else {
                *effect = DROPEFFECT_NONE;
                return Ok(());
            };
            let asked = next.DragEnter(&data, keys, *at, effect);
            self.inner.replace(Some((id, next)));
            asked
        }
    }
}

impl IDropTarget_Impl for DeskTarget_Impl {
    fn DragEnter(
        &self,
        data: Ref<IDataObject>,
        keys: MODIFIERKEYS_FLAGS,
        at: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> Result<()> {
        self.data.replace(data.as_ref().cloned());
        self.inner.take();
        let asked = self.ask(keys, at, effect);
        if let (Some(picture), Some(data)) = (&self.picture, data.as_ref()) {
            // SAFETY: Our own window, with a valid data object and effect.
            unsafe {
                let _ = picture.DragEnter(HWND(self.hwnd as *mut _), data, &point(at), *effect);
            }
        }
        self.tell(Some(at));
        asked
    }

    fn DragOver(
        &self,
        keys: MODIFIERKEYS_FLAGS,
        at: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> Result<()> {
        let asked = self.ask(keys, at, effect);
        if let Some(picture) = &self.picture {
            // SAFETY: As above.
            unsafe {
                let _ = picture.DragOver(&point(at), *effect);
            }
        }
        self.tell(Some(at));
        asked
    }

    fn DragLeave(&self) -> Result<()> {
        self.data.take();
        // SAFETY: The target asked last, told as OLE tells it.
        unsafe {
            if let Some((_, inner)) = self.inner.take() {
                let _ = inner.DragLeave();
            }
            if let Some(picture) = &self.picture {
                let _ = picture.DragLeave();
            }
        }
        self.tell(None);
        Ok(())
    }

    fn Drop(
        &self,
        data: Ref<IDataObject>,
        keys: MODIFIERKEYS_FLAGS,
        at: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> Result<()> {
        self.data.take();
        let inner = self.inner.take();
        // SAFETY: As in `ask`.
        unsafe {
            if let (Some(picture), Some(data)) = (&self.picture, data.as_ref()) {
                let _ = picture.Drop(data, &point(at), *effect);
            }
            self.tell(None);
            let her = place_at(self.hwnd, at).as_deref() == Some(MASCOT);
            if let (Some(data), true, false) = (data.as_ref(), her, OWN_ITEMS.get()) {
                let taken = crate::draft::take(data);
                *effect = if taken.is_empty() {
                    DROPEFFECT_NONE
                } else if effect.read().contains(DROPEFFECT_COPY) {
                    DROPEFFECT_COPY
                } else {
                    *effect & DROPEFFECT_LINK
                };
                if !taken.is_empty() {
                    events::push(Event::MascotFed(taken));
                    wake(self.hwnd);
                }
                return Ok(());
            }
            let (Some((id, inner)), Some(data), false) = (inner, data.as_ref(), OWN_ITEMS.get())
            else {
                // The desktop's own items: nobody takes them, and the shell
                // puts them where they were let go.
                *effect = DROPEFFECT_NONE;
                return Ok(());
            };
            if id.is_none() {
                events::push(Event::DeskDropped {
                    hwnd: self.hwnd,
                    at: self.inside(at),
                    files: files(data),
                });
                wake(self.hwnd);
            }
            inner.Drop(data, keys, *at, effect)
        }
    }
}

/// Lets a desktop window take what Explorer's desktop takes. Needs OLE on
/// the thread.
pub fn register_desk(hwnd: HWND) {
    let target: IDropTarget = DeskTarget {
        hwnd: hwnd.0 as isize,
        data: RefCell::new(None),
        inner: RefCell::new(None),
        // SAFETY: A documented shell object, on the thread that uses it.
        picture: unsafe { CoCreateInstance(&CLSID_DragDropHelper, None, CLSCTX_INPROC_SERVER) }
            .ok(),
    }
    .into();
    // SAFETY: Our own window, on its thread; revoked before it goes.
    if let Err(error) = unsafe { RegisterDragDrop(hwnd, &target) } {
        norbanner_shell::log::line(&format!("drag and drop on the desktop: {error}"));
    }
}

fn hdrop_format() -> FORMATETC {
    FORMATETC {
        cfFormat: CF_HDROP.0,
        ptd: std::ptr::null_mut(),
        dwAspect: DVASPECT_CONTENT.0,
        lindex: -1,
        tymed: TYMED_HGLOBAL.0 as u32,
    }
}

fn holds_files(data: &IDataObject) -> bool {
    // SAFETY: Only asks, with a valid format.
    unsafe { data.QueryGetData(&hdrop_format()) }.is_ok()
}

/// The paths in a data object.
pub fn files(data: &IDataObject) -> Vec<PathBuf> {
    // SAFETY: The medium is an HDROP, as asked for, released below.
    unsafe {
        let Ok(mut medium) = data.GetData(&hdrop_format()) else {
            return Vec::new();
        };
        let drop = HDROP(medium.u.hGlobal.0);
        let count = DragQueryFileW(drop, u32::MAX, None);
        let paths = (0..count)
            .filter_map(|n| {
                let length = DragQueryFileW(drop, n, None) as usize;
                let mut name = vec![0u16; length + 1];
                let length = DragQueryFileW(drop, n, Some(&mut name)) as usize;
                (length > 0).then(|| std::ffi::OsString::from_wide(&name[..length]).into())
            })
            .collect();
        ReleaseStgMedium(&mut medium);
        paths
    }
}

/// Lets this window take files. Needs OLE on the thread.
pub fn register(hwnd: HWND) {
    let target: IDropTarget = Target {
        hwnd: hwnd.0 as isize,
        files: Cell::new(false),
        over: Cell::new(false),
    }
    .into();
    // SAFETY: Our own window, on its thread; revoked before it goes.
    if let Err(error) = unsafe { RegisterDragDrop(hwnd, &target) } {
        norbanner_shell::log::line(&format!("drag and drop: {error}"));
    }
}

pub fn unregister(hwnd: HWND) {
    set_zone(hwnd, None);
    PLACES.with_borrow_mut(|all| all.remove(&(hwnd.0 as isize)));
    // SAFETY: Our own window.
    unsafe {
        let _ = RevokeDragDrop(hwnd);
    }
}

/// The shell's data object for these files, the same File Explorer drags.
fn data_object(paths: &[PathBuf]) -> Result<IDataObject> {
    let mut lists: Vec<*const ITEMIDLIST> = Vec::new();
    for path in paths {
        let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
        let mut list = std::ptr::null_mut();
        // SAFETY: A terminated name and a valid out-pointer.
        if unsafe { SHParseDisplayName(PCWSTR(wide.as_ptr()), None, &mut list, 0, None) }.is_ok() {
            lists.push(list);
        }
    }
    // SAFETY: The lists live until freed below.
    unsafe {
        let data = SHCreateShellItemArrayFromIDLists(&lists)
            .and_then(|items| items.BindToHandler(None, &BHID_DataObject));
        for list in lists {
            CoTaskMemFree(Some(list.cast()));
        }
        data
    }
}

unsafe extern "system" fn beat(_: HWND, _: u32, _: usize, _: u32) {
    // Taken while it runs, so a message loop inside it cannot enter twice.
    let Some((call, with)) = BEAT.take() else {
        return;
    };
    // SAFETY: `drag_files` keeps both valid for the drag's length.
    unsafe { call(with) };
    BEAT.set(Some((call, with)));
}

/// Drags these files out until the user lets go. Windows runs its own
/// message loop meanwhile; `step` is called with `with` from it, again and
/// again, so the shell goes on living. `true` if they were let go where
/// nothing takes them (and not given up with Escape).
///
/// # Safety
/// `with` must be valid for `step`, and nothing else may be using it, until
/// this returns.
pub unsafe fn drag_files(paths: &[PathBuf], step: unsafe fn(*mut ()), with: *mut ()) -> bool {
    let data = match data_object(paths) {
        Ok(data) => data,
        Err(error) => {
            norbanner_shell::log::line(&format!("drag out: {error}"));
            return false;
        }
    };
    BEAT.set(Some((step, with)));
    // SAFETY: A timer of this thread, ended below; no drop source means
    // Windows' usual one. Copy or link only: the originals never move.
    let nowhere = unsafe {
        let timer = SetTimer(None, 0, 15, Some(beat));
        let done = SHDoDragDrop(
            None,
            &data,
            None::<&IDropSource>,
            DROPEFFECT_COPY | DROPEFFECT_LINK,
        );
        let given_up = GetAsyncKeyState(i32::from(VK_ESCAPE.0)) < 0;
        let _ = KillTimer(None, timer);
        match done {
            Ok(effect) => effect == DROPEFFECT_NONE && !given_up,
            Err(error) => {
                norbanner_shell::log::line(&format!("drag out: {error}"));
                false
            }
        }
    };
    BEAT.set(None);
    nowhere
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::Ole::{DROPEFFECT_MOVE, OleInitialize};

    #[test]
    fn files_survive_the_trip_through_a_data_object() -> anyhow::Result<()> {
        // SAFETY: OLE for this test thread.
        unsafe { OleInitialize(None)? };
        let folder = std::env::temp_dir().join(format!("norbanner-drag-{}", std::process::id()));
        std::fs::create_dir_all(&folder)?;
        let paths = vec![folder.join("uña ñandú.txt"), folder.join("b.txt")];
        for path in &paths {
            std::fs::write(path, "x")?;
        }
        let data = data_object(&paths)?;
        assert!(holds_files(&data));
        let back = files(&data);
        std::fs::remove_dir_all(&folder)?;
        let names = |list: &[PathBuf]| -> Vec<_> {
            list.iter()
                .filter_map(|p| p.file_name().map(|n| n.to_owned()))
                .collect()
        };
        assert_eq!(names(&back), names(&paths));
        Ok(())
    }

    #[test]
    fn a_folder_of_the_desktop_takes_a_file() -> anyhow::Result<()> {
        // SAFETY: OLE for this test thread.
        unsafe { OleInitialize(None)? };
        let folder = std::env::temp_dir().join(format!("norbanner-desk-{}", std::process::id()));
        let inside = folder.join("inside");
        std::fs::create_dir_all(&inside)?;
        let path = folder.join("a.txt");
        std::fs::write(&path, "x")?;
        let data = data_object(std::slice::from_ref(&path))?;
        let window = HWND(0x7778 as *mut _);
        set_places(
            window,
            vec![([0, 0, 100, 100], inside.to_string_lossy().into_owned())],
        );
        let target: IDropTarget = DeskTarget {
            hwnd: 0x7778,
            data: RefCell::new(None),
            inner: RefCell::new(None),
            picture: None,
        }
        .into();
        let at = POINTL { x: 50, y: 50 };
        let mut effect = DROPEFFECT_COPY;
        // SAFETY: Calls our own object as OLE does.
        unsafe { target.DragEnter(&data, MODIFIERKEYS_FLAGS(1), at, &mut effect)? };
        assert_eq!(effect, DROPEFFECT_COPY);
        effect = DROPEFFECT_COPY;
        // SAFETY: As above.
        unsafe { target.DragOver(MODIFIERKEYS_FLAGS(1), at, &mut effect)? };
        assert_eq!(effect, DROPEFFECT_COPY);
        // SAFETY: As above.
        unsafe { target.Drop(&data, MODIFIERKEYS_FLAGS(0), at, &mut effect)? };
        let start = std::time::Instant::now();
        while !inside.join("a.txt").exists() && start.elapsed().as_secs() < 10 {
            pump();
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        let copied = inside.join("a.txt").exists() && path.exists();
        let _ = std::fs::remove_dir_all(&folder);
        assert!(copied);
        Ok(())
    }

    #[test]
    fn what_the_mascot_is_given_stays_where_it_was() -> anyhow::Result<()> {
        // SAFETY: OLE for this test thread.
        unsafe { OleInitialize(None)? };
        let path = PathBuf::from(r"C:\Windows\notepad.exe");
        let data = data_object(std::slice::from_ref(&path))?;
        let window = HWND(0x7779 as *mut _);
        set_places(window, vec![([0, 0, 100, 100], MASCOT.into())]);
        let target: IDropTarget = DeskTarget {
            hwnd: 0x7779,
            data: RefCell::new(None),
            inner: RefCell::new(None),
            picture: None,
        }
        .into();
        let at = POINTL { x: 50, y: 50 };
        let all = DROPEFFECT_COPY | DROPEFFECT_MOVE | DROPEFFECT_LINK;
        let keys = MODIFIERKEYS_FLAGS(1);
        let mut effect = all;
        // SAFETY: Calls our own object as OLE does.
        unsafe { target.DragEnter(&data, keys, at, &mut effect)? };
        assert_eq!(effect, DROPEFFECT_COPY);
        effect = all;
        // SAFETY: As above.
        unsafe { target.Drop(&data, keys, at, &mut effect)? };
        assert_eq!(effect, DROPEFFECT_COPY);
        let mut fed = Vec::new();
        while let Some(event) = events::pop() {
            if let Event::MascotFed(taken) = event {
                fed.extend(taken.files);
            }
        }
        assert_eq!(fed, [path]);
        Ok(())
    }

    /// Explorer's code may finish through messages to this thread.
    fn pump() {
        use windows::Win32::UI::WindowsAndMessaging::{
            DispatchMessageW, MSG, PM_REMOVE, PeekMessageW,
        };
        let mut message = MSG::default();
        // SAFETY: This thread's own queue.
        unsafe {
            while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                DispatchMessageW(&message);
            }
        }
    }

    #[test]
    fn a_drop_never_moves_the_file() -> anyhow::Result<()> {
        // SAFETY: OLE for this test thread.
        unsafe { OleInitialize(None)? };
        let path = PathBuf::from(r"C:\Windows\notepad.exe");
        let data = data_object(std::slice::from_ref(&path))?;
        set_zone(HWND(0x7777 as *mut _), Some([0, 0, 100, 100]));
        let target: IDropTarget = Target {
            hwnd: 0x7777,
            files: Cell::new(false),
            over: Cell::new(false),
        }
        .into();
        let all = DROPEFFECT_COPY | DROPEFFECT_MOVE | DROPEFFECT_LINK;
        let keys = MODIFIERKEYS_FLAGS(1);
        let mut effect = all;
        // SAFETY: Calls our own object as OLE does.
        unsafe { target.DragEnter(&data, keys, POINTL { x: 500, y: 5 }, &mut effect)? };
        assert_eq!(effect, DROPEFFECT_NONE);
        effect = all;
        // SAFETY: As above.
        unsafe { target.DragOver(keys, POINTL { x: 50, y: 5 }, &mut effect)? };
        assert_eq!(effect, DROPEFFECT_COPY);
        effect = all;
        // SAFETY: As above.
        unsafe { target.Drop(&data, keys, POINTL { x: 50, y: 5 }, &mut effect)? };
        assert_eq!(effect, DROPEFFECT_COPY);
        let mut seen = Vec::new();
        while let Some(event) = events::pop() {
            seen.push(event);
        }
        assert_eq!(
            seen,
            [
                Event::FilesOver(true),
                Event::FilesDropped(crate::draft::Taken {
                    files: vec![path],
                    picture: None
                }),
                Event::FilesOver(false)
            ]
        );
        Ok(())
    }
}
