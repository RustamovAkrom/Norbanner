//! Plugins: other programs kept next to Norbanner. One comes from a GitHub
//! repository (its latest release's program is downloaded, checked against
//! the digest GitHub publishes and kept in Norbanner's folder) or is a
//! program already on the computer. The launcher lists them as apps.
//!
//! A plugin is a program of its own: it runs in its own process, never
//! inside the shell, and only when the user opens it or asks for it to open
//! with Norbanner.
//!
//! One repository may keep several, each in `plugins/<name>` with releases of
//! its own (`<name>-v1.0.0`): that is how Norbanner's own are kept. See
//! `plugins/README.md`.

use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::Mutex,
};

use serde::{Deserialize, Serialize};

mod catalogue;
mod readme;
mod running;

pub use catalogue::{Entry, catalogue, newest};
pub use readme::{guide, link, picture, readme};

use crate::google_fonts::{download, get};

/// What GitHub may answer, and the largest program downloaded.
const MAX_ANSWER: usize = 4 * 1024 * 1024;
const MAX_PROGRAM: usize = 512 * 1024 * 1024;

/// Norbanner's own repository.
const OURS: &str = "NobodyNot543/Norbanner";

/// One plugin, as `plugins.json` keeps it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Plugin {
    /// `owner/repo`, `owner/repo/plugins/name`, or the program's path for one
    /// on the computer.
    pub id: String,
    pub name: String,
    pub description: String,
    /// Whether it comes from GitHub.
    pub github: bool,
    /// The installed release's tag (empty: not installed yet).
    pub version: String,
    /// The newest release's tag, as last seen.
    pub latest: String,
    /// The program to open, once installed.
    pub path: String,
    /// Whether it opens with Norbanner.
    pub autostart: bool,
}

/// Where on GitHub a plugin is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Source {
    /// `owner/repo`.
    pub repository: String,
    /// Its folder's name in `plugins/`, in a repository that has several.
    pub folder: Option<String>,
}

impl Source {
    /// What the user typed, or an id: a repository, or a folder of its
    /// `plugins`, or a link to either.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let repository = parse_repository(text);
        let link = text.trim().split(['?', '#']).next()?.trim_end_matches('/');
        let path = match link.split_once("github.com/") {
            Some((_, path)) => path,
            None => link,
        };
        let parts: Vec<&str> = path.split('/').collect();
        let (owner, repo, folder) = match parts[..] {
            [owner, repo, "plugins", name] => (owner, repo, name),
            [owner, repo, "tree" | "blob", _, "plugins", name, ..] => (owner, repo, name),
            _ => {
                return Some(Self {
                    repository: repository?,
                    folder: None,
                });
            }
        };
        // Only a link to GitHub, or no link at all.
        if link.contains("://") && repository.is_none() {
            return None;
        }
        let repository = parse_repository(&format!("{owner}/{repo}"))?;
        valid(folder).then(|| Self {
            repository,
            folder: Some(folder.to_owned()),
        })
    }

    #[must_use]
    pub fn id(&self) -> String {
        match &self.folder {
            Some(name) => format!("{}/plugins/{name}", self.repository),
            None => self.repository.clone(),
        }
    }

    /// Its page on GitHub.
    #[must_use]
    pub fn page(&self) -> String {
        match &self.folder {
            Some(name) => format!(
                "https://github.com/{}/tree/HEAD/plugins/{name}",
                self.repository
            ),
            None => format!("https://github.com/{}", self.repository),
        }
    }
}

/// A release's file to download.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Asset {
    name: String,
    url: String,
    size: u64,
    sha256: Option<String>,
}

/// One change to the list at a time.
static LIST: Mutex<()> = Mutex::new(());

fn folder() -> PathBuf {
    PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default())
        .join("Norbanner")
        .join("plugins")
}

fn list_file() -> PathBuf {
    folder().join("plugins.json")
}

