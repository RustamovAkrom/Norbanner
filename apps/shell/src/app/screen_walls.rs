//! A wallpaper of its own for a screen, over the one every screen shows: a
//! picture, a GIF or a video, set by the screen's number in the settings.
//! While that screen is drawn, its wallpaper takes the place of the shared
//! one in the state, so its glass and its boxes are made of it too.

use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::Arc,
    thread,
    time::Instant,
};

use norbanner_config::Desktop;
use norbanner_shell::{
    icons::IconImage,
    subject::{Choice, Subject},
    wallpaper,
};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};

use super::{App, Work, wake};
use crate::{
    live_wallpaper::Live,
    modules::{depth::Search, notice::Kind},
    render::paint,
    state::SystemState,
    strings::word,
};

/// The numbers of these pictures start here: never one of the shared
/// wallpaper's, whose count starts at 0.
const FIRST: u32 = 1 << 30;

type Numbered = Option<(u32, Arc<IconImage>)>;

pub struct ScreenWall {
    path: PathBuf,
    /// The picture (or a video's still) at the screen's size, and small and
    /// blurred, for the glass.
    still: Numbered,
    glass: Numbered,
    live: Option<Live>,
    /// It could not be played: its still stays.
    failed: bool,
    /// The animated one has a frame to show.
    moving: bool,
    before: Option<(u32, Arc<IconImage>, Instant)>,
    /// What stands out in it, and what the user chose.
    subject: Option<(u32, Option<Arc<Subject>>)>,
    choice: Option<(u32, Choice)>,
    search: Search,
}

pub type ScreenWalls = BTreeMap<u32, ScreenWall>;

impl ScreenWall {
    fn new(path: PathBuf) -> Self {
        Self {
            path,
            still: None,
            glass: None,
            live: None,
            failed: false,
            moving: false,
            before: None,
            subject: None,
            choice: None,
            search: Search::default(),
        }
    }

    /// It has something to show.
    fn ready(&self) -> bool {
        self.still.is_some() || self.moving
    }

    /// The animated one, if it has a frame to show (`moving`, which is in the
    /// state while this wallpaper is on).
    pub fn live(&self, moving: bool) -> Option<&Live> {
        self.live.as_ref().filter(|_| moving)
    }

    fn swap(&mut self, state: &mut SystemState) {
        std::mem::swap(&mut state.wallpaper, &mut self.still);
        std::mem::swap(&mut state.backdrop, &mut self.glass);
        std::mem::swap(&mut state.wallpaper_before, &mut self.before);
        std::mem::swap(&mut state.live, &mut self.moving);
        std::mem::swap(&mut state.subject, &mut self.subject);
        std::mem::swap(&mut state.depth_choice, &mut self.choice);
        std::mem::swap(&mut state.depth_search, &mut self.search);
    }
}

/// Puts screen `number` in the state, with its own wallpaper if it has one
/// ready (`true`). [`take_off`] must follow: it puts the main one back.
pub fn put_on(state: &mut SystemState, walls: &mut ScreenWalls, number: u32) -> bool {
    state.screen = number;
    let Some(wall) = walls.get_mut(&number).filter(|wall| wall.ready()) else {
        return false;
    };
    state.own_wall = Some(wall.moving);
    wall.swap(state);
    true
}

pub fn take_off(state: &mut SystemState, walls: &mut ScreenWalls) {
    let number = std::mem::take(&mut state.screen);
    if state.own_wall.take().is_some()
        && let Some(wall) = walls.get_mut(&number)
    {
        wall.swap(state);
    }
}

fn forget(wall: &ScreenWall) {
    for (kind, image) in [("desk-wallpaper", &wall.still), ("desk-glass", &wall.glass)] {
        if let Some((number, _)) = image {
            paint::forget_image(crate::state::image_key(&format!("{kind}:{number}")));
        }
    }
    if let Some((number, _)) = &wall.subject {
        paint::forget_image(crate::modules::depth::subject_key(*number));
    }
}

