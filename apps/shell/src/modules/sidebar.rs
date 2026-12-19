//! Unified Sidebar drawer: quick system actions, system information summary,
//! and notification center integration, reusing existing shell state and
//! actions.

use norbanner_core::geom::Rect;

use crate::{
    actions::Action,
    icons,
    render::paint::TextStyle,
    ui::{Ctx, Ui},
};

const WIDTH: f32 = 340.0;

pub fn size(ui: &Ctx) -> (f32, f32) {
    let scale = (ui.t.bar_inner / 44.0).clamp(0.85, 1.35);
    let w = WIDTH * scale;
    let h = (ui.screen.height - ui.t.border * 2.0 - 40.0).max(320.0);
    (w, h)
}

pub fn draw(ui: &mut Ui, panel: Rect) {
    let t = ui.t;
    let c = t.colors;
    let pad = t.padding.large;
    let mut y = panel.y + pad;
    let w = panel.w - pad * 2.0;

    // Header
    let header = Rect::new(panel.x + pad, y, w, 32.0);
    ui.text(
        "Sidebar",
        header,
        TextStyle {
            size: t.font.size.large,
            weight: 600,
            color: c.on_surface,
            ..Default::default()
        },
    );
    let close_rect = Rect::new(header.right() - 28.0, header.y + 2.0, 28.0, 28.0);
    ui.icon(icons::CLOSE, close_rect, 18.0, c.on_surface_variant);
    ui.click(close_rect, Action::ToggleSidebar);
    y += 40.0;

    // Quick Actions section
    let qa_card = Rect::new(panel.x + pad, y, w, 72.0);
    ui.rect(qa_card, c.surface_container_high, t.rounding.normal);
    let btn_w = (w - 32.0) / 4.0;
    let actions = [
        (icons::NOTIFICATIONS, "Notif", Action::ToggleNotifications),
        (icons::NOTIFICATIONS_OFF, "DND", Action::ToggleDnd),
        (icons::SCREENSHOT, "Snip", Action::Screenshot),
        (icons::SETTINGS, "Control", Action::ToggleSession),
    ];
    for (idx, (icon, label, act)) in actions.into_iter().enumerate() {
        let bx = qa_card.x + 8.0 + idx as f32 * (btn_w + 5.0);
        let br = Rect::new(bx, qa_card.y + 8.0, btn_w, 56.0);
        let bg = if ui.hovered(br) {
            c.surface_container_highest
        } else {
            c.surface_container
        };
        ui.rect(br, bg, t.rounding.small);
        ui.icon(
            icon,
            Rect::new(br.x, br.y + 6.0, br.w, 24.0),
            20.0,
            c.primary,
        );
        ui.text(
            label,
            Rect::new(br.x, br.y + 32.0, br.w, 18.0),
            TextStyle {
                size: t.font.size.small,
                color: c.on_surface,
                align: crate::render::paint::Align::Center,
                ..Default::default()
            },
        );
        ui.click(br, act);
    }
    y += qa_card.h + t.spacing.medium;

    // System Information section
    let sys_card = Rect::new(panel.x + pad, y, w, 84.0);
    ui.rect(sys_card, c.surface_container_high, t.rounding.normal);
    ui.text(
        "System",
        Rect::new(sys_card.x + 12.0, sys_card.y + 8.0, w - 24.0, 20.0),
        TextStyle {
            size: t.font.size.small,
            weight: 600,
            color: c.primary,
            ..Default::default()
        },
    );
    let cpu = (ui.state.usage.cpu * 100.0).round() as u32;
    let mem = (ui.state.usage.memory * 100.0).round() as u32;
    let bat_text = match &ui.state.battery {
        Some(b) => format!(" · Bat {}%", b.percent),
        None => String::new(),
    };
    ui.text(
        &format!("CPU {cpu}% · Memory {mem}%{bat_text}"),
        Rect::new(sys_card.x + 12.0, sys_card.y + 34.0, w - 24.0, 24.0),
        TextStyle {
            size: t.font.size.normal,
            color: c.on_surface,
            ..Default::default()
        },
    );
    ui.click(sys_card, Action::ToggleDashboard);
    y += sys_card.h + t.spacing.medium;

    // Notifications summary section
    let notif_h = (panel.bottom() - pad - y).max(80.0);
    let notif_card = Rect::new(panel.x + pad, y, w, notif_h);
    ui.rect(notif_card, c.surface_container_high, t.rounding.normal);
    let count = ui.state.notifications.items.len();
    ui.text(
        &format!("Notifications ({count})"),
        Rect::new(notif_card.x + 12.0, notif_card.y + 10.0, w - 24.0, 22.0),
        TextStyle {
            size: t.font.size.small,
            weight: 600,
            color: c.primary,
            ..Default::default()
        },
    );
    if count == 0 {
        ui.text(
            "No new notifications",
            Rect::new(notif_card.x + 12.0, notif_card.y + 38.0, w - 24.0, 24.0),
            TextStyle {
                size: t.font.size.small,
                color: c.on_surface_variant,
                ..Default::default()
            },
        );
    } else {
        let mut ny = notif_card.y + 38.0;
        for item in ui.state.notifications.items.iter().take(4) {
            if ny + 36.0 > notif_card.bottom() - 8.0 {
                break;
            }
            ui.text(
                &item.title,
                Rect::new(notif_card.x + 12.0, ny, w - 24.0, 18.0),
                TextStyle {
                    size: t.font.size.small,
                    weight: 600,
                    color: c.on_surface,
                    ellipsis: true,
                    ..Default::default()
                },
            );
            ny += 22.0;
        }
    }
    ui.click(notif_card, Action::ToggleNotifications);
}
