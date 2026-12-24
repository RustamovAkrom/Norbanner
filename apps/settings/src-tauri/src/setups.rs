//! A whole setup in one file: the configuration, the wallpaper, the logo,
//! the fonts and what was chosen as each picture's front, to keep it or to
//! take it to another computer.
//!
//! A `.norbanner` file is a zip: `norbanner.json` says what is in it. The
//! user's folders are written as names (`<nb:desktop>`), so that a path means
//! the same on another computer. A file may come from anyone: nothing in it
//! is ever run, and only pictures, videos and fonts are taken out of it.

use std::{
    collections::{BTreeMap, BTreeSet},
    env, fs,
    fs::File,
    io::{self, Read, Write},
    path::{Path, PathBuf},
};

use norbanner_config::{Config, Widget};
use norbanner_shell::{
    desktop_items, google_fonts, pins, shell_link, user_fonts,
    wallpaper::{self, Media},
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use zip::{CompressionMethod, ZipArchive, ZipWriter, write::SimpleFileOptions};

use crate::wallpapers::{self, Shown};

const FORMAT: u32 = 1;
const MANIFEST: &str = "norbanner.json";
/// What the window shows as "made with a newer version".
const NEWER: &str = "newer";
/// The most each kind of file may take.
const MAX_TEXT: u64 = 32 * 1024 * 1024;
const MAX_FONT: u64 = 64 * 1024 * 1024;
const MAX_MEDIA: u64 = 8 * 1024 * 1024 * 1024;

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Manifest {
    format: u32,
    /// The version of Norbanner that wrote it.
    app: String,
    config: Value,
    /// Windows' wallpaper, a file here; none for a plain colour.
    #[serde(default)]
    wallpaper: Option<String>,
    /// How Windows fits it to the screen (`DESKTOP_WALLPAPER_POSITION`).
    #[serde(default)]
    fit: Option<i32>,
    /// The video or GIF the shell plays.
    #[serde(default)]
    live: Option<String>,
    #[serde(default)]
    logo: Option<String>,
    #[serde(default)]
    fonts: Vec<Font>,
    /// What the user chose as the front of each picture, by its key.
    #[serde(default)]
    depth: BTreeMap<String, Value>,
}

#[derive(Serialize, Deserialize)]
struct Font {
    /// Its name in Windows' list: `Rubik Bold (TrueType)`.
    name: String,
    file: String,
}

/// How things were before a setup was loaded, to go back to it.
#[derive(Serialize, Deserialize)]
struct Before {
    config: Config,
    shown: Shown,
    /// The choices the setup replaced; `None` where there was none.
    depth: BTreeMap<String, Option<Value>>,
}

/// What a file has, for the user to decide.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SetupInfo {
    path: String,
    wallpaper: bool,
    moves: bool,
    widgets: usize,
    /// The arrangements of screens it was used on (`1920x1080+1280x720`).
    screens: Vec<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Saved {
    path: String,
    /// Wallpaper Engine draws the wallpaper: that one is not in the file.
    engine: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Loaded {
    config: Config,
    /// Fonts it uses that neither it nor this computer has.
    missing_fonts: Vec<String>,
    /// Apps of the bar that are not on this computer.
    left_out: usize,
}

fn text(error: impl std::fmt::Display) -> String {
    error.to_string()
}

// Folders ------------------------------------------------------------------

/// This computer's folders, by the name they have in a file. The first that
/// matches is used, so the ones inside another go before it.
fn places() -> Vec<(&'static str, String)> {
    let mut desktops = desktop_items::folders().into_iter();
    let var = |name: &str| env::var_os(name).map(PathBuf::from);
    [
        ("<nb:desktop>", desktops.next()),
        ("<nb:public-desktop>", desktops.next()),
        ("<nb:roaming>", var("APPDATA")),
        ("<nb:local>", var("LOCALAPPDATA")),
        ("<nb:user>", var("USERPROFILE")),
    ]
    .into_iter()
    .filter_map(|(name, path)| Some((name, path?.to_str()?.trim_end_matches('\\').to_string())))
    .filter(|(_, path)| path.len() > 3)
    .collect()
}

/// `text` with each `from` that is a whole folder (whatever its case)
/// turned into its `to`.
fn swap(text: &str, from: &str, to: &str) -> String {
    let (lower, wanted) = (text.to_lowercase(), from.to_lowercase());
    // The places found must be the same in both.
    if lower.len() != text.len() {
        return text.into();
    }
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    while let Some(found) = lower[at..].find(&wanted) {
        let (start, end) = (at + found, at + found + wanted.len());
        let whole = lower[end..].chars().next().is_none_or(|c| c == '\\');
        out.push_str(&text[at..start]);
        out.push_str(if whole { to } else { &text[start..end] });
        at = end;
    }
    out.push_str(&text[at..]);
    out
}

/// Every string of `value`, the keys included, through `change`.
fn each_text(value: Value, change: &impl Fn(&str) -> String) -> Value {
    match value {
        Value::String(text) => Value::String(change(&text)),
        Value::Array(list) => list.into_iter().map(|v| each_text(v, change)).collect(),
        Value::Object(map) => map
            .into_iter()
            .map(|(key, v)| (change(&key), each_text(v, change)))
            .collect::<serde_json::Map<_, _>>()
            .into(),
        other => other,
    }
}

fn portable(config: &Config, places: &[(&str, String)]) -> Result<Value, String> {
    Ok(each_text(
        serde_json::to_value(config).map_err(text)?,
        &|t| {
            places
                .iter()
                .fold(t.to_string(), |t, (name, path)| swap(&t, path, name))
        },
    ))
}

fn local(config: Value, places: &[(&str, String)]) -> Result<Config, String> {
    let config = each_text(config, &|t| {
        places
            .iter()
            .fold(t.to_string(), |t, (name, path)| t.replace(name, path))
    });
    let mut config: Config = serde_json::from_value(config).map_err(text)?;
    // The desktop knows its items in lowercase.
    let desktop = &mut config.desktop;
    desktop.icon_cells = std::mem::take(&mut desktop.icon_cells)
        .into_iter()
        .map(|(id, cell)| (id.to_lowercase(), cell))
        .collect();
    desktop.icon_categories = std::mem::take(&mut desktop.icon_categories)
        .into_iter()
        .map(|(id, category)| (id.to_lowercase(), category))
        .collect();
    Ok(config.sanitized())
}

/// A path on one of this computer's drives. One on the network is not even
/// looked at: asking for it would tell its owner who the user is.
fn on_a_drive(path: &str) -> bool {
    let bytes = path.as_bytes();
    bytes.len() > 3 && bytes[0].is_ascii_alphabetic() && &bytes[1..3] == b":\\"
}

fn is_here(path: &str) -> bool {
    on_a_drive(path) && Path::new(path).exists()
}

// The configuration on this computer ----------------------------------------

fn every_widget(config: &mut Config) -> impl Iterator<Item = &mut Widget> {
    let desktop = &mut config.desktop;
    desktop
        .widgets
        .iter_mut()
        .chain(desktop.layouts.values_mut().flatten())
        .chain(desktop.themes.iter_mut().flat_map(|t| &mut t.widgets))
}

/// Makes `config`, brought from a file, right for this computer, whose own
/// is `current`. Returns how many apps of the bar are not here.
fn settle(
    config: &mut Config,
    current: &Config,
    notes: &BTreeMap<u64, String>,
    app: &dyn Fn(&str) -> Option<String>,
) -> usize {
    // How this computer updates is not part of how it looks.
    config.general.check_updates = current.general.check_updates;
    config.general.auto_update = current.general.auto_update;
    config.launcher.settings_seen |= current.launcher.settings_seen;
    let folder = &mut config.paths.wallpaper_dir;
    if !is_here(folder) {
        folder.clone_from(&current.paths.wallpaper_dir);
    }
    let mut left_out = 0;
    let lists = config
        .bar
        .pins
        .iter_mut()
        .chain(config.bar.folders.iter_mut().map(|folder| &mut folder.apps));
    for list in lists {
        let before = list.len();
        *list = list.iter().filter_map(|id| app(id)).collect();
        left_out += before - list.len();
    }
    // The items this desktop has: those of the file first, then its own
    // where they do not fall on them.
    let desktop = &mut config.desktop;
    let known = |id: &String| id.starts_with("::") || is_here(id);
    desktop.icon_cells.retain(|id, _| known(id));
    desktop.icon_categories.retain(|id, _| known(id));
    let taken: BTreeSet<_> = desktop.icon_cells.values().copied().collect();
    for (id, cell) in &current.desktop.icon_cells {
        if !taken.contains(cell) {
            desktop.icon_cells.entry(id.clone()).or_insert(*cell);
        }
    }
    for (id, category) in &current.desktop.icon_categories {
        let own = desktop.icon_categories.entry(id.clone());
        own.or_insert_with(|| category.clone());
    }
    for theme in &current.desktop.themes {
        if !desktop.themes.iter().any(|t| t.name == theme.name) {
            desktop.themes.push(theme.clone());
        }
    }
    keep_notes(config, notes);
    left_out
}

/// A note that says something else here now becomes a new one: the shell
/// would write the old text over it.
fn keep_notes(config: &mut Config, notes: &BTreeMap<u64, String>) {
    for widget in every_widget(config) {
        if notes.get(&widget.note).is_some_and(|t| *t != widget.text) {
            widget.note = 0;
        }
    }
}

/// This computer's notes, by their number.
fn notes() -> BTreeMap<u64, String> {
    #[derive(Deserialize)]
    struct Note {
        id: u64,
        text: String,
    }
    fs::read_to_string(norbanner_config::data_dir().join("notes/notes.json"))
        .ok()
        .and_then(|t| serde_json::from_str::<Vec<Note>>(t.trim_start_matches('\u{feff}')).ok())
        .unwrap_or_default()
        .into_iter()
        .map(|note| (note.id, note.text))
        .collect()
}

/// What opens the app `id` here, if it is on this computer. Requires COM.
fn app_here(id: &str, apps: &[norbanner_shell::apps::App]) -> Option<String> {
    const APPS: &str = "shell:AppsFolder\\";
    let path = id
        .get(..APPS.len())
        .filter(|start| start.eq_ignore_ascii_case(APPS))
        .map_or(id, |_| &id[APPS.len()..]);
    if path.starts_with("\\\\") || path.starts_with("//") {
        return None;
    }
    if !on_a_drive(path) {
        // An app's own name: the shell opens it, or finds nothing to open.
        return (path.len() < id.len()).then(|| id.to_string());
    }
    if is_here(path) {
        return Some(id.to_string());
    }
    // A shortcut that did not come along: the same one on this desktop, or
    // the app of that name.
    pins::keep(path, apps)
}

/// The font families a configuration uses.
fn families(config: &Config) -> BTreeSet<String> {
    let mut config = config.clone();
    let family = &config.appearance.font.family;
    let mut names: BTreeSet<_> = [&family.sans, &family.mono, &family.material]
        .into_iter()
        .cloned()
        .collect();
    names.extend(every_widget(&mut config).map(|w| w.font.clone()));
    names.retain(|name| !name.is_empty());
    names
}

// The chosen fronts --------------------------------------------------------

fn depth_folder() -> PathBuf {
    norbanner_config::data_dir().join("depth")
}

fn is_key(name: &str) -> bool {
    name.len() == 64 && name.bytes().all(|b| b.is_ascii_hexdigit())
}

fn read_depth(folder: &Path) -> BTreeMap<String, Value> {
    let Ok(entries) = fs::read_dir(folder) else {
        return BTreeMap::new();
    };
    entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|x| x == "json"))
        .filter_map(|path| {
            let key = path.file_stem()?.to_str()?.to_string();
            let choice = serde_json::from_slice(&fs::read(&path).ok()?).ok()?;
            is_key(&key).then_some((key, choice))
        })
        .collect()
}

