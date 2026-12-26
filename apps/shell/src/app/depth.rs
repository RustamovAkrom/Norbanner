//! The app's side of depth: what stands out in the wallpaper is looked for
//! on a worker, once for each wallpaper and each change of the user's, and
//! only while a widget is behind it.

use std::{sync::Arc, thread};

use norbanner_config::Widget;
use norbanner_shell::subject::{self, Choice, Stroke, Subject};

use super::App;
use crate::{
    actions::{Action, Desk, Pick},
    modules::depth::{self, Brush},
    ui::HitKind,
};

/// What a worker found: the wallpaper's number, the choice it followed and
/// that choice's version, and the subject.
pub struct Found {
    /// The screen it is of (0: the main one's, and all that show it).
    screen: u32,
    number: u32,
    version: u32,
    choice: Choice,
    subject: Option<Subject>,
}

impl App {
    /// Drops the wallpaper's cut out subject, its copy on the card too.
    pub(super) fn forget_subject(&mut self) {
        if let Some((number, _)) = self.state.subject.take() {
            crate::render::paint::forget_image(depth::subject_key(number));
        }
    }

    /// Looks for what stands out in each wallpaper while a widget is behind
    /// it, on a worker.
    pub(super) fn keep_subject(&mut self) {
        self.on_screen(0, Self::keep_front);
        for number in self.own_walls() {
            self.on_screen(number, Self::keep_front);
        }
    }

