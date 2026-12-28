//! What a frame costs, off the screen, with the user's own settings:
//! `cargo test --release -p norbanner frame_cost -- --ignored --nocapture`.

use std::{sync::Arc, time::Duration};

use anyhow::Context;
use norbanner_shell::wallpaper;
use norbanner_theme::{Theme, Variant};
use windows::Win32::System::Threading::GetCurrentThread;

use super::*;
use crate::{
    modules::widgets,
    state::{ActiveWindow, Clock, LyricsView},
};

/// Processor cycles this thread has used, in millions: its time is only
/// counted in steps of 15 ms, and depends on the speed it runs at.
fn mega_cycles() -> f64 {
    let mut cycles = 0;
    // SAFETY: The out-pointer is a valid local.
    let _ = unsafe {
        windows::Win32::System::WindowsProgramming::QueryThreadCycleTime(
            GetCurrentThread(),
            &mut cycles,
        )
    };
    cycles as f64 / 1e6
}

/// Draws `frame` many times: millions of cycles of the processor and
/// milliseconds of the graphics card for each.
fn cost(gpu: &Gpu, name: &str, mut frame: impl FnMut(u32)) {
    for i in 0..10 {
        frame(i);
    }
    const FRAMES: u32 = 150;
    let before = mega_cycles();
    let card: f64 = (0..FRAMES).map(|i| gpu.timed(|| frame(i))).sum();
    let cpu = mega_cycles() - before;
    println!(
        "{name:<28} cpu {:6.2} Mcycles   gpu {:6.2} ms",
        cpu / f64::from(FRAMES),
        card / f64::from(FRAMES)
    );
}

/// What a frame needs: the user's settings and wallpaper, and a song.
struct Stage {
    config: Config,
    palette: Palette,
    launcher: LauncherState,
    state: SystemState,
}

const SIZE: (i32, i32) = (1366, 768);

fn stage() -> Result<Stage> {
    // SAFETY: COM for this test thread.
    let _ = unsafe {
        windows::Win32::System::Com::CoInitializeEx(
            None,
            windows::Win32::System::Com::COINIT_APARTMENTTHREADED,
        )
    };
    register_class()?;
    let (config, _) = norbanner_config::load_or_default(&norbanner_config::default_path());
    let (w, _) = SIZE;
    let wall = wallpaper::current()
        .and_then(|path| wallpaper::full(&path, w as u32))
        .context("no wallpaper")?;
    let source = norbanner_theme::source_from_pixels(&wallpaper::pixels_of(&wall)).unwrap_or(0);
    let mut palette = Theme::from_source(source, true, Variant::Fidelity).palette;
    if config.theme.liquid_glass {
        palette = palette.liquid(true);
    }
    let apps = norbanner_shell::apps::list();
    let mut launcher = LauncherState::default();
    launcher.refresh(&apps, &config);
    let mut song = crate::media::Track::default();
    song.title = "Rain Over Me".into();
    song.artist = "Pitbull".into();
    song.playing = true;
    song.timeline = crate::media::Timeline::starting(Duration::from_secs(60), 1.0);
    let lrc: String = (0..20)
        .map(|i| {
            format!(
                "[00:{:02}.00]Let it rain over me, let it rain tonight\n",
                i * 3
            )
        })
        .collect();
    let mut state = SystemState {
        clock: Clock::now(),
        apps: Arc::new(apps),
        wallpaper: Some((1, Arc::new(wall))),
        active: Some(ActiveWindow {
            hwnd: 0,
            title: "Explorador de archivos".into(),
            app_id: "Microsoft.Windows.Explorer".into(),
        }),
        media: Some(song),
        cover_color: Some(palette.primary),
        lyrics: Some(LyricsView {
            lines: Arc::new(norbanner_core::lyrics::parse(&lrc)),
            current: Some(0),
            previous: None,
            changed: Instant::now(),
            words: 0,
            previous_words: 0,
            word_changed: Instant::now(),
            offset_ms: 20_000,
            offset_changed: None,
        }),
        ..Default::default()
    };
    state.spectrum.level = 0.5;
    Ok(Stage {
        config,
        palette,
        launcher,
        state,
    })
}