fn write_depth(folder: &Path, depth: &BTreeMap<String, Option<Value>>) -> Result<(), String> {
    fs::create_dir_all(folder).map_err(text)?;
    for (key, choice) in depth.iter().filter(|(key, _)| is_key(key)) {
        let path = folder.join(format!("{key}.json"));
        match choice {
            Some(choice) => fs::write(path, choice.to_string()).map_err(text)?,
            None => {
                let _ = fs::remove_file(path);
            }
        }
    }
    Ok(())
}

// The file -----------------------------------------------------------------

/// The extension that says what a picture is: Windows' own copy of the
/// wallpaper has none.
fn extension(path: &Path) -> String {
    if let Some(extension) = path.extension() {
        return extension.to_string_lossy().to_ascii_lowercase();
    }
    let mut head = [0; 4];
    let _ = File::open(path).and_then(|mut file| file.read_exact(&mut head));
    match head {
        [0x89, b'P', b'N', b'G'] => "png",
        [b'B', b'M', ..] => "bmp",
        [b'R', b'I', b'F', b'F'] => "webp",
        _ => "jpg",
    }
    .into()
}

struct Writer(ZipWriter<File>);

impl Writer {
    fn start(&mut self, name: &str) -> Result<(), String> {
        // Pictures, videos and fonts are packed already.
        let options = SimpleFileOptions::default()
            .compression_method(CompressionMethod::Stored)
            .large_file(true);
        self.0.start_file(name, options).map_err(text)
    }

