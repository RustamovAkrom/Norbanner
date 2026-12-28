//! What is on the desktop. One wallpaper shows at a time: Wallpaper
//! Engine's while it has one, else the animated one (a GIF or a video the
//! shell plays), else the picture set in Windows. Setting one takes the
//! other off, and a notice says what was replaced or why it could not be.

use std::{
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};

use norbanner_shell::wallpaper::{self, Media, media};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};

use super::{App, Work, wake};
use crate::{
    live_wallpaper::Live,
    modules::{
        launcher::Status,
        notice::{Kind, Notice},
    },
    strings::word,
};

/// How long the animated wallpaper waits for the picture that replaces it
/// to be read, so nothing else shows in between.
const HANDOVER: Duration = Duration::from_secs(3);

impl App {
    /// Says what happened: in the launcher while it is open, and in a notice
    /// when it is not or there is more to say.
    pub(super) fn tell(&mut self, kind: Kind, title: &str, body: &str) {
        use crate::inbox::Kind as Kept;
        let kept = match kind {
            Kind::Done => Kept::Done,
            Kind::Info | Kind::Message => Kept::Info,
            Kind::Failed => Kept::Failed,
            Kind::LowBattery => Kept::LowBattery,
        };
        self.tell_as(kind, kept, title, body);
    }

    /// The same, kept in the notification centre as `kept`.
    pub(super) fn tell_as(
        &mut self,
        kind: Kind,
        kept: crate::inbox::Kind,
        title: &str,
        body: &str,
    ) {
        let open = self.screens.iter().any(|s| s.launcher.wanted);
        if open {
            self.launcher.set_status(match kind {
                Kind::Failed | Kind::LowBattery => Status::Failed(title.into()),
                Kind::Done | Kind::Info | Kind::Message => Status::Done(title.into()),
            });
        } else {
            // What was being done is over: the launcher must not open on it.
            self.launcher.status = None;
        }
        if !open || !body.is_empty() {
            self.remember(kept, title, body);
            self.state.notice = Some(Notice {
                kind,
                title: title.into(),
                body: body.into(),
                at: Instant::now(),
                action: None,
                from: None,
                life: crate::modules::notice::Life::default(),
            });
        }
        self.mark_all_dirty();
    }

    /// Opens the launcher with `command` typed after its prefix.
    pub(super) fn open_launcher_at(&mut self, command: &str) {
        if !self.config.launcher.enabled {
            return;
        }
        if !self.screens.iter().any(|s| s.launcher.wanted)
            && let Some(i) = self.pointer_screen()
        {
            self.open_keyboard_drawer(i, true);
        }
        self.launcher.clear();
        self.launcher.query = format!("{}{command}", self.config.launcher.action_prefix);
        self.refresh_launcher();
    }

    /// The launcher's rows again, and the pictures they need.
    pub(super) fn refresh_launcher(&mut self) {
        self.launcher.refresh(&self.state.apps, &self.config);
        self.request_wall_thumbs();
        self.request_visible_icons();
        self.mark_all_dirty();
    }

    /// Reads the pictures of the wallpapers near the ones shown, on a
    /// worker, a few at a time.
    pub(super) fn request_wall_thumbs(&mut self) {
        let Some(gallery) = &mut self.launcher.gallery else {
            return;
        };
        let wanted = gallery.wanted(&self.launcher.items, self.launcher.first);
        if wanted.is_empty() {
            return;
        }
        let tx = self.work_tx.clone();
        let control = self.control.0 as isize;
        let _ = thread::Builder::new()
            .name("wallpaper-thumbs".into())
            .spawn(move || {
                // SAFETY: COM for this worker thread only.
                let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
                for path in wanted {
                    let image = wallpaper::preview(&path, 320);
                    let _ = tx.send(Work::WallThumb(path, image));
                    wake(control);
                }
            });
    }