#[test]
#[ignore = "measures; needs a GPU and the user's settings"]
fn frame_cost() -> Result<()> {
    let gpu = Gpu::new()?;
    let Stage {
        config,
        palette,
        launcher,
        mut state,
    } = stage()?;
    let (w, h) = SIZE;
    let rect = RECT {
        left: -20_000,
        top: 0,
        right: -20_000 + w,
        bottom: h,
    };
    let mut screen = Screen::new(&gpu, 1, rect, 1.0)?;
    let tokens = Tokens::for_scale(&config, 1.0);
    let session = SessionState::default();
    for (name, pane, neon) in [
        ("bar, panes + neon", "pane", true),
        ("bar, panes", "pane", false),
        ("bar, clear + neon", "clear", true),
    ] {
        let mut config = config.clone();
        config.theme.glass_frame = pane.into();
        config.appearance.neon_frame = neon;
        cost(&gpu, name, |_| {
            let _ = screen.draw(
                &gpu,
                &config,
                &tokens,
                &palette,
                &state,
                &launcher,
                &session,
                Instant::now(),
            );
        });
    }
    // The looks without a frame.
    for style in norbanner_config::Bar::FRAMELESS {
        let mut config = config.clone();
        config.bar.style = style.into();
        config.appearance.neon_frame = true;
        cost(&gpu, &format!("bar, {style} + neon"), |_| {
            let _ = screen.draw(
                &gpu,
                &config,
                &tokens,
                &palette,
                &state,
                &launcher,
                &session,
                Instant::now(),
            );
        });
    }
    // The neon in the user's own colour; then under a full-screen app, with
    // nothing to show and with the sliders out.
    let mut own = config.clone();
    own.appearance.neon_frame = true;
    own.appearance.neon_color = "#ff2bd6".into();
    own.appearance.anim_scale = 0.0;
    for (name, full, sliders) in [
        ("bar, own neon", false, false),
        ("full screen, nothing", true, false),
        ("full screen, sliders", true, true),
    ] {
        screen.set_fullscreen(full, 0.0, Instant::now());
        screen.osd.set(sliders, 0.0, Instant::now());
        cost(&gpu, name, |_| {
            let _ = screen.draw(
                &gpu,
                &own,
                &tokens,
                &palette,
                &state,
                &launcher,
                &session,
                Instant::now(),
            );
        });
    }
    screen.osd.set(false, 0.0, Instant::now());
    screen.set_fullscreen(false, 0.0, Instant::now());
    // Looking whether Wallpaper Engine runs, as every few seconds.
    let before = mega_cycles();
    for _ in 0..100 {
        let _ = wallpaper::engine_folder();
    }
    println!(
        "wallpaper engine {:.3} Mcycles",
        (mega_cycles() - before) / 100.0
    );
    let all = config.desktop.widgets.clone();
    let mut sets = vec![("desktop, no widgets".to_string(), Vec::new())];
    sets.extend(
        all.iter()
            .map(|w| (format!("desktop, {} {}", w.kind, w.style), vec![w.clone()])),
    );
    sets.push(("desktop, all".into(), all.clone()));
    for (name, set) in sets {
        let bounds = Rect::new(0.0, 0.0, w as f32, h as f32);
        cost(&gpu, &name, |_| {
            let mut glass = crate::ui::glass(&config, &palette);
            if let Some((look, _)) = &mut glass {
                look.wallpaper = gpu.wallpaper_picture(&state.wallpaper, w as u32, h as u32);
            }
            let mut hits = Vec::new();
            let _ = gpu.frame_clear(&mut screen.surface, 96.0, |p| {
                p.glass = glass;
                let mut ui = Ui {
                    p,
                    pal: &palette,
                    t: &tokens,
                    config: &config,
                    state: &state,
                    hits: &mut hits,
                    pointer: None,
                    pressed: false,
                    now: Instant::now(),
                    layer: palette.surface_container,
                };
                widgets::draw(
                    &mut ui,
                    bounds,
                    &set,
                    widgets::DeskView::default(),
                    widgets::DeskExtras {
                        icons: &[],
                        fences: &[],
                        band: None,
                        dragged: None,
                        hover: None,
                        hover_left: None,
                        slots: &[],
                        targets: &[],
                        drop_fence: None,
                        drop_fade: 0.0,
                        palettes: (palette, palette, true),
                    },
                );
            });
        });
    }
    // Only the widgets that move, as while a song plays.
    let bounds = Rect::new(0.0, 0.0, w as f32, h as f32);
    let safe = widgets::safe_area(&config, &tokens, bounds);
    let placed: Vec<(usize, Rect)> = all
        .iter()
        .enumerate()
        .map(|(i, w)| (i, widgets::rect_of(w, bounds, safe)))
        .collect();
    let moving = widgets::moving(&all, &placed, &[], bounds, true);
    println!("{} of {} widgets move", moving.len(), all.len());
    let parts: Vec<RECT> = moving
        .iter()
        .map(|(_, _, reach)| widgets::pixels(*reach, 1.0))
        .collect();
    if parts.is_empty() {
        return Ok(());
    }
    cost(&gpu, "desktop, what moves", |_| {
        let mut hits = Vec::new();
        let _ = gpu.frame_parts(&mut screen.surface, 96.0, &parts, |p| {
            p.glass = crate::ui::glass(&config, &palette);
            let mut ui = Ui {
                p,
                pal: &palette,
                t: &tokens,
                config: &config,
                state: &state,
                hits: &mut hits,
                pointer: None,
                pressed: false,
                now: Instant::now(),
                layer: palette.surface_container,
            };
            widgets::draw_moving(
                &mut ui,
                bounds,
                &all,
                &moving,
                (palette, palette, true),
                widgets::DeskView::default(),
            );
        });
    });
    // Drawn in parts or whole, the picture is the same: a still moment of a
    // song, with the two buffers holding what each way left in them.
    if let Some(song) = &mut state.media {
        song.timeline = crate::media::Timeline::starting(Duration::from_secs(60), 0.0);
    }
    let still = Instant::now();
    for (pane, neon) in [("pane", true), ("soft", true), ("clear", false)] {
        let mut config = config.clone();
        config.theme.glass_frame = pane.into();
        config.appearance.neon_frame = neon;
        let mut pictures = Vec::new();
        for fresh in [true, false] {
            screen.dirty = true;
            for _ in 0..7 {
                screen.draw(
                    &gpu, &config, &tokens, &palette, &state, &launcher, &session, still,
                )?;
                screen.dirty = fresh;
            }
            pictures.push(screen.surface.pixels(&gpu)?);
        }
        println!("bar {pane}: differs by {:?}", apart(&pictures));
    }
    let mut pictures = Vec::new();
    for whole in [true, false] {
        for n in 0..6 {
            let mut hits = Vec::new();
            let draw = |p: &mut crate::render::Painter| {
                let mut ui = Ui {
                    p,
                    pal: &palette,
                    t: &tokens,
                    config: &config,
                    state: &state,
                    hits: &mut hits,
                    pointer: None,
                    pressed: false,
                    now: still,
                    layer: palette.surface_container,
                };
                let palettes = (palette, palette, true);
                if whole || n < 2 {
                    let extras = widgets::DeskExtras {
                        icons: &[],
                        fences: &[],
                        band: None,
                        dragged: None,
                        hover: None,
                        hover_left: None,
                        slots: &[],
                        targets: &[],
                        drop_fence: None,
                        drop_fade: 0.0,
                        palettes,
                    };
                    widgets::draw(&mut ui, bounds, &all, widgets::DeskView::default(), extras);
                } else {
                    widgets::draw_moving(
                        &mut ui,
                        bounds,
                        &all,
                        &moving,
                        palettes,
                        widgets::DeskView::default(),
                    );
                }
            };
            if whole || n < 2 {
                gpu.frame_clear(&mut screen.surface, 96.0, draw)?;
            } else {
                gpu.frame_parts(&mut screen.surface, 96.0, &parts, draw)?;
            }
        }
        pictures.push(screen.surface.pixels(&gpu)?);
    }
    if let Some(folder) = std::env::var_os("NORBANNER_PREVIEW") {
        std::fs::write(
            std::path::Path::new(&folder).join("desk.bgra"),
            &pictures[1].bgra,
        )?;
    }
    println!("desktop: differs by {:?}", apart(&pictures));
    Ok(())
}

/// Private memory in RAM, what Task Manager shows, and all of it, in MB.
fn memory() -> (f64, f64) {
    use windows::Win32::System::{
        ProcessStatus::{
            K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX2,
        },
        Threading::GetCurrentProcess,
    };
    let mut m = PROCESS_MEMORY_COUNTERS_EX2::default();
    let size = size_of_val(&m) as u32;
    // SAFETY: The structure and its size match.
    let _ = unsafe {
        K32GetProcessMemoryInfo(
            GetCurrentProcess(),
            (&raw mut m).cast::<PROCESS_MEMORY_COUNTERS>(),
            size,
        )
    };
    let mb = |v: usize| v as f64 / 1024.0 / 1024.0;
    (mb(m.PrivateWorkingSetSize), mb(m.PrivateUsage))
}

