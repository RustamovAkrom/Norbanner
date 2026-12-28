//! The notification centre, beside the bar's bell: what Norbanner told the
//! user, the newest first, each with a button to take it off, and a way to
//! Windows' own centre, which has the other apps' notifications.

use norbanner_core::geom::Rect;
use norbanner_theme::Color;

use crate::{
    actions::Action,
    icons,
    inbox::{Entry, Kind, ago, now},
    modules::wifi::pill,
    render::paint::TextStyle,
    strings::word,
    ui::{Ctx, Ui},
};

/// The most rows at once; the wheel goes on to the others.
pub const ROWS: usize = 6;

fn header_height(ctx: &Ctx) -> f32 {
    ctx.t.font.normal * 2.6
}

fn row_height(ctx: &Ctx) -> f32 {
    ctx.t.font.normal * 4.4
}

fn button_height(ctx: &Ctx) -> f32 {
    ctx.t.font.normal * 2.5
}

pub fn size(ctx: &Ctx) -> (f32, f32) {
    let t = ctx.t;
    // Room for the drawing and the words when it is empty.
    let rows = match ctx.state.inbox.entries.len() {
        0 => 1.8,
        n => n.min(ROWS) as f32,
    };
    (
        t.font.normal * 26.0 + t.padding.medium * 2.0,
        header_height(ctx)
            + rows * row_height(ctx)
            + t.spacing.medium
            + button_height(ctx)
            + t.padding.medium * 2.0,
    )
}

fn look(kind: Kind, ui: &Ui) -> (char, Color) {
    let pal = ui.pal;
    match kind {
        Kind::Done => (icons::CHECK, pal.primary),
        Kind::Info => (icons::NOTIFICATIONS, pal.tertiary),
        Kind::Failed => (icons::ERROR, pal.error),
        Kind::Timer => (icons::TIMER, pal.tertiary),
        Kind::Charger => (icons::POWER, pal.primary),
        Kind::LowBattery => (icons::BATTERY_ALERT, pal.error),
        Kind::Update => (icons::DEPLOYED_CODE, pal.primary),
    }
}

pub fn draw(ui: &mut Ui, rect: Rect) {
    let t = *ui.t;
    let pal = *ui.pal;
    let ctx = ui.ctx();
    let (header_h, row_h, button_h) = (header_height(&ctx), row_height(&ctx), button_height(&ctx));
    let area = rect.inset(t.padding.medium);
    let state = ui.state;
    let inbox = &state.inbox;

    let header = Rect::new(area.x, area.y, area.w, header_h - t.spacing.small);
    ui.p.text(
        word("inbox_title"),
        Rect::new(
            header.x + t.spacing.small,
            header.y,
            header.w * 0.6,
            header.h,
        ),
        TextStyle::new(t.font.normal * 1.05).weight(700.0),
        pal.on_surface,
    );
    if !inbox.entries.is_empty() {
        let style = TextStyle::new(t.font.small).weight(650.0).center();
        let label = word("inbox_clear");
        let w = ui.p.measure(label, style).0 + t.padding.large * 1.5;
        let clear = Rect::new(header.right() - w, header.y, w, header.h);
        ui.button(clear, clear.h / 2.0, pal.primary, Action::InboxClear);
        ui.p.text(label, clear, style, pal.primary);
    }

    let list = Rect::new(
        area.x,
        area.y + header_h,
        area.w,
        area.h - header_h - button_h - t.spacing.medium,
    );
    if inbox.entries.is_empty() {
        let (cx, _) = list.center();
        let icon = t.font.normal * 2.6;
        let y = list.center().1 - t.font.normal * 1.2;
        ui.p.icon(icons::NOTIFICATIONS, cx, y, icon, 0.0, pal.outline);
        ui.p.text(
            word("inbox_empty"),
            Rect::new(list.x, y + icon * 0.7, list.w, t.font.normal * 1.6),
            TextStyle::new(t.font.normal).center(),
            pal.on_surface_variant,
        );
    }
    let first = first_row(inbox.first, inbox.entries.len());
    let now = now();
    for (n, entry) in inbox.entries.iter().skip(first).take(ROWS).enumerate() {
        let at = Rect::new(list.x, list.y + row_h * n as f32, list.w, row_h - 4.0);
        row(ui, at, entry, now);
    }
    if inbox.entries.len() > ROWS {
        ui.scroll(list, Action::InboxScroll(0));
        // Where in the list this is.
        let track = Rect::new(rect.right() - 6.0, list.y, 2.5, list.h - 4.0);
        let part = ROWS as f32 / inbox.entries.len() as f32;
        let from = first as f32 / inbox.entries.len() as f32;
        ui.p.rect(
            Rect::new(track.x, track.y + track.h * from, track.w, track.h * part),
            1.25,
            pal.outline.with_alpha(0.6),
        );
    }

    let button = Rect::new(area.x, area.bottom() - button_h, area.w, button_h);
    pill(
        ui,
        button,
        word("inbox_windows"),
        true,
        Action::OpenWindowsNotifications,
    );
}

