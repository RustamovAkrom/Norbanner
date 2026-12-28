//! Apps running in the background with an icon in the notification area.
//!
//! Windows does not let another program host or press those icons. What it
//! does keep, under `HKCU\Control Panel\NotifyIconSettings`, is one entry
//! per app that has shown a tray icon: its program and a picture of the
//! icon. Those whose program is running now are the ones in the tray.
//!
//! Icons are decoded with WIC: call [`running`] on a thread with COM.

use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HWND, LPARAM, WAIT_OBJECT_0, WPARAM};
use windows::{
    Win32::{
        Foundation::{CloseHandle, ERROR_SUCCESS},
        System::{
            Diagnostics::ToolHelp::{
                CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
                TH32CS_SNAPPROCESS,
            },
            ProcessStatus::K32EnumProcesses,
            Registry::{
                HKEY, HKEY_CURRENT_USER, KEY_READ, RRF_RT_REG_BINARY, RRF_RT_REG_SZ, RegCloseKey,
                RegEnumKeyExW, RegGetValueW, RegOpenKeyExW,
            },
            Threading::{
                OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
                PROCESS_SYNCHRONIZE, PROCESS_TERMINATE, QueryFullProcessImageNameW,
                TerminateProcess, WaitForSingleObject,
            },
        },
        UI::WindowsAndMessaging::{
            EnumWindows, GetWindowTextLengthW, GetWindowThreadProcessId, IsWindowVisible,
            PostMessageW, WM_CLOSE,
        },
    },
    core::{BOOL, HSTRING, PCWSTR, PWSTR, w},
};

/// How long an app gets to close itself before it is ended.
const GRACE: Duration = Duration::from_secs(2);

/// How long an ended process gets to be gone.
const ENDING: Duration = Duration::from_secs(5);

/// Closes the program at `path` for good: asks each of its windows (hidden
/// ones too, where tray apps keep theirs) to close, so that it can save what
/// it has, and ends whatever is still running after a moment, as Task
/// Manager does. Its helpers go with it (see [`helpers`]). Whether nothing
/// is left: a program running as administrator cannot be ended from here.
/// Blocks: call it off the UI thread.
pub fn quit(path: &str) -> bool {
    let programs = running_programs();
    let mut pids: Vec<u32> = programs
        .iter()
        .filter(|(_, running)| running.eq_ignore_ascii_case(path))
        .map(|(pid, _)| *pid)
        .collect();
    // Before it closes: then nobody could tell whose helpers they were.
    let helpers = helpers(path, &pids, &programs, &parents(), &Places::here());
    unsafe extern "system" fn ask(hwnd: HWND, data: LPARAM) -> BOOL {
        // SAFETY: `data` is the address of `pids` for this enumeration.
        let pids = unsafe { &*(data.0 as *const Vec<u32>) };
        let mut pid = 0u32;
        // SAFETY: Plain window queries; the message is posted by value.
        unsafe {
            GetWindowThreadProcessId(hwnd, Some(&raw mut pid));
            if pids.contains(&pid) {
                let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
            }
        }
        BOOL(1)
    }
    // What the user has open of its own (a game, for a launcher) stays.
    let helpers = helpers.into_iter().filter(|pid| !shows_window(&[*pid]));
    let helpers: Vec<u32> = helpers.collect();
    let mut all = true;
    // SAFETY: `pids` outlives the enumeration, which is synchronous. The
    // handles are opened before waiting, so that no number is of another
    // process by then, and each is closed after use.
    unsafe {
        let asked = pids.clone();
        pids.extend(helpers);
        let mut open = Vec::new();
        for pid in pids {
            match OpenProcess(PROCESS_SYNCHRONIZE | PROCESS_TERMINATE, false, pid) {
                Ok(process) => open.push(process),
                Err(error) => {
                    all = false;
                    crate::log::line(&format!("tray: cannot end {path} ({pid}): {error}"));
                }
            }
        }
        let _ = EnumWindows(Some(ask), LPARAM(&raw const asked as isize));
        let end = Instant::now() + GRACE;
        for process in open {
            let left = end.saturating_duration_since(Instant::now()).as_millis() as u32;
            if WaitForSingleObject(process, left) != WAIT_OBJECT_0 {
                let ended = TerminateProcess(process, 0);
                // Ending takes a moment (and it may have closed just now):
                // only once it is over is nothing left.
                if WaitForSingleObject(process, ENDING.as_millis() as u32) != WAIT_OBJECT_0 {
                    all = false;
                    crate::log::line(&format!("tray: cannot end {path}: {ended:?}"));
                }
            }
            let _ = CloseHandle(process);
        }
    }
    all
}

