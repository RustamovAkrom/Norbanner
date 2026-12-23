//! Control Center (Keep Awake, Screen Recorder, Quick Toggles) and the
//! Notification Center: two drawers out of opposite corners of the frame,
//! sharing one look.

mod control;
pub use control::settling;
mod notices;
pub mod style;

use norbanner_core::geom::Rect;

use crate::{notifications::NotificationState, state::SystemState, ui::Ui};

pub use control::RECORDINGS;
pub use notices::max_scroll as notification_max_scroll;

const CONTROL_WIDTH: f32 = 400.0;
const NOTICE_WIDTH: f32 = 380.0;
const NOTICE_HEIGHT: f32 = 640.0;
/// The invisible strip at a corner of the monitor that opens a panel.
const TRIGGER: (f32, f32) = (5.0, 64.0);

/// Where the two panels and their triggers are, in logical monitor pixels.
#[derive(Clone, Copy, Debug)]
pub struct Regions {
    pub control_trigger: Rect,
    pub control: Rect,
    pub notice_trigger: Rect,
    pub notices: Rect,
}

/// The corner the Notification Center uses: the control centre's side, at
/// the other end of it.
#[must_use]
pub fn notice_corner(control_corner: &str) -> &'static str {
    match (
        control_corner.starts_with("top"),
        control_corner.ends_with("Left"),
    ) {
        (true, true) => "bottomLeft",
        (true, false) => "bottomRight",
        (false, true) => "topLeft",
        (false, false) => "topRight",
    }
}

/// A `w`×`h` rectangle in `corner` of `inner`, `offset` from its edges and
/// never outside it.
pub fn in_corner(inner: Rect, corner: &str, (w, h): (f32, f32), offset: (f32, f32)) -> Rect {
    let (w, h) = (w.min(inner.w), h.min(inner.h));
    let dx = offset.0.clamp(0.0, inner.w - w);
    let dy = offset.1.clamp(0.0, inner.h - h);
    let x = if corner.ends_with("Left") {
        inner.x + dx
    } else {
        inner.right() - w - dx
    };
    let y = if corner.starts_with("top") {
        inner.y + dy
    } else {
        inner.bottom() - h - dy
    };
    Rect::new(x, y, w, h)
}

/// The trigger is on the monitor's own edge; the panel on the frame's.
fn trigger(size: (f32, f32), corner: &str) -> Rect {
    let (w, h) = (TRIGGER.0.min(size.0), TRIGGER.1.min(size.1));
    Rect::new(
        if corner.ends_with("Left") {
            0.0
        } else {
            size.0 - w
        },
        if corner.starts_with("top") {
            0.0
        } else {
            size.1 - h
        },
        w,
        h,
    )
}

#[must_use]
pub fn regions(
    size: (f32, f32),
    inner: Rect,
    config: &norbanner_config::ControlCenter,
    notifications: &NotificationState,
) -> Regions {
    let size = (size.0.max(1.0), size.1.max(1.0));
    let x = inner.x.clamp(0.0, size.0 - 1.0);
    let y = inner.y.clamp(0.0, size.1 - 1.0);
    let inner = Rect::new(
        x,
        y,
        inner.w.clamp(1.0, size.0 - x),
        inner.h.clamp(1.0, size.1 - y),
    );
    let corner = config.corner.as_str();
    let other = notice_corner(corner);
    let control = in_corner(
        inner,
        corner,
        (CONTROL_WIDTH, control::HEIGHT),
        (config.offset_x, config.offset_y),
    );
    // As tall as its cards, so no empty strip is left under them.
    let height = notices::height_for(NOTICE_HEIGHT.min(inner.h), notifications);
    Regions {
        control_trigger: trigger(size, corner),
        control,
        notice_trigger: trigger(size, other),
        notices: in_corner(inner, other, (NOTICE_WIDTH, height), (0.0, 0.0)),
    }
}

/// Which of the two panels a drawer holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Panel {
    Control,
    Notices,
}

