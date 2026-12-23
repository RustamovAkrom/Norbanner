//! The idle timers: lock, screens off and sleep after a while without the
//! keyboard or mouse.

use std::time::{Duration, Instant};

use norbanner_config::Idle;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Lock,
    ScreenOff,
    Sleep,
}

#[derive(Default)]
pub struct Timers {
    /// When something last held the timers back (a film, say).
    held: Option<Instant>,
    /// How long the last look found the user away.
    seen: Duration,
}

impl Timers {
    /// The steps that have come due since the last look, `idle` after the
    /// last input. Each comes once; while `held`, the count does not run.
    pub fn due(&mut self, config: &Idle, idle: Duration, held: bool, now: Instant) -> Vec<Step> {
        if held {
            self.held = Some(now);
        }
        let idle = self
            .held
            .map_or(idle, |at| idle.min(now.saturating_duration_since(at)));
        let seen = std::mem::replace(&mut self.seen, idle);
        [
            (config.lock_after, Step::Lock),
            (config.screen_off_after, Step::ScreenOff),
            (config.sleep_after, Step::Sleep),
        ]
        .into_iter()
        .filter(|&(minutes, _)| {
            let after = Duration::from_secs(u64::from(minutes) * 60);
            minutes > 0 && seen < after && idle >= after
        })
        .map(|(_, step)| step)
        .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_step_comes_once_and_waits_for_a_film_to_end() {
        let config = Idle {
            lock_after: 1,
            sleep_after: 3,
            ..Idle::default()
        };
        let start = Instant::now();
        let secs = Duration::from_secs;
        let mut timers = Timers::default();
        assert!(timers.due(&config, secs(59), false, start).is_empty());
        assert_eq!(timers.due(&config, secs(60), false, start), [Step::Lock]);
        assert!(timers.due(&config, secs(61), false, start).is_empty());
        // Back at the desk, then away through a film.
        assert!(timers.due(&config, secs(0), false, start).is_empty());
        assert!(timers.due(&config, secs(600), true, start).is_empty());
        let after = start + secs(30);
        assert!(timers.due(&config, secs(630), false, after).is_empty());
        let later = start + secs(60);
        assert_eq!(timers.due(&config, secs(660), false, later), [Step::Lock]);
    }
}