impl App {
    /// Reads, starts or lets go of each screen's own wallpaper to match the
    /// settings; an animated one rests while its screen is covered.
    pub(super) fn sync_screen_walls(&mut self) {
        let wanted: BTreeMap<u32, (PathBuf, u32, bool)> = (0..self.desks.len())
            .filter_map(|i| {
                let number = self.desk_number(i);
                let path = Path::new(self.config.desktop.own_wallpaper(number));
                let desk = &self.desks[i];
                let side = (desk.rect.right - desk.rect.left)
                    .max(desk.rect.bottom - desk.rect.top)
                    .max(640) as u32;
                path.is_file().then(|| {
                    let covered = desk.covered && !desk.raised();
                    (number, (path.to_path_buf(), side, covered))
                })
            })
            .collect();
        let before = self.screen_walls.len();
        self.screen_walls.retain(|number, wall| {
            let stays = wanted
                .get(number)
                .is_some_and(|(path, ..)| *path == wall.path);
            if !stays {
                forget(wall);
            }
            stays
        });
        let mut changed = self.screen_walls.len() != before;
        // What was being painted went with its wallpaper.
        if self
            .state
            .brush
            .as_ref()
            .is_some_and(|b| b.screen > 0 && !self.screen_walls.contains_key(&b.screen))
        {
            self.state.brush = None;
        }
        for (number, (path, side, covered)) in wanted {
            // Under the musical one, nothing is played.
            let hidden = self.config.desktop.music_on(number, true) && !self.state.engine;
            if !self.screen_walls.contains_key(&number) {
                self.read_screen_wall(number, path.clone(), side);
                self.screen_walls
                    .insert(number, ScreenWall::new(path.clone()));
                changed = true;
            }
            let Some(wall) = self.screen_walls.get_mut(&number) else {
                continue;
            };
            let moves = wallpaper::media(&path).is_some_and(wallpaper::Media::moves);
            if wall.live.is_none() && moves && !hidden && !wall.failed {
                wall.live = Live::open(&path.to_string_lossy(), side, &self.gpu);
                wall.failed = wall.live.is_none();
                changed = true;
            }
            if let Some(live) = wall.live.as_mut() {
                live.set_paused(covered);
                live.sleep(Instant::now());
                wall.failed = live.failed();
                if wall.failed || hidden {
                    wall.live = None;
                    wall.moving = false;
                    changed = true;
                }
            }
        }
        if changed {
            self.rest_soon();
            self.mark_all_dirty();
        }
    }

    fn read_screen_wall(&self, number: u32, path: PathBuf, side: u32) {
        let tx = self.work_tx.clone();
        let control = self.control.0 as isize;
        let _ = thread::Builder::new()
            .name("screen-wallpaper".into())
            .spawn(move || {
                // SAFETY: COM for this worker thread only.
                let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
                let Some(sharp) = wallpaper::full(&path, side) else {
                    norbanner_shell::log::line("a screen's own wallpaper could not be read");
                    return;
                };
                let mut glass = crate::backdrop::shrink(&sharp, 360);
                let radius = (glass.width.max(glass.height) / 30).max(2) as usize;
                crate::backdrop::blur(&mut glass, radius);
                let _ = tx.send(Work::ScreenWall(number, path, sharp, glass));
                wake(control);
            });
    }

    pub(super) fn screen_wall_read(
        &mut self,
        number: u32,
        path: &Path,
        sharp: IconImage,
        glass: IconImage,
    ) {
        let Some(wall) = self
            .screen_walls
            .get_mut(&number)
            .filter(|wall| wall.path == path)
        else {
            // Another one was chosen since.
            return;
        };
        forget(wall);
        let id = FIRST + self.screen_wall_count;
        self.screen_wall_count += 1;
        wall.still = Some((id, Arc::new(sharp)));
        wall.glass = Some((id, Arc::new(glass)));
        self.rest_soon();
        self.mark_all_dirty();
    }

    /// The newest frame of each screen's animated wallpaper. Whether any
    /// changed.
    pub(super) fn advance_screen_walls(&mut self, now: Instant) -> bool {
        let mut changed = false;
        for wall in self.screen_walls.values_mut() {
            if let Some(live) = wall.live.as_mut() {
                changed |= live.advance(&self.gpu, now);
                wall.moving = live.shown();
            }
        }
        changed
    }

    pub(super) fn any_live(&self) -> bool {
        self.live.is_some() || self.screen_walls.values().any(|w| w.live.is_some())
    }