    /// Puts the file at `path` in as `name`, and gives back its name there.
    fn add(&mut self, path: &Path, name: &str) -> Result<String, String> {
        let failed = |error: io::Error| format!("{}: {error}", path.display());
        let mut file = File::open(path).map_err(failed)?;
        self.start(name)?;
        io::copy(&mut file, &mut self.0).map_err(failed)?;
        Ok(name.into())
    }
}

/// Writes `config` and everything it needs to `path`.
fn write(
    path: &Path,
    mut config: Config,
    picture: Option<&Path>,
    fit: Option<i32>,
    fonts: &[(String, PathBuf)],
    depth: BTreeMap<String, Value>,
    places: &[(&str, String)],
) -> Result<(), String> {
    let mut out = Writer(ZipWriter::new(File::create(path).map_err(text)?));
    let mut media = |path: &Path, name: &str| {
        path.is_file()
            .then(|| out.add(path, &format!("files/{name}.{}", extension(path))))
            .transpose()
    };
    let wallpaper = picture
        .map(|p| media(p, "wallpaper"))
        .transpose()?
        .flatten();
    let live = media(
        Path::new(&std::mem::take(&mut config.desktop.live_wallpaper)),
        "animated",
    )?;
    let logo = media(Path::new(&std::mem::take(&mut config.bar.logo)), "logo")?;
    let mut packed = Vec::new();
    for (n, (name, path)) in fonts.iter().enumerate() {
        let file = path.file_name().unwrap_or_default().to_string_lossy();
        packed.push(Font {
            name: name.clone(),
            file: out.add(path, &format!("fonts/{n}/{file}"))?,
        });
    }
    let manifest = Manifest {
        format: FORMAT,
        app: env!("CARGO_PKG_VERSION").into(),
        config: portable(&config, places)?,
        wallpaper,
        fit,
        live,
        logo,
        fonts: packed,
        depth,
    };
    out.start(MANIFEST)?;
    out.0
        .write_all(&serde_json::to_vec_pretty(&manifest).map_err(text)?)
        .map_err(text)?;
    out.0.finish().map_err(text)?.sync_all().map_err(text)
}

