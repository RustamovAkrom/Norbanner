//! Hover activation and delayed dismissal for independent floating panels.
//!
//! The shell supplies screen-space pointer coordinates and current trigger
//! and panel bounds from its existing input loop. This pure state machine
//! keeps the transition logic testable without creating windows or timers.

use std::time::{Duration, Instant};

/// A screen-space rectangle in shell coordinates.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PanelRect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl PanelRect {
    #[must_use]
    pub fn contains(self, point: (f32, f32)) -> bool {
        let (x, y) = point;
        self.width > 0.0
            && self.height > 0.0
            && x >= self.x
            && y >= self.y
            && x < self.x + self.width
            && y < self.y + self.height
    }
}

/// Converts the shell's shared geometry rectangle into the panel state
/// machine's screen-space representation without changing its bounds.
impl From<norbanner_core::geom::Rect> for PanelRect {
    fn from(rect: norbanner_core::geom::Rect) -> Self {
        Self {
            x: rect.x,
            y: rect.y,
            width: rect.w,
            height: rect.h,
        }
    }
}

/// Independent visibility state for one floating panel.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PanelActivation {
    visible: bool,
    hide_at: Option<Instant>,
    hover_since: Option<Instant>,
    hover_point: Option<(f32, f32)>,
    /// Opened from the keyboard: the pointer being elsewhere does not
    /// dismiss it until it has been on the panel.
    pinned: bool,
}

impl PanelActivation {
    #[must_use]
    pub fn visible(self) -> bool {
        self.visible
    }

    /// Opens the drawer explicitly in unit tests.
    #[cfg(test)]
    pub fn open(&mut self) -> bool {
        self.hide_at = None;
        self.hover_since = None;
        self.hover_point = None;
        self.set_visible(true)
    }

    /// Opens only after a deliberate dwell on the invisible edge zone.
    /// Once visible, the panel itself keeps it open. Leaving both starts a
    /// delayed dismissal; returning cancels that deadline.
    pub fn update(
        &mut self,
        pointer: (f32, f32),
        trigger: impl Into<PanelRect>,
        panel: impl Into<PanelRect>,
        now: Instant,
        open_delay: Duration,
        hide_delay: Duration,
    ) -> bool {
        let trigger = trigger.into();
        let panel = panel.into();

        if self.visible && panel.contains(pointer) {
            self.pinned = false;
            self.hover_since = None;
            self.hover_point = None;
            self.hide_at = None;
            return false;
        }

        if trigger.contains(pointer) {
            self.hide_at = None;
            if self.visible {
                self.hover_since = None;
                return false;
            }
            let moved = self.hover_point.is_some_and(|previous| {
                let dx = pointer.0 - previous.0;
                let dy = pointer.1 - previous.1;
                dx * dx + dy * dy > 36.0
            });
            if moved {
                self.hover_since = Some(now);
            }
            self.hover_point = Some(pointer);
            let since = *self.hover_since.get_or_insert(now);
            if now.duration_since(since) >= open_delay {
                self.hover_since = None;
                self.hover_point = None;
                return self.set_visible(true);
            }
            return false;
        }

        self.hover_since = None;
        self.hover_point = None;
        if !self.visible || self.pinned {
            self.hide_at = None;
            return false;
        }

        let deadline = *self.hide_at.get_or_insert(now + hide_delay);
        if now >= deadline {
            self.hide_at = None;
            self.set_visible(false)
        } else {
            false
        }
    }
    /// When `update` has to be called again although the pointer has not
    /// moved: the end of a dwell or of a dismissal delay.
    #[must_use]
    pub fn deadline(self, open_delay: Duration) -> Option<Instant> {
        self.hover_since
            .map(|since| since + open_delay)
            .or(self.hide_at)
    }

    /// Forgets a dwell under way: a button is held, so the pointer is busy
    /// with something else.
    pub fn interrupt(&mut self) {
        self.hover_since = None;
        self.hover_point = None;
    }

    /// Opens it on request, wherever the pointer is.
    pub fn open_pinned(&mut self) {
        self.close();
        self.pinned = true;
        self.set_visible(true);
    }

    pub fn close(&mut self) -> bool {
        self.pinned = false;
        self.hide_at = None;
        self.hover_since = None;
        self.hover_point = None;
        self.set_visible(false)
    }

