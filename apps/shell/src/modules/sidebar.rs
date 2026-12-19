//! Bottom utilities drawer. Notifications live in the independently
//! positioned top drawer so the two surfaces never compete for the same hit
//! region or rendering space.

use norbanner_core::geom::Rect;

use crate::{
    actions::Action,
    icons,
    render::paint::{Align, TextStyle},
    ui::{Ctx, Ui},
};

const WIDTH: f32 = 380.0;
const HEIGHT: f32 = 286.0;

pub fn size(ui: &Ctx) -> (f32, f32) {
    let scale = (ui.t.bar_inner / 44.0).clamp(0.85, 1.35);
    (WIDTH * scale, HEIGHT * scale)
}

pub fn draw(ui: &mut Ui, panel: Rect) {
    let t = *ui.t;
    let pal = *ui.pal;
    let pad = t.padding.large;
    let w = panel.w - pad * 2.0;
    let mut y = panel.y + pad;

    // This is navigation, not a fake Keep Awake switch. The shell does not
    // claim that an idle inhibitor is active when no inhibitor is implemented.
    let power = Rect::new(panel.x + pad, y, w, 54.0);
    ui.p.rect(power, t.rounding.large, pal.surface_container_high);
    ui.p.circle(power.x + 26.0, power.y + 27.0, 15.0, pal.surface_container_highest);
    ui.p.icon(icons::POWER, power.x + 26.0, power.y + 27.0, 17.0, 1.0, pal.primary);
    ui.p.text("Power settings", Rect::new(power.x + 50.0, power.y + 8.0, w - 64.0, 19.0),
        TextStyle::new(t.font.normal).weight(600.0), pal.on_surface);
    ui.p.text("Manage sleep and power behaviour", Rect::new(power.x + 50.0, power.y + 29.0, w - 64.0, 16.0),
        TextStyle::new(t.font.small), pal.on_surface_variant);
    ui.click(power, Action::OpenPowerSettings);
    y += power.h + t.spacing.medium;

    // Windows Snipping Tool is the capture backend currently implemented.
    let capture = Rect::new(panel.x + pad, y, w, 62.0);
    ui.p.rect(capture, t.rounding.large, pal.surface_container_high);
    ui.p.circle(capture.x + 26.0, capture.y + 27.0, 15.0, pal.surface_container_highest);
    ui.p.icon(icons::SCREENSHOT_REGION, capture.x + 26.0, capture.y + 27.0, 17.0, 1.0, pal.primary);
    ui.p.text("Screen Capture", Rect::new(capture.x + 50.0, capture.y + 8.0, w - 164.0, 19.0),
        TextStyle::new(t.font.normal).weight(600.0), pal.on_surface);
    ui.p.text("Region or fullscreen snip", Rect::new(capture.x + 50.0, capture.y + 29.0, w - 164.0, 16.0),
        TextStyle::new(t.font.small), pal.on_surface_variant);
    let capture_button = Rect::new(capture.right() - 104.0, capture.y + 16.0, 90.0, 30.0);
    ui.p.rect(capture_button, 15.0, pal.primary_container);
    ui.p.text("Capture", capture_button,
        TextStyle { align: Align::Center, ..TextStyle::new(t.font.small).weight(600.0) }, pal.on_primary_container);
    ui.click(capture_button, Action::Screenshot);
    y += capture.h + t.spacing.medium;

    let toggles_card = Rect::new(panel.x + pad, y, w, 82.0);
    ui.p.rect(toggles_card, t.rounding.large, pal.surface_container_high);
    ui.p.text("Quick Toggles", Rect::new(toggles_card.x + 14.0, toggles_card.y + 8.0, w - 28.0, 18.0),
        TextStyle::new(t.font.small).weight(600.0), pal.on_surface);

    let wifi_on = ui.state.wifi.report.as_ref().is_some_and(|report| report.on);
    let bluetooth_on = ui.state.bt_panel.report.as_ref().is_some_and(|report| report.on);
    let muted = ui.state.volume.as_ref().is_some_and(|volume| volume.muted);
    let toggles = [
        (icons::SIGNAL_WIFI_4_BAR, Action::WifiRadio(!wifi_on), wifi_on),
        (icons::BLUETOOTH, Action::BluetoothRadio(!bluetooth_on), bluetooth_on),
        (if muted { icons::VOLUME_OFF } else { icons::VOLUME_UP }, Action::ToggleMute, muted),
        (icons::SETTINGS, Action::OpenSettings, false),
        (icons::SCREENSHOT_REGION, Action::Screenshot, false),
        (icons::BEDTIME, Action::ToggleDnd, ui.state.notifications.dnd),
    ];
    let gap = 6.0;
    let button_width = (w - 28.0 - gap * 5.0) / 6.0;
    for (index, (glyph, action, active)) in toggles.into_iter().enumerate() {
        let x = toggles_card.x + 14.0 + index as f32 * (button_width + gap);
        let rect = Rect::new(x, toggles_card.y + 36.0, button_width, 34.0);
        let background = if active { pal.primary_container }
            else if ui.hovered(rect) { pal.surface_container_highest }
            else { pal.surface_container };
        let foreground = if active { pal.on_primary_container } else { pal.on_surface_variant };
        ui.p.rect(rect, 17.0, background);
        ui.p.icon(glyph, rect.x + rect.w * 0.5, rect.y + rect.h * 0.5, 18.0, 1.0, foreground);
        ui.click(rect, action);
    }
}
