//! Notification Center drawer: groups Windows toast notifications by app,
//! supports individual dismissal, Clear All, expandable content, and Do Not
//! Disturb mode.

use norbanner_core::geom::Rect;
use norbanner_shell::notifications::{NotificationAccess, group_by_app};

use crate::{
    actions::Action,
    icons,
    render::paint::TextStyle,
    ui::{Ctx, Ui},
};

const WIDTH: f32 = 380.0;
const MAX_HEIGHT: f32 = 540.0;

pub fn size(ui: &Ctx) -> (f32, f32) {
    let scale = (ui.t.bar_inner / 44.0).clamp(0.85, 1.35);
    let w = WIDTH * scale;
    let h = MAX_HEIGHT.min(ui.screen.height * 0.78);
    (w, h)
}

pub fn draw(ui: &mut Ui, panel: Rect) {
    let t = ui.t;
    let c = t.colors;
    let pad = t.padding.large;
    let state = &ui.state.notifications;

    // Header
    let header_h = 36.0;
    let header = Rect::new(panel.x + pad, panel.y + pad, panel.w - pad * 2.0, header_h);

    let title_style = TextStyle {
        size: t.font.size.large,
        weight: 600,
        color: c.on_surface,
        ..Default::default()
    };
    ui.text("Notifications", header, title_style);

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
        c.primary_container
    } else if ui.hovered(dnd_rect) {
        c.surface_container_highest
    } else {
        c.surface_container_high
    };
    ui.rect(dnd_rect, dnd_bg, btn_sz * 0.5);
    ui.icon(
        if state.dnd {
            icons::NOTIFICATIONS_OFF
        } else {
            icons::NOTIFICATIONS
        },
        dnd_rect,
        18.0,
        if state.dnd {
            c.on_primary_container
        } else {
            c.on_surface_variant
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
            c.surface_container_highest
        } else {
            c.surface_container_high
        };
        ui.rect(clear_rect, clear_bg, btn_sz * 0.5);
        ui.text(
            "Clear all",
            clear_rect,
            TextStyle {
                size: t.font.size.small,
                weight: 500,
                color: c.primary,
                align: crate::render::paint::Align::Center,
                ..Default::default()
            },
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
    ui.wheel(panel, Action::NotificationsScroll);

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
        ui.rect(card, c.surface_container_high, t.rounding.normal);
        ui.text(
            msg,
            Rect::new(card.x + 14.0, card.y + 12.0, card.w - 28.0, 44.0),
            TextStyle {
                size: t.font.size.small,
                color: c.on_surface_variant,
                wrap: true,
                ..Default::default()
            },
        );
        if matches!(
            access,
            NotificationAccess::Denied | NotificationAccess::Unspecified
        ) {
            let retry = Rect::new(card.x + 14.0, card.bottom() - 32.0, 90.0, 24.0);
            ui.rect(retry, c.primary_container, 12.0);
            ui.text(
                "Request",
                retry,
                TextStyle {
                    size: t.font.size.small,
                    weight: 500,
                    color: c.on_primary_container,
                    align: crate::render::paint::Align::Center,
                    ..Default::default()
                },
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
        ui.text(
            label,
            body,
            TextStyle {
                size: t.font.size.normal,
                color: c.on_surface_variant,
                align: crate::render::paint::Align::Center,
                ..Default::default()
            },
        );
        return;
    }

    let groups = group_by_app(&state.items);
    let mut y = body.y - state.scroll;
    ui.push_clip(body);

    for group in groups {
        let group_h = 24.0;
        if y + group_h >= body.y && y <= body.bottom() {
            ui.text(
                &format!("{} ({})", group.app_name, group.items.len()),
                Rect::new(body.x + 4.0, y, body.w - 8.0, group_h),
                TextStyle {
                    size: t.font.size.small,
                    weight: 600,
                    color: c.primary,
                    ..Default::default()
                },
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
                    c.surface_container_highest
                } else {
                    c.surface_container_high
                };
                ui.rect(card, bg, t.rounding.normal);

                let dismiss_sz = 22.0;
                let dismiss_rect = Rect::new(
                    card.right() - dismiss_sz - 8.0,
                    card.y + 8.0,
                    dismiss_sz,
                    dismiss_sz,
                );
                ui.icon(icons::CLOSE, dismiss_rect, 14.0, c.on_surface_variant);
                ui.click(dismiss_rect, Action::DismissNotification(item.id));

                let text_w = card.w - 42.0;
                ui.text(
                    &item.title,
                    Rect::new(card.x + 12.0, card.y + 8.0, text_w, 20.0),
                    TextStyle {
                        size: t.font.size.normal,
                        weight: 600,
                        color: c.on_surface,
                        ellipsis: true,
                        ..Default::default()
                    },
                );
                if !item.body.is_empty() {
                    ui.text(
                        &item.body,
                        Rect::new(card.x + 12.0, card.y + 30.0, text_w, card_h - 38.0),
                        TextStyle {
                            size: t.font.size.small,
                            color: c.on_surface_variant,
                            wrap: true,
                            ellipsis: !expanded,
                            ..Default::default()
                        },
                    );
                }
                ui.click(card, Action::ToggleNotificationExpand(item.id));
            }
            y += card_h + t.spacing.small;
        }
        y += t.spacing.small;
    }

    ui.pop_clip();
}
