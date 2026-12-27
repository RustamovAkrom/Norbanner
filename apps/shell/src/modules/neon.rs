//! The neon frame: a soft light along the edge of the shell's surface
//! (the frame around the windows and every bubble that grows out of it), in
//! the playing song's cover colour or one of the user's, beating with the
//! music. The surface's shader draws it (see `render::blob`); this decides its
//! colour and strength. Off in the settings (Appearance → neon frame), the
//! desktop's menu or `>neon`, and in the performance profile. While nothing
//! plays the song's colour goes out and the user's own stays lit, still:
//! nothing is redrawn for it.

use std::{sync::OnceLock, time::Instant};

use norbanner_config::Config;
use norbanner_theme::Color;

use crate::state::SystemState;

/// The light now: its colour (alpha: strength), the tube's width and how far
/// its glow reaches, in logical pixels. `None` when it is off.
pub struct Light {
    pub colour: Color,
    pub width: f32,
    pub reach: f32,
}

/// How lit the user's own colour is while nothing plays, of the pulse's 0–1.
const STILL: f32 = 0.65;

/// The wave's phase starts when the shell starts drawing.
static START: OnceLock<Instant> = OnceLock::new();

pub fn light(config: &Config, state: &SystemState, now: Instant) -> Option<Light> {
    if !config.appearance.neon() {
        return None;
    }
    let playing = state.media.as_ref().is_some_and(|t| t.playing);
    let own = norbanner_config::parse_hex(&config.appearance.neon_color).map(Color::from_u32);
    let colour = match own {
        Some(own) => own,
        None if playing => state.cover_color?,
        None => return None,
    };
    let sound = if playing {
        state.spectrum
    } else {
        Default::default()
    };
    // Subtle at rest; the beats and the loud parts light it up.
    let energy = (sound.level * 0.7 + sound.beat * 0.55).clamp(0.0, 1.0);
    // A slow wave under the beat makes the light feel alive even between
    // hits; its speed, width, reach and beat expansion are configurable.
    let speed = config.appearance.neon_speed.clamp(0.25, 4.0);
    let elapsed = now
        .saturating_duration_since(*START.get_or_init(Instant::now))
        .as_secs_f32();
    let wave = ((elapsed * speed * std::f32::consts::TAU * 0.55).sin() * 0.5 + 0.5).clamp(0.0, 1.0);
    let pulse = if playing {
        (energy * 0.82 + wave * 0.18).clamp(0.0, 1.0)
    } else {
        STILL
    };
    let intensity = config.appearance.neon_intensity.clamp(0.2, 2.0);
    let strength = ((0.2 + 0.68 * pulse) * intensity).clamp(0.0, 1.0);
    let height = config.appearance.neon_height.clamp(0.25, 4.0);
    let expand = config.appearance.neon_expand.clamp(0.0, 3.0);
    let reach = (6.0 + 10.0 * energy * expand) * height;
    let width = 1.6 * config.appearance.neon_width.clamp(0.25, 4.0);
    Some(Light {
        colour: colour.with_alpha(strength),
        width,
        reach,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn song(playing: bool) -> SystemState {
        let mut track = crate::media::Track::default();
        track.playing = playing;
        SystemState {
            media: Some(track),
            cover_color: Some(Color::rgba(0.0, 1.0, 0.0, 1.0)),
            ..Default::default()
        }
    }

    #[test]
    fn the_songs_colour_goes_out_with_it() {
        let config = Config::default();
        let now = Instant::now();
        assert!(light(&config, &song(false), now).is_none());
        let lit = light(&config, &song(true), now).map(|l| (l.colour.r, l.colour.g));
        assert_eq!(lit, Some((0.0, 1.0)));
    }

    #[test]
    fn an_own_colour_stays_and_stands_still_without_music() {
        let mut config = Config::default();
        config.appearance.neon_color = "#ff0000".into();
        let now = Instant::now();
        for state in [song(true), song(false), SystemState::default()] {
            let lit = light(&config, &state, now).map(|l| (l.colour.r, l.colour.g));
            assert_eq!(lit, Some((1.0, 0.0)));
        }
        let at = |after: u64| {
            light(&config, &song(false), now + Duration::from_millis(after))
                .map(|l| (l.colour.a, l.reach))
        };
        assert_eq!(at(0), at(370));
        config.appearance.neon_frame = false;
        assert!(light(&config, &song(true), now).is_none());
    }
}
