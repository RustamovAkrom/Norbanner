//! The vertical bar on the left edge.
//!
//! Its look is Norbanner's own: two gradient orbs (the logo and power) close
//! the bar at each end; workspaces are numbered orbs, the current one glowing
//! in the wallpaper's colours, each with tiles for the apps on it; a record
//! disc for what is playing, with its progress ring; large gradient clock
//! digits; and a battery drawn as a capsule of liquid. Everything takes its
//! colours from the Material You scheme.
//!
//! With `bar.style` it goes without the frame instead: [`draw_pieces`] lays
//! the same items out in panes of their own over the bare desktop.

use std::time::Instant;

use norbanner_config::{Config, Side};
use norbanner_core::{
    anim::{Anim, Curve, logo_key},
    geom::Rect,
};
use norbanner_shell::status::Network;
use norbanner_theme::Color;

use crate::{
    actions::Action,
    icons,
    layout::{self, Item, Justify},
    render::paint::TextStyle,
    state::{DesktopApp, image_key},
    ui::Ui,
};

/// Per-screen bar state that outlives a frame.
pub struct BarState {
    /// Where the active app's selector sits, relative to the workspace
    /// island; it slides between tiles.
    selector: Anim,
    /// Its other end, which follows more slowly: the selector stretches on
    /// its way and gathers itself as it arrives.
    selector_tail: Anim,
    selector_shown: bool,
    /// The active app's name last frame and its window, for the windows
    /// panel.
    pub title: Option<(Rect, isize)>,
    /// The current workspace's app tiles last frame, for the windows panel.
    pub app_tiles: Vec<(Rect, DesktopApp)>,
    /// The tray button last frame, for the background apps bubble.
    pub tray: Option<Rect>,
    /// The network icon last frame, for the Wi-Fi panel.
    pub network: Option<Rect>,
    /// The Bluetooth icon last frame, for the Bluetooth panel.
    pub bluetooth: Option<Rect>,
    /// The keyboard language last frame, for its bubble.
    pub keyboard: Option<Rect>,
    /// The battery icon last frame, for the battery panel.
    pub battery: Option<Rect>,
    /// The bell last frame, for the notification centre.
    pub inbox: Option<Rect>,
    /// The power button (the user's picture) last frame, for the session
    /// bubble.
    pub power: Option<Rect>,
    /// The logo last frame, which an animated GIF redraws as it moves.
    pub logo: Option<Rect>,
    /// The app folders' tiles last frame (with each folder's place), and
    /// the + that makes one.
    pub folder_tiles: Vec<(Rect, usize)>,
    pub add_folder: Option<Rect>,
    /// The folder whose bubble is open (or closing), or [`MORE`].
    pub folder_open: Option<usize>,
    /// The apps there was no room for, each with its desktop: the [`MORE`]
    /// bubble shows them.
    pub hidden: Vec<(usize, DesktopApp)>,
}

/// The place, among the app folders', of the button that shows the apps the
/// bar has no room for.
pub const MORE: usize = usize::MAX;

/// Each desktop's apps as this bar shows them.
type Apps = [Vec<DesktopApp>];

impl Default for BarState {
    fn default() -> Self {
        Self {
            selector: Anim::new(0.0),
            selector_tail: Anim::new(0.0),
            title: None,
            selector_shown: false,
            app_tiles: Vec::new(),
            tray: None,
            network: None,
            bluetooth: None,
            keyboard: None,
            battery: None,
            inbox: None,
            power: None,
            logo: None,
            folder_tiles: Vec::new(),
            add_folder: None,
            folder_open: None,
            hidden: Vec::new(),
        }
    }
}

impl BarState {
    pub fn animating(&self, now: Instant) -> bool {
        self.selector.animating(now) || self.selector_tail.animating(now)
    }

    /// Forgets where its items were last drawn: for a screen whose bar is
    /// hidden, so none of its hover spots or drop targets linger.
    pub fn clear(&mut self) {
        self.app_tiles.clear();
        self.title = None;
        self.logo = None;
        self.tray = None;
        self.network = None;
        self.bluetooth = None;
        self.keyboard = None;
        self.battery = None;
        self.inbox = None;
        self.power = None;
        self.folder_tiles.clear();
        self.add_folder = None;
        self.folder_open = None;
        self.hidden.clear();
    }
}

/// The bar's full width for these tokens and border.
pub fn width(ui_inner: f32, border: f32, padding_small: f32) -> f32 {
    ui_inner + padding_small.max(border) * 2.0
}

/// The bar's full width on a screen Windows scales by `screen_scale`, at
/// the user's size for it.
pub fn width_for(config: &Config, screen_scale: f32) -> f32 {
    let t = crate::tokens::Tokens::for_bar(config, screen_scale);
    width(t.bar_inner, config.frame_depth(), t.padding.small)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Entry {
    Logo,
    Workspaces,
    Spacer,
    ActiveWindow,
    Tray,
    Weather,
    ClaudeQuota,
    Clock,
    StatusIcons,
    Inbox,
    Power,
    Music,
}

fn entry(id: &str) -> Option<Entry> {
    Some(match id {
        "logo" => Entry::Logo,
        "workspaces" => Entry::Workspaces,
        "spacer" => Entry::Spacer,
        "activeWindow" => Entry::ActiveWindow,
        "tray" => Entry::Tray,
        "weather" => Entry::Weather,
        "claudeQuota" => Entry::ClaudeQuota,
        "clock" => Entry::Clock,
        "statusIcons" => Entry::StatusIcons,
        "notifications" => Entry::Inbox,
        "power" => Entry::Power,
        "music" => Entry::Music,
        _ => return None,
    })
}

/// What the bar leaves out when the screen is too short for everything.
/// The open apps go last: first the weekday and the tray button, then fewer
/// app tiles. Weather stays visible because it is a configured bar item.
#[derive(Clone, Copy, Debug)]
struct Fit {
    max_tiles: usize,
    no_tray: bool,
    no_weekday: bool,
}

impl Fit {
    /// From roomiest to tightest.
    fn levels(max_tiles: usize) -> Vec<Self> {
        let full = Self {
            max_tiles,
            no_tray: false,
            no_weekday: false,
        };
        let mut levels = vec![
            full,
            Self {
                no_weekday: true,
                ..full
            },
            Self {
                no_weekday: true,
                no_tray: true,
                ..full
            },
        ];
        let tightest = levels[levels.len() - 1];
        for tiles in (0..max_tiles).rev() {
            levels.push(Self {
                max_tiles: tiles,
                ..tightest
            });
        }
        levels
    }
}

/// The two accent colours every gradient runs between.
/// The bar's two accents, for its gradients: the main colour and the
/// tertiary, each as it is whenever it stands out on the bar. A tertiary that
/// does not (a dark grey on a black bar) gives way to a lighter main colour,
/// so a gradient never fades into the bar.
fn accents(ui: &Ui) -> (Color, Color) {
    let ground = ui.pal.surface;
    let a = ui.pal.primary.legible_large_on(ground);
    let b = if ui.pal.tertiary.stands_out_on(ground) {
        ui.pal.tertiary
    } else {
        a.towards_ink_of(ground, 0.4)
    };
    (a, b)
}

/// The bar's long axis: vertical on the left and right edges, horizontal on
/// the top and bottom ones.
use layout::Axis as Along;

/// How long each item is, but for what depends on the [`Fit`].
struct Sizes<'a> {
    weather: f32,
    quota: Vec<(&'a str, String, f32)>,
    quota_widths: Vec<f32>,
    clock: f32,
    keyboard: f32,
    music: f32,
    apps: Vec<Vec<DesktopApp>>,
}

impl<'a> Sizes<'a> {
    fn of(ui: &mut Ui<'a, '_>, entries: &[Entry], along: Along, monitor: isize) -> Self {
        let t = *ui.t;
        let vertical = matches!(along, Along::Vertical);
        let has = |entry| entries.contains(&entry);
        let weather = if has(Entry::Weather) {
            super::weather::chip_length(ui, vertical)
        } else {
            0.0
        };
        let system = ui.state;
        let quota = match &system.claude_quota {
            Some(quota) if has(Entry::ClaudeQuota) => quota.bar_rows(
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |since| since.as_secs() as i64),
            ),
            _ => Vec::new(),
        };
        let quota_widths = quota
            .iter()
            .map(|(name, percent, _)| {
                if vertical {
                    0.0
                } else {
                    ui.p.measure(&quota_label(name, percent), quota_style(&t)).0
                }
            })
            .collect();
        let clock = if vertical || !has(Entry::Clock) {
            0.0
        } else if ui.config.bar.frameless() {
            two_line_clock_length(ui)
        } else {
            clock_length(ui)
        };
        Self {
            weather,
            quota,
            quota_widths,
            clock,
            keyboard: if vertical { 0.0 } else { keyboard_width(ui) },
            music: if has(Entry::Music) {
                music_length(ui, vertical)
            } else {
                0.0
            },
            apps: ui.state.bar_apps(ui.config, monitor),
        }
    }

    /// The length of `entry`; `None` for those that take what is left.
    fn length(&self, ui: &Ui, entry: Entry, fit: Fit, along: Along) -> Option<f32> {
        let inner = ui.t.bar_inner;
        let vertical = matches!(along, Along::Vertical);
        Some(match entry {
            Entry::Spacer | Entry::ActiveWindow => return None,
            Entry::Music => self.music,
            Entry::Logo | Entry::Power => inner,
            Entry::Workspaces => workspaces_height(ui, &self.apps, fit),
            Entry::Tray if fit.no_tray => 0.0,
            Entry::Tray => inner * 0.6,
            Entry::Inbox => inner * 0.72,
            Entry::Weather => self.weather,
            Entry::ClaudeQuota => quota_length(ui.t, vertical, &self.quota_widths),
            Entry::Clock if vertical => clock_height(ui, fit),
            Entry::Clock => self.clock,
            Entry::StatusIcons => status_height(ui, along, self.keyboard),
        })
    }
}

/// Draws one item in its place.
#[allow(clippy::too_many_arguments)]
fn item(
    ui: &mut Ui,
    entry: Entry,
    rect: Rect,
    state: &mut BarState,
    sizes: &Sizes,
    fit: Fit,
    along: Along,
    monitor: isize,
) {
    match entry {
        Entry::Logo => {
            state.logo = Some(rect);
            logo(ui, rect);
        }
        Entry::Workspaces => workspaces(ui, rect, state, &sizes.apps, fit, along, monitor),
        Entry::Spacer => {}
        Entry::ActiveWindow => active_window(ui, rect, along, state),
        Entry::Tray => {
            state.tray = Some(rect);
            tray(ui, rect);
        }
        Entry::Weather => super::weather::chip(ui, rect, matches!(along, Along::Vertical)),
        Entry::ClaudeQuota => claude_quota(ui, rect, &sizes.quota, &sizes.quota_widths, along),
        Entry::Clock if along == Along::Horizontal && ui.config.bar.frameless() => {
            two_line_clock(ui, rect);
        }
        Entry::Clock => clock(ui, rect, fit, along),
        Entry::StatusIcons => status_icons(ui, rect, state, along, sizes.keyboard),
        Entry::Inbox => {
            state.inbox = Some(rect);
            bell(ui, rect);
        }
        Entry::Power => {
            state.power = Some(rect);
            power_button(ui, rect);
        }
        Entry::Music => music(ui, rect, along),
    }
}

