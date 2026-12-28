//! The desktop's icons: where they go (as placed, or grouped in a box per
//! category), selecting several (a rectangle, Ctrl+click), moving them
//! together, sorting them and their menu.

use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use norbanner_config::FenceSetting;
use norbanner_core::geom::Rect;
use norbanner_shell::desktop_items;
use windows::Win32::{
    System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx},
    UI::{
        Input::KeyboardAndMouse::{
            GetDoubleClickTime, GetKeyState, VK_CONTROL, VK_DELETE, VK_ESCAPE, VK_Z,
        },
        WindowsAndMessaging::{
            CreateWindowExW, DestroyWindow, GetCursorPos, GetForegroundWindow, WS_EX_LAYERED,
            WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT, WS_POPUP, WS_VISIBLE,
        },
    },
};
use windows::{
    Win32::Foundation::{HWND, POINT},
    core::w,
};

use super::App;
use crate::{
    actions::{Action, Desk, Pick},
    desktop::DesktopLayer,
    menu::Entry,
    modules::{
        categories::{DESK_GROUPS, DeskGroup, desk_group},
        widgets::{self, DeskIcon, Fence},
    },
    strings::word,
};

/// Desktop items held by the pointer.
#[derive(Clone, Debug)]
pub struct IconDrag {
    /// The item grabbed, and every item that moves with it.
    pub anchor: String,
    pub ids: Vec<String>,
    /// The layer they were picked on, and where.
    pub layer: usize,
    pub from: (f32, f32),
    /// The layer the pointer is over now.
    pub over: usize,
    /// It has moved far enough to be a drag rather than a click.
    pub moved: bool,
    /// When it became a drag (the drop places fade in from then).
    pub since: Option<Instant>,
}

/// A category box held by the pointer.
#[derive(Clone, Debug)]
pub struct FenceDrag {
    pub key: String,
    pub layer: usize,
    pub from: (f32, f32),
    pub start: Rect,
    pub moved: bool,
    /// Sizing it from the corner instead of moving it.
    pub resize: bool,
}

/// A selection rectangle: its layer, its corners, and what was selected
/// before it began.
pub type Band = (usize, (f32, f32), (f32, f32), Vec<String>);

/// What dragged items go into.
enum DropInto {
    Folder(PathBuf),
    Bin,
}

/// Where files let go on a desktop show once they are in its folder.
pub struct Landing {
    /// The screen's number, and the point in its logical pixels.
    screen: u32,
    at: (f32, f32),
    /// The items there were before (lowercase): the others are the new ones.
    known: BTreeSet<String>,
    until: Instant,
}

/// How long what is dropped may take to begin to arrive.
const LANDING: Duration = Duration::from_secs(20);

/// The icon grid of a screen.
struct Grid {
    work: Rect,
    cell: (f32, f32),
    cols: u32,
    rows: u32,
    /// The cells widgets cover.
    blocked: Vec<bool>,
}

impl Grid {
    fn free(&self) -> usize {
        self.blocked.iter().filter(|b| !**b).count()
    }

    fn has(&self, (c, r): (i64, i64)) -> bool {
        (0..i64::from(self.cols)).contains(&c) && (0..i64::from(self.rows)).contains(&r)
    }

    fn index(&self, (c, r): (i64, i64)) -> usize {
        (c as u32 * self.rows + r as u32) as usize
    }
}

/// How many items without a place of their own a screen takes: half of its
/// `free` cells while there is `another` screen after it and they are to be
/// `spread`; all of them if not. `placed` ones are there already.
fn room_for_new(free: usize, placed: usize, spread: bool, another: bool) -> usize {
    let most = if spread && another { free / 2 } else { free };
    most.saturating_sub(placed)
}

/// Shares `total` things among screens with `free` places each, in
/// proportion and in order; the last one takes what is left.
fn share(total: usize, free: &[usize]) -> Vec<usize> {
    let all: usize = free.iter().sum::<usize>().max(1);
    let mut left = total;
    let last = free.len().saturating_sub(1);
    free.iter()
        .enumerate()
        .map(|(n, places)| {
            let some = if n == last {
                left
            } else {
                (total * places).div_ceil(all).min(left)
            };
            left -= some;
            some
        })
        .collect()
}

/// An unseen window that takes the keyboard when something on the desktop is
/// clicked, as Windows' desktop does. The desktop's own window cannot: it
/// would come in front of the applications.
pub struct DeskKeys(HWND);

impl DeskKeys {
    fn new() -> windows::core::Result<Self> {
        // SAFETY: A one-pixel layered popup of our class, never given any
        // content; destroyed in Drop.
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_LAYERED | WS_EX_TRANSPARENT,
                crate::screen::CLASS,
                w!("Norbanner desktop keys"),
                WS_POPUP | WS_VISIBLE,
                0,
                0,
                1,
                1,
                None,
                None,
                None,
                None,
            )?
        };
        Ok(Self(hwnd))
    }

    fn in_front(&self) -> bool {
        // SAFETY: Read-only query.
        unsafe { GetForegroundWindow() == self.0 }
    }
}

impl Drop for DeskKeys {
    fn drop(&mut self) {
        // SAFETY: Destroys our own window.
        unsafe {
            let _ = DestroyWindow(self.0);
        }
    }
}

/// Space at the top of a category box for its title.
const FENCE_HEAD: f32 = 34.0;
const FENCE_PAD: f32 = 8.0;
const FENCE_GAP: f32 = 12.0;

/// Menu ids from here on take something to a screen, by its number.
const SCREENS: u32 = 960;

/// Whether files let go on an item go into it.
pub(super) fn takes(item: &desktop_items::DesktopItem) -> bool {
    item.kind == desktop_items::Kind::Folder || item.id == desktop_items::RECYCLE_BIN
}

fn ctrl_held() -> bool {
    // SAFETY: Reads the keyboard state of this thread.
    unsafe { GetKeyState(i32::from(VK_CONTROL.0)) < 0 }
}

impl App {
    fn grouped(&self) -> bool {
        self.config.desktop.arrange == "categories"
    }

    /// The icon grid of a desktop layer.
    fn grid(&self, desk: &DesktopLayer, number: u32) -> Grid {
        let work = self.icon_area(desk);
        let cell = widgets::icon_cell(self.config.desktop.icon_size_px());
        let cols = (work.w / cell.0).floor().max(1.0) as u32;
        let rows = (work.h / cell.1).floor().max(1.0) as u32;
        Grid {
            work,
            cell,
            cols,
            rows,
            blocked: self.widget_cells(desk, number, work, cols, rows),
        }
    }

    /// The layer of screen `number`.
    pub(super) fn desk_of(&self, number: u32) -> Option<usize> {
        (0..self.desks.len()).find(|&i| self.desk_number(i) == number)
    }

    /// The layer under a point of the screen.
    pub(super) fn layer_at(&self, point: (i32, i32)) -> Option<usize> {
        self.desks.iter().position(|desk| {
            let r = desk.rect;
            (r.left..r.right).contains(&point.0) && (r.top..r.bottom).contains(&point.1)
        })
    }

    /// The layer under the pointer when a drag that began on layer `i` has it
    /// at `at` of that one, and the point in its own logical pixels.
    pub(super) fn over_layer(&self, i: usize, at: (f32, f32)) -> (usize, (f32, f32)) {
        let desk = &self.desks[i];
        let point = (
            desk.rect.left + (at.0 * desk.scale) as i32,
            desk.rect.top + (at.1 * desk.scale) as i32,
        );
        match self.layer_at(point).filter(|&j| j != i) {
            Some(j) => {
                let r = self.desks[j].rect;
                let there = self.desks[j].to_logical(point.0 - r.left, point.1 - r.top);
                (j, there)
            }
            None => (i, at),
        }
    }

    /// The screen saved for something, or the main one while it is away.
    fn here(&self, screen: u32) -> u32 {
        if (screen as usize) < self.desks.len() {
            screen
        } else {
            0
        }
    }

    fn icon_screen(&self, id: &str) -> u32 {
        let saved = self.config.desktop.icon_screens.get(&id.to_lowercase());
        self.here(saved.copied().unwrap_or(0))
    }

