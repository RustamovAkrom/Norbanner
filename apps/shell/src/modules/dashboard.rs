//! The drawer at the top of the screen: who is signed in and for how long,
//! a large clock, the month, resource meters, the weather and what is
//! playing, all in one view.
//!
//! ```text
//! ┌─────────────────────────────┬───────────┬─────────┐
//! │ user · uptime               │  weather  │         │
//! ├────────┬────────────────────┼───────────┤  media  │
//! │ clock  │    calendar        │  meters   │         │
//! ├──────────────────────────────────────────────────┤
//! │ shelf: files kept at hand                        │

//! └──────────────────────────────────────────────────┘
//! ```

use crate::{
    actions::Action,
    icons,
    media::Control,
    render::paint::TextStyle,
    state::{self, format_date},
    strings::{text, word},
    ui::{Ctx, Hit, HitKind, Slider, Ui},
};
use norbanner_core::{calendar, geom::Rect};
use std::{
    sync::{Mutex, OnceLock},
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Page {
    #[default]
    Dashboard,
    Media,
    Performance,
    Weather,
    Workspaces,
    Terminal,
}

impl Page {
    pub const ALL: [Self; 6] = [
        Self::Dashboard,
        Self::Media,
        Self::Performance,
        Self::Weather,
        Self::Workspaces,
        Self::Terminal,
    ];

    fn index(self) -> usize {
        match self {
            Self::Dashboard => 0,
            Self::Media => 1,
            Self::Performance => 2,
            Self::Weather => 3,
            Self::Workspaces => 4,
            Self::Terminal => 5,
        }
    }

    fn section(self) -> Section {
        match self {
            Self::Dashboard => Section {
                id: "dashboard",
                title: "tab_dashboard",
                icon: icons::SCHEDULE,
                draw: dashboard_page,
            },
            Self::Media => Section {
                id: "media",
                title: "tab_media",
                icon: icons::MUSIC_NOTE,
                draw: |ui, area, _| media_page(ui, area),
            },
            Self::Performance => Section {
                id: "performance",
                title: "tab_performance",
                icon: icons::MEMORY,
                draw: |ui, area, dash| performance_page(ui, area, dash),
            },
            Self::Weather => Section {
                id: "weather",
                title: "tab_weather",
                icon: icons::WATER_DROP,
                draw: |ui, area, _| weather_tab(ui, area),
            },
            Self::Workspaces => Section {
                id: "workspaces",
                title: "tab_workspaces",
                icon: icons::APPS,
                draw: |ui, area, _| workspaces_page(ui, area),
            },
            Self::Terminal => Section {
                id: "terminal",
                title: "tab_terminal_short",
                icon: icons::TERMINAL,
                draw: |ui, area, _| terminal_page(ui, area),
            },
        }
    }
}

/// A dashboard section's stable identity, localized title, optional icon,
/// and body renderer. Kept separate from Settings persistence so existing
/// configurations and tab navigation remain unchanged in this part.
struct Section {
    id: &'static str,
    title: &'static str,
    icon: char,
    draw: fn(&mut Ui, Rect, &DashState),
}

/// Shared dashboard geometry and motion. Values are logical pixels before
/// the dashboard density scale is applied.
mod theme {
    pub const TAB_INSET: f32 = 3.0;
    pub const TAB_WIDTH_EM: f32 = 6.4;
    pub const TAB_HEIGHT_EM: f32 = 2.05;
    pub const TAB_TRACK_ALPHA: f32 = 0.18;
    pub const TAB_ACTIVE_ALPHA: f32 = 0.34;
    pub const TILE_ALPHA: f32 = 0.42;
    pub const PERFORMANCE_RING_TRACK_ALPHA: f32 = 0.24;
    pub const PERFORMANCE_RING_SWEEP: f32 = 4.72;
    pub const TAB_SLIDE_SECONDS: f32 = 0.28;
    pub const CALENDAR_SLIDE_SECONDS: f32 = 0.26;
    pub const UPTIME_REFRESH: std::time::Duration = std::time::Duration::from_secs(60);
    pub const PROFILE_AVATAR_HEIGHT: f32 = 76.0;
    pub const CALENDAR_WEEKDAY_WIDTH: f32 = 0.72;
    pub const CALENDAR_MUTED_ALPHA: f32 = 0.46;
    pub const CALENDAR_MONTH_HEADER_EM: f32 = 2.0;
    pub const CALENDAR_BUTTON_EM: f32 = 0.9;
    pub const CALENDAR_WEEKDAY_ROW_EM: f32 = 0.8;
    pub const CALENDAR_ROWS: f32 = 6.0;
    pub const TODAY_MARKER_DIAMETER: f32 = 0.92;
    // Caelestia's DefaultSpatial animation token is 500 ms with the
    // expressiveDefaultSpatial cubic-bezier (0.38, 1.21, 0.22, 1).
    pub const PERFORMANCE_TWEEN_SECONDS: f32 = 0.5;
    pub const PERFORMANCE_MEMORY_WARNING: f32 = 0.85;
    pub const PERFORMANCE_STORAGE_WARNING: f32 = 0.9;
    pub const WINDOW_WIDTH: [f32; 6] = [1.0, 0.92, 0.90, 0.90, 0.94, 0.94];
    pub const WINDOW_HEIGHT: [f32; 6] = [1.0, 0.96, 0.95, 0.98, 0.96, 0.94];
}

#[derive(Default)]
pub struct DashState {
    /// Months away from the current one the calendar shows.
    pub month_offset: i32,
    /// The category shown in the dashboard.
    pub page: Page,
    previous_page: Option<Page>,
    page_changed: Option<Instant>,
    calendar_offset_seen: std::cell::Cell<i32>,
    calendar_changed: std::cell::Cell<Option<Instant>>,
    calendar_direction: std::cell::Cell<f32>,
    performance_tween: std::cell::Cell<PerformanceTween>,
}

#[derive(Clone, Copy, Debug, Default)]
struct PerformanceTween {
    from: [Option<f32>; 3],
    target: [Option<f32>; 3],
    started: Option<Instant>,
}

impl PerformanceTween {
    fn values(self, now: Instant) -> [Option<f32>; 3] {
        let Some(started) = self.started else {
            return self.target;
        };
        let progress = (now.saturating_duration_since(started).as_secs_f32()
            / theme::PERFORMANCE_TWEEN_SECONDS)
            .clamp(0.0, 1.0);
        let eased = expressive_default_spatial(progress);
        std::array::from_fn(|i| match (self.from[i], self.target[i]) {
            (Some(from), Some(target)) => Some(from + (target - from) * eased),
            (None, Some(target)) => Some(target * eased),
            (Some(from), None) => Some(from * (1.0 - eased)),
            (None, None) => None,
        })
    }

    fn animating(self, now: Instant) -> bool {
        self.started.is_some_and(|started| {
            now.saturating_duration_since(started)
                < Duration::from_secs_f32(theme::PERFORMANCE_TWEEN_SECONDS)
        })
    }
}

fn expressive_default_spatial(progress: f32) -> f32 {
    fn cubic(t: f32, p1: f32, p2: f32) -> f32 {
        let inverse = 1.0 - t;
        3.0 * inverse * inverse * t * p1 + 3.0 * inverse * t * t * p2 + t * t * t
    }

    // Invert the curve's x component before evaluating y, as CSS/QML's
    // cubic-bezier timing function does.
    let mut low = 0.0;
    let mut high = 1.0;
    for _ in 0..16 {
        let middle = (low + high) * 0.5;
        if cubic(middle, 0.38, 0.22) < progress {
            low = middle;
        } else {
            high = middle;
        }
    }
    cubic((low + high) * 0.5, 1.21, 1.0)
}

impl DashState {
    pub fn select(&mut self, page: Page, now: Instant) {
        if page == self.page {
            return;
        }
        self.previous_page = Some(self.page);
        self.page = page;
        self.page_changed = Some(now);
    }

    pub fn animating(&self, now: Instant) -> bool {
        let page = self.page_changed.is_some_and(|changed| {
            now.saturating_duration_since(changed)
                < std::time::Duration::from_secs_f32(theme::TAB_SLIDE_SECONDS)
        });
        let (progress, _) = self.calendar_transition(now);
        let performance = matches!(self.page, Page::Dashboard | Page::Performance)
            && self.performance_tween.get().animating(now);
        page || progress < 1.0 || performance
    }

    fn performance_values(&self, target: [Option<f32>; 3], now: Instant) -> [Option<f32>; 3] {
        let mut tween = self.performance_tween.get();
        if tween.target != target {
            let current = tween.values(now);
            tween = PerformanceTween {
                from: current,
                target,
                started: Some(now),
            };
            self.performance_tween.set(tween);
        }
        tween.values(now)
    }

    fn transition(&self, now: Instant) -> (f32, f32) {
        let Some(changed) = self.page_changed else {
            return (1.0, 0.0);
        };
        let elapsed = now.saturating_duration_since(changed).as_secs_f32();
        let progress = (elapsed / theme::TAB_SLIDE_SECONDS).clamp(0.0, 1.0);
        // Material's emphasized deceleration, approximated with a smooth
        // cubic curve for this renderer's frame-by-frame animation model.
        let eased = 1.0 - (1.0 - progress).powi(3);
        let from = self.previous_page.unwrap_or(self.page).index() as i32;
        let direction = (self.page.index() as i32 - from).signum() as f32;
        (eased, direction)
    }

    fn calendar_transition(&self, now: Instant) -> (f32, f32) {
        let previous = self.calendar_offset_seen.get();
        if previous != self.month_offset {
            self.calendar_offset_seen.set(self.month_offset);
            self.calendar_direction
                .set((self.month_offset - previous).signum() as f32);
            self.calendar_changed.set(Some(now));
        }
        let Some(changed) = self.calendar_changed.get() else {
            return (1.0, 0.0);
        };
        let progress = (now.saturating_duration_since(changed).as_secs_f32()
            / theme::CALENDAR_SLIDE_SECONDS)
            .clamp(0.0, 1.0);
        (
            1.0 - (1.0 - progress).powi(3),
            self.calendar_direction.get(),
        )
    }
}

/// Card paint for the dashboard's own cards: honours the card style,
/// opacity and rounding chosen in Settings. Shared with the weather summary
/// and shelf so every card on the page matches.
pub(crate) fn card(ui: &mut Ui, rect: Rect, radius: f32) {
    let d = &ui.config.dashboard;
    let pal = *ui.pal;
    let radius = (radius * d.rounding).clamp(0.0, rect.w.min(rect.h) / 2.0);
    let opacity = d.opacity.clamp(0.4, 1.0);
    let base = ui.layer;
    match d.card_style.as_str() {
        "glass" => {
            // The GPU lens paints at the painter's opacity, so the card's
            // transparency scales the whole pane.
            let before = ui.p.opacity;
            ui.p.opacity = before * opacity;
            let drawn = ui.p.lens_with_blur(rect, radius, d.blur);
            ui.p.opacity = before;
            if drawn {
                return;
            }
            // The live GPU lens is unavailable (a moving wallpaper): fall
            // back to a lighter translucent pane with a lit rim.
            ui.p.glow(
                Rect::new(rect.x + 4.0, rect.y + 8.0, rect.w - 8.0, rect.h),
                radius,
                norbanner_theme::Color::rgba(0.0, 0.0, 0.0, 0.20),
                12.0,
            );
            ui.p.rect(
                rect,
                radius,
                base.with_alpha((base.a * 0.62 * opacity).clamp(0.0, 1.0)),
            );
            ui.p.rect(
                rect,
                radius,
                pal.surface.with_alpha((0.22 * opacity).clamp(0.0, 1.0)),
            );
            ui.p.outline(
                rect.inset(0.5),
                radius,
                1.0,
                pal.on_surface.with_alpha(0.12),
            );
        }
        "outline" => {
            ui.p.rect(
                rect,
                radius,
                base.with_alpha((base.a * 0.30 * opacity).clamp(0.0, 1.0)),
            );
            ui.p.outline(
                rect.inset(0.5),
                radius,
                1.2,
                pal.outline_variant.with_alpha(0.42),
            );
            ui.p.line(
                (rect.x + radius, rect.y + 1.0),
                (rect.right() - radius, rect.y + 1.0),
                1.0,
                pal.on_surface.with_alpha(0.10),
            );
        }
        "elevated" => {
            ui.p.glow(
                Rect::new(rect.x + 2.0, rect.y + 5.0, rect.w - 4.0, rect.h - 2.0),
                radius,
                norbanner_theme::Color::rgba(0.0, 0.0, 0.0, 0.26),
                14.0,
            );
            ui.p.rect(
                rect,
                radius,
                base.with_alpha((base.a * opacity).clamp(0.0, 1.0)),
            );
            ui.p.rect(rect, radius, pal.on_surface.with_alpha(0.03 * opacity));
            ui.p.outline(
                rect.inset(0.5),
                radius,
                1.0,
                pal.on_surface.with_alpha(0.09),
            );
        }
        _ => {
            ui.p.rect(
                rect,
                radius,
                base.with_alpha((base.a * opacity).clamp(0.0, 1.0)),
            );
            if (opacity - 1.0).abs() > 0.001 {
                ui.p.outline(
                    rect.inset(0.5),
                    radius,
                    1.0,
                    pal.on_surface.with_alpha(0.07),
                );
            }
        }
    }
}

#[derive(Clone, Copy)]
struct Layout {
    user_h: f32,
    row_h: f32,
    date_w: f32,
    calendar_w: f32,
    resources_w: f32,
    media_w: f32,
    footer_h: f32,
    bongo_h: f32,
    gap: f32,
    show_weather: bool,
    show_profile: bool,
    show_clock: bool,
    show_calendar: bool,
    show_resources: bool,
    show_media: bool,
    show_shelf: bool,
    show_bongo: bool,
    bongo_in_media: bool,
    empty: bool,
}

fn layout(ui: &Ctx) -> Layout {
    let t = ui.t;
    let d = &ui.config.dashboard;
    let w = &d.widgets;
    let cell = t.font.normal * 2.2;
    let style_compact = d.layout_style == "compact";
    // Responsive: once the dashboard's density is shrunk on a small screen,
    // tighten the gaps and footer instead of letting cards crowd each other.
    let auto_compact = d.responsive && t.font.normal < 13.5;
    let compact = style_compact || auto_compact;
    let gap = t.spacing.medium
        * d.spacing.clamp(0.6, 1.6)
        * if style_compact {
            0.68
        } else if auto_compact {
            0.82
        } else {
            1.0
        };
    // Base the compact clock column on the widest abbreviated weekday in
    // the user's locale, so even long native abbreviations fit cleanly.
    static WEEKDAY_ABBREVIATION_CHARS: OnceLock<usize> = OnceLock::new();
    let weekday_chars = *WEEKDAY_ABBREVIATION_CHARS.get_or_init(|| {
        (0..7)
            .map(|day| format_date(2023, 1, day + 1, "ddd").chars().count())
            .max()
            .unwrap_or(2)
    }) as f32;
    let date_w = t
        .dash_date_width
        .max(weekday_chars * t.font.normal * theme::CALENDAR_WEEKDAY_WIDTH + t.padding.large * 2.0);
    // The cover style wants room: the song takes more width and the
    // meters slim down to make it.
    let front = d.media_style != "classic";
    let media_w = t.dash_media_width
        * if front { 1.12 } else { 1.0 }
        * d.media_scale.clamp(0.75, 1.5)
        * if d.layout_style == "showcase" {
            1.35
        } else {
            1.0
        }
        * if compact { 0.94 } else { 1.0 };
    // Respect the configured placement. If the media widget is hidden,
    // fall back to the footer so an enabled mascot never disappears.
    // Keep BongoCat inside the dashboard player. The footer is reserved for
    // Shelf; this also migrates users whose older config still says "footer".
    let bongo_in_media = w.bongo && w.media;
    let show_bongo = w.bongo && !bongo_in_media;
    let shelf_h = t.font.normal * 4.4 * if compact { 0.88 } else { 1.0 };
    // Give the mascot enough visual weight to balance the music card while
    // keeping its size user-adjustable and responsive to compact layouts.
    let bongo_h =
        t.font.normal * 5.0 * d.bongo_scale.clamp(0.6, 1.8) * if compact { 0.88 } else { 1.0 };
    let footer_h = if w.shelf { shelf_h } else { 0.0 }.max(if show_bongo { bongo_h } else { 0.0 });
    let empty = !(w.weather
        || w.profile
        || w.clock
        || w.calendar
        || w.resources
        || w.media
        || w.bongo
        || w.shelf);
    Layout {
        user_h: theme::PROFILE_AVATAR_HEIGHT * if compact { 0.86 } else { 1.0 }
            + t.padding.large * 2.0,
        row_h: cell * 7.0 * if compact { 0.9 } else { 1.0 }
            + t.font.large * 2.0
            + t.padding.large * 2.0,
        date_w,
        calendar_w: (cell * 7.0 + t.padding.large * 2.0) * d.calendar_scale.clamp(0.75, 1.4) * 1.12,
        resources_w: t.font.normal * 7.6 + t.padding.large * 2.0,
        media_w,
        footer_h,
        bongo_h,
        gap,
        show_weather: w.weather,
        show_profile: w.profile,
        show_clock: w.clock,
        show_calendar: w.calendar,
        show_resources: w.resources,
        show_media: w.media,
        show_shelf: w.shelf,
        show_bongo,
        bongo_in_media,
        empty,
    }
}

/// The drawer's natural size.
pub fn size(ui: &Ctx) -> (f32, f32) {
    let t = ui.t;
    let l = layout(ui);
    let gap = l.gap;
    let top = l.show_weather || l.show_profile;
    let row = l.show_clock || l.show_calendar || l.show_resources;
    let mut main_w = 0.0_f32;
    if row {
        let mut n = 0usize;
        let mut sum = 0.0;
        if l.show_clock {
            sum += l.date_w;
            n += 1;
        }
        if l.show_calendar {
            sum += l.calendar_w;
            n += 1;
        }
        if l.show_resources {
            sum += l.resources_w;
            n += 1;
        }
        main_w = main_w.max(sum + gap * n.saturating_sub(1) as f32);
    }
    if top {
        let mut n = 0usize;
        let mut sum = 0.0;
        if l.show_weather {
            sum += t.font.normal * 10.0;
            n += 1;
        }
        if l.show_profile {
            sum += t.font.normal * 13.0;
            n += 1;
        }
        main_w = main_w.max(sum + gap * n.saturating_sub(1) as f32);
    }
    let mut w = main_w;
    if l.show_media {
        w += if main_w > 0.0 {
            gap + l.media_w
        } else {
            l.media_w
        };
    }
    if w <= 0.0 {
        w = t.dash_media_width * 0.85;
    }
    let mut body_h = (if top { l.user_h } else { 0.0 })
        + (if top && row { gap } else { 0.0 })
        + (if row { l.row_h } else { 0.0 });
    if body_h <= 0.0 && l.show_media {
        body_h = l.row_h;
    }
    let footer = if l.footer_h > 0.0 {
        gap + l.footer_h
    } else {
        0.0
    };
    let head = tabs_height(t);
    let mut h = body_h + footer + head + gap + t.padding.large * 2.0;
    if l.empty {
        w = t.dash_media_width;
        h = t.font.normal * 8.0 + head + gap + t.padding.large * 2.0;
    }
    (w + t.padding.large * 2.0, h)
}

/// The drawer's current size, interpolated between the old and new section
/// so the outer window follows the content transition without a jump.
pub fn animated_size(ui: &Ctx, dash: &DashState, now: Instant) -> (f32, f32) {
    let current = size(ui);
    let Some(previous) = dash.previous_page else {
        return current;
    };
    if !ui.config.dashboard.animations {
        return size_for_page(ui, dash.page);
    }
    let (progress, _) = dash.transition(now);
    let base = size_for_page(ui, previous);
    let target = size_for_page(ui, dash.page);
    (
        base.0 + (target.0 - base.0) * progress,
        base.1 + (target.1 - base.1) * progress,
    )
}

fn size_for_page(ui: &Ctx, page: Page) -> (f32, f32) {
    let (w, h) = size(ui);
    let i = page.index();
    (w * theme::WINDOW_WIDTH[i], h * theme::WINDOW_HEIGHT[i])
}

pub fn draw(ui: &mut Ui, rect: Rect, dash: &DashState) {
    let t = *ui.t;
    let gap = t.spacing.medium;
    let area = rect.inset(t.padding.large);
    let pages = visible_pages(ui.config);
    let active = if pages.contains(&dash.page) {
        dash.page
    } else {
        pages.first().copied().unwrap_or(Page::Dashboard)
    };
    let tabs_w = tabs_width_for(&t, pages.len().max(1), area.w);
    tabs(
        ui,
        (area.x + (area.w - tabs_w) / 2.0, area.y),
        area.w,
        dash,
        &pages,
        active,
    );
    let head = tabs_height(&t);
    let body = Rect::new(area.x, area.y + head + gap, area.w, area.h - head - gap);
    let (progress, direction) = if ui.config.dashboard.animations {
        dash.transition(ui.now)
    } else {
        (1.0, 0.0)
    };
    let before = ui.p.opacity;
    ui.p.opacity *= progress;
    let body = Rect::new(
        body.x + direction * (1.0 - progress) * t.spacing.large_increased,
        body.y,
        body.w,
        body.h,
    );
    (active.section().draw)(ui, body, dash);
    ui.p.opacity = before;
}

/// Height of the tab switch.
fn tabs_height(t: &crate::tokens::Tokens) -> f32 {
    t.font.normal * theme::TAB_HEIGHT_EM
}

/// Width of one tab of the switch.
fn tab_width(t: &crate::tokens::Tokens, available_w: f32, count: usize) -> f32 {
    let preferred = t.font.normal * theme::TAB_WIDTH_EM;
    let per_tab = ((available_w - theme::TAB_INSET * 2.0) / count.max(1) as f32).max(t.icon.small);
    preferred.min(per_tab)
}

fn tabs_width_for(t: &crate::tokens::Tokens, count: usize, available_w: f32) -> f32 {
    tab_width(t, available_w, count) * count as f32 + theme::TAB_INSET * 2.0
}

fn visible_pages(config: &norbanner_config::Config) -> Vec<Page> {
    let pages = Page::ALL
        .into_iter()
        .filter(|page| {
            config
                .dashboard
                .sections
                .iter()
                .any(|id| id == page.section().id)
        })
        .collect::<Vec<_>>();
    if pages.is_empty() {
        vec![Page::Dashboard]
    } else {
        pages
    }
}

/// The category switch: the open page is filled and the rest are a click away.
fn tabs(
    ui: &mut Ui,
    at: (f32, f32),
    available_w: f32,
    dash: &DashState,
    pages: &[Page],
    active: Page,
) {
    let t = *ui.t;
    let pal = *ui.pal;
    let tab_w = tab_width(&t, available_w, pages.len().max(1));
    let track = Rect::new(
        at.0,
        at.1,
        tabs_width_for(&t, pages.len().max(1), available_w),
        tabs_height(&t),
    );
    ui.p.rect(
        track,
        track.h / 2.0,
        pal.surface_container_high
            .with_alpha(theme::TAB_TRACK_ALPHA),
    );
    let selected = pages.iter().position(|page| *page == active).unwrap_or(0);
    let pill_index = if !ui.config.dashboard.animations {
        selected as f32
    } else {
        dash.previous_page
            .and_then(|previous| pages.iter().position(|page| *page == previous))
            .map_or(selected as f32, |from| {
                let (progress, _) = dash.transition(ui.now);
                from as f32 + (selected as f32 - from as f32) * progress
            })
    };
    let pill = Rect::new(
        track.x + theme::TAB_INSET + tab_w * pill_index,
        track.y + theme::TAB_INSET,
        tab_w,
        track.h - theme::TAB_INSET * 2.0,
    );
    ui.p.rect(
        pill,
        pill.h / 2.0,
        pal.primary_container.with_alpha(theme::TAB_ACTIVE_ALPHA),
    );
    for (i, page) in pages.iter().copied().enumerate() {
        let pill = Rect::new(
            track.x + theme::TAB_INSET + tab_w * i as f32,
            track.y + theme::TAB_INSET,
            tab_w,
            track.h - theme::TAB_INSET * 2.0,
        );
        let section = page.section();
        let open = page == active;
        ui.hits.push(Hit {
            rect: pill,
            kind: HitKind::Tab(page),
        });
        if !open {
            ui.button(
                pill,
                pill.h / 2.0,
                pal.on_surface,
                Action::DashboardPage(page),
            );
        }
        if open {
            ui.click(pill, Action::DashboardPage(page));
        }
        let label = word(section.title);
        let mut style = TextStyle::new(t.font.normal * 0.92).weight(600.0);
        let icon_w = t.icon.small;
        let gap = t.spacing.small;
        let text_room = (pill.w - t.padding.small * 2.0 - icon_w - gap).max(1.0);
        let (measured_w, _) = ui.p.measure(label, style);
        if measured_w > text_room {
            style.size *= (text_room / measured_w).clamp(0.72, 1.0);
        }
        let (label_w, _) = ui.p.measure(label, style);
        // Whole points and one over: a box of exactly the measured width can
        // round down and cut the last letters off.
        let group_w = icon_w + gap + (label_w.ceil() + 1.0).min(text_room + 1.0);
        let left = pill.center().0 - group_w / 2.0;
        let ink = if open {
            pal.primary
        } else {
            pal.on_surface_variant
        };
        ui.p.icon(
            section.icon,
            left + icon_w / 2.0,
            pill.center().1,
            icon_w,
            0.0,
            ink,
        );
        ui.p.text(
            label,
            Rect::new(
                left + icon_w + gap,
                pill.y,
                (group_w - icon_w - gap).max(1.0),
                pill.h,
            ),
            style,
            ink,
        );
    }
}

/// The weather category: a refresh button over the weather page.
fn weather_tab(ui: &mut Ui, area: Rect) {
    let t = *ui.t;
    let pal = *ui.pal;
    let gap = t.spacing.medium;
    let head = t.font.normal * 2.6;
    ui.icon_button(
        Rect::new(area.x, area.y, head, head),
        icons::CHEVRON_LEFT,
        t.icon.medium,
        0.0,
        Some(pal.surface_container_high),
        pal.on_surface_variant,
        Action::DashboardPage(Page::Dashboard),
    );
    ui.icon_button(
        Rect::new(area.right() - head, area.y, head, head),
        icons::CACHED,
        t.icon.medium,
        0.0,
        Some(
            pal.surface_container_high
                .with_alpha(theme::TAB_TRACK_ALPHA),
        ),
        pal.on_surface_variant,
        Action::RefreshWeather,
    );
    ui.p.text(
        word("tab_weather"),
        Rect::new(
            area.x + head + gap,
            area.y,
            area.w - head * 2.0 - gap * 2.0,
            head,
        ),
        TextStyle::new(t.font.large).weight(600.0),
        pal.on_surface,
    );
    let body = Rect::new(area.x, area.y + head + gap, area.w, area.h - head - gap);
    super::weather::page(ui, body);
}

fn terminal_page(ui: &mut Ui, area: Rect) {
    let t = *ui.t;
    let pal = *ui.pal;
    let shells = [
        ("terminal_windows", "terminal_windows_hint", "wt.exe"),
        (
            "terminal_powershell",
            "terminal_powershell_hint",
            "powershell.exe",
        ),
        ("terminal_cmd", "terminal_cmd_hint", "cmd.exe"),
    ];
    let title_h = t.font.large * 1.6;
    ui.p.text(
        word("terminal_hint"),
        Rect::new(area.x + t.padding.small, area.y, area.w, title_h),
        TextStyle::new(t.font.normal).weight(650.0),
        pal.on_surface_variant,
    );
    let gap = t.spacing.medium;
    let top = area.y + title_h + gap;
    let tile_w = ((area.w - gap * 2.0) / 3.0).max(1.0);
    let tile_h = (area.bottom() - top).max(1.0);
    for (i, (name, hint, command)) in shells.into_iter().enumerate() {
        let tile = Rect::new(area.x + i as f32 * (tile_w + gap), top, tile_w, tile_h);
        card(ui, tile, t.rounding.extra_large);
        ui.button(
            tile,
            t.rounding.extra_large,
            pal.on_surface,
            Action::Launch(command.into()),
        );
        let inner = tile.inset(t.padding.large);
        let badge = (t.font.normal * 3.4).min(inner.h * 0.4);
        let (cx, cy) = (inner.x + badge / 2.0, inner.y + badge / 2.0);
        let (fill, ink) = if i == 0 {
            (pal.primary, pal.on_primary)
        } else {
            (pal.surface_container_highest, pal.on_surface)
        };
        ui.p.circle(cx, cy, badge / 2.0, fill);
        ui.p.icon(icons::TERMINAL, cx, cy, badge * 0.5, 0.0, ink);
        ui.p.icon(
            icons::OPEN_IN_NEW,
            inner.right() - t.icon.small / 2.0,
            cy,
            t.icon.small,
            0.0,
            pal.on_surface_variant,
        );
        // The name and what it is, standing on the tile's foot.
        let hint_h = t.font.smaller * 3.0;
        let name_h = t.font.normal * 1.7;
        let hint_y = inner.bottom() - hint_h;
        ui.p.text(
            word(name),
            Rect::new(inner.x, hint_y - name_h, inner.w, name_h),
            TextStyle::new(t.font.normal * 1.12).weight(700.0),
            pal.on_surface,
        );
        ui.p.text(
            word(hint),
            Rect::new(inner.x, hint_y, inner.w, hint_h),
            TextStyle::new(t.font.smaller).wrap(),
            pal.on_surface_variant,
        );
    }
}

/// Keep the weather summary proportional without allowing an inverted
/// clamp range when the dashboard is compressed by DPI or user scaling.
fn weather_summary_width(main_width: f32, date_width: f32) -> f32 {
    let maximum = (main_width * 0.42).max(1.0);
    let minimum = (date_width * 1.15).min(maximum);
    (main_width * 0.36).clamp(minimum, maximum)
}

fn dashboard_page(ui: &mut Ui, area: Rect, dash: &DashState) {
    let t = *ui.t;
    let l = layout(&ui.ctx());
    let gap = l.gap;
    if l.empty {
        card(ui, area, t.rounding.extra_large);
        ui.p.text(
            word("dashboard_empty"),
            area,
            TextStyle::new(t.font.normal).center().wrap(),
            ui.pal.on_surface_variant,
        );
        return;
    }
    // The footer holds the shelf and, beside or instead of it, the bongo cat.
    let body = if l.footer_h > 0.0 {
        let footer = Rect::new(area.x, area.bottom() - l.footer_h, area.w, l.footer_h);
        let bongo_tile_w = if l.show_bongo {
            let inner_h = (l.footer_h - t.padding.small * 2.0).max(1.0);
            (inner_h * super::bongo::ASPECT + t.padding.small * 2.0).min(area.w * 0.45)
        } else {
            0.0
        };
        let shelf_w = if l.show_shelf {
            (footer.w
                - if l.show_bongo {
                    bongo_tile_w + gap
                } else {
                    0.0
                })
            .max(1.0)
        } else {
            0.0
        };
        if l.show_shelf {
            super::shelf::draw(ui, Rect::new(footer.x, footer.y, shelf_w, footer.h));
        }
        if l.show_bongo {
            // The cat's tile sits at the right edge of the footer, beside the
            // shelf when it is shown and on its own when it is not.
            let tile = Rect::new(
                footer.right() - bongo_tile_w,
                footer.y,
                bongo_tile_w,
                footer.h,
            );
            card(ui, tile, t.rounding.extra_large.min(footer.h / 2.0));
            let inner_h = (l.footer_h - t.padding.small * 2.0).max(1.0);
            let bh = l.bongo_h.min(inner_h).max(1.0);
            let bw = bh * super::bongo::ASPECT;
            let image = Rect::new(
                tile.center().0 - bw / 2.0,
                tile.center().1 - bh / 2.0,
                bw,
                bh,
            );
            let avatar_path = ui.config.dashboard.bongo_avatar.clone();
            super::bongo::draw(ui, image, bongo_anim(ui), &avatar_path);
        }
        Rect::new(area.x, area.y, area.w, (area.h - l.footer_h - gap).max(1.0))
    } else {
        area
    };

    let left_media = ui.config.dashboard.media_position == "left";
    // Keep the player column proportional to the real dashboard width.
    // Fixed theme widths otherwise squeeze the calendar/resources on narrow
    // drawers and make the media card clip its artwork and controls.
    let media_w = l.media_w.min((body.w * 0.38).max(1.0));
    let media = l.show_media.then(|| {
        if left_media {
            Rect::new(body.x, body.y, media_w, body.h)
        } else {
            Rect::new(body.right() - media_w, body.y, media_w, body.h)
        }
    });
    let (main_x, main_w) = match media {
        Some(media) if left_media => {
            let x = media.right() + gap;
            (x, (body.right() - x).max(1.0))
        }
        Some(media) => (body.x, (media.x - gap - body.x).max(1.0)),
        None => (body.x, body.w),
    };

    let top = l.show_weather || l.show_profile;
    if top {
        let h = l.user_h.min(body.h).max(1.0);
        let mut weather_rect = None;
        let mut user_rect = None;
        match (l.show_weather, l.show_profile) {
            (true, true) => {
                // The reference puts a small weather summary beside the
                // profile instead of stretching one profile card across.
                let weather_w = weather_summary_width(main_w, l.date_w);
                weather_rect = Some(Rect::new(main_x, body.y, weather_w, h));
                user_rect = Some(Rect::new(
                    main_x + weather_w + gap,
                    body.y,
                    (main_w - weather_w - gap).max(1.0),
                    h,
                ));
            }
            (true, false) => {
                weather_rect = Some(Rect::new(main_x, body.y, main_w, h));
            }
            (false, true) => {
                user_rect = Some(Rect::new(main_x, body.y, main_w, h));
            }
            (false, false) => {}
        }
        // The compact tile is a navigation affordance; the full report lives on Weather.
        if let Some(weather) = weather_rect {
            super::weather::summary(ui, weather);
            ui.click(weather, Action::DashboardPage(Page::Weather));
        }
        if let Some(user) = user_rect {
            user_card(ui, user);
        }
    }

    let row = l.show_clock || l.show_calendar || l.show_resources;
    if row {
        let row_y = if top { body.y + l.user_h + gap } else { body.y };
        let row_h = (body.bottom() - row_y).max(1.0);
        let visible = [l.show_clock, l.show_calendar, l.show_resources];
        let count = visible.iter().filter(|on| **on).count();
        let natural = [
            if l.show_clock { l.date_w } else { 0.0 },
            if l.show_calendar { l.calendar_w } else { 0.0 },
            if l.show_resources { l.resources_w } else { 0.0 },
        ];
        let used = natural.iter().sum::<f32>() + gap * count.saturating_sub(1) as f32;
        let extra = (main_w - used).max(0.0);
        let mut widths = natural;
        // Give the calendar first claim on spare dashboard width. Resource
        // meters stay compact so the month grid remains the primary surface.
        if l.show_calendar {
            widths[1] += extra;
        } else if l.show_resources {
            widths[2] += extra;
        } else if l.show_clock {
            widths[0] += extra;
        }
        let mut x = main_x;
        for i in 0..3 {
            if !visible[i] {
                continue;
            }
            let rect = Rect::new(x, row_y, widths[i].max(1.0), row_h);
            x += widths[i] + gap;
            match i {
                0 => date_card(ui, rect),
                1 => calendar_card(ui, rect, dash),
                _ => {
                    // Keep dashboard telemetry compact; Performance owns the rest.
                    short_resources(ui, rect, dash);
                    ui.click(rect, Action::DashboardPage(Page::Performance));
                }
            }
        }
    }

    if let Some(media) = media {
        // The music card opens the dedicated player when its controls are not hit.
        dashboard_media(ui, media, l.bongo_in_media);
    }
}

fn bongo_anim(ui: &Ui) -> bool {
    ui.config.dashboard.animations && ui.config.dashboard.bongo_animation
}

/// Draw the circular, audio-reactive spectrum around album artwork.
/// The artwork remains the visual anchor; there is deliberately no outer
/// decorative outline, so only the animated spectrum ring is visible.
fn draw_cover_visualizer(
    ui: &mut Ui,
    center: (f32, f32),
    cover_side: f32,
    accent: norbanner_theme::Color,
    bands: &[f32],
    playing: bool,
) {
    let (cx, cy) = center;
    const COUNT: usize = 80;
    for index in 0..COUNT {
        let angle =
            std::f32::consts::TAU * index as f32 / COUNT as f32 - std::f32::consts::FRAC_PI_2;
        let sample = if bands.is_empty() {
            0.0
        } else {
            bands[index * bands.len() / COUNT].clamp(0.0, 1.0)
        };
        let level = if playing { sample } else { 0.025 };
        let inner = cover_side * 0.55;
        let outer = inner + cover_side * (0.035 + level * 0.14);
        let width = (cover_side * 0.013).max(1.2);
        let colour = accent.with_alpha(if playing && level > 0.06 {
            0.66 + level * 0.30
        } else {
            0.22
        });
        ui.p.line(
            (cx + angle.cos() * inner, cy + angle.sin() * inner),
            (cx + angle.cos() * outer, cy + angle.sin() * outer),
            width,
            colour,
        );
    }
}

/// The dashboard's compact media controls. Kept local because the shared
/// widget transport is private to the widgets module in current Norbanner.
fn dashboard_transport(ui: &mut Ui, row: Rect, accent: norbanner_theme::Color) {
    let pal = *ui.pal;
    let track = ui.state.media.clone();
    let track = track.as_ref();
    let (cx, cy) = row.center();
    // A clear hierarchy: a prominent primary action and comfortably sized
    // skip targets, all scaling with the actual control lane.
    let size = (row.h * 0.92).min(row.w * 0.29).max(1.0);
    let small = (size * 0.76).max(row.h * 0.70);
    let step = (size * 1.58).min(row.w * 0.34);
    let playing = track.is_some_and(|track| track.playing);
    let play = Rect::new(cx - size / 2.0, cy - size / 2.0, size, size);
    let rail = Rect::new(
        row.x + row.w * 0.06,
        cy - row.h * 0.39,
        row.w * 0.88,
        row.h * 0.78,
    );
    let liquid_glass = ui.config.theme.liquid_glass;
    let dark_glass = liquid_glass && ui.config.theme.mode == norbanner_config::Mode::Dark;
    // In dark Liquid Glass, avoid high-alpha surface-container fills: the
    // lens can make them read as white slabs over the artwork. Keep a subtle
    // tinted rail and a visible edge instead.
    let rail_fill = if dark_glass {
        0.46
    } else if liquid_glass {
        0.72
    } else {
        0.62
    };
    let rail_edge = if dark_glass {
        0.20
    } else if liquid_glass {
        0.18
    } else {
        0.08
    };
    if liquid_glass {
        ui.p.glow(rail, rail.h / 2.0, accent.with_alpha(0.16), 10.0);
    }
    ui.p.rect(
        rail,
        rail.h / 2.0,
        pal.surface_container_high.with_alpha(rail_fill),
    );
    ui.p.outline(
        rail,
        rail.h / 2.0,
        if liquid_glass { 1.4 } else { 1.0 },
        pal.on_surface.with_alpha(rail_edge),
    );

    if track.is_some_and(|track| track.toggle) {
        ui.p.glow(play, size / 2.0, accent.with_alpha(0.4), 8.0);
        ui.icon_button(
            play,
            if playing {
                icons::PAUSE
            } else {
                icons::PLAY_ARROW
            },
            size * 0.55,
            1.0,
            Some(accent),
            pal.on_primary,
            Action::Media(Control::PlayPause),
        );
    } else {
        ui.p.icon(icons::PLAY_ARROW, cx, cy, size * 0.55, 1.0, pal.outline);
    }

    for (dx, glyph, control, enabled) in [
        (
            -step,
            icons::SKIP_PREVIOUS,
            Control::Previous,
            track.is_some_and(|track| track.previous),
        ),
        (
            step,
            icons::SKIP_NEXT,
            Control::Next,
            track.is_some_and(|track| track.next),
        ),
    ] {
        let button = Rect::new(cx + dx - small / 2.0, cy - small / 2.0, small, small);
        if enabled {
            ui.icon_button(
                button,
                glyph,
                small * 0.72,
                1.0,
                Some(if dark_glass {
                    pal.surface_container_low.with_alpha(0.62)
                } else {
                    pal.surface_container_high
                        .with_alpha(if liquid_glass { 0.82 } else { 0.78 })
                }),
                pal.on_surface,
                Action::Media(control),
            );
        } else {
            ui.p.circle(
                cx + dx,
                cy,
                small * 0.5,
                if dark_glass {
                    pal.surface_container_low.with_alpha(0.42)
                } else {
                    pal.surface_container_high
                        .with_alpha(if liquid_glass { 0.58 } else { 0.28 })
                },
            );
            ui.p.icon(
                glyph,
                cx + dx,
                cy,
                small * 0.68,
                1.0,
                if dark_glass {
                    pal.on_surface.with_alpha(0.94)
                } else {
                    pal.on_surface
                        .with_alpha(if liquid_glass { 0.94 } else { 0.58 })
                },
            );
        }
    }
}

fn media_page(ui: &mut Ui, area: Rect) {
    let t = *ui.t;
    let pal = *ui.pal;
    let gap = t.spacing.medium;
    let lyrics_w = area.w * 0.28;
    let player = Rect::new(area.x, area.y, (area.w - lyrics_w - gap).max(1.0), area.h);
    let lyrics_card = Rect::new(player.right() + gap, area.y, lyrics_w, area.h);
    card(ui, player, t.rounding.extra_large);
    card(ui, lyrics_card, t.rounding.extra_large);

    let inner = player.inset(t.padding.large);
    let lyrics = lyrics_card.inset(t.padding.large);
    let column_gap = t.spacing.extra_large;
    let cover_area = Rect::new(inner.x, inner.y, inner.w * 0.44, inner.h);
    let details = Rect::new(
        cover_area.right() + column_gap,
        inner.y,
        (inner.w - cover_area.w - column_gap).max(1.0),
        inner.h,
    );
    let track = ui.state.media.as_ref();
    let accent = ui.state.cover_color.unwrap_or(pal.primary);

    // Cover visualiser: artwork stays the visual anchor while the outer
    // sound-reactive ticks frame the cover without duplicating the seek line.
    let (cx, cy) = cover_area.center();
    // Use more of the available media column for the artwork, but retain
    // both-axis constraints so the player remains balanced at compact sizes.
    let cover_side = (cover_area.w * 0.78).min(cover_area.h * 0.58).max(1.0);
    let cover_rect = Rect::new(
        cx - cover_side * 0.5,
        cy - cover_side * 0.5,
        cover_side,
        cover_side,
    );
    let spectrum = ui.state.spectrum.bands;
    draw_cover_visualizer(
        ui,
        (cx, cy),
        cover_side,
        accent,
        &spectrum,
        track.is_some_and(|track| track.playing),
    );
    if let Some(art) = track.and_then(|track| track.artwork.as_ref()) {
        ui.p.image(
            state::image_key(&format!(
                "media-cover:{}:{}",
                track.map_or("", |track| track.title.as_str()),
                art.width
            )),
            art,
            cover_rect,
            cover_side * 0.5,
        );
        ui.click(cover_rect, Action::OpenPlayer);
    } else {
        ui.p.circle(cx, cy, cover_side * 0.5, accent.with_alpha(0.18));
        ui.p.icon(
            icons::MUSIC_NOTE,
            cx,
            cy,
            cover_side * 0.3,
            1.0,
            pal.on_surface_variant.with_alpha(0.72),
        );
    }

    // Name, seek line and transport are one group, centred on the cover.
    let content = details;
    let title = track.map_or(text().nothing_playing, |track| track.title.as_str());
    let artist = track.map_or("", |track| {
        if track.artist.is_empty() {
            text().unknown_artist
        } else {
            track.artist.as_str()
        }
    });
    let title_size = t.font.large * 1.18;
    let controls_h = (t.icon.large * 1.5 + t.padding.medium).min(content.h * 0.2);
    let group_h = title_size * 1.75 + t.font.normal * 1.55 * 2.0 + t.font.normal * 3.0 + controls_h;
    let title_y = content.y + ((content.h - group_h) / 2.0).max(0.0);
    let mut media_title_style = TextStyle::new(title_size).weight(700.0).center();
    let measured_title = ui.p.measure(title, media_title_style).0;
    if measured_title > content.w {
        media_title_style.size *= (content.w / measured_title).clamp(0.68, 1.0);
    }
    ui.p.text(
        title,
        Rect::new(content.x, title_y, content.w, title_size * 1.65),
        media_title_style,
        pal.on_surface,
    );
    let metadata_y = title_y + title_size * 1.75;
    ui.p.text(
        artist,
        Rect::new(content.x, metadata_y, content.w, t.font.normal * 1.5),
        TextStyle::new(t.font.normal).weight(550.0).center(),
        pal.on_surface,
    );
    if let Some(track) = track {
        ui.p.text(
            &track.album,
            Rect::new(
                content.x,
                metadata_y + t.font.normal * 1.55,
                content.w,
                t.font.smaller * 1.45,
            ),
            TextStyle::new(t.font.smaller).center(),
            pal.on_surface_variant,
        );
    }

    let timeline = track.and_then(|track| track.timeline);
    let (position, duration) = timeline.map_or((0.0, 0.0), |timeline| {
        (
            timeline.position_at(ui.now).as_secs_f32(),
            timeline.duration.as_secs_f32(),
        )
    });
    let elapsed = format!(
        "{}:{:02}",
        position.max(0.0) as u64 / 60,
        position.max(0.0) as u64 % 60
    );
    let total = format!(
        "{}:{:02}",
        duration.max(0.0) as u64 / 60,
        duration.max(0.0) as u64 % 60
    );
    let time_y = metadata_y + t.font.normal * 3.6;
    ui.p.text(
        &elapsed,
        Rect::new(
            content.x,
            time_y,
            t.font.smaller * 4.0,
            t.font.normal * 1.35,
        ),
        TextStyle::new(t.font.smaller),
        pal.on_surface_variant,
    );
    let total_style = TextStyle::new(t.font.smaller);
    let total_width = ui.p.measure(&total, total_style).0;
    ui.p.text(
        &total,
        Rect::new(
            content.right() - total_width,
            time_y,
            total_width,
            t.font.normal * 1.35,
        ),
        total_style,
        pal.on_surface_variant,
    );

    let progress = if duration > 0.0 {
        (position / duration).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let seek = Rect::new(
        content.x,
        time_y + t.font.normal * 1.55,
        content.w,
        (t.dash_progress * 0.62).max(3.0),
    );
    ui.p.rect(seek, seek.h / 2.0, pal.on_surface_variant.with_alpha(0.22));
    if progress > 0.0 {
        ui.p.rect(
            Rect::new(seek.x, seek.y, (seek.w * progress).max(seek.h), seek.h),
            seek.h / 2.0,
            accent,
        );
    }
    if track.is_some_and(|track| track.can_seek) && duration > 0.0 {
        ui.hslider(
            Rect::new(
                seek.x,
                seek.y - t.padding.small,
                seek.w,
                seek.h + t.padding.small * 2.0,
            ),
            Slider::MediaSeek,
        );
    }

    let controls = Rect::new(
        content.center().0 - content.w * 0.44,
        (seek.bottom() + t.spacing.large).min(content.bottom() - controls_h),
        content.w * 0.88,
        controls_h,
    );
    dashboard_transport(ui, controls, accent);

    // Lyrics heading and its quiet empty state occupy their own aligned
    // column; the source chip mirrors Caelestia's player selector at foot.
    let heading_y = lyrics.y + t.spacing.medium;
    let heading_icon = Rect::new(lyrics.x, heading_y, t.icon.small, t.icon.small);
    draw_lyrics_icon(ui, heading_icon, pal.on_surface);
    ui.p.text(
        word("lyrics_title"),
        Rect::new(
            heading_icon.right() + t.spacing.small,
            heading_y - t.font.smaller * 0.12,
            lyrics.w - t.icon.small - t.spacing.small,
            t.font.normal * 1.5,
        ),
        TextStyle::new(t.font.normal).weight(650.0),
        pal.on_surface,
    );
    let lyric_inner = Rect::new(
        lyrics.x,
        heading_y + t.icon.small + t.spacing.small,
        lyrics.w,
        (lyrics.bottom() - heading_y - t.icon.small - t.spacing.small * 2.0).max(1.0),
    );
    if let Some(view) = ui.state.lyrics.as_ref() {
        let current = view.current.and_then(|i| view.lines.get(i));
        let previous = view.previous.and_then(|i| view.lines.get(i));
        let line_h = t.font.normal * 2.0;
        let center_y = lyric_inner.y + lyric_inner.h * 0.42;
        let can_seek = track.is_some_and(|track| track.can_seek);
        if let Some(previous) = previous.filter(|line| !line.text.is_empty()) {
            if let Some(index) = view.previous.filter(|_| can_seek) {
                let row = Rect::new(
                    lyric_inner.x,
                    center_y - line_h * 1.15,
                    lyric_inner.w,
                    line_h,
                );
                ui.button(
                    row,
                    t.rounding.small,
                    pal.on_surface,
                    Action::SeekLyric(index),
                );
            }
            ui.p.text(
                &previous.text,
                Rect::new(
                    lyric_inner.x,
                    center_y - line_h * 1.15,
                    lyric_inner.w,
                    line_h,
                ),
                TextStyle::new(t.font.smaller).center(),
                pal.on_surface_variant.with_alpha(0.62),
            );
        }
        if let Some(current) = current.filter(|line| !line.text.is_empty()) {
            ui.p.text(
                &current.text,
                Rect::new(lyric_inner.x, center_y, lyric_inner.w, line_h * 1.6),
                TextStyle::new(t.font.normal * 1.08)
                    .weight(650.0)
                    .center()
                    .wrap(),
                accent,
            );
            if let Some(next) = view
                .current
                .and_then(|i| view.lines.get(i + 1))
                .filter(|line| !line.text.is_empty())
            {
                if let Some(index) = view.current.filter(|_| can_seek) {
                    let row = Rect::new(
                        lyric_inner.x,
                        center_y + line_h * 1.7,
                        lyric_inner.w,
                        line_h,
                    );
                    ui.button(
                        row,
                        t.rounding.small,
                        pal.on_surface,
                        Action::SeekLyric(index + 1),
                    );
                }
                ui.p.text(
                    &next.text,
                    Rect::new(
                        lyric_inner.x,
                        center_y + line_h * 1.7,
                        lyric_inner.w,
                        line_h,
                    ),
                    TextStyle::new(t.font.smaller).center(),
                    pal.on_surface_variant.with_alpha(0.72),
                );
            }
        } else {
            draw_lyrics_status(
                ui,
                lyric_inner,
                pal.on_surface_variant,
                t.font.normal,
                t.spacing.medium,
                if ui.state.lyrics_loading {
                    word("lyrics_searching")
                } else {
                    word("nothing_lyrics")
                },
                ui.state.lyrics_loading,
            );
        }
    } else {
        draw_lyrics_status(
            ui,
            lyric_inner,
            pal.on_surface_variant,
            t.font.normal,
            t.spacing.medium,
            if ui.state.lyrics_loading {
                word("lyrics_searching")
            } else {
                word("nothing_lyrics")
            },
            ui.state.lyrics_loading,
        );
    }

    if let Some(source) = track
        .map(|track| player_source_label(&track.app))
        .filter(|s| !s.is_empty())
    {
        let chip_w = (lyrics.w * 0.82).min(lyrics.w);
        let chip_h = t.font.smaller * 2.2;
        let chip = Rect::new(
            lyrics.center().0 - chip_w / 2.0,
            lyrics.bottom() - chip_h - t.spacing.small,
            chip_w,
            chip_h,
        );
        ui.p.rect(chip, chip.h / 2.0, accent.with_alpha(0.12));
        ui.click(chip, Action::OpenPlayer);
        let (chip_x, chip_y) = chip.center();
        ui.p.icon(
            icons::OPEN_IN_NEW,
            chip_x - chip.w * 0.35,
            chip_y,
            t.icon.small * 0.62,
            1.0,
            accent,
        );
        ui.p.text(
            &source,
            Rect::new(chip_x - chip.w * 0.24, chip.y, chip.w * 0.68, chip.h),
            TextStyle::new(t.font.smaller * 0.82).center(),
            pal.on_surface_variant,
        );
    }
}

fn draw_lyrics_status(
    ui: &mut Ui,
    area: Rect,
    muted: norbanner_theme::Color,
    font_size: f32,
    spacing: f32,
    message: &str,
    loading: bool,
) {
    let (cx, cy) = (area.center().0, area.y + area.h * 0.40);
    let radius = font_size * 0.95;
    ui.p.arc(
        cx,
        cy,
        radius,
        0.0,
        std::f32::consts::TAU,
        2.0,
        muted.with_alpha(0.72),
    );
    if !loading {
        ui.p.circle(cx - radius * 0.32, cy - radius * 0.15, 1.8, muted);
        ui.p.circle(cx + radius * 0.32, cy - radius * 0.15, 1.8, muted);
        ui.p.line(
            (cx - radius * 0.34, cy + radius * 0.42),
            (cx, cy + radius * 0.18),
            2.0,
            muted,
        );
        ui.p.line(
            (cx, cy + radius * 0.18),
            (cx + radius * 0.34, cy + radius * 0.42),
            2.0,
            muted,
        );
    }
    ui.p.text(
        message,
        Rect::new(area.x, cy + radius + spacing, area.w, font_size * 1.7),
        TextStyle::new(font_size * 0.9).center(),
        muted.with_alpha(0.9),
    );
}

fn draw_lyrics_icon(ui: &mut Ui, area: Rect, colour: norbanner_theme::Color) {
    let w = area.w * 0.56;
    let h = area.h * 0.68;
    let x = area.x + area.w * 0.13;
    let y = area.y + (area.h - h) * 0.5;
    let weight = (area.w * 0.075).max(1.0);
    ui.p.line((x, y), (x + w * 0.72, y), weight, colour);
    ui.p.line((x, y), (x, y + h), weight, colour);
    ui.p.line((x, y + h), (x + w * 0.72, y + h), weight, colour);
    ui.p.line(
        (x + w * 0.72, y),
        (x + w * 0.72, y + h * 0.58),
        weight,
        colour,
    );
    for row in 0..3 {
        let line_y = y + h * (0.28 + row as f32 * 0.23);
        ui.p.line(
            (x + w * 0.16, line_y),
            (x + w * 0.58, line_y),
            weight,
            colour,
        );
    }
    ui.p.line(
        (x + w * 0.58, y + h * 0.94),
        (x + w * 0.95, y + h * 0.57),
        weight * 1.4,
        colour,
    );
}

fn player_source_label(app: &str) -> String {
    let leaf = app.rsplit(['!', '\\', '/']).next().unwrap_or(app);
    let leaf = leaf
        .strip_suffix(".exe")
        .or_else(|| leaf.strip_suffix(".EXE"))
        .unwrap_or(leaf);
    match leaf.to_ascii_lowercase().as_str() {
        "firefox" | "mozilla firefox" => "Mozilla Firefox".to_string(),
        "chrome" | "google chrome" => "Google Chrome".to_string(),
        "msedge" | "microsoft edge" | "edge" => "Microsoft Edge".to_string(),
        "spotify" => "Spotify".to_string(),
        "vlc" => "VLC".to_string(),
        _ => leaf.replace(['.', '_'], " "),
    }
}

/// A compact, animated resource summary beside the calendar, following the
/// dashboard's small circular system indicators rather than duplicating the
/// taller Performance page.
fn short_resources(ui: &mut Ui, rect: Rect, dash: &DashState) {
    let t = *ui.t;
    let pal = *ui.pal;
    card(ui, rect, t.rounding.large);

    let usage = ui.state.usage;
    let targets = [
        usage.cpu_available.then_some(usage.cpu.clamp(0.0, 1.0)),
        (usage.memory_total > 0).then_some(usage.memory().clamp(0.0, 1.0)),
        (usage.disk_total > 0).then_some(usage.disk().clamp(0.0, 1.0)),
    ];
    let values = if ui.config.dashboard.animations {
        dash.performance_values(targets, ui.now)
    } else {
        targets
    };
    // Icon-only resource identity keeps the narrow summary free of repeated
    // labels and capacity strings; the detailed values remain on Performance.
    let glyphs = [icons::MEMORY, icons::MEMORY_ALT, icons::HARD_DRIVE];
    let accents = [
        pal.primary,
        if targets[1].is_some_and(|v| v >= theme::PERFORMANCE_MEMORY_WARNING) {
            pal.error
        } else {
            pal.secondary
        },
        if targets[2].is_some_and(|v| v >= theme::PERFORMANCE_STORAGE_WARNING) {
            pal.error
        } else {
            pal.tertiary
        },
    ];

    // Three narrow vertical progress meters. This keeps the calendar as the
    // primary element and avoids horizontal labels competing for its width.
    let area = rect.inset(t.padding.small);
    let gap = t.spacing.extra_small;
    let column_w = ((area.w - gap * 2.0) / 3.0).max(1.0);
    for index in 0..3 {
        let column = Rect::new(
            area.x + index as f32 * (column_w + gap),
            area.y,
            column_w,
            area.h,
        );
        if !ui.config.theme.liquid_glass {
            ui.p.rect(
                column,
                t.rounding.medium,
                pal.surface_container_high.with_alpha(theme::TILE_ALPHA),
            );
        }

        let icon_size = t.icon.small.min(column_w * 0.52).max(t.font.smaller * 0.82);
        ui.p.icon(
            glyphs[index],
            column.center().0,
            column.y + t.padding.medium + icon_size * 0.5,
            icon_size,
            0.0,
            pal.on_surface_variant,
        );

        let percent =
            values[index].map_or_else(|| "—".to_string(), |value| format!("{:.0}%", value * 100.0));
        let percent_y = column.y + t.padding.medium + icon_size + t.spacing.small;
        ui.p.text(
            &percent,
            Rect::new(column.x, percent_y, column.w, t.font.normal * 1.25),
            TextStyle::new(t.font.normal * 0.82).weight(700.0).center(),
            accents[index],
        );

        let track_top = (percent_y + t.font.normal * 1.35).max(column.y + column.h * 0.40);
        let track_bottom = column.bottom() - t.padding.medium;
        let track_h = (track_bottom - track_top).max(1.0);
        let bar_w = (column.w * 0.30).clamp(3.0, t.dash_progress.max(4.0));
        let bar = Rect::new(column.center().0 - bar_w * 0.5, track_top, bar_w, track_h);
        ui.p.rect(bar, bar_w * 0.5, pal.on_surface.with_alpha(0.14));
        if let Some(value) = values[index] {
            let fill_h = (bar.h * value.clamp(0.0, 1.0)).clamp(0.0, bar.h);
            if fill_h > 0.0 {
                ui.p.rect(
                    Rect::new(bar.x, bar.bottom() - fill_h, bar.w, fill_h),
                    bar_w * 0.5,
                    accents[index],
                );
            }
        }
    }
}

fn usage_pair_short(used: u64, total: u64) -> String {
    if total == 0 {
        "—".to_string()
    } else {
        format!(
            "{:.1} / {:.1} GiB",
            used as f64 / 1_073_741_824.0,
            total as f64 / 1_073_741_824.0
        )
    }
}

/// The dashboard music column follows Caelestia's cover, metadata, transport,
/// and small animated mascot composition while retaining Norbanner's seek bar.
fn dashboard_media(ui: &mut Ui, rect: Rect, show_bongo: bool) {
    let t = *ui.t;
    let pal = *ui.pal;
    let radius = t.rounding.extra_large * 1.5;
    card(ui, rect, radius);
    let area = rect.inset(t.padding.large);
    // The complete card is a navigation surface; transport and seek hit
    // targets are registered later and retain their own direct actions.
    ui.click(rect, Action::DashboardPage(Page::Media));
    let track = ui.state.media.as_ref();
    let accent = ui.state.cover_color.unwrap_or(pal.primary);
    // Reserve a dedicated, larger BongoCat lane beneath the transport controls.
    // Keeping it stable avoids a first-frame layout jump while the GIF decodes.
    let bongo_lane = show_bongo;
    // Scale transport with the available player height instead of keeping it
    // at a small icon-derived size on large dashboards.
    let controls_h = (area.h * 0.15)
        .min(t.icon.large * 2.55)
        .max((area.h * 0.11).min(t.icon.medium * 1.55));
    let controls_gap = t.spacing.small;
    // Keep the transport directly below track metadata and ABOVE the
    // mascot. The mascot gets a larger dedicated lane at the bottom.
    let cat_h = if bongo_lane {
        // Keep the mascot close to the transport instead of reserving an
        // oversized empty footer. The lane scales with the dashboard height
        // and remains bounded on compact windows.
        (area.h * 0.27)
            .min(t.font.normal * 9.0)
            .max(t.font.normal * 5.0)
            .min(area.h * 0.32)
    } else {
        0.0
    };
    let cat_gap = if bongo_lane { t.spacing.small } else { 0.0 };
    let cat_bottom = area.bottom() - t.spacing.extra_small;
    let cat_top = cat_bottom - cat_h;
    let controls_top = if bongo_lane {
        cat_top - controls_h - cat_gap
    } else {
        area.bottom() - controls_h - t.spacing.small
    };
    let content_bottom = controls_top - controls_gap;
    let content_h = (content_bottom - area.y).max(1.0);
    // Album art is the primary focal point. Let it use more of the media
    // column, while keeping both width and height constraints for narrow or
    // short dashboard windows.
    let cover = (area.w * 0.86)
        .min(content_h * 0.54)
        .min(t.dash_cover * 1.85)
        .max(1.0);
    let cx = area.center().0;
    let cover_y = area.y + cover * 0.58;
    let cover_rect = Rect::new(cx - cover / 2.0, cover_y - cover / 2.0, cover, cover);
    let spectrum = ui.state.spectrum.bands;
    draw_cover_visualizer(
        ui,
        (cx, cover_y),
        cover,
        accent,
        &spectrum,
        track.is_some_and(|track| track.playing),
    );
    if let Some(artwork) = track.and_then(|track| track.artwork.as_ref()) {
        ui.p.image(
            state::image_key(&format!(
                "dashboard-mini-cover:{}:{}",
                track.map_or("", |track| track.title.as_str()),
                artwork.width
            )),
            artwork,
            cover_rect,
            cover * 0.5,
        );
    } else {
        ui.p.circle(cx, cover_y, cover * 0.5, accent.with_alpha(0.16));
        ui.p.icon(
            icons::MUSIC_NOTE,
            cx,
            cover_y,
            cover * 0.32,
            1.0,
            pal.on_surface_variant.with_alpha(0.7),
        );
    }
    ui.click(cover_rect, Action::DashboardPage(Page::Media));

    let text_w = (area.w - t.padding.small * 2.0).max(1.0);
    let title_y = cover_y + cover * 0.60 + t.spacing.extra_small;
    let title_h = t.font.normal * 1.45;
    let metadata_h = t.font.smaller * 1.25;
    let title = track.map_or_else(
        || text().nothing_playing.to_string(),
        |track| track.title.clone(),
    );
    let artist = track.map_or_else(String::new, |track| {
        if track.artist.is_empty() {
            text().unknown_artist.to_string()
        } else {
            track.artist.clone()
        }
    });
    let mut title_style = TextStyle::new(t.font.normal).weight(650.0).center();
    let title_width = ui.p.measure(&title, title_style).0;
    if title_width > text_w {
        title_style.size *= (text_w / title_width).clamp(0.72, 1.0);
    }
    ui.p.text(
        &title,
        Rect::new(area.x + t.padding.small, title_y, text_w, title_h),
        title_style,
        if track.is_some() {
            pal.on_surface
        } else {
            pal.on_surface_variant
        },
    );
    let mut progress_y = title_y + title_h;
    if !artist.is_empty() {
        ui.p.text(
            &artist,
            Rect::new(area.x + t.padding.small, progress_y, text_w, metadata_h),
            TextStyle::new(t.font.smaller).center(),
            pal.on_surface_variant,
        );
        progress_y += metadata_h;
    }
    if let Some(timeline) = track.and_then(|track| track.timeline) {
        let elapsed = timeline.position_at(ui.now).as_secs_f32();
        let duration = timeline.duration.as_secs_f32();
        let clock = |seconds: f32| {
            format!(
                "{:02}:{:02}",
                seconds.max(0.0) as u64 / 60,
                seconds.max(0.0) as u64 % 60
            )
        };
        let time_w = t.font.smaller * 3.8;
        let time_y = progress_y + t.spacing.extra_small;
        ui.p.text(
            &clock(elapsed),
            Rect::new(
                area.x + t.padding.small,
                time_y,
                time_w,
                t.font.smaller * 1.3,
            ),
            TextStyle::new(t.font.smaller),
            pal.on_surface_variant,
        );
        ui.p.text(
            &clock(duration),
            Rect::new(
                area.right() - time_w - t.padding.small,
                time_y,
                time_w,
                t.font.smaller * 1.3,
            ),
            TextStyle::new(t.font.smaller).center(),
            pal.on_surface_variant,
        );
        let bar_y = time_y + t.font.smaller * 1.3 + t.spacing.extra_small;
        let bar = Rect::new(
            area.x + t.padding.small,
            bar_y,
            (area.w - t.padding.small * 2.0).max(1.0),
            t.dash_progress * 0.4,
        );
        ui.p.rect(bar, bar.h / 2.0, pal.on_surface.with_alpha(0.14));
        if track.is_some_and(|track| track.can_seek) && duration > 0.0 {
            ui.hslider(
                Rect::new(
                    bar.x,
                    bar.y - t.padding.small,
                    bar.w,
                    bar.h + t.padding.small * 2.0,
                ),
                Slider::MediaSeek,
            );
        }
        if duration > 0.0 {
            ui.p.rect(
                Rect::new(
                    bar.x,
                    bar.y,
                    (bar.w * (elapsed / duration).clamp(0.0, 1.0)).max(bar.h),
                    bar.h,
                ),
                bar.h / 2.0,
                accent,
            );
        }
    }

    if bongo_lane {
        let cat_area = Rect::new(
            area.x + t.padding.small,
            cat_top,
            (area.w - t.padding.small * 2.0).max(1.0),
            cat_h,
        );
        // Match the album-art width so the two visual anchors have equal
        // weight. The GIF keeps its native aspect ratio inside that square lane.
        // Keep BongoCat visually equal in width to the album artwork.
        // Its native aspect ratio determines the height, not a tiny fixed
        // mascot scale.
        let cat_w = (cover * 1.08)
            .min(cat_area.w * 0.98)
            .min(cat_area.h * super::bongo::ASPECT);
        let cat_image_h = cat_w / super::bongo::ASPECT;
        let cat = Rect::new(
            cat_area.center().0 - cat_w * 0.5,
            cat_area.center().1 - cat_image_h * 0.5,
            cat_w,
            cat_image_h,
        );
        let avatar_path = ui.config.dashboard.bongo_avatar.clone();
        super::bongo::draw(ui, cat, bongo_anim(ui), &avatar_path);
        ui.click(cat, Action::DashboardPage(Page::Media));

        let edit_size = (t.icon.small * 1.35).max(t.font.normal * 1.8);
        let edit = Rect::new(
            cat_area.right() - edit_size,
            cat_area.bottom() - edit_size,
            edit_size,
            edit_size,
        );
        ui.icon_button(
            edit,
            icons::EDIT,
            edit_size * 0.52,
            1.0,
            Some(pal.surface_container_high.with_alpha(0.92)),
            pal.on_surface,
            Action::PickBongoAvatar,
        );
    }

    // A single, centered transport group sits between the track details
    // and the mascot. The primary action is the visual focal point; skip
    // actions retain generous pointer targets.
    let controls = Rect::new(
        area.x + t.padding.small,
        controls_top,
        (area.w - t.padding.small * 2.0).max(1.0),
        controls_h,
    );
    dashboard_transport(ui, controls, accent);
}

fn visible_workspaces(desktops: &[Vec<state::DesktopApp>], current: usize) -> Vec<usize> {
    desktops
        .iter()
        .enumerate()
        .filter_map(|(index, apps)| (index == current || !apps.is_empty()).then_some(index))
        .collect()
}

fn workspaces_page(ui: &mut Ui, area: Rect) {
    let t = *ui.t;
    card(ui, area, t.rounding.extra_large);
    let current = ui.state.desktops.current;
    let visible = visible_workspaces(&ui.state.desktop_apps, current);
    if visible.is_empty() {
        ui.p.text(
            word("workspaces_empty"),
            area,
            TextStyle::new(t.font.normal).center(),
            ui.pal.on_surface_variant,
        );
        return;
    }

    // One column per desktop, side by side, as tall as the page.
    let inner = area.inset(t.padding.large);
    let gap = t.spacing.medium;
    let count = visible.len().min(5);
    let width = (inner.w - gap * (count - 1) as f32) / count as f32;
    for (column, index) in visible.into_iter().take(count).enumerate() {
        let x = inner.x + column as f32 * (width + gap);
        workspace_card(ui, Rect::new(x, inner.y, width, inner.h), index, current);
    }
}

/// The desktop `index` in small: the wallpaper with its windows where they
/// stand, each a way to it. Returns where the picture ends.
fn desktop_picture(
    ui: &mut Ui,
    inner: Rect,
    top: f32,
    index: usize,
    apps: &[state::DesktopApp],
) -> f32 {
    let t = *ui.t;
    let pal = *ui.pal;
    let mut windows: Vec<(isize, &str, crate::previews::Place)> = apps
        .iter()
        .flat_map(|app| {
            app.windows.iter().filter_map(|hwnd| {
                let place = *ui.state.places.get(hwnd)?;
                Some((*hwnd, app.app_id.as_str(), place))
            })
        })
        .collect();
    // The back one first.
    windows.sort_by_key(|window| std::cmp::Reverse(window.2.order));
    let aspect = windows.first().map_or(16.0 / 9.0, |window| window.2.aspect);
    // Leaves at least half of the card to the names.
    let h = (inner.w / aspect).min((inner.bottom() - top) * 0.55);
    if h < 40.0 {
        return top;
    }
    let w = h * aspect;
    let screen = Rect::new(inner.center().0 - w / 2.0, top, w, h);
    ui.p.rect(screen, t.rounding.medium, pal.surface_container_highest);
    if let Some((key, image)) = &ui.state.small_wallpaper {
        ui.p.image(*key, image, screen, t.rounding.medium);
    }
    ui.p.clip(screen);
    for (hwnd, app_id, place) in windows {
        let [x, y, ww, wh] = place.rect;
        let r = Rect::new(screen.x + x * w, screen.y + y * h, ww * w, wh * h);
        let round = t.rounding.small;
        if let Some((key, image)) = ui.state.previews.get(&hwnd) {
            ui.p.image(*key, image, r, round);
        } else {
            // It drew nothing of itself: its icon stands for it.
            ui.p.rect(r, round, pal.surface_container_high);
            let side = (r.w.min(r.h) * 0.5).min(t.icon.large);
            let (cx, cy) = r.center();
            if let Some(image) = ui.state.icons.get(app_id) {
                let tile = Rect::new(cx - side / 2.0, cy - side / 2.0, side, side);
                ui.p.image_fit(state::image_key(app_id), &image, tile);
            }
        }
        ui.p.outline(r, round, 1.0, pal.outline.with_alpha(0.4));
        let action = Action::ActivateApp {
            desktop: index,
            windows: vec![hwnd],
        };
        ui.button(r, round, pal.on_surface, action);
    }
    ui.p.unclip();
    ui.p.outline(screen, t.rounding.medium, 1.0, pal.outline.with_alpha(0.35));
    screen.bottom()
}

/// One desktop: its number and how much is open on it, then each app by name.
fn workspace_card(ui: &mut Ui, area: Rect, index: usize, current: usize) {
    let t = *ui.t;
    let pal = *ui.pal;
    let here = index == current;
    let apps = ui
        .state
        .desktop_apps
        .get(index)
        .cloned()
        .unwrap_or_default();
    card(ui, area, t.rounding.large);
    let over = ui
        .pointer
        .is_some_and(|(x, y)| area.contains(x, y) && !here);
    if here || over {
        let ring = pal.primary.with_alpha(if here { 0.55 } else { 0.3 });
        ui.p.outline(area.inset(0.5), t.rounding.large, 1.5, ring);
    }
    // Under the apps' own buttons: anywhere else goes to the desktop.
    ui.click(area, Action::StepDesktop(index as i32 - current as i32));

    let pad = t.padding.large;
    let inner = area.inset(pad);
    let badge = t.font.normal * 2.4;
    let (fill, ink) = if here {
        (pal.primary, pal.on_primary)
    } else {
        (pal.surface_container_high, pal.on_surface)
    };
    let number = Rect::new(inner.x, inner.y, badge, badge);
    ui.p.rect(number, t.rounding.medium, fill);
    ui.p.text(
        &(index + 1).to_string(),
        number,
        TextStyle::new(t.font.normal * 1.1).weight(700.0).center(),
        ink,
    );
    let x = number.right() + t.spacing.medium;
    let w = (inner.right() - x).max(1.0);
    ui.p.text(
        &format!("{} {}", word("workspace"), index + 1),
        Rect::new(x, inner.y, w, badge * 0.55),
        TextStyle::new(t.font.normal).weight(650.0),
        pal.on_surface,
    );
    let many = match apps.len() {
        1 => word("ws_one").to_string(),
        n => word("ws_many").replace("{}", &n.to_string()),
    };
    let about = if here {
        format!("{}  ·  {many}", word("ws_here"))
    } else {
        many
    };
    ui.p.text(
        &about,
        Rect::new(x, inner.y + badge * 0.55, w, badge * 0.45),
        TextStyle::new(t.font.small),
        if here {
            pal.primary
        } else {
            pal.on_surface_variant
        },
    );

    let top = number.bottom() + t.spacing.medium;
    ui.p.rect(
        Rect::new(inner.x, top, inner.w, 1.0),
        0.0,
        pal.outline.with_alpha(0.25),
    );
    // The desktop as it looks, as wide as the card allows.
    let top = top + t.spacing.medium;
    let top = desktop_picture(ui, inner, top, index, &apps) + t.spacing.medium;
    let icon = t.icon.large;
    let row_h = icon + t.spacing.medium;
    let row_gap = t.spacing.small * 0.5;
    let cols = (inner.w / (t.font.normal * 10.0)).floor().max(1.0) as usize;
    let col_w = (inner.w - row_gap * (cols - 1) as f32) / cols as f32;
    let rows = ((inner.bottom() - top + row_gap) / (row_h + row_gap))
        .floor()
        .max(0.0) as usize;
    let room = rows * cols;
    // The last place says how many more there are.
    let shown = if apps.len() > room {
        room.saturating_sub(1)
    } else {
        apps.len()
    };
    let place = |n: usize| {
        Rect::new(
            inner.x + (n % cols) as f32 * (col_w + row_gap),
            top + (n / cols) as f32 * (row_h + row_gap),
            col_w,
            row_h,
        )
    };
    for (n, app) in apps.iter().take(shown).enumerate() {
        let row = place(n);
        let action = if app.windows.is_empty() {
            Action::Launch(app.app_id.clone())
        } else {
            Action::ActivateApp {
                desktop: index,
                windows: app.windows.clone(),
            }
        };
        ui.button(row, t.rounding.medium, pal.on_surface, action);
        let tile = Rect::new(
            row.x + t.padding.small,
            row.center().1 - icon / 2.0,
            icon,
            icon,
        );
        if let Some(image) = ui.state.icons.get(&app.app_id) {
            ui.p.image_fit(state::image_key(&app.app_id), &image, tile);
        } else {
            let (cx, cy) = tile.center();
            ui.p.circle(cx, cy, icon * 0.3, pal.outline.with_alpha(0.5));
        }
        let name = crate::modules::folder::app_name(ui, &app.app_id);
        let x = tile.right() + t.spacing.medium;
        ui.p.text(
            &name,
            Rect::new(
                x,
                row.y,
                (row.right() - x - t.padding.small).max(1.0),
                row_h,
            ),
            TextStyle::new(t.font.normal * 0.92),
            pal.on_surface,
        );
    }
    if apps.len() > shown && room > 0 {
        ui.p.text(
            &format!("+{}", apps.len() - shown),
            place(shown),
            TextStyle::new(t.font.normal).weight(650.0).center(),
            pal.on_surface_variant,
        );
    }
}

fn user_card(ui: &mut Ui, rect: Rect) {
    let t = *ui.t;
    let pal = *ui.pal;
    card(ui, rect, t.rounding.extra_large);
    let side = rect.h - t.padding.large * 2.0;
    let avatar = Rect::new(
        rect.x + t.padding.large,
        rect.y + t.padding.large,
        side,
        side,
    );
    if let Some(image) = ui.state.avatar.clone() {
        ui.p.image(state::image_key("avatar"), &image, avatar, side / 2.0);
    } else {
        ui.p.circle(
            avatar.x + side / 2.0,
            avatar.y + side / 2.0,
            side / 2.0,
            pal.primary_container,
        );
        ui.p.icon(
            icons::ACCOUNT_CIRCLE,
            avatar.x + side / 2.0,
            avatar.y + side / 2.0,
            side * 0.7,
            1.0,
            pal.on_primary_container,
        );
    }
    let x = avatar.right() + t.spacing.large;
    let system_name = norbanner_shell::system::windows_name();
    let system_build = norbanner_shell::system::windows_build_number();
    let system_title = system_name.as_deref().unwrap_or_default();
    let system_line = TextStyle::new(t.font.smaller * 0.86).weight(600.0);
    let build_title = system_build.map(|build| format!("{} {build}", text().os_build));
    let build_line = TextStyle::new(t.font.smaller * 0.84);
    let label_w = ui.p.measure(system_title, system_line).0.max(
        build_title
            .as_deref()
            .map_or(0.0, |s| ui.p.measure(s, build_line).0),
    );
    let chip_w = if system_name.is_some() {
        (label_w + t.icon.small + t.padding.medium * 3.0).clamp(
            t.dash_date_width * 0.8,
            (rect.w * 0.48).max(t.dash_date_width * 0.8),
        )
    } else {
        0.0
    };
    let chip = Rect::new(
        rect.right() - t.padding.large - chip_w,
        rect.y + t.padding.medium,
        chip_w,
        rect.h - t.padding.medium * 2.0,
    );
    if chip_w > 0.0 {
        if !ui.config.theme.liquid_glass {
            ui.p.rect(
                chip,
                t.rounding.medium,
                pal.surface_container_high.with_alpha(theme::TILE_ALPHA),
            );
        } else {
            // Keep the OS information inside the profile glass surface
            // instead of drawing a bright nested tile.
            ui.p.line(
                (chip.x, chip.y + t.padding.small),
                (chip.x, chip.bottom() - t.padding.small),
                1.0,
                pal.outline_variant.with_alpha(0.18),
            );
        }
        ui.p.icon(
            icons::SETTINGS,
            chip.x + t.padding.medium + t.icon.small / 2.0,
            chip.center().1,
            t.icon.small,
            0.0,
            pal.primary,
        );
        let text_x = chip.x + t.padding.medium * 2.0 + t.icon.small;
        let text_w = (chip.right() - t.padding.small - text_x).max(1.0);
        ui.p.text(
            system_name.as_deref().unwrap_or_default(),
            Rect::new(text_x, chip.y + chip.h * 0.24, text_w, t.font.normal * 1.4),
            system_line,
            pal.on_surface,
        );
        if system_build.is_some() {
            ui.p.text(
                build_title.as_deref().unwrap_or_default(),
                Rect::new(text_x, chip.y + chip.h * 0.54, text_w, t.font.smaller * 1.3),
                build_line,
                pal.on_surface_variant,
            );
        }
    }
    let right = if chip_w > 0.0 {
        chip.x - t.spacing.medium
    } else {
        rect.right() - t.padding.large
    };
    let w = (right - x).max(1.0);
    let name = ui.state.user_name.clone();
    let name_h = t.font.large * 1.5;
    let uptime = format_uptime(cached_uptime(ui.now));
    let mut uptime_font = t.font.smaller * 1.05;
    while uptime_font > t.font.small && ui.p.measure(&uptime, TextStyle::new(uptime_font)).0 > w {
        uptime_font = (uptime_font * 0.9).max(t.font.small);
    }
    let uptime_h = uptime_font * 1.5;
    let active_title = ui
        .state
        .active
        .as_ref()
        .map(|active| active.title.trim())
        .filter(|title| !title.is_empty());
    let active_h = if active_title.is_some() {
        t.font.smaller * 1.25
    } else {
        0.0
    };
    let group_h = name_h
        + t.spacing.small
        + uptime_h
        + if active_h > 0.0 {
            t.spacing.extra_small + active_h
        } else {
            0.0
        };
    let group_y = rect.y + (rect.h - group_h) / 2.0;
    ui.p.text(
        &name,
        Rect::new(x, group_y, w, name_h),
        TextStyle::new(t.font.large).weight(500.0),
        pal.on_surface,
    );
    let line = Rect::new(x, group_y + name_h + t.spacing.small, w, uptime_h);
    ui.p.icon(
        icons::SCHEDULE,
        line.x + t.icon.small / 2.0,
        line.y + line.h / 2.0,
        t.icon.small,
        0.0,
        pal.tertiary,
    );
    // "Up 10 hours, 12 minutes" where it fits, "10h 12m" where not.
    let long = format!("{} {uptime}", text().up_for);
    let room = line.w - t.icon.small - t.spacing.small;
    let uptime_line = if ui.p.measure(&long, TextStyle::new(uptime_font)).0 <= room {
        long
    } else {
        short_uptime(cached_uptime(ui.now))
    };
    ui.p.text(
        &uptime_line,
        Rect::new(
            line.x + t.icon.small + t.spacing.small,
            line.y,
            line.w - t.icon.small - t.spacing.small,
            line.h,
        ),
        TextStyle::new(uptime_font),
        pal.on_surface_variant,
    );
    if let Some(title) = active_title {
        let active_y = line.bottom() + t.spacing.extra_small;
        ui.p.icon(
            icons::APPS,
            line.x + t.icon.small / 2.0,
            active_y + active_h / 2.0,
            t.icon.small * 0.78,
            0.0,
            pal.tertiary,
        );
        let title_x = line.x + t.icon.small + t.spacing.small;
        let title_w = (line.w - t.icon.small - t.spacing.small).max(1.0);
        let mut title_style = TextStyle::new(t.font.smaller * 0.9);
        let measured_title = ui.p.measure(title, title_style).0;
        if measured_title > title_w {
            title_style.size *= (title_w / measured_title).clamp(0.68, 1.0);
        }
        ui.p.text(
            title,
            Rect::new(title_x, active_y, title_w, active_h),
            title_style,
            pal.on_surface_variant,
        );
    }
}

fn cached_uptime(now: Instant) -> Duration {
    static CACHE: OnceLock<Mutex<Option<(Instant, Duration)>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(None));
    let Ok(mut cached) = cache.lock() else {
        return norbanner_shell::sysinfo::uptime();
    };
    if let Some((sampled, uptime)) = *cached
        && now.saturating_duration_since(sampled) < theme::UPTIME_REFRESH
    {
        return uptime;
    }
    let uptime = norbanner_shell::sysinfo::uptime();
    *cached = Some((now, uptime));
    uptime
}

fn format_uptime(uptime: std::time::Duration) -> String {
    let s = text();
    let minutes = uptime.as_secs() / 60;
    let (days, hours, mins) = (minutes / 1440, (minutes / 60) % 24, minutes % 60);
    let unit = |n: u64, one: &str, many: &str| format!("{n} {}", if n == 1 { one } else { many });
    if days > 0 {
        format!(
            "{}, {}",
            unit(days, s.day, s.days),
            unit(hours, s.hour, s.hours)
        )
    } else if hours > 0 {
        format!(
            "{}, {}",
            unit(hours, s.hour, s.hours),
            unit(mins, s.minute, s.minutes)
        )
    } else {
        unit(mins, s.minute, s.minutes)
    }
}

/// Days and hours, or hours and minutes: `2d 4h`, `10h 12m`.
fn short_uptime(uptime: Duration) -> String {
    let minutes = uptime.as_secs() / 60;
    let (days, hours, mins) = (minutes / 1440, (minutes / 60) % 24, minutes % 60);
    if days > 0 {
        format!("{days}d {hours}h")
    } else {
        format!("{hours}h {mins}m")
    }
}

fn date_card(ui: &mut Ui, rect: Rect) {
    let t = *ui.t;
    let pal = *ui.pal;
    card(ui, rect, t.rounding.large);
    ui.click(rect, Action::OpenDateSettings);
    let clock = ui.state.clock;
    let twelve = ui.config.services.use_twelve_hour_clock;
    let big = TextStyle::new(t.font.extra_large * 1.25)
        .weight(600.0)
        .center();
    let line = big.size * 1.2;
    let total = line * 2.0 + t.font.normal * 1.6 + t.font.normal * 1.4 + t.spacing.small * 2.0;
    let mut y = rect.y + (rect.h - total) / 2.0;
    ui.p.text(
        &clock.hour_text(twelve),
        Rect::new(rect.x, y, rect.w, line),
        big,
        pal.secondary,
    );
    y += line;
    ui.p.text(
        "•••",
        Rect::new(rect.x, y - line * 0.25, rect.w, line * 0.5),
        TextStyle::new(t.font.small).center(),
        pal.primary,
    );
    ui.p.text(
        &format!("{:02}", clock.minute),
        Rect::new(rect.x, y, rect.w, line),
        big,
        pal.secondary,
    );
    y += line + t.spacing.small;
    let weekday = format_date(clock.year, clock.month, clock.day, "ddd");
    let day = format_date(clock.year, clock.month, clock.day, "d MMM");
    let weekday_font = t.font.normal.min(
        (rect.w / (weekday.chars().count().max(1) as f32 * theme::CALENDAR_WEEKDAY_WIDTH))
            .max(t.font.small),
    );
    ui.p.text(
        &weekday,
        Rect::new(rect.x, y, rect.w, t.font.normal * 1.6),
        TextStyle::new(weekday_font).weight(500.0).center(),
        pal.tertiary,
    );
    y += t.font.normal * 1.6;
    ui.p.text(
        &day,
        Rect::new(rect.x, y, rect.w, t.font.normal * 1.4),
        TextStyle::new(t.font.smaller).center(),
        pal.on_surface_variant,
    );
}

fn calendar_card(ui: &mut Ui, rect: Rect, dash: &DashState) {
    let t = *ui.t;
    let pal = *ui.pal;
    card(ui, rect, t.rounding.extra_large);
    let today = ui.state.clock;
    let (year, month) = calendar::add_months(today.year, today.month, dash.month_offset);
    let area = rect.inset(t.padding.large);
    ui.scroll(rect, Action::CalendarMonth(0));
    let (month_progress, month_direction) = if ui.config.dashboard.animations {
        dash.calendar_transition(ui.now)
    } else {
        (1.0, 0.0)
    };

    // Header: month name between previous/next buttons.
    let header_h = t.font.large * theme::CALENDAR_MONTH_HEADER_EM;
    let title = format_date(year, month, 1, "MMMM yyyy");
    let button = header_h * theme::CALENDAR_BUTTON_EM;
    ui.icon_button(
        Rect::new(area.x, area.y + (header_h - button) / 2.0, button, button),
        icons::CHEVRON_LEFT,
        t.icon.medium,
        0.0,
        None,
        pal.tertiary,
        Action::CalendarMonth(-1),
    );
    ui.icon_button(
        Rect::new(
            area.right() - button,
            area.y + (header_h - button) / 2.0,
            button,
            button,
        ),
        icons::CHEVRON_RIGHT,
        t.icon.medium,
        0.0,
        None,
        pal.tertiary,
        Action::CalendarMonth(1),
    );
    let title_rect = Rect::new(area.x + button, area.y, area.w - button * 2.0, header_h);
    let month_slide = month_direction * (1.0 - month_progress) * t.spacing.large_increased;
    ui.p.clip(area);
    let opacity = ui.p.opacity;
    ui.p.opacity *= month_progress;
    ui.click(
        Rect::new(
            title_rect.x + month_slide,
            title_rect.y,
            title_rect.w,
            title_rect.h,
        ),
        Action::CalendarMonth(-dash.month_offset),
    );
    ui.p.text(
        &title,
        Rect::new(
            title_rect.x + month_slide,
            title_rect.y,
            title_rect.w,
            title_rect.h,
        ),
        TextStyle::new(t.font.normal).weight(500.0).center(),
        pal.primary,
    );

    let first = state::first_weekday();
    let cell = area.w / 7.0;
    let mut y = area.y + header_h;
    // Weekday initials.
    for i in 0..7u32 {
        let wd = (first + i) % 7;
        // 2023-01-01 was a Sunday: day 1 + wd is that weekday.
        let name = format_date(2023, 1, 1 + wd, "ddd");
        let short = name;
        let weekday_font = t.font.smaller.min(
            (cell / (short.chars().count().max(1) as f32 * theme::CALENDAR_WEEKDAY_WIDTH))
                .max(t.font.small),
        );
        let c = if wd == 0 || wd == 6 {
            pal.secondary
        } else {
            pal.on_surface_variant
        };
        ui.p.text(
            &short,
            Rect::new(
                area.x + cell * i as f32 + month_slide,
                y,
                cell,
                cell * theme::CALENDAR_WEEKDAY_ROW_EM,
            ),
            TextStyle::new(weekday_font).weight(500.0).center(),
            c,
        );
    }
    y += cell * theme::CALENDAR_WEEKDAY_ROW_EM;
    let rows = (area.bottom() - y) / theme::CALENDAR_ROWS;
    for (i, day) in calendar::grid(year, month, first).iter().enumerate() {
        let col = (i % 7) as f32;
        let row = (i / 7) as f32;
        let cell_rect = Rect::new(
            area.x + col * cell + month_slide,
            y + row * rows,
            cell,
            rows,
        );
        let is_today = day.in_month && dash.month_offset == 0 && day.day == today.day;
        let mut colour = if day.in_month {
            pal.on_surface
        } else {
            pal.on_surface_variant
                .with_alpha(theme::CALENDAR_MUTED_ALPHA)
        };
        if is_today {
            let side = cell.min(rows) * theme::TODAY_MARKER_DIAMETER;
            let (cx, cy) = cell_rect.center();
            ui.p.circle(cx, cy, side / 2.0, pal.primary);
            colour = pal.on_primary;
        }
        let style =
            TextStyle::new(t.font.smaller)
                .center()
                .weight(if is_today { 600.0 } else { 400.0 });
        ui.p.text(&day.day.to_string(), cell_rect, style, colour);
    }
    ui.p.opacity = opacity;
    ui.p.unclip();
}

fn resources_card(ui: &mut Ui, rect: Rect, dash: &DashState) {
    // Horizontal meters are the default. Keep the older presentations
    // available only when the user explicitly selects them in Settings.
    match ui.config.dashboard.performance_style.as_str() {
        "tiles" => resources_tiles(ui, rect, dash),
        "rings" => resources_rings(ui, rect, dash),
        _ => resources_caelestia(ui, rect, dash),
    }
}

/// Expanded system telemetry; the dashboard keeps only the three quick gauges.
fn performance_page(ui: &mut Ui, area: Rect, dash: &DashState) {
    let t = *ui.t;
    let pal = *ui.pal;
    let gap = t.spacing.medium;
    let heading_h = t.font.normal * 2.4;
    ui.p.text(
        word("performance_title"),
        Rect::new(area.x, area.y, area.w, heading_h),
        TextStyle::new(t.font.large).weight(650.0),
        pal.on_surface,
    );

    // Keep this page focused on the three actionable system indicators.
    // Network throughput remains available in the relevant system popouts,
    // rather than competing with CPU, memory and storage here.
    let body_y = area.y + heading_h + gap;
    let body_h = (area.h - heading_h - gap).max(1.0);
    resources_card(ui, Rect::new(area.x, body_y, area.w, body_h), dash);
}

fn resources_tiles(ui: &mut Ui, rect: Rect, dash: &DashState) {
    let t = *ui.t;
    let pal = *ui.pal;
    card(ui, rect, t.rounding.extra_large);
    let usage = ui.state.usage;
    let targets = [
        usage.cpu_available.then_some(usage.cpu.clamp(0.0, 1.0)),
        (usage.memory_total > 0).then_some(usage.memory().clamp(0.0, 1.0)),
        (usage.disk_total > 0).then_some(usage.disk().clamp(0.0, 1.0)),
    ];
    let values = if ui.config.dashboard.animations {
        dash.performance_values(targets, ui.now)
    } else {
        targets
    };
    let details = [
        String::new(),
        usage_pair_short(usage.memory_used, usage.memory_total),
        usage_pair_short(usage.disk_used, usage.disk_total),
    ];
    let labels = [text().cpu, text().memory, text().storage];
    let colors = [
        pal.primary,
        if targets[1].is_some_and(|v| v >= theme::PERFORMANCE_MEMORY_WARNING) {
            pal.error
        } else {
            pal.secondary
        },
        if targets[2].is_some_and(|v| v >= theme::PERFORMANCE_STORAGE_WARNING) {
            pal.error
        } else {
            pal.tertiary
        },
    ];
    let area = rect.inset(t.padding.medium);
    let gap = t.spacing.medium;
    let col_w = (area.w - gap * 2.0) / 3.0;
    for index in 0..3 {
        let col = Rect::new(area.x + index as f32 * (col_w + gap), area.y, col_w, area.h);
        ui.p.rect(
            col,
            t.rounding.large,
            pal.surface_container_high.with_alpha(theme::TILE_ALPHA),
        );
        let accent = colors[index];
        ui.p.text(
            labels[index],
            Rect::new(
                col.x + t.padding.medium,
                col.y + t.padding.medium,
                col.w - t.padding.medium * 2.0,
                t.font.normal * 1.5,
            ),
            TextStyle::new(t.font.normal).weight(600.0),
            pal.on_surface,
        );
        let pct = values[index].map_or_else(|| "—".to_string(), |v| format!("{:.0}%", v * 100.0));
        let pct_y = col.y + col.h * 0.34;
        ui.p.text(
            &pct,
            Rect::new(
                col.x + t.padding.medium,
                pct_y,
                col.w - t.padding.medium * 2.0,
                t.font.large * 1.8,
            ),
            TextStyle::new(t.font.large * 1.25).weight(650.0).center(),
            accent,
        );
        ui.p.text(
            &details[index],
            Rect::new(
                col.x + t.padding.medium,
                pct_y + t.font.large * 1.8,
                col.w - t.padding.medium * 2.0,
                t.font.smaller * 1.5,
            ),
            TextStyle::new(t.font.smaller).center(),
            pal.on_surface_variant,
        );
        let bar = Rect::new(
            col.x + t.padding.medium,
            col.bottom() - t.padding.large - t.dash_progress,
            col.w - t.padding.medium * 2.0,
            t.dash_progress,
        );
        ui.p.rect(bar, bar.h / 2.0, pal.on_surface.with_alpha(0.14));
        if let Some(value) = values[index]
            && value > 0.0
        {
            ui.p.rect(
                Rect::new(
                    bar.x,
                    bar.y,
                    (bar.w * value.clamp(0.0, 1.0)).max(bar.h),
                    bar.h,
                ),
                bar.h / 2.0,
                accent,
            );
        }
    }
}

/// What one performance card shows.
struct Meter {
    glyph: char,
    title: &'static str,
    /// The big figure.
    value: String,
    detail: String,
    accent: norbanner_theme::Color,
    /// A share of the whole, drawn as a bar, where there is one.
    level: Option<f32>,
    /// Recent samples, drawn as a graph, where they are kept.
    history: Option<([f32; 32], usize)>,
}

/// The performance cards the configuration names and this computer has, in
/// its order.
fn meters(ui: &Ui, dash: &DashState) -> Vec<Meter> {
    let pal = *ui.pal;
    let usage = ui.state.usage;
    let targets = [
        usage.cpu_available.then_some(usage.cpu.clamp(0.0, 1.0)),
        (usage.memory_total > 0).then_some(usage.memory().clamp(0.0, 1.0)),
        (usage.disk_total > 0).then_some(usage.disk().clamp(0.0, 1.0)),
    ];
    let values = if ui.config.dashboard.animations {
        dash.performance_values(targets, ui.now)
    } else {
        targets
    };
    let percent =
        |v: Option<f32>| v.map_or_else(|| "—".to_string(), |v| format!("{:.0}%", v * 100.0));
    let warn = |v: Option<f32>, limit: f32, usual| {
        if v.is_some_and(|v| v >= limit) {
            pal.error
        } else {
            usual
        }
    };
    let samples = usize::from(usage.history_len);
    ui.config
        .dashboard
        .performance_cards
        .iter()
        .filter_map(|card| {
            Some(match card.as_str() {
                "cpu" => Meter {
                    glyph: icons::MEMORY,
                    title: text().cpu,
                    value: percent(values[0]),
                    detail: usage
                        .cpu_threads
                        .map_or_else(String::new, |n| format!("{n} {}", word("logical_threads"))),
                    accent: pal.primary,
                    level: None,
                    history: Some((usage.cpu_history, samples)),
                },
                "memory" => Meter {
                    glyph: icons::MEMORY_ALT,
                    title: text().memory,
                    value: percent(values[1]),
                    detail: usage_pair_short(usage.memory_used, usage.memory_total),
                    accent: warn(targets[1], theme::PERFORMANCE_MEMORY_WARNING, pal.secondary),
                    level: None,
                    history: Some((usage.memory_history, samples)),
                },
                "storage" => Meter {
                    glyph: icons::HARD_DRIVE,
                    title: text().storage,
                    value: percent(values[2]),
                    detail: usage_pair_short(usage.disk_used, usage.disk_total),
                    accent: warn(targets[2], theme::PERFORMANCE_STORAGE_WARNING, pal.tertiary),
                    level: values[2],
                    history: None,
                },
                "network" => Meter {
                    glyph: icons::LAN,
                    title: word("perf_network"),
                    value: usage
                        .network_rx_per_second
                        .map_or_else(|| "—".to_string(), |v| format!("↓ {}", rate(v))),
                    detail: usage
                        .network_tx_per_second
                        .map_or_else(String::new, |v| format!("↑ {}", rate(v))),
                    accent: pal.primary,
                    level: None,
                    history: Some((usage.network_history, 32)),
                },
                "battery" => {
                    let battery = ui.state.battery?;
                    let level = f32::from(battery.percent) / 100.0;
                    Meter {
                        glyph: icons::POWER,
                        title: word("perf_battery"),
                        value: format!("{}%", battery.percent),
                        detail: word(if battery.charging {
                            "plug_charging"
                        } else {
                            "plug_unplugged"
                        })
                        .to_string(),
                        accent: warn(Some(1.0 - level), 0.8, pal.tertiary),
                        level: Some(level),
                        history: None,
                    }
                }
                _ => return None,
            })
        })
        .collect()
}

fn rate(bytes: u64) -> String {
    let kb = bytes as f64 / 1024.0;
    if kb >= 1024.0 {
        format!("{:.1} MB/s", kb / 1024.0)
    } else {
        format!("{kb:.0} KB/s")
    }
}

/// Cards in one row or two, graphs first and largest: as many as are turned
/// on, shaped to the room there is.
fn resources_caelestia(ui: &mut Ui, rect: Rect, dash: &DashState) {
    let t = *ui.t;
    let pal = *ui.pal;
    let meters = meters(ui, dash);
    if meters.is_empty() {
        card(ui, rect, t.rounding.extra_large);
        ui.p.text(
            word("perf_none"),
            rect,
            TextStyle::new(t.font.normal).center().wrap(),
            pal.on_surface_variant,
        );
        return;
    }
    let gap = t.spacing.medium;
    // Up to three across; five make two over three.
    let narrow = rect.w < t.font.normal * 34.0;
    let rows: &[usize] = match (meters.len(), narrow) {
        (1, _) => &[1],
        (2, _) => &[2],
        (3, false) => &[3],
        (3, true) => &[2, 1],
        (4, _) => &[2, 2],
        _ => &[2, 3],
    };
    // A lower row is a little shorter than the graphs above it.
    let weights: f32 = (0..rows.len())
        .map(|i| if i == 0 { 1.25 } else { 1.0 })
        .sum();
    let unit = (rect.h - gap * (rows.len() - 1) as f32) / weights;
    let mut meters = meters.into_iter();
    let mut y = rect.y;
    for (i, &across) in rows.iter().enumerate() {
        let h = (unit * if i == 0 { 1.25 } else { 1.0 }).max(1.0);
        let w = ((rect.w - gap * (across - 1) as f32) / across as f32).max(1.0);
        for (column, meter) in meters.by_ref().take(across).enumerate() {
            let cell = Rect::new(rect.x + column as f32 * (w + gap), y, w, h);
            meter_card(ui, cell, &meter);
        }
        y += h + gap;
    }
}

fn meter_card(ui: &mut Ui, rect: Rect, meter: &Meter) {
    let t = *ui.t;
    let pal = *ui.pal;
    card(ui, rect, t.rounding.extra_large);
    let area = rect.inset(t.padding.large);
    let badge = (t.font.normal * 2.3).min(area.h * 0.35);
    ui.p.circle(
        area.x + badge / 2.0,
        area.y + badge / 2.0,
        badge / 2.0,
        meter.accent.with_alpha(0.18),
    );
    ui.p.icon(
        meter.glyph,
        area.x + badge / 2.0,
        area.y + badge / 2.0,
        badge * 0.55,
        1.0,
        meter.accent,
    );
    let big = TextStyle::new(t.font.large * 1.1).weight(700.0);
    let (value_w, _) = ui.p.measure(&meter.value, big);
    let value_w = (value_w + 1.0).min(area.w * 0.6);
    ui.p.text(
        &meter.value,
        Rect::new(area.right() - value_w, area.y, value_w, badge),
        big,
        meter.accent,
    );
    let x = area.x + badge + t.spacing.medium;
    let w = (area.right() - value_w - t.spacing.medium - x).max(1.0);
    ui.p.text(
        meter.title,
        Rect::new(x, area.y, w, badge * 0.55),
        TextStyle::new(t.font.normal).weight(650.0),
        pal.on_surface,
    );
    ui.p.text(
        &meter.detail,
        Rect::new(x, area.y + badge * 0.55, w, badge * 0.45),
        TextStyle::new(t.font.smaller * 0.92),
        pal.on_surface_variant,
    );

    let top = area.y + badge + t.spacing.medium;
    let room = area.bottom() - top;
    if let Some((history, samples)) = meter.history {
        graph(
            ui,
            Rect::new(area.x, top, area.w, room),
            &history,
            samples,
            meter.accent,
        );
    } else if let Some(level) = meter.level {
        let h = t.dash_progress.max(6.0).min(room);
        let bar = Rect::new(area.x, area.bottom() - h, area.w, h);
        ui.p.rect(bar, h / 2.0, pal.on_surface.with_alpha(0.12));
        let filled = bar.w * level.clamp(0.0, 1.0);
        if filled > 0.0 {
            ui.p.rect(
                Rect::new(bar.x, bar.y, filled.max(h), h),
                h / 2.0,
                meter.accent,
            );
        }
    }
}

/// One thin column a sample, newest at the right; places with no sample yet
/// stay as faint stubs.
fn graph(
    ui: &mut Ui,
    rect: Rect,
    history: &[f32; 32],
    samples: usize,
    accent: norbanner_theme::Color,
) {
    if rect.h < 6.0 {
        return;
    }
    let step = rect.w / history.len() as f32;
    let w = (step * 0.62).max(1.0);
    let first = history.len().saturating_sub(samples);
    for (i, value) in history.iter().enumerate() {
        let real = i >= first;
        let h = if real {
            (rect.h * value.clamp(0.0, 1.0)).max(w)
        } else {
            w
        };
        let fill = if !real {
            accent.with_alpha(0.14)
        } else if i + 1 == history.len() {
            accent
        } else {
            accent.with_alpha(0.62)
        };
        ui.p.rect(
            Rect::new(rect.x + i as f32 * step, rect.bottom() - h, w, h),
            w / 2.0,
            fill,
        );
    }
}

fn resources_rings(ui: &mut Ui, rect: Rect, dash: &DashState) {
    let t = *ui.t;
    let pal = *ui.pal;
    card(ui, rect, t.rounding.extra_large);

    let usage = ui.state.usage;
    let s = text();
    let targets = [
        usage.cpu_available.then_some(usage.cpu.clamp(0.0, 1.0)),
        (usage.memory_total > 0).then_some(usage.memory().clamp(0.0, 1.0)),
        (usage.disk_total > 0).then_some(usage.disk().clamp(0.0, 1.0)),
    ];
    let values = if ui.config.dashboard.animations {
        dash.performance_values(targets, ui.now)
    } else {
        targets
    };
    let accents = [
        pal.primary,
        if targets[1].is_some_and(|v| v >= theme::PERFORMANCE_MEMORY_WARNING) {
            pal.error
        } else {
            pal.secondary
        },
        if targets[2].is_some_and(|v| v >= theme::PERFORMANCE_STORAGE_WARNING) {
            pal.error
        } else {
            pal.tertiary
        },
    ];
    let labels = [s.cpu, s.memory, s.storage];
    let details = [
        String::new(),
        usage_pair_short(usage.memory_used, usage.memory_total),
        usage_pair_short(usage.disk_used, usage.disk_total),
    ];

    let area = rect.inset(t.padding.medium);
    let gap = t.spacing.small;
    let usable_w = (area.w - gap * 2.0).max(1.0);
    let widths = [usable_w * 0.30, usable_w * 0.40, usable_w * 0.30];
    let ring_sweep = theme::PERFORMANCE_RING_SWEEP;
    let ring_start = (std::f32::consts::TAU - ring_sweep) / 2.0;
    let mut x = area.x;

    for index in 0..3 {
        let featured = index == 1;
        let column = Rect::new(x, area.y, widths[index], area.h);
        x += widths[index] + gap;
        let diameter = if featured {
            (column.w * 0.78).min(area.h * 0.68)
        } else {
            (column.w * 0.78).min(area.h * 0.62)
        };
        let stroke = (diameter * 0.064).max(4.0);
        let radius = (diameter - stroke) / 2.0;
        let cx = column.center().0;
        let cy = area.y + area.h * 0.48;
        let accent = accents[index];

        // One open circular gauge per metric, with rounded ends and no
        // duplicate horizontal meter competing with the main graphic.
        ui.p.arc(
            cx,
            cy,
            radius,
            ring_start,
            ring_sweep,
            stroke,
            accent.with_alpha(theme::PERFORMANCE_RING_TRACK_ALPHA),
        );
        if let Some(value) = values[index] {
            ui.p.arc(
                cx,
                cy,
                radius,
                ring_start,
                ring_sweep * value.clamp(0.0, 1.0),
                stroke,
                accent,
            );
        }

        let main = values[index].map_or_else(|| "—".to_string(), |v| format!("{:.0}%", v * 100.0));
        ui.p.text(
            &main,
            Rect::new(
                cx - radius * 0.78,
                cy - t.font.large * 0.52,
                radius * 1.56,
                t.font.large * 1.3,
            ),
            TextStyle::new(if featured {
                t.font.large * 1.1
            } else {
                t.font.normal * 1.15
            })
            .weight(600.0)
            .center(),
            accent,
        );
        ui.p.text(
            labels[index],
            Rect::new(
                cx - radius * 0.72,
                cy + t.font.large * 0.55,
                radius * 1.44,
                t.font.normal * 1.4,
            ),
            TextStyle::new(t.font.normal * 0.95).center(),
            pal.on_surface,
        );
        if !details[index].is_empty() {
            ui.p.text(
                &details[index],
                Rect::new(
                    column.x + t.padding.small,
                    cy + radius + t.spacing.small,
                    column.w - t.padding.small * 2.0,
                    t.font.smaller * 1.3,
                ),
                TextStyle::new(t.font.smaller * 0.82).center(),
                pal.on_surface_variant,
            );
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sections_have_unique_stable_ids_and_renderers() {
        let ids = Page::ALL.map(|page| page.section().id);
        for (i, id) in ids.iter().enumerate() {
            assert!(!id.is_empty());
            assert!(!ids[..i].contains(id));
            let section = Page::ALL[i].section();
            assert!(!section.title.is_empty());
            assert_ne!(section.icon, '\0');
        }
    }

    #[test]
    fn tabs_follow_settings_and_never_become_empty() {
        let mut config = norbanner_config::Config::default();
        config.dashboard.sections = vec!["weather".into(), "terminal".into()];
        assert_eq!(visible_pages(&config), [Page::Weather, Page::Terminal]);
        config.dashboard.sections.clear();
        assert_eq!(visible_pages(&config), [Page::Dashboard]);
    }

    #[test]
    fn weather_summary_width_handles_compressed_dashboard_geometry() {
        let width = weather_summary_width(120.0, 180.0);
        assert!(width.is_finite());
        assert!(width >= 1.0);
        assert!(width <= 120.0 * 0.42);

        let normal = weather_summary_width(600.0, 120.0);
        assert!((normal - 600.0 * 0.36).abs() < 0.001);
    }

    #[test]
    fn layout_follows_widget_visibility_and_size_settings() {
        let state = crate::state::SystemState::default();
        let measure = |config: &norbanner_config::Config| {
            let tokens = crate::tokens::Tokens::for_scale(config, 1.0);
            let ctx = Ctx {
                t: &tokens,
                config,
                state: &state,
            };
            (size(&ctx), layout(&ctx))
        };
        let (base, base_layout) = measure(&norbanner_config::Config::default());
        assert!(base_layout.show_media && base_layout.bongo_in_media && !base_layout.show_bongo);

        // Turning off pieces shrinks the drawer and the empty state stays valid.
        let mut config = norbanner_config::Config::default();
        config.dashboard.widgets.media = false;
        config.dashboard.widgets.shelf = false;
        config.dashboard.widgets.bongo = false;
        let (smaller, small_layout) = measure(&config);
        assert!(!small_layout.show_media && !small_layout.show_shelf && !small_layout.show_bongo);
        assert_eq!(small_layout.footer_h, 0.0);
        assert!(smaller.0 < base.0 && smaller.1 < base.1);
        let w = &mut config.dashboard.widgets;
        w.weather = false;
        w.profile = false;
        w.clock = false;
        w.calendar = false;
        w.resources = false;
        let (empty, empty_layout) = measure(&config);
        assert!(empty_layout.empty);
        assert!(empty.0 > 0.0 && empty.1 > 0.0);

        // Layout styles, sizes and spacing move the geometry.
        let mut config = norbanner_config::Config::default();
        config.dashboard.layout_style = "showcase".into();
        assert!(measure(&config).0.0 > base.0);
        let mut config = norbanner_config::Config::default();
        config.dashboard.layout_style = "compact".into();
        let (compact, _) = measure(&config);
        assert!(compact.0 < base.0 && compact.1 < base.1);
        let mut config = norbanner_config::Config::default();
        config.dashboard.media_scale = 1.5;
        assert!(measure(&config).0.0 > base.0);
        let mut config = norbanner_config::Config::default();
        config.dashboard.spacing = 1.6;
        let (wide_gap, _) = measure(&config);
        assert!(wide_gap.0 > base.0 && wide_gap.1 > base.1);
        let mut config = norbanner_config::Config::default();
        config.dashboard.bongo_scale = 1.8;
        let (_, scaled_bongo) = measure(&config);
        assert!(scaled_bongo.bongo_h > base_layout.bongo_h);

        // The cat joins the media card by default and falls back to the
        // footer when the media card is hidden.
        let mut config = norbanner_config::Config::default();
        config.dashboard.bongo_position = "media".into();
        let (_, in_media) = measure(&config);
        assert!(in_media.bongo_in_media && !in_media.show_bongo);
        config.dashboard.widgets.media = false;
        let (_, fallback) = measure(&config);
        assert!(!fallback.bongo_in_media && fallback.show_bongo);
    }

    #[test]
    fn workspace_overview_keeps_the_active_empty_desktop_visible() {
        let desktops = vec![Vec::new(), Vec::new(), vec![state::DesktopApp::default()]];
        assert_eq!(visible_workspaces(&desktops, 1), [1, 2]);
        assert_eq!(visible_workspaces(&desktops, 0), [0, 2]);
    }

    #[test]
    fn category_selection_animates_the_page_change() {
        let now = Instant::now();
        let mut dash = DashState::default();

        dash.select(Page::Weather, now);

        assert_eq!(dash.page, Page::Weather);
        assert!(dash.animating(now));
        assert!(!dash.animating(now + std::time::Duration::from_millis(300)));
    }

    #[test]
    fn calendar_month_changes_slide_and_finish() {
        let now = Instant::now();
        let dash = DashState {
            month_offset: 1,
            ..DashState::default()
        };

        assert!(dash.animating(now));
        let (progress, direction) = dash.calendar_transition(now);
        assert_eq!(direction, 1.0);
        assert!(progress < 1.0);

        let later = now + Duration::from_millis(300);
        let (progress, _) = dash.calendar_transition(later);
        assert_eq!(progress, 1.0);
        assert!(!dash.animating(later));
    }
}