/// The two halves of the bar: scrolling over the first one changes the
/// volume, over the second the brightness.
fn halves(bar: Rect, along: Along) -> (Rect, Rect) {
    match along {
        Along::Vertical => (
            Rect::new(bar.x, bar.y, bar.w, bar.h / 2.0),
            Rect::new(bar.x, bar.y + bar.h / 2.0, bar.w, bar.h / 2.0),
        ),
        Along::Horizontal => (
            Rect::new(bar.x, bar.y, bar.w / 2.0, bar.h),
            Rect::new(bar.x + bar.w / 2.0, bar.y, bar.w / 2.0, bar.h),
        ),
    }
}

pub fn draw(ui: &mut Ui, bar: Rect, state: &mut BarState, monitor: isize) {
    state.app_tiles.clear();
    state.title = None;
    state.folder_tiles.clear();
    state.hidden.clear();
    state.add_folder = None;
    state.tray = None;
    state.network = None;
    state.bluetooth = None;
    state.keyboard = None;
    state.battery = None;
    state.inbox = None;
    state.power = None;
    state.logo = None;
    if let Some(style) = Pieces::of(ui.config) {
        draw_pieces(ui, bar, state, monitor, style);
        return;
    }
    let t = *ui.t;
    let inner = t.bar_inner;
    let along = Along::of(bar);
    let (cross_start, cross_len) = along.cross(bar);
    let cross = cross_start + (cross_len - inner) / 2.0;
    let entries: Vec<Entry> = ui
        .config
        .bar
        .entries
        .iter()
        .filter(|e| e.enabled)
        .filter_map(|e| entry(&e.id))
        .collect();

    // Heights of fixed entries. The active window takes what its name
    // needs (up to what is left); spacers share the rest. Entries with
    // nothing to show take no room at all.
    let active_natural = {
        let style = TextStyle::new(t.font.normal).weight(600.0);
        let (w, _) = ui.p.measure(&active_label(ui), style);
        // A little slack: text laid out at exactly its width gets ellipsised.
        w + 6.0
    };
    let has_active = entries.iter().any(|e| matches!(e, Entry::ActiveWindow));
    let spacing = t.spacing.medium;
    let centered = ui.config.bar.centered;
    let v_padding = t.padding.large;
    let sizes = Sizes::of(ui, &entries, along, monitor);
    let heights_for = |fit: Fit| -> Vec<Option<f32>> {
        entries
            .iter()
            .map(|e| match e {
                // Gathered in the middle: no room between the items.
                Entry::Spacer if centered => Some(0.0),
                e => sizes.length(ui, *e, fit, along),
            })
            .collect()
    };
    // The app's name at an end of the bar with a spacer beside it (the
    // icons and the name swapped): the name takes that spacer's room and
    // sits in the middle of the gap, not against the edge.
    let last = entries.len().saturating_sub(1);
    let absorbed = if centered || entries.len() < 2 {
        None
    } else if matches!(entries[0], Entry::ActiveWindow) && matches!(entries[1], Entry::Spacer) {
        Some(1)
    } else if matches!(entries[last], Entry::ActiveWindow)
        && matches!(entries[last - 1], Entry::Spacer)
    {
        Some(last - 1)
    } else {
        None
    };
    // Each entry as a flex item: a fixed length, or a share of the rest.
    let items_for = |heights: &[Option<f32>], active_h: f32| -> Vec<Item> {
        entries
            .iter()
            .zip(heights)
            .enumerate()
            .map(|(n, (entry, height))| match (entry, height) {
                _ if absorbed == Some(n) => Item::fixed(0.0),
                (_, Some(h)) => Item::fixed(*h),
                (Entry::ActiveWindow, None) if absorbed.is_some() => Item::grow(1.0),
                (Entry::ActiveWindow, None) => Item::fixed(active_h),
                _ => Item::grow(1.0),
            })
            .collect()
    };
    let fixed_for = |heights: &[Option<f32>]| layout::needed(&items_for(heights, 0.0), spacing);
    // The app's name counts when choosing what to leave out (up to a
    // reasonable length), so it is not the first thing squeezed.
    let wanted_name = if has_active {
        active_natural.min(t.bar_inner * 4.0) + spacing
    } else {
        0.0
    };
    // The roomiest layout that fits.
    let available = along.span(bar).1 - v_padding * 2.0;
    let levels = Fit::levels(ui.config.bar.workspaces.max_window_icons as usize);
    let (fit, heights) = levels
        .iter()
        .map(|&fit| (fit, heights_for(fit)))
        .find(|(_, heights)| fixed_for(heights) + wanted_name <= available)
        .unwrap_or_else(|| {
            let fit = levels[levels.len() - 1];
            (fit, heights_for(fit))
        });
    let fixed = fixed_for(&heights);
    let left = (available - fixed).max(0.0);
    let active_h = if has_active {
        active_natural.min(left)
    } else {
        0.0
    };
    let items = items_for(&heights, active_h);
    let slots = layout::flex(
        &items,
        along.span(bar).0 + v_padding,
        available,
        spacing,
        if centered {
            Justify::Center
        } else {
            Justify::Start
        },
    );

    // Scrolling: workspaces over the workspace island, volume over the
    // first half, brightness over the second.
    let (first_half, second_half) = halves(bar, along);
    if ui.config.bar.scroll_actions.volume {
        ui.scroll(first_half, Action::VolumeStep(0));
    }
    if ui.config.bar.scroll_actions.brightness {
        ui.scroll(second_half, Action::BrightnessStep(monitor, 0));
    }

    // The items sit in the frame itself, whole or gathered in the middle:
    // the bar is one with it, with no pane, edge or island of its own.
    for (entry, slot) in entries.iter().zip(&slots) {
        let Some(slot) = *slot else { continue };
        let rect = along.rect(slot, (cross, inner));
        item(ui, *entry, rect, state, &sizes, fit, along, monitor);
    }
}

/// The looks without a frame (`bar.style`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Pieces {
    /// Every app, and every item at the start, on a square of its own; the
    /// rest together at the end.
    Islands,
    /// See-through panes with a thin line of light around.
    Glass,
    /// One pane along the whole edge, away from it.
    Float,
    /// The apps on a dock that stands on the edge; the rest beside it.
    Dock,
}

/// What an item goes with in the looks without a frame.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Zone {
    /// The logo and the apps: at the bar's start, or in its middle when the
    /// user has it centred.
    Apps,
    /// What tells something (the weather, the music): at the start with the
    /// apps centred, else after them.
    Info,
    /// The rest, at the bar's end.
    End,
}

impl Pieces {
    fn of(config: &Config) -> Option<Self> {
        Some(match config.bar.style.as_str() {
            "islands" => Self::Islands,
            "glass" => Self::Glass,
            "float" => Self::Float,
            "dock" => Self::Dock,
            _ => return None,
        })
    }

    /// The items keep the user's order inside their zone. The name of the
    /// app in front and the spacers have no place in these.
    fn zone(self, entry: Entry) -> Option<Zone> {
        Some(match (entry, self) {
            (Entry::Spacer | Entry::ActiveWindow, _) => return None,
            (Entry::Logo | Entry::Workspaces, _) => Zone::Apps,
            (Entry::Weather | Entry::Music | Entry::ClaudeQuota, Self::Float) => Zone::End,
            (Entry::Weather | Entry::Music | Entry::ClaudeQuota, _) => Zone::Info,
            _ => Zone::End,
        })
    }

    /// Whether the items of `zone` are each on a pane of their own.
    fn apart(self, zone: Zone) -> bool {
        match zone {
            Zone::Info => self != Self::Float,
            Zone::Apps => self == Self::Islands,
            Zone::End => false,
        }
    }
}

/// How the apps are set out: the side of each one's cell, the gap between
/// them and the room at both ends.
#[derive(Clone, Copy)]
struct Cells {
    side: f32,
    gap: f32,
    pad: f32,
}

fn cells(ui: &Ui) -> Cells {
    let t = ui.t;
    match Pieces::of(ui.config) {
        None => Cells {
            side: t.bar_tile,
            gap: 2.0,
            pad: t.padding.small,
        },
        Some(Pieces::Islands) => Cells {
            side: t.bar_inner,
            gap: t.spacing.small * 0.75,
            pad: 0.0,
        },
        Some(_) => Cells {
            side: t.bar_tile,
            gap: t.spacing.small * 0.75,
            pad: t.padding.extra_small,
        },
    }
}

/// Where the three zones, `lengths` long, start in `length` from `start`:
/// the second one right after the first or, `centred`, in the very middle,
/// moved only as far as the others need.
fn zone_starts(start: f32, length: f32, lengths: [f32; 3], gap: f32, centred: bool) -> [f32; 3] {
    let [first, middle, last] = lengths;
    let last_at = start + length - last;
    let after = |len: f32| if len > 0.0 { len + gap } else { 0.0 };
    let low = start + after(first);
    if !centred {
        return [start, low, last_at];
    }
    let high = start + length - after(last) - middle;
    let middle_at = (start + (length - middle) / 2.0).min(high).max(low);
    [start, middle_at, last_at]
}

/// One of the panes the items stand on.
fn pane(ui: &mut Ui, r: Rect, radius: f32, style: Pieces) {
    let pal = *ui.pal;
    let radius = radius.min(r.w.min(r.h) / 2.0);
    if style == Pieces::Glass {
        if !ui.p.lens(r, radius) {
            // Dark words need more behind them than light ones.
            let s = pal.surface;
            let dark = 0.2126 * s.r + 0.7152 * s.g + 0.0722 * s.b < 0.5;
            ui.p.rect(r, radius, s.with_alpha(if dark { 0.42 } else { 0.62 }));
        }
        ui.p.outline(r.inset(0.5), radius, 1.0, pal.on_surface.with_alpha(0.26));
    } else {
        ui.p.rect(r, radius, pal.surface.with_alpha(0.92));
        ui.p.outline(r.inset(0.5), radius, 1.0, pal.outline_variant.fade(0.5));
    }
}

