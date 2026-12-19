//! Window Overview / Exposé: displays all visible application windows in a
//! responsive grid with thumbnails, search filtering, and keyboard/mouse
//! activation.

use norbanner_core::geom::Rect;

use crate::{
    actions::Action,
    icons,
    render::paint::TextStyle,
    state::image_key,
    ui::{Ctx, Ui},
};

pub fn size(ui: &Ctx) -> (f32, f32) {
    let w = (ui.screen.width * 0.78).clamp(520.0, 1120.0);
    let h = (ui.screen.height * 0.72).clamp(380.0, 760.0);
    (w, h)
}

pub fn draw(ui: &mut Ui, panel: Rect, query: &str) {
    let t = ui.t;
    let c = t.colors;
    let pad = t.padding.large;

    // Header
    let header = Rect::new(panel.x + pad, panel.y + pad, panel.w - pad * 2.0, 34.0);
    ui.text(
        "Window Overview",
        header,
        TextStyle {
            size: t.font.size.large,
            weight: 600,
            color: c.on_surface,
            ..Default::default()
        },
    );
    let close_rect = Rect::new(header.right() - 28.0, header.y + 3.0, 28.0, 28.0);
    ui.icon(icons::CLOSE, close_rect, 18.0, c.on_surface_variant);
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
            for win in &app.windows {
                if q.is_empty()
                    || win.title.to_lowercase().contains(&q)
                    || app.name.to_lowercase().contains(&q)
                {
                    windows.push((app, win));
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
        ui.text(
            "No open windows",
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

    ui.push_clip(body);
    for (idx, (app, win)) in windows.into_iter().enumerate() {
        let col = idx % cols;
        let row = idx / cols;
        let x = body.x + col as f32 * (card_w + gap);
        let y = body.y + row as f32 * (card_h + gap);
        if y > body.bottom() {
            break;
        }
        let card = Rect::new(x, y, card_w, card_h);
        let bg = if ui.hovered(card) {
            c.surface_container_highest
        } else {
            c.surface_container_high
        };
        ui.rect(card, bg, t.rounding.normal);

        // Thumbnail preview if available
        let thumb_rect = Rect::new(card.x + 8.0, card.y + 8.0, card.w - 16.0, card.h - 42.0);
        if let Some((key, img)) = ui.state.previews.get(&win.hwnd) {
            ui.image(*key, img.clone(), thumb_rect, t.rounding.small);
        } else {
            ui.rect(thumb_rect, c.surface_container, t.rounding.small);
            if let Some(icon) = &app.icon {
                let sz = 32.0;
                let ir = Rect::new(
                    thumb_rect.x + (thumb_rect.w - sz) * 0.5,
                    thumb_rect.y + (thumb_rect.h - sz) * 0.5,
                    sz,
                    sz,
                );
                ui.image(image_key(&app.app_id), icon.clone(), ir, 6.0);
            }
        }

        let title = if win.title.is_empty() {
            app.name.as_str()
        } else {
            win.title.as_str()
        };
        ui.text(
            title,
            Rect::new(card.x + 10.0, card.bottom() - 28.0, card.w - 20.0, 20.0),
            TextStyle {
                size: t.font.size.small,
                weight: 500,
                color: c.on_surface,
                ellipsis: true,
                ..Default::default()
            },
        );
        ui.click(card, Action::FocusWindow(win.hwnd));
    }
    ui.pop_clip();
}
