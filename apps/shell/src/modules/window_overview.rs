//! Window Overview / Exposé: displays all visible application windows in a
//! responsive grid with thumbnails and click-to-focus activation.

use norbanner_core::geom::Rect;

use crate::{
    actions::Action,
    icons,
    render::paint::{Align, TextStyle},
    ui::{Ctx, Ui},
};

pub fn size(_ui: &Ctx) -> (f32, f32) {
    (760.0, 480.0)
}

pub fn draw(ui: &mut Ui, panel: Rect, query: &str) {
    let t = *ui.t;
    let pal = *ui.pal;
    let pad = t.padding.large;

    // Header
    let header = Rect::new(panel.x + pad, panel.y + pad, panel.w - pad * 2.0, 34.0);
    ui.p.text(
        "Window Overview",
        header,
        TextStyle::new(t.font.large).weight(600.0),
        pal.on_surface,
    );
    let close_rect = Rect::new(header.right() - 28.0, header.y + 3.0, 28.0, 28.0);
    ui.p.icon(
        icons::CLOSE,
        close_rect.x + 14.0,
        close_rect.y + 14.0,
        18.0,
        1.0,
        pal.on_surface_variant,
    );
    ui.click(close_rect, Action::ToggleWindowOverview);

    // Collect visible windows from current desktop_apps
    let q = query.trim().to_lowercase();
    let mut windows = Vec::new();
    let desk_idx = ui
        .state
        .desktops
        .current
        .min(ui.state.desktop_apps.len().saturating_sub(1));
    if let Some(apps) = ui.state.desktop_apps.get(desk_idx) {
        for app in apps {
            for &hwnd in &app.windows {
                if q.is_empty() || app.app_id.to_lowercase().contains(&q) {
                    windows.push((app, hwnd));
                }
            }
        }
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

    if windows.is_empty() {
        ui.p.text(
            "No open windows",
            body,
            TextStyle {
                align: Align::Center,
                ..TextStyle::new(t.font.normal)
            },
            pal.on_surface_variant,
        );
        return;
    }

    let cols = if windows.len() <= 2 {
        windows.len().max(1)
    } else if windows.len() <= 6 {
        3
    } else {
        4
    };
    let gap = t.spacing.medium;
    let card_w = ((body.w - gap * (cols as f32 - 1.0)) / cols as f32).max(140.0);
    let card_h = (card_w * 0.62).clamp(110.0, 210.0);

    for (idx, (app, hwnd)) in windows.into_iter().enumerate() {
        let col = idx % cols;
        let row = idx / cols;
        let x = body.x + col as f32 * (card_w + gap);
        let y = body.y + row as f32 * (card_h + gap);
        if y > body.bottom() {
            break;
        }
        let card = Rect::new(x, y, card_w, card_h);
        let bg = if ui.hovered(card) {
            pal.surface_container_highest
        } else {
            pal.surface_container_high
        };
        ui.p.rect(card, t.rounding.medium, bg);

        let thumb_rect = Rect::new(card.x + 8.0, card.y + 8.0, card.w - 16.0, card.h - 42.0);
        if let Some((key, img)) = ui.state.previews.get(&hwnd) {
            ui.p.image(*key, img, thumb_rect, t.rounding.small);
        } else {
            ui.p.rect(thumb_rect, t.rounding.small, pal.surface_container);
        }

        ui.p.text(
            &app.app_id,
            Rect::new(card.x + 10.0, card.bottom() - 28.0, card.w - 20.0, 20.0),
            TextStyle::new(t.font.small).weight(500.0),
            pal.on_surface,
        );
        ui.click(card, Action::FocusWindow(hwnd));
    }
}