/// The plugins added so far.
#[must_use]
pub fn list() -> Vec<Plugin> {
    fs::read(list_file())
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

fn edit<R>(change: impl FnOnce(&mut Vec<Plugin>) -> R) -> Result<R, String> {
    let _one = LIST.lock().map_err(|_| "plugins unavailable".to_string())?;
    let mut plugins = list();
    let result = change(&mut plugins);
    let save = || -> io::Result<()> {
        fs::create_dir_all(folder())?;
        let temporary = list_file().with_extension("tmp");
        fs::write(&temporary, serde_json::to_vec_pretty(&plugins)?)?;
        fs::rename(temporary, list_file())
    };
    save().map_err(|e| e.to_string())?;
    Ok(result)
}

/// `owner/repo` from what the user typed: that, or any link to it.
#[must_use]
pub fn parse_repository(text: &str) -> Option<String> {
    let text = text.trim();
    let text = text
        .strip_prefix("https://")
        .or_else(|| text.strip_prefix("http://"))
        .unwrap_or(text);
    let text = text.strip_prefix("www.").unwrap_or(text);
    let text = match text.strip_prefix("github.com/") {
        Some(rest) => rest,
        // Another site's link is not a repository of GitHub.
        None if text.split('/').count() != 2 => return None,
        None => text,
    };
    let mut parts = text.split(['/', '?', '#']);
    let (owner, repo) = (parts.next()?, parts.next()?);
    let repo = repo.strip_suffix(".git").unwrap_or(repo);
    (valid(owner) && valid(repo)).then(|| format!("{owner}/{repo}"))
}

/// Whether GitHub allows it as a name.
fn valid(part: &str) -> bool {
    !part.is_empty()
        && part.len() <= 100
        && !part.chars().all(|c| c == '.')
        && part
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

fn api(path: &str) -> Result<serde_json::Value, String> {
    let body = get("api.github.com", path, MAX_ANSWER)?;
    serde_json::from_slice(&body).map_err(|e| format!("unreadable answer: {e}"))
}

fn text(value: &serde_json::Value, key: &str) -> String {
    value
        .get(key)
        .and_then(serde_json::Value::as_str)
        .unwrap_or_default()
        .to_string()
}

/// The file of a release that runs on this computer: a program alone before
/// an installer, and nothing for other systems or processors.
fn choose(repository: &str, release: &serde_json::Value) -> Option<Asset> {
    let prefix = format!("https://github.com/{repository}/releases/download/").to_lowercase();
    release
        .get("assets")?
        .as_array()?
        .iter()
        .filter_map(|asset| {
            let name = text(asset, "name");
            let url = text(asset, "browser_download_url");
            let lower = name.to_lowercase();
            let other = ["arm64", "aarch64", "linux", "darwin", "macos", "debug"];
            if other.iter().any(|o| lower.contains(o))
                || !url.to_lowercase().starts_with(&prefix)
                || name.contains(['/', '\\', ':'])
                // GlazeWM's usual installer brings Zebar along.
                || (repository.eq_ignore_ascii_case(GLAZEWM) && !lower.starts_with("standalone"))
            {
                return None;
            }
            let installer = ["setup", "install"].iter().any(|s| lower.contains(s));
            let rank = match (lower.ends_with(".exe"), lower.ends_with(".msi")) {
                (true, _) if !installer => 0,
                (true, _) => 1,
                (_, true) => 2,
                _ => return None,
            };
            let sha256 = text(asset, "digest")
                .strip_prefix("sha256:")
                .map(str::to_lowercase);
            let size = asset.get("size").and_then(serde_json::Value::as_u64)?;
            Some((
                rank,
                Asset {
                    name,
                    url,
                    size,
                    sha256,
                },
            ))
        })
        .min_by_key(|(rank, _)| *rank)
        .map(|(_, asset)| asset)
}

/// GitHub answers only so many questions an hour without an account; its
/// web pages go on answering.
fn limited(error: &str) -> bool {
    error.ends_with("403") || error.ends_with("429")
}

fn page(path: &str) -> Result<String, String> {
    let body = get("github.com", path, MAX_ANSWER)?;
    Ok(String::from_utf8_lossy(&body).into_owned())
}

/// The tag of the release a release's page shows.
fn page_tag(repository: &str, html: &str) -> Option<String> {
    let marker = format!("{repository}/releases/expanded_assets/");
    let rest = &html[html.find(&marker)? + marker.len()..];
    let tag = &rest[..rest.find(['"', '\'', '?', '<'])?];
    (!tag.is_empty()).then(|| tag.to_string())
}

/// The files a release's page lists, written as the API writes them (without
/// their size, which the pages only round).
fn page_release(repository: &str, tag: &str, html: &str) -> serde_json::Value {
    let link = format!("href=\"/{repository}/releases/download/");
    let assets: Vec<serde_json::Value> = html
        .split(&link)
        .skip(1)
        .filter_map(|row| {
            let file = &row[..row.find('"')?];
            let name = file.rsplit('/').next()?;
            // What follows, up to the next file, is this one's.
            let digest = row.find("sha256:").map_or("", |at| {
                let hex = &row[at..];
                &hex[..hex.len().min(7 + 64)]
            });
            Some(serde_json::json!({
                "name": name,
                "browser_download_url":
                    format!("https://github.com/{repository}/releases/download/{file}"),
                "digest": digest,
                "size": 0,
            }))
        })
        .collect();
    serde_json::json!({ "tag_name": tag, "assets": assets })
}

fn release_from_pages(repository: &str) -> Result<serde_json::Value, String> {
    let shown = page(&format!("/{repository}/releases/latest"))?;
    let tag = page_tag(repository, &shown).ok_or("no_release")?;
    let files = page(&format!("/{repository}/releases/expanded_assets/{tag}"))?;
    Ok(page_release(repository, &tag, &files))
}

/// The newest release of a folder's plugin among all of its repository's.
fn newest_of<'a>(name: &str, releases: &'a serde_json::Value) -> Option<&'a serde_json::Value> {
    let prefix = format!("{name}-v");
    let is = |release: &serde_json::Value, key: &str| {
        release.get(key).and_then(serde_json::Value::as_bool) == Some(true)
    };
    releases.as_array()?.iter().find(|release| {
        text(release, "tag_name").starts_with(&prefix)
            && !is(release, "draft")
            && !is(release, "prerelease")
    })
}

