//! The apps pinned to the bar: Windows' taskbar pins until the bar has a
//! list of its own (see `bar.pins`), then that list.
//!
//! Desktop pins are shortcuts in `%APPDATA%\Microsoft\Internet Explorer\
//! Quick Launch\User Pinned\TaskBar`; Store app pins only appear, by their
//! AppUserModelID, inside the `Favorites` value of the `Taskband` key.

use std::{
    collections::VecDeque,
    path::{Path, PathBuf},
};

use windows::{
    Win32::{
        Storage::EnhancedStorage::{PKEY_AppUserModel_ID, PKEY_Link_TargetParsingPath},
        System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_BINARY, RegGetValueW},
        UI::Shell::PropertiesSystem::{
            GPS_DEFAULT, IPropertyStore, SHGetPropertyStoreFromParsingName,
        },
    },
    core::{HSTRING, w},
};

use crate::{apps::App, tracker::APPS_FOLDER};

/// An app pinned to the taskbar.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pin {
    /// Its id among the apps (as in [`App::id`]): opens it and finds its
    /// icon and name.
    pub id: String,
    /// Lowercase ids its windows may have (see `tracker`): the AppsFolder
    /// id, the shortcut's AppUserModelID, the program it starts.
    keys: Vec<String>,
}

impl Pin {
    /// A pin for the app `id`: a `shell:AppsFolder\…` id or a program's
    /// path. Its windows are found by the app's AppUserModelID and the
    /// program its shortcut starts. Requires COM.
    #[must_use]
    pub fn new(id: &str) -> Self {
        let mut keys = vec![id.to_lowercase()];
        if let Some(rest) = id.strip_prefix(APPS_FOLDER) {
            let aumid = shortcut_property(id, &PKEY_AppUserModel_ID);
            if aumid
                .as_deref()
                .unwrap_or(rest)
                .eq_ignore_ascii_case("Microsoft.Windows.Explorer")
            {
                keys.extend(explorer());
            }
            if let Some(aumid) = aumid {
                keys.push(format!("{APPS_FOLDER}{aumid}").to_lowercase());
            }
            if let Some(target) = shortcut_property(id, &PKEY_Link_TargetParsingPath) {
                keys.push(target.to_lowercase());
            }
        }
        let mut unique: Vec<String> = Vec::new();
        for key in keys {
            if !unique.contains(&key) {
                unique.push(key);
            }
        }
        Self {
            id: id.to_string(),
            keys: unique,
        }
    }

    /// Whether a window's app id (from the tracker) is this pin's app.
    #[must_use]
    pub fn owns(&self, window_app: &str) -> bool {
        let id = window_app.to_lowercase();
        self.keys.contains(&id)
    }
}

/// The taskbar's pinned apps found among `apps`, desktop shortcuts first,
/// then Store apps. Requires COM.
#[must_use]
pub fn taskbar(apps: &[App]) -> Vec<Pin> {
    let mut pins: Vec<Pin> = Vec::new();
    let mut push = |id: Option<String>, mut extra: Vec<String>| {
        let Some(id) = id else { return };
        if pins.iter().any(|p| p.id == id) {
            return;
        }
        extra.push(id.to_lowercase());
        extra.retain(|k| !k.is_empty());
        pins.push(Pin { id, keys: extra });
    };
    for shortcut in shortcuts() {
        let name = shortcut
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default();
        let path = shortcut.to_string_lossy();
        let aumid = shortcut_property(&path, &PKEY_AppUserModel_ID);
        let target = shortcut_property(&path, &PKEY_Link_TargetParsingPath);
        let found = aumid
            .as_deref()
            .and_then(|aumid| by_aumid(apps, aumid))
            .or_else(|| by_name(apps, &name));
        let mut keys = Vec::new();
        // File Explorer's shortcut points at a shell item, not a program;
        // its windows belong to explorer.exe.
        if aumid
            .as_deref()
            .is_some_and(|a| a.eq_ignore_ascii_case("Microsoft.Windows.Explorer"))
        {
            keys.extend(explorer());
        }
        if let Some(aumid) = aumid {
            keys.push(format!("{APPS_FOLDER}{aumid}").to_lowercase());
        }
        if let Some(target) = target {
            keys.push(target.to_lowercase());
        }
        push(found, keys);
    }
    for aumid in store_pins() {
        let key = format!("{APPS_FOLDER}{aumid}").to_lowercase();
        push(by_aumid(apps, &aumid), vec![key]);
    }
    pins
}