/// The bar without a frame: its items on panes over the bare desktop, on any
/// edge of the screen. Only the panes take the mouse; between them it is the
/// desktop's.
fn draw_pieces(ui: &mut Ui, bar: Rect, state: &mut BarState, monitor: isize, style: Pieces) {
    let t = *ui.t;
    let inner = t.bar_inner;
    let along = Along::of(bar);
    let (cross_start, cross_len) = along.cross(bar);
    let margin = (cross_len - inner) / 2.0;
    let cross = cross_start + margin;
    // The panes are the items' background: no other inside them.
    ui.layer = ui.layer.with_alpha(0.0);
    let entries: Vec<Entry> = ui
        .config
        .bar
        .entries
        .iter()
        .filter(|e| e.enabled)
        .filter_map(|e| entry(&e.id))
        .collect();
    let sizes = Sizes::of(ui, &entries, along, monitor);
    let gap = t.spacing.small;
    let cells = cells(ui);
    let pad = t.padding.extra_small;
    let centred = ui.config.bar.centered;
    let zones = if centred {
        [Zone::Info, Zone::Apps, Zone::End]
    } else {
        [Zone::Apps, Zone::Info, Zone::End]
    };
    let spacing = |zone| {
        if style == Pieces::Islands && zone == Zone::Apps {
            cells.gap
        } else {
            gap
        }
    };
    // Each zone's items with their lengths, and the length of it all.
    let measured = |fit: Fit| {
        zones.map(|zone| {
            let items: Vec<(Entry, f32)> = entries
                .iter()
                .filter(|e| style.zone(**e) == Some(zone))
                .filter_map(|e| Some((*e, sizes.length(ui, *e, fit, along)?)))
                .filter(|(_, len)| *len > 0.0)
                .collect();
            let ends = if style.apart(zone) || items.is_empty() {
                0.0
            } else {
                pad * 2.0
            };
            let between = spacing(zone) * items.len().saturating_sub(1) as f32;
            let length = items.iter().map(|(_, len)| len).sum::<f32>() + between + ends;
            (items, length)
        })
    };
    let (start, length) = along.span(bar);
    let (start, available) = (start + margin, length - margin * 2.0);
    let needs = |zones: &[(Vec<(Entry, f32)>, f32); 3]| {
        let shown = zones.iter().filter(|(_, len)| *len > 0.0).count();
        zones.iter().map(|(_, len)| len).sum::<f32>() + gap * shown.saturating_sub(1) as f32
    };
    let levels = Fit::levels(ui.config.bar.workspaces.max_window_icons as usize);
    let (fit, groups) = levels
        .iter()
        .map(|&fit| (fit, measured(fit)))
        .find(|(_, zones)| needs(zones) <= available)
        .unwrap_or_else(|| {
            let fit = levels[levels.len() - 1];
            (fit, measured(fit))
        });
    let lengths = [groups[0].1, groups[1].1, groups[2].1];
    let starts = zone_starts(start, available, lengths, gap, centred);

    let (first_half, second_half) = halves(bar, along);
    let on_pane = |ui: &mut Ui, r: Rect, radius: f32| {
        pane(ui, r, radius, style);
        let scroll = &ui.config.bar.scroll_actions;
        let (volume, brightness) = (scroll.volume, scroll.brightness);
        if let Some(r) = shared(r, first_half).filter(|_| volume) {
            ui.scroll(r, Action::VolumeStep(0));
        }
        if let Some(r) = shared(r, second_half).filter(|_| brightness) {
            ui.scroll(r, Action::BrightnessStep(monitor, 0));
        }
    };
    let radius = t.rounding.large;
    if style == Pieces::Float {
        on_pane(ui, along.rect((start, available), (cross, inner)), radius);
    }
    for ((zone, (items, length)), at) in zones.into_iter().zip(groups).zip(starts) {
        if items.is_empty() {
            continue;
        }
        let mut cross = cross;
        let mut pos = at;
        if !style.apart(zone) {
            pos += pad;
            if style == Pieces::Dock && zone == Zone::Apps {
                // It goes on past the screen's edge, so only the corners on
                // the inside are round; its items stand nearer to the edge.
                let beyond = margin + t.rounding.extra_large;
                let near = matches!(ui.config.bar.side, Side::Left | Side::Top);
                let from = if near { cross - beyond } else { cross };
                cross += margin / 2.0 * if near { -1.0 } else { 1.0 };
                let dock = along.rect((at, length), (from, inner + beyond));
                on_pane(ui, dock, t.rounding.large_increased);
            } else if style != Pieces::Float {
                on_pane(ui, along.rect((at, length), (cross, inner)), radius);
            }
        }
        for (entry, len) in items {
            let rect = along.rect((pos, len), (cross, inner));
            pos += len + spacing(zone);
            // The apps on islands have each a square of its own.
            if style.apart(zone) && entry != Entry::Workspaces {
                let radius = if entry == Entry::Logo {
                    t.rounding.medium
                } else {
                    radius
                };
                on_pane(ui, rect, radius);
            }
            item(ui, entry, rect, state, &sizes, fit, along, monitor);
        }
    }
}

/// What two rectangles have in common, if anything.
fn shared(a: Rect, b: Rect) -> Option<Rect> {
    let (x, y) = (a.x.max(b.x), a.y.max(b.y));
    let (w, h) = (a.right().min(b.right()) - x, a.bottom().min(b.bottom()) - y);
    (w > 0.0 && h > 0.0).then(|| Rect::new(x, y, w, h))
}

/// The corners of the apps' group: squarer than a pill, so the tiles inside
/// read as tiles.
fn group_radius(t: &crate::tokens::Tokens, rect: Rect) -> f32 {
    t.rounding.medium.min(rect.w / 2.0)
}

/// How long the music item is: its cover, words and button along a top or
/// bottom bar; nothing on a side bar or while nothing plays.
fn music_length(ui: &Ui, vertical: bool) -> f32 {
    // Only on a top or bottom bar: a side bar has no room for it.
    if vertical || ui.state.media.is_none() {
        return 0.0;
    }
    // Room for previous, play/pause and next too.
    ui.t.bar_inner * 7.6
}

/// Three little bars dancing to what plays: the sound when it is analysed,
/// otherwise a gentle dance; still while paused.
pub fn equalizer(ui: &mut Ui, eq: Rect, main: Color, playing: bool) {
    const BARS: usize = 3;
    let sound = ui.state.spectrum;
    let clock = ui
        .now
        .duration_since(*EQ_START.get_or_init(Instant::now))
        .as_secs_f32();
    for k in 0..BARS {
        let v = if !playing {
            0.2
        } else if sound.level > 0.01 {
            sound.bands[[6, 28, 60][k]].clamp(0.15, 1.0)
        } else {
            0.35 + 0.3 * (clock * (5.0 + k as f32 * 1.7) + k as f32).sin().abs()
        };
        let bw = eq.w / (BARS as f32 * 1.6);
        let h = eq.h * v;
        let x = eq.x + k as f32 * bw * 1.6;
        ui.p.rect(Rect::new(x, eq.bottom() - h, bw, h), bw / 2.0, main);
    }
}

/// The song playing: its cover (with a little equalizer while it plays),
/// title and artist, play/pause, and its progress as a thin line. A click
/// on it brings the player forward.
fn music(ui: &mut Ui, rect: Rect, along: Along) {
    let Some(track) = ui.state.media.clone() else {
        return;
    };
    let t = *ui.t;
    let pal = *ui.pal;
    let now = ui.now;
    let main = ui.state.cover_color.unwrap_or(pal.primary);
    let progress = track
        .timeline
        .map(|line| line.position_at(now).as_secs_f32() / line.duration.as_secs_f32().max(1.0));
    let side = rect.w.min(rect.h);
    let cover = Rect::new(rect.x, rect.y + (rect.h - side) / 2.0, side, side);
    let radius = side * 0.28;
    let hovered = ui.hovered(rect);
    let art_key = image_key(&format!(
        "barcover:{}:{}",
        track.title,
        track.artwork.as_ref().map_or(0, |a| a.width)
    ));
    let draw_cover = |ui: &mut Ui, r: Rect| match track.artwork.clone() {
        Some(art) => ui.p.image(art_key, &art, r, radius),
        None => {
            ui.p.rect(r, radius, main.with_alpha(0.85));
            ui.p.icon(
                icons::MUSIC_NOTE,
                r.center().0,
                r.center().1,
                r.w * 0.5,
                1.0,
                pal.on_primary,
            );
        }
    };
    if matches!(along, Along::Vertical) {
        return;
    }
    // A soft glass pill under it all; it lights up under the pointer.
    // On a bar without a frame its pane is there already.
    let (lit, round) = match (ui.config.bar.frameless(), hovered) {
        (false, true) => (0.12, rect.h / 2.0),
        (false, false) => (0.06, rect.h / 2.0),
        (true, true) => (0.08, t.rounding.large.min(rect.h / 2.0)),
        (true, false) => (0.0, 0.0),
    };
    ui.p.rect(rect, round, pal.on_surface.with_alpha(lit));
    let art = cover.inset(side * 0.12);
    draw_cover(ui, art);
    // The equalizer beside the cover: the sound when it is analysed,
    // otherwise a gentle dance; still while paused.
    let eq_w = side * 0.32;
    let eq = Rect::new(
        art.right() + side * 0.18,
        rect.y + side * 0.3,
        eq_w,
        side * 0.4,
    );
    equalizer(ui, eq, main, track.playing);
    // The words, then previous, play/pause and next.
    let small = side * 0.78;
    let next = Rect::new(
        rect.right() - small - side * 0.12,
        rect.y + (side - small) / 2.0,
        small,
        small,
    );
    let button = Rect::new(next.x - side, rect.y, side, side);
    let previous = Rect::new(button.x - small, next.y, small, small);
    let text_x = eq.right() + side * 0.22;
    let text_w = (previous.x - text_x - 4.0).max(0.0);
    let two_lines = rect.h >= 30.0;
    if two_lines {
        let line = rect.h * 0.36;
        ui.p.text(
            &track.title,
            Rect::new(text_x, rect.y + rect.h * 0.13, text_w, line),
            TextStyle::new(t.font.small).weight(650.0),
            pal.on_surface,
        );
        ui.p.text(
            &track.artist,
            Rect::new(text_x, rect.y + rect.h * 0.13 + line, text_w, line),
            TextStyle::new(t.font.small * 0.92),
            pal.on_surface_variant,
        );
    } else {
        ui.p.text(
            &format!("{} · {}", track.title, track.artist),
            Rect::new(text_x, rect.y, text_w, rect.h),
            TextStyle::new(t.font.small).weight(600.0),
            pal.on_surface,
        );
    }
    ui.click(
        Rect::new(rect.x, rect.y, previous.x - rect.x, rect.h),
        Action::OpenPlayer,
    );
    // The wheel moves between the apps playing (music, a video in a browser).
    ui.scroll(rect, Action::Media(crate::media::Control::Source(0)));
    // Skipping back and forward, dimmed when the player can't.
    for (r, glyph, can, control) in [
        (
            previous,
            icons::SKIP_PREVIOUS,
            track.previous,
            crate::media::Control::Previous,
        ),
        (
            next,
            icons::SKIP_NEXT,
            track.next,
            crate::media::Control::Next,
        ),
    ] {
        if can && ui.hovered(r) {
            ui.p.circle(
                r.center().0,
                r.center().1,
                r.w * 0.42,
                pal.on_surface.with_alpha(0.1),
            );
        }
        ui.p.icon(
            glyph,
            r.center().0,
            r.center().1,
            r.w * 0.55,
            1.0,
            pal.on_surface.with_alpha(if can { 0.9 } else { 0.3 }),
        );
        if can {
            ui.click(r, Action::Media(control));
        }
    }
    let button_hovered = ui.hovered(button);
    if button_hovered {
        ui.p.circle(
            button.center().0,
            button.center().1,
            side * 0.38,
            pal.on_surface.with_alpha(0.1),
        );
    }
    ui.p.icon(
        if track.playing {
            icons::PAUSE
        } else {
            icons::PLAY_ARROW
        },
        button.center().0,
        button.center().1,
        side * 0.55,
        1.0,
        pal.on_surface,
    );
    if track.toggle {
        ui.click(button, Action::Media(crate::media::Control::PlayPause));
    }
    // The progress, a thin line along the bottom of the pill.
    if let Some(progress) = progress {
        let inset = rect.h / 2.0;
        let y = rect.bottom() - 2.5;
        let w = rect.w - inset * 2.0;
        ui.p.rect(
            Rect::new(rect.x + inset, y, w, 1.5),
            0.75,
            pal.on_surface.with_alpha(0.12),
        );
        ui.p.rect(
            Rect::new(rect.x + inset, y, w * progress.clamp(0.0, 1.0), 1.5),
            0.75,
            main,
        );
    }
}

static EQ_START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();

const QUOTA_LINE: f32 = 3.0;
const QUOTA_SLACK: f32 = 8.0;

fn quota_style(t: &crate::tokens::Tokens) -> TextStyle {
    TextStyle::new(t.font.small * 0.85).weight(700.0).center()
}

fn quota_text_line(t: &crate::tokens::Tokens) -> f32 {
    t.font.small * 1.3
}

fn quota_label(name: &str, percent: &str) -> String {
    format!("{name} {percent}")
}