fn latest(source: &Source) -> Result<(String, Asset), String> {
    let repository = &source.repository;
    let none = |e: String| {
        if e.ends_with("404") {
            "no_release".into()
        } else {
            e
        }
    };
    let release = match &source.folder {
        None => match api(&format!("/repos/{repository}/releases/latest")) {
            Err(e) if limited(&e) => release_from_pages(repository),
            answer => answer,
        }
        .map_err(none)?,
        Some(name) => {
            let all = api(&format!("/repos/{repository}/releases?per_page=100")).map_err(none)?;
            newest_of(name, &all).ok_or("no_release")?.clone()
        }
    };
    let asset = choose(repository, &release).ok_or("no_program")?;
    Ok((text(&release, "tag_name"), asset))
}

/// Adds the GitHub repository, or the folder of one, in `typed` (not
/// installed yet) and returns it.
///
/// # Errors
/// A short key the window has words for (`bad_repository`, `not_found`,
/// `no_release`, `no_program`), or what went wrong.
pub fn add_repository(typed: &str) -> Result<Plugin, String> {
    let source = Source::parse(typed).ok_or("bad_repository")?;
    // Over the hourly limit it is added as typed, without its description.
    let about = match api(&format!("/repos/{}", source.repository)) {
        Err(e) if limited(&e) => Ok(serde_json::json!({
            "name": source.repository.rsplit('/').next(),
            "full_name": source.repository,
        })),
        answer => answer,
    }
    .map_err(|e| {
        if e.ends_with("404") {
            "not_found".into()
        } else {
            e
        }
    })?;
    // As GitHub writes it (and where it moved to, if it was renamed).
    let source = Source {
        repository: parse_repository(&text(&about, "full_name")).unwrap_or(source.repository),
        folder: source.folder,
    };
    let (tag, _) = latest(&source)?;
    let id = source.id();
    let known = catalogue()
        .into_iter()
        .find(|e| e.id.eq_ignore_ascii_case(&id));
    let plugin = Plugin {
        name: match (&known, &source.folder) {
            (Some(entry), _) => entry.name.clone(),
            (None, Some(folder)) => folder.clone(),
            (None, None) => text(&about, "name"),
        },
        // The repository's own words are not about one of its folders.
        description: match source.folder {
            Some(_) => String::new(),
            None => text(&about, "description"),
        },
        github: true,
        latest: tag,
        autostart: known.is_some_and(|entry| entry.stays),
        id,
        ..Default::default()
    };
    edit(|plugins| {
        match plugins
            .iter_mut()
            .find(|p| p.id.eq_ignore_ascii_case(&plugin.id))
        {
            Some(known) => {
                known.latest.clone_from(&plugin.latest);
                known.clone()
            }
            None => {
                plugins.push(plugin.clone());
                plugin
            }
        }
    })
}

