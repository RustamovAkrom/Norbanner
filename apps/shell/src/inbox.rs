//! What Norbanner told the user, kept for the notification centre: its
//! notices pass in a few seconds, and here they can be read later. Only its
//! own; other apps' notifications are Windows'. The list is kept in a file
//! on this computer, so it is there after a restart.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// The oldest go when there are more.
const MOST: usize = 50;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    Done,
    Info,
    Failed,
    Timer,
    /// The charger plugged in or out.
    Charger,
    LowBattery,
    Update,
}

impl Kind {
    /// Whether only the last one of its kind means anything.
    fn only_last(self) -> bool {
        matches!(self, Kind::Charger | Kind::LowBattery | Kind::Update)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    pub id: u64,
    pub kind: Kind,
    pub title: String,
    #[serde(default)]
    pub body: String,
    /// Seconds since 1970.
    pub when: u64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Inbox {
    /// The newest first.
    pub entries: Vec<Entry>,
    /// The last one the user has seen in the centre.
    seen: u64,
    /// Those after this one are marked as new while the centre is open.
    #[serde(skip)]
    fresh_after: u64,
    /// The first row the centre shows, after scrolling.
    #[serde(skip)]
    pub first: usize,
    /// Where it is kept; nowhere in the tests.
    #[serde(skip)]
    path: Option<PathBuf>,
}

pub fn path() -> PathBuf {
    norbanner_config::data_dir().join("notifications.json")
}

/// Seconds since 1970, now.
pub fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}

impl Inbox {
    /// The list kept in `path`; empty if there is none or it is broken.
    pub fn load(path: PathBuf) -> Self {
        let kept = std::fs::read_to_string(&path)
            .ok()
            .and_then(|text| serde_json::from_str::<Self>(&text).ok())
            .unwrap_or_default();
        Self {
            path: Some(path),
            ..kept
        }
    }

    fn save(&self) {
        let Some(path) = &self.path else { return };
        let Ok(text) = serde_json::to_string(self) else {
            return;
        };
        // Whole or not at all, if the computer goes off meanwhile.
        let part = path.with_extension("part");
        let kept = std::fs::write(&part, text).and_then(|()| std::fs::rename(&part, path));
        if let Err(error) = kept {
            norbanner_shell::log::line(&format!("the notifications were not kept: {error}"));
        }
    }

    pub fn push(&mut self, kind: Kind, title: &str, body: &str, when: u64) {
        // The same thing said again is the same entry, now.
        self.entries.retain(|e| {
            e.kind != kind || !(kind.only_last() || (e.title == title && e.body == body))
        });
        let last = self.entries.iter().map(|e| e.id).max().unwrap_or(0);
        self.entries.insert(
            0,
            Entry {
                id: last.max(self.seen) + 1,
                kind,
                title: title.into(),
                body: body.into(),
                when,
            },
        );
        self.entries.truncate(MOST);
        self.save();
    }

    /// How many the user has not seen.
    pub fn unread(&self) -> usize {
        self.entries.iter().filter(|e| e.id > self.seen).count()
    }

    /// Whether this one was not seen before the centre was opened.
    pub fn is_fresh(&self, entry: &Entry) -> bool {
        entry.id > self.fresh_after
    }

    /// The centre opens: all of it is seen, and what was not stands out.
    pub fn open(&mut self) {
        self.fresh_after = self.seen;
        self.first = 0;
        self.see();
    }

    /// Marks everything as seen.
    pub fn see(&mut self) {
        let last = self.entries.first().map_or(self.seen, |e| e.id);
        if last > self.seen {
            self.seen = last;
            self.save();
        }
    }

    pub fn remove(&mut self, id: u64) {
        self.entries.retain(|e| e.id != id);
        self.save();
    }

    pub fn clear(&mut self) {
        self.entries.clear();
        self.first = 0;
        self.save();
    }
}

/// The battery just went down to a level worth a word (20 % and 10 %), on
/// its own.
pub fn went_low(before: u8, after: u8) -> bool {
    [20, 10]
        .into_iter()
        .any(|level| before > level && after <= level && after > 0)
}

/// How long ago `when` was: "now", "5 min", "3 h", or the day.
pub fn ago(when: u64, now: u64) -> String {
    let minutes = now.saturating_sub(when) / 60;
    match minutes {
        0 => crate::strings::word("inbox_now").into(),
        1..60 => format!("{minutes} min"),
        60..1440 => format!("{} h", minutes / 60),
        _ => format!("{} d", minutes / 1440),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_newest_is_first_and_unread_until_the_centre_opens() {
        let mut inbox = Inbox::default();
        inbox.push(Kind::Done, "one", "", 1);
        inbox.push(Kind::Timer, "two", "", 2);
        assert_eq!(inbox.entries[0].title, "two");
        assert_eq!(inbox.unread(), 2);
        inbox.open();
        assert_eq!(inbox.unread(), 0);
        // They stand out while it is open, and not the next time.
        assert!(inbox.is_fresh(&inbox.entries[0]));
        inbox.push(Kind::Info, "three", "", 3);
        assert_eq!(inbox.unread(), 1);
        inbox.open();
        assert!(inbox.is_fresh(&inbox.entries[0]) && !inbox.is_fresh(&inbox.entries[1]));
        // What comes after emptying it is new too.
        inbox.clear();
        inbox.push(Kind::Info, "four", "", 4);
        assert_eq!(inbox.unread(), 1);
    }

    #[test]
    fn only_the_last_charger_entry_and_no_repeats_stay() {
        let mut inbox = Inbox::default();
        for n in 0..4 {
            inbox.push(Kind::Charger, &format!("{n}"), "", n);
            inbox.push(Kind::Failed, "same", "why", n);
            inbox.push(Kind::Failed, "same", "another", n);
        }
        assert_eq!(inbox.entries.len(), 3);
        assert_eq!(inbox.entries.iter().filter(|e| e.when == 3).count(), 3);
        for n in 0..100 {
            inbox.push(Kind::Info, &format!("{n}"), "", n);
        }
        assert_eq!(inbox.entries.len(), MOST);
        let id = inbox.entries[1].id;
        inbox.remove(id);
        assert!(inbox.entries.iter().all(|e| e.id != id));
    }

    #[test]
    fn the_list_is_there_after_a_restart() {
        let path =
            std::env::temp_dir().join(format!("norbanner-inbox-{}.json", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let mut inbox = Inbox::load(path.clone());
        inbox.push(Kind::Update, "Norbanner 9", "ready", 5);
        inbox.open();
        inbox.push(Kind::LowBattery, "20 %", "", 6);
        let again = Inbox::load(path.clone());
        assert_eq!(again.entries, inbox.entries);
        assert_eq!(again.unread(), 1);
        // A broken file is an empty list.
        std::fs::write(&path, "{").unwrap_or_default();
        assert!(Inbox::load(path.clone()).entries.is_empty());
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn a_low_battery_is_told_once_for_each_level() {
        assert!(went_low(21, 20));
        assert!(!went_low(20, 19));
        assert!(went_low(11, 9));
        assert!(!went_low(50, 21));
        assert!(!went_low(15, 40));
    }
}