    /// The file the colours and the glass are made from: the picture being
    /// set, else what is seen.
    pub(super) fn wallpaper_files(&self) -> impl FnOnce() -> Vec<PathBuf> + Send + 'static {
        let setting = self.wall_setting.clone();
        let live = self.live_path().to_string();
        move || setting.map_or_else(|| wallpaper::visible(&live), |path| vec![path])
    }

    /// Whether the colours and the glass come from a picture of the screen:
    /// a wallpaper program draws what no file has.
    pub(super) fn samples_screen(&self) -> bool {
        self.config.desktop.sample_screen
            && !self.config.desktop.wallpaper
            && self.wall_setting.is_none()
            && self.live_path().is_empty()
            && !self.musical(0)
    }

    /// Whether the musical wallpaper shows on any screen.
    pub(super) fn music_wall(&self) -> bool {
        self.musical(0) || (0..self.desks.len()).any(|i| self.musical(self.desk_number(i)))
    }

    /// Puts the musical wallpaper on, over any other one, or takes it off:
    /// the one there was comes back. Never over Wallpaper Engine's. On screen
    /// `target` alone, or (`None`) on the main one and those that follow it.
    pub(super) fn set_music_wall(&mut self, target: Option<u32>, on: bool) {
        if on && !self.config.desktop.enabled {
            return self.tell(
                Kind::Failed,
                word("music_wall_failed"),
                word("music_wall_needs_desktop"),
            );
        }
        if on && wallpaper::engine_showing().is_some() {
            return self.tell(
                Kind::Failed,
                word("music_wall_failed"),
                word("music_wall_engine_body"),
            );
        }
        let number = target.unwrap_or(0);
        if self
            .config
            .desktop
            .music_on(number, self.has_own_wall(number))
            == on
        {
            return;
        }
        if target.is_some() {
            self.part_screens(number);
        }
        if number == 0 {
            self.save_music_wall(on);
            self.music_wall_changed();
        } else {
            self.set_screen_music(number, on);
        }
        if on {
            self.tell(
                Kind::Done,
                word("music_wall_on"),
                word("music_wall_on_body"),
            );
        } else {
            self.tell(Kind::Done, word("music_wall_off"), "");
        }
    }

    pub(super) fn save_music_wall(&mut self, on: bool) {
        if self.config.desktop.music_wallpaper != on {
            self.config.desktop.music_wallpaper = on;
            self.save_config(|c| c.desktop.music_wallpaper = on);
        }
    }

    /// The musical wallpaper came or went: what it needs, and what it
    /// takes the place of.
    pub(super) fn music_wall_changed(&mut self) {
        self.state.beats = crate::modules::music_wall::Beats::default();
        self.state.wall_panel = None;
        // The front comes from Windows' picture, not from the video's.
        self.read_wallpaper();
        self.sync_live();
        self.keep_subject();
        self.sync_lyrics();
        self.mark_all_dirty();
        self.mark_desks_dirty();
    }

    /// The animated wallpaper, if one can show: it needs Norbanner's
    /// desktop.
    fn live_path(&self) -> &str {
        if self.config.desktop.enabled && !self.musical(0) {
            &self.config.desktop.live_wallpaper
        } else {
            ""
        }
    }

    /// Puts `path` on screen `target` alone, or (`None`) on the main one and
    /// those that follow it.
    pub(super) fn set_wallpaper_on(&mut self, target: Option<u32>, path: PathBuf) {
        let Some(number) = target else {
            return self.set_wallpaper(path);
        };
        if number == 0 {
            self.part_screens(0);
            return self.set_wallpaper(path);
        }
        let failed = word("wall_failed");
        if media(&path).is_none() {
            return self.tell(Kind::Failed, failed, word("wall_unsupported_body"));
        }
        if !path.is_file() {
            return self.tell(Kind::Failed, failed, word("wall_missing_body"));
        }
        if let Some(gallery) = &mut self.launcher.gallery {
            gallery.applied(&path);
        }
        self.set_screen_wall(number, &path.to_string_lossy());
        self.tell(Kind::Done, word("wall_applied"), "");
    }

    /// Takes the animated wallpaper off screen `target` alone, or (`None`)
    /// off the main one and those that follow it.
    pub(super) fn stop_live_on(&mut self, target: Option<u32>) {
        match target {
            Some(number) if number > 0 => self.stop_screen_live(number),
            Some(_) => {
                self.part_screens(0);
                self.stop_live_wallpaper();
            }
            None => self.stop_live_wallpaper(),
        }
    }

    /// Opens the gallery for screen `number`.
    pub(super) fn open_gallery_for(&mut self, number: u32) {
        self.open_launcher_at("wallpaper ");
        if self.desks.len() > 1 {
            self.wall_target = Some(number);
            self.launcher.set_status(Status::Done(screen_name(number)));
            self.mark_all_dirty();
        }
    }

    /// Puts `path` on the desktop: a picture through Windows, a GIF or a
    /// video played by the shell.
    pub(super) fn set_wallpaper(&mut self, path: PathBuf) {
        let failed = word("wall_failed");
        let Some(kind) = media(&path) else {
            return self.tell(Kind::Failed, failed, word("wall_unsupported_body"));
        };
        if !path.is_file() {
            return self.tell(Kind::Failed, failed, word("wall_missing_body"));
        }
        if wallpaper::engine_showing().is_some() {
            return self.tell(Kind::Failed, word("wall_engine"), word("wall_engine_body"));
        }
        if kind.moves() && self.config.desktop.enabled {
            return self.play_wallpaper(&path);
        }
        if kind == Media::Video {
            return self.tell(Kind::Failed, failed, word("wall_needs_desktop"));
        }
        self.launcher
            .set_status(Status::Working(word("wall_applying").into()));
        // Windows takes its time: the new picture is already being read for
        // the desktop meanwhile.
        self.wall_setting = Some(path.clone());
        self.read_wallpaper();
        let tx = self.work_tx.clone();
        let control = self.control.0 as isize;
        let _ = thread::Builder::new()
            .name("set-wallpaper".into())
            .spawn(move || {
                // SAFETY: COM for this worker thread only.
                let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
                let result = wallpaper::set(&path);
                if let Err(error) = &result {
                    norbanner_shell::log::line(&format!("could not set the wallpaper: {error}"));
                }
                let _ = tx.send(Work::WallpaperSet(path, result.is_ok()));
                wake(control);
            });
    }

    /// Windows answered: the picture is set, and an animated wallpaper
    /// makes way for it.
    pub(super) fn wallpaper_set(&mut self, path: &Path, ok: bool) {
        if self.wall_setting.as_deref() != Some(path) {
            // Another one was chosen since.
            return;
        }
        self.wall_setting = None;
        if !ok {
            self.read_wallpaper();
            return self.tell(Kind::Failed, word("wall_failed"), "");
        }
        self.wallpaper_stamp = super::wallpaper_stamp();
        if let Some(gallery) = &mut self.launcher.gallery {
            gallery.applied(path);
        }
        let live = !self.config.desktop.live_wallpaper.is_empty();
        if live {
            self.save_live(String::new());
        }
        self.save_music_wall(false);
        self.tell(
            Kind::Done,
            word("wall_applied"),
            if live { word("wall_took_live_off") } else { "" },
        );
    }

    /// Plays a GIF or a video as the wallpaper.
    fn play_wallpaper(&mut self, path: &Path) {
        // A picture on its way to Windows loses to what was chosen last.
        self.wall_setting = None;
        let first = self.config.desktop.live_wallpaper.is_empty();
        self.save_live(path.to_string_lossy().into_owned());
        self.save_music_wall(false);
        if let Some(gallery) = &mut self.launcher.gallery {
            gallery.applied(path);
        }
        // Its still shows, and gives the colours, until the first frame.
        self.read_wallpaper();
        self.sync_live();
        if !self.config.desktop.live_wallpaper.is_empty() {
            self.tell(
                Kind::Done,
                word("wall_live_on"),
                if first { word("wall_live_on_body") } else { "" },
            );
        }
    }

    /// Takes the animated wallpaper off: Windows' shows again.
    pub(super) fn stop_live_wallpaper(&mut self) {
        if self.config.desktop.live_wallpaper.is_empty() {
            return;
        }
        self.save_live(String::new());
        self.read_wallpaper();
        self.sync_live();
        self.tell(
            Kind::Done,
            word("wall_live_off"),
            word("wall_live_off_body"),
        );
    }

    /// The animated wallpaper cannot go on: says why, and Windows' comes
    /// back.
    fn live_failed(&mut self, why: &str) {
        self.live = None;
        self.state.live = false;
        self.save_live(String::new());
        self.read_wallpaper();
        self.tell(Kind::Failed, word("wall_live_failed"), word(why));
    }

    fn save_live(&mut self, path: String) {
        self.config.desktop.live_wallpaper.clone_from(&path);
        self.save_config(|c| c.desktop.live_wallpaper = path);
    }

    /// Asks for a GIF or a video, to play it on `target`'s screen.
    pub(super) fn pick_live_wallpaper(&mut self, target: Option<u32>) {
        self.pick_apart(move || {
            Work::LivePicked(target, crate::picker::animation(word("live_wallpaper")))
        });
    }

    /// Asks for the folder the gallery lists.
    pub(super) fn choose_wallpaper_folder(&mut self) {
        self.pick_apart(|| Work::FolderPicked(crate::picker::folder(word("wall_choose_folder"))));
    }

    /// Shows a picker on a thread of its own: the shell goes on drawing, so
    /// what was open closes behind it. One at a time.
    pub(super) fn pick_apart(&mut self, ask: impl FnOnce() -> Work + Send + 'static) {
        if self.picking {
            return;
        }
        self.picking = true;
        let tx = self.work_tx.clone();
        let control = self.control.0 as isize;
        let spawned = thread::Builder::new().name("picker".into()).spawn(move || {
            // SAFETY: COM for this worker thread only.
            let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
            let _ = tx.send(ask());
            wake(control);
        });
        self.picking = spawned.is_ok();
    }

    /// The folder chosen for the gallery, which then shows what is in it.
    pub(super) fn wallpaper_folder_picked(&mut self, path: Option<String>) {
        self.picking = false;
        let Some(path) = path else {
            return;
        };
        self.config.paths.wallpaper_dir.clone_from(&path);
        self.save_config(|c| c.paths.wallpaper_dir.clone_from(&path));
        self.open_launcher_at("wallpaper ");
        self.launcher
            .set_status(Status::Done(word("wall_folder_set").into()));
    }

    /// The next wallpaper of the folder, after the last one round again.
    pub(super) fn next_wallpaper(&mut self) {
        let files = wallpaper::folder(&self.config.paths.wallpaper_dir)
            .path()
            .map(wallpaper::list)
            .unwrap_or_default();
        let target = self.wall_target;
        let own = target.map_or("", |n| self.config.desktop.own_wallpaper(n));
        let own = (!own.is_empty()).then(|| PathBuf::from(own));
        let now = own.or_else(|| self.wall_setting.clone()).or_else(|| {
            if self.config.desktop.live_wallpaper.is_empty() {
                wallpaper::current()
            } else {
                Some(PathBuf::from(&self.config.desktop.live_wallpaper))
            }
        });
        match next_after(&files, now.as_deref()) {
            Some(path) => self.set_wallpaper_on(target, path.to_path_buf()),
            // Nothing to go to: the gallery says what is missing.
            None => self.open_launcher_at("wallpaper "),
        }
    }

    /// Any wallpaper of the folder but the one showing.
    pub(super) fn random_wallpaper(&mut self) {
        let mut files = wallpaper::folder(&self.config.paths.wallpaper_dir)
            .path()
            .map(wallpaper::list)
            .unwrap_or_default();
        let live = &self.config.desktop.live_wallpaper;
        let now = self.wall_setting.clone().or_else(|| {
            if live.is_empty() {
                wallpaper::current()
            } else {
                Some(PathBuf::from(live))
            }
        });
        files.retain(|file| now.as_ref() != Some(file));
        // The clock's smallest part is chance enough for this.
        let chance = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.subsec_nanos() / 100);
        match files.get(chance as usize % files.len().max(1)) {
            Some(path) => self.set_wallpaper(path.clone()),
            None => self.open_launcher_at("wallpaper "),
        }
    }

    /// Starts, changes or stops the animated wallpaper to match the
    /// settings: never while Wallpaper Engine shows one, paused while every
    /// desktop is covered.
    pub(super) fn sync_live(&mut self) {
        let path = self.live_path().to_string();
        if path.is_empty() {
            // Until the picture that replaces it is read, it stays.
            let waits = self
                .wall_reading
                .is_some_and(|since| since.elapsed() < HANDOVER)
                && self.config.desktop.wallpaper;
            if !waits && self.live.take().is_some() {
                self.state.live = false;
                self.rest_soon();
                self.mark_desks_dirty();
            }
            return;
        }
        let want =
            !self.state.engine && !self.desks.is_empty() && !self.config.appearance.game_mode;
        let same = self
            .live
            .as_ref()
            .is_some_and(|l| l.path() == Path::new(&path));
        if (!want || !same) && self.live.take().is_some() {
            self.state.live = false;
            self.rest_soon();
            self.mark_desks_dirty();
        }
        if !want {
            return;
        }
        if self.live.is_none() {
            let side = self
                .desks
                .iter()
                .map(|d| (d.rect.right - d.rect.left).max(d.rect.bottom - d.rect.top))
                .max()
                .unwrap_or(0);
            self.live = Live::open(&path, side.max(0) as u32, &self.gpu);
            if self.live.is_none() {
                let gone = !Path::new(&path).is_file();
                return self.live_failed(if gone {
                    "wall_live_gone_body"
                } else {
                    "wall_live_failed_body"
                });
            }
        }
        if self.live.as_ref().is_some_and(Live::failed) {
            return self.live_failed("wall_live_failed_body");
        }
        let covered = self.desks.iter().all(|d| d.covered && !d.raised());
        if let Some(live) = self.live.as_mut() {
            live.set_paused(covered);
            if live.sleep(Instant::now()) {
                self.rest_soon();
            }
        }
    }

    /// The animated wallpaper's newest frame, once for every layer. Whether
    /// the picture changed.
    pub(super) fn advance_live(&mut self, now: Instant) -> bool {
        let Some(live) = self.live.as_mut() else {
            return false;
        };
        let changed = live.advance(&self.gpu, now);
        self.state.live = live.shown();
        changed
    }
}

