//! How the desktop was before each large change, to go back to any of those
//! moments: one is kept before a setup, a template or a desktop theme is put
//! in place, before going back to another, and whenever the user asks.

use std::{
    collections::BTreeMap,
    fs, io,
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};

use norbanner_config::Config;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::wallpapers::Shown;

/// The most moments kept.
const MOST: usize = 20;

/// What was about to happen when a moment was kept.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Why {
    /// A file was loaded.
    #[default]
    Import,
    /// A template of the repository was.
    Template,
    /// One of the desktop's themes was put on.
    Theme,
    /// Another moment came back.
    Back,
    /// Nothing: the user asked for it.
    Manual,
}

/// Everything needed to be as in one moment again.
#[derive(Serialize, Deserialize)]
pub struct Point {
    /// Milliseconds since 1970; also its name.
    #[serde(default)]
    pub when: u64,
    #[serde(default)]
    pub why: Why,
    /// The file or the theme that came.
    #[serde(default)]
    pub name: String,
    pub config: Config,
    pub shown: Shown,
    /// The fronts chosen then; `None` where what came brought one and there
    /// was none.
    pub depth: BTreeMap<String, Option<Value>>,
}

/// A moment as the window lists it.
#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Moment {
    when: u64,
    why: Why,
    name: String,
}

impl From<&Point> for Moment {
    fn from(point: &Point) -> Self {
        Self {
            when: point.when,
            why: point.why,
            name: point.name.clone(),
        }
    }
}

fn now() -> u64 {
    UNIX_EPOCH.elapsed().map_or(0, |t| t.as_millis() as u64)
}

fn file(folder: &Path, when: u64) -> PathBuf {
    folder.join(format!("{when}.json"))
}

/// The moments kept in `folder`, the last one first.
pub fn read(folder: &Path) -> Vec<Point> {
    let mut points: Vec<Point> = fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|x| x == "json"))
        .filter_map(|path| {
            let mut point: Point = serde_json::from_slice(&fs::read(&path).ok()?).ok()?;
            point.when = path.file_stem()?.to_str()?.parse().ok()?;
            Some(point)
        })
        .collect();
    points.sort_by_key(|point| std::cmp::Reverse(point.when));
    points
}

/// Keeps `point` in `folder` as of now, letting go of the oldest ones past
/// the most there can be: the user's own go last.
pub fn keep(folder: &Path, mut point: Point) -> io::Result<()> {
    if point.when == 0 {
        point.when = now();
    }
    fs::create_dir_all(folder)?;
    while file(folder, point.when).exists() {
        point.when += 1;
    }
    let path = file(folder, point.when);
    let part = path.with_extension("part");
    fs::write(&part, serde_json::to_vec(&point)?)?;
    fs::rename(&part, &path)?;

    let mut points = read(folder);
    while points.len() > MOST {
        let oldest = points
            .iter()
            .rposition(|p| p.why != Why::Manual)
            .filter(|&at| at > 0)
            .unwrap_or(points.len() - 1);
        fs::remove_file(file(folder, points.remove(oldest).when))?;
    }
    Ok(())
}

/// Takes in the only moment that versions up to 0.2.39 kept, in a file of
/// its own.
pub fn adopt(folder: &Path, old: &Path) {
    let Ok(bytes) = fs::read(old) else { return };
    let Ok(mut point) = serde_json::from_slice::<Point>(&bytes) else {
        return;
    };
    point.when = fs::metadata(old)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |t| t.as_millis() as u64);
    if keep(folder, point).is_ok() {
        let _ = fs::remove_file(old);
    }
}

/// The fronts as they were at `when`: what each later change replaced, undone
/// from the last one to that one.
pub fn fronts_at(points: &[Point], when: u64) -> BTreeMap<String, Option<Value>> {
    points
        .iter()
        .take_while(|point| point.when >= when)
        .flat_map(|point| point.depth.clone())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn point(when: u64, why: Why) -> Point {
        Point {
            when,
            why,
            name: format!("{when}"),
            config: Config::default(),
            shown: Shown::default(),
            depth: BTreeMap::new(),
        }
    }

    fn folder(name: &str) -> PathBuf {
        let name = format!("norbanner-history-{name}-{}", std::process::id());
        let folder = std::env::temp_dir().join(name);
        let _ = fs::remove_dir_all(&folder);
        folder
    }

    #[test]
    fn the_last_moments_are_kept_and_the_users_go_last() -> io::Result<()> {
        let folder = folder("most");
        keep(&folder, point(1, Why::Manual))?;
        for when in 2..=30 {
            keep(&folder, point(when, Why::Import))?;
        }
        // Two at once are two.
        keep(&folder, point(30, Why::Back))?;
        fs::write(folder.join("99.json"), "broken")?;
        let points = read(&folder);
        assert_eq!(points.len(), MOST);
        assert_eq!((points[0].when, points[0].why), (31, Why::Back));
        assert_eq!(points[MOST - 1].when, 1);
        assert_eq!(points[MOST - 2].when, 13);
        fs::remove_dir_all(folder)
    }

    #[test]
    fn the_undo_of_older_versions_becomes_a_moment() -> io::Result<()> {
        let folder = folder("old");
        fs::create_dir_all(&folder)?;
        let old = folder.join("before.old");
        let before = serde_json::json!({
            "config": Config::default(), "shown": Shown::default(), "depth": {},
        });
        fs::write(&old, before.to_string())?;
        adopt(&folder, &old);
        let points = read(&folder);
        assert!(!old.exists());
        assert_eq!(points.len(), 1);
        assert!(points[0].when > 0 && points[0].why == Why::Import);
        fs::remove_dir_all(folder)
    }

    #[test]
    fn going_far_back_undoes_every_change_between() {
        let front = |n: i32| Some(serde_json::json!(n));
        let with = |when, depth: &[(&str, Option<Value>)]| Point {
            depth: depth
                .iter()
                .map(|(key, front)| ((*key).to_string(), front.clone()))
                .collect(),
            ..point(when, Why::Import)
        };
        let points = [
            with(3, &[("a", front(2)), ("b", front(5)), ("c", None)]),
            with(2, &[("a", front(1)), ("b", None)]),
            with(1, &[("a", None)]),
        ];
        let then = fronts_at(&points, 2);
        assert_eq!(then["a"], front(1));
        assert_eq!((&then["b"], &then["c"]), (&None, &None));
        assert_eq!(fronts_at(&points, 1)["a"], None);
    }
}