struct Reader(ZipArchive<File>);

impl Reader {
    fn open(path: &Path) -> Result<(Self, Manifest), String> {
        let mut archive = ZipArchive::new(File::open(path).map_err(text)?).map_err(text)?;
        let mut json = Vec::new();
        archive
            .by_name(MANIFEST)
            .map_err(text)?
            .take(MAX_TEXT)
            .read_to_end(&mut json)
            .map_err(text)?;
        let json: Value = serde_json::from_slice(&json).map_err(text)?;
        // Before anything else: a newer one may be laid out otherwise.
        if json.get("format").and_then(Value::as_u64) > Some(u64::from(FORMAT)) {
            return Err(NEWER.into());
        }
        Ok((Self(archive), serde_json::from_value(json).map_err(text)?))
    }

    /// Takes `name` out into `folder`, called `start` and after its content,
    /// so that loading it again does not make another.
    fn take(&mut self, name: &str, folder: &Path, start: &str) -> Result<PathBuf, String> {
        let mut file = self.0.by_name(name).map_err(text)?;
        let size = file.size();
        if size > MAX_MEDIA {
            return Err(format!("{name}: too large"));
        }
        let extension = extension(Path::new(name));
        let path = folder.join(format!("{start}-{:08x}-{size}.{extension}", file.crc32()));
        if fs::metadata(&path).is_ok_and(|m| m.len() == size) {
            return Ok(path);
        }
        fs::create_dir_all(folder).map_err(text)?;
        let part = path.with_extension("part");
        let copied = File::create(&part)
            .and_then(|mut out| io::copy(&mut (&mut file).take(size), &mut out))
            .and_then(|_| fs::rename(&part, &path));
        if let Err(error) = copied {
            let _ = fs::remove_file(&part);
            return Err(format!("{name}: {error}"));
        }
        Ok(path)
    }

    fn font(&mut self, name: &str) -> Result<Vec<u8>, String> {
        let mut bytes = Vec::new();
        self.0
            .by_name(name)
            .map_err(text)?
            .take(MAX_FONT)
            .read_to_end(&mut bytes)
            .map_err(text)?;
        Ok(bytes)
    }
}

/// Whether `name` is a file of the kind it is used as.
fn is_kind(name: &str, fits: impl Fn(Media) -> bool) -> bool {
    wallpaper::media(Path::new(name)).is_some_and(fits)
}

// What the window asks for --------------------------------------------------

/// Where the pictures of loaded setups live: they are in use from there.
fn loaded_folder() -> PathBuf {
    norbanner_config::data_dir().join("setups")
}

fn before_file() -> PathBuf {
    loaded_folder().join("before.json")
}

fn save_to(path: &Path) -> Result<Saved, String> {
    let config = crate::get_config()?;
    let wanted = families(&config);
    let fonts: Vec<_> = user_fonts::files()
        .into_iter()
        .filter(|font| wanted.iter().any(|w| w.eq_ignore_ascii_case(&font.family)))
        .filter(|font| font.path.is_file())
        .map(|font| (font.name, font.path))
        .collect();
    let part = path.with_extension("norbanner-part");
    let written = write(
        &part,
        config,
        wallpaper::current().as_deref(),
        wallpapers::fit(),
        &fonts,
        read_depth(&depth_folder()),
        &places(),
    )
    .and_then(|()| fs::rename(&part, path).map_err(text));
    if written.is_err() {
        let _ = fs::remove_file(&part);
    }
    written?;
    Ok(Saved {
        path: path.to_string_lossy().into_owned(),
        engine: wallpaper::engine_showing().is_some(),
    })
}

fn look_at(path: &str) -> Result<SetupInfo, String> {
    let (_, manifest) = Reader::open(Path::new(path))?;
    let config = local(manifest.config, &[])?;
    let mut screens: BTreeSet<_> = config.desktop.layouts.into_keys().collect();
    screens.insert(config.desktop.layout_key);
    screens.remove("");
    Ok(SetupInfo {
        path: path.into(),
        wallpaper: manifest.wallpaper.is_some() || manifest.live.is_some(),
        moves: manifest.live.is_some(),
        widgets: config.desktop.widgets.len(),
        screens: screens.into_iter().collect(),
    })
}