/// What a screen is called: they count from 1.
pub(super) fn screen_name(number: u32) -> String {
    word("screen_n").replace("{}", &(number + 1).to_string())
}

/// The file after `now` in `files`, round again after the last; the first
/// when `now` is not among them. `None` when there is no other.
fn next_after<'a>(files: &'a [PathBuf], now: Option<&Path>) -> Option<&'a Path> {
    let at = now.and_then(|now| {
        files
            .iter()
            .position(|f| f.as_os_str().eq_ignore_ascii_case(now.as_os_str()))
    });
    match at {
        Some(_) if files.len() < 2 => None,
        Some(at) => files.get((at + 1) % files.len()),
        None => files.first(),
    }
    .map(PathBuf::as_path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_next_wallpaper_goes_round() {
        let files = ["C:/w/a.png", "C:/w/b.mp4", "C:/w/c.gif"].map(PathBuf::from);
        let next = |now: &str| next_after(&files, Some(Path::new(now)));
        assert_eq!(next("c:/W/A.png"), Some(files[1].as_path()));
        assert_eq!(next("C:/w/c.gif"), Some(files[0].as_path()));
        assert_eq!(next("C:/elsewhere.png"), Some(files[0].as_path()));
        assert_eq!(next_after(&files, None), Some(files[0].as_path()));
        assert_eq!(next_after(&files[..1], Some(&files[0])), None);
        assert_eq!(next_after(&[], None), None);
    }
}
