//! The Control Center: one sheet with Keep Awake, the Screen Recorder, the
//! saved recordings and the quick toggles.

use std::{
    cell::RefCell,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use norbanner_core::geom::Rect;
use norbanner_shell::quick_toggles::{ToggleKind, ToggleValue};
use norbanner_theme::Color;

use super::style::{BADGE, BUTTON, EDGE, GAP, Look, PAD, RADIUS};
use crate::{
    actions::Action,
    icons,
    render::paint::TextStyle,
    screen_recorder::{AudioSources, RecorderSource, RecorderStatus, Recording},
    state::SystemState,
    strings::word,
    ui::Ui,
};

/// A card's badge line, and the space before what follows it.
const HEAD: f32 = BADGE;
const STEP: f32 = 10.0;
const HISTORY_HEAD: f32 = 22.0;
const ROW: f32 = 34.0;
const ROW_GAP: f32 = 4.0;
const TITLE: f32 = 18.0;
const TOGGLE: f32 = 44.0;
const LABEL: f32 = 16.0;
/// Recordings shown without scrolling.
pub const RECORDINGS: usize = 3;

const KEEP: f32 = PAD + HEAD + STEP + HEAD + STEP + CHIP + PAD;
/// A choice of how long to stay awake.
const CHIP: f32 = 28.0;
/// Those choices, in minutes; `None` is until switched off.
const AWAKE_TIMES: [(&str, Option<u32>); 5] = [
    ("30 m", Some(30)),
    ("1 h", Some(60)),
    ("2 h", Some(120)),
    ("4 h", Some(240)),
    ("\u{221e}", None),
];
/// The recorder's card without its recordings.
const RECORDER: f32 = PAD + HEAD + STEP + BUTTON + PAD;
const TOGGLES: f32 = PAD + TITLE + GAP + TOGGLE + 4.0 + LABEL + PAD;
/// Everything but the recordings.
const FIXED: f32 = KEEP + RECORDER + TOGGLES + 2.0 * GAP;

const fn history_height(rows: usize) -> f32 {
    STEP + HISTORY_HEAD + rows as f32 * ROW + (rows - 1) as f32 * ROW_GAP
}

/// The panel's height with nothing left out.
pub const HEIGHT: f32 = 2.0 * EDGE + FIXED + history_height(RECORDINGS);

/// How many recording rows fit in `content` high; `None` leaves the whole
/// list out.
fn history_rows(content: f32) -> Option<usize> {
    let room = content - FIXED - STEP - HISTORY_HEAD;
    let rows = ((room + ROW_GAP) / (ROW + ROW_GAP)).floor();
    (rows >= 1.0).then(|| (rows as usize).min(RECORDINGS))
}

fn now_unix() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

pub fn age(then: i64, now: i64) -> String {
    let age = now.saturating_sub(then).max(0);
    match age {
        0..=59 => word("age_now").into(),
        60..=3599 => word("age_minutes").replace("{}", &(age / 60).to_string()),
        3600..=86399 => word("age_hours").replace("{}", &(age / 3600).to_string()),
        _ => word("age_days").replace("{}", &(age / 86400).to_string()),
    }
}

fn file_size(bytes: u64) -> String {
    const MB: f64 = 1024.0 * 1024.0;
    let mb = bytes as f64 / MB;
    if mb >= 1024.0 {
        format!("{:.1} GB", mb / 1024.0)
    } else if mb >= 1.0 {
        format!("{mb:.0} MB")
    } else {
        format!("{} KB", (bytes / 1024).max(1))
    }
}

fn clock(seconds: u64) -> String {
    if seconds >= 3600 {
        format!(
            "{}:{:02}:{:02}",
            seconds / 3600,
            seconds / 60 % 60,
            seconds % 60
        )
    } else {
        format!("{:02}:{:02}", seconds / 60, seconds % 60)
    }
}

fn row_of(area: Rect, y: f32, h: f32, count: usize) -> impl Iterator<Item = Rect> {
    let w = ((area.w - GAP * (count as f32 - 1.0)) / count as f32).max(1.0);
    (0..count).map(move |i| Rect::new(area.x + i as f32 * (w + GAP), y, w, h))
}

pub fn draw(ui: &mut Ui<'_, '_>, look: &Look, drawer: Rect, state: &SystemState) {
    let area = look.area(ui, drawer);

    let keep = Rect::new(area.x, area.y, area.w, KEEP);
    look.card(ui, keep);
    keep_awake(ui, look, keep.inset(PAD), state);

    let rows = history_rows(area.h);
    let height = RECORDER + rows.map_or(0.0, history_height);
    let card = Rect::new(area.x, keep.bottom() + GAP, area.w, height);
    look.card(ui, card);
    recorder(ui, look, card.inset(PAD), rows, state);

    let toggles = Rect::new(area.x, card.bottom() + GAP, area.w, TOGGLES);
    look.card(ui, toggles);
    quick(ui, look, toggles.inset(PAD), state);
}

/// A badge, a title and a line under it; `trailing` is kept free at the right.
fn head(
    ui: &mut Ui<'_, '_>,
    look: &Look,
    line: Rect,
    (glyph, active): (char, bool),
    title: &str,
    (status, colour): (&str, Color),
    trailing: f32,
) {
    let font = ui.t.font.small;
    look.badge(ui, Rect::new(line.x, line.y, BADGE, BADGE), glyph, active);
    let x = line.x + BADGE + 12.0;
    let w = (line.right() - x - trailing).max(1.0);
    ui.p.text(
        title,
        Rect::new(x, line.y + 2.0, w, 19.0),
        TextStyle::new(font).weight(600.0),
        look.text,
    );
    ui.p.text(
        status,
        Rect::new(x, line.y + 21.0, w, 17.0),
        TextStyle::new(font * 0.82),
        colour,
    );
}

fn keep_awake(ui: &mut Ui<'_, '_>, look: &Look, area: Rect, state: &SystemState) {
    let sleep = state.keep_awake.prevent_sleep;
    let display = state.keep_awake.keep_display_on;
    let lines = [
        (
            icons::BEDTIME,
            word("cc_keep_awake"),
            sleep,
            (word("cc_sleep_off"), word("cc_sleep_on")),
            Action::KeepAwakeSleep(!sleep),
        ),
        (
            icons::BRIGHTNESS_HIGH,
            word("cc_keep_display"),
            display,
            (word("cc_display_stays"), word("cc_display_off")),
            Action::KeepAwakeDisplay(!display),
        ),
    ];
    for (i, (glyph, title, on, (yes, no), action)) in lines.into_iter().enumerate() {
        let line = Rect::new(area.x, area.y + i as f32 * (HEAD + STEP), area.w, HEAD);
        // With a time chosen, the first switch that is on says what is left.
        let left = state
            .keep_awake_timer
            .filter(|_| on && (i == 0 || !sleep))
            .map(|(_, until)| {
                let left = until.saturating_duration_since(ui.now).as_secs();
                word("cc_awake_left").replace("{}", &clock(left))
            });
        let status = if state.keep_awake_failed {
            (word("cc_refused"), look.error)
        } else if let Some(left) = &left {
            (left.as_str(), look.dim)
        } else {
            (if on { yes } else { no }, look.dim)
        };
        head(ui, look, line, (glyph, on), title, status, 56.0);
        let track = Rect::new(line.right() - 46.0, line.y + 7.0, 46.0, 26.0);
        look.switch(ui, track, on, action);
    }

    let y = area.y + 2.0 * (HEAD + STEP);
    let chosen = state.keep_awake_timer.map(|(minutes, _)| minutes);
    let font = ui.t.font.small;
    for ((label, minutes), rect) in
        AWAKE_TIMES
            .into_iter()
            .zip(row_of(area, y, CHIP, AWAKE_TIMES.len()))
    {
        let on = (sleep || display) && chosen == minutes;
        let (fill, ink) = if on {
            (look.accent, look.on_accent)
        } else {
            (look.tile, look.text)
        };
        ui.p.rect(rect, CHIP / 2.0, fill);
        ui.button(rect, CHIP / 2.0, ink, Action::KeepAwakeFor(minutes));
        ui.p.text(
            label,
            rect,
            TextStyle::new(font * 0.82).weight(600.0).center(),
            ink,
        );
    }
}

fn recorder(
    ui: &mut Ui<'_, '_>,
    look: &Look,
    area: Rect,
    rows: Option<usize>,
    state: &SystemState,
) {
    use RecorderStatus::*;
    let font = ui.t.font.small;
    let recorder = &state.recorder;
    let recording = match recorder.source {
        RecorderSource::Display => word("cc_rec_screen"),
        RecorderSource::Window => word("cc_rec_window"),
        RecorderSource::Region => word("cc_rec_region"),
    };
    let (status, colour) = match recorder.status {
        Idle | Cancelled => (word("cc_ready").to_string(), look.dim),
        Starting => (word("cc_choosing").to_string(), look.dim),
        Recording => (recording.to_string(), look.dim),
        Paused => (word("cc_paused").to_string(), look.dim),
        Finalizing => (word("cc_saving").to_string(), look.dim),
        Completed => (word("cc_saved").to_string(), look.accent),
        Failed => (
            recorder.error.as_ref().map_or_else(
                || word("cc_failed").to_string(),
                |error| format!("{}: {error}", word("cc_toggle_failed")),
            ),
            look.error,
        ),
    };
    let live = matches!(recorder.status, Recording | Paused);
    let line = Rect::new(area.x, area.y, area.w, HEAD);
    let choosing = matches!(recorder.status, Idle | Completed | Cancelled | Failed);
    head(
        ui,
        look,
        line,
        (icons::MOVIE, live),
        word("cc_recorder"),
        (&status, colour),
        if choosing { 72.0 } else { 0.0 },
    );
    // What the next recording hears.
    if choosing {
        let AudioSources { system, microphone } = state.record_audio;
        let mic = Rect::new(line.right() - 32.0, line.y + 4.0, 32.0, 32.0);
        let speakers = Rect::new(mic.x - 36.0, mic.y, 32.0, 32.0);
        for (rect, on, glyph, action) in [
            (
                speakers,
                system,
                if system {
                    icons::VOLUME_UP
                } else {
                    icons::VOLUME_OFF
                },
                Action::RecordSystemAudio(!system),
            ),
            (
                mic,
                microphone,
                icons::MIC,
                Action::RecordMicrophone(!microphone),
            ),
        ] {
            let (fill, ink) = if on {
                (look.accent, look.on_accent)
            } else {
                (look.tile, look.dim)
            };
            look.round(ui, rect, glyph, fill, ink, action);
        }
    }

    let y = line.bottom() + STEP;
    let pill = Rect::new(area.x, y, area.w, BUTTON);
    match recorder.status {
        Idle | Completed | Cancelled | Failed => {
            let sources = [
                (word("cc_screen"), RecorderSource::Display),
                (word("cc_window"), RecorderSource::Window),
                (word("cc_region"), RecorderSource::Region),
            ];
            for ((label, source), rect) in sources.into_iter().zip(row_of(area, y, BUTTON, 3)) {
                look.button(ui, rect, None, label, Action::ScreenRecorderStart(source));
            }
        }
        Recording | Paused => {
            let paused = recorder.status == Paused;
            // REC or PAUSED, and how long it has run.
            let (word, fill, ink) = if paused {
                (word("cc_paused_chip"), look.tonal, look.on_tonal)
            } else {
                ("REC", look.error, look.on_error)
            };
            let style = TextStyle::new(font * 0.78).weight(700.0);
            let (w, _) = ui.p.measure(word, style);
            let chip = Rect::new(area.x, y + 6.0, w.ceil() + 20.0, 24.0);
            ui.p.rect(chip, 12.0, fill);
            ui.p.text(word, chip, style.center(), ink);
            let side = BUTTON;
            let discard = Rect::new(area.right() - side, y, side, side);
            let stop = Rect::new(discard.x - GAP - side, y, side, side);
            let pause = Rect::new(stop.x - GAP - side, y, side, side);
            ui.p.text(
                &clock(recorder.elapsed.as_secs()),
                Rect::new(
                    chip.right() + 10.0,
                    y,
                    (pause.x - chip.right() - 16.0).max(1.0),
                    BUTTON,
                ),
                TextStyle::new(font * 1.05).weight(700.0),
                look.text,
            );
            let (glyph, action) = if paused {
                (icons::PLAY_ARROW, Action::ScreenRecorderResume)
            } else {
                (icons::PAUSE, Action::ScreenRecorderPause)
            };
            look.round(ui, pause, glyph, look.tonal, look.on_tonal, action);
            look.round(
                ui,
                stop,
                icons::CHECK,
                look.accent,
                look.on_accent,
                Action::ScreenRecorderStop,
            );
            look.round(
                ui,
                discard,
                icons::DELETE,
                look.tile,
                look.error,
                Action::ScreenRecorderCancel,
            );
        }
        Starting => look.button(
            ui,
            pill,
            Some(icons::CLOSE),
            word("cc_cancel"),
            Action::ScreenRecorderCancel,
        ),
        Finalizing => ui.p.text(
            word("cc_writing"),
            pill,
            TextStyle::new(font * 0.9).center(),
            look.dim,
        ),
    }
    if let Some(rows) = rows {
        history(ui, look, area, pill.bottom() + STEP, rows, state);
    }
}

fn history(ui: &mut Ui<'_, '_>, look: &Look, area: Rect, y: f32, rows: usize, state: &SystemState) {
    let font = ui.t.font.small;
    ui.p.text(
        word("cc_recordings"),
        Rect::new(area.x, y, area.w - 30.0, HISTORY_HEAD),
        TextStyle::new(font * 0.9).weight(600.0),
        look.dim,
    );
    ui.icon_button(
        Rect::new(area.right() - 24.0, y - 1.0, 24.0, 24.0),
        icons::FOLDER,
        16.0,
        0.0,
        None,
        look.dim,
        Action::OpenRecordingsFolder,
    );
    let y = y + HISTORY_HEAD;
    let message = |ui: &mut Ui<'_, '_>, text: &str, colour| {
        ui.p.text(
            text,
            Rect::new(area.x, y, area.w, ROW),
            TextStyle::new(font * 0.85),
            colour,
        );
    };
    match &state.recordings {
        None => message(ui, word("cc_loading"), look.dim),
        Some(Err(error)) => message(ui, error, look.error),
        Some(Ok(found)) if found.is_empty() => message(ui, word("cc_no_recordings"), look.dim),
        Some(Ok(found)) => {
            let now = now_unix();
            for (i, recording) in found.iter().take(rows).enumerate() {
                let rect = Rect::new(area.x, y + i as f32 * (ROW + ROW_GAP), area.w, ROW);
                recording_row(ui, look, rect, recording, now);
            }
        }
    }
}

fn recording_row(ui: &mut Ui<'_, '_>, look: &Look, rect: Rect, item: &Recording, now: i64) {
    let font = ui.t.font.small;
    ui.p.rect(rect, RADIUS, look.tile);
    let when = if now.saturating_sub(item.modified) < 60 {
        word("cc_just_recorded").to_string()
    } else {
        age(item.modified, now)
    };
    let words = (rect.w - 12.0 - 98.0).max(1.0);
    let style = TextStyle::new(font * 0.85).weight(600.0);
    let (w, _) = ui.p.measure(&when, style);
    ui.p.text(
        &when,
        Rect::new(rect.x + 12.0, rect.y, words, rect.h),
        style,
        look.text,
    );
    ui.p.text(
        &file_size(item.bytes),
        Rect::new(
            rect.x + 20.0 + w,
            rect.y,
            (words - w - 8.0).max(1.0),
            rect.h,
        ),
        TextStyle::new(font * 0.76),
        look.dim,
    );
    let show = Rect::new(rect.right() - 32.0, rect.y + 3.0, 28.0, 28.0);
    let play = Rect::new(show.x - 30.0, show.y, 28.0, 28.0);
    for (at, glyph, action) in [
        (play, icons::PLAY_ARROW, Action::OpenPath(item.path.clone())),
        (
            show,
            icons::FOLDER,
            Action::ShowRecording(item.path.clone()),
        ),
    ] {
        ui.icon_button(at, glyph, 16.0, 0.0, None, look.text, action);
    }
    ui.icon_button(
        Rect::new(play.x - 30.0, play.y, 28.0, 28.0),
        icons::DELETE,
        16.0,
        0.0,
        None,
        look.error,
        Action::DeleteRecording(item.path.clone()),
    );
}

fn quick(ui: &mut Ui<'_, '_>, look: &Look, area: Rect, state: &SystemState) {
    let font = ui.t.font.small;
    ui.p.text(
        word("cc_toggles"),
        Rect::new(area.x, area.y, area.w, TITLE),
        TextStyle::new(font * 0.95).weight(600.0),
        look.text,
    );
    let kinds = [
        ToggleKind::Wifi,
        ToggleKind::Bluetooth,
        ToggleKind::Microphone,
        ToggleKind::Focus,
        ToggleKind::WindowsSettings,
    ];
    let mut cells = row_of(area, area.y + TITLE + GAP, TOGGLE, kinds.len() + 1);
    for (kind, rect) in kinds.into_iter().zip(cells.by_ref()) {
        toggle(ui, look, rect, kind, state, font);
    }
    if let Some(rect) = cells.next() {
        game_mode(ui, look, rect, state.game_mode, font);
    }
}

/// How long a switch takes to turn over.
const TURN: Duration = Duration::from_millis(220);

thread_local! {
    /// Each switch as last drawn, and when it turned.
    static TURNS: RefCell<Vec<(&'static str, bool, Option<Instant>)>> =
        const { RefCell::new(Vec::new()) };
}

/// How far the switch `name` is towards on, from 0 to 1: it travels there
/// after a change, and is simply there when first seen.
fn turned(name: &'static str, on: bool, now: Instant) -> f32 {
    TURNS.with_borrow_mut(|turns| {
        let at = turns.iter().position(|turn| turn.0 == name);
        let at = at.unwrap_or_else(|| {
            turns.push((name, on, None));
            turns.len() - 1
        });
        let turn = &mut turns[at];
        if turn.1 != on {
            (turn.1, turn.2) = (on, Some(now));
        }
        let gone = turn.2.map_or(1.0, |since| {
            (now.saturating_duration_since(since).as_secs_f32() / TURN.as_secs_f32()).min(1.0)
        });
        let eased = 1.0 - (1.0 - gone).powi(3);
        if on { eased } else { 1.0 - eased }
    })
}

/// Whether a switch is still turning over, so frames are wanted.
pub fn settling(now: Instant) -> bool {
    TURNS.with_borrow(|turns| {
        turns
            .iter()
            .filter_map(|turn| turn.2)
            .any(|since| now.saturating_duration_since(since) < TURN + TURN / 4)
    })
}

/// The shell's own switch, drawn like Windows' toggles beside it.
fn game_mode(ui: &mut Ui<'_, '_>, look: &Look, rect: Rect, on: bool, font: f32) {
    let part = turned("game", on, ui.now);
    let radius = rect.h / 2.0 + (RADIUS - rect.h / 2.0) * part;
    let fill = look.tile.mix(look.accent, part);
    let ink = look.text.mix(look.on_accent, part);
    ui.p.rect(rect, radius, fill);
    ui.button(rect, radius, ink, Action::ToggleGameMode);
    let (cx, cy) = rect.center();
    ui.p.icon(
        icons::SPORTS_ESPORTS,
        cx,
        cy,
        21.0,
        if on { 1.0 } else { 0.0 },
        ink,
    );
    ui.p.text(
        word("cc_game"),
        Rect::new(rect.x - 3.0, rect.bottom() + 4.0, rect.w + 6.0, LABEL),
        TextStyle::new(font * 0.74).weight(600.0).center(),
        look.dim,
    );
}

fn toggle(
    ui: &mut Ui<'_, '_>,
    look: &Look,
    rect: Rect,
    kind: ToggleKind,
    state: &SystemState,
    font: f32,
) {
    let view = state.quick_toggles.view(kind);
    let on = matches!(view.value, ToggleValue::State { on: true });
    let off = matches!(view.value, ToggleValue::State { on: false });
    let gone = matches!(view.value, ToggleValue::Unavailable);
    let (glyph, label) = match kind {
        ToggleKind::Wifi if off || gone => (icons::WIFI_OFF, "Wi-Fi"),
        ToggleKind::Wifi => (icons::SIGNAL_WIFI_4_BAR, "Wi-Fi"),
        ToggleKind::Bluetooth if off || gone => (icons::BLUETOOTH_DISABLED, "Bluetooth"),
        ToggleKind::Bluetooth => (icons::BLUETOOTH, "Bluetooth"),
        ToggleKind::Microphone => (icons::MIC, word("cc_mic")),
        ToggleKind::Focus => (icons::BEDTIME, word("cc_focus")),
        ToggleKind::WindowsSettings => (icons::SETTINGS, word("cc_settings")),
    };
    let fade = if gone { 0.45 } else { 1.0 };
    // A pill when off; its corners tighten and it fills when on.
    let part = turned(label, on, ui.now);
    let radius = rect.h / 2.0 + (RADIUS - rect.h / 2.0) * part;
    ui.p.rect(rect, radius, look.tile.fade(fade).mix(look.accent, part));
    let ink = look.text.fade(fade).mix(look.on_accent, part);
    if !view.busy && !gone {
        ui.button(rect, radius, ink, Action::QuickToggle(kind));
    }
    let (cx, cy) = rect.center();
    ui.p.icon(
        if view.busy { icons::CACHED } else { glyph },
        cx,
        cy,
        21.0,
        if on { 1.0 } else { 0.0 },
        ink,
    );
    // A shortcut opens Windows' own page: it has no state to show.
    if matches!(view.value, ToggleValue::SettingsShortcut) {
        ui.p.icon(
            icons::OPEN_IN_NEW,
            rect.right() - 11.0,
            rect.y + 11.0,
            9.0,
            0.0,
            look.dim,
        );
    }
    let (words, colour) = if view.failed {
        (word("cc_toggle_failed"), look.error)
    } else {
        (label, look.dim.fade(fade))
    };
    ui.p.text(
        words,
        Rect::new(rect.x - 3.0, rect.bottom() + 4.0, rect.w + 6.0, LABEL),
        TextStyle::new(font * 0.74).weight(600.0).center(),
        colour,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recordings_give_way_on_short_screens() {
        let full = HEIGHT - 2.0 * EDGE;
        assert_eq!(history_rows(full), Some(RECORDINGS));
        assert_eq!(history_rows(full - ROW), Some(RECORDINGS - 1));
        assert_eq!(history_rows(FIXED), None);
    }

    #[test]
    fn times_and_sizes_are_short() {
        assert_eq!(clock(65), "01:05");
        assert_eq!(clock(3_661), "1:01:01");
        assert_eq!(age(100, 130), "now");
        assert_eq!(age(0, 7_200), "2h ago");
        assert_eq!(file_size(5 * 1024 * 1024), "5 MB");
        assert_eq!(file_size(10), "1 KB");
    }
}