/// Installs the fonts of the file that this computer does not have.
fn install_fonts(reader: &mut Reader, fonts: &[Font]) {
    let here = user_fonts::all_installed();
    for font in fonts {
        let family = user_fonts::family(&font.name);
        if family.is_empty() || here.iter().any(|h| h.eq_ignore_ascii_case(&family)) {
            continue;
        }
        let file = Path::new(&font.file).file_name().unwrap_or_default();
        let installed = reader
            .font(&font.file)
            .and_then(|bytes| google_fonts::install_file(&font.name, file, &bytes));
        if let Err(error) = installed {
            norbanner_shell::log::line(&format!("setup: {}: {error}", font.name));
        }
    }
    google_fonts::tell_fonts_changed();
}

/// Puts the setup at `path` in place; `show` sets the wallpaper.
fn load_from(path: &str, show: impl Fn(&Shown) -> Result<(), String>) -> Result<Loaded, String> {
    let (mut reader, manifest) = Reader::open(Path::new(path))?;
    let current = crate::get_config()?;
    let folder = loaded_folder();
    // First everything that can go wrong, with nothing changed yet.
    let mut config = local(manifest.config, &places())?;
    let mut take = |name: &Option<String>, start: &str, fits: fn(Media) -> bool| {
        name.as_ref()
            .filter(|name| is_kind(name, fits))
            .map(|name| reader.take(name, &folder, start))
            .transpose()
    };
    let picture = take(&manifest.wallpaper, "wallpaper", |m| m == Media::Image)?;
    let live = take(&manifest.live, "animated", Media::moves)?;
    let logo = take(&manifest.logo, "logo", |m| m != Media::Video)?;
    let as_text = |path: Option<PathBuf>| {
        path.map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default()
    };
    config.desktop.live_wallpaper = as_text(live);
    config.bar.logo = as_text(logo);
    let apps = norbanner_shell::apps::list();
    let left_out = settle(&mut config, &current, &notes(), &|id| app_here(id, &apps));

    let here = read_depth(&depth_folder());
    let before = Before {
        config: current,
        shown: wallpapers::shown(&folder)?,
        depth: manifest
            .depth
            .keys()
            .map(|key| (key.clone(), here.get(key).cloned()))
            .collect(),
    };
    fs::create_dir_all(&folder).map_err(text)?;
    fs::write(before_file(), serde_json::to_vec(&before).map_err(text)?).map_err(text)?;

    install_fonts(&mut reader, &manifest.fonts);
    let depth = manifest.depth.into_iter().map(|(k, v)| (k, Some(v)));
    write_depth(&depth_folder(), &depth.collect())?;
    let shown = Shown {
        all: as_text(picture.clone()),
        screens: Vec::new(),
        fit: manifest.fit,
    };
    show(&shown)?;
    norbanner_config::save(&norbanner_config::default_path(), &config).map_err(text)?;
    shell_link::notify_config_changed();
    forget_unused(&folder, &config, &shown, &before);

    let fonts = user_fonts::all_installed();
    let missing_fonts = families(&config)
        .into_iter()
        // The shell brings its own icons.
        .filter(|name| *name != config.appearance.font.family.material)
        .filter(|name| !fonts.iter().any(|f| f.eq_ignore_ascii_case(name)))
        .filter(|name| !norbanner_config::WIDGET_FONTS.contains(&name.as_str()))
        .collect();
    Ok(Loaded {
        config,
        missing_fonts,
        left_out,
    })
}

/// Deletes the pictures of setups loaded before that nothing shows now.
fn forget_unused(folder: &Path, config: &Config, shown: &Shown, before: &Before) {
    let used: BTreeSet<_> = [config, &before.config]
        .into_iter()
        .flat_map(|c| [&c.desktop.live_wallpaper, &c.bar.logo])
        .chain([&shown.all, &before.shown.all])
        .chain(before.shown.screens.iter().map(|(_, path)| path))
        .map(|path| path.to_lowercase())
        .collect();
    let ours = ["wallpaper-", "animated-", "logo-", "before-"];
    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let path = entry.path().to_string_lossy().to_lowercase();
        if ours.iter().any(|start| name.starts_with(start)) && !used.contains(&path) {
            let _ = fs::remove_file(entry.path());
        }
    }
}

fn go_back(show: impl Fn(&Shown) -> Result<(), String>) -> Result<Config, String> {
    let file = before_file();
    let mut before: Before =
        serde_json::from_slice(&fs::read(&file).map_err(text)?).map_err(text)?;
    keep_notes(&mut before.config, &notes());
    write_depth(&depth_folder(), &before.depth)?;
    show(&before.shown)?;
    norbanner_config::save(&norbanner_config::default_path(), &before.config).map_err(text)?;
    shell_link::notify_config_changed();
    let _ = fs::remove_file(file);
    Ok(before.config)
}