    fn set_visible(&mut self, visible: bool) -> bool {
        if self.visible == visible {
            return false;
        }
        self.visible = visible;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn regions() -> (PanelRect, PanelRect) {
        (
            PanelRect {
                x: 996.0,
                y: 450.0,
                width: 4.0,
                height: 54.0,
            },
            PanelRect {
                x: 620.0,
                y: 350.0,
                width: 360.0,
                height: 240.0,
            },
        )
    }

    #[test]
    fn core_rect_conversion_preserves_panel_bounds() {
        let source = norbanner_core::geom::Rect::new(12.0, 34.0, 56.0, 78.0);
        let converted = PanelRect::from(source);
        assert_eq!(
            converted,
            PanelRect {
                x: 12.0,
                y: 34.0,
                width: 56.0,
                height: 78.0
            }
        );
        assert!(converted.contains((12.0, 34.0)));
        assert!(!converted.contains((68.0, 112.0)));
    }

    #[test]
    fn edge_zone_requires_a_deliberate_dwell() {
        let now = Instant::now();
        let (trigger, panel) = regions();
        let mut state = PanelActivation::default();
        let open = Duration::from_millis(240);
        let hide = Duration::from_millis(680);

        assert!(!state.update((998.0, 470.0), trigger, panel, now, open, hide));
        assert!(!state.update(
            (998.0, 470.0),
            trigger,
            panel,
            now + Duration::from_millis(180),
            open,
            hide
        ));
        assert!(state.update((998.0, 470.0), trigger, panel, now + open, open, hide));
        assert!(state.visible());
    }

    #[test]
    fn moving_inside_edge_zone_restarts_the_dwell_timer() {
        let now = Instant::now();
        let (trigger, panel) = regions();
        let mut state = PanelActivation::default();
        let open = Duration::from_millis(240);
        let hide = Duration::from_millis(680);

        assert!(!state.update((998.0, 470.0), trigger, panel, now, open, hide));
        assert!(!state.update(
            (998.0, 478.0),
            trigger,
            panel,
            now + Duration::from_millis(180),
            open,
            hide
        ));
        assert!(!state.update(
            (998.0, 478.0),
            trigger,
            panel,
            now + Duration::from_millis(300),
            open,
            hide
        ));
        assert!(state.update(
            (998.0, 478.0),
            trigger,
            panel,
            now + Duration::from_millis(421),
            open,
            hide
        ));
    }

    #[test]
    fn crossing_the_hidden_panel_area_does_not_open_it() {
        let now = Instant::now();
        let (trigger, panel) = regions();
        let mut state = PanelActivation::default();
        assert!(!state.update(
            (800.0, 450.0),
            trigger,
            panel,
            now,
            Duration::from_millis(240),
            Duration::from_millis(680)
        ));
        assert!(!state.visible());
    }

    #[test]
    fn visible_panel_keeps_open_and_pointer_reentry_cancels_hide() {
        let now = Instant::now();
        let (trigger, panel) = regions();
        let mut state = PanelActivation::default();
        assert!(state.open());
        assert!(!state.update(
            (800.0, 450.0),
            trigger,
            panel,
            now,
            Duration::from_millis(240),
            Duration::from_millis(680)
        ));
        assert!(!state.update(
            (100.0, 100.0),
            trigger,
            panel,
            now,
            Duration::from_millis(240),
            Duration::from_millis(680)
        ));
        assert!(!state.update(
            (800.0, 450.0),
            trigger,
            panel,
            now + Duration::from_millis(300),
            Duration::from_millis(240),
            Duration::from_millis(680)
        ));
        assert!(state.visible());
    }

    #[test]
    fn dismissal_waits_for_hide_delay() {
        let now = Instant::now();
        let (trigger, panel) = regions();
        let mut state = PanelActivation {
            visible: true,
            ..PanelActivation::default()
        };
        let hide = Duration::from_millis(680);
        assert!(!state.update(
            (100.0, 100.0),
            trigger,
            panel,
            now,
            Duration::from_millis(240),
            hide
        ));
        assert!(!state.update(
            (100.0, 100.0),
            trigger,
            panel,
            now + Duration::from_millis(600),
            Duration::from_millis(240),
            hide
        ));
        assert!(state.update(
            (100.0, 100.0),
            trigger,
            panel,
            now + Duration::from_millis(681),
            Duration::from_millis(240),
            hide
        ));
        assert!(!state.visible());
    }

    #[test]
    fn close_is_idempotent_and_clears_pending_dwell() {
        let now = Instant::now();
        let (trigger, panel) = regions();
        let mut state = PanelActivation::default();
        assert!(!state.update(
            (998.0, 470.0),
            trigger,
            panel,
            now,
            Duration::from_millis(240),
            Duration::from_millis(680)
        ));
        assert!(!state.close());
        assert!(!state.visible());
    }

    #[test]
    fn a_still_pointer_has_a_deadline_to_be_looked_at_again() {
        let now = Instant::now();
        let (trigger, panel) = regions();
        let (open, hide) = (Duration::from_millis(240), Duration::from_millis(680));
        let mut state = PanelActivation::default();
        assert_eq!(state.deadline(open), None);
        state.update((998.0, 470.0), trigger, panel, now, open, hide);
        assert_eq!(state.deadline(open), Some(now + open));
        state.interrupt();
        assert_eq!(state.deadline(open), None);
        state.open();
        state.update((100.0, 100.0), trigger, panel, now, open, hide);
        assert_eq!(state.deadline(open), Some(now + hide));
    }

    #[test]
    fn a_panel_opened_on_request_waits_for_the_pointer() {
        let now = Instant::now();
        let (trigger, panel) = regions();
        let (open, hide) = (Duration::from_millis(240), Duration::from_millis(680));
        let mut state = PanelActivation::default();
        state.open_pinned();
        state.update((100.0, 100.0), trigger, panel, now, open, hide);
        assert!(state.visible());
        assert_eq!(state.deadline(open), None);
        // Once visited, it is dismissed like any other.
        state.update((800.0, 450.0), trigger, panel, now, open, hide);
        state.update((100.0, 100.0), trigger, panel, now, open, hide);
        assert!(state.update((100.0, 100.0), trigger, panel, now + hide, open, hide));
    }

    #[test]
    fn empty_rectangles_never_activate() {
        assert!(!PanelRect::default().contains((0.0, 0.0)));
    }
}