/// The bar's own pins, `ids` in order. Requires COM.
#[must_use]
pub fn configured(ids: &[String]) -> Vec<Pin> {
    let mut pins: Vec<Pin> = Vec::new();
    for id in ids {
        if !id.is_empty() && !pins.iter().any(|p| p.id.eq_ignore_ascii_case(id)) {
            pins.push(Pin::new(id));
        }
    }
    pins
}

/// Whether `id` is a shortcut's file that is not one of the bar's own
/// copies: moved or deleted, what is pinned with it would stop opening.
#[must_use]
pub fn is_loose(id: &str) -> bool {
    let path = Path::new(id);
    is_shortcut(path) && path.is_absolute() && path.parent() != Some(kept_folder().as_path())
}

fn is_shortcut(path: &Path) -> bool {
    path.extension()
        .is_some_and(|x| x.eq_ignore_ascii_case("lnk") || x.eq_ignore_ascii_case("url"))
}

/// Where the bar keeps its copies of shortcuts, as Windows' taskbar does.
fn kept_folder() -> PathBuf {
    PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default())
        .join("Norbanner")
        .join("pins")
}

/// The id to use instead of the shortcut `id`: a copy of the bar's own. If
/// the shortcut is gone already, it is looked for in the folders of the
/// desktop and then among `apps`. `None` when it is nowhere. Reads folders,
/// so call it off the UI thread.
#[must_use]
pub fn keep(id: &str, apps: &[App]) -> Option<String> {
    keep_in(
        Path::new(id),
        &kept_folder(),
        &crate::desktop_items::folders(),
        apps,
    )
}

fn keep_in(shortcut: &Path, kept: &Path, desktops: &[PathBuf], apps: &[App]) -> Option<String> {
    let found = if shortcut.is_file() {
        Some(shortcut.to_path_buf())
    } else {
        shortcut.file_name().and_then(|name| find(desktops, name))
    };
    match found {
        Some(found) => match copy_into(&found, kept) {
            Ok(copy) => Some(copy.to_string_lossy().to_string()),
            Err(error) => {
                crate::log::line(&format!("could not keep a pinned shortcut: {error}"));
                None
            }
        },
        None => by_name(apps, &shortcut.file_stem()?.to_string_lossy()),
    }
}

/// Copies a shortcut into `folder`, next to any other of the same name; one
/// already there is not copied again.
fn copy_into(shortcut: &Path, folder: &Path) -> std::io::Result<PathBuf> {
    let content = std::fs::read(shortcut)?;
    std::fs::create_dir_all(folder)?;
    let stem = shortcut.file_stem().unwrap_or_default().to_string_lossy();
    let extension = shortcut.extension().unwrap_or_default().to_string_lossy();
    let mut copy = folder.join(format!("{stem}.{extension}"));
    let mut n = 2;
    while copy.exists() {
        if std::fs::read(&copy)? == content {
            return Ok(copy);
        }
        copy = folder.join(format!("{stem} ({n}).{extension}"));
        n += 1;
    }
    std::fs::write(&copy, content)?;
    Ok(copy)
}

/// The file `name` in `folders` or the folders in them, nearest first.
fn find(folders: &[PathBuf], name: &std::ffi::OsStr) -> Option<PathBuf> {
    // A desktop can hold whole projects: neither deep nor for long.
    const DEPTH: u32 = 3;
    const MOST: usize = 500;
    let mut queue: VecDeque<(PathBuf, u32)> = folders.iter().map(|f| (f.clone(), 0)).collect();
    for _ in 0..MOST {
        let (folder, depth) = queue.pop_front()?;
        let file = folder.join(name);
        if file.is_file() {
            return Some(file);
        }
        if depth < DEPTH
            && let Ok(entries) = std::fs::read_dir(&folder)
        {
            queue.extend(
                entries
                    .flatten()
                    .filter(|entry| entry.file_type().is_ok_and(|t| t.is_dir()))
                    .map(|entry| (entry.path(), depth + 1)),
            );
        }
    }
    None
}

