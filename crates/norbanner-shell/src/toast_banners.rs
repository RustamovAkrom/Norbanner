//! Windows' own notification banners, hidden while Norbanner shows its own.
//!
//! Each sending app has a key under Windows' notification settings; its
//! `ShowBanner` value is the switch of the same name in Settings. A hidden
//! banner still reaches the Action Center, where Norbanner reads it. What was
//! there before is kept beside it, so it can be put back even after a crash.

use windows::{
    Win32::{
        Foundation::ERROR_SUCCESS,
        System::Registry::{
            HKEY, HKEY_CURRENT_USER, KEY_READ, KEY_SET_VALUE, REG_DWORD, REG_OPTION_NON_VOLATILE,
            RRF_RT_REG_DWORD, RegCreateKeyExW, RegDeleteValueW, RegEnumKeyExW, RegGetValueW,
            RegOpenKeyExW, RegSetValueExW,
        },
    },
    core::{HSTRING, Owned, PCWSTR, PWSTR, w},
};

const SETTINGS: &str = r"Software\Microsoft\Windows\CurrentVersion\Notifications\Settings";
const BANNER: PCWSTR = w!("ShowBanner");
/// The value `ShowBanner` had before; [`UNSET`] when it was not there.
const BEFORE: PCWSTR = w!("NorbannerShowBanner");
const UNSET: u32 = u32::MAX;

/// Hides the banners of every app Windows knows of, and of `apps`
/// (AppUserModelIDs). An app whose banners the user turned back on stays on.
pub fn hide(apps: &[String]) {
    hide_under(SETTINGS, apps);
}

/// Puts back every banner [`hide`] took away.
pub fn restore() {
    restore_under(SETTINGS);
}

fn hide_under(root: &str, apps: &[String]) {
    let mut names = subkeys(root);
    names.extend(apps.iter().filter(|a| !a.is_empty()).cloned());
    names.sort_unstable();
    names.dedup();
    for name in names {
        let path = HSTRING::from(format!("{root}\\{name}"));
        // Seen before: hidden already, or turned back on by the user.
        if read(&path, BEFORE).is_some() {
            continue;
        }
        let now = read(&path, BANNER);
        if now == Some(0) {
            continue;
        }
        if write(&path, BEFORE, now.unwrap_or(UNSET)) {
            write(&path, BANNER, 0);
        }
    }
}

fn restore_under(root: &str) {
    for name in subkeys(root) {
        let path = HSTRING::from(format!("{root}\\{name}"));
        let Some(before) = read(&path, BEFORE) else {
            continue;
        };
        let Some(key) = open(&path, KEY_SET_VALUE) else {
            continue;
        };
        // SAFETY: A live key and constant value names.
        unsafe {
            if read(&path, BANNER) == Some(0) {
                if before == UNSET {
                    let _ = RegDeleteValueW(*key, BANNER);
                } else {
                    write(&path, BANNER, before);
                }
            }
            let _ = RegDeleteValueW(*key, BEFORE);
        }
    }
}

fn open(
    path: &HSTRING,
    access: windows::Win32::System::Registry::REG_SAM_FLAGS,
) -> Option<Owned<HKEY>> {
    let mut key = HKEY::default();
    // SAFETY: The out pointer is valid; the key is closed by `Owned`.
    unsafe {
        let status = RegOpenKeyExW(HKEY_CURRENT_USER, path, None, access, &raw mut key);
        (status == ERROR_SUCCESS).then(|| Owned::new(key))
    }
}

fn subkeys(root: &str) -> Vec<String> {
    let Some(key) = open(&HSTRING::from(root), KEY_READ) else {
        return Vec::new();
    };
    let mut names = Vec::new();
    for index in 0.. {
        // A key name is at most 255 characters.
        let mut name = [0u16; 256];
        let mut len = name.len() as u32;
        // SAFETY: The buffer is as long as `len` says.
        let status = unsafe {
            RegEnumKeyExW(
                *key,
                index,
                Some(PWSTR(name.as_mut_ptr())),
                &raw mut len,
                None,
                None,
                None,
                None,
            )
        };
        if status != ERROR_SUCCESS {
            break;
        }
        names.push(String::from_utf16_lossy(&name[..len as usize]));
    }
    names
}

fn read(path: &HSTRING, value: PCWSTR) -> Option<u32> {
    let mut data = 0u32;
    let mut size = 4u32;
    // SAFETY: A four-byte buffer, as `size` says, for a DWORD only.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            path,
            value,
            RRF_RT_REG_DWORD,
            None,
            Some((&raw mut data).cast()),
            Some(&raw mut size),
        )
    };
    (status == ERROR_SUCCESS).then_some(data)
}

fn write(path: &HSTRING, value: PCWSTR, data: u32) -> bool {
    let mut key = HKEY::default();
    // SAFETY: Valid out pointer; the key is closed by `Owned`; the data is
    // the four bytes of a DWORD.
    unsafe {
        if RegCreateKeyExW(
            HKEY_CURRENT_USER,
            path,
            None,
            PCWSTR::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_SET_VALUE,
            None,
            &raw mut key,
            None,
        ) != ERROR_SUCCESS
        {
            return false;
        }
        let key = Owned::new(key);
        RegSetValueExW(*key, value, None, REG_DWORD, Some(&data.to_le_bytes())) == ERROR_SUCCESS
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::Registry::RegDeleteTreeW;

    #[test]
    fn banners_are_hidden_and_put_back_as_they_were() {
        // A scratch key, never Windows' own settings.
        let root = format!(r"Software\Norbanner-test-{}", std::process::id());
        let path = |app: &str| HSTRING::from(format!("{root}\\{app}"));
        assert!(write(&path("on"), BANNER, 1));
        assert!(write(&path("off"), BANNER, 0));

        hide_under(&root, &["new".to_string()]);
        for app in ["on", "off", "new"] {
            assert_eq!(read(&path(app), BANNER), Some(0), "{app}");
        }
        // Turned back on by the user: left alone.
        assert!(write(&path("on"), BANNER, 1));
        hide_under(&root, &[]);
        assert_eq!(read(&path("on"), BANNER), Some(1));
        assert!(write(&path("on"), BANNER, 0));

        restore_under(&root);
        assert_eq!(read(&path("on"), BANNER), Some(1));
        assert_eq!(read(&path("off"), BANNER), Some(0));
        assert_eq!(read(&path("new"), BANNER), None);
        assert_eq!(read(&path("on"), BEFORE), None);

        // SAFETY: Removes only this test's own key.
        unsafe {
            let _ = RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(root.as_str()));
        }
    }
}
