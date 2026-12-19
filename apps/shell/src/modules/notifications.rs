//! Notification Center drawer: groups Windows toast notifications by app,
//! supports individual dismissal, Clear All, expandable content, and Do Not
//! Disturb mode.

use norbanner_core::geom::Rect;
use norbanner_shell::notifications::{NotificationAccess, group_by_app};

use crate::{
    actions::Action,
    icons,
    render::paint::{Align, TextStyle},
    ui::{Ctx, Ui},
};

const WIDTH: f32 = 380.0;
const MAX_HEIGHT: f32 = 540.0;

pub fn size(ui: &Ctx) -> (f32, f32) {
    let scale = (ui.t.bar_inner / 44.0).clamp(0.85, 1.35);
    let w = WIDTH * scale;
    let h = MAX_HEIGHT;
    (w, h)
}

fn intersection(a: Rect, b: Rect) -> Rect {
    let x = a.x.max(b.x);
    let y = a.y.max(b.y);
    let right = a.right().min(b.right());
    let bottom = a.bottom().min(b.bottom());
    Rect::new(x, y, (right - x).max(0.0), (bottom - y).max(0.0))
}

pub fn draw(ui: &mut Ui, panel: Rect) {
    let t = *ui.t;
    let pal = *ui.pal;
    let pad = t.padding.large;
    let state = &ui.state.notifications;

    // Header
    let header_h = 36.0;
    let header = Rect::new(panel.x + pad, panel.y + pad, panel.w - pad * 2.0, header_h);

    let title_style = TextStyle::new(t.font.large).weight(600.0);
    let title_icon = if state.dnd {
        icons::NOTIFICATIONS_OFF
    } else {
        icons::NOTIFICATIONS
    };
    ui.p.icon(
        title_icon,
        header.x + 10.0,
        header.y + header_h * 0.5,
        19.0,
        1.0,
        if state.dnd { pal.primary } else { pal.on_surface },
    );
    ui.p.text(
        "Notifications",
        Rect::new(header.x + 28.0, header.y, header.w - 28.0, header.h),
        title_style,
        pal.on_surface,
    );

    // DND toggle button
    let btn_sz = 30.0;
    let clear_w = if state.items.is_empty() { 0.0 } else { 74.0 };
    let dnd_rect = Rect::new(
        header.right() - btn_sz - if clear_w > 0.0 { clear_w + 8.0 } else { 0.0 },
        header.y + (header_h - btn_sz) * 0.5,
        btn_sz,
        btn_sz,
    );
    let dnd_bg = if state.dnd {
        pal.primary_container
    } else if ui.hovered(dnd_rect) {
        pal.surface_container_highest
    } else {
        pal.surface_container_high
    };
    ui.p.rect(dnd_rect, btn_sz * 0.5, dnd_bg);
    ui.p.icon(
        if state.dnd {
            icons::BEDTIME
        } else {
            icons::CHECK
        },
        dnd_rect.x + dnd_rect.w * 0.5,
        dnd_rect.y + dnd_rect.h * 0.5,
        18.0,
        1.0,
        if state.dnd {
            pal.on_primary_container
        } else {
            pal.on_surface_variant
        },
    );
    ui.click(dnd_rect, Action::ToggleDnd);

    if !state.items.is_empty() {
        let clear_rect = Rect::new(
            header.right() - clear_w,
            header.y + (header_h - btn_sz) * 0.5,
            clear_w,
            btn_sz,
        );
        let clear_bg = if ui.hovered(clear_rect) {
            pal.surface_container_highest
        } else {
            pal.surface_container_high
        };
        ui.p.rect(clear_rect, btn_sz * 0.5, clear_bg);
        ui.p.text(
            "Clear all",
            clear_rect,
            TextStyle {
                align: Align::Center,
                ..TextStyle::new(t.font.small).weight(500.0)
            },
            pal.primary,
        );
        ui.click(clear_rect, Action::ClearNotifications);
    }

    let body = Rect::new(
        panel.x + pad,
        header.bottom() + t.spacing.medium,
        panel.w - pad * 2.0,
        (panel.bottom() - pad) - (header.bottom() + t.spacing.medium),
    );
    if body.h <= 0.0 {
        return;
    }

    // Access / Empty states
    if let Some(access) = &state.access
        && !access.is_allowed()
    {
        let msg = match access {
            NotificationAccess::Denied => "Notification access is denied in Windows Settings.",
            NotificationAccess::Unspecified => "Notification access has not been granted yet.",
            NotificationAccess::Unsupported(_) => {
                "Windows notification listener requires app package identity."
            }
            NotificationAccess::Allowed => "",
        };
        let card = Rect::new(body.x, body.y, body.w, 88.0);
        ui.p.rect(card, t.rounding.medium, pal.surface_container_high);
        ui.p.text(
            msg,
            Rect::new(card.x + 14.0, card.y + 12.0, card.w - 28.0, 44.0),
            TextStyle::new(t.font.small).wrap(),
            pal.on_surface_variant,
        );
        if matches!(
            access,
            NotificationAccess::Denied | NotificationAccess::Unspecified
        ) {
            let retry = Rect::new(card.x + 14.0, card.bottom() - 32.0, 90.0, 24.0);
            ui.p.rect(retry, 12.0, pal.primary_container);
            ui.p.text(
                "Request",
                retry,
                TextStyle {
                    align: Align::Center,
                    ..TextStyle::new(t.font.small).weight(500.0)
                },
                pal.on_primary_container,
            );
            ui.click(retry, Action::RequestNotificationAccess);
        }
        return;
    }

    if state.items.is_empty() {
        let label = if state.dnd {
            "Do Not Disturb is on"
        } else {
            "No notifications"
        };
        ui.p.text(
            label,
            body,
            TextStyle {
                align: Align::Center,
                ..TextStyle::new(t.font.normal)
            },
            pal.on_surface_variant,
        );
        return;
    }

    let groups = group_by_app(&state.items);
    let content_height = groups.iter().fold(0.0_f32, |height, group| {
        let group_height = 28.0;
        let cards_height = group.items.iter().fold(0.0_f32, |cards, item| {
            let expanded = state.expanded.contains(&item.id);
            let card_height = if item.body.is_empty() {
                48.0
            } else if expanded {
                104.0
            } else {
                68.0
            };
            cards + card_height + t.spacing.small
        });
        height + group_height + cards_height + t.spacing.small
    });
    let max_scroll = (content_height - body.h).max(0.0);
    let scroll = state.scroll.clamp(0.0, max_scroll);
    // The wheel target covers the entire viewport, including gaps between
    // notification cards. Click targets remain higher priority.
    ui.scroll(body, Action::NotificationsScroll(0));
    ui.p.clip(body);
    let mut y = body.y - scroll;

    for group in groups {
        let group_h = 24.0;
        if y + group_h >= body.y && y <= body.bottom() {
            ui.p.text(
                &format!("{} ({})", group.app_name, group.items.len()),
                Rect::new(body.x + 4.0, y, body.w - 8.0, group_h),
                TextStyle::new(t.font.small).weight(600.0),
                pal.primary,
            );
        }
        y += group_h + 4.0;

        for item in group.items {
            let expanded = state.expanded.contains(&item.id);
            let card_h = if item.body.is_empty() {
                48.0
            } else if expanded {
                104.0
            } else {
                68.0
            };
            let card = Rect::new(body.x, y, body.w, card_h);
            if card.bottom() >= body.y && card.y <= body.bottom() {
                let bg = if ui.hovered(card) {
                    pal.surface_container_highest
                } else {
                    pal.surface_container_high
                };
                ui.p.rect(card, t.rounding.medium, bg);
                // Hit testing walks in reverse: register the parent first so
                // the dedicated dismiss target below takes precedence.
                let visible_card = intersection(card, body);
                ui.click(visible_card, Action::ToggleNotificationExpand(item.id));

                let dismiss_sz = 28.0;
                let dismiss_rect = Rect::new(
                    card.right() - dismiss_sz - 6.0,
                    card.y + 5.0,
                    dismiss_sz,
                    dismiss_sz,
                );
                ui.p.icon(
                    icons::CLOSE,
                    dismiss_rect.x + dismiss_rect.w * 0.5,
                    dismiss_rect.y + dismiss_rect.h * 0.5,
                    14.0,
                    1.0,
                    pal.on_surface_variant,
                );
                let visible_dismiss = intersection(dismiss_rect, body);
                if visible_dismiss.w > 0.0 && visible_dismiss.h > 0.0 {
                    ui.click(visible_dismiss, Action::DismissNotification(item.id));
                }

                let text_w = card.w - 48.0;
                ui.p.text(
                    &item.title,
                    Rect::new(card.x + 12.0, card.y + 8.0, text_w, 20.0),
                    TextStyle::new(t.font.normal).weight(600.0),
                    pal.on_surface,
                );
                if !item.body.is_empty() {
                    ui.p.text(
                        &item.body,
                        Rect::new(card.x + 12.0, card.y + 30.0, text_w, card_h - 38.0),
                        TextStyle::new(t.font.small).wrap(),
                        pal.on_surface_variant,
                    );
                }
            }
            y += card_h + t.spacing.small;
        }
        y += t.spacing.small;
    }
    ui.p.unclip();

    // A restrained scrollbar makes the scrollable area discoverable without
    // competing with the notification cards.
    if max_scroll > 0.0 {
        let track = Rect::new(body.right() - 4.0, body.y + 4.0, 3.0, (body.h - 8.0).max(1.0));
        let thumb_h = (track.h * body.h / content_height).clamp(28.0_f32.min(track.h), track.h);
        let travel = (track.h - thumb_h).max(0.0);
        let thumb_y = track.y + travel * (scroll / max_scroll);
        ui.p.rect(track, 1.5, pal.surface_container_highest);
        ui.p.rect(
            Rect::new(track.x, thumb_y, track.w, thumb_h),
            1.5,
            pal.primary,
        );
    }
}