    /// Where each item goes on layer `i`, and the category boxes when they
    /// are grouped.
    pub(super) fn icon_layout(&self, i: usize) -> (Vec<DeskIcon>, Vec<Fence>) {
        if !self.config.desktop.icons {
            return (Vec::new(), Vec::new());
        }
        let number = self.desk_number(i);
        let selected = |id: &str| self.desk_selected.iter().any(|s| s == id);
        if self.grouped() {
            return self.fence_layout(number, &selected);
        }
        // What does not fit on a screen goes on to the next one.
        let mut carried: Vec<&desktop_items::DesktopItem> = Vec::new();
        for screen in 0..=number {
            let Some(desk) = self.desk_of(screen).map(|n| &self.desks[n]) else {
                continue;
            };
            let grid = self.grid(desk, screen);
            let another = (screen as usize) + 1 < self.desks.len();
            let mut items: Vec<_> = self
                .desk_items
                .iter()
                .filter(|item| self.icon_screen(&item.id) == screen)
                .map(|item| {
                    let saved = self.config.desktop.icon_cells.get(&item.id.to_lowercase());
                    (item, saved.map(|[c, r]| (*c, *r)))
                })
                .chain(carried.drain(..).map(|item| (item, None)))
                .collect();
            let placed = items.iter().filter(|(_, saved)| saved.is_some()).count();
            let spread = self.config.desktop.spread;
            let mut room = room_for_new(grid.free(), placed, spread, another);
            if another {
                items.retain(|(item, saved)| {
                    let stays = saved.is_some() || room > 0;
                    if saved.is_none() && room > 0 {
                        room -= 1;
                    }
                    if !stays {
                        carried.push(item);
                    }
                    stays
                });
            }
            let saved: Vec<_> = items.iter().map(|(_, saved)| *saved).collect();
            let cells = widgets::place_icons(grid.cols, grid.rows, &grid.blocked, &saved);
            let mut icons = Vec::new();
            for ((item, _), cell) in items.into_iter().zip(cells) {
                let Some((c, r)) = cell else {
                    carried.push(item);
                    continue;
                };
                icons.push(DeskIcon {
                    id: item.id.clone(),
                    name: item.name.clone(),
                    rect: cell_rect(grid.work, grid.cell, c, r),
                    selected: selected(&item.id),
                    folder: item.kind == desktop_items::Kind::Folder,
                });
            }
            if screen == number {
                return (icons, Vec::new());
            }
        }
        (Vec::new(), Vec::new())
    }

    /// The items held by the pointer, as they show on layer `i` when they
    /// come from another one: around the pointer as they were around the one
    /// grabbed.
    pub(super) fn visiting_icons(&self, i: usize) -> Vec<DeskIcon> {
        let Some(drag) = self
            .desk_icon_drag
            .as_ref()
            .filter(|d| d.moved && d.over == i && d.layer != i)
        else {
            return Vec::new();
        };
        let (Some((px, py)), Some(from)) = (self.desks[i].pointer, self.desks.get(drag.layer))
        else {
            return Vec::new();
        };
        let anchor = from.icons.iter().find(|(id, _)| *id == drag.anchor);
        let Some((_, anchor)) = anchor else {
            return Vec::new();
        };
        from.icons
            .iter()
            .filter(|(id, _)| drag.ids.contains(id))
            .filter_map(|(id, r)| {
                let item = self.desk_items.iter().find(|item| item.id == *id)?;
                Some(DeskIcon {
                    id: id.clone(),
                    name: item.name.clone(),
                    rect: Rect::new(
                        px + r.x - anchor.x - r.w / 2.0,
                        py + r.y - anchor.y - r.h / 2.0,
                        r.w,
                        r.h,
                    ),
                    selected: true,
                    folder: item.kind == desktop_items::Kind::Folder,
                })
            })
            .collect()
    }

    /// The boxes and items of screen `number`: its own, and those that do
    /// not fit on the ones before it.
    fn fence_layout(
        &self,
        number: u32,
        selected: &dyn Fn(&str) -> bool,
    ) -> (Vec<DeskIcon>, Vec<Fence>) {
        let mut carried: Vec<&str> = Vec::new();
        for screen in 0..=number {
            let Some(desk) = self.desk_of(screen).map(|n| &self.desks[n]) else {
                continue;
            };
            let groups: Vec<DeskGroup> = DESK_GROUPS
                .into_iter()
                .filter(|group| {
                    let saved = self.config.desktop.fences.get(group.key());
                    let home = self.here(saved.map_or(0, |f| f.screen));
                    home == screen || carried.contains(&group.key())
                })
                .collect();
            let another = (screen as usize) + 1 < self.desks.len();
            let layout = self.fences_on(desk, screen, groups, &carried, another, selected);
            if screen == number {
                return (layout.0, layout.1);
            }
            carried = layout.2;
        }
        (Vec::new(), Vec::new())
    }