/// Adds a program already on the computer.
///
/// # Errors
/// `not_a_program`, or why the list could not be saved.
pub fn add_program(path: &Path) -> Result<Plugin, String> {
    let program = path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("exe") || e.eq_ignore_ascii_case("lnk"));
    if !program || !path.is_file() {
        return Err("not_a_program".into());
    }
    let id = path.display().to_string();
    let plugin = Plugin {
        name: path
            .file_stem()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default(),
        path: id.clone(),
        id,
        ..Default::default()
    };
    edit(|plugins| {
        if !plugins
            .iter()
            .any(|p| p.id.eq_ignore_ascii_case(&plugin.id))
        {
            plugins.push(plugin.clone());
        }
        plugin
    })
}

/// Whether a program is one of Norbanner's own, and the digest GitHub gives
/// proves it arrived whole. Those come from where Norbanner itself does, so
/// they open as its updates do, without Windows asking about them.
fn is_ours(source: &Source, asset: &Asset) -> bool {
    source.repository.eq_ignore_ascii_case(OURS)
        && source.folder.is_some()
        && asset.sha256.is_some()
}

/// Where the program of a plugin from GitHub is kept.
fn home(source: &Source) -> PathBuf {
    folder().join(source.id().replace('/', "~"))
}

/// Downloads the newest release of a plugin and keeps it, over the one
/// there was: an open one is asked to close first, and opens again after.
///
/// # Errors
/// A key as in [`add_repository`], `bad_download` when the file is not what
/// GitHub says it is, `in_use` while the old one is open, or what went wrong.
pub fn install(id: &str, progress: &mut dyn FnMut(u64, Option<u64>)) -> Result<Plugin, String> {
    let plugin = find(id)?;
    if !plugin.github {
        return Ok(plugin);
    }
    let source = Source::parse(&plugin.id).ok_or("bad_repository")?;
    let (tag, asset) = latest(&source)?;
    if asset.size > MAX_PROGRAM as u64 {
        return Err("bad_download".into());
    }
    let path = asset
        .url
        .strip_prefix("https://github.com")
        .ok_or("bad_download")?;
    let known = (asset.size > 0).then_some(asset.size);
    let body = download("github.com", path, MAX_PROGRAM, &mut |got, total| {
        progress(got, known.or(total));
    })?;
    let matches = known.is_none_or(|size| body.len() as u64 == size)
        && asset
            .sha256
            .as_ref()
            .is_none_or(|expected| sha256(&body).as_ref() == Some(expected));
    if !matches {
        return Err("bad_download".into());
    }
    let home = home(&source);
    fs::create_dir_all(&home).map_err(|e| e.to_string())?;
    let target = home.join(&asset.name);
    let temporary = home.join("download.tmp");
    fs::write(&temporary, &body).map_err(|e| e.to_string())?;
    // The program itself, not what an installer of it put elsewhere.
    let was_open = !running::of(&plugin.path).is_empty();
    if (was_open && !running::close(&plugin.path)) || fs::rename(&temporary, &target).is_err() {
        let _ = fs::remove_file(&temporary);
        return Err("in_use".into());
    }
    if !is_ours(&source, &asset) {
        // Marked as downloaded, as a browser does, so Windows checks it
        // (SmartScreen) the first time it opens.
        let _ = fs::write(
            format!("{}:Zone.Identifier", target.display()),
            format!("[ZoneTransfer]\r\nZoneId=3\r\nHostUrl={}\r\n", asset.url),
        );
    }
    let new = target.display().to_string();
    let installed = edit(|plugins| {
        let Some(plugin) = plugins.iter_mut().find(|p| p.id == id) else {
            return Err("not_found".to_string());
        };
        // A release that renamed its program leaves the old one behind.
        if plugin.path != new && Path::new(&plugin.path).parent() == Some(home.as_path()) {
            let _ = fs::remove_file(&plugin.path);
        }
        plugin.path = new;
        plugin.version.clone_from(&tag);
        plugin.latest = tag;
        Ok(plugin.clone())
    })??;
    if was_open {
        let _ = open(id);
    }
    Ok(installed)
}