/// What the shell holds in memory as it starts and stays still:
/// `cargo test --release -p norbanner memory_held -- --ignored --nocapture`.
#[test]
#[ignore = "measures; needs a GPU and the user's settings"]
fn memory_held() -> Result<()> {
    let say = |what: &str| {
        let (ram, all) = memory();
        println!("{what:<28} {ram:6.1} MB in RAM {all:6.1} MB private");
    };
    say("nothing");
    let gpu = Gpu::new()?;
    say("graphics");
    let Stage {
        config,
        palette,
        launcher,
        mut state,
    } = stage()?;
    say("wallpaper and apps");
    let (w, h) = SIZE;
    let rect = RECT {
        left: -20_000,
        top: 0,
        right: -20_000 + w,
        bottom: h,
    };
    let mut screen = Screen::new(&gpu, 1, rect, 1.0)?;
    let mut desk = Screen::new(&gpu, 1, rect, 1.0)?;
    let tokens = Tokens::for_scale(&config, 1.0);
    let session = SessionState::default();
    let bounds = Rect::new(0.0, 0.0, w as f32, h as f32);
    let mut draw = |state: &SystemState, frames: u32| -> Result<()> {
        for _ in 0..frames {
            screen.dirty = true;
            screen.draw(
                &gpu,
                &config,
                &tokens,
                &palette,
                state,
                &launcher,
                &session,
                Instant::now(),
            )?;
            let mut hits = Vec::new();
            gpu.frame_clear(&mut desk.surface, 96.0, |p| {
                p.glass = crate::ui::glass(&config, &palette);
                let mut ui = Ui {
                    p,
                    pal: &palette,
                    t: &tokens,
                    config: &config,
                    state,
                    hits: &mut hits,
                    pointer: None,
                    pressed: false,
                    now: Instant::now(),
                    layer: palette.surface_container,
                };
                if let Some((number, wall)) = &state.wallpaper {
                    let key = crate::state::image_key(&format!("perf-wall:{number}"));
                    ui.p.image(key, wall, bounds, 0.0);
                }
                widgets::draw(
                    &mut ui,
                    bounds,
                    &config.desktop.widgets,
                    widgets::DeskView::default(),
                    widgets::DeskExtras {
                        icons: &[],
                        fences: &[],
                        band: None,
                        dragged: None,
                        hover: None,
                        hover_left: None,
                        slots: &[],
                        targets: &[],
                        drop_fence: None,
                        drop_fade: 0.0,
                        palettes: (palette, palette, true),
                    },
                );
            })?;
        }
        Ok(())
    };
    draw(&state, 1)?;
    say("a frame");
    draw(&state, 300)?;
    say("300 frames");
    if let Some((number, wall)) = state.wallpaper.clone() {
        let cut = norbanner_shell::subject::Subject::of(&wall, &Default::default());
        println!("subject: {}", cut.is_some());
        state.subject = Some((number, cut.map(Arc::new)));
    }
    say("subject looked for");
    draw(&state, 300)?;
    say("300 frames with it");
    // The welcome, from its first frame to its last.
    use crate::modules::overlay::Overlay;
    let mut welcome = Overlay::star_play();
    for step in 0..400_u64 {
        if let Overlay::StarPlay { start, .. } = &mut welcome {
            let back = Duration::from_millis(step * 30);
            *start = Instant::now().checked_sub(back).unwrap_or(*start);
        }
        state.overlay = Some(welcome);
        draw(&state, 1)?;
    }
    state.overlay = None;
    draw(&state, 10)?;
    say("the welcome, gone");
    gpu.rest();
    norbanner_shell::power::release_heap();
    say("after a rest");
    draw(&state, 20)?;
    say("20 frames more");
    if std::env::var_os("NORBANNER_HOLD").is_some() {
        println!("process {}", std::process::id());
        std::thread::sleep(Duration::from_secs(45));
        say("a while later");
    }
    Ok(())
}

/// The largest difference between two pictures, and how many bytes differ
/// by more than 2.
fn apart(pictures: &[norbanner_shell::icons::IconImage]) -> (u8, usize) {
    let pairs = || pictures[0].bgra.iter().zip(&pictures[1].bgra);
    (
        pairs().map(|(a, b)| a.abs_diff(*b)).max().unwrap_or(0),
        pairs().filter(|(a, b)| a.abs_diff(**b) > 2).count(),
    )
}

/// A song as the visualizers hear it: strong lows, a voice, soft highs.
pub(super) fn song_frame() -> norbanner_shell::spectrum::Frame {
    let mut sound = norbanner_shell::spectrum::Frame {
        level: 0.5,
        beat: 0.6,
        voice: 0.7,
        ..Default::default()
    };
    let count = sound.bands.len() as f32;
    for (i, band) in sound.bands.iter_mut().enumerate() {
        let u = i as f32 / count;
        let hill = |at: f32, wide: f32| (-((u - at) / wide).powi(2)).exp();
        let grain = 0.82 + 0.18 * (u * 131.0).sin() * (u * 57.0).cos();
        *band = ((0.85 * hill(0.1, 0.12) + 0.7 * hill(0.42, 0.14) + 0.4 * hill(0.78, 0.16) + 0.1)
            * grain)
            .clamp(0.0, 1.0);
    }
    let count = sound.wave.len() as f32;
    for (i, wave) in sound.wave.iter_mut().enumerate() {
        let u = i as f32 / count;
        *wave = 0.4 * (u * 31.0).sin() + 0.2 * (u * 83.0).sin();
    }
    sound
}

