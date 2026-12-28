//! GlazeWM next to Norbanner. Its default settings start a bar of their own
//! (Zebar) and keep 60 px free above the windows for it; Norbanner is the bar
//! and reserves its own space, so those two defaults are taken out. What the
//! user set differently stays.

use std::{
    env, fs, io,
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::Command,
    thread,
    time::Duration,
};

/// What the default's gaps become.
const GAP: &str = "8px";

fn config_file() -> Option<PathBuf> {
    if let Some(path) = env::var_os("GLAZEWM_CONFIG_PATH") {
        return Some(path.into());
    }
    Some(PathBuf::from(env::var_os("USERPROFILE")?).join(r".glzr\glazewm\config.yaml"))
}

/// A line without the commands that start or stop Zebar in its inline list.
fn without_zebar(line: &str) -> String {
    let (Some(open), Some(close)) = (line.find('['), line.rfind(']')) else {
        return line.to_string();
    };
    if close < open || !line.to_ascii_lowercase().contains("zebar") {
        return line.to_string();
    }
    let kept: Vec<&str> = line[open + 1..close]
        .split(',')
        .map(str::trim)
        .filter(|item| !item.to_ascii_lowercase().contains("zebar"))
        .collect();
    format!(
        "{}[{}]{}",
        &line[..open],
        kept.join(", "),
        &line[close + 1..]
    )
}

/// The value of a `key: 'value'` line, without quotes.
fn value<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    let rest = line.trim_start().strip_prefix(key)?.strip_prefix(':')?;
    Some(rest.trim().trim_matches(['\'', '"']))
}

/// The settings fitted to Norbanner, or `None` when nothing has to change.
fn fitted(text: &str) -> Option<String> {
    // The 60 px above is Zebar's room: gaps someone chose are left alone.
    let default_gaps = text.lines().any(|line| value(line, "top") == Some("60px"));
    let mut section = "";
    let lines: Vec<String> = text
        .split('\n')
        .map(|raw| {
            let (line, end) = match raw.strip_suffix('\r') {
                Some(line) => (line, "\r"),
                None => (raw, ""),
            };
            if !line.starts_with([' ', '#']) && !line.is_empty() {
                section = line;
            }
            let key = line.trim_start();
            let mut line = line.to_string();
            if key.starts_with("startup_commands:") || key.starts_with("shutdown_commands:") {
                line = without_zebar(&line);
            } else if default_gaps && section.starts_with("gaps:") {
                let old = ["inner_gap", "right", "bottom", "left"]
                    .iter()
                    .find_map(|key| value(&line, key).filter(|v| *v == "20px"))
                    .or_else(|| value(&line, "top").filter(|v| *v == "60px"));
                if let Some(old) = old.map(str::to_string) {
                    line = line.replace(&old, GAP);
                }
            }
            line + end
        })
        .collect();
    let new = lines.join("\n");
    (new != text).then_some(new)
}

/// Fits the file, keeping the first original beside it.
fn fit(path: &Path) -> io::Result<bool> {
    let Some(new) = fitted(&fs::read_to_string(path)?) else {
        return Ok(false);
    };
    let backup = path.with_extension("yaml.bak");
    if !backup.exists() {
        fs::copy(path, backup)?;
    }
    fs::write(path, new)?;
    Ok(true)
}

/// A running GlazeWM reads its settings again. Does nothing when it is not.
fn reload() {
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let Some(files) = env::var_os("ProgramFiles") else {
        return;
    };
    let cli = PathBuf::from(files).join(r"glzr.io\GlazeWM\cli\glazewm.exe");
    if cli.is_file() {
        let _ = Command::new(cli)
            .args(["command", "wm-reload-config"])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn();
    }
}

/// Fits GlazeWM's settings if it has any. Returns whether they changed.
pub fn tidy() -> bool {
    let Some(path) = config_file().filter(|path| path.is_file()) else {
        return false;
    };
    match fit(&path) {
        Ok(changed) => {
            if changed {
                crate::log::line("GlazeWM's settings fitted: no Zebar, no room kept for it");
                reload();
            }
            changed
        }
        Err(error) => {
            crate::log::line(&format!("could not fit GlazeWM's settings: {error}"));
            false
        }
    }
}

/// For its first start, when GlazeWM writes its settings only once it runs
/// (after the installer): looks for them for some minutes.
pub fn tidy_when_written() {
    let _ = thread::Builder::new()
        .name("norbanner-glazewm".into())
        .spawn(|| {
            for _ in 0..150 {
                if config_file().is_some_and(|path| path.is_file()) {
                    // Let it finish writing.
                    thread::sleep(Duration::from_secs(1));
                    tidy();
                    return;
                }
                thread::sleep(Duration::from_secs(2));
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    const DEFAULT: &str = "general:\n  startup_commands: ['shell-exec zebar']\n  shutdown_commands: ['shell-exec taskkill /IM zebar.exe /F']\ngaps:\n  inner_gap: '20px'\n  outer_gap:\n    top: '60px'\n    right: '20px'\n    bottom: '20px'\n    left: '20px'\nwindow_rules:\n  - match:\n      - window_process: { equals: 'zebar' }\n";

    #[test]
    fn the_default_loses_zebar_and_its_room() {
        let new = fitted(DEFAULT).unwrap_or_default();
        assert!(new.contains("startup_commands: []\n"));
        assert!(new.contains("shutdown_commands: []\n"));
        assert!(new.contains("inner_gap: '8px'"));
        assert!(new.contains("top: '8px'") && new.contains("left: '8px'"));
        // The rule that leaves Zebar's windows alone does no harm.
        assert!(new.contains("equals: 'zebar'"));
        assert_eq!(fitted(&new), None);
        let windows = DEFAULT.replace('\n', "\r\n");
        assert_eq!(fitted(&windows), Some(new.replace('\n', "\r\n")));
    }

    #[test]
    fn what_the_user_chose_stays() {
        let own = "general:\n  startup_commands: ['shell-exec notepad', 'shell-exec zebar']\ngaps:\n  inner_gap: '20px'\n  outer_gap:\n    top: '30px'\n";
        let new = fitted(own).unwrap_or_default();
        assert!(new.contains("startup_commands: ['shell-exec notepad']"));
        assert!(new.contains("inner_gap: '20px'") && new.contains("top: '30px'"));
    }
}