/// Looks for newer releases of every repository and returns the list.
///
/// # Errors
/// Why the list could not be saved; a repository that does not answer keeps
/// what was known.
pub fn refresh() -> Result<Vec<Plugin>, String> {
    let seen: Vec<(String, String)> = list()
        .into_iter()
        .filter(|p| p.github)
        .filter_map(|p| {
            let (tag, _) = latest(&Source::parse(&p.id)?).ok()?;
            Some((p.id, tag))
        })
        .collect();
    edit(|plugins| {
        for (id, tag) in seen {
            if let Some(plugin) = plugins.iter_mut().find(|p| p.id == id) {
                plugin.latest = tag;
            }
        }
        plugins.clone()
    })
}

/// Takes a plugin off the list, with the program Norbanner downloaded. One
/// that was already on the computer stays where it is.
///
/// # Errors
/// `in_use` while it is open, or why the list could not be saved.
pub fn remove(id: &str) -> Result<(), String> {
    let plugin = find(id)?;
    if plugin.github
        && let Some(source) = Source::parse(&plugin.id)
    {
        if !running::of(&plugin.path).is_empty() && !running::close(&plugin.path) {
            return Err("in_use".into());
        }
        let home = home(&source);
        if home.exists() && fs::remove_dir_all(&home).is_err() {
            return Err("in_use".into());
        }
    }
    edit(|plugins| plugins.retain(|p| p.id != id))
}

/// Opens an installed plugin.
///
/// # Errors
/// `not_installed`, or what Windows said.
pub fn open(id: &str) -> Result<(), String> {
    let plugin = find(id)?;
    let program = program_of(&plugin);
    if program.is_empty() || !Path::new(&program).is_file() {
        return Err("not_installed".into());
    }
    if plugin.id.eq_ignore_ascii_case(GLAZEWM) {
        if program != plugin.path {
            crate::glazewm::tidy();
        }
        crate::glazewm::tidy_when_written();
    }
    crate::launcher::open(&program).map_err(|e| e.to_string())
}

const GLAZEWM: &str = "glzr-io/glazewm";