    /// Items grouped in a glass box per category, the boxes flowing down
    /// and across the screen around the widgets. With `another` screen after
    /// this one, also the boxes that go on to it. The `carried` ones come
    /// from the screen before: the place they had is not of this one.
    fn fences_on(
        &self,
        desk: &DesktopLayer,
        number: u32,
        shown: Vec<DeskGroup>,
        carried: &[&str],
        another: bool,
        selected: &dyn Fn(&str) -> bool,
    ) -> (Vec<DeskIcon>, Vec<Fence>, Vec<&'static str>) {
        let work = self.icon_area(desk);
        let size = self.config.desktop.icon_size_px();
        let scale = widgets::icon_scale(size);
        let category_scale = widgets::category_scale(size);
        let cell = widgets::icon_cell(size);
        let fence_head = FENCE_HEAD * category_scale;
        let fence_pad = FENCE_PAD * category_scale;
        let fence_gap = FENCE_GAP * category_scale;
        let (bounds, safe) = self.widget_space(desk);
        let mut taken: Vec<Rect> = self
            .config
            .desktop
            .widgets
            .iter()
            .filter(|w| w.screen == number)
            .map(|w| widgets::rect_of(w, bounds, safe))
            .collect();
        // Each group's members and box size.
        struct Group<'a> {
            group: DeskGroup,
            members: Vec<&'a desktop_items::DesktopItem>,
            cols: u32,
            /// How many rows show.
            rows: u32,
            size: (f32, f32),
            setting: FenceSetting,
            /// Drawn as its title only this frame.
            rolled: bool,
        }
        let mut groups: Vec<Group> = shown
            .into_iter()
            .filter_map(|group| {
                let members: Vec<_> = self
                    .desk_items
                    .iter()
                    .filter(|item| desk_group(item, &self.config.desktop.icon_categories) == group)
                    .collect();
                if members.is_empty() {
                    return None;
                }
                let mut setting = self
                    .config
                    .desktop
                    .fences
                    .get(group.key())
                    .cloned()
                    .unwrap_or_default();
                if carried.contains(&group.key()) {
                    (setting.x, setting.y) = (-1.0, -1.0);
                }
                let n = members.len();
                let cols = if setting.columns > 0 {
                    setting.columns.max(1)
                } else {
                    (match n {
                        1..=2 => n,
                        3..=6 => 2,
                        _ => 3,
                    }) as u32
                };
                let rows = n.div_ceil(cols as usize) as u32;
                let w = (cols as f32 * cell.0 + fence_pad * 2.0)
                    .max(150.0 * scale)
                    .max(120.0);
                // A box that auto-hides rolls up unless the pointer is over
                // it (its place in the last frame decides that).
                let hovered = desk.pointer.is_some_and(|(px, py)| {
                    desk.fences
                        .iter()
                        .any(|(key, r)| key == group.key() && r.contains(px, py))
                });
                let rolled = setting.collapsed || (setting.auto_hide && !hovered);
                // A full box stops at the screen and scrolls: the wheel over
                // it moves its rows.
                let max_h = (work.h - fence_pad * 2.0).max(fence_head + cell.1);
                // The user can stop a box at any number of rows (even with
                // room to spare): 0 fits the content.
                let shown_rows = if setting.rows > 0 { setting.rows } else { rows };
                let h = if rolled {
                    fence_head
                } else {
                    (fence_head + shown_rows as f32 * cell.1 + fence_pad).min(max_h)
                };
                Some(Group {
                    group,
                    members,
                    cols,
                    rows: if rolled { 0 } else { shown_rows },
                    size: (w, h),
                    setting,
                    rolled,
                })
            })
            .collect();
        let mut rects: Vec<Option<Rect>> = vec![None; groups.len()];
        // Boxes the user placed keep their place (moved aside only if a
        // widget now sits there).
        for (n, g) in groups.iter().enumerate() {
            if g.setting.x < 0.0 || g.setting.y < 0.0 {
                continue;
            }
            let want = Rect::new(
                g.setting.x * bounds.w,
                g.setting.y * bounds.h,
                g.size.0,
                g.size.1,
            );
            let rect = widgets::free_spot(want, work, &taken).unwrap_or(want);
            taken.push(rect);
            rects[n] = Some(rect);
        }
        // The others flow down and across the screen around everything: up to
        // its middle when the next one is to take some of them.
        let right = if another && self.config.desktop.spread {
            work.x + work.w / 2.0
        } else {
            work.right()
        };
        let mut left_over = Vec::new();
        let (mut x, mut y, mut column_w) = (work.x + fence_pad, work.y + fence_pad, 0.0_f32);
        for (n, g) in groups.iter_mut().enumerate() {
            if rects[n].is_some() {
                continue;
            }
            let (w, h) = g.size;
            let mut spot = None;
            for _ in 0..400 {
                if y + h > work.bottom() - fence_pad && y > work.y + fence_pad {
                    x += column_w.max(w) + fence_gap;
                    y = work.y + fence_pad;
                    column_w = 0.0;
                }
                if x + w > right {
                    break;
                }
                let candidate = Rect::new(x, y, w, h);
                if widgets::overlaps(candidate, &taken) {
                    y += widgets::GRID * 2.0 * scale;
                    continue;
                }
                spot = Some(candidate);
                break;
            }
            if spot.is_none() && another {
                left_over.push(g.group.key());
                continue;
            }
            // The last screen is full that way: any gap will do, with fewer
            // rows if it has to be (the box scrolls), and never on another.
            let rect = spot
                .or_else(|| {
                    let corner = (work.x + fence_pad, work.y + fence_pad);
                    std::iter::once(h)
                        .chain(
                            (1..g.rows)
                                .rev()
                                .map(|rows| fence_head + rows as f32 * cell.1 + fence_pad)
                                .filter(|less| *less < h),
                        )
                        .find_map(|h| {
                            let want = Rect::new(corner.0, corner.1, w, h);
                            widgets::free_spot(want, work, &taken)
                        })
                })
                .unwrap_or_else(|| Rect::new(x.min(work.right() - w), y, w, h));
            g.size.1 = rect.h;
            y = rect.bottom() + fence_gap;
            column_w = column_w.max(w);
            taken.push(rect);
            rects[n] = Some(rect);
        }
        let mut icons = Vec::new();
        let mut fences = Vec::new();
        for (g, rect) in groups.iter().zip(rects) {
            let Some(rect) = rect else { continue };
            if !g.rolled {
                let view = Rect::new(
                    rect.x,
                    rect.y + fence_head,
                    rect.w,
                    (rect.h - fence_head - fence_pad).max(0.0),
                );
                let content = g.members.len().div_ceil(g.cols as usize) as f32 * cell.1;
                let offset = self
                    .fence_scroll
                    .get(g.group.key())
                    .copied()
                    .unwrap_or(0.0)
                    .min((content - view.h).max(0.0));
                for (k, item) in g.members.iter().enumerate() {
                    let (c, r) = (k as u32 % g.cols, k as u32 / g.cols);
                    let icon = Rect::new(
                        rect.x + fence_pad + c as f32 * cell.0,
                        rect.y + fence_head + r as f32 * cell.1 - offset,
                        cell.0,
                        cell.1,
                    );
                    // Only rows fully inside the box are drawn (and
                    // clickable): a half row would stick out of it.
                    if icon.y < view.y || icon.bottom() > view.bottom() {
                        continue;
                    }
                    icons.push(DeskIcon {
                        id: item.id.clone(),
                        name: item.name.clone(),
                        rect: icon,
                        selected: selected(&item.id),
                        folder: item.kind == desktop_items::Kind::Folder,
                    });
                }
            }
            fences.push(Fence {
                rect,
                title: g.group.label().to_string(),
                glyph: g.group.glyph(),
                key: g.group.key(),
                count: g.members.len(),
                // The arrow follows what is drawn: a box auto-hidden and
                // rolled up shows the "expand" chevron too.
                collapsed: g.rolled,
                background: g.setting.background.clone(),
                locked: g.setting.locked,
                auto_hide: g.setting.auto_hide,
            });
        }
        (icons, fences, left_over)
    }

    /// A press on a box's title: gets ready to move it (or, on its arrow,
    /// folds it).
    pub(super) fn press_fence(&mut self, i: usize, at: (f32, f32)) -> bool {
        let size = self.config.desktop.icon_size_px();
        let scale = widgets::category_scale(size);
        let hit_scale = widgets::category_hit_scale(size);
        let fence_head = FENCE_HEAD * scale;
        let Some((key, rect)) = self.desks[i]
            .fences
            .iter()
            .find(|(_, r)| {
                r.contains(at.0, at.1)
                    && (at.1 < r.y + fence_head
                        || (at.0 > r.right() - 22.0 * hit_scale
                            && at.1 > r.bottom() - 22.0 * hit_scale))
            })
            .cloned()
        else {
            return false;
        };
        // The corner sizes it; the arrow of the title folds it.
        let resize =
            at.0 > rect.right() - 22.0 * hit_scale && at.1 > rect.bottom() - 22.0 * hit_scale;
        if !resize && at.1 < rect.y + fence_head && at.0 > rect.right() - 30.0 * hit_scale {
            self.edit_fence(&key, |f| f.collapsed = !f.collapsed);
            return true;
        }
        // Locked: the press is taken but no move starts (the title's menu
        // still opens on a right click).
        if self
            .config
            .desktop
            .fences
            .get(&key)
            .is_some_and(|f| f.locked)
        {
            return true;
        }
        // The bottom-right corner sizes it.
        let resize =
            at.0 > rect.right() - 22.0 * hit_scale && at.1 > rect.bottom() - 22.0 * hit_scale;
        self.desk_fence_drag = Some(FenceDrag {
            key,
            layer: i,
            from: at,
            start: rect,
            moved: false,
            resize,
        });
        true
    }

    /// Moves a box being dragged.
    pub(super) fn drag_fence(&mut self, i: usize, at: (f32, f32)) -> bool {
        let scale = widgets::icon_scale(self.config.desktop.icon_size_px());
        let cell = widgets::icon_cell(self.config.desktop.icon_size_px());
        let fence_head = FENCE_HEAD * scale;
        let fence_pad = FENCE_PAD * scale;
        let Some(drag) = self.desk_fence_drag.as_mut().filter(|d| d.layer == i) else {
            return false;
        };
        let (dx, dy) = (at.0 - drag.from.0, at.1 - drag.from.1);
        if !drag.moved && dx * dx + dy * dy < 25.0 {
            return true;
        }
        drag.moved = true;
        let drag = drag.clone();
        if drag.resize {
            // Columns and rows from where the corner is dragged.
            let cols = (((at.0 - drag.start.x) - fence_pad * 2.0) / cell.0)
                .round()
                .clamp(1.0, 16.0) as u32;
            let rows = ((at.1 - drag.start.y - fence_head - fence_pad) / cell.1)
                .round()
                .max(1.0) as u32;
            let setting = self.config.desktop.fences.entry(drag.key).or_default();
            setting.columns = cols;
            setting.rows = rows;
            self.desks[i].dirty = true;
            return true;
        }
        // On the screen the pointer is over, held by the same point.
        let (over, (px, py)) = self.over_layer(i, at);
        let number = self.desk_number(over);
        let bounds = self.desks[over].bounds();
        let snap = |v: f32| (v / widgets::GRID).round() * widgets::GRID;
        let x =
            snap(px - (drag.from.0 - drag.start.x)).clamp(0.0, (bounds.w - drag.start.w).max(0.0));
        let y =
            snap(py - (drag.from.1 - drag.start.y)).clamp(0.0, (bounds.h - drag.start.h).max(0.0));
        let setting = self.config.desktop.fences.entry(drag.key).or_default();
        setting.x = x / bounds.w;
        setting.y = y / bounds.h;
        if setting.screen != number {
            setting.screen = number;
            self.mark_desks_dirty();
        }
        self.desks[over].dirty = true;
        true
    }

    /// Lets go of a box: it stays where it was dropped.
    pub(super) fn drop_fence(&mut self) -> bool {
        let Some(drag) = self.desk_fence_drag.take() else {
            return false;
        };
        if drag.moved {
            self.save_fences();
        }
        self.mark_desks_dirty();
        true
    }

    fn edit_fence(&mut self, key: &str, change: impl FnOnce(&mut FenceSetting)) {
        change(
            self.config
                .desktop
                .fences
                .entry(key.to_string())
                .or_default(),
        );
        self.save_fences();
        self.mark_desks_dirty();
    }

    fn save_fences(&mut self) {
        let fences = self.config.desktop.fences.clone();
        self.save_config(|c| c.desktop.fences = fences);
    }

    /// Where dragged items could land on layer `i` (free cells, as boxes)
    /// and where they will (the cells under them), or the category box
    /// under the pointer when grouped.
    pub(super) fn drop_places(&self, i: usize) -> (Vec<Rect>, Vec<Rect>, Option<String>, f32) {
        if let Some((_, at)) = self.desk_visitor.filter(|(over, _)| *over == i) {
            return self.visitor_place(i, at);
        }
        let Some(drag) = self
            .desk_icon_drag
            .as_ref()
            .filter(|d| d.moved && d.over == i)
        else {
            return (Vec::new(), Vec::new(), None, 0.0);
        };
        let fade = drag.since.map_or(1.0, |since| {
            (since.elapsed().as_secs_f32() / 0.18).clamp(0.0, 1.0)
        });
        let Some(pointer) = self.desks[i].pointer else {
            return (Vec::new(), Vec::new(), None, fade);
        };
        // Over a folder or the bin they go into it: it lights up, nothing
        // else.
        if let Some((r, _)) = self.under(i, &drag.ids, pointer) {
            return (Vec::new(), vec![r], None, fade);
        }
        if self.grouped() {
            let fence = self.desks[i]
                .fences
                .iter()
                .find(|(_, r)| r.contains(pointer.0, pointer.1))
                .map(|(key, _)| key.clone());
            return (Vec::new(), Vec::new(), fence, fade);
        }
        let grid = self.grid(&self.desks[i], self.desk_number(i));
        let free = self.free_cells(i, &grid, &drag.ids);
        let slots = (0..grid.cols * grid.rows)
            .filter(|&n| free[n as usize])
            .map(|n| cell_rect(grid.work, grid.cell, n / grid.rows, n % grid.rows))
            .collect();
        let targets = self
            .wanted_cells(drag, &grid, pointer)
            .into_iter()
            .map(|(_, (c, r))| cell_rect(grid.work, grid.cell, c as u32, r as u32))
            .collect();
        (slots, targets, None, fade)
    }

    /// Where something dragged from another program will land on layer `i`:
    /// in the folder under it, or on the free cell nearest.
    fn visitor_place(
        &self,
        i: usize,
        at: (f32, f32),
    ) -> (Vec<Rect>, Vec<Rect>, Option<String>, f32) {
        let into = self.desks[i].icons.iter().find(|(id, r)| {
            r.contains(at.0, at.1) && self.desk_items.iter().any(|x| x.id == *id && takes(x))
        });
        if let Some((_, r)) = into {
            return (Vec::new(), vec![*r], None, 1.0);
        }
        if self.grouped() {
            let fence = self.desks[i]
                .fences
                .iter()
                .find(|(_, r)| r.contains(at.0, at.1));
            return (
                Vec::new(),
                Vec::new(),
                fence.map(|(key, _)| key.clone()),
                1.0,
            );
        }
        let grid = self.grid(&self.desks[i], self.desk_number(i));
        let free = self.free_cells(i, &grid, &[]);
        let (c, r) = cell_at_point(grid.work, grid.cell, at, grid.cols, grid.rows);
        let target = widgets::nearest_free((c as u32, r as u32), grid.rows, &free)
            .map(|(c, r)| cell_rect(grid.work, grid.cell, c, r));
        (Vec::new(), target.into_iter().collect(), None, 1.0)
    }

    /// The cells of layer `i` nothing holds, but for the items `moving`.
    fn free_cells(&self, i: usize, grid: &Grid, moving: &[String]) -> Vec<bool> {
        let mut free: Vec<bool> = grid.blocked.iter().map(|b| !b).collect();
        for (id, r) in &self.desks[i].icons {
            let at = cell_of_rect(grid.work, grid.cell, r);
            if !moving.contains(id) && grid.has(at) {
                free[grid.index(at)] = false;
            }
        }
        free
    }

    /// The cell of `grid` each dragged item would take with the pointer at
    /// `at`: the one grabbed under it, the others around as they were.
    fn wanted_cells(
        &self,
        drag: &IconDrag,
        grid: &Grid,
        at: (f32, f32),
    ) -> Vec<(String, (i64, i64))> {
        let Some(from) = self.desks.get(drag.layer) else {
            return Vec::new();
        };
        let work = self.icon_area(from);
        let Some(anchor) = from
            .icons
            .iter()
            .find(|(id, _)| *id == drag.anchor)
            .map(|(_, r)| cell_of_rect(work, grid.cell, r))
        else {
            return Vec::new();
        };
        let to = cell_at_point(grid.work, grid.cell, at, grid.cols, grid.rows);
        let mut wanted: Vec<_> = from
            .icons
            .iter()
            .filter(|(id, _)| drag.ids.contains(id))
            .map(|(id, r)| {
                let (c, r) = cell_of_rect(work, grid.cell, r);
                let c = (c + to.0 - anchor.0).clamp(0, i64::from(grid.cols) - 1);
                let r = (r + to.1 - anchor.1).clamp(0, i64::from(grid.rows) - 1);
                (id.clone(), (c, r))
            })
            .collect();
        wanted.sort_by_key(|(_, cell)| *cell);
        wanted
    }

    /// A box's menu: its columns, folding it, letting the shell place it
    /// again, and how the desktop is organized.
    pub(super) fn fence_menu(&mut self, i: usize, key: &str, at: (i32, i32)) {
        let setting = self
            .config
            .desktop
            .fences
            .get(key)
            .cloned()
            .unwrap_or_default();
        let columns: Vec<Entry> = (0..=5)
            .map(|n| {
                let label = if n == 0 {
                    word("columns_auto").to_string()
                } else {
                    n.to_string()
                };
                Entry::Check(900 + n, label, setting.columns == n)
            })
            .collect();
        let entries = vec![
            Entry::SubIcon(word("columns").into(), crate::icons::APPS, columns),
            Entry::SubIcon(
                word("background").into(),
                crate::icons::APPS,
                ["glass", "liquid", "frosted", "dark", "solid", "none"]
                    .iter()
                    .enumerate()
                    .map(|(n, name)| {
                        Entry::Check(
                            920 + n as u32,
                            word(name).to_string(),
                            setting.background == *name,
                        )
                    })
                    .collect(),
            ),
            Entry::Icon(
                910,
                word(if setting.collapsed {
                    "expand"
                } else {
                    "collapse"
                })
                .into(),
                crate::icons::EXPAND_LESS,
            ),
            Entry::Icon(
                911,
                word("place_automatically").into(),
                crate::icons::CACHED,
            ),
            Entry::Icon(
                912,
                word(if setting.locked { "unlock" } else { "lock" }).into(),
                crate::icons::LOCK,
            ),
            Entry::Icon(
                913,
                word(if setting.auto_hide {
                    "auto_hide_off"
                } else {
                    "auto_hide"
                })
                .into(),
                crate::icons::EXPAND_LESS,
            ),
            Entry::Separator,
            self.organize_entry(),
        ];
        let mut entries = entries;
        if let Some(screens) = self.screens_entry(SCREENS, self.desk_number(i)) {
            entries.insert(entries.len() - 2, screens);
        }
        let Some(chosen) =
            crate::menu::show_entries(self.menu_ctx(), self.desks[i].hwnd, at.0, at.1, &entries)
        else {
            return;
        };
        match chosen {
            n @ 900..=905 => self.edit_fence(key, |f| f.columns = n - 900),
            910 => self.edit_fence(key, |f| f.collapsed = !f.collapsed),
            911 => self.edit_fence(key, |f| {
                f.x = -1.0;
                f.y = -1.0;
            }),
            912 => self.edit_fence(key, |f| f.locked = !f.locked),
            913 => self.edit_fence(key, |f| f.auto_hide = !f.auto_hide),
            n @ 920..=925 => self.edit_fence(key, |f| {
                f.background = ["glass", "liquid", "frosted", "dark", "solid", "none"]
                    [(n - 920) as usize]
                    .to_string();
            }),
            n if (SCREENS..SCREENS + self.desks.len() as u32).contains(&n) => {
                self.edit_fence(key, |f| {
                    (f.x, f.y, f.screen) = (-1.0, -1.0, n - SCREENS);
                });
            }
            n => {
                self.organize(n);
            }
        }
    }

    /// A press on an item: picks it (Ctrl adds or removes it) and gets
    /// ready to move the selection.
    pub(super) fn press_icon(&mut self, i: usize, id: String, at: (f32, f32)) {
        if ctrl_held() {
            if let Some(n) = self.desk_selected.iter().position(|s| *s == id) {
                self.desk_selected.remove(n);
            } else {
                self.desk_selected.push(id.clone());
            }
        } else if !self.desk_selected.contains(&id) {
            self.desk_selected = vec![id.clone()];
        }
        self.mark_desks_dirty();
        if self.desk_selected.contains(&id) {
            self.desk_icon_drag = Some(IconDrag {
                anchor: id,
                ids: self.desk_selected.clone(),
                layer: i,
                from: at,
                over: i,
                moved: false,
                since: None,
            });
        }
    }

    /// Gives the keyboard to the desktop, for the keys that act on what is
    /// selected on it.
    pub(super) fn take_desk_keys(&mut self) {
        if self.desk_keys.is_none() {
            match DeskKeys::new() {
                Ok(keys) => self.desk_keys = Some(keys),
                Err(error) => {
                    norbanner_shell::log::line(&format!("desktop keys: {error}"));
                    return;
                }
            }
        }
        if let Some(keys) = self.desk_keys.as_ref().filter(|keys| !keys.in_front()) {
            super::take_focus(keys.0);
        }
    }

    /// A key while the desktop has the keyboard: Delete sends the selected
    /// items to the Recycle Bin, or removes the widget being edited. `true`
    /// if it was for the desktop. While the wallpaper's front is painted,
    /// Escape ends it and Ctrl+Z undoes a stroke.
    pub(super) fn desk_key(&mut self, vk: u16, ctrl: bool) -> bool {
        if !self.desk_keys.as_ref().is_some_and(DeskKeys::in_front) {
            return false;
        }
        if self.state.wall_panel.is_some() && vk == VK_ESCAPE.0 {
            self.choose_wall(crate::modules::music_wall::Choose::Done);
            return true;
        }
        if self.state.brush.is_some() {
            let pick = match vk {
                _ if vk == VK_ESCAPE.0 => Pick::Done,
                _ if vk == VK_Z.0 && ctrl => Pick::Undo,
                _ => return false,
            };
            self.perform(Action::Desk(Desk::Pick(pick)));
            return true;
        }
        if vk != VK_DELETE.0 {
            return false;
        }
        if self.desk_editing {
            if let Some(widget) = self.desk_focus {
                self.perform(Action::Desk(Desk::Remove(widget)));
            }
        } else {
            let ids = self.desk_selected.clone();
            if !self.files_of(&ids).is_empty() {
                self.put_into(&ids, DropInto::Bin);
            }
        }
        true
    }

    /// Dragged items over an application's window: from here on Windows
    /// drags their files, so that program can take them.
    pub(super) fn carry_out(&mut self, i: usize, x: i32, y: i32) {
        let rect = self.desks[i].rect;
        let point = POINT {
            x: rect.left + x,
            y: rect.top + y,
        };
        let Some(ids) = self
            .desk_icon_drag
            .as_ref()
            .filter(|drag| drag.moved)
            .map(|drag| drag.ids.clone())
        else {
            return;
        };
        if !super::belongs_to_an_app(point) {
            return;
        }
        let files = self.files_of(&ids);
        if files.is_empty() {
            return;
        }
        // Windows keeps the button's release for itself.
        self.desks[i].pressed = None;
        self.carried_out = self.desk_icon_drag.take();
        self.drag_out = Some(files);
        crate::dragdrop::set_own_items(true);
        self.mark_desks_dirty();
    }

    /// Items carried over a program but let go back on the desktop or the
    /// bar: dropped there as if they had never left.
    pub(super) fn bring_back(&mut self, drag: &IconDrag) {
        let mut point = POINT::default();
        // SAFETY: Out-pointer is a valid local.
        if unsafe { GetCursorPos(&raw mut point) }.is_err() || super::belongs_to_an_app(point) {
            return;
        }
        let under = self.layer_at((point.x, point.y));
        if let Some(i) = under {
            let r = self.desks[i].rect;
            self.let_go(i, drag, (point.x - r.left, point.y - r.top));
        }
    }

    /// A press on bare desktop: clears the selection (unless Ctrl) and
    /// starts a selection rectangle.
    pub(super) fn press_empty(&mut self, i: usize, at: (f32, f32)) {
        if !ctrl_held() && !self.desk_selected.is_empty() {
            self.desk_selected.clear();
            self.mark_desks_dirty();
        }
        self.desk_band = Some((i, at, at, self.desk_selected.clone()));
    }

    /// The pointer moved while a rectangle is drawn: everything it touches
    /// is selected (with what was selected before, when Ctrl started it).
    pub(super) fn drag_band(&mut self, i: usize, at: (f32, f32)) -> bool {
        let Some((layer, from, _, before)) = self.desk_band.clone() else {
            return false;
        };
        if layer != i {
            return false;
        }
        self.desk_band = Some((layer, from, at, before.clone()));
        let band = band_rect(from, at);
        let mut chosen = before;
        for (id, r) in &self.desks[i].icons {
            let touches = r.x < band.right()
                && r.right() > band.x
                && r.y < band.bottom()
                && r.bottom() > band.y;
            if touches && !chosen.contains(id) {
                chosen.push(id.clone());
            }
        }
        self.desk_selected = chosen;
        self.desks[i].dirty = true;
        true
    }

    /// The selection rectangle being drawn, if any, on layer `i`.
    pub(super) fn band_on(&self, i: usize) -> Option<Rect> {
        self.desk_band
            .as_ref()
            .filter(|(layer, from, to, _)| {
                *layer == i && (from.0 - to.0).abs() + (from.1 - to.1).abs() > 4.0
            })
            .map(|(_, from, to, _)| band_rect(*from, *to))
    }

    /// A click on an item (no drag): a second one soon after opens it; a
    /// plain click keeps only it selected.
    pub(super) fn click_icon(&mut self, id: &str) {
        if !ctrl_held() {
            self.desk_selected = vec![id.to_string()];
            self.mark_desks_dirty();
        }
        let now = Instant::now();
        // SAFETY: Reads a system setting.
        let window = std::time::Duration::from_millis(u64::from(unsafe { GetDoubleClickTime() }));
        let double = self
            .desk_click
            .as_ref()
            .is_some_and(|(at, last)| last == id && now.duration_since(*at) <= window);
        if double {
            self.desk_click = None;
            super::desk::open_item(id.to_string());
        } else {
            self.desk_click = Some((now, id.to_string()));
        }
    }

    /// The folder at `at` on layer `i` that the dragged items `ids` can go
    /// into: where it is drawn and its path. Never one of them.
    fn under(&self, i: usize, ids: &[String], at: (f32, f32)) -> Option<(Rect, DropInto)> {
        let (id, r) = self.desks[i]
            .icons
            .iter()
            .find(|(id, r)| r.contains(at.0, at.1) && !ids.contains(id))?;
        let item = self.desk_items.iter().find(|item| item.id == *id)?;
        if self.files_of(ids).is_empty() {
            return None;
        }
        if item.id == desktop_items::RECYCLE_BIN {
            return Some((*r, DropInto::Bin));
        }
        if item.kind != desktop_items::Kind::Folder {
            return None;
        }
        // A shortcut to a folder leads to it.
        let folder = if item.target.is_empty() {
            item.path.clone()?
        } else {
            PathBuf::from(&item.target)
        };
        Some((*r, DropInto::Folder(folder)))
    }

    /// The files and folders among these items (the Recycle Bin is none).
    pub(super) fn files_of(&self, ids: &[String]) -> Vec<PathBuf> {
        self.desk_items
            .iter()
            .filter(|item| ids.contains(&item.id))
            .filter_map(|item| item.path.clone())
            .collect()
    }

    /// Moves the dragged items into a folder or the bin, off the UI thread:
    /// Windows may ask something, or take its time.
    fn put_into(&mut self, ids: &[String], place: DropInto) {
        let files = self.files_of(ids);
        self.desk_selected.clear();
        self.mark_desks_dirty();
        let _ = std::thread::Builder::new()
            .name("move-files".into())
            .spawn(move || {
                // SAFETY: COM for this worker thread only.
                let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
                match place {
                    DropInto::Folder(folder) => desktop_items::move_into(&files, &folder),
                    DropInto::Bin => desktop_items::recycle(&files),
                };
            });
    }

    /// Opens the launcher's field with the item's name in it, to change it.
    fn ask_icon_name(&mut self, id: &str) {
        let item = self.desk_items.iter().find(|item| item.id == id);
        // The Recycle Bin is no file, and without the launcher there is
        // nowhere to type.
        let Some(name) = item
            .filter(|item| item.path.is_some() && self.config.launcher.enabled)
            .map(|item| item.name.clone())
        else {
            return desktop_items::properties(id);
        };
        self.open_launcher_at(&format!("rename {name}"));
        self.launcher.renaming = Some((id.to_string(), name));
        self.refresh_launcher();
    }

    /// Renames the item asked for; `false` if the name is taken. Its place
    /// and its category go with it.
    pub(super) fn rename_icon(&mut self, typed: &str) -> bool {
        let Some((id, shown)) = self.launcher.renaming.clone() else {
            return true;
        };
        let to = desktop_items::renamed(Path::new(&id), &shown, typed);
        let new = to.to_string_lossy().to_string();
        if new == id {
            return true;
        }
        let (old_key, new_key) = (id.to_lowercase(), new.to_lowercase());
        if old_key != new_key && to.exists() {
            self.tell(
                crate::modules::notice::Kind::Failed,
                word("rename_taken"),
                typed,
            );
            return false;
        }
        let desktop = &mut self.config.desktop;
        if let Some(cell) = desktop.icon_cells.get(&old_key).copied() {
            desktop.icon_cells.insert(new_key.clone(), cell);
            if let Some(screen) = desktop.icon_screens.remove(&old_key) {
                desktop.icon_screens.insert(new_key.clone(), screen);
            }
            self.save_icon_cells();
        }
        if let Some(category) = self.config.desktop.icon_categories.get(&old_key).cloned() {
            self.save_config(|c| {
                c.desktop.icon_categories.insert(new_key, category);
            });
        }
        self.desk_selected.clear();
        let _ = std::thread::Builder::new()
            .name("rename-file".into())
            .spawn(move || {
                // SAFETY: COM for this worker thread only.
                let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
                desktop_items::rename(Path::new(&id), &to);
            });
        true
    }

    /// Drops the dragged items: in a folder or the bin, they go into it; in a category box, they take its category;
    /// placed freely, they keep their arrangement around the item grabbed.
    pub(super) fn drop_icons(&mut self, i: usize, drag: &IconDrag, at: (f32, f32)) {
        if let Some((_, place)) = self.under(i, &drag.ids, at) {
            return self.put_into(&drag.ids, place);
        }
        if self.grouped() {
            if let Some(key) = self.fence_at(i, at) {
                self.set_category(&drag.ids, Some(&key));
            }
            return;
        }
        let grid = self.grid(&self.desks[i], self.desk_number(i));
        let wanted = self.wanted_cells(drag, &grid, at);
        self.put_icons(i, &grid, wanted);
    }

    fn fence_at(&self, i: usize, at: (f32, f32)) -> Option<String> {
        self.desks[i]
            .fences
            .iter()
            .find(|(_, r)| r.contains(at.0, at.1))
            .map(|(key, _)| key.clone())
    }

    /// Puts items on layer `i`, each at the cell wanted or the free one
    /// nearest. The ones already there keep theirs.
    fn put_icons(&mut self, i: usize, grid: &Grid, wanted: Vec<(String, (i64, i64))>) {
        let number = self.desk_number(i);
        let moving: Vec<String> = wanted.iter().map(|(id, _)| id.clone()).collect();
        let mut free = self.free_cells(i, grid, &moving);
        for (id, r) in self.desks[i].icons.clone() {
            // One whose own screen is away is only a guest here.
            let key = id.to_lowercase();
            let home = self.config.desktop.icon_screens.get(&key).copied();
            let guest =
                self.config.desktop.icon_cells.contains_key(&key) && home.unwrap_or(0) != number;
            if !guest && !moving.contains(&id) {
                self.keep_cell(&id, number, cell_of_rect(grid.work, grid.cell, &r));
            }
        }
        for (id, cell) in wanted {
            let spot = widgets::nearest_free((cell.0 as u32, cell.1 as u32), grid.rows, &free);
            if let Some((c, r)) = spot {
                let cell = (i64::from(c), i64::from(r));
                free[grid.index(cell)] = false;
                self.keep_cell(&id, number, cell);
            }
        }
        self.save_icon_cells();
        self.mark_desks_dirty();
    }

    /// Notes the place of an item, to be saved.
    pub(super) fn keep_cell(&mut self, id: &str, screen: u32, (c, r): (i64, i64)) {
        let key = id.to_lowercase();
        let desktop = &mut self.config.desktop;
        if screen == 0 {
            desktop.icon_screens.remove(&key);
        } else {
            desktop.icon_screens.insert(key.clone(), screen);
        }
        desktop.icon_cells.insert(key, [c as u32, r as u32]);
    }

    /// Takes items to screen `number`, to its first free cells (or, grouped,
    /// their box).
    fn send_icons(&mut self, ids: &[String], number: u32) {
        let Some(i) = self.desk_of(number) else {
            return;
        };
        let grid = self.grid(&self.desks[i], number);
        self.put_icons(
            i,
            &grid,
            ids.iter().map(|id| (id.clone(), (0, 0))).collect(),
        );
    }

    /// Something of another program over a desktop window, or gone from it.
    pub(super) fn desk_dragged(&mut self, hwnd: isize, at: Option<(i32, i32)>) {
        let visitor = at.and_then(|(x, y)| {
            let i = self.desk_index(hwnd)?;
            Some((i, self.desks[i].to_logical(x, y)))
        });
        let last = std::mem::replace(&mut self.desk_visitor, visitor);
        for i in [last, visitor].into_iter().flatten().map(|(i, _)| i) {
            if last != visitor
                && let Some(desk) = self.desks.get_mut(i)
            {
                desk.dirty = true;
            }
        }
    }

    /// Files let go on a desktop: Windows is taking them to its folder, and
    /// they show where they were dropped. One that was there already only
    /// changes place.
    pub(super) fn desk_dropped(&mut self, hwnd: isize, at: (i32, i32), files: &[PathBuf]) {
        let Some(i) = self.desk_index(hwnd) else {
            return;
        };
        let at = self.desks[i].to_logical(at.0, at.1);
        self.expect_items(i, at);
        let here: Vec<String> = self
            .desk_items
            .iter()
            .filter(|item| files.iter().any(|f| item.path.as_ref() == Some(f)))
            .map(|item| item.id.clone())
            .collect();
        if !here.is_empty() {
            self.place_new(i, at, here);
        }
    }

    /// What comes to the desktop from now on goes to `at` of layer `i`.
    fn expect_items(&mut self, i: usize, at: (f32, f32)) {
        self.desk_landing = Some(Landing {
            screen: self.desk_number(i),
            at,
            known: self
                .desk_items
                .iter()
                .map(|item| item.id.to_lowercase())
                .collect(),
            until: Instant::now() + LANDING,
        });
    }

    fn place_new(&mut self, i: usize, at: (f32, f32), ids: Vec<String>) {
        if self.grouped() {
            if let Some(key) = self.fence_at(i, at) {
                self.set_category(&ids, Some(&key));
            }
            return;
        }
        let grid = self.grid(&self.desks[i], self.desk_number(i));
        let cell = cell_at_point(grid.work, grid.cell, at, grid.cols, grid.rows);
        self.put_icons(i, &grid, ids.into_iter().map(|id| (id, cell)).collect());
    }

    /// The desktop's items were listed again: the new ones that were being
    /// waited for go where they were dropped.
    pub(super) fn land_items(&mut self) {
        let Some(landing) = self.desk_landing.as_mut() else {
            return;
        };
        let new: Vec<String> = self
            .desk_items
            .iter()
            .filter(|item| landing.known.insert(item.id.to_lowercase()))
            .map(|item| item.id.clone())
            .collect();
        let (screen, at) = (landing.screen, landing.at);
        if Instant::now() > landing.until {
            self.desk_landing = None;
            return;
        }
        if !new.is_empty()
            && let Some(i) = self.desk_of(screen)
        {
            self.place_new(i, at, new);
        }
    }

    /// An app from the launcher let go over the desktop, at (`x`, `y`) of
    /// screen window `i`: a shortcut to it is left there.
    pub(super) fn app_to_desktop(&mut self, i: usize, app_id: &str, (x, y): (i32, i32)) {
        let screen = &self.screens[i];
        let (lx, ly) = screen.to_logical(x, y);
        let point = (screen.rect.left + x, screen.rect.top + y);
        let inside = lx >= 0.0 && ly >= 0.0 && point.0 < screen.rect.right;
        if (inside && screen.owns(lx, ly))
            || super::belongs_to_an_app(POINT {
                x: point.0,
                y: point.1,
            })
        {
            return;
        }
        let Some(over) = self.layer_at(point) else {
            return;
        };
        let r = self.desks[over].rect;
        let at = self.desks[over].to_logical(point.0 - r.left, point.1 - r.top);
        self.expect_items(over, at);
        let name = self.state.apps.iter().find(|app| app.id == app_id);
        let name = name.map_or_else(|| "App".to_string(), |app| app.name.clone());
        let id = app_id.to_string();
        let _ = std::thread::Builder::new()
            .name("desktop-shortcut".into())
            .spawn(move || {
                // SAFETY: COM for this worker thread only.
                let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
                if desktop_items::add_shortcut(&id, &name).is_none() {
                    norbanner_shell::log::line("could not leave a shortcut on the desktop");
                }
            });
    }

    /// Shares what there is among the screens, so that no one has it all:
    /// icons in proportion to each one's room, boxes by what they hold.
    fn spread_out(&mut self) {
        let screens = self.desks.len() as u32;
        if screens < 2 {
            return;
        }
        if self.grouped() {
            let chosen = &self.config.desktop.icon_categories;
            let count = |group: &DeskGroup| {
                let of = |item: &&desktop_items::DesktopItem| desk_group(item, chosen) == *group;
                self.desk_items.iter().filter(of).count()
            };
            let boxes: Vec<(DeskGroup, usize)> = DESK_GROUPS
                .into_iter()
                .map(|group| (group, count(&group)))
                .filter(|(_, count)| *count > 0)
                .collect();
            let each = boxes
                .iter()
                .map(|(_, count)| *count)
                .sum::<usize>()
                .div_ceil(screens as usize)
                .max(1);
            let mut before = 0;
            for (group, count) in boxes {
                let screen = ((before / each) as u32).min(screens - 1);
                before += count;
                let fences = &mut self.config.desktop.fences;
                let setting = fences.entry(group.key().to_string()).or_default();
                if !setting.locked {
                    (setting.x, setting.y, setting.screen) = (-1.0, -1.0, screen);
                }
            }
            self.save_fences();
        } else {
            // In the order they are seen: screen by screen, down the columns.
            let place = |id: &str| {
                let key = id.to_lowercase();
                let cell = self.config.desktop.icon_cells.get(&key);
                (self.icon_screen(id), cell.copied().unwrap_or([u32::MAX; 2]))
            };
            let mut ids: Vec<String> = self.desk_items.iter().map(|x| x.id.clone()).collect();
            ids.sort_by_cached_key(|id| place(id));
            let grids: Vec<Grid> = (0..screens)
                .filter_map(|n| Some(self.grid(&self.desks[self.desk_of(n)?], n)))
                .collect();
            let free: Vec<usize> = grids.iter().map(Grid::free).collect();
            let mut ids = ids.into_iter();
            for (n, (grid, some)) in grids.iter().zip(share(ids.len(), &free)).enumerate() {
                let here: Vec<String> = ids.by_ref().take(some).collect();
                self.fill(grid, n as u32, &here);
            }
            self.save_icon_cells();
        }
        self.mark_desks_dirty();
    }

    /// Puts `ids` in order down the columns of screen `number`.
    fn fill(&mut self, grid: &Grid, number: u32, ids: &[String]) {
        let none = vec![None; ids.len()];
        let cells = widgets::place_icons(grid.cols, grid.rows, &grid.blocked, &none);
        for (id, cell) in ids.iter().zip(cells) {
            match cell {
                Some((c, r)) => self.keep_cell(id, number, (i64::from(c), i64::from(r))),
                None => {
                    self.config.desktop.icon_cells.remove(&id.to_lowercase());
                }
            }
        }
    }

    /// Gives items a category (`None`: back to the guessed one).
    fn set_category(&mut self, ids: &[String], key: Option<&str>) {
        for id in ids {
            let lower = id.to_lowercase();
            let guessed = self
                .desk_items
                .iter()
                .find(|item| item.id == *id)
                .map(|item| desk_group(item, &std::collections::BTreeMap::new()).key());
            match key {
                Some(key) if Some(key) != guessed => {
                    self.config
                        .desktop
                        .icon_categories
                        .insert(lower, key.to_string());
                }
                _ => {
                    self.config.desktop.icon_categories.remove(&lower);
                }
            }
        }
        let chosen = self.config.desktop.icon_categories.clone();
        self.save_config(|c| c.desktop.icon_categories = chosen);
        self.mark_desks_dirty();
    }

    /// Lays every item out again, column by column: by name, or by type
    /// (category, then name).
    fn sort_icons(&mut self, by_type: bool) {
        let mut order: Vec<usize> = (0..self.desk_items.len()).collect();
        if by_type {
            let chosen = self.config.desktop.icon_categories.clone();
            order.sort_by_key(|&n| {
                let item = &self.desk_items[n];
                let group = desk_group(item, &chosen);
                (
                    DESK_GROUPS
                        .iter()
                        .position(|g| *g == group)
                        .unwrap_or(usize::MAX),
                    item.name.to_lowercase(),
                )
            });
        }
        // Each screen keeps its own.
        self.config.desktop.icon_cells.clear();
        for i in 0..self.desks.len() {
            let number = self.desk_number(i);
            let grid = self.grid(&self.desks[i], number);
            let ids: Vec<String> = order
                .iter()
                .map(|&n| self.desk_items[n].id.clone())
                .filter(|id| self.icon_screen(id) == number)
                .collect();
            self.fill(&grid, number, &ids);
        }
        self.set_arrange("free");
        self.save_icon_cells();
    }

    fn set_arrange(&mut self, arrange: &str) {
        let arrange = arrange.to_string();
        self.config.desktop.arrange.clone_from(&arrange);
        self.save_config(|c| c.desktop.arrange = arrange);
        self.mark_desks_dirty();
    }

    /// The "Organize" submenu of the desktop's menu (ids 700…).
    pub(super) fn organize_entry(&self) -> Entry {
        let mut entries = vec![
            Entry::Check(700, word("arrange_free").into(), !self.grouped()),
            Entry::Check(701, word("arrange_categories").into(), self.grouped()),
            Entry::Separator,
            Entry::Icon(702, word("sort_name").into(), crate::icons::SORT_BY_ALPHA),
            Entry::Icon(703, word("sort_type").into(), crate::icons::APPS),
        ];
        if self.desks.len() > 1 {
            entries.extend([
                Entry::Separator,
                Entry::Icon(704, word("spread_out").into(), crate::icons::APPS),
                Entry::Check(705, word("spread_auto").into(), self.config.desktop.spread),
            ]);
        }
        Entry::SubIcon(
            word("organize").into(),
            crate::icons::SORT_BY_ALPHA,
            entries,
        )
    }

    /// "Move to screen": the other screens, from id `first` on.
    fn screens_entry(&self, first: u32, now: u32) -> Option<Entry> {
        let screens: Vec<Entry> = (0..self.desks.len() as u32)
            .filter(|n| *n != now)
            .map(|n| {
                let name = word("screen_n").replace("{}", &(n + 1).to_string());
                Entry::Icon(first + n, name, crate::icons::WALLPAPER)
            })
            .collect();
        (!screens.is_empty()).then(|| {
            Entry::SubIcon(
                word("move_to_screen").into(),
                crate::icons::WALLPAPER,
                screens,
            )
        })
    }

    /// Runs a choice of the "Organize" submenu; `false` if it was not one.
    pub(super) fn organize(&mut self, chosen: u32) -> bool {
        match chosen {
            700 => self.set_arrange("free"),
            701 => self.set_arrange("categories"),
            702 => self.sort_icons(false),
            703 => self.sort_icons(true),
            704 => self.spread_out(),
            705 => {
                let on = !self.config.desktop.spread;
                self.config.desktop.spread = on;
                self.save_config(|c| c.desktop.spread = on);
                self.mark_desks_dirty();
            }
            _ => return false,
        }
        true
    }

    /// The menu of the selected items: Windows' own (Open with, Send to,
    /// Copy, Delete…), with "Move to category" when they are grouped.
    pub(super) fn icon_menu(&mut self, i: usize, at: (i32, i32)) {
        let ids = self.desk_selected.clone();
        if ids.is_empty() {
            return;
        }
        let mut ours = Vec::new();
        if self.grouped() {
            let mut groups: Vec<Entry> = DESK_GROUPS
                .iter()
                .enumerate()
                .map(|(n, g)| Entry::Icon(800 + n as u32, g.label().into(), g.glyph()))
                .collect();
            groups.push(Entry::Separator);
            groups.push(Entry::Icon(
                899,
                word("guess_category").into(),
                crate::icons::CACHED,
            ));
            ours.push(Entry::SubIcon(
                word("move_to_category").into(),
                crate::icons::FOLDER,
                groups,
            ));
        }
        if !self.grouped()
            && let Some(screens) = self.screens_entry(SCREENS, self.desk_number(i))
        {
            ours.push(screens);
        }
        // A program or shortcut (a game's launcher) can join the bar.
        const PIN: u32 = 700;
        let pinnable = ids.len() == 1 && {
            let lower = ids[0].to_lowercase();
            [".exe", ".lnk", ".url", ".bat", ".cmd"]
                .iter()
                .any(|ext| lower.ends_with(ext))
        };
        if pinnable {
            ours.push(Entry::Icon(
                PIN,
                crate::strings::text().pin_to_bar.into(),
                crate::icons::ADD,
            ));
        }
        let target = if ids.len() == 1 {
            crate::menu::ShellTarget::Item(&ids[0])
        } else {
            crate::menu::ShellTarget::Items(&ids)
        };
        let choice = crate::menu::show_shell(
            self.menu_ctx(),
            self.desks[i].hwnd,
            at.0,
            at.1,
            &target,
            &ours,
            true,
        );
        match choice {
            crate::menu::ShellChoice::Rename => self.ask_icon_name(&ids[0]),
            crate::menu::ShellChoice::Ours(899) => self.set_category(&ids, None),
            crate::menu::ShellChoice::Ours(PIN) => self.pin_path(&ids[0]),
            crate::menu::ShellChoice::Ours(n)
                if (SCREENS..SCREENS + self.desks.len() as u32).contains(&n) =>
            {
                self.send_icons(&ids, n - SCREENS);
            }
            crate::menu::ShellChoice::Ours(n)
                if (800..800 + DESK_GROUPS.len() as u32).contains(&n) =>
            {
                let key = DESK_GROUPS[(n - 800) as usize].key();
                self.set_category(&ids, Some(key));
            }
            _ => {}
        }
        // A copy, delete or rename shows in the folder within a moment.
        self.request_desk_items();
    }
}