/// The processes started by `pids`, or by those in turn, whose program is in
/// the folder of `path`: what a launcher or a browser inside an app leaves
/// behind. What it started from elsewhere is another program.
fn helpers(
    path: &str,
    pids: &[u32],
    programs: &[(u32, String)],
    parents: &[(u32, u32)],
    places: &Places,
) -> Vec<u32> {
    let Some((folder, _)) = path.rsplit_once('\\') else {
        return Vec::new();
    };
    let folder = format!("{}\\", folder.to_lowercase());
    // Windows' own programs live together: none is another's helper.
    if folder.starts_with(&places.windows) {
        return Vec::new();
    }
    let mut family = pids.to_vec();
    // In a folder that is only the app's, also those left by one that closed.
    let own = |root: &String| folder.len() > root.len() && folder.starts_with(root);
    if places.apps.iter().any(own) {
        let alone = |pid: u32| {
            parents
                .iter()
                .find(|(p, _)| *p == pid)
                .is_some_and(|(_, of)| !parents.iter().any(|(p, _)| p == of))
        };
        for (pid, program) in programs {
            if program.to_lowercase().starts_with(&folder) && !family.contains(pid) && alone(*pid) {
                family.push(*pid);
            }
        }
    }
    let mut next = 0;
    while let Some(&parent) = family.get(next) {
        next += 1;
        for &(pid, _) in parents.iter().filter(|(_, of)| *of == parent) {
            let ours = programs
                .iter()
                .any(|(p, program)| *p == pid && program.to_lowercase().starts_with(&folder));
            if ours && !family.contains(&pid) {
                family.push(pid);
            }
        }
    }
    family.split_off(pids.len())
}

/// Folders that say whose the programs in them are; lower case, ending in `\`.
struct Places {
    windows: String,
    /// Where each installed app has a folder of its own.
    apps: Vec<String>,
}

impl Places {
    fn here() -> Self {
        let folder = |name: &str| {
            let path = std::env::var(name).ok()?.to_lowercase();
            (!path.is_empty()).then(|| format!("{}\\", path.trim_end_matches('\\')))
        };
        Self {
            windows: folder("SystemRoot").unwrap_or_else(|| r"c:\windows\".into()),
            apps: ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"]
                .into_iter()
                .filter_map(folder)
                .collect(),
        }
    }
}

/// Every process with the one that started it.
fn parents() -> Vec<(u32, u32)> {
    let mut all = Vec::new();
    // SAFETY: A snapshot read into an entry of the size it says, and closed.
    unsafe {
        let Ok(snapshot) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return all;
        };
        let mut entry = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut more = Process32FirstW(snapshot, &raw mut entry).is_ok();
        while more {
            all.push((entry.th32ProcessID, entry.th32ParentProcessID));
            more = Process32NextW(snapshot, &raw mut entry).is_ok();
        }
        let _ = CloseHandle(snapshot);
    }
    all
}

/// Whether any of these processes has a window the user can see, minimized
/// ones included (a titled one: tray apps keep blank helpers).
fn shows_window(pids: &[u32]) -> bool {
    struct Search<'a> {
        pids: &'a [u32],
        found: bool,
    }
    unsafe extern "system" fn look(hwnd: HWND, data: LPARAM) -> BOOL {
        // SAFETY: `data` is the address of `search` for this enumeration.
        let search = unsafe { &mut *(data.0 as *mut Search) };
        let mut pid = 0u32;
        // SAFETY: Plain window queries.
        search.found = unsafe {
            GetWindowThreadProcessId(hwnd, Some(&raw mut pid));
            search.pids.contains(&pid)
                && IsWindowVisible(hwnd).as_bool()
                && GetWindowTextLengthW(hwnd) > 0
                && !crate::tracker::is_cloaked(hwnd)
        };
        BOOL(i32::from(!search.found))
    }
    let mut search = Search { pids, found: false };
    // SAFETY: `search` outlives the enumeration, which is synchronous.
    unsafe {
        let _ = EnumWindows(Some(look), LPARAM(&raw mut search as isize));
    }
    search.found
}

