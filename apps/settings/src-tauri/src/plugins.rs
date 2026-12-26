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
    plugins::{self, Plugin},
    shell_link,
};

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
pub async fn list_plugins() -> Result<Vec<Plugin>, String> {
    work(|| Ok(plugins::list())).await
}

#[tauri::command]
pub async fn refresh_plugins() -> Result<Vec<Plugin>, String> {
    work(plugins::refresh).await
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

/// Only a repository's own page: never an address from the window.
#[tauri::command]
pub async fn open_plugin_page(repository: String) -> Result<(), String> {
    work(move || {
        let repository = plugins::parse_repository(&repository).ok_or("bad_repository")?;
        launcher::open(&format!("https://github.com/{repository}")).map_err(|e| e.to_string())
    })
    .await
}