/// Runs `work` off the window's thread, with COM and with no other change of
/// wallpaper at the same time.
async fn alone<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    let guard = wallpapers::ApplyGuard::acquire()?;
    tauri::async_runtime::spawn_blocking(move || {
        let _guard = guard;
        let _apartment = wallpapers::Apartment::new()?;
        work()
    })
    .await
    .map_err(text)?
}

/// Asks where, and saves everything there; `None` when cancelled.
#[tauri::command]
pub async fn save_setup(
    window: tauri::WebviewWindow,
    filter: String,
    name: String,
) -> Result<Option<Saved>, String> {
    match crate::pick_new(window, filter, "norbanner", name).await {
        Some(path) => alone(move || save_to(Path::new(&path))).await.map(Some),
        None => Ok(None),
    }
}

/// Asks for a file and says what is in it, changing nothing.
#[tauri::command]
pub async fn pick_setup(
    window: tauri::WebviewWindow,
    filter: String,
) -> Result<Option<SetupInfo>, String> {
    match crate::pick(window, Some((filter, "*.norbanner".into()))).await {
        Some(path) => alone(move || look_at(&path)).await.map(Some),
        None => Ok(None),
    }
}

#[tauri::command]
pub async fn load_setup(path: String) -> Result<Loaded, String> {
    alone(move || load_from(&path, wallpapers::show)).await
}

/// Whether there is something to go back to.
#[tauri::command]
pub fn can_undo_setup() -> bool {
    before_file().is_file()
}