/// What each visualizer costs, at its own size and stretched:
/// `cargo test --release -p norbanner visualizer_cost -- --ignored --nocapture`.
#[test]
#[ignore = "measures; needs a GPU"]
fn visualizer_cost() -> Result<()> {
    register_class()?;
    let gpu = Gpu::new()?;
    let config = Config::default();
    let palette = Theme::from_source(0x00e0_4060, true, Variant::Fidelity).palette;
    let state = SystemState {
        spectrum: song_frame(),
        ..Default::default()
    };
    // The same over a picture, for what takes its light.
    let over = SystemState {
        spectrum: song_frame(),
        wallpaper: Some((
            1,
            Arc::new(norbanner_shell::icons::IconImage {
                width: 1920,
                height: 1080,
                bgra: vec![150; 1920 * 1080 * 4],
            }),
        )),
        ..Default::default()
    };
    let (w, h) = SIZE;
    let rect = RECT {
        left: -20_000,
        top: 0,
        right: -20_000 + w,
        bottom: h,
    };
    let mut screen = Screen::new(&gpu, 1, rect, 1.0)?;
    let tokens = Tokens::for_scale(&config, 1.0);
    let bounds = Rect::new(0.0, 0.0, w as f32, h as f32);
    let palettes = (palette, palette, true);
    for wide in [false, true] {
        for style in [
            "bars", "wave", "circle", "fluid", "minimal", "pulse", "mouth", "line", "neon", "blend",
        ] {
            let blend = if style == "blend" { "strong" } else { "none" };
            let (style, look) = match style {
                "blend" => ("mouth", "color"),
                "line" => ("mouth", "line"),
                "neon" => ("mouth", "neon"),
                style => (style, "color"),
            };
            let (width, height) = if wide {
                (1200.0, 500.0)
            } else {
                norbanner_config::widget_size("visualizer", style)
            };
            let widget = norbanner_config::Widget {
                kind: "visualizer".into(),
                style: style.into(),
                look: look.into(),
                blend: blend.into(),
                background: "none".into(),
                x: 0.05,
                y: 0.1,
                width,
                height,
                ..Default::default()
            };
            let all = [widget];
            let which = [(0, Rect::new(60.0, 70.0, width, height), bounds)];
            let name = format!(
                "{style} {look} {blend}{}",
                if wide { ", stretched" } else { "" }
            );
            cost(&gpu, &name, |_| {
                let mut hits = Vec::new();
                let _ = gpu.frame_clear(&mut screen.surface, 96.0, |p| {
                    let mut ui = Ui {
                        p,
                        pal: &palette,
                        t: &tokens,
                        config: &config,
                        state: if blend == "none" { &state } else { &over },
                        hits: &mut hits,
                        pointer: None,
                        pressed: false,
                        now: Instant::now(),
                        layer: palette.surface_container,
                    };
                    widgets::draw_moving(
                        &mut ui,
                        bounds,
                        &all,
                        &which,
                        palettes,
                        widgets::DeskView::default(),
                    );
                });
            });
        }
    }
    Ok(())
}

/// Every visualizer and its choices on one picture, `visualizers.bgra`,
/// 1920×1080, in the folder `NORBANNER_PREVIEW`.
#[test]
#[ignore = "writes a picture; needs a GPU and NORBANNER_PREVIEW"]
fn visualizers() -> Result<()> {
    let Some(folder) = std::env::var_os("NORBANNER_PREVIEW") else {
        return Ok(());
    };
    register_class()?;
    let gpu = Gpu::new()?;
    let config = Config::default();
    let palette = Theme::from_source(0x00e0_4060, true, Variant::Fidelity).palette;
    let mut sound = song_frame();
    sound.top = 0.85;
    sound.peaks = sound.bands.map(|b| (b + 0.12).min(1.0));
    let state = SystemState {
        spectrum: sound,
        ..Default::default()
    };
    let rect = RECT {
        left: -20_000,
        top: 0,
        right: -20_000 + 1920,
        bottom: 1080,
    };
    let mut screen = Screen::new(&gpu, 1, rect, 1.0)?;
    let tokens = Tokens::for_scale(&config, 1.0);
    let bounds = Rect::new(0.0, 0.0, 1920.0, 1080.0);
    // Style, bars, flow, grow, peaks, and its place.
    let shown = [
        (
            "bars",
            0,
            "right",
            "bottom",
            false,
            [20.0, 20.0, 380.0, 160.0],
        ),
        (
            "bars",
            0,
            "left",
            "bottom",
            true,
            [420.0, 20.0, 380.0, 160.0],
        ),
        (
            "bars",
            64,
            "center",
            "bottom",
            true,
            [820.0, 20.0, 380.0, 160.0],
        ),
        (
            "bars",
            48,
            "edges",
            "middle",
            true,
            [1220.0, 20.0, 380.0, 160.0],
        ),
        (
            "bars",
            16,
            "center",
            "top",
            false,
            [1620.0, 20.0, 280.0, 160.0],
        ),
        (
            "wave",
            0,
            "right",
            "bottom",
            false,
            [20.0, 200.0, 380.0, 160.0],
        ),
        (
            "wave",
            0,
            "center",
            "bottom",
            false,
            [420.0, 200.0, 780.0, 160.0],
        ),
        (
            "fluid",
            0,
            "right",
            "bottom",
            false,
            [1220.0, 200.0, 330.0, 160.0],
        ),
        (
            "fluid",
            0,
            "center",
            "middle",
            false,
            [1570.0, 200.0, 330.0, 160.0],
        ),
        (
            "circle",
            0,
            "center",
            "bottom",
            false,
            [20.0, 380.0, 240.0, 240.0],
        ),
        (
            "circle",
            0,
            "right",
            "bottom",
            true,
            [280.0, 380.0, 240.0, 240.0],
        ),
        (
            "circle",
            128,
            "edges",
            "bottom",
            false,
            [540.0, 380.0, 240.0, 240.0],
        ),
        (
            "pulse",
            0,
            "center",
            "bottom",
            false,
            [800.0, 380.0, 240.0, 240.0],
        ),
        (
            "minimal",
            0,
            "right",
            "bottom",
            false,
            [1060.0, 400.0, 220.0, 100.0],
        ),
        (
            "minimal",
            24,
            "center",
            "bottom",
            false,
            [1300.0, 400.0, 400.0, 100.0],
        ),
        (
            "bars",
            0,
            "center",
            "bottom",
            true,
            [20.0, 640.0, 1240.0, 420.0],
        ),
        (
            "circle",
            0,
            "center",
            "bottom",
            true,
            [1300.0, 540.0, 600.0, 520.0],
        ),
    ];
    let mut hits = Vec::new();
    gpu.frame_clear(&mut screen.surface, 96.0, |p| {
        p.rect(bounds, 0.0, Color::rgba(0.25, 0.29, 0.33, 1.0));
        let mut ui = Ui {
            p,
            pal: &palette,
            t: &tokens,
            config: &config,
            state: &state,
            hits: &mut hits,
            pointer: None,
            pressed: false,
            now: Instant::now(),
            layer: palette.surface_container,
        };
        for (style, bars, flow, grow, peaks, [x, y, w, h]) in shown {
            let mut widget = norbanner_config::Widget {
                kind: "visualizer".into(),
                style: style.into(),
                bars,
                flow: flow.into(),
                grow: grow.into(),
                ..Default::default()
            };
            widget.set_part("peaks", peaks);
            let r = Rect::new(x, y, w, h);
            ui.p.rect(r, 16.0, Color::rgba(0.0, 0.0, 0.0, 0.3));
            crate::modules::visualizer::draw(&mut ui, &widget, r.inset(tokens.padding.large), r);
        }
    })?;
    // Its picture is read from the frame before.
    gpu.frame_parts(&mut screen.surface, 96.0, &[], |_| {})?;
    std::fs::write(
        std::path::Path::new(&folder).join("visualizers.bgra"),
        &screen.surface.pixels(&gpu)?.bgra,
    )?;
    Ok(())
}