fn quota_items(t: &crate::tokens::Tokens, vertical: bool, widths: &[f32]) -> Vec<Item> {
    let stacked = quota_text_line(t) * 2.0 + QUOTA_LINE;
    std::iter::once(t.icon.small)
        .chain(
            widths
                .iter()
                .map(|&w| if vertical { stacked } else { w + QUOTA_SLACK }),
        )
        .map(Item::fixed)
        .collect()
}

fn quota_length(t: &crate::tokens::Tokens, vertical: bool, widths: &[f32]) -> f32 {
    if widths.is_empty() {
        return 0.0;
    }
    layout::needed(&quota_items(t, vertical, widths), t.spacing.small) + t.padding.small * 2.0
}

/// Claude Code's plan quota: its icon, then each window's name and percent
/// (`7d 27%` along a top or bottom bar, stacked on a side bar) over a thin
/// line filled as far as the window is used.
fn claude_quota(
    ui: &mut Ui,
    rect: Rect,
    quota: &[(&str, String, f32)],
    widths: &[f32],
    along: Along,
) {
    let t = *ui.t;
    let pal = *ui.pal;
    let (a, _) = accents(ui);
    let vertical = along == Along::Vertical;
    let style = quota_style(&t);
    let line = quota_text_line(&t);
    let (start, length) = along.span(rect);
    let slots = layout::flex(
        &quota_items(&t, vertical, widths),
        start + t.padding.small,
        length - t.padding.small * 2.0,
        t.spacing.small,
        Justify::Start,
    );
    let mut cells = slots
        .into_iter()
        .flatten()
        .map(|slot| along.rect(slot, along.cross(rect)));
    if let Some(icon) = cells.next() {
        let (cx, cy) = icon.center();
        ui.p.icon(icons::TERMINAL, cx, cy, t.icon.small, 1.0, a);
    }
    for (cell, (name, percent, used)) in cells.zip(quota) {
        let words = if vertical {
            vec![
                (name.to_string(), pal.on_surface_variant),
                (percent.clone(), pal.on_surface),
            ]
        } else {
            vec![(quota_label(name, percent), pal.on_surface)]
        };
        let below = line * words.len() as f32;
        let top = cell.center().1 - (below + QUOTA_LINE) / 2.0;
        for (n, (text, colour)) in words.iter().enumerate() {
            let at = Rect::new(cell.x, top + line * n as f32, cell.w, line);
            ui.p.text(text, at, style, *colour);
        }
        let w = if vertical {
            cell.w * 0.6
        } else {
            cell.w - QUOTA_SLACK
        };
        let track = Rect::new(cell.center().0 - w / 2.0, top + below, w, QUOTA_LINE);
        ui.p.rect(track, QUOTA_LINE / 2.0, pal.on_surface.with_alpha(0.12));
        ui.p.rect(
            Rect::new(track.x, track.y, w * used, QUOTA_LINE),
            QUOTA_LINE / 2.0,
            pal.primary,
        );
    }
}

/// The logo, on its own (no background): the image set in `bar.logo`, or
/// Norbanner's, with the corners set in `bar.logo_rounding`. It grows a little under the pointer. Click: the launcher.
fn logo(ui: &mut Ui, rect: Rect) {
    let hovered = ui.hovered(rect);
    ui.click(rect, Action::ToggleLauncher);
    let side = rect.w.min(rect.h) * if hovered { 0.92 } else { 0.82 };
    let image = rect.centered(side, side);
    if let Some((n, logo)) = ui.state.logo.clone() {
        let rounding = if logo.own {
            0.0
        } else {
            ui.config.bar.logo_rounding as f32 / 100.0
        };
        let (i, _) = logo.frame(ui.now);
        if let Some(frame) = logo.frames.get(i) {
            let key = image_key(&logo_key(n, i));
            ui.p.image(key, frame, image, side / 2.0 * rounding);
        }
    } else {
        let (cx, cy) = rect.center();
        let colour = ui.pal.primary;
        ui.p.icon(icons::DEPLOYED_CODE, cx, cy, side * 0.8, 1.0, colour);
    }
}

/// The workspaces holding windows, in order. A new one appears as soon as
/// something opens on it.
fn visible_desktops(apps: &Apps) -> Vec<usize> {
    apps.iter()
        .enumerate()
        .filter(|(_, apps)| !apps.is_empty())
        .map(|(i, _)| i)
        .collect()
}

fn apps_shown(ui: &Ui, apps: &Apps, index: usize, fit: Fit) -> usize {
    if !ui.config.bar.workspaces.show_windows {
        return 0;
    }
    apps.get(index)
        .map_or(0, |apps| apps.len().min(fit.max_tiles))
}

/// The apps that do not fit, each with its desktop.
fn apps_hidden(ui: &Ui, apps: &Apps, fit: Fit) -> Vec<(usize, DesktopApp)> {
    if !ui.config.bar.workspaces.show_windows {
        return Vec::new();
    }
    let rest = |(i, list): (usize, &Vec<DesktopApp>)| {
        let rest = list.iter().skip(fit.max_tiles);
        rest.map(|app| (i, app.clone())).collect::<Vec<_>>()
    };
    apps.iter().enumerate().flat_map(rest).collect()
}

fn item_height(ui: &Ui, apps: &Apps, index: usize, fit: Fit) -> f32 {
    let shown = apps_shown(ui, apps, index, fit) as f32;
    let cells = cells(ui);
    (shown * (cells.side + cells.gap) - cells.gap).max(0.0)
}

fn workspaces_height(ui: &Ui, apps: &Apps, fit: Fit) -> f32 {
    let t = ui.t;
    let pad = cells(ui).pad;
    let groups: Vec<f32> = visible_desktops(apps)
        .iter()
        .map(|&i| item_height(ui, apps, i, fit))
        .filter(|&h| h > 0.0)
        .collect();
    // The app folders and the + after the apps, and the button for those
    // that do not fit.
    let more =
        apps.iter().any(|list| list.len() > fit.max_tiles) && ui.config.bar.workspaces.show_windows;
    let folders = folders_length(ui, more) + tiles_length(ui);
    if groups.is_empty() {
        return folders + pad * 2.0;
    }
    groups.iter().sum::<f32>() + group_gap(t) * groups.len() as f32 + folders + pad * 2.0
}

/// The length the app folders, the + and (with `more`) the button of the
/// hidden apps take along the bar.
fn folders_length(ui: &Ui, more: bool) -> f32 {
    let n = ui.config.bar.folders.len() + 1 + usize::from(more);
    let cells = cells(ui);
    n as f32 * (cells.side + cells.gap) - cells.gap
}

/// What the tiling manager's workspaces take along the bar, with the space
/// after them.
fn tiles_length(ui: &Ui) -> f32 {
    match ui.state.tiles.len() {
        0 => 0.0,
        n => n as f32 * (ui.t.bar_tile + 2.0) - 2.0 + group_gap(ui.t),
    }
}

/// Space between two workspaces' apps, with a divider in it.
fn group_gap(t: &crate::tokens::Tokens) -> f32 {
    t.spacing.medium
}

/// Where the selector starts and how long it is, from its two ends: a
/// square at rest, stretched over the way between them while they differ.
fn stretched(head: f32, tail: f32, side: f32) -> (f32, f32) {
    (head.min(tail), (head - tail).abs() + side)
}