    /// Every animated wallpaper there is.
    pub(super) fn lives(&self) -> impl Iterator<Item = &Live> {
        self.live
            .iter()
            .chain(self.screen_walls.values().filter_map(|w| w.live.as_ref()))
    }

    /// Whether screen `number` shows a wallpaper of its own.
    pub(super) fn has_own_wall(&self, number: u32) -> bool {
        self.state.own_wall.is_some() && self.state.screen == number
            || self
                .screen_walls
                .get(&number)
                .is_some_and(ScreenWall::ready)
    }

    /// The screens that show one of their own.
    pub(super) fn own_walls(&self) -> Vec<u32> {
        let all = self.screen_walls.keys().copied();
        all.filter(|&n| self.has_own_wall(n)).collect()
    }

    /// Does `act` with what screen `number` shows in the state.
    pub(super) fn on_screen<T>(&mut self, number: u32, act: impl FnOnce(&mut Self) -> T) -> T {
        if self.state.screen == number {
            return act(self);
        }
        put_on(&mut self.state, &mut self.screen_walls, number);
        let done = act(self);
        take_off(&mut self.state, &mut self.screen_walls);
        done
    }

    /// Whether screen `number` shows the musical wallpaper.
    pub(super) fn musical(&self, number: u32) -> bool {
        self.config.desktop.enabled
            && !self.state.engine
            && self
                .config
                .desktop
                .music_on(number, self.has_own_wall(number))
    }

    /// Changes the desktop's settings, and keeps them.
    pub(super) fn change_desktop(&mut self, change: impl Fn(&mut Desktop)) {
        change(&mut self.config.desktop);
        self.save_config(|c| change(&mut c.desktop));
    }

    /// The picture Windows shows, in a file that stays: Windows' own copy
    /// changes with the next one.
    fn windows_picture() -> Option<PathBuf> {
        let now = wallpaper::current()?;
        if now.extension().is_some() {
            return Some(now);
        }
        let info = std::fs::metadata(&now).ok()?;
        let at = info
            .modified()
            .ok()?
            .duration_since(std::time::UNIX_EPOCH)
            .ok()?;
        let folder = norbanner_config::data_dir().join("screens");
        let kept = folder.join(format!("windows-{}.jpg", at.as_secs()));
        if !kept.is_file() {
            std::fs::create_dir_all(&folder).ok()?;
            std::fs::copy(&now, &kept).ok()?;
        }
        Some(kept)
    }

    /// Before something of screen `number`'s changes: the screens that go
    /// with it keep what they show as their own, so nothing changes there.
    pub(super) fn part_screens(&mut self, number: u32) {
        let screens = self.desks.len() as u32;
        // Wallpaper Engine's is not the shell's to keep.
        if screens < 2 || self.state.engine {
            return;
        }
        let parting = match number {
            0 => 1..screens,
            n => n..n + 1,
        };
        let shared = if self.config.desktop.live_wallpaper.is_empty() {
            Self::windows_picture()
        } else {
            Some(PathBuf::from(&self.config.desktop.live_wallpaper))
        };
        let shared = shared.filter(|path| path.is_file()).unwrap_or_default();
        for n in parting {
            let followed = self.config.desktop.own_wallpaper(n).is_empty();
            let path = shared.to_string_lossy();
            self.change_desktop(|d| d.keep_screen(n, &path));
            if !followed || path.is_empty() {
                continue;
            }
            // The picture is already here: no reading, and no other shows
            // meanwhile.
            let mut wall = ScreenWall::new(shared.clone());
            let id = FIRST + self.screen_wall_count;
            self.screen_wall_count += 1;
            let renumber = |of: &Numbered| of.as_ref().map(|(_, image)| (id, image.clone()));
            wall.still = renumber(&self.state.wallpaper);
            wall.glass = renumber(&self.state.backdrop);
            if wall.still.is_some() {
                self.screen_walls.insert(n, wall);
            }
        }
        self.sync_screen_walls();
        self.keep_subject();
        self.mark_all_dirty();
    }