/// The mouth from closed to wide open, `mouths.bgra`, 1920×1080, in the
/// folder `NORBANNER_PREVIEW`.
#[test]
#[ignore = "writes a picture; needs a GPU and NORBANNER_PREVIEW"]
fn mouths() -> Result<()> {
    use crate::modules::mouth;
    let Some(folder) = std::env::var_os("NORBANNER_PREVIEW") else {
        return Ok(());
    };
    register_class()?;
    let gpu = Gpu::new()?;
    let config = Config::default();
    let palette = Theme::from_source(0x00e0_4060, true, Variant::Fidelity).palette;
    let state = SystemState::default();
    let rect = RECT {
        left: -20_000,
        top: 0,
        right: -20_000 + 1920,
        bottom: 1080,
    };
    let mut screen = Screen::new(&gpu, 1, rect, 1.0)?;
    let tokens = Tokens::for_scale(&config, 1.0);
    let red = Color::rgba(0.9, 0.29, 0.36, 1.0);
    let blue = Color::rgba(0.33, 0.55, 0.95, 1.0);
    // How open and wide, the tongue, and its place.
    let shown = [
        (1.0, 0.6, red, [20.0, 20.0, 1080.0, 640.0]),
        (0.0, 0.5, red, [1120.0, 20.0, 380.0, 240.0]),
        (0.25, 0.5, red, [1520.0, 20.0, 380.0, 240.0]),
        (0.45, 1.0, red, [1120.0, 280.0, 380.0, 240.0]),
        (0.75, 0.0, red, [1520.0, 280.0, 380.0, 240.0]),
        (0.35, 0.0, red, [1120.0, 540.0, 380.0, 240.0]),
        (1.0, 0.0, red, [1520.0, 540.0, 380.0, 240.0]),
        (0.6, 0.6, blue, [240.0, 680.0, 640.0, 380.0]),
        (0.5, 0.5, red, [20.0, 820.0, 200.0, 140.0]),
        (0.08, 0.5, red, [1120.0, 800.0, 380.0, 240.0]),
        (0.14, 0.5, red, [1520.0, 800.0, 380.0, 240.0]),
    ];
    let mut hits = Vec::new();
    gpu.frame_clear(&mut screen.surface, 96.0, |p| {
        p.rect(
            Rect::new(0.0, 0.0, 1920.0, 1080.0),
            0.0,
            Color::rgba(0.62, 0.7, 0.76, 1.0),
        );
        let mut ui = Ui {
            p,
            pal: &palette,
            t: &tokens,
            config: &config,
            state: &state,
            hits: &mut hits,
            pointer: None,
            pressed: false,
            now: Instant::now(),
            layer: palette.surface_container,
        };
        for (open, wide, tongue, [x, y, w, h]) in shown {
            let pose = mouth::Pose {
                open,
                wide,
                tongue,
                line: None,
                neon: false,
                eye: (w > 210.0 && open != 0.25).then(|| {
                    mouth::Eye::new(
                        if open == 0.0 { 0.0 } else { 1.0 },
                        wide,
                        1.0 + open,
                        (2.0 * wide - 1.0, 1.0 - 2.0 * open),
                    )
                }),
            };
            mouth::draw(&mut ui, Rect::new(x, y, w, h), &pose);
        }
    })?;
    gpu.frame_parts(&mut screen.surface, 96.0, &[], |_| {})?;
    std::fs::write(
        std::path::Path::new(&folder).join("mouths.bgra"),
        &screen.surface.pixels(&gpu)?.bgra,
    )?;
    // The same, only the line, over a dark and a light wallpaper, then lit.
    for (name, neon) in [("lines.bgra", false), ("neon.bgra", true)] {
        gpu.frame_clear(&mut screen.surface, 96.0, |p| {
            for (x, shade) in [(0.0, 0.16), (1110.0, 0.8)] {
                let half = Rect::new(x, 0.0, 1110.0, 1080.0);
                p.rect(half, 0.0, Color::rgba(shade, shade, shade * 1.1, 1.0));
            }
            let mut ui = Ui {
                p,
                pal: &palette,
                t: &tokens,
                config: &config,
                state: &state,
                hits: &mut hits,
                pointer: None,
                pressed: false,
                now: Instant::now(),
                layer: palette.surface_container,
            };
            for (n, (open, wide, tongue, [x, y, w, h])) in shown.into_iter().enumerate() {
                let line = match n {
                    0 => Color::rgba(1.0, 1.0, 1.0, 1.0),
                    7 => tongue,
                    8 => Color::rgba(0.3, 0.9, 0.6, 1.0),
                    n if n % 2 == 0 => red,
                    _ => Color::rgba(0.1, 0.1, 0.12, 1.0),
                };
                let pose = mouth::Pose {
                    open,
                    wide,
                    tongue,
                    line: Some(line),
                    neon,
                    eye: (w > 210.0 && open != 0.25).then(|| {
                        mouth::Eye::new(
                            if open == 0.0 { 0.0 } else { 1.0 },
                            wide,
                            1.0 + open,
                            (2.0 * wide - 1.0, 1.0 - 2.0 * open),
                        )
                    }),
                };
                mouth::draw(&mut ui, Rect::new(x, y, w, h), &pose);
            }
        })?;
        gpu.frame_parts(&mut screen.surface, 96.0, &[], |_| {})?;
        std::fs::write(
            std::path::Path::new(&folder).join(name),
            &screen.surface.pixels(&gpu)?.bgra,
        )?;
    }
    // In the light of the wallpaper: not, softly and strongly. Skin, with a
    // hard shadow and a shine.
    let (w, h) = (1920_usize, 1080_usize);
    let bgra = (0..w * h)
        .flat_map(|n| {
            let (x, y) = ((n % w) as f32, (n / w) as f32);
            let across = x % 640.0;
            let shine = (-((across - 420.0 + y * 0.2) / 60.0).powi(2)).exp();
            let shadow = if across + y * 0.35 < 330.0 { 0.45 } else { 1.0 };
            let grain = 1.0 + 0.03 * ((x * 0.9).sin() * (y * 1.3).cos());
            let light = (0.8 * shadow + 0.35 * shine) * grain;
            [0.62, 0.7, 0.9]
                .map(|c: f32| ((c * light).min(1.0) * 255.0) as u8)
                .into_iter()
                .chain([255])
        })
        .collect();
    let mut state = SystemState {
        spectrum: song_frame(),
        ..Default::default()
    };
    state.spectrum.voice = 0.8;
    state.gaze = Some((960.0, 900.0));
    state.wallpaper = Some((
        1,
        std::sync::Arc::new(norbanner_shell::icons::IconImage {
            width: w as u32,
            height: h as u32,
            bgra,
        }),
    ));
    gpu.frame_clear(&mut screen.surface, 96.0, |p| {
        let mut ui = Ui {
            p,
            pal: &palette,
            t: &tokens,
            config: &config,
            state: &state,
            hits: &mut hits,
            pointer: None,
            pressed: false,
            now: Instant::now(),
            layer: palette.surface_container,
        };
        let bounds = Rect::new(0.0, 0.0, w as f32, h as f32);
        widgets::wallpaper(&mut ui, bounds);
        for (n, blend) in ["none", "soft", "strong"].into_iter().enumerate() {
            for (m, look) in ["color", "neon"].into_iter().enumerate() {
                let widget = norbanner_config::Widget {
                    kind: "visualizer".into(),
                    style: "mouth".into(),
                    look: look.into(),
                    blend: blend.into(),
                    ..Default::default()
                };
                let place = Rect::new(
                    60.0 + 640.0 * n as f32,
                    20.0 + 560.0 * m as f32,
                    520.0,
                    480.0,
                );
                crate::modules::visualizer::draw(&mut ui, &widget, place, bounds);
            }
        }
    })?;
    gpu.frame_parts(&mut screen.surface, 96.0, &[], |_| {})?;
    std::fs::write(
        std::path::Path::new(&folder).join("blend.bgra"),
        &screen.surface.pixels(&gpu)?.bgra,
    )?;
    Ok(())
}