fn workspaces(
    ui: &mut Ui,
    rect: Rect,
    state: &mut BarState,
    apps: &Apps,
    fit: Fit,
    along: Along,
    monitor: isize,
) {
    let t = *ui.t;
    let pal = *ui.pal;
    let (a, b) = accents(ui);
    let scale = ui.config.appearance.anim();
    // Squarer than a pill, so the tiles inside read as tiles.
    ui.p.rect(rect, group_radius(&t, rect), ui.layer);
    if ui.config.bar.scroll_actions.workspaces {
        ui.scroll(rect, Action::StepDesktop(0));
    }
    let current = ui.state.desktops.current;
    let front = ui.state.active.as_ref().map(|w| w.hwnd);
    let style = Pieces::of(ui.config);
    let Cells { side, gap, pad } = cells(ui);
    // On an island of its own every cell is a pane, and the icon in it as
    // large as anywhere else.
    let islands = style == Some(Pieces::Islands);
    let round = if islands {
        t.rounding.medium.min(side / 2.0)
    } else {
        side * 0.24
    };
    let (cx, cy) = rect.center();
    let start = along.span(rect).0;

    // Lay out each workspace's apps, a divider between workspaces.
    let mut tiles: Vec<(usize, Rect, DesktopApp)> = Vec::new();
    let mut pos = start + pad;
    let mut first = true;
    // A tiling manager's workspaces lead, each a numbered square.
    for (i, workspace) in ui.state.tiles.clone().iter().enumerate() {
        let tile = match along {
            Along::Vertical => Rect::new(cx - side / 2.0, pos, side, side),
            Along::Horizontal => Rect::new(pos, cy - side / 2.0, side, side),
        };
        if workspace.focused {
            ui.p.rect(tile, side * 0.24, pal.primary);
        } else if workspace.shown {
            ui.p.rect(tile, side * 0.24, pal.primary.with_alpha(0.22));
        }
        ui.button(tile, side * 0.24, pal.on_surface, Action::TileWorkspace(i));
        ui.p.text(
            &workspace.label,
            tile,
            TextStyle::new(t.font.smaller).weight(700.0).center(),
            if workspace.focused {
                pal.on_primary
            } else {
                pal.on_surface
            },
        );
        pos += side + 2.0;
        first = false;
    }
    if !first {
        pos -= 2.0;
    }
    for i in visible_desktops(apps) {
        let shown = apps_shown(ui, apps, i, fit);
        if shown == 0 {
            continue;
        }
        if !first {
            let apart = group_gap(&t);
            let divider = match along {
                Along::Vertical => {
                    Rect::new(cx - side * 0.3, pos + apart / 2.0 - 0.75, side * 0.6, 1.5)
                }
                Along::Horizontal => {
                    Rect::new(pos + apart / 2.0 - 0.75, cy - side * 0.3, 1.5, side * 0.6)
                }
            };
            if !islands {
                ui.p.rect(divider, 0.75, pal.outline_variant);
            }
            pos += apart;
        }
        first = false;
        for app in apps[i].iter().take(shown).cloned() {
            let tile = match along {
                Along::Vertical => Rect::new(cx - side / 2.0, pos, side, side),
                Along::Horizontal => Rect::new(pos, cy - side / 2.0, side, side),
            };
            tiles.push((i, tile, app));
            pos += side + gap;
        }
        pos -= gap;
    }
    state.hidden = apps_hidden(ui, apps, fit);
    let more = (!state.hidden.is_empty()).then_some(MORE);
    // The app folders and the +, after a divider, then the hidden apps'.
    let mut folder_tiles: Vec<(usize, Rect)> = Vec::new();
    {
        if !first {
            let apart = group_gap(&t);
            let divider = match along {
                Along::Vertical => {
                    Rect::new(cx - side * 0.3, pos + apart / 2.0 - 0.75, side * 0.6, 1.5)
                }
                Along::Horizontal => {
                    Rect::new(pos + apart / 2.0 - 0.75, cy - side * 0.3, 1.5, side * 0.6)
                }
            };
            if !islands {
                ui.p.rect(divider, 0.75, pal.outline_variant);
            }
            pos += apart;
        }
        for k in (0..=ui.config.bar.folders.len()).chain(more) {
            let tile = match along {
                Along::Vertical => Rect::new(cx - side / 2.0, pos, side, side),
                Along::Horizontal => Rect::new(pos, cy - side / 2.0, side, side),
            };
            folder_tiles.push((k, tile));
            pos += side + gap;
        }
    }

    match style {
        Some(style @ Pieces::Islands) => {
            for tile in tiles
                .iter()
                .map(|(_, tile, _)| tile)
                .chain(folder_tiles.iter().map(|(_, tile)| tile))
            {
                pane(ui, *tile, round, style);
            }
        }
        // Every app stands on a light tile.
        Some(Pieces::Glass) => {
            for (_, tile, _) in &tiles {
                ui.p.rect(*tile, round, pal.on_surface.with_alpha(0.12));
            }
        }
        _ => {}
    }

    // The selector slides to the app in front: a soft tinted square with a
    // short accent bar on the island's edge.
    let target = tiles
        .iter()
        .find(|(_, _, app)| front.is_some_and(|hwnd| app.windows.contains(&hwnd)))
        .map(|(_, tile, _)| *tile)
        .or_else(|| {
            // It is one of those with no room: their button.
            let hidden = |hwnd| state.hidden.iter().any(|(_, a)| a.windows.contains(&hwnd));
            let more = folder_tiles.last().filter(|(k, _)| *k == MORE)?;
            front.is_some_and(hidden).then_some(more.1)
        })
        .map(|tile| match along {
            Along::Vertical => tile.y - rect.y,
            Along::Horizontal => tile.x - rect.x,
        });
    match target {
        Some(at) if !state.selector_shown => {
            state.selector.snap(at);
            state.selector_tail.snap(at);
            state.selector_shown = true;
        }
        Some(at) => {
            state
                .selector
                .set(at, Curve::ExpressiveFastSpatial, scale, ui.now);
            state
                .selector_tail
                .set(at, Curve::ExpressiveSlowSpatial, scale, ui.now);
        }
        None => state.selector_shown = false,
    }
    if state.selector_shown {
        let (from, length) = stretched(
            state.selector.value(ui.now),
            state.selector_tail.value(ui.now),
            side,
        );
        let at = start + from;
        let square = match along {
            Along::Vertical => Rect::new(cx - side / 2.0, at, side, length),
            Along::Horizontal => Rect::new(at, cy - side / 2.0, length, side),
        };
        ui.p.rect(square, round, a.with_alpha(0.22));
        let long = if islands { side * 0.36 } else { side * 0.5 };
        let accent = mark(
            ui.config,
            rect,
            along,
            at + length / 2.0,
            long + length - side,
        );
        ui.p.rect_gradient(accent, 1.5, a, b);
    }

    // The numbers show on the bar whose apps the keys open.
    let numbers = ui.state.app_numbers && ui.state.numbers_on.is_none_or(|shown| shown == monitor);
    let mut number = 0;
    for (i, tile, app) in tiles {
        let here = i == current;
        let is_front = front.is_some_and(|hwnd| app.windows.contains(&hwnd));
        if here {
            state.app_tiles.push((tile, app.clone()));
        }
        // A pinned app with no window opens it.
        let action = app.action(i);
        let open = !app.windows.is_empty();
        // An open app stands on a tile of its own; a pinned one does not.
        if open && !is_front && here && style.is_none() {
            ui.p.rect(tile, round, pal.on_surface.with_alpha(0.07));
        }
        let hovered = ui.button(tile, round, pal.on_surface, action);
        let icon = tile
            .centered(t.bar_tile, t.bar_tile)
            .inset(t.bar_tile * if hovered { 0.06 } else { 0.1 });
        // Pinned apps that are not open are dimmed a little, and those on
        // other workspaces more.
        let opacity = match (open, here) {
            _ if hovered => 1.0,
            (true, true) => 1.0,
            (false, _) => 0.65,
            (true, false) => 0.5,
        };
        if let Some(image) = ui.state.icons.get(&app.app_id) {
            ui.p.faded(opacity, |p| {
                p.image_fit(image_key(&app.app_id), &image, icon);
            });
        } else {
            let (tx, ty) = tile.center();
            ui.p.circle(tx, ty, side / 6.0, pal.outline);
        }
        // Open, not in front: a dot where the one in front has its line.
        if open && !is_front {
            let (x, y) = tile.center();
            let middle = match along {
                Along::Vertical => y,
                Along::Horizontal => x,
            };
            let dot = mark(ui.config, rect, along, middle, 5.0);
            ui.p.rect(dot, 1.5, pal.on_surface_variant.with_alpha(opacity * 0.8));
        }
        // How many windows it has, unless the numbers of the keys show.
        if app.windows.len() > 1 && !numbers {
            let before = ui.p.opacity;
            ui.p.opacity = before * if here { 1.0 } else { 0.6 };
            windows_badge(ui, tile, app.windows.len());
            ui.p.opacity = before;
        }
        // The Windows key is held: the number that opens it.
        if here {
            number += 1;
            if numbers && number <= 9 {
                let ink = (pal.inverse_surface, pal.inverse_on_surface);
                corner_badge(ui.p, tile, Corner::Top, &number.to_string(), ink);
            }
        }
    }
    // The folders' own drawing is as large as an app's tile.
    for (_, tile) in &mut folder_tiles {
        *tile = tile.centered(t.bar_tile, t.bar_tile);
    }
    folders(ui, state, &folder_tiles, t.bar_tile, a, along);
}

/// The line or dot, `long` along the bar around `middle`, that tells an app
/// is open. In the frame it is where it has always been; on a bar without
/// one, on the side of the screen's edge.
fn mark(config: &Config, rect: Rect, along: Along, middle: f32, long: f32) -> Rect {
    const THICK: f32 = 3.0;
    let (from, depth) = along.cross(rect);
    let far = config.bar.frameless() && matches!(config.bar.side, Side::Right | Side::Bottom);
    let cross = if far {
        from + depth - 1.5 - THICK
    } else {
        from + 1.5
    };
    along.rect((middle - long / 2.0, long), (cross, THICK))
}

/// What the badge of an app with `windows` windows says.
fn count_label(windows: usize) -> String {
    if windows > 9 {
        "9+".into()
    } else {
        windows.to_string()
    }
}

/// How many windows an app has, on its tile's lower corner.
pub(super) fn windows_badge(ui: &mut Ui, tile: Rect, windows: usize) {
    let ink = (ui.pal.primary, ui.pal.on_primary);
    corner_badge(ui.p, tile, Corner::Bottom, &count_label(windows), ink);
}

/// Which of a tile's right corners a badge sits on.
#[derive(Clone, Copy)]
enum Corner {
    Top,
    Bottom,
}

/// A small pill with a number on a corner of `tile`.
fn corner_badge(
    p: &mut crate::render::Painter,
    tile: Rect,
    corner: Corner,
    text: &str,
    (fill, ink): (Color, Color),
) {
    let h = (tile.h * 0.42).max(11.0);
    let style = TextStyle::new(h * 0.76).weight(700.0).center();
    let w = (p.measure(text, style).0 + h * 0.5).max(h);
    let y = match corner {
        Corner::Top => tile.y - 1.0,
        Corner::Bottom => tile.bottom() - h + 1.0,
    };
    let badge = Rect::new(tile.right() - w + 2.0, y, w, h);
    // A thin shade all around sets it off whatever icon is under it.
    p.rect(
        badge.inset(-1.25),
        h / 2.0 + 1.25,
        crate::modules::clocks::black(0.3),
    );
    p.rect(badge, h / 2.0, fill);
    p.text(text, badge, style, ink);
}

/// The button of the apps there is no room for: an arrow to where their
/// bubble comes out, and how many they are.
fn more_button(ui: &mut Ui, tile: Rect, side: f32, hidden: usize, along: Along) {
    let pal = *ui.pal;
    ui.button(tile, side * 0.24, pal.on_surface, Action::OpenFolder(MORE));
    ui.p.rect(
        tile.inset(side * 0.1),
        side * 0.22,
        pal.surface_container_highest.fade(0.85),
    );
    // Down is the arrow up turned: the font has only that one.
    let (glyph, turn) = match (along, ui.config.bar.side) {
        (Along::Vertical, Side::Right) => (icons::CHEVRON_LEFT, false),
        (Along::Vertical, _) => (icons::CHEVRON_RIGHT, false),
        (Along::Horizontal, side) => (icons::EXPAND_LESS, matches!(side, Side::Top)),
    };
    let (x, y) = tile.center();
    let size = side * 0.62;
    ui.p.rotated(if turn { 180.0 } else { 0.0 }, x, y, |p| {
        p.icon(glyph, x, y, size, 0.0, pal.on_surface);
    });
    windows_badge(ui, tile, hidden);
}

/// The app folders' tiles (up to four of their apps' icons in a square)
/// and the + that makes one.
fn folders(
    ui: &mut Ui,
    state: &mut BarState,
    tiles: &[(usize, Rect)],
    side: f32,
    a: Color,
    along: Along,
) {
    let pal = *ui.pal;
    let count = ui.config.bar.folders.len();
    for &(k, tile) in tiles {
        if k == count {
            state.add_folder = Some(tile);
            ui.button(tile, side * 0.24, pal.on_surface, Action::NewFolder);
            let (x, y) = tile.center();
            ui.p.outline(
                tile.inset(side * 0.14),
                side * 0.2,
                1.2,
                pal.outline.with_alpha(0.6),
            );
            ui.p.icon(
                crate::icons::ADD,
                x,
                y,
                side * 0.5,
                0.0,
                pal.on_surface_variant,
            );
            continue;
        }
        state.folder_tiles.push((tile, k));
        if k == MORE {
            more_button(ui, tile, side, state.hidden.len(), along);
            continue;
        }
        let open = state.folder_open == Some(k) && ui.hovered(tile);
        ui.button(tile, side * 0.24, pal.on_surface, Action::OpenFolder(k));
        let square = tile.inset(side * 0.1);
        ui.p.rect(
            square,
            side * 0.22,
            if open {
                a.with_alpha(0.24)
            } else {
                pal.surface_container_highest.fade(0.85)
            },
        );
        let apps: Vec<String> = ui.config.bar.folders[k]
            .apps
            .iter()
            .take(4)
            .cloned()
            .collect();
        // A little gallery: four places in a square, filled with the first
        // apps' icons.
        let inner = square.inset(side * 0.1);
        let mini = inner.w / 2.0 - 1.0;
        for n in 0..4 {
            let (col, row) = ((n % 2) as f32, (n / 2) as f32);
            let at = Rect::new(
                inner.x + col * (mini + 2.0),
                inner.y + row * (mini + 2.0),
                mini,
                mini,
            );
            let Some(id) = apps.get(n) else {
                // Still empty. A group with no apps at all shows its four
                // places in the accent colour, so it reads as a gallery.
                let (colour, alpha) = if apps.is_empty() {
                    (a, 0.75)
                } else {
                    (pal.on_surface, 0.1)
                };
                ui.p.rect(at.inset(1.0), mini * 0.28, colour.with_alpha(alpha));
                continue;
            };
            if let Some(image) = ui.state.icons.get(id) {
                ui.p.image_fit(image_key(id), &image, at);
            } else {
                let (x, y) = at.center();
                ui.p.circle(x, y, mini / 3.0, pal.outline);
            }
        }
    }
}

/// The active app's name ("Antigravity IDE"), not its window title. Until
/// the name is known, the part of the title after the last " - ", which is
/// where most apps put their own name.
fn app_label(ui: &Ui, active: &crate::state::ActiveWindow) -> String {
    ui.state.icons.name(&active.app_id).unwrap_or_else(|| {
        active
            .title
            .rsplit(" - ")
            .next()
            .unwrap_or(&active.title)
            .trim()
            .to_string()
    })
}

/// What the active-window entry reads: the active app's name, or the
/// configured desktop title on the bare desktop, so the bar is never left
/// empty there.
fn active_label(ui: &Ui) -> String {
    ui.state.active.as_ref().map_or_else(
        || desktop_label(&ui.config.bar.default_title),
        |active| app_label(ui, active),
    )
}