    /// The same for the wallpaper in the state.
    fn keep_front(&mut self) {
        let screen = self.state.screen;
        let painting = |app: &Self| app.state.brush.as_ref().is_some_and(|b| b.screen == screen);
        let still = crate::ui::has_front(&self.config, &self.state);
        let number = self.state.wallpaper.as_ref().map(|(n, _)| *n);
        // Another wallpaper: what was chosen was for the one before.
        if self.state.depth_choice.as_ref().map(|(n, _)| *n) != number || !still {
            self.state.depth_choice = None;
            if painting(self) {
                self.state.brush = None;
                self.mark_desks_dirty();
            }
        }
        // The last strokes are kept even if nothing shows them.
        let search = &self.state.depth_search;
        let unkept = self.state.depth_choice.is_some() && search.found != search.version;
        // The main one's is also on the screens without their own.
        let shows = |n: u32| n == screen || (screen == 0 && !self.has_own_wall(n));
        let wanted = still
            && (painting(self)
                || unkept
                || crate::ui::music_wall(&self.config, &self.state)
                || (self.config.desktop.widgets.iter())
                    .any(|w: &Widget| w.in_depth() && shows(w.screen)));
        if !wanted {
            if self.state.subject.is_some() {
                self.forget_subject();
                self.mark_desks_dirty();
            }
            return;
        }
        let Some((number, image)) = self.state.wallpaper.clone() else {
            return;
        };
        let search = &mut self.state.depth_search;
        let version = search.version;
        if search.busy
            || (self.state.subject.as_ref().map(|(n, _)| *n) == Some(number)
                && search.found == version)
        {
            return;
        }
        search.busy = true;
        let chosen = self.state.depth_choice.as_ref().map(|(_, c)| c.clone());
        let tx = self.work_tx.clone();
        let control = self.control.0 as isize;
        let started = thread::Builder::new()
            .name("wallpaper-subject".into())
            .spawn(move || {
                // SAFETY: COM and the priority of this worker thread only.
                unsafe {
                    use windows::Win32::System::{
                        Com::{COINIT_MULTITHREADED, CoInitializeEx},
                        Threading::{
                            GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL,
                        },
                    };
                    let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
                    let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL);
                }
                let kept = chosen.is_none();
                let choice = chosen.unwrap_or_else(|| subject::choice(&image, screen));
                // Another screen's starts from the main one's, and goes its
                // own way from then on.
                if (!kept || (screen > 0 && choice != Choice::default()))
                    && let Err(error) = subject::keep_choice(&image, &choice, screen)
                {
                    norbanner_shell::log::line(&format!("could not keep the depth: {error}"));
                }
                let subject = Subject::of(&image, &choice);
                let _ = tx.send(super::Work::Subject(Box::new(Found {
                    screen,
                    number,
                    version,
                    choice,
                    subject,
                })));
                super::wake(control);
            });
        if started.is_err() {
            self.state.depth_search.busy = false;
        }
    }

    pub(super) fn subject_found(&mut self, found: Found) {
        let screen = found.screen;
        if screen == 0 || self.has_own_wall(screen) {
            self.on_screen(screen, |app| app.front_found(found));
        }
    }

    fn front_found(&mut self, found: Found) {
        self.state.depth_search.busy = false;
        if self.state.wallpaper.as_ref().map(|(n, _)| *n) == Some(found.number) {
            self.forget_subject();
            self.state.subject = Some((found.number, found.subject.map(Arc::new)));
            self.state.depth_search.found = found.version;
            if found.version == self.state.depth_search.version {
                self.state.depth_choice = Some((found.number, found.choice));
                if let Some(brush) = &mut self.state.brush
                    && brush.screen == found.screen
                {
                    brush.fresh.clear();
                }
            }
            // Looking for it took a lot of memory.
            self.rest_soon();
            self.mark_desks_dirty();
        }
        // Something was chosen meanwhile.
        self.keep_front();
    }

    /// Changes what was chosen for the wallpaper in the state.
    fn choose_depth(&mut self, change: impl FnOnce(&mut Choice)) {
        let Some((number, image)) = &self.state.wallpaper else {
            return;
        };
        let number = *number;
        let mut choice = match self.state.depth_choice.take() {
            Some((of, choice)) if of == number => choice,
            _ => subject::choice(image, self.state.screen),
        };
        let before = choice.clone();
        change(&mut choice);
        let changed = choice != before;
        self.state.depth_choice = Some((number, choice));
        if changed {
            if let Some(brush) = &mut self.state.brush {
                brush.before.push(before);
            }
            let search = &mut self.state.depth_search;
            search.version = search.version.wrapping_add(1);
        }
        self.keep_front();
        self.mark_desks_dirty();
    }

    /// The front of screen `number`'s wallpaper as it was found, or as the
    /// user painted it (the brush opens to go on with it). The other screens'
    /// stay as they are.
    pub(super) fn depth_by_hand(&mut self, custom: bool, number: u32) {
        self.part_screens(number);
        if !custom {
            return self.on_screen(number, |app| {
                app.choose_depth(|choice| choice.custom = false);
            });
        }
        if !self.can_paint_front(number) {
            return;
        }
        let alone = !self.desk_editing;
        if alone {
            self.desk_perform(Desk::Edit(true));
        }
        self.take_desk_keys();
        self.state.brush = Some(Brush {
            screen: number,
            alone,
            ..Brush::default()
        });
        if alone {
            // The other screens go on as they were.
            let ids = self.desk_ids();
            for i in 0..self.desks.len() {
                if !self.painting_on(i) {
                    self.desks[i].set_raised(false, &ids);
                    self.desks[i].dirty = true;
                }
            }
        }
        self.on_screen(number, |app| {
            app.choose_depth(|choice| choice.custom = !untouched(choice));
        });
        if let Some(brush) = &mut self.state.brush {
            brush.before.clear();
        }
    }

    /// Whether screen `number`'s wallpaper has a front to choose.
    pub(super) fn can_paint_front(&mut self, number: u32) -> bool {
        self.on_screen(number, |app| {
            app.state.wallpaper.is_some() && crate::ui::has_front(&app.config, &app.state)
        })
    }

    /// Whether the front of the wallpaper on layer `i` is being painted.
    pub(super) fn painting_on(&self, i: usize) -> bool {
        let brush = self.state.brush.as_ref();
        brush.is_some_and(|b| b.screen == self.desk_number(i))
    }

    pub(super) fn pick_depth(&mut self, pick: Pick) {
        let Some(screen) = self.state.brush.as_ref().map(|b| b.screen) else {
            return;
        };
        if self.on_screen(screen, |app| app.use_tool(pick)) {
            self.desk_perform(Desk::Edit(false));
        }
        self.mark_desks_dirty();
    }

    /// `true` when the desktop's editing ends with it.
    fn use_tool(&mut self, pick: Pick) -> bool {
        let Some(brush) = &mut self.state.brush else {
            return false;
        };
        match pick {
            Pick::Hold => {}
            Pick::Compact => {
                self.config.desktop.tools_compact = !self.config.desktop.tools_compact;
                self.save_tools();
            }
            Pick::Front(front) => brush.front = front,
            Pick::Fit => brush.fit = !brush.fit,
            Pick::Size(steps) => brush.resize(steps),
            Pick::Done => {
                let alone = brush.alone;
                self.state.brush = None;
                return alone;
            }
            Pick::Undo => {
                if let Some(before) = brush.before.pop() {
                    brush.fresh.clear();
                    self.choose_depth(|choice| *choice = before);
                    // Undoing is not one more change to undo.
                    if let Some(brush) = &mut self.state.brush {
                        brush.before.pop();
                    }
                }
            }
            Pick::Auto | Pick::Clear => {
                brush.fresh.clear();
                self.choose_depth(|choice| {
                    choice.strokes.clear();
                    choice.from_found = matches!(pick, Pick::Auto);
                    choice.custom = !untouched(choice);
                });
            }
        }
        false
    }

    /// The place in the wallpaper under a point of layer `i`.
    fn in_wallpaper(&mut self, i: usize, at: (f32, f32)) -> Option<[f32; 2]> {
        let size = self.on_screen(self.desk_number(i), |app| {
            let wall = app.state.wallpaper.as_ref();
            wall.map(|(_, wall)| (wall.width, wall.height))
        })?;
        Some(depth::in_picture(size, self.desks[i].bounds(), at))
    }

    /// Starts a stroke at a point of layer `i`.
    pub(super) fn start_stroke(&mut self, i: usize, at: (f32, f32)) {
        let point = self.in_wallpaper(i, at);
        if let (Some(point), Some(brush)) = (point, &mut self.state.brush) {
            brush.stroke = Some(Stroke {
                front: brush.front,
                fit: brush.fit,
                size: brush.size,
                points: vec![point],
            });
            self.desks[i].dirty = true;
        }
    }

    /// Follows the pointer with the brush.
    pub(super) fn follow_stroke(&mut self, i: usize, at: (f32, f32)) {
        self.desks[i].dirty = true;
        let point = self.in_wallpaper(i, at);
        let stroke = self.state.brush.as_mut().and_then(|b| b.stroke.as_mut());
        if let (Some(point), Some(stroke)) = (point, stroke) {
            // Points closer than this tell nothing new.
            const LEAST: f32 = 0.0015;
            let far = stroke.points.last().is_none_or(|last| {
                (last[0] - point[0]).abs() > LEAST || (last[1] - point[1]).abs() > LEAST
            });
            if far {
                stroke.points.push(point);
            }
        }
    }

    /// A press on the tools, not on one of them: they are moved.
    pub(super) fn hold_tools(&mut self, i: usize, at: (f32, f32)) {
        let place = self.desks[i].hits.iter().rev().find(|hit| {
            matches!(
                &hit.kind,
                HitKind::Click(Action::Desk(Desk::Pick(Pick::Hold)))
            )
        });
        if let (Some(hit), Some(brush)) = (place, &mut self.state.brush) {
            brush.held = Some((at.0 - hit.rect.x, at.1 - hit.rect.y));
        }
    }

    /// Moves the tools with the pointer, while they are held.
    pub(super) fn move_tools(&mut self, i: usize, at: (f32, f32)) -> bool {
        let Some((dx, dy)) = self.state.brush.as_ref().and_then(|b| b.held) else {
            return false;
        };
        let bounds = self.desks[i].bounds();
        let desktop = &mut self.config.desktop;
        // Below 0 would mean their usual place.
        desktop.tools_x = ((at.0 - dx - bounds.x) / bounds.w).clamp(0.0, 1.0);
        desktop.tools_y = ((at.1 - dy - bounds.y) / bounds.h).clamp(0.0, 1.0);
        self.mark_desks_dirty();
        true
    }

    /// Lets go of the tools.
    pub(super) fn drop_tools(&mut self) -> bool {
        let held = self.state.brush.as_mut().and_then(|b| b.held.take());
        if held.is_some() {
            self.save_tools();
        }
        held.is_some()
    }

    fn save_tools(&mut self) {
        let desktop = &self.config.desktop;
        let (compact, x, y) = (desktop.tools_compact, desktop.tools_x, desktop.tools_y);
        self.save_config(|c| {
            c.desktop.tools_compact = compact;
            c.desktop.tools_x = x;
            c.desktop.tools_y = y;
        });
    }

    /// The stroke is done: it counts from now on.
    pub(super) fn end_stroke(&mut self) -> bool {
        let Some(brush) = &mut self.state.brush else {
            return false;
        };
        let Some(stroke) = brush.stroke.take() else {
            return false;
        };
        brush.fresh.push(stroke.clone());
        let screen = brush.screen;
        self.on_screen(screen, |app| {
            app.choose_depth(|choice| {
                // Painted over what was only found.
                choice.custom = true;
                choice.strokes.push(stroke);
            });
        });
        true
    }
}

/// Nothing of the user's in it: only what was found.
fn untouched(choice: &Choice) -> bool {
    choice.from_found && choice.strokes.is_empty()
}