/// Where the installer of a known repository puts its program, under Program
/// Files.
fn installed_program(id: &str, program_files: Option<std::ffi::OsString>) -> Option<PathBuf> {
    let relative = if id.eq_ignore_ascii_case(GLAZEWM) {
        r"glzr.io\GlazeWM\glazewm.exe"
    } else {
        return None;
    };
    Some(PathBuf::from(program_files?).join(relative))
}

/// What a plugin runs: once an installer has run, what it installed, not the
/// installer again.
fn program_of(plugin: &Plugin) -> String {
    installed_program(&plugin.id, std::env::var_os("ProgramFiles"))
        .filter(|program| program.is_file())
        .map_or_else(
            || plugin.path.clone(),
            |program| program.display().to_string(),
        )
}

/// Whether an installed plugin is open now.
#[must_use]
pub fn is_open(plugin: &Plugin) -> bool {
    !running::of(&program_of(plugin)).is_empty()
}

/// The plugins with whether each is open.
#[must_use]
pub fn list_open() -> Vec<(Plugin, bool)> {
    let programs = running::all();
    list()
        .into_iter()
        .map(|plugin| {
            let program = program_of(&plugin);
            let open = !program.is_empty()
                && (programs.iter()).any(|(_, path)| path.eq_ignore_ascii_case(&program));
            (plugin, open)
        })
        .collect()
}

/// Asks an open plugin to close.
///
/// # Errors
/// `in_use` when it stays open: it may be asking something.
pub fn close(id: &str) -> Result<(), String> {
    let plugin = find(id)?;
    if running::close(&program_of(&plugin)) {
        Ok(())
    } else {
        Err("in_use".into())
    }
}

/// Whether a plugin opens with Norbanner from now on.
///
/// # Errors
/// `not_found`, or why the list could not be saved.
pub fn set_autostart(id: &str, on: bool) -> Result<(), String> {
    edit(|plugins| {
        let plugin = plugins.iter_mut().find(|p| p.id == id);
        plugin.map(|p| p.autostart = on).ok_or("not_found".into())
    })?
}

/// Opens those that open with Norbanner and are not open yet.
pub fn start() {
    for (plugin, open_now) in list_open() {
        if plugin.autostart
            && !open_now
            && !plugin.path.is_empty()
            && let Err(error) = open(&plugin.id)
        {
            crate::log::line(&format!("the plugin {} did not open: {error}", plugin.id));
        }
    }
}

fn find(id: &str) -> Result<Plugin, String> {
    list()
        .into_iter()
        .find(|p| p.id == id)
        .ok_or_else(|| "not_found".into())
}

