//! Fonts installed on the computer, so the family pickers and widgets can
//! use them: the user's own (Windows' "Install" on a font file) and, for the
//! pickers, the machine's as well.

use std::path::PathBuf;

use windows::{
    Win32::{
        Foundation::ERROR_NO_MORE_ITEMS,
        System::Registry::{
            HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, RegCloseKey, RegEnumValueW,
            RegOpenKeyExW,
        },
    },
    core::{PWSTR, w},
};

/// Family names of the fonts installed for this user, sorted.
#[must_use]
pub fn installed() -> Vec<String> {
    families(HKEY_CURRENT_USER)
}

/// Family names of every font on the computer (the machine's and this
/// user's), sorted.
#[must_use]
pub fn all_installed() -> Vec<String> {
    let mut names = families(HKEY_LOCAL_MACHINE);
    names.extend(families(HKEY_CURRENT_USER));
    names.sort_by_key(|n| n.to_lowercase());
    names.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
    names
}

/// A font file installed for this user.
pub struct FontFile {
    /// Its name in Windows' list: `Rubik Bold (TrueType)`.
    pub name: String,
    pub family: String,
    pub path: PathBuf,
}

/// The files of the fonts installed for this user.
#[must_use]
pub fn files() -> Vec<FontFile> {
    entries(HKEY_CURRENT_USER)
        .into_iter()
        .map(|(name, path)| FontFile {
            family: family(&name),
            name,
            path: path.into(),
        })
        .filter(|font| !font.family.is_empty() && font.path.is_absolute())
        .collect()
}

/// Family names under one `Fonts` key.
fn families(root: HKEY) -> Vec<String> {
    let mut names = Vec::new();
    for (entry, _) in entries(root) {
        let name = family(&entry);
        if !name.is_empty() && !names.contains(&name) {
            names.push(name);
        }
    }
    names.sort_by_key(|n| n.to_lowercase());
    names
}

/// Each font's name and file under one `Fonts` key.
fn entries(root: HKEY) -> Vec<(String, String)> {
    let mut found = Vec::new();
    // SAFETY: Reads the values of a key this function opens and closes; each
    // buffer goes with its length.
    unsafe {
        let mut key = HKEY::default();
        if RegOpenKeyExW(
            root,
            w!(r"Software\Microsoft\Windows NT\CurrentVersion\Fonts"),
            None,
            KEY_READ,
            &mut key,
        )
        .is_err()
        {
            return found;
        }
        for index in 0..4096 {
            let mut buffer = [0u16; 256];
            let mut len = buffer.len() as u32;
            let mut data = [0u16; 1024];
            let mut size = size_of_val(&data) as u32;
            let read = RegEnumValueW(
                key,
                index,
                Some(PWSTR(buffer.as_mut_ptr())),
                &mut len,
                None,
                None,
                Some(data.as_mut_ptr().cast()),
                Some(&mut size),
            );
            if read == ERROR_NO_MORE_ITEMS {
                break;
            }
            if read.is_err() {
                continue;
            }
            let end = data.iter().position(|&c| c == 0).unwrap_or(data.len());
            found.push((
                String::from_utf16_lossy(&buffer[..len as usize]),
                String::from_utf16_lossy(&data[..end]),
            ));
        }
        let _ = RegCloseKey(key);
    }
    found
}

/// The family in a font's registry name: "Faith Collapsing Regular
/// (TrueType)" is "Faith Collapsing"; "A & B (TrueType)" collections are
/// left out.
#[must_use]
pub fn family(entry: &str) -> String {
    let name = entry.split(" (").next().unwrap_or_default().trim();
    if name.contains(" & ") {
        return String::new();
    }
    let styles = [
        "Regular",
        "Bold",
        "Italic",
        "Light",
        "Medium",
        "Black",
        "Thin",
        "SemiBold",
        "ExtraBold",
    ];
    let mut words: Vec<&str> = name.split_whitespace().collect();
    while words.len() > 1 && words.last().is_some_and(|w| styles.contains(w)) {
        words.pop();
    }
    words.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registry_names_become_families() {
        assert_eq!(family("Faith Collapsing (TrueType)"), "Faith Collapsing");
        assert_eq!(family("Ubuntu Sans Mono (TrueType)"), "Ubuntu Sans Mono");
        assert_eq!(family("Some Font Bold Italic (OpenType)"), "Some Font");
        assert_eq!(family("Cambria & Cambria Math (TrueType)"), "");
    }
}