#[tauri::command]
pub async fn undo_setup() -> Result<Config, String> {
    alone(|| go_back(wallpapers::show)).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use norbanner_config::{BarFolder, DesktopTheme};

    fn folder(name: &str) -> PathBuf {
        let folder = env::temp_dir().join(format!("norbanner-setup-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        let _ = fs::create_dir_all(&folder);
        folder
    }

    fn computer(user: &str) -> Vec<(&'static str, String)> {
        vec![
            (
                "<nb:desktop>",
                format!("C:\\Users\\{user}\\OneDrive\\Desktop"),
            ),
            ("<nb:user>", format!("C:\\Users\\{user}")),
        ]
    }

    #[test]
    fn the_users_folders_are_those_of_each_computer() -> Result<(), String> {
        let mut config = Config::default();
        config.paths.wallpaper_dir = "C:\\Users\\Ana\\Pictures".into();
        config.bar.pins = Some(vec![
            "shell:AppsFolder\\c:\\users\\ana\\App\\app.exe".into(),
            "C:\\Users\\Anabel\\app.exe".into(),
        ]);
        let icon = "c:\\users\\ana\\onedrive\\desktop\\game.url";
        config.desktop.icon_cells.insert(icon.into(), [2, 3]);
        let file = portable(&config, &computer("Ana"))?;
        assert!(!file.to_string().to_lowercase().contains("\\ana\\"));
        let there = local(file, &computer("Luis"))?;
        assert_eq!(there.paths.wallpaper_dir, "C:\\Users\\Luis\\Pictures");
        assert_eq!(
            there.bar.pins,
            Some(vec![
                "shell:AppsFolder\\C:\\Users\\Luis\\App\\app.exe".into(),
                // Someone else's folder, which only starts the same.
                "C:\\Users\\Anabel\\app.exe".into(),
            ])
        );
        let icon = "c:\\users\\luis\\onedrive\\desktop\\game.url";
        assert_eq!(there.desktop.icon_cells.get(icon), Some(&[2, 3]));
        Ok(())
    }

    #[test]
    fn a_setup_comes_out_of_its_file_as_it_went_in() -> Result<(), String> {
        let folder = folder("whole");
        let file = |name: &str, bytes: &[u8]| {
            let path = folder.join(name);
            fs::write(&path, bytes).map_err(text).map(|()| path)
        };
        // As Windows keeps it: with no extension.
        let picture = file("TranscodedWallpaper", b"\x89PNG picture")?;
        let video = file("loop.MP4", &[7; 5000])?;
        let font = file("Some Font.ttf", b"font")?;
        let mut config = Config::default();
        config.desktop.live_wallpaper = video.to_string_lossy().into_owned();
        config.bar.logo = folder.join("gone.png").to_string_lossy().into_owned();
        config.desktop.layout_key = "1920x1080".into();
        let widgets = config.desktop.widgets.clone();
        config.desktop.layouts.insert("1280x720".into(), widgets);
        let key = "ab".repeat(32);
        let depth = BTreeMap::from([(key.clone(), serde_json::json!({"custom": true}))]);
        let setup = folder.join("mine.norbanner");
        write(
            &setup,
            config.clone(),
            Some(&picture),
            Some(4),
            &[("Some Font Bold (TrueType)".into(), font)],
            depth.clone(),
            &computer("Ana"),
        )?;

        let info = look_at(&setup.to_string_lossy())?;
        assert!(info.wallpaper && info.moves);
        assert_eq!(info.screens, ["1280x720", "1920x1080"]);

        let (mut reader, manifest) = Reader::open(&setup)?;
        assert_eq!((manifest.fit, &manifest.depth), (Some(4), &depth));
        assert_eq!(manifest.wallpaper.as_deref(), Some("files/wallpaper.png"));
        assert_eq!(manifest.logo, None);
        assert_eq!(reader.font(&manifest.fonts[0].file)?, b"font");
        let out = folder.join("out");
        let live = manifest.live.unwrap_or_default();
        let taken = reader.take(&live, &out, "animated")?;
        assert_eq!(fs::read(&taken).map_err(text)?, [7; 5000]);
        assert_eq!(wallpaper::media(&taken), Some(Media::Video));
        // Again: the same file, not another.
        assert_eq!(reader.take(&live, &out, "animated")?, taken);
        assert_eq!(fs::read_dir(&out).map_err(text)?.count(), 1);
        let mut there = local(manifest.config, &computer("Luis"))?;
        assert_eq!(there.desktop.live_wallpaper, "");
        there.desktop.live_wallpaper = config.desktop.live_wallpaper.clone();
        there.bar.logo = config.bar.logo.clone();
        assert_eq!(there, config.sanitized());
        fs::remove_dir_all(folder).map_err(text)
    }

    #[test]
    fn other_files_are_refused() -> Result<(), String> {
        let folder = folder("refused");
        let path = folder.join("x.norbanner");
        fs::write(&path, "not a zip").map_err(text)?;
        assert!(Reader::open(&path).is_err());
        let mut out = Writer(ZipWriter::new(File::create(&path).map_err(text)?));
        out.start(MANIFEST)?;
        out.0.write_all(br#"{"format": 2}"#).map_err(text)?;
        out.0.finish().map_err(text)?;
        assert_eq!(Reader::open(&path).err().as_deref(), Some(NEWER));
        // A program is not a wallpaper, whatever it is said to be.
        assert!(!is_kind("files/wallpaper.exe", |_| true));
        assert!(!is_kind("files/loop.mp4", |m| m == Media::Image));
        assert!(!is_key("..\\..\\shell"));
        fs::remove_dir_all(folder).map_err(text)
    }

    #[test]
    fn a_setup_fits_the_computer_it_arrives_at() {
        let here = env::temp_dir().to_string_lossy().to_lowercase();
        let mut current = Config::default();
        current.general.auto_update = false;
        current.paths.wallpaper_dir = "D:\\Mine".into();
        let named = |name: &str| DesktopTheme {
            name: name.into(),
            ..DesktopTheme::default()
        };
        current.desktop.themes = vec![named("home")];
        let cells = &mut current.desktop.icon_cells;
        cells.insert("own".into(), [0, 1]);
        cells.insert("covered".into(), [0, 0]);

        let mut config = Config::default();
        config.general.auto_update = true;
        config.paths.wallpaper_dir = "\\\\elsewhere\\share".into();
        config.desktop.themes = vec![named("work")];
        config.bar.pins = Some(vec!["here".into(), "gone".into()]);
        config.bar.folders = vec![BarFolder {
            name: "Games".into(),
            apps: vec!["gone".into(), "here".into()],
        }];
        let cells = &mut config.desktop.icon_cells;
        cells.insert(here.clone(), [0, 0]);
        cells.insert("c:\\not\\here.lnk".into(), [5, 5]);
        config.desktop.widgets[0].note = 7;
        config.desktop.widgets[0].text = "old".into();
        config.desktop.widgets[1].note = 8;
        config.desktop.widgets[1].text = "same".into();

        let notes = BTreeMap::from([(7, "new".to_string()), (8, "same".to_string())]);
        let app = |id: &str| (id == "here").then(|| id.to_string());
        assert_eq!(settle(&mut config, &current, &notes, &app), 2);
        assert!(!config.general.auto_update);
        assert_eq!(config.paths.wallpaper_dir, "D:\\Mine");
        assert_eq!(config.bar.pins, Some(vec!["here".into()]));
        assert_eq!(config.bar.folders[0].apps, ["here"]);
        let names: Vec<_> = config.desktop.themes.iter().map(|t| &t.name).collect();
        assert_eq!(names, ["work", "home"]);
        assert_eq!(
            config.desktop.icon_cells,
            BTreeMap::from([(here, [0, 0]), ("own".into(), [0, 1])])
        );
        // What the note says now is not lost to what it said then.
        assert_eq!(config.desktop.widgets[0].note, 0);
        assert_eq!(config.desktop.widgets[1].note, 8);
    }

    #[test]
    fn apps_on_the_network_are_never_asked_for() {
        assert_eq!(app_here("\\\\evil\\share\\app.exe", &[]), None);
        assert_eq!(app_here("shell:AppsFolder\\\\\\evil\\a.exe", &[]), None);
        assert_eq!(app_here("cmd", &[]), None);
        let store = "shell:AppsFolder\\Some.App_123!App";
        assert_eq!(app_here(store, &[]).as_deref(), Some(store));
        assert!(!is_here("\\\\evil\\share"));
    }

    /// Saves, changes, loads and goes back, with `APPDATA` at a copy of the
    /// user's folder that `NORBANNER_TRY` names too.
    #[test]
    #[ignore = "Needs a copy of the user's folder"]
    fn a_setup_is_loaded_and_undone() -> Result<(), String> {
        let _apartment = wallpapers::Apartment::new()?;
        let root = env::var("NORBANNER_TRY").map_err(text)?;
        assert!(norbanner_config::default_path().starts_with(&root));
        let own = crate::get_config()?;
        let fronts = read_depth(&depth_folder());
        let setup = Path::new(&root).join("mine.norbanner");
        save_to(&setup)?;

        // Another look, with fronts of its own.
        let mut other = Config::default();
        other.desktop.themes.clone_from(&own.desktop.themes);
        other.general.auto_update = !own.general.auto_update;
        norbanner_config::save(&norbanner_config::default_path(), &other).map_err(text)?;
        let other = crate::get_config()?;
        for key in fronts.keys() {
            let empty = BTreeMap::from([(key.clone(), Some(serde_json::json!({})))]);
            write_depth(&depth_folder(), &empty)?;
        }
        let shown = std::cell::RefCell::new(Vec::new());
        let show = |s: &Shown| {
            shown.borrow_mut().push((s.all.clone(), s.fit));
            Ok(())
        };

        let loaded = load_from(&setup.to_string_lossy(), show)?;
        println!(
            "{} left out, no {:?}",
            loaded.left_out, loaded.missing_fonts
        );
        let now = crate::get_config()?;
        assert_eq!(now, loaded.config);
        assert_eq!(now.desktop.widgets.len(), own.desktop.widgets.len());
        assert_eq!(now.desktop.layouts.len(), own.desktop.layouts.len());
        assert_eq!(now.desktop.layout_key, own.desktop.layout_key);
        assert_eq!((&now.theme, &now.appearance), (&own.theme, &own.appearance));
        assert_eq!(now.general.auto_update, other.general.auto_update);
        assert_eq!(read_depth(&depth_folder()), fronts);
        assert!(own.bar.logo.is_empty() || Path::new(&now.bar.logo).is_file());
        assert!(can_undo_setup());
        // The same picture, from its own place.
        let (picture, _) = shown.borrow()[0].clone();
        let current = wallpaper::current().ok_or("no wallpaper")?;
        let read = |path: &Path| fs::read(path).map_err(text);
        assert_eq!(read(Path::new(&picture))?, read(&current)?);

        assert_eq!(go_back(show)?, other);
        assert_eq!(crate::get_config()?, other);
        assert!(!can_undo_setup());
        assert!(
            read_depth(&depth_folder())
                .values()
                .all(|v| *v == serde_json::json!({}))
        );
        assert_eq!(Path::new(&shown.borrow()[1].0), current);
        Ok(())
    }

    /// `cargo test -p norbanner-settings -- --ignored this_computers`:
    /// saves this computer's setup to a file of its own and reads it back.
    #[test]
    #[ignore = "Reads the user's configuration and wallpaper; changes nothing"]
    fn this_computers_setup_is_saved_whole() -> Result<(), String> {
        let _apartment = wallpapers::Apartment::new()?;
        let folder = folder("real");
        let path = folder.join("real.norbanner");
        save_to(&path)?;
        let info = look_at(&path.to_string_lossy())?;
        let (reader, manifest) = Reader::open(&path)?;
        let names: Vec<_> = reader.0.file_names().filter_map(Result::ok).collect();
        println!("{} bytes", fs::metadata(&path).map_err(text)?.len());
        println!("{names:?}\n{:?} {} widgets", info.screens, info.widgets);
        let user = env::var("USERPROFILE").unwrap_or_default().to_lowercase();
        let user = user.replace('\\', "\\\\");
        let config = manifest.config.to_string().to_lowercase();
        assert!(!config.contains(&user));
        let config = local(manifest.config, &places())?;
        let mut own = crate::get_config()?;
        own.desktop.live_wallpaper.clear();
        own.bar.logo.clear();
        assert_eq!(config.desktop, own.desktop);
        assert_eq!(config.bar.folders.len(), own.bar.folders.len());
        let apps = norbanner_shell::apps::list();
        let all = own.bar.pins.iter().flatten();
        for id in all.chain(own.bar.folders.iter().flat_map(|f| &f.apps)) {
            // One whose file is gone has nothing to open here either.
            let gone = on_a_drive(id) && !is_here(id);
            assert!(gone || app_here(id, &apps).as_ref() == Some(id), "{id}");
        }
        drop(reader);
        fs::remove_dir_all(folder).map_err(text)
    }
}
