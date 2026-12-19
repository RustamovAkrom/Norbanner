//! Unified Caelestia-style Sidebar drawer: Notifications list, Keep Awake,
//! Screen Capture, and Quick Toggles, reusing existing shell state and
//! actions.

use norbanner_core::geom::Rect;
use norbanner_shell::notifications::group_by_app;

use crate::{
    actions::Action,
    icons,
    render::paint::{Align, TextStyle},
    ui::{Ctx, Ui},
};

const WIDTH: f32 = 380.0;

pub fn size(ui: &Ctx) -> (f32, f32) {
    let scale = (ui.t.bar_inner / 44.0).clamp(0.85, 1.35);
    let w = WIDTH * scale;
    let h = 680.0;
    (w, h)
}

pub fn draw(ui: &mut Ui, panel: Rect) {
    let t = *ui.t;
    let pal = *ui.pal;
    let pad = t.padding.large;
    let mut y = panel.y + pad;
    let w = panel.w - pad * 2.0;

    // 1. Notifications section (top, Caelestia-style)
    let notif_h = (panel.h - pad * 2.0 - 270.0).max(200.0);
    let notif_card = Rect::new(panel.x + pad, y, w, notif_h);
    ui.p.rect(notif_card, t.rounding.large, pal.surface_container_high);

    let count = ui.state.notifications.items.len();
    ui.p.text(
        &format!("{count} notifications"),
        Rect::new(notif_card.x + 14.0, notif_card.y + 10.0, w - 28.0, 22.0),
        TextStyle::new(t.font.small).weight(500.0),
        pal.on_surface_variant,
    );

    if count == 0 {
        ui.p.text(
            if ui.state.notifications.dnd {
                "Do Not Disturb is on"
            } else {
                "No notifications"
            },
            Rect::new(notif_card.x + 14.0, notif_card.y + 42.0, w - 28.0, 24.0),
            TextStyle::new(t.font.small),
            pal.on_surface_variant,
        );
    } else {
        let mut ny = notif_card.y + 38.0;
        for group in group_by_app(&ui.state.notifications.items)
            .into_iter()
            .take(4)
        {
            if ny + 52.0 > notif_card.bottom() - 10.0 {
                break;
            }
            let item_card = Rect::new(notif_card.x + 10.0, ny, w - 20.0, 48.0);
            ui.p.rect(item_card, t.rounding.medium, pal.surface_container);
            ui.p.text(
                &group.app_name,
                Rect::new(
                    item_card.x + 12.0,
                    item_card.y + 6.0,
                    item_card.w - 40.0,
                    16.0,
                ),
                TextStyle::new(t.font.small).weight(600.0),
                pal.on_surface,
            );
            if let Some(first) = group.items.first() {
                ui.p.text(
                    &first.title,
                    Rect::new(
                        item_card.x + 12.0,
                        item_card.y + 24.0,
                        item_card.w - 24.0,
                        16.0,
                    ),
                    TextStyle::new(t.font.small),
                    pal.on_surface_variant,
                );
            }
            ny += 54.0;
        }
    }

    // Floating action pill at bottom-right of notifications card
    let clear_btn = Rect::new(
        notif_card.right() - 48.0,
        notif_card.bottom() - 44.0,
        36.0,
        32.0,
    );
    ui.p.rect(clear_btn, t.rounding.small, pal.primary_container);
    ui.p.icon(
        if count > 0 {
            icons::CLOSE
        } else {
            icons::CHECK
        },
        clear_btn.x + clear_btn.w * 0.5,
        clear_btn.y + clear_btn.h * 0.5,
        18.0,
        1.0,
        pal.on_primary_container,
    );
    ui.click(
        clear_btn,
        if count > 0 {
            Action::ClearNotifications
        } else {
            Action::ToggleNotifications
        },
    );
    y += notif_h + t.spacing.medium;

    // 2. Keep Awake card
    let awake_card = Rect::new(panel.x + pad, y, w, 56.0);
    ui.p.rect(awake_card, t.rounding.large, pal.surface_container_high);
    ui.p.circle(
        awake_card.x + 26.0,
        awake_card.y + 28.0,
        15.0,
        pal.surface_container_highest,
    );
    ui.p.icon(
        icons::POWER,
        awake_card.x + 26.0,
        awake_card.y + 28.0,
        17.0,
        1.0,
        pal.primary,
    );
    ui.p.text(
        "Keep Awake",
        Rect::new(awake_card.x + 50.0, awake_card.y + 10.0, w - 110.0, 18.0),
        TextStyle::new(t.font.normal).weight(600.0),
        pal.on_surface,
    );
    ui.p.text(
        "Normal power management",
        Rect::new(awake_card.x + 50.0, awake_card.y + 30.0, w - 110.0, 16.0),
        TextStyle::new(t.font.small),
        pal.on_surface_variant,
    );
    let switch_rect = Rect::new(awake_card.right() - 52.0, awake_card.y + 16.0, 40.0, 24.0);
    ui.p.rect(switch_rect, 12.0, pal.surface_container_highest);
    ui.p.circle(
        switch_rect.x + 12.0,
        switch_rect.y + 12.0,
        8.0,
        pal.on_surface_variant,
    );
    ui.click(awake_card, Action::OpenPowerSettings);
    y += awake_card.h + t.spacing.medium;

    // 3. Screen Capture card
    let rec_card = Rect::new(panel.x + pad, y, w, 98.0);
    ui.p.rect(rec_card, t.rounding.large, pal.surface_container_high);
    ui.p.circle(
        rec_card.x + 26.0,
        rec_card.y + 28.0,
        15.0,
        pal.surface_container_highest,
    );
    ui.p.icon(
        icons::SCREENSHOT_REGION,
        rec_card.x + 26.0,
        rec_card.y + 28.0,
        17.0,
        1.0,
        pal.primary,
    );
    ui.p.text(
        "Screen Capture",
        Rect::new(rec_card.x + 50.0, rec_card.y + 10.0, w - 160.0, 18.0),
        TextStyle::new(t.font.normal).weight(600.0),
        pal.on_surface,
    );
    ui.p.text(
        "Region or fullscreen snip",
        Rect::new(rec_card.x + 50.0, rec_card.y + 30.0, w - 160.0, 16.0),
        TextStyle::new(t.font.small),
        pal.on_surface_variant,
    );
    let snip_pill = Rect::new(rec_card.right() - 104.0, rec_card.y + 14.0, 90.0, 28.0);
    ui.p.rect(snip_pill, 14.0, pal.primary_container);
    ui.p.text(
        "Capture",
        snip_pill,
        TextStyle {
            align: Align::Center,
            ..TextStyle::new(t.font.small).weight(600.0)
        },
        pal.on_primary_container,
    );
    ui.click(snip_pill, Action::Screenshot);
    ui.p.text(
        "No recordings found",
        Rect::new(rec_card.x + 14.0, rec_card.y + 64.0, w - 28.0, 18.0),
        TextStyle {
            align: Align::Center,
            ..TextStyle::new(t.font.small)
        },
        pal.on_surface_variant,
    );
    y += rec_card.h + t.spacing.medium;

    // 4. Quick Toggles card (bottom)
    let qt_card = Rect::new(panel.x + pad, y, w, 84.0);
    ui.p.rect(qt_card, t.rounding.large, pal.surface_container_high);
    ui.p.text(
        "Quick Toggles",
        Rect::new(qt_card.x + 14.0, qt_card.y + 8.0, w - 28.0, 18.0),
        TextStyle::new(t.font.small).weight(600.0),
        pal.on_surface,
    );
    let toggles = [
        (icons::SIGNAL_WIFI_4_BAR, Action::ToggleWifi, true),
        (
            icons::BLUETOOTH,
            Action::ToggleBluetooth,
            ui.state.bluetooth.unwrap_or(false),
        ),
        (icons::VOLUME_OFF, Action::ToggleMute, false),
        (icons::SETTINGS, Action::OpenSettings, false),
        (icons::SCREENSHOT_REGION, Action::Screenshot, false),
        (
            icons::BEDTIME,
            Action::ToggleDnd,
            ui.state.notifications.dnd,
        ),
    ];
    let gap = 6.0;
    let btn_w = (w - 28.0 - gap * 5.0) / 6.0;
    for (idx, (icon, act, active)) in toggles.into_iter().enumerate() {
        let bx = qt_card.x + 14.0 + idx as f32 * (btn_w + gap);
        let br = Rect::new(bx, qt_card.y + 34.0, btn_w, 34.0);
        let bg = if active {
            pal.primary_container
        } else if ui.hovered(br) {
            pal.surface_container_highest
        } else {
            pal.surface_container
        };
        let fg = if active {
            pal.on_primary_container
        } else {
            pal.on_surface_variant
        };
        ui.p.rect(br, 17.0, bg);
        ui.p.icon(icon, br.x + br.w * 0.5, br.y + br.h * 0.5, 18.0, 1.0, fg);
        ui.click(br, act);
    }
}