/// The musical wallpaper: its two looks, long and short words, silence, and
/// the user's own wallpaper's front over it, `wall.bgra`, 1920×1080, in the
/// folder `NORBANNER_PREVIEW`. Says what a frame of it costs too.
#[test]
#[ignore = "writes a picture; needs a GPU and NORBANNER_PREVIEW"]
fn music_wall() -> Result<()> {
    let Some(folder) = std::env::var_os("NORBANNER_PREVIEW") else {
        return Ok(());
    };
    // SAFETY: COM for this test's thread only.
    let _ = unsafe {
        windows::Win32::System::Com::CoInitializeEx(
            None,
            windows::Win32::System::Com::COINIT_MULTITHREADED,
        )
    };
    register_class()?;
    let gpu = Gpu::new()?;
    let mut config = Config::default();
    config.desktop.music_wallpaper = true;
    let palette = Theme::from_source(0x0040_70e0, true, Variant::Fidelity).palette;
    let picture = norbanner_shell::wallpaper::current()
        .and_then(|path| norbanner_shell::wallpaper::full(&path, 2560))
        .map(Arc::new);
    let front = picture.as_ref().and_then(|picture| {
        norbanner_shell::subject::Subject::of(
            picture,
            &norbanner_shell::subject::choice(picture, 0),
        )
    });
    println!("front: {}", front.is_some());
    let front = front.map(Arc::new);
    let rect = RECT {
        left: -20_000,
        top: 0,
        right: -20_000 + 1920,
        bottom: 1080,
    };
    let mut screen = Screen::new(&gpu, 1, rect, 1.0)?;
    let tokens = Tokens::for_scale(&config, 1.0);
    let red = Color::from_u32(0x00d8_2020);
    let shown = [
        ("callate", 0, "white", true),
        ("callate", 1, "white", true),
        ("no", 0, "song", false),
        ("extraordinariamente", 0, "#0030a0/#00c0ff", false),
        ("", 0, "song", false),
        ("corazón", 0, "#101a5c/#e0218a", false),
        ("piel", 0, "song", true),
        ("piel", 1, "song", true),
        ("noche", 1, "#101a5c/#e0218a", true),
    ];
    let now = Instant::now();
    let mut hits = Vec::new();
    let states: Vec<_> = shown
        .iter()
        .map(|(word, beats, colour, fronted)| {
            let mut track = crate::media::Track::default();
            track.playing = true;
            let mut state = SystemState {
                media: Some(track),
                cover_color: Some(red),
                lyrics: Some(LyricsView {
                    lines: Arc::new(norbanner_core::lyrics::parse(&format!("[00:01.00]{word}"))),
                    current: Some(0),
                    previous: None,
                    changed: now,
                    words: 1,
                    previous_words: 0,
                    word_changed: now,
                    offset_ms: 0,
                    offset_changed: None,
                }),
                ..Default::default()
            };
            for _ in 0..*beats {
                state.beats.hit(1.0, now);
            }
            if *colour == "white" {
                let cover = norbanner_shell::icons::IconImage {
                    width: 40,
                    height: 40,
                    bgra: vec![250; 6400],
                };
                let wash = crate::backdrop::ambient(&cover);
                state.cover_color = crate::backdrop::cover_color(&wash);
                state.ambient = Some((1, Arc::new(wash)));
            }
            if *fronted && let Some(picture) = &picture {
                state.wallpaper = Some((1, picture.clone()));
                state.subject = Some((1, front.clone()));
            }
            state
        })
        .collect();
    let mut configs = Vec::new();
    for (_, _, colour, _) in &shown {
        let mut config = config.clone();
        config.desktop.music_color = (*colour).into();
        if let Some((left, right)) = colour.split_once('/') {
            config.desktop.music_color = "own".into();
            config.desktop.music_left = left.into();
            config.desktop.music_right = right.into();
        }
        configs.push(config);
    }
    let later = now + std::time::Duration::from_secs(1);
    let mut paint = |screen: &mut Screen, which: Option<usize>, now: Instant| {
        gpu.frame_clear(&mut screen.surface, 96.0, |p| {
            for n in 0..shown.len() {
                let bounds = match which {
                    Some(one) if one == n => Rect::new(0.0, 0.0, 1920.0, 1080.0),
                    Some(_) => continue,
                    None => Rect::new((n % 3) as f32 * 640.0, (n / 3) as f32 * 360.0, 640.0, 360.0),
                };
                p.clip(bounds);
                let mut ui = Ui {
                    p,
                    pal: &palette,
                    t: &tokens,
                    config: &configs[n],
                    state: &states[n],
                    hits: &mut hits,
                    pointer: None,
                    pressed: false,
                    now,
                    layer: palette.surface_container,
                };
                crate::modules::music_wall::draw(&mut ui, bounds);
                if which.is_none() && n == 5 {
                    let panel = crate::modules::music_wall::Panel::on(0);
                    let r = Rect::new(1280.0, 280.0, 640.0, 520.0);
                    ui.p.unclip();
                    crate::modules::music_wall::panel(&mut ui, r, &panel);
                    ui.p.clip(bounds);
                }
                p.unclip();
            }
        })
    };
    paint(&mut screen, None, later)?;
    gpu.frame_parts(&mut screen.surface, 96.0, &[], |_| {})?;
    std::fs::write(
        std::path::Path::new(&folder).join("wall.bgra"),
        &screen.surface.pixels(&gpu)?.bgra,
    )?;
    let between = now + std::time::Duration::from_millis(60);
    for (name, at) in [("still", later), ("turning", between)] {
        cost(&gpu, &format!("musical wallpaper, {name}"), |_| {
            let _ = paint(&mut screen, Some(7), at);
        });
    }
    Ok(())
}

