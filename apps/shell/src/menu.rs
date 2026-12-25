//! Right-click menus, drawn by Norbanner (see `popup`): its own entries
//! and, for files and the desktop, Windows' own commands (Open with, Send
//! to, New, Paste…) read from the menu Windows builds for them.

use std::sync::Arc;

use norbanner_theme::Palette;
use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM},
        UI::{
            Shell::{
                BHID_SFUIObject, CMF_CANRENAME, CMF_NORMAL, CMIC_MASK_PTINVOKE,
                CMINVOKECOMMANDINFOEX, GCS_VERBW, IContextMenu, IContextMenu2, IContextMenu3,
                IShellItem, SHCreateItemFromParsingName, SHGetDesktopFolder,
            },
            WindowsAndMessaging::{
                CreatePopupMenu, DestroyMenu, GetMenuItemCount, GetMenuItemInfoW, HMENU,
                MENUITEMINFOW, MFS_CHECKED, MFS_DEFAULT, MFS_DISABLED, MFT_SEPARATOR, MIIM_BITMAP,
                MIIM_FTYPE, MIIM_ID, MIIM_STATE, MIIM_STRING, MIIM_SUBMENU, SW_SHOWNORMAL,
            },
        },
    },
    core::{HSTRING, Interface, PCSTR, PCWSTR, PSTR, PWSTR},
};

use crate::{
    popup::{self, Look, Node},
    render::Gpu,
};

/// One line of a simple menu; `None` draws a separator.
pub type Item<'a> = Option<(u32, &'a str)>;

/// A line of a menu with submenus, check marks and icons.
pub enum Entry {
    Item(u32, String),
    /// An item with a Material Symbols icon.
    Icon(u32, String, char),
    /// An item with a check mark when `true`.
    Check(u32, String, bool),
    Separator,
    /// A submenu with an icon.
    SubIcon(String, char, Vec<Entry>),
}

/// What a menu needs to draw itself: the renderer and the theme.
#[derive(Clone, Copy)]
pub struct Ctx<'a> {
    pub gpu: &'a Gpu,
    pub palette: Palette,
    /// The liquid glass theme's tint and colour, while it is on.
    pub glass: Option<(crate::ui::Strength, norbanner_theme::Color)>,
    /// The desktop moves: the glass shows it live.
    pub moving: bool,
    /// The rounding scale every corner's radius is multiplied by.
    pub rounding: f32,
}

/// Shows the menu at the screen point (`x`, `y`) and waits for a choice:
/// the chosen item's id, or `None` if the menu was dismissed.
pub fn show(ctx: Ctx, owner: HWND, x: i32, y: i32, items: &[Item]) -> Option<u32> {
    let entries: Vec<Entry> = items
        .iter()
        .map(|item| match item {
            Some((id, label)) => Entry::Item(*id, (*label).to_string()),
            None => Entry::Separator,
        })
        .collect();
    show_entries(ctx, owner, x, y, &entries)
}

/// As `show`, with submenus, check marks and icons.
pub fn show_entries(ctx: Ctx, owner: HWND, x: i32, y: i32, entries: &[Entry]) -> Option<u32> {
    let nodes = nodes(entries, 0);
    popup::run(
        ctx.gpu,
        owner,
        x,
        y,
        nodes,
        Look {
            palette: ctx.palette,
            glass: ctx.glass,
            moving: ctx.moving,
            rounding: ctx.rounding,
        },
        &mut |_| Vec::new(),
    )
}

/// `entries` as the menu draws them, their ids moved up by `offset`.
fn nodes(entries: &[Entry], offset: u32) -> Vec<Node> {
    entries
        .iter()
        .map(|entry| match entry {
            Entry::Item(id, label) => Node::item(id + offset, label.clone()),
            Entry::Icon(id, label, glyph) => Node {
                glyph: Some(*glyph),
                ..Node::item(id + offset, label.clone())
            },
            Entry::Check(id, label, on) => Node {
                checked: *on,
                ..Node::item(id + offset, label.clone())
            },
            Entry::Separator => Node::separator(),
            Entry::SubIcon(label, glyph, children) => Node {
                glyph: Some(*glyph),
                children: nodes(children, offset),
                ..Node::item(0, label.clone())
            },
        })
        .collect()
}

