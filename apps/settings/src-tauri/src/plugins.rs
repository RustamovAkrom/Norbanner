//! The Plugins page: programs from GitHub or the computer that the launcher
//! opens too (see `norbanner_shell::plugins`).

use std::{
    collections::BTreeMap,
    path::Path,
    sync::{Mutex, MutexGuard, PoisonError},
};

use serde::Serialize;
use tauri::Manager;

use norbanner_shell::{
    launcher,
    plugins::{self, Entry, Plugin},
    shell_link,
};

/// A plugin and how it is now.
#[derive(Serialize)]
pub struct Shown {
    #[serde(flatten)]
    plugin: Plugin,
    running: bool,
}

fn shown() -> Vec<Shown> {
    plugins::list_open()
        .into_iter()
        .map(|(plugin, running)| Shown { plugin, running })
        .collect()
}

async fn work<R: Send + 'static>(
    f: impl FnOnce() -> Result<R, String> + Send + 'static,
) -> Result<R, String> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|e| e.to_string())?
}

/// The launcher lists what is installed: tell it that changed.
fn tell_shell() {
    let _ = shell_link::send("apps reload");
}

#[tauri::command]
pub async fn list_plugins() -> Result<Vec<Shown>, String> {
    work(|| Ok(shown())).await
}

#[tauri::command]
pub async fn refresh_plugins() -> Result<Vec<Shown>, String> {
    work(|| plugins::refresh().map(|_| shown())).await
}

#[tauri::command]
pub async fn add_plugin_repository(repository: String) -> Result<Plugin, String> {
    work(move || plugins::add_repository(&repository)).await
}

/// Windows' open dialog for a program; `None` when cancelled.
#[tauri::command]
pub async fn add_plugin_program(
    window: tauri::WebviewWindow,
    filter: String,
) -> Result<Option<Plugin>, String> {
    let owner = window.hwnd().map_err(|e| e.to_string())?.0 as isize;
    work(move || {
        let Some(path) = crate::pick_file(owner, &filter, "*.exe;*.lnk") else {
            return Ok(None);
        };
        let plugin = plugins::add_program(Path::new(&path))?;
        tell_shell();
        Ok(Some(plugin))
    })
    .await
}

/// A download, kept here and not in the page: it goes on, and is shown
/// again, whatever the window does meanwhile.
#[derive(Clone, Default, Serialize)]
pub struct Download {
    received: u64,
    total: Option<u64>,
    /// Why it stopped, until it is tried again.
    error: Option<String>,
}

static DOWNLOADS: Mutex<BTreeMap<String, Download>> = Mutex::new(BTreeMap::new());

fn downloads() -> MutexGuard<'static, BTreeMap<String, Download>> {
    DOWNLOADS.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Whether something is still coming down.
pub fn downloading() -> bool {
    downloads().values().any(|d| d.error.is_none())
}

#[tauri::command]
pub fn plugin_downloads() -> BTreeMap<String, Download> {
    downloads().clone()
}

#[tauri::command]
pub async fn install_plugin(app: tauri::AppHandle, id: String) -> Result<(), String> {
    {
        let mut all = downloads();
        if all.get(&id).is_some_and(|d| d.error.is_none()) {
            return Ok(());
        }
        all.insert(id.clone(), Download::default());
    }
    let key = id.clone();
    let result = work(move || {
        plugins::install(&key, &mut |received, total| {
            if let Some(download) = downloads().get_mut(&key) {
                download.received = received;
                download.total = total;
            }
        })?;
        tell_shell();
        Ok(())
    })
    .await;
    match &result {
        Ok(()) => {
            downloads().remove(&id);
        }
        Err(error) => {
            if let Some(download) = downloads().get_mut(&id) {
                download.error = Some(error.clone());
            }
        }
    }
    // The window was closed meanwhile: nothing left to stay for.
    let hidden = app
        .get_webview_window("main")
        .is_some_and(|window| !window.is_visible().unwrap_or(true));
    if hidden && !downloading() {
        app.exit(0);
    }
    result
}

#[tauri::command]
pub async fn remove_plugin(id: String) -> Result<(), String> {
    work(move || {
        plugins::remove(&id)?;
        tell_shell();
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn open_plugin(id: String) -> Result<(), String> {
    work(move || plugins::open(&id)).await
}

#[tauri::command]
pub async fn close_plugin(id: String) -> Result<(), String> {
    work(move || plugins::close(&id)).await
}

#[tauri::command]
pub async fn set_plugin_autostart(id: String, on: bool) -> Result<(), String> {
    work(move || plugins::set_autostart(&id, on)).await
}

/// The plugins known to go well with Norbanner: those of this version, or
/// the ones on GitHub now (`newest`).
#[tauri::command]
pub async fn plugin_catalogue(newest: bool) -> Result<Vec<Entry>, String> {
    work(move || {
        Ok(if newest {
            plugins::newest()
        } else {
            plugins::catalogue()
        })
    })
    .await
}

/// What a plugin says of itself; without `id`, how to make one.
#[tauri::command]
pub async fn plugin_readme(id: Option<String>, lang: String) -> Result<String, String> {
    work(move || match id {
        Some(id) => plugins::readme(&id, &lang),
        None => plugins::guide(&lang),
    })
    .await
}

/// A picture of its README, to draw inside the window.
#[tauri::command]
pub async fn plugin_picture(id: String, link: String) -> Result<String, String> {
    work(move || plugins::picture(&id, &link)).await
}

/// A link of its README, in the browser: only to a site or a file on GitHub.
#[tauri::command]
pub async fn open_plugin_link(id: String, link: String) -> Result<(), String> {
    work(move || {
        let address = plugins::link(&id, &link).ok_or("bad_link")?;
        launcher::open(&address).map_err(|e| e.to_string())
    })
    .await
}

/// Only a plugin's own page: never an address from the window.
#[tauri::command]
pub async fn open_plugin_page(repository: String) -> Result<(), String> {
    work(move || {
        let source = plugins::Source::parse(&repository).ok_or("bad_repository")?;
        launcher::open(&source.page()).map_err(|e| e.to_string())
    })
    .await
}