/// The mascot in every pose, `mascot-0.bgra` and on (1840×1380), and on a
/// desktop, `mascot-desk.bgra` (1366×768), in the folder `NORBANNER_PREVIEW`.
#[test]
#[ignore = "writes pictures; needs a GPU and NORBANNER_PREVIEW"]
fn mascots() -> Result<()> {
    use crate::modules::mascot;
    use norbanner_mascot::{Mascot, Outfit, poses::Pose};
    let Ok(folder) = std::env::var("NORBANNER_PREVIEW") else {
        return Ok(());
    };
    let folder = std::path::PathBuf::from(folder);
    let Stage {
        palette, mut state, ..
    } = stage()?;
    let gpu = Gpu::new()?;
    let mut config = Config::default();
    let palettes = (palette, palette, true);
    let picture = |name: &str,
                   (w, h): (i32, i32),
                   config: &Config,
                   state: &SystemState,
                   paint: &dyn Fn(&mut Ui, Rect)|
     -> Result<()> {
        let rect = RECT {
            left: -20_000,
            top: 0,
            right: -20_000 + w,
            bottom: h,
        };
        let mut screen = Screen::new(&gpu, 1, rect, 1.0)?;
        let tokens = Tokens::for_scale(config, 1.0);
        let mut hits = Vec::new();
        gpu.frame_clear(&mut screen.surface, 96.0, |p| {
            let mut ui = Ui {
                p,
                pal: &palette,
                t: &tokens,
                config,
                state,
                hits: &mut hits,
                pointer: None,
                pressed: false,
                now: Instant::now(),
                layer: palette.surface_container,
            };
            paint(&mut ui, Rect::new(0.0, 0.0, w as f32, h as f32));
        })?;
        // The frame drawn is the other buffer now.
        gpu.frame_parts(&mut screen.surface, 96.0, &[], |_| {})?;
        std::fs::write(
            folder.join(format!("{name}.bgra")),
            &screen.surface.pixels(&gpu)?.bgra,
        )?;
        Ok(())
    };
    let (cols, side) = (4, 460.0);
    for (n, poses) in Pose::ALL.chunks(12).enumerate() {
        picture(
            &format!("mascot-{n}"),
            (1840, 1380),
            &config,
            &state,
            &|ui, all| {
                ui.p.rect(all, 0.0, norbanner_theme::Color::rgba(0.45, 0.5, 0.6, 1.0));
                for (i, &pose) in poses.iter().enumerate() {
                    let (x, y) = ((i % cols) as f32 * side, (i / cols) as f32 * side);
                    let r = Rect::new(x, y, side, side);
                    let frame = Mascot::portrait(pose, 1.3, |look| {
                        look.hair = Some("ganchos");
                        if (n + i) % 5 == 0 {
                            look.outfit = Outfit::Jacket;
                        }
                    });
                    let (origin, scale) = mascot::place(r);
                    assert!(ui.p.puppet(&frame, origin, scale, r));
                }
            },
        )?;
    }
    let her = |style: &str, x: f32, y: f32, size: f32| norbanner_config::Widget {
        kind: mascot::KIND.into(),
        style: style.into(),
        background: "none".into(),
        x,
        y,
        width: size,
        height: size,
        ..Default::default()
    };
    config.desktop.wallpaper = true;
    config.desktop.widgets = vec![
        her("shirt", 0.05, 0.4, 320.0),
        norbanner_config::Widget {
            hair: "bow".into(),
            ..her("jacket", 0.35, 0.05, 480.0)
        },
        norbanner_config::Widget {
            hair: "fin".into(),
            tilt: 26.0,
            background: "glass".into(),
            ..her("shirt", 0.74, 0.3, 260.0)
        },
        norbanner_config::Widget {
            parts: vec!["none".into()],
            ..her("shirt", 0.02, 0.05, 140.0)
        },
    ];
    state.pet.her().pass(0.2);
    picture(
        "mascot-desk",
        (1366, 768),
        &config,
        &state,
        &|ui, bounds| {
            widgets::wallpaper(ui, bounds);
            for w in &config.desktop.widgets {
                let all = std::slice::from_ref(w);
                // Drawn over what is there, as in parts.
                let placed = [(0, widgets::rect_of(w, bounds, bounds))];
                let which = widgets::moving(all, &placed, &[], bounds, false);
                assert_eq!(which.len(), 1);
                let view = widgets::DeskView::default();
                widgets::draw_moving(ui, bounds, all, &which, palettes, view);
            }
        },
    )
}

