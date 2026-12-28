//! A whole setup in one file: the configuration, the wallpaper, the logo,
//! the fonts and what was chosen as each picture's front, to keep it or to
//! take it to another computer.
//!
//! A `.norbanner` file is a zip: `norbanner.json` says what is in it. The
//! user's folders are written as names (`<nb:desktop>`), so that a path means
//! the same on another computer. A file may come from anyone: nothing in it
//! is ever run, and only pictures, videos and fonts are taken out of it.
//!
//! A theme is the same file with only the look in it (see [`LOOKS`]), to
//! give to others: no notes, icons, apps, shortcuts or folders. A template of
//! one screen has less still: that screen's wallpaper and widgets, to put on
//! any screen without touching the others.

use std::{
    collections::{BTreeMap, BTreeSet},
    env, fs,
    fs::File,
    io::{self, Read, Write},
    path::{Path, PathBuf},
};

use norbanner_config::{Config, ScreenLook, Widget};
use norbanner_shell::{
    desktop_items, google_fonts, shell_link, subject, user_fonts,
    wallpaper::{self, Media},
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use zip::{CompressionMethod, ZipArchive, ZipWriter, write::SimpleFileOptions};

use crate::{
    history::{self, Moment, Point, Why},
    wallpapers::{self, Shown},
};

const FORMAT: u32 = 1;
/// A theme's: 0.2.36 and before would take it for a whole setup, and leave
/// the user without their apps and icons.
const THEME_FORMAT: u32 = 2;
/// A template of one screen's: older versions would dress every screen.
const SCREEN_FORMAT: u32 = 3;
/// The most screens a template can be for.
const MOST_SCREENS: u32 = 16;
const MANIFEST: &str = "norbanner.json";
/// What the window shows as "made with a newer version".
const NEWER: &str = "newer";
/// The most each kind of file may take.
const MAX_TEXT: u64 = 32 * 1024 * 1024;
const MAX_FONT: u64 = 64 * 1024 * 1024;
const MAX_MEDIA: u64 = 8 * 1024 * 1024 * 1024;

/// What a theme has of the configuration, by section. Only what is named
/// here goes into its file, or is taken from one.
const LOOKS: &[(&str, &[&str])] = &[
    (
        "theme",
        &[
            "source",
            "sourceColor",
            "customSecondary",
            "customTertiary",
            "customSurface",
            "customText",
            "mode",
            "variant",
            "liquidGlass",
            "glassTint",
            "glassFrame",
            "frameTransparency",
        ],
    ),
    (
        "appearance",
        &[
            "rounding",
            "spacing",
            "padding",
            "font",
            "neonFrame",
            "neonColor",
            "neonSpeed",
            "neonWidth",
            "neonHeight",
            "neonExpand",
            "neonIntensity",
            "transparency",
        ],
    ),
    ("border", &["thickness", "rounding", "smoothing"]),
    (
        "bar",
        &[
            "side",
            "style",
            "centered",
            "scale",
            "iconSize",
            "customIconSize",
            "logoFit",
            "logoRounding",
        ],
    ),
    (
        "dashboard",
        &["lyricsAnimation", "mediaStyle", "performanceStyle"],
    ),
    ("launcher", &["galleryStyle"]),
    (
        "desktop",
        &[
            "iconSize",
            "customIconSize",
            "hoverEffect",
            "themedFolders",
            "glassFolders",
            "musicWallpaper",
            "musicColor",
            "musicLeft",
            "musicRight",
            "overlap",
            "layouts",
            "layoutKey",
            "widgets",
        ],
    ),
];

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Manifest {
    format: u32,
    /// Only the look, and not the whole setup.
    #[serde(default)]
    theme: bool,
    /// Only one screen's wallpaper and widgets, as if it were the main one.
    #[serde(default)]
    screen: bool,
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
    /// The wallpapers some screens have of their own, by their number.
    #[serde(default)]
    screens: BTreeMap<String, String>,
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

/// What a file has, for the user to decide.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SetupInfo {
    path: String,
    theme: bool,
    /// A template of one screen.
    one_screen: bool,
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
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Returned {
    config: Config,
    /// The wallpaper it had is no longer on this computer: the present one
    /// stays.
    picture_gone: bool,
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
    desktop.icon_screens = std::mem::take(&mut desktop.icon_screens)
        .into_iter()
        .map(|(id, screen)| (id.to_lowercase(), screen))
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
/// is `current`.
fn settle(config: &mut Config, current: &Config, notes: &BTreeMap<u64, String>) {
    // How this computer updates is not part of how it looks.
    config.general.check_updates = current.general.check_updates;
    config.general.auto_update = current.general.auto_update;
    config.launcher.settings_seen |= current.launcher.settings_seen;
    let folder = &mut config.paths.wallpaper_dir;
    if !is_here(folder) {
        folder.clone_from(&current.paths.wallpaper_dir);
    }
    // The bar comes with its looks and its order, not with someone's apps:
    // the pinned ones and the folders are those of here.
    config.bar.pins.clone_from(&current.bar.pins);
    config.bar.folders.clone_from(&current.bar.folders);
    // The items this desktop has: those of the file first, then its own
    // where they do not fall on them.
    let desktop = &mut config.desktop;
    let known = |id: &String| id.starts_with("::") || is_here(id);
    desktop.icon_cells.retain(|id, _| known(id));
    desktop.icon_categories.retain(|id, _| known(id));
    desktop.icon_screens.retain(|id, _| known(id));
    let screen_of = |desktop: &norbanner_config::Desktop, id: &String| {
        desktop.icon_screens.get(id).copied().unwrap_or(0)
    };
    let taken: BTreeSet<_> = desktop
        .icon_cells
        .iter()
        .map(|(id, cell)| (screen_of(desktop, id), *cell))
        .collect();
    for (id, cell) in &current.desktop.icon_cells {
        let screen = screen_of(&current.desktop, id);
        if !taken.contains(&(screen, *cell)) && !desktop.icon_cells.contains_key(id) {
            desktop.icon_cells.insert(id.clone(), *cell);
            if screen > 0 {
                desktop.icon_screens.insert(id.clone(), screen);
            }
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

// A theme ------------------------------------------------------------------

/// Only the look of `config`, with nothing written in its notes.
fn look_of(config: &Value) -> Value {
    let mut look = serde_json::Map::new();
    for (section, keys) in LOOKS {
        let Some(from) = config.get(section) else {
            continue;
        };
        let kept: serde_json::Map<_, _> = keys
            .iter()
            .filter_map(|key| Some(((*key).to_string(), from.get(key)?.clone())))
            .collect();
        look.insert((*section).to_string(), kept.into());
    }
    if let Some(desktop) = look.get_mut("desktop") {
        without_notes(desktop);
    }
    look.into()
}

/// What a text widget says is part of the look, and stays.
fn without_notes(value: &mut Value) {
    match value {
        Value::Array(list) => list.iter_mut().for_each(without_notes),
        Value::Object(map) => {
            if map.get("kind").and_then(Value::as_str) != Some("text") {
                map.remove("text");
            }
            map.remove("note");
            map.values_mut().for_each(without_notes);
        }
        _ => {}
    }
}

/// `current` with the look of `theme`; everything else stays, and the notes
/// it shows go to the theme's own.
fn wear(theme: &Value, current: &Config) -> Result<Config, String> {
    let mut config = serde_json::to_value(current).map_err(text)?;
    if let Value::Object(sections) = look_of(theme) {
        for (section, keys) in sections {
            if let (Some(Value::Object(to)), Value::Object(keys)) = (config.get_mut(&section), keys)
            {
                to.extend(keys);
            }
        }
    }
    let config: Config = serde_json::from_value(config).map_err(text)?;
    let mut config = config.sanitized();
    let notes: Vec<_> = current
        .desktop
        .widgets
        .iter()
        .filter(|w| w.kind == "notes")
        .map(|w| (w.note, w.text.clone()))
        .collect();
    let desktop = &mut config.desktop;
    for widgets in std::iter::once(&mut desktop.widgets).chain(desktop.layouts.values_mut()) {
        let empty = widgets.iter_mut().filter(|w| w.kind == "notes");
        for (widget, (note, text)) in empty.zip(&notes) {
            widget.note = *note;
            widget.text.clone_from(text);
        }
    }
    Ok(config)
}

// A template of one screen -------------------------------------------------

/// The logical size of each screen of an arrangement (`1536x864+1920x1080`).
fn screen_sizes(key: &str) -> Vec<(f32, f32)> {
    key.split('+')
        .filter_map(|size| {
            let (w, h) = size.split_once('x')?;
            let (w, h): (f32, f32) = (w.parse().ok()?, h.parse().ok()?);
            (w >= 1.0 && h >= 1.0).then_some((w, h))
        })
        .collect()
}

/// Only screen `number` of `config`, as if it were the only one.
fn one_screen(config: &Config, number: u32) -> Config {
    let mut only = Config::default();
    let from = &config.desktop;
    only.appearance.clone_from(&config.appearance);
    let desktop = &mut only.desktop;
    desktop.widgets = from
        .widgets
        .iter()
        .filter(|w| w.screen == number)
        .map(|w| Widget {
            screen: 0,
            note: 0,
            text: if w.kind == "text" {
                w.text.clone()
            } else {
                String::new()
            },
            ..w.clone()
        })
        .collect();
    desktop.layout_key = screen_sizes(&from.layout_key)
        .get(number as usize)
        .map(|(w, h)| format!("{w}x{h}"))
        .unwrap_or_default();
    only
}

/// Puts the main screen's widgets of `template` on screen `number` of
/// `config`, sized for it, in place of the ones it has.
fn dress_screen(config: &mut Config, template: &Config, number: u32) {
    let size = |config: &Config, n: u32| {
        screen_sizes(&config.desktop.layout_key)
            .get(n as usize)
            .copied()
    };
    let scale = match (size(template, 0), size(config, number)) {
        (Some(from), Some(to)) => (to.0 / from.0).min(to.1 / from.1).clamp(0.5, 2.0),
        _ => 1.0,
    };
    let (gone, mut widgets): (Vec<_>, Vec<_>) = std::mem::take(&mut config.desktop.widgets)
        .into_iter()
        .partition(|w| w.screen == number);
    // The notes shown there go on, in the template's own.
    let mut notes = gone
        .into_iter()
        .filter(|w| w.kind == "notes")
        .map(|w| (w.note, w.text));
    for w in template.desktop.widgets.iter().filter(|w| w.screen == 0) {
        let (note, text) = match w.kind.as_str() {
            "notes" => notes.next().unwrap_or_default(),
            "text" => (0, w.text.clone()),
            _ => Default::default(),
        };
        widgets.push(Widget {
            screen: number,
            note,
            text,
            width: w.width * scale,
            height: w.height * scale,
            minutes_w: w.minutes_w * scale,
            minutes_h: w.minutes_h * scale,
            ..w.clone()
        });
    }
    config.desktop.widgets = widgets;
}

/// The other screens go on showing `shared`, the wallpaper there was, when
/// only the main one changes.
fn keep_others(config: &mut Config, shared: &str) {
    if shared.is_empty() {
        return;
    }
    let screens = screen_sizes(&config.desktop.layout_key).len() as u32;
    for number in 1..screens.min(MOST_SCREENS) {
        config.desktop.keep_screen(number, shared);
    }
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

/// Whether it names a front: another screen's is in a folder with that
/// screen's number, `1/name`.
fn is_key(name: &str) -> bool {
    let name = match name.split_once('/') {
        Some((screen, name)) if is_screen(screen) => name,
        Some(_) => return false,
        None => name,
    };
    name.len() == 64 && name.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Whether it is the number of a screen that is not the main one.
fn is_screen(number: &str) -> bool {
    number
        .parse::<u32>()
        .is_ok_and(|n| (1..MOST_SCREENS).contains(&n) && n.to_string() == number)
}

fn read_depth(folder: &Path) -> BTreeMap<String, Value> {
    let mut depth = read_fronts(folder);
    for screen in (1..MOST_SCREENS).map(|n| n.to_string()) {
        let own = read_fronts(&folder.join(&screen)).into_iter();
        depth.extend(own.map(|(key, choice)| (format!("{screen}/{key}"), choice)));
    }
    depth
}

fn read_fronts(folder: &Path) -> BTreeMap<String, Value> {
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
            Some(choice) => {
                if let Some(folder) = path.parent() {
                    fs::create_dir_all(folder).map_err(text)?;
                }
                fs::write(path, choice.to_string()).map_err(text)?;
            }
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

/// How much of a setup a file has.
#[derive(Clone, Copy, PartialEq, Eq)]
enum What {
    Everything,
    Theme,
    /// One screen's wallpaper and widgets.
    Screen,
}

/// Writes `config` (only its look, but for `Everything`) and all it needs
/// to `path`.
#[allow(clippy::too_many_arguments)]
fn write(
    path: &Path,
    what: What,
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
    let mut screens = BTreeMap::new();
    for (number, look) in &mut config.desktop.screens {
        let own = std::mem::take(&mut look.wallpaper);
        if number.parse::<u32>().is_ok_and(|n| n < MOST_SCREENS)
            && let Some(file) = media(Path::new(&own), &format!("screen-{number}"))?
        {
            screens.insert(number.clone(), file);
        }
    }
    let mut packed = Vec::new();
    for (n, (name, path)) in fonts.iter().enumerate() {
        let file = path.file_name().unwrap_or_default().to_string_lossy();
        packed.push(Font {
            name: name.clone(),
            file: out.add(path, &format!("fonts/{n}/{file}"))?,
        });
    }
    let config = portable(&config, places)?;
    let manifest = Manifest {
        format: match what {
            What::Everything => FORMAT,
            What::Theme => THEME_FORMAT,
            What::Screen => SCREEN_FORMAT,
        },
        theme: what != What::Everything,
        screen: what == What::Screen,
        app: env!("CARGO_PKG_VERSION").into(),
        config: match what {
            What::Everything => config,
            What::Theme => look_of(&config),
            // Not what the rest looks like: nothing but the screen.
            What::Screen => {
                let look = look_of(&config);
                serde_json::json!({ "desktop": {
                    "widgets": look["desktop"]["widgets"],
                    "layoutKey": look["desktop"]["layoutKey"],
                } })
            }
        },
        wallpaper,
        fit,
        live,
        screens,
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
        if json.get("format").and_then(Value::as_u64) > Some(u64::from(SCREEN_FORMAT)) {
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

fn history_folder() -> PathBuf {
    loaded_folder().join("history")
}

/// The moments there are to go back to, the last one first.
fn points() -> Vec<Point> {
    let folder = history_folder();
    history::adopt(&folder, &loaded_folder().join("before.json"));
    history::read(&folder)
}

/// Keeps how everything is, before `why`; `coming` are the fronts that it
/// brings.
fn remember(
    why: Why,
    name: &str,
    config: &Config,
    shown: Shown,
    coming: impl Iterator<Item = String>,
) -> Result<(), String> {
    let mut depth: BTreeMap<_, _> = coming.map(|key| (key, None)).collect();
    let here = read_depth(&depth_folder()).into_iter();
    depth.extend(here.map(|(key, choice)| (key, Some(choice))));
    // The one an older version left goes before it.
    points();
    let point = Point {
        when: 0,
        why,
        name: name.into(),
        config: config.clone(),
        shown,
        depth,
    };
    history::keep(&history_folder(), point).map_err(text)
}

/// What was chosen as the front of `picture`, and of no other.
fn depth_of(picture: Option<&Path>, screen: u32) -> BTreeMap<String, Value> {
    let mut depth = read_depth(&depth_folder());
    let name = picture
        .and_then(|path| wallpaper::full(path, 1920))
        .and_then(|image| subject::choice_name(&image, screen));
    depth.retain(|key, _| Some(key) == name.as_ref());
    // It goes with the picture, whichever screen it was on.
    let plain = |key: String| key.rsplit('/').next().unwrap_or_default().to_string();
    depth
        .into_iter()
        .map(|(key, choice)| (plain(key), choice))
        .collect()
}

/// Saves everything to `path`, or only the look, or only screen `screen`'s.
fn save_to(path: &Path, what: What, screen: u32) -> Result<Saved, String> {
    let mut config = crate::get_config()?;
    // The apps are this computer's: loading it would not bring them.
    config.bar.pins = None;
    config.bar.folders.clear();
    let mut picture = wallpaper::current();
    let mut shared = true;
    if what == What::Screen {
        let mut only = one_screen(&config, screen);
        let own = PathBuf::from(config.desktop.own_wallpaper(screen));
        shared = !own.is_file();
        if shared {
            only.desktop.live_wallpaper = config.desktop.live_wallpaper;
        } else if wallpaper::media(&own).is_some_and(Media::moves) {
            only.desktop.live_wallpaper = own.to_string_lossy().into_owned();
            picture = None;
        } else {
            picture = Some(own);
        }
        config = only;
    }
    let theme = what != What::Everything;
    let depth = if theme {
        depth_of(picture.as_deref(), if shared { 0 } else { screen })
    } else {
        read_depth(&depth_folder())
    };
    let wanted = if theme {
        families(&wear(
            &serde_json::to_value(&config).map_err(text)?,
            &Config::default(),
        )?)
    } else {
        families(&config)
    };
    let fonts: Vec<_> = user_fonts::files()
        .into_iter()
        .filter(|font| wanted.iter().any(|w| w.eq_ignore_ascii_case(&font.family)))
        .filter(|font| font.path.is_file())
        .map(|font| (font.name, font.path))
        .collect();
    let part = path.with_extension("norbanner-part");
    let written = write(
        &part,
        what,
        config,
        picture.as_deref(),
        wallpapers::fit(),
        &fonts,
        depth,
        &places(),
    )
    .and_then(|()| fs::rename(&part, path).map_err(text));
    if written.is_err() {
        let _ = fs::remove_file(&part);
    }
    written?;
    Ok(Saved {
        path: path.to_string_lossy().into_owned(),
        engine: shared && wallpaper::engine_showing().is_some(),
    })
}

fn look_at(path: &str) -> Result<SetupInfo, String> {
    let (_, manifest) = Reader::open(Path::new(path))?;
    let config = if manifest.theme {
        wear(&manifest.config, &Config::default())?
    } else {
        local(manifest.config, &[])?
    };
    let mut screens: BTreeSet<_> = config.desktop.layouts.into_keys().collect();
    screens.insert(config.desktop.layout_key);
    screens.remove("");
    Ok(SetupInfo {
        path: path.into(),
        theme: manifest.theme,
        one_screen: manifest.screen,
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

/// Puts the setup at `path` in place, or, for one `screen`, only its main
/// screen's wallpaper and widgets on that one; `show` sets the wallpaper.
fn load_from(
    path: &str,
    screen: Option<u32>,
    show: impl Fn(&Shown) -> Result<(), String>,
) -> Result<Loaded, String> {
    let (mut reader, manifest) = Reader::open(Path::new(path))?;
    let current = crate::get_config()?;
    let folder = loaded_folder();
    let screen = screen.or(manifest.screen.then_some(0));
    if screen.is_some_and(|n| n >= MOST_SCREENS) {
        return Err("no such screen".into());
    }
    // First everything that can go wrong, with nothing changed yet.
    let mut config = if let Some(number) = screen {
        let template = if manifest.theme {
            wear(&manifest.config, &Config::default())?
        } else {
            local(manifest.config, &places())?
        };
        let mut config = current.clone();
        dress_screen(&mut config, &template, number);
        config
    } else if manifest.theme {
        wear(&manifest.config, &current)?
    } else {
        local(manifest.config, &places())?
    };
    let mut take = |name: &Option<String>, start: &str, fits: fn(Media) -> bool| {
        name.as_ref()
            .filter(|name| is_kind(name, fits))
            .map(|name| reader.take(name, &folder, start))
            .transpose()
    };
    let picture = take(&manifest.wallpaper, "wallpaper", |m| m == Media::Image)?;
    let live = take(&manifest.live, "animated", Media::moves)?;
    let logo = take(&manifest.logo, "logo", |m| m != Media::Video)?;
    // What else those screens had comes in the settings, unless only the look
    // is here.
    let mut screens = if screen.is_none() && !manifest.theme {
        std::mem::take(&mut config.desktop.screens)
    } else {
        BTreeMap::new()
    };
    if screen.is_none() {
        for (number, name) in &manifest.screens {
            let fits = number.parse::<u32>().is_ok_and(|n| n < MOST_SCREENS);
            if fits && let Some(path) = take(&Some(name.clone()), "wallpaper", |_| true)? {
                let look: &mut ScreenLook = screens.entry(number.clone()).or_default();
                look.wallpaper = path.to_string_lossy().into_owned();
            }
        }
    }
    let as_text = |path: Option<PathBuf>| {
        path.map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default()
    };
    let before_shown = wallpapers::shown(&folder)?;
    // What Windows is to show; nothing changes there for another screen.
    let mut to_show = Some(as_text(picture.clone()));
    match screen {
        Some(0) => {
            if live.is_some() || picture.is_some() {
                let shared = if current.desktop.live_wallpaper.is_empty() {
                    &before_shown.all
                } else {
                    &current.desktop.live_wallpaper
                };
                keep_others(&mut config, shared);
                config.desktop.music_wallpaper = false;
                config.desktop.live_wallpaper = as_text(live);
            }
            if picture.is_none() {
                to_show = None;
            }
        }
        Some(number) => {
            to_show = None;
            if let Some(own) = live.or(picture.clone()) {
                let look = config.desktop.screens.entry(number.to_string());
                let look = look.or_default();
                look.wallpaper = as_text(Some(own));
                look.music.clear();
            }
        }
        None => {
            config.desktop.live_wallpaper = as_text(live);
            config.bar.logo = as_text(logo);
            config.desktop.screens = screens;
        }
    }
    if manifest.theme || screen.is_some() {
        keep_notes(&mut config, &notes());
    } else {
        settle(&mut config, &current, &notes());
    }

    // On another screen, what was painted there; the main one's stays.
    let depth: BTreeMap<String, Value> = match screen {
        Some(number) if number > 0 => (manifest.depth.into_iter())
            .map(|(key, choice)| (format!("{number}/{key}"), choice))
            .collect(),
        _ => manifest.depth,
    };
    let (why, name) = if Path::new(path) == template_file() {
        (Why::Template, String::new())
    } else {
        let name = Path::new(path).file_stem().unwrap_or_default();
        (Why::Import, name.to_string_lossy().into_owned())
    };
    remember(why, &name, &current, before_shown, depth.keys().cloned())?;

    install_fonts(&mut reader, &manifest.fonts);
    let depth = depth.into_iter().map(|(k, v)| (k, Some(v)));
    write_depth(&depth_folder(), &depth.collect())?;
    let shown = Shown {
        all: to_show.clone().unwrap_or_default(),
        screens: Vec::new(),
        fit: manifest.fit,
    };
    if to_show.is_some() {
        show(&shown)?;
    }
    norbanner_config::save(&norbanner_config::default_path(), &config).map_err(text)?;
    shell_link::notify_config_changed();
    forget_unused(&folder, &config, &shown, &points());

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
    })
}

/// Deletes the pictures of setups loaded before that nothing shows now and
/// no moment to go back to needs.
fn forget_unused(folder: &Path, config: &Config, shown: &Shown, points: &[Point]) {
    let showns = || std::iter::once(shown).chain(points.iter().map(|p| &p.shown));
    let used: BTreeSet<_> = std::iter::once(config)
        .chain(points.iter().map(|p| &p.config))
        .flat_map(|c| {
            let screens = c.desktop.screens.values().map(|look| &look.wallpaper);
            [&c.desktop.live_wallpaper, &c.bar.logo]
                .into_iter()
                .chain(screens)
        })
        .chain(showns().map(|s| &s.all))
        .chain(showns().flat_map(|s| s.screens.iter().map(|(_, path)| path)))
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

/// Puts everything as it was at `when`, keeping how it is now first.
fn go_back(when: u64, show: impl Fn(&Shown) -> Result<(), String>) -> Result<Returned, String> {
    let folder = loaded_folder();
    let points = points();
    let at = points.iter().position(|p| p.when == when);
    let fronts = history::fronts_at(&points, when);
    let mut point = at
        .and_then(|at| points.into_iter().nth(at))
        .ok_or("no such moment")?;
    let current = crate::get_config()?;
    let now = wallpapers::shown(&folder)?;
    remember(Why::Back, "", &current, now, fronts.keys().cloned())?;

    keep_notes(&mut point.config, &notes());
    let picture_gone = !point.shown.all.is_empty() && !Path::new(&point.shown.all).is_file();
    if !picture_gone {
        show(&point.shown)?;
    }
    write_depth(&depth_folder(), &fronts)?;
    norbanner_config::save(&norbanner_config::default_path(), &point.config).map_err(text)?;
    shell_link::notify_config_changed();
    forget_unused(&folder, &point.config, &point.shown, &self::points());
    Ok(Returned {
        config: point.config,
        picture_gone,
    })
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

/// Asks where, and saves everything there, or only the look for a `theme`,
/// or only one `screen`'s; `None` when cancelled.
#[tauri::command]
pub async fn save_setup(
    window: tauri::WebviewWindow,
    filter: String,
    name: String,
    theme: bool,
    screen: Option<u32>,
) -> Result<Option<Saved>, String> {
    let what = match (screen, theme) {
        (Some(_), _) => What::Screen,
        (None, true) => What::Theme,
        (None, false) => What::Everything,
    };
    match crate::pick_new(window, filter, "norbanner", name).await {
        Some(path) => alone(move || save_to(Path::new(&path), what, screen.unwrap_or(0)))
            .await
            .map(Some),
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

/// Loads it, or only what its main screen has, on one `screen`.
#[tauri::command]
pub async fn load_setup(path: String, screen: Option<u32>) -> Result<Loaded, String> {
    alone(move || load_from(&path, screen, wallpapers::show)).await
}

// Templates of the repository ----------------------------------------------

const RAW: &str = "raw.githubusercontent.com";
const TEMPLATES: &str = "/NobodyNot543/Norbanner/main/templates";
/// GitHub takes no larger file.
const MAX_TEMPLATE: usize = 100 * 1024 * 1024;
const MAX_PREVIEW: usize = 4 * 1024 * 1024;
const PREVIEWS: [&str; 4] = ["jpg", "jpeg", "png", "webp"];

/// A template in the repository's `templates` folder.
#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Template {
    file: String,
    name: String,
    size: u64,
    /// The picture beside it, with the same name.
    preview: Option<String>,
}

/// The templates in GitHub's list of the folder's files.
fn templates_in(list: &Value) -> Vec<Template> {
    let files: Vec<(&str, u64)> = list
        .as_array()
        .into_iter()
        .flatten()
        .filter(|file| file["type"] == "file")
        .filter_map(|file| Some((file["name"].as_str()?, file["size"].as_u64().unwrap_or(0))))
        .collect();
    files
        .iter()
        .filter_map(|(file, size)| {
            let stem = file.strip_suffix(".norbanner")?;
            let preview = PREVIEWS
                .iter()
                .map(|extension| format!("{stem}.{extension}"))
                .find(|picture| files.iter().any(|(name, _)| name == picture));
            Some(Template {
                file: (*file).into(),
                name: stem.replace(['-', '_'], " "),
                size: *size,
                preview,
            })
        })
        .collect()
}

/// Where a file of the folder is, if its name is only a name.
fn template_path(file: &str) -> Option<String> {
    if file.is_empty() || file.contains(['/', '\\']) || file.starts_with('.') {
        return None;
    }
    let mut path = format!("{TEMPLATES}/");
    for byte in file.bytes() {
        if byte.is_ascii_alphanumeric() || b"-_.~".contains(&byte) {
            path.push(byte as char);
        } else {
            path.push_str(&format!("%{byte:02X}"));
        }
    }
    Some(path)
}

/// What the repository's `templates` folder has. Only when the user asks.
#[tauri::command]
pub async fn list_templates() -> Result<Vec<Template>, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let list = google_fonts::get(
            "api.github.com",
            "/repos/NobodyNot543/Norbanner/contents/templates",
            MAX_PREVIEW,
        )?;
        Ok(templates_in(&serde_json::from_slice(&list).map_err(text)?))
    })
    .await
    .map_err(text)?
}

/// A template's picture, as a data URI.
#[tauri::command]
pub async fn template_preview(file: String) -> Result<String, String> {
    use base64::Engine;
    let kind = match file.rsplit('.').next() {
        Some("png") => "png",
        Some("webp") => "webp",
        Some("jpg" | "jpeg") => "jpeg",
        _ => return Err("not a picture".into()),
    };
    let path = template_path(&file).ok_or("not a file's name")?;
    tauri::async_runtime::spawn_blocking(move || {
        let bytes = google_fonts::get(RAW, &path, MAX_PREVIEW)?;
        let data = base64::engine::general_purpose::STANDARD.encode(bytes);
        Ok(format!("data:image/{kind};base64,{data}"))
    })
    .await
    .map_err(text)?
}

/// Where the template brought last is.
fn template_file() -> PathBuf {
    loaded_folder().join("template.norbanner")
}

/// Brings a template and says what is in it, changing nothing else.
#[tauri::command]
pub async fn fetch_template(file: String) -> Result<SetupInfo, String> {
    let path = template_path(&file)
        .filter(|path| path.ends_with(".norbanner"))
        .ok_or("not a template")?;
    alone(move || {
        let bytes = google_fonts::get(RAW, &path, MAX_TEMPLATE)?;
        fs::create_dir_all(loaded_folder()).map_err(text)?;
        let here = template_file();
        fs::write(&here, bytes).map_err(text)?;
        let info = look_at(&here.to_string_lossy())?;
        // A whole setup starts apps and has shortcuts: not from strangers.
        if info.theme {
            Ok(info)
        } else {
            Err("not a template".into())
        }
    })
    .await
}

// The moments to go back to -------------------------------------------------

#[tauri::command]
pub async fn list_history() -> Result<Vec<Moment>, String> {
    tauri::async_runtime::spawn_blocking(|| points().iter().map(Moment::from).collect())
        .await
        .map_err(text)
}

/// Keeps how everything is now: because the user asked, or before the
/// desktop's theme `name` is put on.
#[tauri::command]
pub async fn keep_moment(theme: Option<String>) -> Result<(), String> {
    alone(move || {
        let shown = wallpapers::shown(&loaded_folder())?;
        let why = theme.as_ref().map_or(Why::Manual, |_| Why::Theme);
        let name = theme.unwrap_or_default();
        remember(why, &name, &crate::get_config()?, shown, std::iter::empty())
    })
    .await
}

#[tauri::command]
pub async fn return_to(when: u64) -> Result<Returned, String> {
    alone(move || go_back(when, wallpapers::show)).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use norbanner_config::{BarFolder, DesktopTheme};

    #[test]
    fn a_template_of_a_screen_dresses_only_that_one() -> Result<(), String> {
        let folder = folder("screen");
        let own = folder.join("second.png");
        fs::write(&own, b"\x89PNG second").map_err(text)?;
        let widget = |kind: &str, screen: u32| Widget {
            kind: kind.into(),
            screen,
            width: 300.0,
            text: "secret".into(),
            note: 7,
            ..Widget::default()
        };
        let mut config = lived_in();
        config.desktop.layout_key = "1920x1080+960x540".into();
        config.desktop.widgets = vec![widget("clock", 0), widget("notes", 1)];
        let only = one_screen(&config, 1);
        let file = folder.join("one.norbanner");
        write(
            &file,
            What::Screen,
            only,
            Some(&own),
            None,
            &[],
            BTreeMap::new(),
            &[],
        )?;
        let info = look_at(&file.to_string_lossy())?;
        assert!(info.one_screen && info.wallpaper && info.widgets == 1);
        assert_eq!(info.screens, ["960x540"]);
        let (_, manifest) = Reader::open(&file)?;
        assert_eq!(manifest.format, SCREEN_FORMAT);
        assert!(!manifest.config.to_string().contains("secret"));
        assert!(manifest.config.get("theme").is_none());

        // On the main screen, twice as large; the other one stays.
        let template = wear(&manifest.config, &Config::default())?;
        dress_screen(&mut config, &template, 0);
        let seen: Vec<_> = config
            .desktop
            .widgets
            .iter()
            .map(|w| (w.kind.as_str(), w.screen, w.width))
            .collect();
        assert_eq!(seen, [("notes", 1, 300.0), ("notes", 0, 600.0)]);
        keep_others(&mut config, "C:\\old.jpg");
        assert_eq!(config.desktop.own_wallpaper(1), "C:\\old.jpg");
        assert_eq!(config.desktop.screens.len(), 1);
        fs::remove_dir_all(folder).map_err(text)
    }

    #[test]
    fn every_template_of_the_repository_loads() -> Result<(), String> {
        let folder = folder("templates");
        let templates = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../templates");
        let mut seen = 0;
        for entry in fs::read_dir(templates).map_err(text)? {
            let path = entry.map_err(text)?.path();
            if extension(&path) != "norbanner" {
                continue;
            }
            seen += 1;
            let name = path.display();
            assert!(
                fs::metadata(&path).map_err(text)?.len() < MAX_TEMPLATE as u64,
                "{name}: too large"
            );
            let info = look_at(&path.to_string_lossy()).map_err(|e| format!("{name}: {e}"))?;
            assert!(info.theme, "{name}: a whole setup, with its owner's notes");
            assert!(info.wallpaper || info.widgets > 0, "{name}: empty");
            let (mut reader, manifest) = Reader::open(&path)?;
            for file in [&manifest.wallpaper, &manifest.live, &manifest.logo]
                .into_iter()
                .flatten()
                .chain(manifest.screens.values())
            {
                assert!(is_kind(file, |_| true), "{name}: {file}");
                reader.take(file, &folder, "wallpaper")?;
            }
        }
        assert!(seen > 0);
        fs::remove_dir_all(folder).map_err(text)
    }

    #[test]
    fn the_repositorys_templates_come_with_their_picture() {
        let list = serde_json::json!([
            {"type": "file", "name": "README.md", "size": 9},
            {"type": "file", "name": "blue-night.norbanner", "size": 5},
            {"type": "file", "name": "blue-night.png", "size": 3},
            {"type": "file", "name": "plain.norbanner", "size": 4},
            {"type": "dir", "name": "old.norbanner", "size": 0},
        ]);
        let found = templates_in(&list);
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].name, "blue night");
        assert_eq!(found[0].preview.as_deref(), Some("blue-night.png"));
        assert_eq!(found[1].preview, None);
        assert!(templates_in(&serde_json::json!({"message": "no"})).is_empty());
        assert_eq!(
            template_path("año 1.norbanner").as_deref(),
            Some("/NobodyNot543/Norbanner/main/templates/a%C3%B1o%201.norbanner")
        );
        for bad in ["", "../x", "a/b", "a\\b", ".git"] {
            assert_eq!(template_path(bad), None, "{bad}");
        }
    }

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
            What::Everything,
            config.clone(),
            Some(&picture),
            Some(4),
            &[("Some Font Bold (TrueType)".into(), font)],
            depth.clone(),
            &computer("Ana"),
        )?;

        let info = look_at(&setup.to_string_lossy())?;
        assert!(info.wallpaper && info.moves && !info.theme);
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

    /// A configuration with something of the user's in every place.
    fn lived_in() -> Config {
        let mut config = Config::default();
        config.theme.source_color = "#123456".into();
        config.bar.pins = Some(vec!["C:\\secret\\app.exe".into()]);
        config.bar.folders = vec![BarFolder {
            name: "secret".into(),
            apps: vec!["secret".into()],
        }];
        config.launcher.shortcuts = BTreeMap::from([("secret".into(), "ctrl+k".into())]);
        config.services.weather_location = "secret".into();
        config.paths.wallpaper_dir = "C:\\secret".into();
        let desktop = &mut config.desktop;
        desktop.icon_cells.insert("c:\\secret.lnk".into(), [1, 1]);
        desktop
            .icon_categories
            .insert("c:\\secret.lnk".into(), "secret".into());
        desktop.themes = vec![DesktopTheme {
            name: "secret".into(),
            ..DesktopTheme::default()
        }];
        desktop.widgets[0].kind = "notes".into();
        desktop.widgets[0].text = "secret".into();
        desktop.widgets[0].note = 987_654;
        desktop.widgets[0].x = 0.5;
        desktop.layout_key = "1920x1080".into();
        let widgets = desktop.widgets.clone();
        desktop.layouts.insert("1920x1080".into(), widgets);
        config
    }

    #[test]
    fn a_theme_has_the_look_and_nothing_of_the_user() -> Result<(), String> {
        let folder = folder("theme");
        let path = folder.join("look.norbanner");
        let none = BTreeMap::new();
        write(&path, What::Theme, lived_in(), None, None, &[], none, &[])?;
        let info = look_at(&path.to_string_lossy())?;
        assert!(info.theme);
        assert_eq!((info.widgets, info.screens), (2, vec!["1920x1080".into()]));
        let (reader, manifest) = Reader::open(&path)?;
        assert_eq!(manifest.format, THEME_FORMAT);
        let written = manifest.config.to_string();
        assert!(!written.contains("secret") && !written.contains("987654"));
        assert!(written.contains("#123456"));
        // Every name in the list is one the configuration has.
        let whole = serde_json::to_value(Config::default()).map_err(text)?;
        for (section, keys) in LOOKS {
            for key in *keys {
                assert!(whole[section].get(key).is_some(), "{section}.{key}");
            }
        }
        drop(reader);
        fs::remove_dir_all(folder).map_err(text)
    }

    #[test]
    fn a_text_goes_with_the_look_and_a_note_does_not() -> Result<(), String> {
        let written = |kind: &str| Widget {
            kind: kind.into(),
            text: format!("in {kind}"),
            ..Widget::default()
        };
        let mut config = Config::default();
        config.desktop.widgets = vec![written("text"), written("notes")];
        let texts = |config: &Config| -> Vec<String> {
            let widgets = config.desktop.widgets.iter();
            widgets.map(|w| w.text.clone()).collect()
        };
        let look = look_of(&serde_json::to_value(&config).map_err(text)?);
        assert_eq!(texts(&wear(&look, &Config::default())?), ["in text", ""]);
        let only = one_screen(&config, 0);
        assert_eq!(texts(&only), ["in text", ""]);
        let mut dressed = Config::default();
        dressed.desktop.widgets.clear();
        dress_screen(&mut dressed, &only, 0);
        assert_eq!(texts(&dressed), ["in text", ""]);
        Ok(())
    }

    #[test]
    fn a_theme_leaves_what_is_the_users() -> Result<(), String> {
        let own = lived_in();
        let mut theme = Config::default();
        theme.theme.source_color = "#abcdef".into();
        theme.bar.pins = Some(vec!["theirs".into()]);
        theme.general.auto_update = !own.general.auto_update;
        theme.desktop.widgets[1].kind = "notes".into();
        theme.desktop.widgets[1].text = "theirs".into();
        // Even one written by hand, with more than a theme has.
        let file = serde_json::to_value(&theme).map_err(text)?;
        let worn = wear(&file, &own)?;
        assert_eq!(worn.theme.source_color, "#abcdef");
        assert_eq!(worn.bar.pins, own.bar.pins);
        assert_eq!(worn.bar.folders, own.bar.folders);
        assert_eq!(worn.launcher, own.launcher);
        assert_eq!((&worn.general, &worn.paths), (&own.general, &own.paths));
        assert_eq!(worn.desktop.icon_cells, own.desktop.icon_cells);
        assert_eq!(worn.desktop.themes, own.desktop.themes);
        // The user's note, where the theme has one.
        let note = &worn.desktop.widgets[1];
        assert_eq!((note.text.as_str(), note.note), ("secret", 987_654));
        Ok(())
    }

    #[test]
    fn other_files_are_refused() -> Result<(), String> {
        let folder = folder("refused");
        let path = folder.join("x.norbanner");
        fs::write(&path, "not a zip").map_err(text)?;
        assert!(Reader::open(&path).is_err());
        let mut out = Writer(ZipWriter::new(File::create(&path).map_err(text)?));
        out.start(MANIFEST)?;
        out.0.write_all(br#"{"format": 4}"#).map_err(text)?;
        out.0.finish().map_err(text)?;
        assert_eq!(Reader::open(&path).err().as_deref(), Some(NEWER));
        // A program is not a wallpaper, whatever it is said to be.
        assert!(!is_kind("files/wallpaper.exe", |_| true));
        assert!(!is_kind("files/loop.mp4", |m| m == Media::Image));
        assert!(!is_key("..\\..\\shell"));
        let name = "a".repeat(64);
        assert!(is_key(&name) && is_key(&format!("1/{name}")));
        for bad in ["..", "0", "01", "16", "C:", "1/2", ""] {
            assert!(!is_key(&format!("{bad}/{name}")), "{bad}");
        }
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
        current.bar.pins = Some(vec!["mine".into()]);
        current.bar.folders = vec![BarFolder {
            name: "Games".into(),
            apps: vec!["mine".into()],
        }];
        let cells = &mut current.desktop.icon_cells;
        cells.insert("own".into(), [0, 1]);
        cells.insert("covered".into(), [0, 0]);

        let mut config = Config::default();
        config.general.auto_update = true;
        config.paths.wallpaper_dir = "\\\\elsewhere\\share".into();
        config.desktop.themes = vec![named("work")];
        config.bar.pins = Some(vec!["theirs".into()]);
        config.bar.folders = vec![BarFolder {
            name: "Theirs".into(),
            apps: vec!["theirs".into()],
        }];
        config.bar.scale = 1.3;
        config.bar.entries.reverse();
        let bar = config.bar.clone();
        let cells = &mut config.desktop.icon_cells;
        cells.insert(here.clone(), [0, 0]);
        cells.insert("c:\\not\\here.lnk".into(), [5, 5]);
        config.desktop.widgets[0].note = 7;
        config.desktop.widgets[0].text = "old".into();
        config.desktop.widgets[1].note = 8;
        config.desktop.widgets[1].text = "same".into();

        let notes = BTreeMap::from([(7, "new".to_string()), (8, "same".to_string())]);
        settle(&mut config, &current, &notes);
        assert!(!config.general.auto_update);
        assert_eq!(config.paths.wallpaper_dir, "D:\\Mine");
        // Their bar, with the apps and the folders of here.
        assert_eq!(config.bar.pins, current.bar.pins);
        assert_eq!(config.bar.folders, current.bar.folders);
        assert_eq!(config.bar.scale, 1.3);
        assert_eq!(config.bar.entries, bar.entries);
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
        save_to(&setup, What::Everything, 0)?;
        let theme = Path::new(&root).join("look.norbanner");
        save_to(&theme, What::Theme, 0)?;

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

        let loaded = load_from(&setup.to_string_lossy(), None, show)?;
        println!("no {:?}", loaded.missing_fonts);
        let now = crate::get_config()?;
        assert_eq!(now, loaded.config);
        assert_eq!(now.desktop.widgets.len(), own.desktop.widgets.len());
        assert_eq!(now.desktop.layouts.len(), own.desktop.layouts.len());
        assert_eq!(now.desktop.layout_key, own.desktop.layout_key);
        assert_eq!((&now.theme, &now.appearance), (&own.theme, &own.appearance));
        assert_eq!(now.general.auto_update, other.general.auto_update);
        assert_eq!(read_depth(&depth_folder()), fronts);
        assert!(own.bar.logo.is_empty() || Path::new(&now.bar.logo).is_file());
        assert_eq!(now.bar.pins, other.bar.pins);
        // Back to how it was just before the last change.
        let undo = || -> Result<Config, String> {
            let last = points().first().map(|p| p.when).ok_or("nothing kept")?;
            Ok(go_back(last, show)?.config)
        };
        // The same picture, from its own place.
        let (picture, _) = shown.borrow()[0].clone();
        let current = wallpaper::current().ok_or("no wallpaper")?;
        let read = |path: &Path| fs::read(path).map_err(text);
        assert_eq!(read(Path::new(&picture))?, read(&current)?);

        assert_eq!(undo()?, other);
        assert_eq!(crate::get_config()?, other);
        assert_eq!(points()[0].why, Why::Back);
        assert!(
            read_depth(&depth_folder())
                .values()
                .all(|v| *v == serde_json::json!({}))
        );
        assert_eq!(Path::new(&shown.borrow()[1].0), current);

        // Only the look, and back.
        let worn = load_from(&theme.to_string_lossy(), None, show)?.config;
        assert_eq!(worn, crate::get_config()?);
        assert_eq!((&worn.theme, &worn.border), (&own.theme, &own.border));
        assert_eq!(worn.desktop.widgets.len(), own.desktop.widgets.len());
        assert_eq!(worn.bar.pins, other.bar.pins);
        assert_eq!(worn.desktop.icon_cells, other.desktop.icon_cells);
        assert_eq!(undo()?, other);

        // A template of the repository on the second screen: Windows' own
        // wallpaper and the main screen stay.
        let template =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../templates/aurora-night.norbanner");
        let template = template.to_string_lossy();
        let mut two = other.clone();
        two.desktop.layout_key = "1920x1080+1280x720".into();
        norbanner_config::save(&norbanner_config::default_path(), &two).map_err(text)?;
        let two = crate::get_config()?;
        let count = shown.borrow().len();
        let second = load_from(&template, Some(1), show)?.config;
        assert_eq!(shown.borrow().len(), count);
        assert!(Path::new(second.desktop.own_wallpaper(1)).is_file());
        let on = |config: &Config, n: u32| {
            let widgets = config.desktop.widgets.iter();
            widgets
                .filter(|w| w.screen == n)
                .cloned()
                .collect::<Vec<_>>()
        };
        assert_eq!(on(&second, 1).len(), 3);
        assert_eq!(on(&second, 0), on(&two, 0));
        assert_eq!(second.theme, two.theme);
        assert_eq!(undo()?, two);

        // On the main one: the second goes on with the wallpaper there was.
        let main = load_from(&template, None, show)?.config;
        assert_eq!(on(&main, 0).len(), 3);
        assert_eq!(on(&main, 1), on(&two, 1));
        let kept = read(Path::new(main.desktop.own_wallpaper(1)))?;
        assert_eq!(kept, read(&current)?);
        assert_ne!(
            read(Path::new(&shown.borrow().last().ok_or("not shown")?.0))?,
            kept
        );
        assert_eq!(undo()?, two);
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
        save_to(&path, What::Everything, 0)?;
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
        assert!(config.bar.pins.is_none() && config.bar.folders.is_empty());
        drop(reader);
        fs::remove_dir_all(folder).map_err(text)
    }
}