use crate::{icons::IconImage, imagery};

/// An app with a tray icon whose program is running.
pub struct TrayApp {
    /// The running program's full path (opens it again).
    pub path: String,
    /// Its tooltip's first line, or the program's name.
    pub name: String,
    pub icon: Option<IconImage>,
}

/// The tray's apps, in the order Windows lists them.
#[must_use]
pub fn running() -> Vec<TrayApp> {
    let processes = running_programs();
    let mut seen = std::collections::HashSet::new();
    let mut apps = Vec::new();
    for entry in entries() {
        // Explorer draws the system's own icons (volume, network…).
        if leaf(&entry.program) == "explorer.exe" {
            continue;
        }
        let Some((_, path)) = processes
            .iter()
            .find(|(_, path)| same_program(&entry.program, path))
        else {
            continue;
        };
        if !seen.insert(path.to_lowercase()) {
            continue;
        }
        let name = entry
            .tooltip
            .lines()
            .next()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .map_or_else(|| stem(path), str::to_string);
        apps.push(TrayApp {
            path: path.clone(),
            name,
            icon: entry
                .icon
                .and_then(|png| imagery::decode(&png, 64, 1_000_000)),
        });
    }
    apps
}

/// Whether the registry's `program` is the running `path`. The registry
/// writes known folders as GUIDs (`{…}\Steam\steam.exe`), so what follows
/// the GUID must end the path; a plain path must be the whole path.
fn same_program(program: &str, path: &str) -> bool {
    let program = program.trim().to_lowercase().replace('/', "\\");
    let path = path.to_lowercase();
    match program
        .strip_prefix('{')
        .and_then(|rest| rest.split_once('}'))
    {
        Some((_, rest)) if rest.len() > 1 && rest.starts_with('\\') => path.ends_with(rest),
        _ => !program.is_empty() && path == program,
    }
}

/// The file name of a path, lower case (`C:\A\Steam.exe` → `steam.exe`).
fn leaf(path: &str) -> String {
    path.rsplit(['\\', '/'])
        .next()
        .unwrap_or_default()
        .trim()
        .to_lowercase()
}

/// The file name without its extension, as written.
fn stem(path: &str) -> String {
    let file = path.rsplit(['\\', '/']).next().unwrap_or_default();
    file.rsplit_once('.')
        .map_or(file, |(stem, _)| stem)
        .to_string()
}

struct Entry {
    program: String,
    tooltip: String,
    icon: Option<Vec<u8>>,
}

const SETTINGS: PCWSTR = w!(r"Control Panel\NotifyIconSettings");

fn entries() -> Vec<Entry> {
    let mut out = Vec::new();
    // SAFETY: Registry reads into buffers of the sizes passed; the key is
    // closed before returning.
    unsafe {
        let mut key = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, SETTINGS, None, KEY_READ, &raw mut key) != ERROR_SUCCESS
        {
            return out;
        }
        for index in 0..512 {
            let mut name = [0u16; 128];
            let mut len = name.len() as u32;
            if RegEnumKeyExW(
                key,
                index,
                Some(PWSTR(name.as_mut_ptr())),
                &raw mut len,
                None,
                None,
                None,
                None,
            ) != ERROR_SUCCESS
            {
                break;
            }
            let sub = HSTRING::from_wide(&name[..len as usize]);
            let Some(program) = string(key, &sub, w!("ExecutablePath")) else {
                continue;
            };
            out.push(Entry {
                program,
                tooltip: string(key, &sub, w!("InitialTooltip")).unwrap_or_default(),
                icon: binary(key, &sub, w!("IconSnapshot")),
            });
        }
        let _ = RegCloseKey(key);
    }
    out
}