/// Draws a panel in its drawer: `full` when open, `shown` the part the
/// growing surface covers this frame. Nothing outside `shown` can be clicked.
pub fn draw(
    ui: &mut Ui<'_, '_>,
    panel: Panel,
    full: Rect,
    shown: Rect,
    progress: f32,
    state: &SystemState,
    config: &norbanner_config::ControlCenter,
) {
    let progress = progress.clamp(0.0, 1.0);
    if progress <= 0.001 || shown.w < 1.0 || shown.h < 1.0 {
        return;
    }
    let corner = match panel {
        Panel::Control => config.corner.as_str(),
        Panel::Notices => notice_corner(&config.corner),
    };
    // The content follows its corner in by a little while it fades.
    let slide = 16.0 * (1.0 - progress);
    let content = Rect::new(
        full.x
            + if corner.ends_with("Left") {
                -slide
            } else {
                slide
            },
        full.y
            + if corner.starts_with("top") {
                -slide
            } else {
                slide
            },
        full.w,
        full.h,
    );
    ui.p.clip(shown);
    let first_hit = ui.hits.len();
    let opacity = ui.p.opacity;
    ui.p.opacity = opacity * progress;
    let look = style::Look::new(&config.style, ui.pal, ui.layer);
    match panel {
        Panel::Control => control::draw(ui, &look, content, state),
        Panel::Notices => notices::draw(ui, &look, content, &state.notifications),
    }
    ui.p.opacity = opacity;
    for hit in &mut ui.hits[first_hit..] {
        let r = hit.rect;
        let (x, y) = (r.x.max(shown.x), r.y.max(shown.y));
        let right = r.right().min(shown.right());
        let bottom = r.bottom().min(shown.bottom());
        hit.rect = Rect::new(x, y, (right - x).max(0.0), (bottom - y).max(0.0));
    }
    ui.p.unclip();
}

#[cfg(test)]
mod tests {
    use super::*;
    use norbanner_config::ControlCenter;

    const CORNERS: [&str; 4] = ["topLeft", "topRight", "bottomLeft", "bottomRight"];

    fn hole(size: (f32, f32)) -> Rect {
        Rect::new(8.0, 8.0, size.0 - 16.0, size.1 - 16.0)
    }

    fn many() -> NotificationState {
        NotificationState {
            access: crate::notifications::NotificationAccess::Allowed,
            items: (0..9)
                .map(|id| crate::notifications::NotificationItem {
                    id,
                    application: id.to_string(),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        }
    }

    fn config(corner: &str, offset: f32) -> ControlCenter {
        ControlCenter {
            corner: corner.into(),
            offset_x: offset,
            offset_y: offset,
            ..ControlCenter::default()
        }
    }

    #[test]
    fn panels_stay_inside_the_frame_on_every_screen_corner_and_offset() {
        for size in [
            (1920.0, 1080.0),
            (2560.0, 1440.0),
            (1536.0, 864.0),
            (1366.0, 768.0),
            (1280.0, 720.0),
            (360.0, 240.0),
        ] {
            for corner in CORNERS {
                for offset in [0.0, 40.0, 600.0] {
                    let inner = hole(size);
                    let r = regions(size, inner, &config(corner, offset), &many());
                    for panel in [r.control, r.notices] {
                        assert!(
                            panel.x >= inner.x - 0.01
                                && panel.y >= inner.y - 0.01
                                && panel.right() <= inner.right() + 0.01
                                && panel.bottom() <= inner.bottom() + 0.01,
                            "{panel:?} outside {inner:?}: {corner} {offset}"
                        );
                    }
                    for trigger in [r.control_trigger, r.notice_trigger] {
                        assert!(trigger.w <= TRIGGER.0 && trigger.h <= TRIGGER.1);
                    }
                    assert!(!r.control_trigger.intersects(r.notice_trigger) || size.1 < 130.0);
                }
            }
        }
    }

    #[test]
    fn each_corner_anchors_the_control_centre_there() {
        let size = (1600.0, 900.0);
        for corner in CORNERS {
            let r = regions(size, hole(size), &config(corner, 0.0), &many());
            assert_eq!(corner.starts_with("top"), r.control.y < 9.0);
            assert_eq!(corner.ends_with("Left"), r.control.x < 9.0);
            assert_eq!(corner.starts_with("top"), r.notices.y > 9.0);
        }
    }

    #[test]
    fn offsets_move_the_panel_away_from_its_corner() {
        let size = (1600.0, 900.0);
        let r = regions(size, hole(size), &config("bottomRight", 40.0), &many());
        assert!((r.control.right() - (1592.0 - 40.0)).abs() < 0.01);
        assert!((r.control.bottom() - (892.0 - 40.0)).abs() < 0.01);
    }
}