/// What to pin for a window of the app `window_app` (an id from the
/// tracker): its entry among `apps` when it has one, so the pin is named
/// and opens as in Start, else the id itself. Requires COM; resolves
/// shortcuts, so call it off the UI thread.
#[must_use]
pub fn app_for_window(apps: &[App], window_app: &str) -> String {
    if let Some(app) = apps.iter().find(|a| a.id.eq_ignore_ascii_case(window_app)) {
        return app.id.clone();
    }
    apps.iter()
        .find(|app| Pin::new(&app.id).owns(window_app))
        .map_or_else(|| window_app.to_string(), |app| app.id.clone())
}

/// File Explorer's windows belong to explorer.exe, while its pin points at
/// a shell item.
fn explorer() -> Option<String> {
    let windir = std::env::var_os("WINDIR")?;
    Some(
        PathBuf::from(windir)
            .join("explorer.exe")
            .to_string_lossy()
            .to_lowercase(),
    )
}

fn by_aumid(apps: &[App], aumid: &str) -> Option<String> {
    apps.iter()
        .find(|app| {
            app.id
                .strip_prefix(APPS_FOLDER)
                .is_some_and(|id| id.eq_ignore_ascii_case(aumid))
        })
        .map(|app| app.id.clone())
}

fn by_name(apps: &[App], name: &str) -> Option<String> {
    apps.iter()
        .find(|app| app.name.eq_ignore_ascii_case(name))
        .map(|app| app.id.clone())
}

/// The pinned shortcuts, by name.
fn shortcuts() -> Vec<PathBuf> {
    let Some(appdata) = std::env::var_os("APPDATA") else {
        return Vec::new();
    };
    let folder = PathBuf::from(appdata)
        .join("Microsoft")
        .join("Internet Explorer")
        .join("Quick Launch")
        .join("User Pinned")
        .join("TaskBar");
    let Ok(entries) = std::fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut list: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("lnk")))
        .collect();
    list.sort();
    list
}

/// A text property of a shortcut or an app (its AppUserModelID, its
/// target), by parsing name.
fn shortcut_property(path: &str, key: &windows::Win32::Foundation::PROPERTYKEY) -> Option<String> {
    // SAFETY: COM call with a path string alive for its duration.
    let value = unsafe {
        let store: IPropertyStore =
            SHGetPropertyStoreFromParsingName(&HSTRING::from(path), None, GPS_DEFAULT).ok()?;
        store.GetValue(key).ok()?
    };
    let text = value.to_string();
    (!text.is_empty()).then_some(text)
}

/// Store apps' AppUserModelIDs in the taskbar's `Favorites` value.
fn store_pins() -> Vec<String> {
    let mut size = 0u32;
    let key = w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\Taskband");
    // SAFETY: A size query, then a read into a buffer of that size.
    unsafe {
        if RegGetValueW(
            HKEY_CURRENT_USER,
            key,
            w!("Favorites"),
            RRF_RT_REG_BINARY,
            None,
            None,
            Some(&mut size),
        )
        .is_err()
        {
            return Vec::new();
        }
        let mut bytes = vec![0u8; size as usize];
        if RegGetValueW(
            HKEY_CURRENT_USER,
            key,
            w!("Favorites"),
            RRF_RT_REG_BINARY,
            None,
            Some(bytes.as_mut_ptr().cast()),
            Some(&mut size),
        )
        .is_err()
        {
            return Vec::new();
        }
        bytes.truncate(size as usize);
        aumids_in(&bytes)
    }
}

