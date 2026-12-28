//! The app's side of the desktop's mascot: what she sees, who touches or
//! carries her, and the files she is given.

use std::time::{Duration, Instant};

use norbanner_core::geom::Rect;
use windows::Win32::Foundation::POINT;

use super::App;
use crate::{
    desktop::{Drag, Grab},
    modules::{
        mascot::{self, KIND},
        notice::Kind,
    },
    strings::word,
};

/// How long she goes on looking at a pointer that does not move.
const LOOKS: Duration = Duration::from_secs(5);

impl App {
    /// Which layers have her in sight.
    pub(super) fn mascot_screens(&self) -> Vec<bool> {
        let widgets = &self.config.desktop.widgets;
        self.desks
            .iter()
            .enumerate()
            .map(|(i, desk)| {
                let number = self.desk_number(i);
                (!desk.covered || desk.raised())
                    && widgets.iter().any(|w| w.kind == KIND && w.screen == number)
            })
            .collect()
    }

    pub(super) fn mascot_shown(&self) -> bool {
        self.config.desktop.widgets.iter().any(|w| w.kind == KIND)
            && self.mascot_screens().contains(&true)
    }

    /// Her place on layer `i`, if it is under a point.
    pub(super) fn mascot_at(&self, i: usize, (x, y): (f32, f32)) -> Option<Rect> {
        let widgets = &self.config.desktop.widgets;
        let under = self.desks.get(i)?.placed.iter().rev();
        let (n, r) = under.clone().find(|(_, r)| r.contains(x, y))?;
        (widgets.get(*n)?.kind == KIND).then_some(*r)
    }

    /// Moves her on to `now`; `false` when she needs no new frame.
    pub(super) fn move_mascot(&mut self, now: Instant) -> bool {
        if !self.mascot_shown() {
            return false;
        }
        let visitor = self.desk_visitor;
        let held = (self.desk_icon_drag.as_ref())
            .filter(|drag| drag.moved && !self.files_of(&drag.ids).is_empty())
            .and_then(|drag| Some((drag.over, self.desks.get(drag.over)?.pointer?)));
        let offered = [visitor, held]
            .into_iter()
            .flatten()
            .any(|(i, at)| self.mascot_at(i, at).is_some());
        let carried = self.desks.iter().any(|desk| {
            desk.drag.is_some_and(|drag| {
                drag.moved && drag.grab == Grab::Move && self.is_mascot(drag.widget)
            })
        });
        let world = mascot::world(&self.state);
        let every = crate::pace::frame(self.state.pet.every(&self.config.appearance));
        let still = now.saturating_duration_since(self.pointer_seen) > LOOKS;
        let her = self.state.pet.her();
        her.world(world);
        her.offer(offered);
        if !carried {
            her.put_down();
        }
        if still {
            her.glance(None);
        }
        self.state.pet.advance(now, every)
    }

    fn is_mascot(&self, widget: usize) -> bool {
        let widget = self.config.desktop.widgets.get(widget);
        widget.is_some_and(|w| w.kind == KIND)
    }

    /// Tells her where the pointer is on the screen.
    pub(super) fn mascot_sees(&mut self, point: POINT) {
        // The nearest one of her looks where it should.
        let mut best: Option<(f32, [f64; 2], bool)> = None;
        for desk in &self.desks {
            if desk.covered && !desk.raised() {
                continue;
            }
            let at = (
                (point.x - desk.rect.left) as f32 / desk.scale,
                (point.y - desk.rect.top) as f32 / desk.scale,
            );
            for (n, r) in &desk.placed {
                if !self.is_mascot(*n) {
                    continue;
                }
                let away = (r.x + r.w / 2.0 - at.0).hypot(r.y + r.h / 2.0 - at.1);
                let on = r.contains(at.0, at.1) && desk.takes_mouse();
                if best.is_none_or(|(nearest, ..)| away < nearest) {
                    best = Some((away, mascot::to_hers(*r, at), on));
                }
            }
        }
        let her = self.state.pet.her();
        match best {
            Some((_, at, true)) => her.look_at(Some(at)),
            Some((_, at, false)) => her.glance(Some(at)),
            None => {}
        }
    }

    /// A click that dragged nothing, on her.
    pub(super) fn touch_mascot(&mut self, drag: &Drag) {
        if !self.desk_editing && self.is_mascot(drag.widget) {
            let at = mascot::to_hers(drag.start, drag.from);
            self.state.pet.her().touch(at);
        }
    }

    /// She eats what she is given: it is kept on the shelf, and the files
    /// stay where they are.
    pub(super) fn feed_mascot(&mut self, taken: crate::draft::Taken) {
        if taken.is_empty() {
            return;
        }
        let folder = taken.files.iter().any(|file| file.is_dir());
        let names: Vec<_> = taken
            .files
            .iter()
            .filter_map(|file| Some(file.file_name()?.to_string_lossy().into_owned()))
            .collect();
        self.state.pet.her().eat(folder);
        self.keep_on_shelf(taken);
        self.tell(Kind::Done, word("mascot_kept"), &names.join(", "));
    }
}