    /// Gives screen `number` a wallpaper of its own, over the musical one
    /// too.
    pub(super) fn set_screen_wall(&mut self, number: u32, path: &str) {
        self.change_desktop(|d| {
            let look = d.screens.entry(number.to_string()).or_default();
            look.wallpaper = path.into();
            look.music.clear();
        });
        self.screen_wall_changed();
    }

    /// Screen `number` shows what the main one does again.
    pub(super) fn follow_main(&mut self, number: u32) {
        self.change_desktop(|d| {
            d.screens.remove(&number.to_string());
        });
        self.screen_wall_changed();
    }

    /// Screen `number`'s animated wallpaper gives way to Windows' picture.
    pub(super) fn stop_screen_live(&mut self, number: u32) {
        let picture = Self::windows_picture().unwrap_or_default();
        self.set_screen_wall(number, &picture.to_string_lossy());
        self.tell(Kind::Done, word("wall_live_off"), "");
    }

    /// Turns screen `number`'s own musical wallpaper on or off.
    pub(super) fn set_screen_music(&mut self, number: u32, on: bool) {
        self.change_desktop(|d| {
            let look = d.screens.entry(number.to_string()).or_default();
            look.music = if on { "on" } else { "off" }.into();
        });
        self.screen_wall_changed();
    }

    fn screen_wall_changed(&mut self) {
        self.state.beats = crate::modules::music_wall::Beats::default();
        self.state.wall_panel = None;
        self.sync_screen_walls();
        self.keep_subject();
        self.sync_lyrics();
        self.mark_all_dirty();
        self.mark_desks_dirty();
    }

    /// Asks for a screen's own wallpaper.
    pub(super) fn pick_screen_wall(&mut self, number: u32) {
        self.pick_apart(move || {
            Work::ScreenPicked(number, crate::picker::wallpaper(word("screen_wall")))
        });
    }

    /// The picture or video chosen for a screen of its own.
    pub(super) fn screen_wall_picked(&mut self, number: u32, path: Option<String>) {
        self.picking = false;
        let Some(path) = path else {
            return;
        };
        if wallpaper::media(Path::new(&path)).is_none() {
            return self.tell(
                Kind::Failed,
                word("wall_failed"),
                word("wall_unsupported_body"),
            );
        }
        self.set_screen_wall(number, &path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use norbanner_config::Config;

    fn picture(number: u32) -> Numbered {
        let image = IconImage {
            width: 1,
            height: 1,
            bgra: vec![0; 4],
        };
        Some((number, Arc::new(image)))
    }

    #[test]
    fn each_screen_shows_what_is_its_own() {
        let mut config = Config::default();
        let mut state = SystemState {
            wallpaper: picture(3),
            subject: Some((3, None)),
            ..Default::default()
        };
        let mut wall = ScreenWall::new("C:\\a.jpg".into());
        wall.still = picture(FIRST);
        let mut walls = ScreenWalls::from([(1, wall)]);
        let number = |of: &Numbered| of.as_ref().map(|(n, _)| *n);

        // The depth chosen on the second screen is of its wallpaper alone.
        assert!(put_on(&mut state, &mut walls, 1));
        assert_eq!(number(&state.wallpaper), Some(FIRST));
        assert!(state.subject.is_none() && crate::ui::has_front(&config, &state));
        state.depth_choice = Some((FIRST, Choice::default()));
        state.depth_search.version = 5;
        take_off(&mut state, &mut walls);
        assert_eq!((state.screen, state.own_wall), (0, None));
        assert_eq!(number(&state.wallpaper), Some(3));
        assert!(state.depth_choice.is_none() && state.subject.is_some());
        assert_eq!(state.depth_search.version, 0);

        // Musical on the main one only, then on the second only.
        let mut musical = |config: &Config, n| {
            put_on(&mut state, &mut walls, n);
            let shows = crate::ui::music_wall(config, &state);
            take_off(&mut state, &mut walls);
            shows
        };
        config.desktop.music_wallpaper = true;
        assert_eq!([0, 1, 2].map(|n| musical(&config, n)), [true, false, true]);
        config.desktop.keep_screen(1, "");
        config.desktop.music_wallpaper = false;
        if let Some(look) = config.desktop.screens.get_mut("1") {
            look.music = "on".into();
        }
        assert_eq!([0, 1, 2].map(|n| musical(&config, n)), [false, true, false]);
    }
}
