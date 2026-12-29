//! Files dragged to her: she eats a drawing of them, and Norbanner keeps
//! them on its shelf. The files stay where they are.

use std::{cell::Cell, path::PathBuf};

use windows::{
    Win32::{
        Foundation::{HWND, POINTL},
        System::{
            Com::{DVASPECT_CONTENT, FORMATETC, IDataObject, TYMED_HGLOBAL},
            Ole::{
                CF_HDROP, DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_LINK, DROPEFFECT_NONE,
                IDropTarget, IDropTarget_Impl, OleInitialize, RegisterDragDrop, ReleaseStgMedium,
                RevokeDragDrop,
            },
            SystemServices::MODIFIERKEYS_FLAGS,
        },
        UI::Shell::{DragQueryFileW, HDROP},
    },
    core::{Ref, Result, implement},
};

/// What happens over her.
pub enum Food {
    /// Files are held over her, or no longer.
    Offered(bool),
    Given(Vec<PathBuf>),
}

#[implement(IDropTarget)]
struct Mouth {
    tell: fn(Food),
    files: Cell<bool>,
}

fn wanted() -> FORMATETC {
    FORMATETC {
        cfFormat: CF_HDROP.0,
        ptd: std::ptr::null_mut(),
        dwAspect: DVASPECT_CONTENT.0,
        lindex: -1,
        tymed: TYMED_HGLOBAL.0 as u32,
    }
}

fn files(data: &IDataObject) -> Vec<PathBuf> {
    let mut all = Vec::new();
    // SAFETY: The medium is what was asked for, a list of files, and is let
    // go of once read.
    unsafe {
        let Ok(mut medium) = data.GetData(&wanted()) else {
            return all;
        };
        let list = HDROP(medium.u.hGlobal.0);
        for i in 0..DragQueryFileW(list, u32::MAX, None) {
            let mut path = vec![0; DragQueryFileW(list, i, None) as usize + 1];
            let length = DragQueryFileW(list, i, Some(&mut path)) as usize;
            all.push(PathBuf::from(String::from_utf16_lossy(&path[..length])));
        }
        ReleaseStgMedium(&mut medium);
    }
    all
}

impl Mouth_Impl {
    /// Never a move: whoever they are dragged from would delete them.
    fn answer(&self, effect: *mut DROPEFFECT) {
        // SAFETY: OLE hands a valid in-out effect.
        unsafe {
            *effect = match *effect {
                _ if !self.files.get() => DROPEFFECT_NONE,
                may if may.contains(DROPEFFECT_COPY) => DROPEFFECT_COPY,
                may => may & DROPEFFECT_LINK,
            };
        }
    }
}

impl IDropTarget_Impl for Mouth_Impl {
    fn DragEnter(
        &self,
        data: Ref<IDataObject>,
        _: MODIFIERKEYS_FLAGS,
        _: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> Result<()> {
        // SAFETY: Only asks.
        let some = data
            .as_ref()
            .is_some_and(|data| unsafe { data.QueryGetData(&wanted()) }.is_ok());
        self.files.set(some);
        self.answer(effect);
        (self.tell)(Food::Offered(some));
        Ok(())
    }

    fn DragOver(&self, _: MODIFIERKEYS_FLAGS, _: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        self.answer(effect);
        Ok(())
    }

    fn DragLeave(&self) -> Result<()> {
        (self.tell)(Food::Offered(false));
        Ok(())
    }

    fn Drop(
        &self,
        data: Ref<IDataObject>,
        _: MODIFIERKEYS_FLAGS,
        _: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> Result<()> {
        self.answer(effect);
        let given = data.as_ref().map(files).unwrap_or_default();
        (self.tell)(if given.is_empty() {
            Food::Offered(false)
        } else {
            Food::Given(given)
        });
        Ok(())
    }
}

/// Lets files be dropped on `hwnd`.
pub fn open_mouth(hwnd: HWND, tell: fn(Food)) -> Result<()> {
    let mouth: IDropTarget = Mouth {
        tell,
        files: Cell::new(false),
    }
    .into();
    // SAFETY: Our own window, on the thread that made it.
    unsafe {
        OleInitialize(None)?;
        RegisterDragDrop(hwnd, &mouth)
    }
}

pub fn close_mouth(hwnd: HWND) {
    // SAFETY: Our own window.
    let _ = unsafe { RevokeDragDrop(hwnd) };
}