/// # Safety
/// `key` is an open registry key.
unsafe fn string(key: HKEY, sub: &HSTRING, value: PCWSTR) -> Option<String> {
    let mut buffer = [0u16; 1024];
    let mut size = (buffer.len() * 2) as u32;
    // SAFETY: Reads at most `size` bytes into `buffer`.
    let result = unsafe {
        RegGetValueW(
            key,
            sub,
            value,
            RRF_RT_REG_SZ,
            None,
            Some(buffer.as_mut_ptr().cast()),
            Some(&raw mut size),
        )
    };
    if result != ERROR_SUCCESS {
        return None;
    }
    let chars = (size as usize / 2).saturating_sub(1);
    Some(String::from_utf16_lossy(&buffer[..chars.min(buffer.len())]))
}

/// # Safety
/// `key` is an open registry key.
unsafe fn binary(key: HKEY, sub: &HSTRING, value: PCWSTR) -> Option<Vec<u8>> {
    let mut size = 0u32;
    // SAFETY: A size query, then a read into a buffer of that size.
    unsafe {
        if RegGetValueW(
            key,
            sub,
            value,
            RRF_RT_REG_BINARY,
            None,
            None,
            Some(&raw mut size),
        ) != ERROR_SUCCESS
            || size == 0
            || size > 1024 * 1024
        {
            return None;
        }
        let mut bytes = vec![0u8; size as usize];
        if RegGetValueW(
            key,
            sub,
            value,
            RRF_RT_REG_BINARY,
            None,
            Some(bytes.as_mut_ptr().cast()),
            Some(&raw mut size),
        ) != ERROR_SUCCESS
        {
            return None;
        }
        bytes.truncate(size as usize);
        Some(bytes)
    }
}

/// Every running program: its process id and full path.
fn running_programs() -> Vec<(u32, String)> {
    let mut map = Vec::new();
    let mut pids = vec![0u32; 4096];
    let mut needed = 0u32;
    // SAFETY: The id buffer has the size passed; each process handle is
    // closed after its name is read.
    unsafe {
        if !K32EnumProcesses(pids.as_mut_ptr(), (pids.len() * 4) as u32, &raw mut needed).as_bool()
        {
            return map;
        }
        pids.truncate(needed as usize / 4);
        for pid in pids {
            let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
                continue;
            };
            let mut buffer = [0u16; 1024];
            let mut len = buffer.len() as u32;
            if QueryFullProcessImageNameW(
                process,
                PROCESS_NAME_WIN32,
                PWSTR(buffer.as_mut_ptr()),
                &raw mut len,
            )
            .is_ok()
            {
                map.push((pid, String::from_utf16_lossy(&buffer[..len as usize])));
            }
            let _ = CloseHandle(process);
        }
    }
    map
}

#[cfg(test)]
mod tests {
    use super::{Places, helpers, leaf, quit, same_program, shows_window, stem};