fn cell_rect(work: Rect, cell: (f32, f32), c: u32, r: u32) -> Rect {
    Rect::new(
        work.x + c as f32 * cell.0,
        work.y + r as f32 * cell.1,
        cell.0,
        cell.1,
    )
}

fn cell_of_rect(work: Rect, cell: (f32, f32), rect: &Rect) -> (i64, i64) {
    (
        ((rect.x - work.x) / cell.0).round().max(0.0) as i64,
        ((rect.y - work.y) / cell.1).round().max(0.0) as i64,
    )
}

fn cell_at_point(
    work: Rect,
    cell: (f32, f32),
    point: (f32, f32),
    cols: u32,
    rows: u32,
) -> (i64, i64) {
    (
        (((point.0 - work.x) / cell.0).floor() as i64).clamp(0, i64::from(cols) - 1),
        (((point.1 - work.y) / cell.1).floor() as i64).clamp(0, i64::from(rows) - 1),
    )
}

fn band_rect(a: (f32, f32), b: (f32, f32)) -> Rect {
    Rect::new(
        a.0.min(b.0),
        a.1.min(b.1),
        (a.0 - b.0).abs(),
        (a.1 - b.1).abs(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drag_target_uses_the_selected_icon_cell_size() {
        let work = Rect::new(100.0, 50.0, 1200.0, 800.0);
        for size in [16, 32, 46, 64] {
            let cell = widgets::icon_cell(size);
            let point = (work.x + cell.0 * 1.5, work.y + cell.1 * 2.5);

            assert_eq!(cell_at_point(work, cell, point, 4, 4), (1, 2));
        }
    }

    #[test]
    fn new_items_go_on_to_the_next_screen_when_one_is_half_full() {
        assert_eq!(room_for_new(40, 0, true, true), 20);
        assert_eq!(room_for_new(40, 15, true, true), 5);
        assert_eq!(room_for_new(40, 30, true, true), 0);
        // One screen, or not wanted: all of it.
        assert_eq!(room_for_new(40, 30, true, false), 10);
        assert_eq!(room_for_new(40, 30, false, true), 10);
    }

    #[test]
    fn what_is_shared_adds_up() {
        assert_eq!(share(10, &[50, 50]), [5, 5]);
        assert_eq!(share(9, &[60, 30]), [6, 3]);
        assert_eq!(share(3, &[50, 50, 50]), [1, 1, 1]);
        assert_eq!(share(5, &[0, 0]), [0, 5]);
        assert_eq!(share(1, &[10, 90]), [1, 0]);
        assert!(share(7, &[]).is_empty());
    }

    #[test]
    fn drag_target_clamps_to_the_grid_edges() {
        let work = Rect::new(100.0, 50.0, 500.0, 400.0);
        let cell = widgets::icon_cell(32);

        assert_eq!(cell_at_point(work, cell, (0.0, 0.0), 4, 4), (0, 0));
        assert_eq!(cell_at_point(work, cell, (900.0, 900.0), 4, 4), (3, 3));
    }
}