/// Finds `Name_publisherid!App` ids among the UTF-16 strings of a blob.
fn aumids_in(bytes: &[u8]) -> Vec<String> {
    let units: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|c| u16::from_le_bytes(*c))
        .collect();
    let text = String::from_utf16_lossy(&units);
    let mut found: Vec<String> = Vec::new();
    for token in text.split(|c: char| !(c.is_ascii_alphanumeric() || "._-!".contains(c))) {
        let Some((family, app)) = token.split_once('!') else {
            continue;
        };
        let publisher = family.rsplit_once('_').map(|(_, p)| p);
        let looks_right = !app.is_empty()
            && publisher.is_some_and(|p| {
                p.len() == 13
                    && p.chars()
                        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
            });
        if looks_right && !found.iter().any(|f| f == token) {
            found.push(token.to_string());
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn utf16(text: &str) -> Vec<u8> {
        text.encode_utf16().flat_map(u16::to_le_bytes).collect()
    }

    #[test]
    fn finds_store_ids_in_a_blob() {
        let mut blob = vec![0u8, 1, 2, 3];
        blob.extend(utf16(
            "\0\u{1}Microsoft.WindowsStore_8wekyb3d8bbwe!App\0junk!x\0",
        ));
        blob.extend(utf16(
            "C:\\path\\file.lnk\0Microsoft.WindowsStore_8wekyb3d8bbwe!App",
        ));
        assert_eq!(
            aumids_in(&blob),
            ["Microsoft.WindowsStore_8wekyb3d8bbwe!App"]
        );
    }

    #[test]
    fn matches_by_id_then_name() {
        let app = |id: &str, name: &str| App {
            id: format!("{APPS_FOLDER}{id}"),
            name: name.into(),
            search: name.to_lowercase(),
        };
        let apps = [
            app("Microsoft.Windows.Explorer", "Explorador de archivos"),
            app("Brave", "Brave"),
        ];
        assert_eq!(
            by_aumid(&apps, "microsoft.windows.explorer").as_deref(),
            Some(format!("{APPS_FOLDER}Microsoft.Windows.Explorer").as_str())
        );
        assert_eq!(
            by_name(&apps, "brave").as_deref(),
            Some(format!("{APPS_FOLDER}Brave").as_str())
        );
        assert_eq!(by_name(&apps, "Edge"), None);
    }

    #[test]
    fn a_pinned_shortcut_outlives_the_desktops() -> std::io::Result<()> {
        let base = std::env::temp_dir().join(format!("norbanner-pins-{}", std::process::id()));
        let (desktop, kept) = (base.join("Desktop"), base.join("pins"));
        let games = desktop.join("Games");
        std::fs::create_dir_all(&games)?;
        let desktops = [desktop.clone()];
        let shortcut = desktop.join("Game.lnk");
        let keep = |path: &Path| keep_in(path, &kept, &desktops, &[]).map(PathBuf::from);

        // Kept once, however often it is pinned, and still there after.
        std::fs::write(&shortcut, "one")?;
        let copy = kept.join("Game.lnk");
        assert_eq!(keep(&shortcut), Some(copy.clone()));
        assert_eq!(keep(&shortcut), Some(copy.clone()));
        std::fs::remove_file(&shortcut)?;
        assert_eq!(std::fs::read_to_string(&copy)?, "one");

        // Another of the same name does not take its place.
        std::fs::write(&shortcut, "two")?;
        assert_eq!(keep(&shortcut), Some(kept.join("Game (2).lnk")));

        // Put in a folder before it was kept: found there.
        std::fs::remove_file(&shortcut)?;
        std::fs::write(games.join("Moved.url"), "three")?;
        assert_eq!(
            keep(&desktop.join("Moved.url")),
            Some(kept.join("Moved.url"))
        );

        // Deleted: the app of that name, if there is one.
        let app = App {
            id: format!("{APPS_FOLDER}Gone"),
            name: "Gone".into(),
            search: "gone".into(),
        };
        let gone = desktop.join("Gone.lnk");
        assert_eq!(keep(&gone), None);
        assert_eq!(
            keep_in(&gone, &kept, &desktops, std::slice::from_ref(&app)),
            Some(app.id.clone())
        );
        std::fs::remove_dir_all(&base)
    }

    #[test]
    fn only_shortcuts_out_of_the_bars_folder_are_loose() {
        assert!(is_loose(r"C:\Users\a\Desktop\Game.LNK"));
        assert!(is_loose(r"C:\Users\a\Desktop\Game.url"));
        assert!(!is_loose(r"C:\Games\game.exe"));
        assert!(!is_loose(&format!("{APPS_FOLDER}Brave")));
        assert!(!is_loose(&kept_folder().join("Game.lnk").to_string_lossy()));
    }

    #[test]
    fn a_pin_owns_its_windows_by_any_key() {
        let pin = Pin {
            id: format!("{APPS_FOLDER}Brave"),
            keys: vec![
                format!("{APPS_FOLDER}brave").to_lowercase(),
                r"c:\program files\brave\brave.exe".into(),
            ],
        };
        assert!(pin.owns(r"C:\Program Files\Brave\brave.exe"));
        assert!(pin.owns(&format!("{APPS_FOLDER}Brave")));
        assert!(!pin.owns(r"c:\windows\explorer.exe"));
    }
}