/// The first row, never so far that the last page is not full.
pub fn first_row(wanted: usize, count: usize) -> usize {
    wanted.min(count.saturating_sub(ROWS))
}

fn row(ui: &mut Ui, at: Rect, entry: &Entry, now: u64) {
    let t = *ui.t;
    let pal = *ui.pal;
    let radius = t.rounding.medium;
    let fresh = ui.state.inbox.is_fresh(entry);
    let (glyph, ink) = look(entry.kind, ui);
    ui.p.rect(at, radius, ui.layer);
    if fresh {
        ui.p.rect(at, radius, ink.with_alpha(0.1));
    }
    // A newer version, while it waits, installs from here.
    if entry.kind == Kind::Update && ui.state.update.is_some() {
        ui.button(at, radius, pal.on_surface, Action::InstallUpdate);
    }
    let pad = t.spacing.medium;
    let dot = t.font.normal * 2.3;
    let (cx, cy) = (at.x + pad + dot / 2.0, at.center().1);
    ui.p.circle(cx, cy, dot / 2.0, ink.with_alpha(0.16));
    ui.p.icon(glyph, cx, cy, dot * 0.6, 1.0, ink);

    let side = t.font.normal * 1.9;
    let close = Rect::new(at.right() - side - 4.0, at.y + 4.0, side, side);
    let time = ago(entry.when, now);
    let time_style = TextStyle::new(t.font.small * 0.92);
    let time_w = ui.p.measure(&time, time_style).0 + 4.0;
    let x = at.x + pad * 2.0 + dot;
    let title_h = t.font.normal * 1.45;
    let line = t.font.small * 1.35;
    let words = close.x - x - t.spacing.small;
    let lines = if entry.body.is_empty() {
        0.0
    } else {
        let style = TextStyle::new(t.font.small);
        if ui.p.measure(&entry.body, style).0 > words {
            2.0
        } else {
            1.0
        }
    };
    let y = cy - (title_h + line * lines) / 2.0;
    ui.p.text(
        &entry.title,
        Rect::new(x, y, words - time_w - t.spacing.small, title_h),
        TextStyle::new(t.font.normal).weight(650.0),
        pal.on_surface,
    );
    ui.p.text(
        &time,
        Rect::new(close.x - time_w - 2.0, y, time_w, title_h),
        time_style,
        pal.on_surface_variant,
    );
    if lines > 0.0 {
        ui.p.text(
            &entry.body,
            Rect::new(x, y + title_h, words, line * lines + 2.0),
            TextStyle::new(t.font.small).wrap(),
            pal.on_surface_variant,
        );
    }
    ui.icon_button(
        close,
        icons::CLOSE,
        t.icon.small * 0.8,
        0.0,
        None,
        pal.on_surface_variant,
        Action::InboxRemove(entry.id),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scrolling_stops_at_the_last_full_page() {
        assert_eq!(first_row(3, 4), 0);
        assert_eq!(first_row(3, 20), 3);
        assert_eq!(first_row(19, 20), 20 - ROWS);
    }
}
