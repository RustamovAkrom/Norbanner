//! What the program does with Windows.

mod app;
mod bubble;
mod food;
mod gpu;
mod panel;
mod paper;
mod puppet;
mod senses;
mod settings;
#[cfg(test)]
mod tests;
mod theme;

use std::{fs, io::Write, path::PathBuf};

pub use app::run;

/// Adds a line to `%LOCALAPPDATA%\Norbanner\mascot.log`: only what goes
/// wrong.
pub fn log(line: &str) {
    let file = PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default())
        .join("Norbanner")
        .join("mascot.log");
    let long = fs::metadata(&file).is_ok_and(|m| m.len() > 128 * 1024);
    let opened = fs::OpenOptions::new()
        .create(true)
        .append(!long)
        .write(true)
        .truncate(long)
        .open(file);
    if let Ok(mut file) = opened {
        let _ = writeln!(file, "{line}");
    }
}