    #[test]
    fn closing_a_program_ends_it_and_its_helpers() -> std::io::Result<()> {
        use std::{fs, os::windows::process::CommandExt, process};
        // Programs that no message closes: consoles waiting to be written to.
        let folder = std::env::temp_dir().join(format!("norbanner-quit-{}", process::id()));
        fs::create_dir_all(folder.join("bin"))?;
        let shell = std::env::var_os("ComSpec").unwrap_or_default();
        let (tool, helper) = (folder.join("tool.exe"), folder.join("bin\\helper.exe"));
        fs::copy(&shell, &tool)?;
        fs::copy(&shell, &helper)?;
        let mut child = process::Command::new(&tool)
            .args(["/d", "/c", "bin\\helper.exe /d /k"])
            .current_dir(&folder)
            .stdin(process::Stdio::piped())
            .stdout(process::Stdio::null())
            .creation_flags(0x0800_0000)
            .spawn()?;
        let running = |path: &std::path::Path| {
            let path = path.to_string_lossy();
            super::running_programs()
                .iter()
                .any(|(_, program)| program.eq_ignore_ascii_case(&path))
        };
        let start = std::time::Instant::now();
        while !running(&helper) && start.elapsed().as_secs() < 10 {
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        let began = running(&tool) && running(&helper);
        let ended = quit(&tool.to_string_lossy());
        child.wait()?;
        let left = running(&tool) || running(&helper);
        let _ = fs::remove_dir_all(folder);
        assert!(began, "the program and its helper did not start");
        assert!(ended, "quit could not end them");
        assert!(!left, "one of them is still running");
        Ok(())
    }

    #[test]
    fn helpers_are_what_a_program_started_from_its_own_folder() {
        let programs = [
            (1, r"C:\App\app.exe".to_string()),
            (2, r"C:\App\bin\web.exe".to_string()),
            (3, r"C:\App\bin\gpu.exe".to_string()),
            (4, r"C:\Other\game.exe".to_string()),
            (5, r"C:\App\bin\web.exe".to_string()),
        ];
        // The last one was started by someone else.
        let parents = [(1, 9), (2, 1), (3, 2), (4, 1), (5, 9), (9, 1)];
        let places = |apps: &str| Places {
            windows: r"c:\windows\".into(),
            apps: vec![apps.into()],
        };
        let find = |parents: &[(u32, u32)], places: &Places| {
            helpers(r"c:\app\app.exe", &[1], &programs, parents, places)
        };
        assert_eq!(find(&parents, &places(r"d:\")), [2, 3]);
        // The one that started it closed: it is the app's, if the folder is.
        let left = [(1, 9), (2, 1), (3, 2), (4, 1), (5, 8), (9, 1)];
        assert_eq!(find(&left, &places(r"d:\")), [2, 3]);
        assert_eq!(find(&left, &places(r"c:\")), [5, 2, 3]);
        // Never among Windows' own.
        let system = [
            (1, r"C:\Windows\System32\tray.exe".to_string()),
            (2, r"C:\Windows\System32\other.exe".to_string()),
        ];
        let path = r"C:\Windows\System32\tray.exe";
        assert!(helpers(path, &[1], &system, &[(1, 9), (2, 1)], &places(r"c:\")).is_empty());
    }

    #[test]
    fn a_program_showing_a_window_is_told_from_one_that_hid() -> windows::core::Result<()> {
        use windows::{
            Win32::UI::WindowsAndMessaging::{
                CreateWindowExW, DestroyWindow, SW_HIDE, SW_SHOWNOACTIVATE, ShowWindow,
                WS_EX_NOACTIVATE, WS_POPUP,
            },
            core::w,
        };
        let pid = [std::process::id()];
        // SAFETY: A window of this test, destroyed before it ends.
        let (hidden, shown, hidden_again) = unsafe {
            let window = CreateWindowExW(
                WS_EX_NOACTIVATE,
                w!("STATIC"),
                w!("Save changes?"),
                WS_POPUP,
                0,
                0,
                20,
                20,
                None,
                None,
                None,
                None,
            )?;
            let hidden = shows_window(&pid);
            let _ = ShowWindow(window, SW_SHOWNOACTIVATE);
            let shown = shows_window(&pid);
            let _ = ShowWindow(window, SW_HIDE);
            let again = shows_window(&pid);
            DestroyWindow(window)?;
            (hidden, shown, again)
        };
        assert!(!hidden && shown && !hidden_again);
        Ok(())
    }

    #[test]
    fn names_programs() {
        assert_eq!(leaf(r"{GUID}\Some App\App.EXE"), "app.exe");
        assert_eq!(leaf("plain.exe"), "plain.exe");
        assert_eq!(stem(r"C:\Tools\My Tool.exe"), "My Tool");
        assert_eq!(stem("noext"), "noext");
    }

    #[test]
    fn matches_programs_by_their_path() {
        let packaged = r"{6D809377-0000}\WindowsApps\Some_1.0_x64\app\tool.exe";
        assert!(same_program(
            packaged,
            r"C:\Program Files\WindowsApps\Some_1.0_x64\app\Tool.exe"
        ));
        // The same file name, another program.
        assert!(!same_program(packaged, r"C:\Users\me\bin\tool.exe"));
        assert!(same_program(r"C:\A\b.exe", r"c:\a\B.EXE"));
        assert!(!same_program(r"C:\A\b.exe", r"C:\X\b.exe"));
        assert!(!same_program("", r"C:\A\b.exe"));
    }
}