/// The desktop title, trimmed; blank falls back to Norbanner's own name.
fn desktop_label(configured: &str) -> String {
    let title = configured.trim();
    if title.is_empty() {
        norbanner_config::DEFAULT_BAR_TITLE.to_string()
    } else {
        title.to_string()
    }
}

fn active_window(ui: &mut Ui, rect: Rect, along: Along, state: &mut BarState) {
    let active = ui.state.active.clone();
    let t = *ui.t;
    // Just the app's name, reading along the bar in the main colour: plain,
    // so every letter reads (a gradient faded its end into the bar).
    let (a, _) = accents(ui);
    let label = active_label(ui);
    let style = TextStyle::new(t.font.normal).weight(600.0);
    let (text_w, _) = ui.p.measure(&label, style);
    let shown = (text_w + 6.0).min(along.span(rect).1);
    if shown < 20.0 {
        return;
    }
    let line = t.font.normal * 1.5;
    match along {
        Along::Vertical => {
            let (cx, _) = rect.center();
            if let Some(active) = active {
                let over = Rect::new(rect.x, rect.center().1 - shown / 2.0, rect.w, shown);
                ui.click(over, Action::FocusWindow(active.hwnd));
                state.title = Some((over, active.hwnd));
            }
            // In the middle of its room (which is the name's own length,
            // or a whole gap at an end of the bar).
            let cy = rect.center().1;
            let text_rect = Rect::new(cx - shown / 2.0, cy - line / 2.0, shown, line);
            ui.p.rotated(90.0, cx, cy, |p| {
                p.text(&label, text_rect, style, a);
            });
        }
        Along::Horizontal => {
            let (_, cy) = rect.center();
            if let Some(active) = active {
                let over = Rect::new(rect.center().0 - shown / 2.0, rect.y, shown, rect.h);
                ui.click(over, Action::FocusWindow(active.hwnd));
                state.title = Some((over, active.hwnd));
            }
            let cx = rect.center().0;
            let text_rect = Rect::new(cx - shown / 2.0, cy - line / 2.0, shown, line);
            ui.p.text(&label, text_rect, style, a);
        }
    }
}

fn tray(ui: &mut Ui, rect: Rect) {
    let pal = *ui.pal;
    let t = *ui.t;
    let side = rect.w.min(rect.h) * 0.75;
    ui.icon_button(
        rect.centered(side, side),
        icons::EXPAND_LESS,
        t.icon.medium * 0.9,
        0.0,
        None,
        pal.outline,
        Action::ShowTrayBubble,
    );
}

/// The bell of the notification centre, with how many notices are unread.
fn bell(ui: &mut Ui, rect: Rect) {
    let pal = *ui.pal;
    let side = ui.t.bar_inner * 0.72;
    let unread = ui.state.inbox.unread();
    let (colour, fill) = if unread > 0 {
        (accents(ui).0, 1.0)
    } else {
        (pal.on_surface_variant, 0.0)
    };
    let at = rect.centered(side, side);
    ui.icon_button(
        at,
        icons::NOTIFICATIONS,
        ui.t.icon.medium,
        fill,
        None,
        colour,
        Action::ToggleInbox,
    );
    if unread > 0 {
        let ink = (pal.error, pal.on_error);
        let tile = at.centered(side * 0.95, side * 0.95);
        corner_badge(ui.p, tile, Corner::Top, &count_label(unread), ink);
    }
}

fn digit_line(t: &crate::tokens::Tokens) -> f32 {
    t.font.large * 1.12
}

fn clock_height(ui: &Ui, fit: Fit) -> f32 {
    let t = ui.t;
    let c = &ui.config.bar.clock;
    let mut h = t.padding.small * 2.0 + digit_line(t) * 2.0 + t.spacing.extra_small;
    if c.show_icon && !fit.no_weekday {
        h += t.font.small * 1.25;
    }
    if c.show_date {
        h += t.font.normal * 1.4;
    }
    if c.show_seconds {
        h += t.font.normal * 1.2;
    }
    h
}

/// The weight of the bar clock's digits, hours and minutes alike.
const CLOCK_WEIGHT: f32 = 650.0;

enum ClockPiece {
    Text {
        text: String,
        style: TextStyle,
        line: f32,
        colour: Color,
    },
    Dots,
}

fn clock_pieces(ui: &Ui, weekday: bool, along: Along) -> Vec<ClockPiece> {
    let t = ui.t;
    let pal = ui.pal;
    let (hour_colour, _) = accents(ui);
    let c = &ui.config.bar.clock;
    let clock = ui.state.clock;
    let mut pieces = Vec::new();
    if weekday && c.show_icon && matches!(along, Along::Vertical) {
        let day = crate::state::format_date(clock.year, clock.month, clock.day, "ddd")
            .trim_end_matches('.')
            .to_uppercase();
        pieces.push(ClockPiece::Text {
            text: day.chars().take(3).collect(),
            style: TextStyle::new(t.font.small * 0.85).weight(700.0).center(),
            line: t.font.small * 1.25,
            colour: hour_colour,
        });
    }
    if c.show_date {
        pieces.push(ClockPiece::Text {
            text: clock.day.to_string(),
            style: TextStyle::new(t.font.normal).weight(500.0).center(),
            line: t.font.normal * 1.4,
            colour: pal.on_surface_variant,
        });
    }
    let twelve = ui.config.services.use_twelve_hour_clock;
    let size = t.font.large * 1.0;
    pieces.push(ClockPiece::Text {
        text: clock.hour_text(twelve),
        style: TextStyle::new(size).weight(CLOCK_WEIGHT).center(),
        line: digit_line(t),
        colour: hour_colour,
    });
    pieces.push(ClockPiece::Dots);
    pieces.push(ClockPiece::Text {
        text: format!("{:02}", clock.minute),
        style: TextStyle::new(size).weight(CLOCK_WEIGHT).center(),
        line: digit_line(t),
        colour: pal.on_surface,
    });
    if c.show_seconds {
        pieces.push(ClockPiece::Text {
            text: format!("{:02}", clock.second),
            style: TextStyle::new(t.font.normal).center(),
            line: t.font.normal * 1.2,
            colour: pal.on_surface_variant,
        });
    }
    pieces
}

fn clock_piece_length(ui: &mut Ui, piece: &ClockPiece, along: Along) -> f32 {
    let (text, style, line) = match piece {
        ClockPiece::Text {
            text, style, line, ..
        } => (text, *style, *line),
        ClockPiece::Dots => return ui.t.spacing.extra_small,
    };
    let (tw, _) = ui.p.measure(text, style);
    match along {
        Along::Vertical => line,
        Along::Horizontal => tw.max(line) + 8.0,
    }
}

fn clock_length(ui: &mut Ui) -> f32 {
    let pieces = clock_pieces(ui, false, Along::Horizontal);
    let len: f32 = pieces
        .iter()
        .map(|piece| clock_piece_length(ui, piece, Along::Horizontal))
        .sum();
    ui.t.padding.small * 2.0 + len
}

fn clock(ui: &mut Ui, rect: Rect, fit: Fit, along: Along) {
    let t = *ui.t;
    let pal = *ui.pal;
    let (hour_colour, _) = accents(ui);
    let minute_colour = pal.on_surface;
    ui.button(
        rect,
        t.rounding.large,
        pal.on_surface,
        Action::ToggleDashboard,
    );
    let mut pos = along.span(rect).0 + t.padding.small;
    // A piece of the clock, `len` long along the bar.
    let segment = |pos: &mut f32, len: f32| -> Rect {
        let r = match along {
            Along::Vertical => Rect::new(rect.x, *pos, rect.w, len),
            Along::Horizontal => Rect::new(*pos, rect.y, len, rect.h),
        };
        *pos += len;
        r
    };
    let (cx, cy) = rect.center();
    for piece in clock_pieces(ui, !fit.no_weekday, along) {
        let len = clock_piece_length(ui, &piece, along);
        let slot = segment(&mut pos, len);
        match piece {
            ClockPiece::Text {
                text,
                style,
                colour,
                ..
            } => ui.p.text(&text, slot, style, colour),
            ClockPiece::Dots => match along {
                Along::Vertical => {
                    let dot_y = slot.y + slot.h / 2.0;
                    ui.p.circle(cx - 4.0, dot_y, 1.8, hour_colour);
                    ui.p.circle(cx + 4.0, dot_y, 1.8, minute_colour);
                }
                Along::Horizontal => {
                    let dot_x = slot.x + slot.w / 2.0;
                    ui.p.circle(dot_x, cy - 4.0, 1.8, hour_colour);
                    ui.p.circle(dot_x, cy + 4.0, 1.8, minute_colour);
                }
            },
        }
    }
}

/// The time and the date as a bar without a frame shows them lying down, one
/// over the other, each with its style.
fn two_lines(ui: &Ui) -> [(String, TextStyle, Color); 2] {
    let t = ui.t;
    let clock = ui.state.clock;
    let twelve = ui.config.services.use_twelve_hour_clock;
    let mut time = format!("{}:{:02}", clock.hour_text(twelve), clock.minute);
    if ui.config.bar.clock.show_seconds {
        time.push_str(&format!(":{:02}", clock.second));
    }
    if twelve {
        time.push_str(if clock.hour >= 12 { " PM" } else { " AM" });
    }
    let date = crate::state::format_date(clock.year, clock.month, clock.day, "ddd d MMM");
    let time = (
        time,
        TextStyle::new(t.font.normal).weight(CLOCK_WEIGHT).center(),
        ui.pal.on_surface,
    );
    let date = (
        date.replace('.', ""),
        TextStyle::new(t.font.small).weight(500.0).center(),
        ui.pal.on_surface_variant,
    );
    if Pieces::of(ui.config) == Some(Pieces::Islands) {
        [date, time]
    } else {
        [time, date]
    }
}

fn two_line_clock_length(ui: &mut Ui) -> f32 {
    let mut longest: f32 = 0.0;
    for (text, style, _) in two_lines(ui) {
        // As wide whatever the digits, so nothing moves as time goes by.
        let widest: String = text
            .chars()
            .map(|c| if c.is_ascii_digit() { '0' } else { c })
            .collect();
        longest = longest.max(ui.p.measure(&widest, style).0);
    }
    // Slack: text laid out at exactly its width gets ellipsised.
    longest + 6.0 + ui.t.padding.small * 2.0
}

fn two_line_clock(ui: &mut Ui, rect: Rect) {
    let on = ui.pal.on_surface;
    ui.button(rect, ui.t.rounding.medium, on, Action::ToggleDashboard);
    let lines = two_lines(ui);
    let heights = lines.each_ref().map(|(_, style, _)| style.size * 1.3);
    let mut y = rect.center().1 - (heights[0] + heights[1]) / 2.0;
    for ((text, style, colour), h) in lines.into_iter().zip(heights) {
        ui.p.text(&text, Rect::new(rect.x, y, rect.w, h), style, colour);
        y += h;
    }
}

#[derive(Clone, Copy)]
enum Status {
    Lock,
    Audio,
    Microphone,
    KbLayout,
    Network,
    Bluetooth,
    Battery,
}