/// What Windows' own menu is for.
pub enum ShellTarget<'a> {
    /// A file, folder or shell item, by parsing name.
    Item(&'a str),
    /// Several files or folders at once.
    Items(&'a [String]),
    /// The Desktop folder's background (New, Paste, Display settings…).
    Background,
}

/// What came of a menu with Windows' own commands.
#[derive(Debug, PartialEq, Eq)]
pub enum ShellChoice {
    /// Dismissed, or a Windows command that ran by itself.
    Done,
    /// One of our own entries.
    Ours(u32),
    /// "Rename": the caller handles it.
    Rename,
}

thread_local! {
    /// The Windows menu being shown, so its submenus can fill in.
    static ACTIVE: std::cell::RefCell<Option<IContextMenu2>> = const { std::cell::RefCell::new(None) };
}

/// Hands menu messages a Windows context menu needs to it while one is
/// shown (some shell extensions draw their own items). Called first by the
/// shell's window procedure.
pub fn forward(msg: u32, wparam: WPARAM, lparam: LPARAM) -> Option<LRESULT> {
    const WM_DRAWITEM: u32 = 0x002B;
    const WM_MEASUREITEM: u32 = 0x002C;
    const WM_INITMENUPOPUP: u32 = 0x0117;
    const WM_MENUCHAR: u32 = 0x0120;
    if !matches!(
        msg,
        WM_DRAWITEM | WM_MEASUREITEM | WM_INITMENUPOPUP | WM_MENUCHAR
    ) {
        return None;
    }
    ACTIVE.with(|active| {
        let active = active.borrow();
        let menu = active.as_ref()?;
        Some(handle(menu, msg, wparam, lparam))
    })
}

fn handle(menu: &IContextMenu2, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let mut result = LRESULT(0);
    // SAFETY: Hands a menu message to the menu that owns it.
    unsafe {
        if let Ok(menu3) = menu.cast::<IContextMenu3>() {
            let _ = menu3.HandleMenuMsg2(msg, wparam, lparam, Some(&mut result));
        } else {
            let _ = menu.HandleMenuMsg(msg, wparam, lparam);
        }
    }
    result
}

/// Shows Windows' own commands for `target` (as Explorer does) in
/// Norbanner's menu, with `ours` on top, and runs the Windows command
/// chosen.
pub fn show_shell(
    ctx: Ctx,
    owner: HWND,
    x: i32,
    y: i32,
    target: &ShellTarget,
    ours: &[Entry],
    can_rename: bool,
) -> ShellChoice {
    const OURS: u32 = 0x8000;
    // SAFETY: Documented shell calls; the Windows menu and the shell's
    // menu object live until the end of this function.
    unsafe {
        let shell: Option<IContextMenu> = match target {
            ShellTarget::Item(id) => single(id),
            ShellTarget::Items(ids) => several(ids),
            ShellTarget::Background => SHGetDesktopFolder()
                .and_then(|folder| folder.CreateViewObject(owner))
                .ok(),
        };
        let mut items = nodes(ours, OURS);
        let windows_menu = CreatePopupMenu().ok();
        if let (Some(shell), Some(menu)) = (&shell, windows_menu) {
            let flags = if can_rename {
                CMF_NORMAL | CMF_CANRENAME
            } else {
                CMF_NORMAL
            };
            let _ = shell.QueryContextMenu(menu, 0, 1, OURS - 1, flags);
            ACTIVE.with(|active| *active.borrow_mut() = shell.cast::<IContextMenu2>().ok());
            let theirs = read(menu);
            let theirs = match target {
                ShellTarget::Item(_) | ShellTarget::Items(_) => compact_file_menu(theirs),
                ShellTarget::Background => theirs,
            };
            if !items.is_empty() && !theirs.is_empty() {
                items.push(Node::separator());
            }
            items.extend(theirs);
        }
        let chosen = popup::run(
            ctx.gpu,
            owner,
            x,
            y,
            items,
            Look {
                palette: ctx.palette,
                glass: ctx.glass,
                moving: ctx.moving,
                rounding: ctx.rounding,
            },
            &mut |sub| {
                // A Windows submenu fills in as it opens ("Open with").
                ACTIVE.with(|active| {
                    if let Some(menu) = active.borrow().as_ref() {
                        handle(menu, 0x0117, WPARAM(sub as usize), LPARAM(0));
                    }
                });
                read(HMENU(sub as *mut _))
            },
        );
        ACTIVE.with(|active| *active.borrow_mut() = None);
        let result = match (chosen, &shell) {
            (None, _) | (Some(0), _) => ShellChoice::Done,
            (Some(id), _) if id >= OURS => ShellChoice::Ours(id - OURS),
            (Some(id), Some(shell)) => invoke(shell, target, owner, id - 1, POINT { x, y }),
            (Some(_), None) => ShellChoice::Done,
        };
        if let Some(menu) = windows_menu {
            let _ = DestroyMenu(menu);
        }
        result
    }
}

/// The shell's menu for one item.
unsafe fn single(id: &str) -> Option<IContextMenu> {
    // SAFETY: Documented shell calls; the string lives for the call.
    unsafe {
        SHCreateItemFromParsingName::<_, _, IShellItem>(&HSTRING::from(id), None)
            .and_then(|item| item.BindToHandler(None, &BHID_SFUIObject))
            .ok()
    }
}

/// The shell's menu for several items together.
unsafe fn several(ids: &[String]) -> Option<IContextMenu> {
    use windows::Win32::UI::Shell::{
        Common::ITEMIDLIST, ILFree, IShellItemArray, SHCreateShellItemArrayFromIDLists,
        SHParseDisplayName,
    };
    // SAFETY: Each ID list comes from the shell and is freed once the
    // array (which copies them) is made.
    unsafe {
        let mut lists: Vec<*const ITEMIDLIST> = Vec::new();
        for id in ids {
            let mut list: *mut ITEMIDLIST = std::ptr::null_mut();
            if SHParseDisplayName(&HSTRING::from(id.as_str()), None, &mut list, 0, None).is_ok()
                && !list.is_null()
            {
                lists.push(list);
            }
        }
        let array: Option<IShellItemArray> = SHCreateShellItemArrayFromIDLists(&lists).ok();
        for list in lists {
            ILFree(Some(list));
        }
        array
            .and_then(|array| array.BindToHandler(None, &BHID_SFUIObject).ok())
            .or_else(|| on_the_desktop(ids))
    }
}

/// The menu of several items of the desktop kept in different folders (the
/// user's and the one every user shares). Windows has none for items of two
/// folders; it does for the desktop's own, which holds both, as Explorer
/// asks for it.
unsafe fn on_the_desktop(ids: &[String]) -> Option<IContextMenu> {
    use windows::Win32::UI::Shell::{
        Common::ITEMIDLIST, IEnumIDList, ILFree, SHCONTF_FOLDERS, SHCONTF_INCLUDEHIDDEN,
        SHCONTF_NONFOLDERS, SHGDN_FORPARSING, StrRetToStrW,
    };
    // SAFETY: Documented shell calls; every ID list and string they give is
    // freed here, the lists once the menu is made.
    unsafe {
        let desktop = SHGetDesktopFolder().ok()?;
        let mut children: Option<IEnumIDList> = None;
        let what = SHCONTF_FOLDERS.0 | SHCONTF_NONFOLDERS.0 | SHCONTF_INCLUDEHIDDEN.0;
        desktop
            .EnumObjects(HWND::default(), what as u32, &mut children)
            .ok()
            .ok()?;
        let children = children?;
        let mut wanted: Vec<*const ITEMIDLIST> = Vec::new();
        loop {
            let mut one = [std::ptr::null_mut::<ITEMIDLIST>()];
            if children.Next(&mut one, None).0 != 0 || one[0].is_null() {
                break;
            }
            let mut name = Default::default();
            let mut text = PWSTR::null();
            let found = desktop
                .GetDisplayNameOf(one[0], SHGDN_FORPARSING, &mut name)
                .and_then(|()| StrRetToStrW(&mut name, Some(one[0]), &mut text))
                .is_ok_and(|()| {
                    let path = text.to_string().unwrap_or_default();
                    windows::Win32::System::Com::CoTaskMemFree(Some(text.0.cast()));
                    ids.iter().any(|id| id.eq_ignore_ascii_case(&path))
                });
            if found {
                wanted.push(one[0]);
            } else {
                ILFree(Some(one[0]));
            }
        }
        // All of them or nothing: a command must not leave some out unseen.
        let menu = (wanted.len() == ids.len())
            .then(|| desktop.GetUIObjectOf(HWND::default(), &wanted, None).ok())
            .flatten();
        for list in wanted {
            ILFree(Some(list));
        }
        menu
    }
}

/// The language-independent name of a command of the shell's menu, if it has
/// one ("open", "runas"…).
unsafe fn verb_of(shell: &IContextMenu, command: usize) -> Option<String> {
    let mut verb = [0u16; 64];
    // SAFETY: The buffer has the length passed; the command is the shell's.
    unsafe {
        shell
            .GetCommandString(
                command,
                GCS_VERBW,
                None,
                PSTR(verb.as_mut_ptr().cast()),
                verb.len() as u32,
            )
            .ok()?;
    }
    let end = verb.iter().position(|&c| c == 0).unwrap_or(0);
    Some(String::from_utf16_lossy(&verb[..end]))
}

/// Whether `verb` starts a program, which may first ask for permission.
fn starts_program(verb: &str) -> bool {
    ["open", "runas", "runasuser"]
        .iter()
        .any(|known| verb.eq_ignore_ascii_case(known))
}

/// Runs `verb` on `ids` from a thread of its own: Windows does not return
/// until the administrator prompt is answered, and on the shell's thread
/// that froze the bar and the desktop.
fn invoke_detached(ids: Vec<String>, verb: String, at: POINT) {
    let what = ids.join(", ");
    norbanner_shell::launcher::off_thread(&what, move || {
        // SAFETY: The menu is built, used and dropped on this thread, whose
        // COM is ready; the strings and the owner outlive the call.
        unsafe {
            let shell = match ids.as_slice() {
                [id] => single(id),
                ids => several(ids),
            };
            let (Some(shell), Ok(menu)) = (shell, CreatePopupMenu()) else {
                return;
            };
            // A menu only knows its commands once it has been filled.
            let _ = shell.QueryContextMenu(menu, 0, 1, 0x7FFF, CMF_NORMAL);
            let asker = verb
                .eq_ignore_ascii_case("runas")
                .then(norbanner_shell::elevation::Asker::new)
                .flatten();
            let wide = HSTRING::from(verb.as_str());
            let narrow = std::ffi::CString::new(verb).unwrap_or_default();
            let info = CMINVOKECOMMANDINFOEX {
                cbSize: size_of::<CMINVOKECOMMANDINFOEX>() as u32,
                // CMIC_MASK_UNICODE | CMIC_MASK_NOASYNC | CMIC_MASK_PTINVOKE:
                // this thread ends right after, so nothing may be left over.
                fMask: 0x4000 | 0x100 | CMIC_MASK_PTINVOKE,
                hwnd: asker.as_ref().map(|a| a.hwnd()).unwrap_or_default(),
                lpVerb: PCSTR(narrow.as_ptr().cast()),
                lpVerbW: PCWSTR(wide.as_ptr()),
                nShow: SW_SHOWNORMAL.0,
                ptInvoke: at,
                ..Default::default()
            };
            if let Err(error) = shell.InvokeCommand((&raw const info).cast()) {
                norbanner_shell::log::line(&format!("menu command failed: {error}"));
            }
            let _ = DestroyMenu(menu);
        }
    });
}

/// Runs a Windows command (its offset in the shell's menu for `target`).
unsafe fn invoke(
    shell: &IContextMenu,
    target: &ShellTarget,
    owner: HWND,
    command: u32,
    at: POINT,
) -> ShellChoice {
    let command = command as usize;
    // SAFETY: The command is the shell's.
    unsafe {
        let verb = verb_of(shell, command).unwrap_or_default();
        if verb.eq_ignore_ascii_case("rename") {
            return ShellChoice::Rename;
        }
        if starts_program(&verb) {
            let ids = match target {
                ShellTarget::Item(id) => vec![(*id).to_string()],
                ShellTarget::Items(ids) => ids.to_vec(),
                ShellTarget::Background => Vec::new(),
            };
            if !ids.is_empty() {
                invoke_detached(ids, verb, at);
                return ShellChoice::Done;
            }
        }
        let info = CMINVOKECOMMANDINFOEX {
            cbSize: size_of::<CMINVOKECOMMANDINFOEX>() as u32,
            // CMIC_MASK_UNICODE | CMIC_MASK_PTINVOKE
            fMask: 0x4000 | CMIC_MASK_PTINVOKE,
            hwnd: owner,
            lpVerb: PCSTR(command as *const u8),
            lpVerbW: PCWSTR(command as *const u16),
            nShow: SW_SHOWNORMAL.0,
            ptInvoke: at,
            ..Default::default()
        };
        let _ = shell.InvokeCommand((&raw const info).cast());
    }
    ShellChoice::Done
}

/// The lines of a Windows menu as Norbanner's menu shows them: labels
/// without their `&` keys, icons, check marks, submenus to fill on opening.
unsafe fn read(menu: HMENU) -> Vec<Node> {
    let mut items: Vec<Node> = Vec::new();
    // SAFETY: Reads a menu this thread owns; buffers have the sizes passed.
    unsafe {
        let count = GetMenuItemCount(Some(menu)).max(0) as u32;
        for i in 0..count {
            let mut info = MENUITEMINFOW {
                cbSize: size_of::<MENUITEMINFOW>() as u32,
                fMask: MIIM_FTYPE | MIIM_STATE | MIIM_ID | MIIM_SUBMENU | MIIM_STRING | MIIM_BITMAP,
                ..Default::default()
            };
            if GetMenuItemInfoW(menu, i, true, &mut info).is_err() {
                continue;
            }
            if info.fType.0 & MFT_SEPARATOR.0 != 0 {
                if items.last().is_some_and(|last| !last.separator) {
                    items.push(Node::separator());
                }
                continue;
            }
            let mut text = vec![0u16; info.cch as usize + 1];
            info.cch += 1;
            info.dwTypeData = PWSTR(text.as_mut_ptr());
            if GetMenuItemInfoW(menu, i, true, &mut info).is_err() {
                continue;
            }
            let label = clean(&String::from_utf16_lossy(
                &text[..text.iter().position(|&c| c == 0).unwrap_or(0)],
            ));
            if label.is_empty() {
                continue;
            }
            let state = info.fState.0;
            items.push(Node {
                id: info.wID,
                label,
                image: norbanner_shell::icons::menu_bitmap(info.hbmpItem.0 as isize).map(Arc::new),
                checked: state & MFS_CHECKED.0 != 0,
                disabled: state & MFS_DISABLED.0 != 0,
                bold: state & MFS_DEFAULT.0 != 0,
                lazy: (!info.hSubMenu.is_invalid()).then_some(info.hSubMenu.0 as isize),
                ..Node::default()
            });
        }
    }
    while items.last().is_some_and(|last| last.separator) {
        items.pop();
    }
    items
}

/// Keeps common file actions at the top level and moves shell-extension
/// commands into one submenu. Command IDs and lazy submenu handles are
/// preserved, so the original Windows handlers still execute unchanged.
fn compact_file_menu(items: Vec<Node>) -> Vec<Node> {
    fn is_primary(label: &str) -> bool {
        let label = label.trim().to_lowercase();
        [
            "open",
            "открыть",
            "open with",
            "открыть с помощью",
            "cut",
            "вырезать",
            "copy",
            "копировать",
            "rename",
            "переименовать",
            "delete",
            "удалить",
            "share",
            "поделиться",
            "properties",
            "свойства",
            "copy as path",
            "копировать как путь",
        ]
        .iter()
        .any(|prefix| label == *prefix || label.starts_with(&format!("{prefix} ")))
    }

    let mut primary = Vec::new();
    let mut additional = Vec::new();
    for item in items {
        if item.separator {
            if !primary.is_empty() && !primary.last().is_some_and(|node: &Node| node.separator) {
                primary.push(Node::separator());
            }
            if !additional.is_empty()
                && !additional.last().is_some_and(|node: &Node| node.separator)
            {
                additional.push(Node::separator());
            }
        } else if is_primary(&item.label) {
            primary.push(item);
        } else {
            additional.push(item);
        }
    }
    while primary.last().is_some_and(|node| node.separator) {
        primary.pop();
    }
    while additional.last().is_some_and(|node| node.separator) {
        additional.pop();
    }
    if !additional.is_empty() {
        if !primary.is_empty() {
            primary.push(Node::separator());
        }
        primary.push(Node {
            children: additional,
            ..Node::item(0, "Дополнительные действия")
        });
    }
    primary
}

/// A menu label as shown: `&` keys removed (`&&` is a real `&`), and no
/// shortcut text after a tab.
fn clean(label: &str) -> String {
    let label = label.split('\t').next().unwrap_or_default();
    let mut out = String::with_capacity(label.len());
    let mut chars = label.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '&' {
            if chars.peek() == Some(&'&') {
                out.push('&');
                chars.next();
            }
            continue;
        }
        out.push(c);
    }
    out.trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Windows names the commands that can wait for the administrator prompt,
    /// so they are recognised in any language and leave the shell's thread.
    #[test]
    fn a_programs_menu_names_run_as_administrator() {
        use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
        let program = format!(
            "{}\\System32\\cmd.exe",
            std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into())
        );
        // SAFETY: Only builds and reads a menu, on this thread.
        let verbs: Vec<String> = unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let (Some(shell), Ok(menu)) = (single(&program), CreatePopupMenu()) else {
                panic!("Windows gives a menu for a program");
            };
            let _ = shell.QueryContextMenu(menu, 0, 1, 0x7FFF, CMF_NORMAL);
            let verbs = read(menu)
                .iter()
                .filter(|node| node.id > 0 && node.lazy.is_none())
                .filter_map(|node| verb_of(&shell, node.id as usize - 1))
                .collect();
            let _ = DestroyMenu(menu);
            verbs
        };
        assert!(verbs.iter().any(|v| v == "runas"), "{verbs:?}");
        assert!(starts_program("RunAs") && starts_program("open"));
        assert!(!starts_program("delete") && !starts_program(""));
    }

    /// Shortcuts of the user's desktop and of the shared one, selected
    /// together: Windows has no menu for two folders at once.
    #[test]
    fn items_of_both_desktops_have_a_menu_together() {
        use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
        // SAFETY: COM for this test thread.
        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let one_each: Vec<String> = norbanner_shell::desktop_items::folders()
            .iter()
            .filter_map(|folder| {
                std::fs::read_dir(folder)
                    .ok()?
                    .flatten()
                    .map(|entry| entry.path().display().to_string())
                    .find(|path| path.to_lowercase().ends_with(".lnk"))
            })
            .collect();
        if one_each.len() < 2 {
            return;
        }
        // SAFETY: Only builds and reads a menu, on this thread.
        let verbs: Vec<String> = unsafe {
            let (Some(shell), Ok(menu)) = (several(&one_each), CreatePopupMenu()) else {
                panic!("no menu for {one_each:?}");
            };
            let _ = shell.QueryContextMenu(menu, 0, 1, 0x7FFF, CMF_NORMAL);
            let verbs = read(menu)
                .iter()
                .filter(|node| node.id > 0 && node.lazy.is_none())
                .filter_map(|node| verb_of(&shell, node.id as usize - 1))
                .collect();
            let _ = DestroyMenu(menu);
            verbs
        };
        assert!(verbs.iter().any(|v| v == "delete"), "{verbs:?}");
        assert!(verbs.iter().any(|v| v == "copy"), "{verbs:?}");
    }

    #[test]
    fn file_menu_moves_uncommon_shell_actions_into_submenu() {
        let compact = compact_file_menu(vec![
            Node::item(1, "Open"),
            Node::item(2, "Open with"),
            Node::separator(),
            Node::item(3, "Edit with Designer"),
            Node::item(4, "PowerRename"),
        ]);
        assert_eq!(compact.len(), 4);
        assert_eq!(compact[0].id, 1);
        assert_eq!(compact[1].id, 2);
        assert_eq!(compact[3].label, "Дополнительные действия");
        assert_eq!(compact[3].children.len(), 2);
        assert_eq!(compact[3].children[0].id, 3);
        assert_eq!(compact[3].children[1].id, 4);
    }

    #[test]
    fn labels_lose_their_keys_and_shortcuts() {
        assert_eq!(clean("&Abrir"), "Abrir");
        assert_eq!(clean("Copiar\tCtrl+C"), "Copiar");
        assert_eq!(clean("Tom && Jerry"), "Tom & Jerry");
    }
}
