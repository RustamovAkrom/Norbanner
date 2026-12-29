//! The mascot's program, a plugin of Norbanner that also runs alone. She is
//! drawn in one window over the whole desktop, see-through and out of the
//! mouse's way except where she is.
//!
//! `norbanner-mascot.exe` opens her, or calls her to the pointer when she is
//! already there; closing its window (`WM_CLOSE`), as Norbanner does before
//! it updates or removes a plugin, makes her say goodbye.

#![windows_subsystem = "windows"]

mod program;

fn main() {
    if let Err(error) = program::run() {
        program::log(&format!("she cannot be here: {error:#}"));
        std::process::exit(1);
    }
}