fn statuses(ui: &Ui) -> Vec<Status> {
    let osd = &ui.config.osd;
    let force_audio = osd.enabled && osd.enable_mixer && osd.volume_icon_opens_mixer;
    let icons = &ui.config.bar.status_icons;
    let mut shown: Vec<Status> = icons
        .iter()
        .filter(|e| e.enabled || (force_audio && e.id == "audio"))
        .filter_map(|e| {
            Some(match e.id.as_str() {
                "lockStatus" if ui.state.caps_lock || ui.state.num_lock => Status::Lock,
                "audio" => Status::Audio,
                "microphone" => Status::Microphone,
                "kbLayout" if ui.state.keyboard.code().is_some() => Status::KbLayout,
                "network" => Status::Network,
                "bluetooth" if ui.state.bluetooth.is_some() => Status::Bluetooth,
                "battery" if ui.state.battery.is_some() => Status::Battery,
                _ => return None,
            })
        })
        .collect();
    // Belt and suspenders: the icon the volume mixer option needs shows even
    // if the saved list has not caught up. In its place when listed but off,
    // otherwise after the lock indicator (or first).
    if force_audio
        && !icons.iter().any(|e| e.id == "audio")
        && !shown.iter().any(|s| matches!(s, Status::Audio))
    {
        let at = shown
            .iter()
            .position(|s| matches!(s, Status::Lock))
            .map_or(0, |i| i + 1);
        shown.insert(at, Status::Audio);
    }
    shown
}

/// Height of one status row; the battery capsule is taller.
fn status_row(t: &crate::tokens::Tokens, status: Status, along: Along, keyboard_w: f32) -> f32 {
    match (status, along) {
        // Standing: the capsule with the percentage under it.
        (Status::Battery, Along::Vertical) => {
            t.icon.small * 1.1 + t.spacing.extra_small + t.font.small * 1.3
        }
        // Lying down: the capsule, its terminal, then the percentage.
        (Status::Battery, Along::Horizontal) => {
            t.icon.small * 1.1 + 3.0 + t.spacing.extra_small * 2.0 + t.font.small * 1.7
        }
        (Status::KbLayout, Along::Horizontal) => {
            t.icon.small.max(keyboard_w + t.padding.small) + t.spacing.small
        }
        _ => t.icon.small + t.spacing.small,
    }
}

fn keyboard_style(t: &crate::tokens::Tokens, code: &str) -> TextStyle {
    let size = if code.len() > 2 {
        t.font.small * 0.95
    } else {
        t.font.smaller
    };
    TextStyle::new(size).weight(700.0).center()
}

fn keyboard_width(ui: &mut Ui) -> f32 {
    let code = ui.state.keyboard.code().unwrap_or_default();
    let (w, _) = ui.p.measure(code, keyboard_style(ui.t, code));
    w
}

fn status_height(ui: &Ui, along: Along, keyboard_w: f32) -> f32 {
    let t = ui.t;
    let shown = statuses(ui);
    // With nothing to show, the group takes no place.
    if shown.is_empty() {
        return 0.0;
    }
    let rows: f32 = shown
        .iter()
        .map(|&s| status_row(t, s, along, keyboard_w))
        .sum();
    rows.max(t.icon.small) + t.padding.medium * 2.0
}

pub fn network_icon(network: Option<Network>) -> char {
    match network {
        Some(Network::Ethernet) => icons::LAN,
        Some(Network::Wifi { bars, .. }) => match bars {
            0 => icons::SIGNAL_WIFI_0_BAR,
            1 => icons::NETWORK_WIFI_1_BAR,
            2 => icons::NETWORK_WIFI_2_BAR,
            3 => icons::NETWORK_WIFI_3_BAR,
            _ => icons::SIGNAL_WIFI_4_BAR,
        },
        Some(Network::Offline) | None => icons::WIFI_OFF,
    }
}

pub fn volume_icon(percent: f32, muted: bool) -> char {
    if muted {
        icons::VOLUME_OFF
    } else if percent >= 0.5 {
        icons::VOLUME_UP
    } else if percent > 0.0 {
        icons::VOLUME_DOWN
    } else {
        icons::VOLUME_MUTE
    }
}

/// A lightning bolt in a unit square, standing.
const BOLT: [(f32, f32); 6] = [
    (0.62, 0.0),
    (0.08, 0.58),
    (0.46, 0.58),
    (0.38, 1.0),
    (0.92, 0.40),
    (0.54, 0.40),
];

/// The battery as a capsule of liquid: standing on a vertical bar, with the
/// percentage under it; lying down on a horizontal one, with the percentage
/// beside it.
fn battery_capsule(ui: &mut Ui, area: Rect, percent: u8, charging: bool, along: Along) {
    let t = *ui.t;
    let pal = *ui.pal;
    let (a, b) = accents(ui);
    let low = percent <= 15 && !charging;
    let (from, to) = if low { (pal.error, pal.error) } else { (b, a) };
    let long = t.icon.small * 1.1;
    let thick = long * 0.58;
    let standing = along == Along::Vertical;
    let (cx, cy) = area.center();
    let (body, nub) = if standing {
        let body = Rect::new(
            cx - thick / 2.0,
            area.y + t.spacing.extra_small,
            thick,
            long,
        );
        let nub = Rect::new(cx - thick * 0.2, body.y - 2.5, thick * 0.4, 3.0);
        (body, nub)
    } else {
        let body = Rect::new(
            area.x + t.spacing.extra_small,
            cy - thick / 2.0,
            long,
            thick,
        );
        let nub = Rect::new(body.right() - 0.5, cy - thick * 0.2, 3.0, thick * 0.4);
        (body, nub)
    };
    // Terminal nub, shell, then the liquid.
    ui.p.rect(nub, 1.5, pal.outline);
    ui.p.rect(body, thick * 0.3, pal.surface_container_highest);
    let inner = body.inset(2.5);
    let fill = f32::from(percent.min(100)) / 100.0;
    let level = if standing { inner.h } else { inner.w } * fill;
    // The charger just plugged in or out: a few seconds of animation.
    let plug = crate::modules::battery::plug_phase(ui.state, ui.now);
    if let Some((plugged, t)) = plug {
        let fade = (1.0 - t).powf(0.6);
        let colour = if plugged { a } else { pal.outline };
        ui.p.glow(
            body,
            thick * 0.3,
            colour.with_alpha(0.55 * fade),
            6.0 + 4.0 * fade,
        );
    }
    if level > 0.5 {
        // Filling up from the bottom, or from the left.
        let liquid = if standing {
            Rect::new(inner.x, inner.bottom() - level, inner.w, level)
        } else {
            Rect::new(inner.x, inner.y, level, inner.h)
        };
        let radius = (inner.w.min(inner.h) * 0.3).min(level / 2.0);
        ui.p.rect_gradient(liquid, radius, from, to);
        // Plugged in: light runs along the liquid, twice.
        if let Some((true, t)) = plug {
            let run = (t * 2.0).fract();
            let clear = Color::rgba(1.0, 1.0, 1.0, 0.0);
            let light = Color::rgba(1.0, 1.0, 1.0, 0.55 * (1.0 - t));
            ui.p.clip(liquid);
            if standing {
                let band = inner.h * 0.35;
                let top = inner.bottom() - run * (inner.h + band);
                ui.p.rect_vgradient(Rect::new(inner.x, top, inner.w, band), 0.0, clear, light);
            } else {
                let band = inner.w * 0.35;
                let left = inner.x - band + run * (inner.w + band);
                ui.p.rect_gradient(Rect::new(left, inner.y, band, inner.h), 0.0, clear, light);
            }
            ui.p.unclip();
        }
    }
    // The bolt: beats in when plugged in, shrinks away when plugged out.
    let bolt = match plug {
        Some((true, t)) => Some(1.0 + 0.3 * (-((t - 0.08) * 14.0).powi(2)).exp()),
        Some((false, t)) => Some((1.0 - t * 3.0).max(0.0)),
        None => charging.then_some(1.0),
    };
    if let Some(scale) = bolt.filter(|s| *s > 0.01) {
        let (lx, ly) = body.center();
        // A small bolt lying along the battery, inside it, as light or dark
        // as what is under it asks.
        let tall = thick * 1.02 * scale;
        let points = BOLT.map(|(x, y)| {
            let (x, y) = ((x - 0.5) * tall * 0.72, (y - 0.5) * tall * 1.25);
            if standing {
                (lx + x, ly + y)
            } else {
                (lx + y, ly - x)
            }
        });
        // Dark on bright liquid, white on dark; where there is little
        // liquid, as the text.
        let light = 0.2126 * (from.r + to.r) + 0.7152 * (from.g + to.g) + 0.0722 * (from.b + to.b);
        let ink = if fill <= 0.5 {
            pal.on_surface
        } else if light > 0.9 {
            Color::rgba(0.06, 0.06, 0.07, 1.0)
        } else {
            Color::rgba(1.0, 1.0, 1.0, 1.0)
        };
        ui.p.shape(&points, ink, ink, None);
    }
    let label = if standing {
        Rect::new(area.x, body.bottom() + 2.0, area.w, t.font.small * 1.3)
    } else {
        let x = nub.right() + t.spacing.extra_small;
        Rect::new(x, area.y, (area.right() - x).max(0.0), area.h)
    };
    ui.p.text(
        &percent.to_string(),
        label,
        TextStyle::new(t.font.small * 0.85).weight(700.0).center(),
        if low { pal.error } else { pal.on_surface },
    );
}

fn status_icons(ui: &mut Ui, rect: Rect, state: &mut BarState, along: Along, keyboard_w: f32) {
    let t = *ui.t;
    let pal = *ui.pal;
    let (a, _) = accents(ui);
    ui.p.rect(rect, t.full, ui.layer);
    let mut pos = along.span(rect).0 + t.padding.medium;
    for status in statuses(ui) {
        let len = status_row(&t, status, along, keyboard_w);
        let (cell, cx, cy) = match along {
            Along::Vertical => (
                Rect::new(rect.x, pos, rect.w, len),
                rect.center().0,
                pos + t.icon.small / 2.0,
            ),
            Along::Horizontal => (
                Rect::new(pos, rect.y, len, rect.h),
                pos + t.icon.small / 2.0,
                rect.center().1,
            ),
        };
        match status {
            Status::Lock => {
                ui.p.icon(icons::KEYBOARD_CAPSLOCK, cx, cy, t.icon.small, 1.0, a);
            }
            Status::Audio => {
                let (percent, muted) = ui
                    .state
                    .volume
                    .map_or((0.0, true), |v| (f32::from(v.percent) / 100.0, v.muted));
                ui.p.icon(volume_icon(percent, muted), cx, cy, t.icon.small, 1.0, a);
                let osd = &ui.config.osd;
                // With the mixer and its option on, the icon opens the mixer;
                // otherwise it mutes as always.
                let action = if osd.enabled && osd.enable_mixer && osd.volume_icon_opens_mixer {
                    Action::OpenVolumeMixer
                } else {
                    Action::ToggleMute
                };
                ui.click(cell, action);
            }
            Status::Microphone => {
                ui.p.icon(icons::MIC, cx, cy, t.icon.small, 1.0, a);
                ui.click(cell, Action::OpenSoundSettings);
            }
            Status::KbLayout => {
                let code = ui.state.keyboard.code().unwrap_or_default();
                let slot = match along {
                    Along::Vertical => cell,
                    Along::Horizontal => {
                        Rect::new(cell.x, cell.y, cell.w - t.spacing.small, cell.h)
                    }
                };
                ui.p.text(code, slot, keyboard_style(&t, code), a);
                // The languages come out beside it.
                state.keyboard = Some(cell);
                ui.click(cell, Action::ToggleKeyboard);
            }
            Status::Network => {
                let online = !matches!(ui.state.network, Some(Network::Offline) | None);
                let colour = if online { a } else { pal.outline };
                let icon = network_icon(ui.state.network);
                ui.p.icon(icon, cx, cy, t.icon.small, 1.0, colour);
                // The Wi-Fi panel comes out beside it.
                state.network = Some(cell);
                ui.click(cell, Action::ToggleWifi);
            }
            Status::Bluetooth => {
                let (icon, colour) = if ui.state.bluetooth == Some(true) {
                    (icons::BLUETOOTH, a)
                } else {
                    (icons::BLUETOOTH_DISABLED, pal.outline)
                };
                ui.p.icon(icon, cx, cy, t.icon.small, 1.0, colour);
                // The Bluetooth panel comes out beside it.
                state.bluetooth = Some(cell);
                ui.click(cell, Action::ToggleBluetooth);
            }
            Status::Battery => {
                if let Some(battery) = ui.state.battery {
                    battery_capsule(ui, cell, battery.percent, battery.charging, along);
                    state.battery = Some(cell);
                    ui.click(cell, Action::ToggleBattery);
                }
            }
        }
        pos += len;
    }
}