/// What the mascot costs, as she is drawn on the desktop.
#[test]
#[ignore = "measures; needs a GPU"]
fn mascot_cost() -> Result<()> {
    use crate::modules::mascot;
    use norbanner_mascot::poses::Pose;
    let Stage {
        palette, mut state, ..
    } = stage()?;
    let gpu = Gpu::new()?;
    let mut config = Config::default();
    config.desktop.wallpaper = true;
    let palettes = (palette, palette, true);
    let (w, h) = SIZE;
    let rect = RECT {
        left: -20_000,
        top: 0,
        right: -20_000 + w,
        bottom: h,
    };
    let tokens = Tokens::for_scale(&config, 1.0);
    let bounds = Rect::new(0.0, 0.0, w as f32, h as f32);
    let mut screen = Screen::new(&gpu, 1, rect, 1.0)?;
    let mut draw_with = |config: &Config, state: &SystemState, all: &[norbanner_config::Widget]| {
        let placed: Vec<_> = (all.iter().enumerate())
            .map(|(i, w)| (i, widgets::rect_of(w, bounds, bounds)))
            .collect();
        let which = widgets::moving(all, &placed, &[], bounds, false);
        let parts = match which.first() {
            Some((_, _, reach)) => vec![widgets::pixels(*reach, 1.0)],
            None => vec![widgets::pixels(Rect::new(80.0, 80.0, 320.0, 320.0), 1.0)],
        };
        let mut hits = Vec::new();
        let _ = gpu.frame_parts(&mut screen.surface, 96.0, &parts, |p| {
            let mut ui = Ui {
                p,
                pal: &palette,
                t: &tokens,
                config,
                state,
                hits: &mut hits,
                pointer: None,
                pressed: false,
                now: Instant::now(),
                layer: palette.surface_container,
            };
            let view = widgets::DeskView::default();
            widgets::draw_moving(&mut ui, bounds, all, &which, palettes, view);
        });
    };
    cost(&gpu, "an empty frame", |_| draw_with(&config, &state, &[]));
    let before = memory();
    for (pose, size) in [
        (Pose::Normal, 320.0),
        (Pose::Dancing, 320.0),
        (Pose::Walking, 320.0),
        (Pose::Eating, 320.0),
        (Pose::Sleeping, 320.0),
        (Pose::Dancing, 640.0),
    ] {
        let all = [norbanner_config::Widget {
            kind: mascot::KIND.into(),
            style: "shirt".into(),
            background: "none".into(),
            x: 0.05,
            y: 0.05,
            width: size,
            height: size,
            ..Default::default()
        }];
        state.pet.her().keep(Some(pose));
        cost(&gpu, &format!("{pose:?} {size}"), |_| {
            state.pet.her().pass(1.0 / 30.0);
            draw_with(&config, &state, &all);
        });
    }
    // Over the musical wallpaper, with a song and with it paused.
    let all = [norbanner_config::Widget {
        kind: mascot::KIND.into(),
        style: "shirt".into(),
        background: "none".into(),
        x: 0.6,
        y: 0.1,
        width: 320.0,
        height: 320.0,
        ..Default::default()
    }];
    let mut musical = config.clone();
    musical.desktop.music_wallpaper = true;
    println!(
        "the musical one shows: {}",
        crate::ui::music_wall(&musical, &state)
    );
    cost(&gpu, "over the musical one", |_| {
        state.pet.her().pass(1.0 / 30.0);
        draw_with(&musical, &state, &all);
    });
    cost(&gpu, "over the wallpaper", |_| {
        state.pet.her().pass(1.0 / 30.0);
        draw_with(&config, &state, &all);
    });
    let after = memory();
    println!("memory before {before:?}, after {after:?}");
    println!("her pictures: {:.1} MB", gpu.puppet_bytes() as f64 / 1e6);
    Ok(())
}

/// Drawn again and again in her place, the mascot leaves no edge around it,
/// at any scale Windows offers.
#[test]
#[ignore = "needs a GPU"]
fn the_mascot_leaves_no_line_around_her() -> Result<()> {
    use crate::modules::mascot;
    let Stage { palette, state, .. } = stage()?;
    let gpu = Gpu::new()?;
    let mut config = Config::default();
    config.desktop.wallpaper = true;
    let palettes = (palette, palette, true);
    for scale in [1.0_f32, 1.25, 1.5, 1.75, 2.0] {
        let (w, h) = (1920, 1080);
        let rect = RECT {
            left: -20_000,
            top: 0,
            right: -20_000 + w,
            bottom: h,
        };
        let bounds = Rect::new(0.0, 0.0, w as f32 / scale, h as f32 / scale);
        let tokens = Tokens::for_scale(&config, scale);
        let all = [norbanner_config::Widget {
            kind: mascot::KIND.into(),
            style: "shirt".into(),
            background: "none".into(),
            x: 0.331,
            y: 0.217,
            width: 301.0,
            height: 303.0,
            ..Default::default()
        }];
        let placed = [(0, widgets::rect_of(&all[0], bounds, bounds))];
        let which = widgets::moving(&all, &placed, &[], bounds, false);
        assert_eq!(which.len(), 1);
        let part = [widgets::pixels(which[0].2, scale)];
        let mut screen = Screen::new(&gpu, 1, rect, scale)?;
        let mut pictures = Vec::new();
        // (The first ones, while her pieces are painted, do not count.)
        for turns in [0, 0, 12] {
            for turn in 0..turns + 2 {
                let mut hits = Vec::new();
                let paint = |p: &mut crate::render::paint::Painter| {
                    let mut ui = Ui {
                        p,
                        pal: &palette,
                        t: &tokens,
                        config: &config,
                        state: &state,
                        hits: &mut hits,
                        pointer: None,
                        pressed: false,
                        now: Instant::now(),
                        layer: palette.surface_container,
                    };
                    let view = widgets::DeskView::default();
                    if turn < 2 {
                        widgets::wallpaper(&mut ui, bounds);
                        mascot::draw(&mut ui, &all[0], placed[0].1);
                    } else {
                        widgets::draw_moving(&mut ui, bounds, &all, &which, palettes, view);
                    }
                };
                if turn < 2 {
                    gpu.frame_clear(&mut screen.surface, 96.0 * scale, paint)?;
                } else {
                    gpu.frame_parts(&mut screen.surface, 96.0 * scale, &part, paint)?;
                }
            }
            pictures.push(screen.surface.pixels(&gpu)?);
        }
        let (most, count) = apart(&pictures[1..]);
        assert!(most <= 2, "{scale}: {most} apart in {count} pixels");
    }
    Ok(())
}