/// Lowercase hexadecimal SHA-256 of `bytes`.
fn sha256(bytes: &[u8]) -> Option<String> {
    use windows::Win32::Security::Cryptography::{BCRYPT_SHA256_ALG_HANDLE, BCryptHash};
    let mut digest = [0u8; 32];
    // SAFETY: Windows' own provider handle; the output holds a SHA-256.
    unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, bytes, &mut digest) }
        .ok()
        .ok()?;
    Some(digest.iter().map(|b| format!("{b:02x}")).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glazewm_opens_from_program_files_once_installed() {
        let files = || Some(r"C:\Program Files".into());
        assert_eq!(
            installed_program("glzr-io/glazewm", files()),
            Some(PathBuf::from(
                r"C:\Program Files\glzr.io\GlazeWM\glazewm.exe"
            ))
        );
        assert_eq!(installed_program("owner/repo", files()), None);
        assert_eq!(installed_program("glzr-io/glazewm", None), None);
    }

    #[test]
    fn a_release_is_read_from_its_pages() {
        let shown =
            r#"<include-fragment src="https://github.com/o/r/releases/expanded_assets/v1.2">"#;
        assert_eq!(page_tag("o/r", shown).as_deref(), Some("v1.2"));
        assert_eq!(
            page_tag("o/r", "<p>There aren't any releases here</p>"),
            None
        );
        let digest = "a".repeat(64);
        let files = format!(
            r#"<a href="/o/r/releases/download/v1.2/app.dmg">x</a> sha256:{}
               <a href="/o/r/releases/download/v1.2/app.exe">x</a> sha256:{digest}<"#,
            "b".repeat(64)
        );
        let Some(chosen) = choose("o/r", &page_release("o/r", "v1.2", &files)) else {
            panic!("no program chosen");
        };
        assert_eq!(chosen.name, "app.exe");
        assert_eq!(chosen.size, 0);
        assert_eq!(chosen.sha256, Some(digest));
    }

    #[test]
    fn glazewm_comes_without_zebar() {
        let release = |names: &[&str]| {
            let assets: Vec<serde_json::Value> = names
                .iter()
                .map(|name| {
                    serde_json::json!({
                        "name": name,
                        "browser_download_url": format!(
                            "https://github.com/glzr-io/glazewm/releases/download/v1/{name}"
                        ),
                        "size": 1,
                    })
                })
                .collect();
            serde_json::json!({ "assets": assets })
        };
        let files = [
            "glazewm-v1.exe",
            "standalone-glazewm-v1-arm64.msi",
            "standalone-glazewm-v1-x64.msi",
        ];
        let chosen = choose("glzr-io/glazewm", &release(&files));
        assert_eq!(
            chosen.map(|a| a.name).as_deref(),
            Some("standalone-glazewm-v1-x64.msi")
        );
    }

    #[test]
    fn repositories_are_read_from_links_and_names() {
        for typed in [
            "owner/repo",
            " https://github.com/owner/repo ",
            "http://www.github.com/owner/repo.git",
            "github.com/owner/repo/releases/latest",
            "https://github.com/owner/repo?tab=readme",
        ] {
            assert_eq!(parse_repository(typed).as_deref(), Some("owner/repo"));
        }
        for typed in [
            "",
            "owner",
            "https://example.com/owner/repo",
            "owner/..",
            "../repo",
            "owner/re po",
            "a/b/c",
        ] {
            assert_eq!(parse_repository(typed), None, "{typed}");
        }
    }

    #[test]
    fn a_folder_of_a_repository_is_a_plugin_too() -> Result<(), String> {
        for typed in [
            "o/r/plugins/pet",
            "https://github.com/o/r/tree/main/plugins/pet",
            "github.com/o/r/tree/main/plugins/pet/",
            "https://github.com/o/r/blob/main/plugins/pet/README.md",
            "https://github.com/o/r/plugins/pet?x=1",
        ] {
            let source = Source::parse(typed).ok_or(typed)?;
            assert_eq!(source.id(), "o/r/plugins/pet", "{typed}");
            assert_eq!(Source::parse(&source.id()), Some(source));
        }
        let whole = Source::parse("https://github.com/o/r/tree/main/src").ok_or("no source")?;
        assert_eq!((whole.id().as_str(), whole.folder), ("o/r", None));
        for typed in [
            "https://example.com/o/r/plugins/pet",
            "https://example.com/github.com/o/r/plugins/pet",
            "o/r/plugins/..",
            "o/r/other/pet",
        ] {
            assert_eq!(Source::parse(typed), None, "{typed}");
        }
        Ok(())
    }

    #[test]
    fn a_folder_has_its_own_releases() {
        let all = serde_json::json!([
            { "tag_name": "v0.2.43" },
            { "tag_name": "pet-v0.3.0", "draft": true },
            { "tag_name": "pet-v0.2.1", "prerelease": true },
            { "tag_name": "petal-v9.0.0" },
            { "tag_name": "pet-v0.2.0" },
            { "tag_name": "pet-v0.1.0" },
        ]);
        let tag = |name| newest_of(name, &all).map(|r| text(r, "tag_name"));
        assert_eq!(tag("pet").as_deref(), Some("pet-v0.2.0"));
        assert_eq!(tag("other"), None);
    }

    fn release(names: &[&str]) -> serde_json::Value {
        let assets: Vec<_> = names
            .iter()
            .map(|name| {
                serde_json::json!({
                    "name": name,
                    "size": 3,
                    "browser_download_url":
                        format!("https://github.com/o/r/releases/download/v1/{name}"),
                })
            })
            .collect();
        serde_json::json!({ "assets": assets })
    }

    #[test]
    fn a_program_for_this_computer_is_chosen() {
        let pick = |names: &[&str]| choose("o/r", &release(names)).map(|a| a.name);
        assert_eq!(
            pick(&["App-arm64.exe", "App-setup.exe", "App.msi", "App.exe"]),
            Some("App.exe".into())
        );
        assert_eq!(
            pick(&["App.msi", "App-setup.exe"]),
            Some("App-setup.exe".into())
        );
        assert_eq!(pick(&["app-linux.tar.gz", "source.zip"]), None);
    }

    #[test]
    fn a_file_from_elsewhere_is_refused() {
        let mut value = release(&["App.exe"]);
        value["assets"][0]["browser_download_url"] = "https://example.com/App.exe".into();
        assert_eq!(choose("o/r", &value), None);
    }

    /// Downloads a real release (point `LOCALAPPDATA` at an empty folder).
    #[test]
    #[ignore = "needs the network; writes to LOCALAPPDATA"]
    fn installs_a_release_online() -> Result<(), String> {
        let added = add_repository("https://github.com/NobodyNot543/WinRaptor")?;
        assert!(added.path.is_empty());
        let installed = install(&added.id, &mut |_, _| {})?;
        println!("{installed:?}");
        assert!(Path::new(&installed.path).is_file());
        assert_eq!(list().len(), 1);
        remove(&added.id)?;
        assert!(!Path::new(&installed.path).exists() && list().is_empty());
        assert_eq!(
            add_repository("NobodyNot543/Nobody-Templates-Emails"),
            Err("no_release".into())
        );
        Ok(())
    }

    #[test]
    fn windows_asks_about_every_program_but_ours() -> Result<(), String> {
        let asset = |sha256: Option<&str>| Asset {
            name: "a.exe".into(),
            url: String::new(),
            size: 1,
            sha256: sha256.map(str::to_owned),
        };
        let ours = |id: &str, sha256| -> Result<bool, String> {
            Ok(is_ours(&Source::parse(id).ok_or("id")?, &asset(sha256)))
        };
        assert!(ours("NobodyNot543/Norbanner/plugins/mascot", Some("00"))?);
        assert!(!ours("NobodyNot543/Norbanner/plugins/mascot", None)?);
        assert!(!ours("Someone/Norbanner/plugins/mascot", Some("00"))?);
        assert!(!ours("NobodyNot543/Norbanner-more/plugins/a", Some("00"))?);
        Ok(())
    }

    /// Installs the real mascot (point `LOCALAPPDATA` at an empty folder).
    #[test]
    #[ignore = "needs the network; writes to LOCALAPPDATA"]
    fn installs_the_mascot_without_the_mark() -> Result<(), String> {
        let added = add_repository("NobodyNot543/Norbanner/plugins/mascot")?;
        let installed = install(&added.id, &mut |_, _| {})?;
        assert!(Path::new(&installed.path).is_file());
        assert!(fs::read(format!("{}:Zone.Identifier", installed.path)).is_err());
        let other = install(
            &add_repository("NobodyNot543/WinRaptor")?.id,
            &mut |_, _| {},
        )?;
        assert!(fs::read(format!("{}:Zone.Identifier", other.path)).is_ok());
        Ok(())
    }

    #[test]
    fn digests_are_sha256() {
        assert_eq!(
            sha256(b"abc").as_deref(),
            Some("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad")
        );
    }
}
