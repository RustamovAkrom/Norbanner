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

    /// Looks for what stands out in the wallpaper while a widget is behind
    /// it, on a worker.
    pub(super) fn keep_subject(&mut self) {
        let still = crate::ui::has_front(&self.config, &self.state);
        let number = self.state.wallpaper.as_ref().map(|(n, _)| *n);
        // Another wallpaper: what was chosen was for the one before.
        if self.state.depth_choice.as_ref().map(|(n, _)| *n) != number || !still {
            self.state.depth_choice = None;
            if self.state.brush.take().is_some() {
                self.mark_desks_dirty();
            }
        }
        // The last strokes are kept even if nothing shows them.
        let unkept =
            self.state.depth_choice.is_some() && self.subject_version != self.depth_version;
        let wanted = still
            && (self.state.brush.is_some()
                || unkept
                || crate::ui::music_wall(&self.config, &self.state)
                || self.config.desktop.widgets.iter().any(Widget::in_depth));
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
        let version = self.depth_version;
        if self.subject_wanted
            || (self.state.subject.as_ref().map(|(n, _)| *n) == Some(number)
                && self.subject_version == version)
        {
            return;
        }
        self.subject_wanted = true;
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
                let choice = if let Some(choice) = chosen {
                    if let Err(error) = subject::keep_choice(&image, &choice) {
                        norbanner_shell::log::line(&format!("could not keep the depth: {error}"));
                    }
                    choice
                } else {
                    subject::choice(&image)
                };
                let subject = Subject::of(&image, &choice);
                let _ = tx.send(super::Work::Subject(Box::new(Found {
                    number,
                    version,
                    choice,
                    subject,
                })));
                super::wake(control);
            });
        if started.is_err() {
            self.subject_wanted = false;
        }
    }

    pub(super) fn subject_found(&mut self, found: Found) {
        self.subject_wanted = false;
        if self.state.wallpaper.as_ref().map(|(n, _)| *n) == Some(found.number) {
            self.forget_subject();
            self.state.subject = Some((found.number, found.subject.map(Arc::new)));
            self.subject_version = found.version;
            if found.version == self.depth_version {
                self.state.depth_choice = Some((found.number, found.choice));
                if let Some(brush) = &mut self.state.brush {
                    brush.fresh.clear();
                }
            }
            // Looking for it took a lot of memory.
            self.rest_soon();
            self.mark_desks_dirty();
        }
        // Something was chosen meanwhile.
        self.keep_subject();
    }

    /// Changes what was chosen for this wallpaper.
    fn choose_depth(&mut self, change: impl FnOnce(&mut Choice)) {
        let Some((number, image)) = &self.state.wallpaper else {
            return;
        };
        let number = *number;
        let mut choice = match self.state.depth_choice.take() {
            Some((of, choice)) if of == number => choice,
            _ => subject::choice(image),
        };
        let before = choice.clone();
        change(&mut choice);
        let changed = choice != before;
        self.state.depth_choice = Some((number, choice));
        if changed {
            if let Some(brush) = &mut self.state.brush {
                brush.before.push(before);
            }
            self.depth_version = self.depth_version.wrapping_add(1);
        }
        self.keep_subject();
        self.mark_desks_dirty();
    }

    /// The front as it was found, or as the user painted it (the brush opens
    /// to go on with it).
    pub(super) fn depth_by_hand(&mut self, custom: bool) {
        if !custom {
            return self.choose_depth(|choice| choice.custom = false);
        }
        if !crate::ui::has_front(&self.config, &self.state) || self.state.wallpaper.is_none() {
            return;
        }
        let alone = !self.desk_editing;
        if alone {
            self.desk_perform(Desk::Edit(true));
        }
        self.take_desk_keys();
        self.state.brush = Some(Brush {
            alone,
            ..Brush::default()
        });
        self.choose_depth(|choice| choice.custom = !untouched(choice));
        if let Some(brush) = &mut self.state.brush {
            brush.before.clear();
        }
    }

    pub(super) fn pick_depth(&mut self, pick: Pick) {
        let Some(brush) = &mut self.state.brush else {
            return;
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
                if alone {
                    self.desk_perform(Desk::Edit(false));
                }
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
        self.mark_desks_dirty();
    }

    /// The place in the wallpaper under a point of layer `i`.
    fn in_wallpaper(&self, i: usize, at: (f32, f32)) -> Option<[f32; 2]> {
        let (_, wall) = self.state.wallpaper.as_ref()?;
        let size = (wall.width, wall.height);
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
        self.choose_depth(|choice| {
            // Painted over what was only found.
            choice.custom = true;
            choice.strokes.push(stroke);
        });
        true
    }
}

/// Nothing of the user's in it: only what was found.
fn untouched(choice: &Choice) -> bool {
    choice.from_found && choice.strokes.is_empty()
}