/// The user's picture in a gradient ring, brighter under the pointer.
pub fn avatar(
    ui: &mut Ui,
    shape: Rect,
    picture: &norbanner_shell::icons::IconImage,
    (a, b): (Color, Color),
    hovered: bool,
) {
    let side = shape.w;
    ui.p.glow(
        shape,
        side / 2.0,
        a.with_alpha(if hovered { 0.75 } else { 0.2 }),
        if hovered { 12.0 } else { 5.0 },
    );
    ui.p.rect_gradient(shape, side / 2.0, a, b);
    let inner = shape.inset((side * 0.07).max(2.0));
    ui.p.image(
        crate::state::image_key("avatar"),
        picture,
        inner,
        inner.w / 2.0,
    );
}

/// The power button: the user's picture in a ring, or, without
/// one, a dark well with the power symbol drawn in. The pointer over it
/// opens the control centre beside it; a click keeps it open.
pub fn power_button(ui: &mut Ui, rect: Rect) {
    let pal = *ui.pal;
    let (a, b) = accents(ui);
    let hovered = ui.hovered(rect);
    ui.click(rect, Action::ToggleSession);
    let side = rect.w.min(rect.h) * 0.9;
    let shape = rect.centered(side, side);
    let (cx, cy) = shape.center();
    if let Some(picture) = ui.state.avatar.clone() {
        avatar(ui, shape, &picture, (a, b), hovered);
        return;
    }
    // A gradient ring around a dark well; under the pointer the well turns
    // to the error colour, warning that this ends the session.
    let (inner, ink, ink2) = if hovered {
        ui.p.glow(shape, side / 2.0, pal.error, 10.0);
        (pal.error_container, pal.error, pal.error)
    } else {
        (pal.surface_container_high, a, b)
    };
    ui.p.rect_gradient(shape, side / 2.0, a, b);
    ui.p.circle(cx, cy, side / 2.0 - 2.5, inner);
    // The power symbol, drawn: an open ring and a stem through its gap.
    let r = side * 0.24;
    let stroke = (side * 0.075).max(2.0);
    let gap = 0.75;
    ui.p.arc(
        cx,
        cy,
        r,
        gap,
        std::f32::consts::TAU - gap * 2.0,
        stroke,
        ink,
    );
    ui.p.rect(
        Rect::new(cx - stroke / 2.0, cy - r * 1.3, stroke, r * 1.1),
        stroke / 2.0,
        ink2,
    );
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_selector_stretches_between_its_ends() {
        assert_eq!(super::stretched(40.0, 40.0, 30.0), (40.0, 30.0));
        assert_eq!(super::stretched(100.0, 70.0, 30.0), (70.0, 60.0));
        assert_eq!(super::stretched(10.0, 25.0, 30.0), (10.0, 45.0));
    }

    use super::*;

    #[test]
    fn the_desktop_label_uses_the_configured_title() {
        assert_eq!(desktop_label("My PC"), "My PC");
        assert_eq!(desktop_label("  Mi escritorio  "), "Mi escritorio");
        // Blank leaves the bar with Norbanner's own name, never empty.
        assert_eq!(desktop_label(""), norbanner_config::DEFAULT_BAR_TITLE);
        assert_eq!(desktop_label("   "), norbanner_config::DEFAULT_BAR_TITLE);
    }

    #[test]
    fn the_middle_zone_stays_in_the_middle_while_it_fits() {
        // Room on both sides: the very middle.
        assert_eq!(
            zone_starts(10.0, 1000.0, [100.0, 200.0, 300.0], 8.0, true),
            [10.0, 410.0, 710.0]
        );
        // The end is long: moved just clear of it, and the other way round.
        assert_eq!(
            zone_starts(0.0, 1000.0, [100.0, 400.0, 400.0], 8.0, true)[1],
            192.0
        );
        assert_eq!(
            zone_starts(0.0, 1000.0, [400.0, 400.0, 100.0], 8.0, true)[1],
            408.0
        );
        // Nothing at the sides takes no room.
        assert_eq!(
            zone_starts(0.0, 500.0, [0.0, 500.0, 0.0], 8.0, true),
            [0.0, 0.0, 500.0]
        );
    }

    #[test]
    fn nothing_is_left_empty_at_the_start_unless_centred() {
        assert_eq!(
            zone_starts(10.0, 1000.0, [200.0, 100.0, 300.0], 8.0, false),
            [10.0, 218.0, 710.0]
        );
        // With no apps shown the next ones are first.
        assert_eq!(
            zone_starts(10.0, 1000.0, [0.0, 100.0, 300.0], 8.0, false)[1],
            10.0
        );
    }

    #[test]
    fn every_item_has_its_zone_in_the_looks_without_a_frame() {
        use Zone::{Apps, End, Info};
        for style in [Pieces::Islands, Pieces::Glass, Pieces::Dock] {
            assert_eq!(style.zone(Entry::Logo), Some(Apps));
            assert_eq!(style.zone(Entry::Workspaces), Some(Apps));
            assert_eq!(style.zone(Entry::Weather), Some(Info));
            assert_eq!(style.zone(Entry::Clock), Some(End));
            assert_eq!(style.zone(Entry::Spacer), None);
        }
        assert_eq!(Pieces::Float.zone(Entry::Workspaces), Some(Apps));
        assert_eq!(Pieces::Float.zone(Entry::Music), Some(End));
        // Every one the settings know has its drawing.
        for name in norbanner_config::Bar::FRAMELESS {
            let mut config = Config::default();
            config.bar.style = name.into();
            assert!(Pieces::of(&config).is_some(), "{name}");
        }
        assert!(Pieces::of(&Config::default()).is_none());
    }

    #[test]
    fn the_marks_are_on_the_side_of_the_edge_without_a_frame() {
        let rect = Rect::new(100.0, 1028.0, 300.0, 44.0);
        let mut config = Config::default();
        config.bar.side = Side::Bottom;
        let y = |config: &Config| mark(config, rect, Along::Horizontal, 200.0, 5.0).y;
        // In the frame, as always.
        assert_eq!(y(&config), 1029.5);
        config.bar.style = "dock".into();
        assert_eq!(y(&config), 1067.5);
        config.bar.side = Side::Top;
        assert_eq!(y(&config), 1029.5);
    }

    #[test]
    fn many_windows_fit_the_badge() {
        assert_eq!(count_label(2), "2");
        assert_eq!(count_label(9), "9");
        assert_eq!(count_label(23), "9+");
    }

    #[test]
    fn the_axis_follows_the_bar_shape() {
        let tall = Rect::new(0.0, 0.0, 40.0, 800.0);
        let wide = Rect::new(0.0, 0.0, 800.0, 40.0);
        assert!(matches!(Along::of(tall), Along::Vertical));
        assert!(matches!(Along::of(wide), Along::Horizontal));
        assert_eq!(Along::Vertical.span(tall), (0.0, 800.0));
        assert_eq!(Along::Horizontal.span(wide), (0.0, 800.0));
    }

    #[test]
    fn fit_levels_keep_weather_and_reduce_optional_content() {
        let levels = Fit::levels(3);
        assert_eq!(levels.len(), 6);
        assert_eq!(
            (levels[0].max_tiles, levels[0].no_weekday, levels[0].no_tray),
            (3, false, false)
        );
        assert_eq!(
            (levels[1].max_tiles, levels[1].no_weekday, levels[1].no_tray),
            (3, true, false)
        );
        assert_eq!(
            (levels[2].max_tiles, levels[2].no_weekday, levels[2].no_tray),
            (3, true, true)
        );
        assert_eq!(
            levels
                .iter()
                .skip(3)
                .map(|fit| fit.max_tiles)
                .collect::<Vec<_>>(),
            vec![2, 1, 0]
        );
    }

    fn tokens() -> crate::tokens::Tokens {
        crate::tokens::Tokens::new(&norbanner_config::Config::default())
    }

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-3
    }

    #[test]
    fn the_claude_quota_label_is_the_window_then_its_percent() {
        assert_eq!(quota_label("7d", "27%"), "7d 27%");
        assert_eq!(quota_label("5h", "100%"), "5h 100%");
    }

    #[test]
    fn the_claude_quota_takes_no_room_without_a_window() {
        let t = tokens();
        assert_eq!(quota_length(&t, false, &[]), 0.0);
        assert_eq!(quota_length(&t, true, &[]), 0.0);
    }

    #[test]
    fn the_claude_quota_has_its_icon_then_each_window_along_a_top_bar() {
        let t = tokens();
        let (pad, gap) = (t.padding.small, t.spacing.small);
        let one = quota_length(&t, false, &[40.0]);
        assert!(close(
            one,
            pad * 2.0 + t.icon.small + gap + 40.0 + QUOTA_SLACK
        ));
        let two = quota_length(&t, false, &[40.0, 30.0]);
        assert!(close(two, one + gap + 30.0 + QUOTA_SLACK));
    }

    #[test]
    fn the_claude_quota_stacks_each_window_on_a_side_bar() {
        let t = tokens();
        let (pad, gap) = (t.padding.small, t.spacing.small);
        let stacked = quota_text_line(&t) * 2.0 + QUOTA_LINE;
        let one = quota_length(&t, true, &[40.0]);
        assert!(close(one, pad * 2.0 + t.icon.small + gap + stacked));
        assert_eq!(quota_length(&t, true, &[90.0]), one);
        let two = quota_length(&t, true, &[40.0, 90.0]);
        assert!(close(two, one + gap + stacked));
    }

    #[test]
    fn the_claude_quota_pieces_end_where_its_length_does() {
        let t = tokens();
        let pad = t.padding.small;
        for vertical in [false, true] {
            let widths = [42.0, 51.5];
            let length = quota_length(&t, vertical, &widths);
            let slots = layout::flex(
                &quota_items(&t, vertical, &widths),
                10.0 + pad,
                length - pad * 2.0,
                t.spacing.small,
                Justify::Start,
            );
            let ends: Vec<f32> = slots.iter().flatten().map(|(at, len)| at + len).collect();
            assert_eq!(ends.len(), 3);
            assert!(close(ends[2] + pad, 10.0 + length));
        }
    }

    #[test]
    fn a_wide_keyboard_code_widens_its_cell_only_on_a_horizontal_bar() {
        let t = crate::tokens::Tokens::new(&norbanner_config::Config::default());
        let icon_cell = t.icon.small + t.spacing.small;
        let wide = t.icon.small * 2.0;
        assert_eq!(
            status_row(&t, Status::KbLayout, Along::Horizontal, 0.0),
            icon_cell
        );
        assert_eq!(
            status_row(&t, Status::KbLayout, Along::Horizontal, wide),
            wide + t.padding.small + t.spacing.small
        );
        assert_eq!(
            status_row(&t, Status::KbLayout, Along::Vertical, wide),
            icon_cell
        );
    }
}
