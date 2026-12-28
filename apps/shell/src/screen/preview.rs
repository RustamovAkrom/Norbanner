//! Draws the shell to pictures, off the screen, to look at a theme without
//! replacing the running shell:
//! `NORBANNER_PREVIEW=<folder> cargo test -p norbanner preview -- --ignored`.
//!
//! The folder holds `wall.png` (the wallpaper) and `back.png` (what would be
//! behind the panels), as large as the picture to draw; each result is
//! written there as raw premultiplied BGRA.

use std::{path::PathBuf, sync::Arc, time::Duration};

use norbanner_config::Mode;
use norbanner_shell::wallpaper;
use norbanner_theme::{Theme, Variant};

use super::*;
use crate::state::{ActiveWindow, Clock};

#[test]
#[ignore = "writes pictures of the shell; needs a GPU and NORBANNER_PREVIEW"]
fn preview() -> Result<()> {
    let Ok(folder) = std::env::var("NORBANNER_PREVIEW") else {
        return Ok(());
    };
    let folder = PathBuf::from(folder);
    // SAFETY: COM for this test thread.
    let _ = unsafe {
        windows::Win32::System::Com::CoInitializeEx(
            None,
            windows::Win32::System::Com::COINIT_APARTMENTTHREADED,
        )
    };
    register_class()?;
    let gpu = Gpu::new()?;
    let (mut config, _) = norbanner_config::load_or_default(&norbanner_config::default_path());
    crate::strings::set_language(config.general.language);
    config.appearance.neon_frame = false;
    let saved = config.clone();
    let wall = wallpaper::full(&folder.join("wall.png"), 4096);
    let back = wallpaper::full(&folder.join("back.png"), 4096);
    let (Some(wall), Some(back)) = (wall, back) else {
        anyhow::bail!("wall.png and back.png are needed");
    };
    let (w, h) = (back.width as i32, back.height as i32);
    let source = norbanner_theme::source_from_pixels(&wallpaper::pixels_of(&wall)).unwrap_or(0);
    let apps = norbanner_shell::apps::list();
    let mut launcher = LauncherState::default();
    launcher.taskbar = config.bar.pins.clone().unwrap_or_default();
    launcher.refresh(&apps, &config);
    let mut state = SystemState {
        clock: Clock::now(),
        apps: Arc::new(apps),
        user_name: "Norbanner".into(),
        wallpaper: Some((1, Arc::new(wall))),
        active: Some(ActiveWindow {
            hwnd: 0,
            title: "Explorador de archivos".into(),
            app_id: "Microsoft.Windows.Explorer".into(),
        }),
        network: Some(norbanner_shell::status::network()),
        ..Default::default()
    };
    let mut song = crate::media::Track::default();
    song.title = "Rain Over Me".into();
    song.artist = "Pitbull".into();
    song.playing = true;
    state.media = Some(song);
    state.usage = norbanner_shell::sysinfo::Sampler::default().sample();
    state.icons.start(HWND::default());
    state.battery = Some(norbanner_shell::system::Battery {
        percent: 79,
        charging: true,
        saver: false,
    });
    for name in ["wall.png", "back.png"] {
        let path = folder.join(name);
        if let Some(image) = wallpaper::thumbnail(&path, 128) {
            state.shelf.thumbs.insert(path.clone(), Arc::new(image));
        }
        state.shelf.items.push(path);
    }
    state.shelf.items.push(r"C:\Windows\notepad.exe".into());
    // The bar's apps: pinned, open, in front, and with several windows.
    let app = |id: &str, windows: &[isize]| crate::state::DesktopApp {
        app_id: id.into(),
        windows: windows.to_vec(),
        ..Default::default()
    };
    let pins = config.bar.pins.clone().unwrap_or_default();
    let counts: [&[isize]; 6] = [&[], &[0], &[1, 2], &[3], &[4, 5, 6], &[7; 12]];
    state.desktop_apps = vec![
        pins.iter()
            .zip(counts.iter().cycle())
            .map(|(id, windows)| app(id, windows))
            .chain([app(r"C:\Windows\notepad.exe", &[20, 21])])
            .collect(),
        vec![app(r"C:\Windows\regedit.exe", &[30, 31])],
    ];
    for dark in [true, false] {
        config.theme.mode = if dark { Mode::Dark } else { Mode::Light };
        config.theme.liquid_glass = true;
        config.theme.glass_frame = "soft".into();
        let palette = Theme::from_source(source, dark, Variant::Fidelity)
            .palette
            .liquid(dark);
        for view in [
            "bar",
            "bar-side",
            "bar-clear",
            "bar-half",
            "bar-pane",
            "bar-pane-half",
            "bar-pane-solid",
            "bar-pane-side",
            "bar-whole",
            "bar-clear-whole",
            "bar-pane-whole",
            // Over a moving wallpaper, with no picture of it.
            "bar-live-side",
            "bar-clear-live-side",
            "bar-pane-live-side",
            "dashboard",
            "launcher",
            "session",
            "dashboard-live",
            "session-live",
            // As the settings have the frame and the bar.
            "own-bar",
            "own-dashboard",
            "own-dashboard-empty",
            "own-launcher",
            "own-launcher-live",
            "own-dashboard-live",
            "own-commands",
            "own-gallery",
            "own-beside",
            // The bar's app icons, by size.
            "own-icons-20",
            "own-icons-35",
            "own-icons-50",
            "own-icons-75",
            "own-icons-100",
            // The user's logo: square, rounded, a circle, and shown whole.
            "own-logo-0",
            "own-logo-30",
            "own-logo-100",
            "own-logo-whole",
            // The background apps, which arrive once the bubble is open.
            "own-tray",
            "own-numbers",
            "own-centre",
            // Two monitors, with more apps than fit.
            "own-more",
            "own-many-more",
            "own-update-more",
            "bottom-more",
            "own-windows",
            "side-more",
            "top-more",
        ] {
            // `NORBANNER_PREVIEW_ONLY=own` draws only some.
            if std::env::var("NORBANNER_PREVIEW_ONLY").is_ok_and(|only| !view.contains(&only)) {
                continue;
            }
            // Far from every monitor.
            let rect = RECT {
                left: -20_000,
                top: 0,
                right: -20_000 + w,
                bottom: h,
            };
            let mut screen = Screen::new(&gpu, 1, rect, 1.0)?;
            let own = view.strip_prefix("own-");
            let mut config = config.clone();
            if own.is_some() {
                config
                    .theme
                    .glass_frame
                    .clone_from(&saved.theme.glass_frame);
                config.theme.frame_transparency = saved.theme.frame_transparency;
                config.theme.liquid_glass = saved.theme.liquid_glass;
                // A drawer out of the bar itself.
                if view == "own-beside" {
                    config.launcher.side = config.bar.side;
                }
            }
            if let Some(step) = view.strip_prefix("own-icons-") {
                config.bar.icon_size = "custom".into();
                config.bar.custom_icon_size = step.parse()?;
            }
            if let Some(shape) = view.strip_prefix("own-logo-") {
                config.bar.logo_rounding = shape.parse().unwrap_or(30);
                let cover = shape != "whole";
                let path = std::path::Path::new(&config.bar.logo);
                state.logo = norbanner_shell::imagery::logo(path, cover).map(|image| {
                    let logo = crate::state::Logo {
                        frames: vec![image],
                        delays: Vec::new(),
                        start: Instant::now(),
                        own: false,
                    };
                    (u32::from(cover), Arc::new(logo))
                });
            }
            launcher.clear();
            launcher.query = match view {
                "own-commands" => ">".into(),
                "own-gallery" => ">wallpaper ".into(),
                _ => String::new(),
            };
            launcher.refresh(&state.apps, &config);
            if let Some(gallery) = &mut launcher.gallery {
                loop {
                    let wanted = gallery.wanted(&launcher.items, launcher.first);
                    if wanted.is_empty() {
                        break;
                    }
                    for path in wanted {
                        let image = wallpaper::preview(&path, 320);
                        gallery.arrived(&path, image);
                    }
                }
            }
            if own.is_none() {
                config.bar.centered = !view.ends_with("whole");
                config.theme.glass_frame = if view.starts_with("bar-pane") {
                    "pane"
                } else if matches!(
                    view,
                    "bar-clear" | "bar-clear-whole" | "bar-clear-live-side" | "bar-half"
                ) {
                    "clear"
                } else {
                    "soft"
                }
                .into();
                config.theme.frame_transparency = match view {
                    "bar-half" => 0.4,
                    "bar-pane-half" => 0.5,
                    "bar-pane-solid" => 0.0,
                    _ => 1.0,
                };
                config.bar.side = if view.ends_with("side") || view.ends_with("-whole") {
                    norbanner_config::Side::Left
                } else {
                    norbanner_config::Side::Bottom
                };
            }
            state.monitors = vec![(1, 1), (2, 2)];
            if let Some(side) = view.strip_suffix("-more").filter(|_| own.is_none()) {
                config.bar.side = match side {
                    "top" => norbanner_config::Side::Top,
                    "bottom" => norbanner_config::Side::Bottom,
                    _ => norbanner_config::Side::Right,
                };
            }
            if view.ends_with("more") {
                config.bar.workspaces.max_window_icons = 2;
                screen.bar_state.folder_open = Some(bar::MORE);
                screen.folder.set(true, 0.0, Instant::now());
            }
            if view == "own-many-more" {
                let list = &mut state.desktop_apps[0];
                let ids: Vec<String> = state.apps.iter().take(24).map(|a| a.id.clone()).collect();
                list.extend(ids.iter().map(|id| app(id, &[40])));
            }
            if view == "own-update-more" {
                screen.update.set(true, 0.0, Instant::now());
            }
            if view == "own-windows" {
                let app = app(r"C:\Windows\notepad.exe", &[20, 21]);
                let at = Rect::new(4.0, h as f32 * 0.4, 32.0, 32.0);
                screen.window_app = Some((at, app));
                screen.windows.set(true, 0.0, Instant::now());
            }
            state.app_numbers = view == "own-numbers";
            state.engine = view.contains("live");
            let now = Instant::now();
            let kept = view
                .ends_with("-empty")
                .then(|| std::mem::take(&mut state.shelf.items));
            match own
                .unwrap_or(view)
                .trim_end_matches("-live")
                .trim_end_matches("-empty")
            {
                "dashboard" => screen.dashboard.set(true, 0.0, now),
                "launcher" | "commands" | "gallery" | "beside" => {
                    screen.launcher.set(true, 0.0, now)
                }
                "tray" => screen.tray.set(true, 0.0, now),
                "session" | "centre" => screen.session.set(true, 0.0, now),
                _ => {}
            }
            let tokens = Tokens::for_scale(&config, 1.0);
            let session = SessionState::default();
            // Both buffers, and time for the icons to arrive.
            let frames = if dark && view != "session" { 25 } else { 6 };
            for frame in 0..frames {
                if view == "own-tray" && frame == frames / 2 {
                    state.tray = norbanner_shell::tray_apps::running()
                        .into_iter()
                        .map(|app| crate::state::TrayEntry {
                            key: crate::state::image_key(&app.path),
                            path: app.path,
                            icon: app.icon.map(Arc::new),
                        })
                        .collect();
                }
                screen.behind = gpu.picture(&back, back.width, back.height);
                state.icons.receive();
                screen.draw(
                    &gpu,
                    &config,
                    &tokens,
                    &palette,
                    &state,
                    &launcher,
                    &session,
                    Instant::now() + Duration::from_secs(5),
                )?;
                std::thread::sleep(Duration::from_millis(60));
            }
            if let Some(items) = kept {
                state.shelf.items = items;
            }
            let image = screen.surface.pixels(&gpu)?;
            let name = format!("{view}-{}.bgra", if dark { "dark" } else { "light" });
            std::fs::write(folder.join(name), &image.bgra)?;
        }
    }
    Ok(())
}

/// Clocks in depth over `wall.png`, and the editor's inspector: written as
/// `depth.bgra`, `edit-*.bgra`.
#[test]
#[ignore = "writes a picture; needs a GPU and NORBANNER_PREVIEW"]
fn depth_clock() -> Result<()> {
    use crate::modules::widgets;
    let Ok(folder) = std::env::var("NORBANNER_PREVIEW") else {
        return Ok(());
    };
    let folder = PathBuf::from(folder);
    // SAFETY: COM for this test thread.
    let _ = unsafe {
        windows::Win32::System::Com::CoInitializeEx(
            None,
            windows::Win32::System::Com::COINIT_MULTITHREADED,
        )
    };
    register_class()?;
    let gpu = Gpu::new()?;
    let (config, _) = norbanner_config::load_or_default(&norbanner_config::default_path());
    let Some(wall) = wallpaper::full(&folder.join("wall.png"), 4096) else {
        anyhow::bail!("wall.png is needed");
    };
    let (w, h) = (wall.width as i32, wall.height as i32);
    let began = Instant::now();
    let subject = norbanner_shell::subject::Subject::of(&wall, &Default::default());
    println!("subject: {} in {:?}", subject.is_some(), began.elapsed());
    let state = SystemState {
        clock: Clock::now(),
        wallpaper: Some((1, Arc::new(wall))),
        subject: Some((1, subject.map(Arc::new))),
        ..Default::default()
    };
    let mut config = config;
    config.desktop.wallpaper = true;
    let clock = norbanner_config::Widget {
        kind: "clock".into(),
        style: "huge".into(),
        depth: true,
        background: "none".into(),
        x: 0.25,
        y: 0.08,
        width: 680.0,
        height: 300.0,
        ..Default::default()
    };
    let palette = Theme::from_source(0x00e0_4060, true, Variant::Fidelity).palette;
    let outline = norbanner_config::Widget {
        style: "outline".into(),
        depth: false,
        ..clock.clone()
    };
    let behind = norbanner_config::Widget {
        depth: true,
        ..outline.clone()
    };
    let apart = norbanner_config::Widget {
        x: 0.01,
        width: 300.0,
        height: 150.0,
        split: true,
        ..behind.clone()
    };
    let editor = widgets::DeskView {
        editing: true,
        focus: Some(0),
        ..Default::default()
    };
    let list = widgets::DeskView {
        list: Some(crate::actions::DeskList::Style),
        list_scroll: 400.0,
        ..editor
    };
    let small = widgets::DeskView {
        panel_scroll: 60.0,
        ..editor
    };
    // Every style with its hours and minutes apart, in a grid.
    let styles = norbanner_config::WIDGET_STYLES
        .iter()
        .find(|(kind, _)| *kind == "clock")
        .map_or(&[][..], |(_, styles)| *styles);
    let split: Vec<_> = styles
        .iter()
        .enumerate()
        .map(|(n, style)| {
            let x = (n % 3) as f32 * 450.0 + 10.0;
            let y = (n / 3) as f32 * 200.0 + 10.0;
            norbanner_config::Widget {
                kind: "clock".into(),
                style: (*style).into(),
                split: true,
                background: "none".into(),
                x: x / 1366.0,
                y: y / 1020.0,
                width: 215.0,
                height: 190.0,
                minutes_x: (x + 220.0) / 1366.0,
                minutes_y: y / 1020.0,
                ..Default::default()
            }
        })
        .collect();
    let one = std::slice::from_ref;
    for (name, list, view, (w, h)) in [
        (
            "split",
            split.as_slice(),
            widgets::DeskView::default(),
            (1366, 1020),
        ),
        ("depth", one(&clock), widgets::DeskView::default(), (w, h)),
        ("edit-panel", one(&outline), editor, (1366, 768)),
        ("edit-list", one(&clock), list, (1366, 768)),
        ("edit-depth", one(&behind), editor, (1366, 768)),
        ("edit-apart", one(&apart), editor, (1366, 768)),
        ("edit-small", one(&outline), small, (900, 560)),
    ] {
        let rect = RECT {
            left: -20_000,
            top: 0,
            right: -20_000 + w,
            bottom: h,
        };
        let mut screen = Screen::new(&gpu, 1, rect, 1.0)?;
        let tokens = Tokens::for_scale(&config, 1.0);
        let mut hits = Vec::new();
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
                palettes: (palette, palette, true),
            };
            let bounds = Rect::new(0.0, 0.0, w as f32, h as f32);
            widgets::draw(&mut ui, bounds, list, view, extras);
        })?;
        // The frame drawn is the other buffer now.
        gpu.frame_parts(&mut screen.surface, 96.0, &[], |_| {})?;
        std::fs::write(
            folder.join(format!("{name}.bgra")),
            &screen.surface.pixels(&gpu)?.bgra,
        )?;
    }
    Ok(())
}

/// Every kind of widget in depth and the brush, over each picture
/// `depth-*.jpg` of the folder: written as
/// `<name>-{found,widgets,brush,glass-dark,glass-light,glass-small}.bgra`,
/// 1920×1080.
#[test]
#[ignore = "writes pictures; needs a GPU and NORBANNER_PREVIEW"]
fn depth_everywhere() -> Result<()> {
    use norbanner_shell::subject::{Choice, Stroke, Subject};

    use crate::modules::{depth::Brush, widgets};
    let Ok(folder) = std::env::var("NORBANNER_PREVIEW") else {
        return Ok(());
    };
    let folder = PathBuf::from(folder);
    // SAFETY: COM for this test thread.
    let _ = unsafe {
        windows::Win32::System::Com::CoInitializeEx(
            None,
            windows::Win32::System::Com::COINIT_MULTITHREADED,
        )
    };
    register_class()?;
    let gpu = Gpu::new()?;
    let mut config = norbanner_config::Config::default();
    config.desktop.wallpaper = true;
    let theme = |dark| Theme::from_source(0x00e0_4060, dark, Variant::Fidelity).palette;
    let kinds = [
        ("clock", "outline", 0.0),
        ("music", "", 14.0),
        ("calendar", "", 0.0),
        ("system", "", 0.0),
        ("notes", "", -14.0),
    ];
    config.desktop.widgets = kinds
        .iter()
        .enumerate()
        .map(|(n, (kind, style, tilt))| {
            let (width, height) = norbanner_config::widget_size(kind, style);
            norbanner_config::Widget {
                kind: (*kind).into(),
                style: (*style).into(),
                depth: true,
                tilt: *tilt,
                x: 0.04 + 0.19 * n as f32,
                y: if n % 2 == 0 { 0.25 } else { 0.5 },
                width: width.min(380.0),
                height: height.min(330.0),
                ..Default::default()
            }
        })
        .collect();
    let mut number = 0;
    for entry in std::fs::read_dir(&folder)? {
        let path = entry?.path();
        let name = path
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string();
        if !name.starts_with("depth-") || path.extension().is_none_or(|x| x != "jpg") {
            continue;
        }
        let Some(wall) = wallpaper::full(&path, 1920) else {
            continue;
        };
        number += 1;
        let choice = Choice {
            custom: true,
            from_found: false,
            strokes: vec![Stroke {
                front: true,
                fit: true,
                size: 0.03,
                points: vec![[0.45, 0.6], [0.5, 0.65], [0.55, 0.6]],
            }],
        };
        let look = |choice: &Choice| {
            let began = Instant::now();
            let subject = Subject::of(&wall, choice);
            println!("{name}: {} in {:?}", subject.is_some(), began.elapsed());
            subject.map(Arc::new)
        };
        let found = look(&Choice::default());
        look(&Choice::default());
        let painted = look(&choice);
        let wall = Arc::new(wall);
        let brush = || Brush {
            stroke: Some(Stroke {
                front: false,
                fit: true,
                size: 0.025,
                points: vec![[0.2, 0.3], [0.25, 0.4], [0.3, 0.38]],
            }),
            ..Brush::default()
        };
        for (n, (view, subject, brush)) in [
            ("found", found.clone(), Some(Brush::default())),
            ("widgets", found, None),
            ("brush", painted.clone(), Some(brush())),
            ("glass-dark", painted.clone(), Some(brush())),
            ("glass-light", painted.clone(), Some(brush())),
            ("glass-small", painted, Some(brush())),
        ]
        .into_iter()
        .enumerate()
        {
            // The brush, in the light theme and at 150 %.
            let light = matches!(view, "brush" | "glass-light");
            // Liquid glass, whose containers are see-through.
            config.theme.liquid_glass = view.starts_with("glass");
            let palette = if config.theme.liquid_glass {
                Theme::from_source(0x001e_88e5, !light, Variant::Monochrome)
                    .palette
                    .liquid(!light)
            } else {
                theme(!light)
            };
            let scale = if light { 1.5 } else { 1.0 };
            // Found: the tools compact, at the right, one of them pointed at.
            let compact = matches!(view, "found" | "glass-small");
            config.desktop.tools_compact = compact;
            config.desktop.tools_x = if compact { 0.98 } else { -1.0 };
            config.desktop.tools_y = 0.3;
            let pointer = if light {
                (900.0, 500.0)
            } else {
                (1875.0, 590.0)
            };
            let id = number * 10 + n as u32;
            let state = SystemState {
                clock: Clock::now(),
                wallpaper: Some((id, Arc::clone(&wall))),
                subject: Some((id, subject)),
                brush,
                ..Default::default()
            };
            let rect = RECT {
                left: -20_000,
                top: 0,
                right: -20_000 + 1920,
                bottom: 1080,
            };
            let mut screen = Screen::new(&gpu, 1, rect, scale)?;
            let tokens = Tokens::for_scale(&config, scale);
            let mut hits = Vec::new();
            gpu.frame_clear(&mut screen.surface, 96.0 * scale, |p| {
                p.glass = crate::ui::glass(&config, &palette);
                let mut ui = Ui {
                    p,
                    pal: &palette,
                    t: &tokens,
                    config: &config,
                    state: &state,
                    hits: &mut hits,
                    pointer: Some(pointer),
                    pressed: false,
                    now: Instant::now(),
                    layer: palette.surface_container,
                };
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
                    palettes: (palette, palette, true),
                };
                let bounds = Rect::new(0.0, 0.0, 1920.0 / scale, 1080.0 / scale);
                let view = widgets::DeskView::default();
                widgets::draw(&mut ui, bounds, &config.desktop.widgets, view, extras);
            })?;
            gpu.frame_parts(&mut screen.surface, 96.0 * scale, &[], |_| {})?;
            std::fs::write(
                folder.join(format!("{name}-{view}.bgra")),
                &screen.surface.pixels(&gpu)?.bgra,
            )?;
        }
    }
    Ok(())
}

/// Widgets of liquid glass, flat and turned in depth, over `wall.png` and
/// over a moving wallpaper, where the shell only has a picture of another
/// one (pale red here: none of it may show): written as `glass-*.bgra`,
/// 1920×1080.
#[test]
#[ignore = "writes pictures; needs a GPU and NORBANNER_PREVIEW"]
fn glass_widgets() -> Result<()> {
    use crate::modules::widgets;
    let Ok(folder) = std::env::var("NORBANNER_PREVIEW") else {
        return Ok(());
    };
    let folder = PathBuf::from(folder);
    // SAFETY: COM for this test thread.
    let _ = unsafe {
        windows::Win32::System::Com::CoInitializeEx(
            None,
            windows::Win32::System::Com::COINIT_MULTITHREADED,
        )
    };
    register_class()?;
    let gpu = Gpu::new()?;
    let Some(wall) = wallpaper::full(&folder.join("wall.png"), 4096) else {
        anyhow::bail!("wall.png is needed");
    };
    let widget = |kind: &str, style: &str, background: &str, at: [f32; 4], tilt: f32| {
        norbanner_config::Widget {
            kind: kind.into(),
            style: style.into(),
            background: background.into(),
            x: at[0] / 1920.0,
            y: at[1] / 1080.0,
            width: at[2],
            height: at[3],
            tilt,
            ..Default::default()
        }
    };
    let placed = [
        widget(
            "lyrics",
            "beautiful",
            "none",
            [120.0, 800.0, 340.0, 220.0],
            0.0,
        ),
        widget("clock", "liquid", "none", [660.0, 60.0, 600.0, 280.0], 0.0),
        widget(
            "clock",
            "liquid",
            "none",
            [700.0, 700.0, 500.0, 240.0],
            24.0,
        ),
        widget(
            "lyrics",
            "beautiful",
            "liquid",
            [120.0, 60.0, 340.0, 240.0],
            26.0,
        ),
        widget(
            "calendar",
            "month",
            "glass",
            [120.0, 420.0, 300.0, 300.0],
            0.0,
        ),
        widget(
            "music",
            "front",
            "glass",
            [1480.0, 420.0, 260.0, 400.0],
            -26.0,
        ),
        widget(
            "system",
            "rings",
            "liquid",
            [1480.0, 80.0, 320.0, 160.0],
            0.0,
        ),
    ];
    let folders: Vec<widgets::DeskIcon> = [520.0, 1260.0, 1380.0]
        .into_iter()
        .map(|x| widgets::DeskIcon {
            id: format!("c:\\folder-{x}"),
            name: "Carpeta".into(),
            rect: Rect::new(x, 360.0, 117.0, 134.0),
            folder: true,
            selected: false,
        })
        .collect();
    let mut config = norbanner_config::Config::default();
    config.desktop.icon_size = "large".into();
    config.desktop.wallpaper = true;
    config.theme.liquid_glass = true;
    let palette = Theme::from_source(0x0020_80e0, true, Variant::Fidelity)
        .palette
        .liquid(true);
    let light = Theme::from_source(0x0020_80e0, false, Variant::Fidelity).palette;
    let (w, h) = (1920, 1080);
    for (name, engine, themed) in [
        ("glass-still", false, true),
        ("glass-live", true, true),
        ("glass-live-plain", true, false),
    ] {
        let picture = if engine {
            norbanner_shell::icons::IconImage {
                width: 64,
                height: 36,
                bgra: [170, 170, 255, 255].repeat(64 * 36),
            }
        } else {
            wall.clone()
        };
        let mut blurred = crate::backdrop::shrink(&picture, 360);
        crate::backdrop::blur(&mut blurred, 12);
        let state = SystemState {
            clock: Clock::now(),
            wallpaper: Some((if engine { 2 } else { 1 }, Arc::new(picture))),
            backdrop: Some((if engine { 2 } else { 1 }, Arc::new(blurred))),
            engine,
            ..Default::default()
        };
        config.theme.liquid_glass = themed;
        let rect = RECT {
            left: -20_000,
            top: 0,
            right: -20_000 + w,
            bottom: h,
        };
        let mut screen = Screen::new(&gpu, 1, rect, 1.0)?;
        let tokens = Tokens::for_scale(&config, 1.0);
        let mut hits = Vec::new();
        let mut glass = crate::ui::glass(&config, &palette);
        if let Some((look, _)) = &mut glass
            && crate::ui::still_wallpaper(&config, &state)
        {
            look.wallpaper = gpu.wallpaper_picture(&state.wallpaper, w as u32, h as u32);
        }
        gpu.frame_clear(&mut screen.surface, 96.0, |p| {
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
            let extras = widgets::DeskExtras {
                icons: &folders,
                fences: &[],
                band: None,
                dragged: None,
                hover: None,
                hover_left: None,
                slots: &[],
                targets: &[],
                drop_fence: None,
                drop_fade: 0.0,
                palettes: (palette, light, true),
            };
            let bounds = Rect::new(0.0, 0.0, w as f32, h as f32);
            widgets::draw(
                &mut ui,
                bounds,
                &placed,
                widgets::DeskView::default(),
                extras,
            );
        })?;
        // The frame drawn is the other buffer now.
        gpu.frame_parts(&mut screen.surface, 96.0, &[], |_| {})?;
        std::fs::write(
            folder.join(format!("{name}.bgra")),
            &screen.surface.pixels(&gpu)?.bgra,
        )?;
    }
    Ok(())
}

/// The drip music widget with `art.png` as the cover, over `wall.png`: turned
/// in depth, flat and small, as its drips grow and let go. Written as
/// `drip-*.bgra`, 1920×1080, with what each frame takes.
#[test]
#[ignore = "writes pictures; needs a GPU and NORBANNER_PREVIEW"]
fn drip_widget() -> Result<()> {
    use crate::modules::widgets;
    let Ok(folder) = std::env::var("NORBANNER_PREVIEW") else {
        return Ok(());
    };
    let folder = PathBuf::from(folder);
    // SAFETY: COM for this test thread.
    let _ = unsafe {
        windows::Win32::System::Com::CoInitializeEx(
            None,
            windows::Win32::System::Com::COINIT_MULTITHREADED,
        )
    };
    register_class()?;
    let gpu = Gpu::new()?;
    let (Some(wall), Some(art)) = (
        wallpaper::full(&folder.join("wall.png"), 4096),
        wallpaper::full(&folder.join("art.png"), 640),
    ) else {
        anyhow::bail!("wall.png and art.png are needed");
    };
    let widget = |color: &str, at: [f32; 4], tilt: f32| norbanner_config::Widget {
        kind: "music".into(),
        style: "drip".into(),
        color: color.into(),
        x: at[0] / 1920.0,
        y: at[1] / 1080.0,
        width: at[2],
        height: at[3],
        tilt,
        ..Default::default()
    };
    let placed = [
        widget("#7a45ff", [1180.0, 60.0, 500.0, 900.0], -22.0),
        widget("#7a45ff", [640.0, 60.0, 400.0, 720.0], 0.0),
        widget("primary", [330.0, 60.0, 240.0, 380.0], 0.0),
        widget("#ff7a1a", [80.0, 480.0, 300.0, 540.0], 0.0),
    ];
    let mut track = crate::media::Track::default();
    track.title = "SAN MIGUEL".into();
    track.artist = "Farruko".into();
    track.playing = true;
    (track.previous, track.toggle, track.next) = (true, true, true);
    track.shuffle = Some(false);
    track.repeat = Some(crate::media::Repeat::All);
    track.timeline = crate::media::Timeline::starting(Duration::from_secs(149), 1.0);
    track.artwork = Some(Arc::new(art));
    let mut config = norbanner_config::Config::default();
    config.desktop.wallpaper = true;
    let palette = Theme::from_source(0x0020_80e0, true, Variant::Fidelity).palette;
    let light = Theme::from_source(0x0020_80e0, false, Variant::Fidelity).palette;
    let mut state = SystemState {
        clock: Clock::now(),
        wallpaper: Some((1, Arc::new(wall))),
        media: Some(track),
        ..Default::default()
    };
    let (w, h) = (1920, 1080);
    let rect = RECT {
        left: -20_000,
        top: 0,
        right: -20_000 + w,
        bottom: h,
    };
    let mut screen = Screen::new(&gpu, 1, rect, 1.0)?;
    let tokens = Tokens::for_scale(&config, 1.0);
    // `NORBANNER_PREVIEW_COST=1` only measures: the processor time of a frame.
    let cost = std::env::var("NORBANNER_PREVIEW_COST").is_ok();
    let many = (0..if cost { 400 } else { 0 }).map(|k| ("cost", 7.0 + k as f32 / 30.0, 1));
    let mut counted = None;
    let is_play = |kind: &crate::ui::HitKind| {
        use crate::{actions::Action, ui::HitKind};
        matches!(
            kind,
            HitKind::Click(Action::Media(crate::media::Control::PlayPause))
        )
    };
    for (name, clock, shown) in [
        ("first", 2.9, 4),
        ("a", 3.0, 4),
        ("b", 3.9, 4),
        ("c", 4.45, 4),
        ("d", 6.2, 4),
        ("one", 6.3, 1),
        ("one", 6.4, 1),
        ("one", 6.5, 1),
        ("none", 6.6, 0),
        ("none", 6.7, 0),
        ("none", 6.8, 0),
    ]
    .into_iter()
    .filter(|_| !cost)
    .chain(many)
    {
        if cost && counted.is_none() && clock > 9.0 {
            counted = Some((crate::pace::cpu_time(), Instant::now(), clock));
        }
        let begun = Instant::now();
        state.drip.clock = clock;
        let mut hits = Vec::new();
        let took = gpu.timed(|| {
            let _ = gpu.frame_clear(&mut screen.surface, 96.0, |p| {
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
                    palettes: (palette, light, true),
                };
                let bounds = Rect::new(0.0, 0.0, w as f32, h as f32);
                widgets::draw(
                    &mut ui,
                    bounds,
                    &placed[placed.len() - shown..],
                    widgets::DeskView::default(),
                    extras,
                );
            });
        });
        if cost {
            continue;
        }
        // Each card's ring pauses: nothing else takes the click at its centre.
        let rings: Vec<Rect> = hits
            .iter()
            .filter(|h| is_play(&h.kind))
            .map(|h| h.rect)
            .collect();
        assert_eq!(rings.len(), shown, "a play button on each card");
        for ring in rings {
            let (x, y) = ring.center();
            let top = hits.iter().rev().find(|h| h.rect.contains(x, y));
            assert!(top.is_some_and(|h| is_play(&h.kind)), "covered: {ring:?}");
            println!("drip-{name}: play at {ring:?}");
        }
        println!(
            "drip-{name}: graphics card {took:.2} ms, in all {} ms",
            begun.elapsed().as_millis()
        );
        // The frame drawn is the other buffer now.
        gpu.frame_parts(&mut screen.surface, 96.0, &[], |_| {})?;
        std::fs::write(
            folder.join(format!("drip-{name}.bgra")),
            &screen.surface.pixels(&gpu)?.bgra,
        )?;
    }
    if let Some((from, at, clock)) = counted {
        let frames = (7.0 + 400.0 / 30.0 - clock) * 30.0;
        println!(
            "cost: {:.2} ms of processor, {:.2} ms in all, each frame",
            (crate::pace::cpu_time() - from).as_secs_f32() * 1000.0 / frames,
            at.elapsed().as_secs_f32() * 1000.0 / frames
        );
    }
    Ok(())
}

/// The control centre beside the user's picture on the bar's four sides, dark
/// and light, with and without liquid glass, and on a short screen: written
/// as `cc-*.bgra` with their size in the name.
#[test]
#[ignore = "writes pictures; needs a GPU and NORBANNER_PREVIEW"]
fn control_centre() -> Result<()> {
    use norbanner_config::Side;
    let Ok(folder) = std::env::var("NORBANNER_PREVIEW") else {
        return Ok(());
    };
    let folder = PathBuf::from(folder);
    // SAFETY: COM for this test thread.
    let _ = unsafe {
        windows::Win32::System::Com::CoInitializeEx(
            None,
            windows::Win32::System::Com::COINIT_MULTITHREADED,
        )
    };
    register_class()?;
    let gpu = Gpu::new()?;
    let mut config = norbanner_config::Config::default();
    config.bar.centered = true;
    config.appearance.neon_frame = false;
    let (Some(wall), Some(back)) = (
        wallpaper::full(&folder.join("wall.png"), 4096),
        wallpaper::full(&folder.join("back.png"), 4096),
    ) else {
        anyhow::bail!("wall.png and back.png are needed");
    };
    let cover = wallpaper::thumbnail(&folder.join("wall.png"), 128).map(Arc::new);
    let mut song = crate::media::Track::default();
    song.title = "Rain Over Me".into();
    song.artist = "Pitbull, Marc Anthony".into();
    (song.playing, song.toggle) = (true, true);
    (song.previous, song.next) = (true, true);
    song.artwork = cover.clone();
    let monitor = 1;
    let mut state = SystemState {
        clock: Clock::now(),
        user_name: "Norbanner".into(),
        avatar: cover,
        wallpaper: Some((1, Arc::new(wall))),
        network: Some(norbanner_shell::status::Network::Wifi {
            bars: 4,
            has_internet: true,
        }),
        volume: Some(norbanner_shell::status::Volume {
            level: 3,
            percent: 62,
            muted: false,
        }),
        bluetooth: Some(true),
        battery: Some(norbanner_shell::system::Battery {
            percent: 79,
            charging: false,
            saver: false,
        }),
        media: Some(song),
        cover_color: Some(norbanner_theme::Color::rgba(0.9, 0.4, 0.2, 1.0)),
        ..Default::default()
    };
    state.brightness.insert(monitor, 0.35);
    state.wifi.report = Some(norbanner_shell::wifi::Report {
        adapter: true,
        on: true,
        location: true,
        networks: vec![norbanner_shell::wifi::Network {
            ssid: "Wi-Fi casa".into(),
            bars: 4,
            connected: true,
            saved: true,
            secured: true,
        }],
    });
    let counting = crate::state::Countdown {
        ends: Instant::now() + Duration::from_secs(5 + 872),
        total: Duration::from_secs(900),
    };
    for (name, side, dark, glass, timer, (w, h)) in [
        ("bottom", Side::Bottom, true, true, false, (1600, 900)),
        ("top", Side::Top, false, true, true, (1600, 900)),
        ("left", Side::Left, true, false, true, (1600, 900)),
        ("right", Side::Right, false, false, false, (1600, 900)),
        ("short", Side::Bottom, true, true, true, (1024, 500)),
        ("left-glass", Side::Left, true, true, false, (1600, 900)),
    ] {
        config.theme.mode = if dark { Mode::Dark } else { Mode::Light };
        config.theme.liquid_glass = glass;
        config.theme.glass_frame = "pane".into();
        config.bar.side = side;
        state.timer = timer.then_some(counting);
        state.timer_done = (!timer).then_some((Instant::now(), 15));
        let (seed, variant) = if name == "white-theme" {
            (0x00ff_ffff, Variant::Monochrome)
        } else {
            (0x0030_60d0, Variant::Fidelity)
        };
        let mut palette = Theme::from_source(seed, dark, variant).palette;
        if glass {
            palette = palette.liquid(dark);
        }
        let rect = RECT {
            left: -20_000,
            top: 0,
            right: -20_000 + w,
            bottom: h,
        };
        let mut screen = Screen::new(&gpu, monitor, rect, 1.0)?;
        // As the main screen, which has the notices.
        (screen.rect.left, screen.rect.right) = (0, w);
        screen.session.set(true, 0.0, Instant::now());
        let tokens = Tokens::for_scale(&config, 1.0);
        for _ in 0..4 {
            screen.behind = gpu.picture(&back, back.width, back.height);
            screen.draw(
                &gpu,
                &config,
                &tokens,
                &palette,
                &state,
                &LauncherState::default(),
                &SessionState::default(),
                Instant::now() + Duration::from_secs(5),
            )?;
        }
        let image = screen.surface.pixels(&gpu)?;
        std::fs::write(folder.join(format!("cc-{name}-{w}x{h}.bgra")), &image.bgra)?;
    }
    Ok(())
}

/// The desktop as its layer draws it, with folders and, when `NORBANNER_LIVE`
/// names a GIF or a video, that playing behind everything: written as
/// `desktop.bgra`.
#[test]
#[ignore = "writes a picture; needs a GPU and NORBANNER_PREVIEW"]
fn desktop() -> Result<()> {
    use crate::modules::widgets::{self, DeskIcon};
    let Ok(folder) = std::env::var("NORBANNER_PREVIEW") else {
        return Ok(());
    };
    let folder = PathBuf::from(folder);
    // SAFETY: COM for this test thread.
    let _ = unsafe {
        windows::Win32::System::Com::CoInitializeEx(
            None,
            windows::Win32::System::Com::COINIT_APARTMENTTHREADED,
        )
    };
    register_class()?;
    let gpu = Gpu::new()?;
    let (mut config, _) = norbanner_config::load_or_default(&norbanner_config::default_path());
    config.desktop.wallpaper = true;
    config.desktop.icon_size = "large".into();
    let Some(wall) = wallpaper::full(&folder.join("wall.png"), 4096) else {
        anyhow::bail!("wall.png is needed");
    };
    let (w, h) = (wall.width as i32, wall.height as i32);
    let mut live = std::env::var("NORBANNER_LIVE")
        .ok()
        .and_then(|path| crate::live_wallpaper::Live::open(&path, w as u32, &gpu));
    if let Some(live) = &mut live {
        let began = Instant::now();
        while !live.shown() && began.elapsed() < Duration::from_secs(5) {
            live.advance(&gpu, Instant::now());
            std::thread::sleep(Duration::from_millis(10));
        }
    }
    let mut blurred = crate::backdrop::shrink(&wall, 360);
    crate::backdrop::blur(&mut blurred, 12);
    let source = norbanner_theme::source_from_pixels(&wallpaper::pixels_of(&wall)).unwrap_or(0);
    let state = SystemState {
        clock: Clock::now(),
        wallpaper: Some((1, Arc::new(wall))),
        backdrop: Some((1, Arc::new(blurred))),
        live: live
            .as_ref()
            .is_some_and(crate::live_wallpaper::Live::shown),
        ..Default::default()
    };
    let palette = Theme::from_source(source, true, Variant::Fidelity).palette;
    let rect = RECT {
        left: -20_000,
        top: 0,
        right: -20_000 + w,
        bottom: h,
    };
    let mut screen = Screen::new(&gpu, 1, rect, 1.0)?;
    let tokens = Tokens::for_scale(&config, 1.0);
    let icons: Vec<DeskIcon> = (0..6)
        .map(|n| DeskIcon {
            id: format!("c:\\folder-{n}"),
            name: format!("Carpeta {n}"),
            rect: Rect::new(
                900.0 + n as f32 * 120.0,
                120.0 + n as f32 * 90.0,
                110.0,
                120.0,
            ),
            folder: true,
            selected: false,
        })
        .collect();
    let mut hits = Vec::new();
    let bounds = Rect::new(0.0, 0.0, w as f32, h as f32);
    gpu.frame_clear(&mut screen.surface, 96.0, |p| {
        if let Some(live) = &live {
            live.paint(p, bounds);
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
        let extras = widgets::DeskExtras {
            icons: &icons,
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
        };
        widgets::draw(
            &mut ui,
            bounds,
            &config.desktop.widgets,
            widgets::DeskView::default(),
            extras,
        );
    })?;
    gpu.frame_parts(&mut screen.surface, 96.0, &[], |_| {})?;
    std::fs::write(
        folder.join("desktop.bgra"),
        &screen.surface.pixels(&gpu)?.bgra,
    )?;
    Ok(())
}

/// Star Play at a few moments: arriving, counting down (YES), with NO
/// chosen, and going in as a television switched off: written as
/// `star-*.bgra`, 1920×1080.
#[test]
#[ignore = "writes pictures; needs a GPU and NORBANNER_PREVIEW"]
fn star_play() -> Result<()> {
    use crate::modules::overlay::{self, Overlay};
    let Ok(folder) = std::env::var("NORBANNER_PREVIEW") else {
        return Ok(());
    };
    let folder = PathBuf::from(folder);
    // SAFETY: COM for this test thread.
    let _ = unsafe {
        windows::Win32::System::Com::CoInitializeEx(
            None,
            windows::Win32::System::Com::COINIT_MULTITHREADED,
        )
    };
    register_class()?;
    let gpu = Gpu::new()?;
    let (config, _) = norbanner_config::load_or_default(&norbanner_config::default_path());
    let palette = Theme::from_source(0x00e0_4060, true, Variant::Fidelity).palette;
    let state = SystemState::default();
    let (w, h) = (1920, 1080);
    let now = Instant::now();
    let ago = |seconds: f32| {
        now.checked_sub(Duration::from_secs_f32(seconds))
            .unwrap_or(now)
    };
    let mut shots = vec![
        (
            "star-arriving".to_string(),
            Overlay::StarPlay {
                start: ago(0.7),
                pressed: None,
                no: false,
            },
        ),
        (
            "star-yes".to_string(),
            Overlay::StarPlay {
                start: ago(2.3),
                pressed: None,
                no: false,
            },
        ),
        (
            "star-no".to_string(),
            Overlay::StarPlay {
                start: ago(2.3),
                pressed: None,
                no: true,
            },
        ),
    ];
    // Going in, as a television switched off.
    for e in [0.1f32, 0.2, 0.27, 0.36, 0.45, 0.55, 0.65, 0.78] {
        shots.push((
            format!("star-off-{:03}", (e * 1000.0).round() as u32),
            Overlay::StarPlay {
                start: ago(3.0),
                pressed: Some(ago(e)),
                no: false,
            },
        ));
    }
    for (name, welcome) in shots {
        let rect = RECT {
            left: -20_000,
            top: 0,
            right: -20_000 + w,
            bottom: h,
        };
        let mut screen = Screen::new(&gpu, 1, rect, 1.0)?;
        let tokens = Tokens::for_scale(&config, 1.0);
        let mut hits = Vec::new();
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
                now,
                layer: palette.surface_container,
            };
            overlay::draw(
                &mut ui,
                Rect::new(0.0, 0.0, w as f32, h as f32),
                welcome,
                now,
            );
        })?;
        // The frame drawn is the other buffer now.
        gpu.frame_parts(&mut screen.surface, 96.0, &[], |_| {})?;
        std::fs::write(
            folder.join(format!("{name}.bgra")),
            &screen.surface.pixels(&gpu)?.bgra,
        )?;
    }
    Ok(())
}

/// Text widgets in every style, and the editor on one, over `wall.png`:
/// written as `text.bgra` and `text-edit.bgra`, 1366×768.
#[test]
#[ignore = "writes pictures; needs a GPU and NORBANNER_PREVIEW"]
fn text_widgets() -> Result<()> {
    use crate::modules::widgets;
    let Ok(folder) = std::env::var("NORBANNER_PREVIEW") else {
        return Ok(());
    };
    let folder = PathBuf::from(folder);
    // SAFETY: COM for this test thread.
    let _ = unsafe {
        windows::Win32::System::Com::CoInitializeEx(
            None,
            windows::Win32::System::Com::COINIT_MULTITHREADED,
        )
    };
    register_class()?;
    let gpu = Gpu::new()?;
    let Some(wall) = wallpaper::full(&folder.join("wall.png"), 1920) else {
        anyhow::bail!("wall.png is needed");
    };
    let state = SystemState {
        wallpaper: Some((1, Arc::new(wall))),
        ..Default::default()
    };
    let mut config = norbanner_config::Config::default();
    config.desktop.wallpaper = true;
    let palette = Theme::from_source(0x00e0_4060, true, Variant::Fidelity).palette;
    let text =
        |style: &str, words: &str, [x, y, width, height]: [f32; 4]| norbanner_config::Widget {
            kind: "text".into(),
            style: style.into(),
            text: words.into(),
            background: "none".into(),
            x: x / 1366.0,
            y: y / 768.0,
            width,
            height,
            ..Default::default()
        };
    let list = [
        norbanner_config::Widget {
            color: "#ff3d81".into(),
            color2: "#38b6ff".into(),
            ..text("duotone", "Hola mundo", [80.0, 40.0, 620.0, 150.0])
        },
        text(
            "plain",
            "Un texto grande\nen dos líneas",
            [80.0, 210.0, 420.0, 170.0],
        ),
        text("neon", "Neón", [80.0, 400.0, 300.0, 130.0]),
        text("outline", "Contorno", [400.0, 400.0, 340.0, 130.0]),
        text("liquid", "Vidrio", [80.0, 550.0, 340.0, 150.0]),
        norbanner_config::Widget {
            font: "Georgia".into(),
            background: "glass".into(),
            tilt: 26.0,
            ..text("duotone", "Con tarjeta", [460.0, 560.0, 300.0, 100.0])
        },
        text("plain", "pequeño", [540.0, 260.0, 80.0, 32.0]),
        text("plain", "", [540.0, 310.0, 200.0, 60.0]),
    ];
    let editor = widgets::DeskView {
        editing: true,
        focus: Some(0),
        note: Some(0),
        caret: true,
        ..Default::default()
    };
    let (w, h) = (1366, 768);
    for (name, view) in [
        ("text", widgets::DeskView::default()),
        ("text-edit", editor),
    ] {
        let rect = RECT {
            left: -20_000,
            top: 0,
            right: -20_000 + w,
            bottom: h,
        };
        let mut screen = Screen::new(&gpu, 1, rect, 1.0)?;
        let tokens = Tokens::for_scale(&config, 1.0);
        let mut hits = Vec::new();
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
                palettes: (palette, palette, true),
            };
            let bounds = Rect::new(0.0, 0.0, w as f32, h as f32);
            widgets::draw(&mut ui, bounds, &list, view, extras);
        })?;
        // The frame drawn is the other buffer now.
        gpu.frame_parts(&mut screen.surface, 96.0, &[], |_| {})?;
        std::fs::write(
            folder.join(format!("{name}.bgra")),
            &screen.surface.pixels(&gpu)?.bgra,
        )?;
    }
    Ok(())
}

/// The sliders over a full-screen app, alone on a clear screen and gone when
/// done (`over-*.bgra`), and the neon frame in a colour of the user's with no
/// music (`neon-*.bgra`), 1920×1080.
#[test]
#[ignore = "writes pictures; needs a GPU and NORBANNER_PREVIEW"]
fn sliders_over_full_screen_and_own_neon() -> Result<()> {
    let Ok(folder) = std::env::var("NORBANNER_PREVIEW") else {
        return Ok(());
    };
    let folder = PathBuf::from(folder);
    register_class()?;
    let gpu = Gpu::new()?;
    let (w, h) = (1920, 1080);
    let rect = RECT {
        left: -20_000,
        top: 0,
        right: -20_000 + w,
        bottom: h,
    };
    let monitor = 1;
    let mut state = SystemState {
        clock: Clock::now(),
        volume: Some(norbanner_shell::status::Volume {
            level: 3,
            percent: 62,
            muted: false,
        }),
        ..Default::default()
    };
    state.brightness.insert(monitor, 0.35);
    let (launcher, session) = (LauncherState::default(), SessionState::default());
    for (name, glass) in [("plain", false), ("glass", true)] {
        let mut config = norbanner_config::Config::default();
        config.theme.liquid_glass = glass;
        config.appearance.neon_color = "#ff2bd6".into();
        config.appearance.anim_scale = 0.0;
        let mut palette = Theme::from_source(0x0030_60d0, true, Variant::Fidelity).palette;
        if glass {
            palette = palette.liquid(true);
        }
        let tokens = Tokens::for_scale(&config, 1.0);
        let mut screen = Screen::new(&gpu, monitor, rect, 1.0)?;
        let draw = |screen: &mut Screen| {
            screen.dirty = true;
            let now = Instant::now();
            screen.draw(
                &gpu, &config, &tokens, &palette, &state, &launcher, &session, now,
            )
        };
        for _ in 0..3 {
            draw(&mut screen)?;
        }
        let image = screen.surface.pixels(&gpu)?;
        std::fs::write(folder.join(format!("neon-{name}.bgra")), &image.bgra)?;

        // A full-screen app comes in front: nothing of the shell is up.
        screen.set_fullscreen(true, 0.0, Instant::now());
        assert!(screen.lingers(&state, Instant::now()));
        draw(&mut screen)?;
        assert!(screen.hidden && !screen.lingers(&state, Instant::now()));
        // The volume changes.
        screen.osd.set(true, 0.0, Instant::now());
        for _ in 0..3 {
            draw(&mut screen)?;
        }
        assert!(!screen.hidden);
        let image = screen.surface.pixels(&gpu)?;
        std::fs::write(folder.join(format!("over-{name}.bgra")), &image.bgra)?;
        let open = screen.placements.osd_open;
        // Its shadow and the round joints reach a little further.
        let near = open.inset(-60.0);
        let lit = |inside: bool| {
            image
                .bgra
                .as_chunks::<4>()
                .0
                .iter()
                .enumerate()
                .filter(|(i, px)| {
                    let (x, y) = ((i % w as usize) as f32, (i / w as usize) as f32);
                    px[3] > 2 && near.contains(x, y) == inside
                })
                .count()
        };
        assert!(lit(true) > 5_000, "the sliders do not show");
        assert_eq!(lit(false), 0, "something else shows over the app");
        // The pointer stays the app's.
        let (x, y) = open.center();
        assert!(!screen.owns(x, y) && screen.transparent);
        // And away.
        screen.osd.set(false, 0.0, Instant::now());
        assert!(screen.lingers(&state, Instant::now()));
        draw(&mut screen)?;
        assert!(screen.hidden);
    }
    Ok(())
}

/// The bar's looks without a frame, on the four edges: nothing shows but the
/// bar's own panes and the panels, and only they take the mouse.
#[test]
#[ignore = "writes pictures; needs a GPU and NORBANNER_PREVIEW"]
fn bars_without_a_frame() -> Result<()> {
    use norbanner_config::Bar;
    let Ok(folder) = std::env::var("NORBANNER_PREVIEW") else {
        return Ok(());
    };
    let folder = PathBuf::from(folder);
    // SAFETY: COM for this test thread.
    let _ = unsafe {
        windows::Win32::System::Com::CoInitializeEx(
            None,
            windows::Win32::System::Com::COINIT_APARTMENTTHREADED,
        )
    };
    register_class()?;
    let gpu = Gpu::new()?;
    let (w, h) = (1920, 1080);
    let rect = RECT {
        left: -20_000,
        top: 0,
        right: -20_000 + w,
        bottom: h,
    };
    let (saved, _) = norbanner_config::load_or_default(&norbanner_config::default_path());
    let monitor = 1;
    let apps = norbanner_shell::apps::list();
    let ids: Vec<String> = apps.iter().take(8).map(|a| a.id.clone()).collect();
    let mut state = SystemState {
        clock: Clock::now(),
        apps: Arc::new(apps),
        network: Some(norbanner_shell::status::network()),
        wallpaper: wallpaper::full(&folder.join("wall.png"), 4096).map(|w| (1, Arc::new(w))),
        volume: Some(norbanner_shell::status::Volume {
            level: 3,
            percent: 62,
            muted: false,
        }),
        active: Some(ActiveWindow {
            hwnd: 3,
            title: "Norbanner".into(),
            app_id: String::new(),
        }),
        ..Default::default()
    };
    state.battery = Some(norbanner_shell::system::Battery {
        percent: 79,
        charging: false,
        saver: false,
    });
    let mut song = crate::media::Track::default();
    song.title = "Rain Over Me".into();
    song.artist = "Pitbull".into();
    song.playing = true;
    state.media = Some(song);
    state.weather.report = Some(crate::weather::Report {
        location: "Bogota".into(),
        temperature: 19.0,
        is_day: true,
        code: 2,
        feels_like: 18.0,
        humidity: 70,
        wind_kmh: 9.0,
        rain_chance: 40,
        sunrise: "06:00".into(),
        sunset: "18:00".into(),
        hourly: Vec::new(),
        forecast: Vec::new(),
    });
    state.icons.start(HWND::default());
    let windows: [&[isize]; 5] = [&[1], &[], &[3], &[4, 5], &[]];
    state.desktop_apps = vec![
        ids.iter()
            .zip(windows.iter().cycle())
            .map(|(id, windows)| crate::state::DesktopApp {
                app_id: id.clone(),
                windows: windows.to_vec(),
                ..Default::default()
            })
            .collect(),
    ];
    let (launcher, session) = (LauncherState::default(), SessionState::default());
    let sides = [
        ("bottom", Side::Bottom),
        ("top", Side::Top),
        ("left", Side::Left),
        ("right", Side::Right),
    ];
    let mut first = true;
    for style in Bar::FRAMELESS {
        for (name, side) in sides {
            for view in ["dark", "light", "liquid", "panel", "centred"] {
                if ["light", "liquid"].contains(&view) && side != Side::Bottom {
                    continue;
                }
                let mut config = norbanner_config::Config::default();
                config.bar.style = style.into();
                config.bar.side = side;
                config.bar.logo.clone_from(&saved.bar.logo);
                config.bar.centered = view == "centred";
                config.appearance.anim_scale = 0.0;
                // The lit edge has no frame to be on.
                config.appearance.neon_frame = true;
                config.appearance.neon_color = "#ff2bd6".into();
                for entry in config
                    .bar
                    .entries
                    .iter_mut()
                    .chain(&mut config.bar.status_icons)
                {
                    entry.enabled |= ["weather", "audio", "network"].contains(&entry.id.as_str());
                }
                let mut palette =
                    Theme::from_source(0x0030_60d0, view != "light", Variant::Fidelity).palette;
                config.theme.liquid_glass = view == "liquid";
                if view == "liquid" {
                    palette = palette.liquid(true);
                }
                let tokens = Tokens::for_scale(&config, 1.0);
                let mut screen = Screen::new(&gpu, monitor, rect, 1.0)?;
                if view == "panel" {
                    screen.session.set(true, 0.0, Instant::now());
                }
                for _ in 0..if first { 25 } else { 4 } {
                    state.icons.receive();
                    screen.dirty = true;
                    screen.draw(
                        &gpu,
                        &config,
                        &tokens,
                        &palette,
                        &state,
                        &launcher,
                        &session,
                        Instant::now(),
                    )?;
                    if first {
                        std::thread::sleep(Duration::from_millis(60));
                    }
                }
                first = false;
                let image = screen.surface.pixels(&gpu)?;
                let what = format!("{style}-{name}-{view}");
                std::fs::write(folder.join(format!("bar-{what}.bgra")), &image.bgra)?;
                let depth = screen.placements.bar_width;
                let blob = screen.placements.session.blob.map(|b| b.rect.inset(-90.0));
                let stray = image
                    .bgra
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .enumerate()
                    .filter(|(i, px)| {
                        let (x, y) = ((i % w as usize) as f32, (i / w as usize) as f32);
                        px[3] > 0
                            && screen.placements.inner.contains(x, y)
                            && blob.is_none_or(|b| !b.contains(x, y))
                    })
                    .count();
                assert_eq!(stray, 0, "{what}: something shows away from the bar");
                assert!((40.0..90.0).contains(&depth), "{what}: {depth}");
                // The far corners and the middle are the desktop's.
                for (x, y) in [(1.0, 1.0), (1918.0, 1.0), (1.0, 1078.0), (960.0, 540.0)] {
                    assert!(!screen.owns(x, y), "{what}: takes the mouse at {x}, {y}");
                }
                let logo = screen.bar_state.logo.map(|r| r.center());
                assert!(logo.is_some_and(|(x, y)| screen.owns(x, y)), "{what}");
                // At the very start, unless the user has it centred.
                let at = logo.map_or(0.0, |(x, y)| match side {
                    Side::Left | Side::Right => y,
                    Side::Top | Side::Bottom => x,
                });
                assert_eq!(at < 60.0, view != "centred", "{what}: logo at {at}");
            }
        }
    }
    Ok(())
}

/// The bubbles of an app and of a folder come out centred on their tile, on
/// every side and with every look of the bar.
#[test]
#[ignore = "writes pictures; needs a GPU and NORBANNER_PREVIEW"]
fn bubbles_centred_on_their_tile() -> Result<()> {
    let Ok(folder) = std::env::var("NORBANNER_PREVIEW") else {
        return Ok(());
    };
    let folder = PathBuf::from(folder);
    // SAFETY: COM for this test thread.
    let _ = unsafe {
        windows::Win32::System::Com::CoInitializeEx(
            None,
            windows::Win32::System::Com::COINIT_APARTMENTTHREADED,
        )
    };
    register_class()?;
    let gpu = Gpu::new()?;
    let rect = RECT {
        left: -20_000,
        top: 0,
        right: -20_000 + 1920,
        bottom: 1080,
    };
    let apps = norbanner_shell::apps::list();
    let ids: Vec<String> = apps.iter().take(8).map(|a| a.id.clone()).collect();
    let mut state = SystemState {
        clock: Clock::now(),
        apps: Arc::new(apps),
        ..Default::default()
    };
    state.icons.start(HWND::default());
    state.desktop_apps = vec![
        ids.iter()
            .enumerate()
            .map(|(i, id)| crate::state::DesktopApp {
                app_id: id.clone(),
                windows: vec![i as isize + 1],
                ..Default::default()
            })
            .collect(),
    ];
    let (launcher, session) = (LauncherState::default(), SessionState::default());
    let palette = Theme::from_source(0x0030_60d0, true, Variant::Fidelity).palette;
    for style in ["frame", "islands", "glass", "float", "dock"] {
        for (name, side) in [
            ("bottom", Side::Bottom),
            ("top", Side::Top),
            ("left", Side::Left),
            ("right", Side::Right),
        ] {
            let mut config = norbanner_config::Config::default();
            config.bar.style = style.into();
            config.bar.side = side;
            config.appearance.anim_scale = 0.0;
            config.bar.folders = vec![norbanner_config::BarFolder {
                name: "Apps".into(),
                apps: ids.iter().take(4).cloned().collect(),
            }];
            let tokens = Tokens::for_scale(&config, 1.0);
            let mut screen = Screen::new(&gpu, 1, rect, 1.0)?;
            let upright = matches!(side, Side::Left | Side::Right);
            let middle = |r: Rect| if upright { r.center().1 } else { r.center().0 };
            for view in ["none", "app", "folder"] {
                screen.windows.set(view == "app", 0.0, Instant::now());
                screen.folder.set(view == "folder", 0.0, Instant::now());
                let mut tile = None;
                if view == "app" {
                    let tiles = &screen.bar_state.app_tiles;
                    let found = tiles.get(tiles.len() / 2).cloned();
                    tile = found.as_ref().map(|(r, _)| *r);
                    screen.window_app = found;
                } else if view == "folder" {
                    let found = screen.bar_state.folder_tiles.first().copied();
                    tile = found.map(|(r, _)| r);
                    screen.bar_state.folder_open = found.map(|(_, k)| k);
                }
                for _ in 0..6 {
                    state.icons.receive();
                    screen.dirty = true;
                    screen.draw(
                        &gpu,
                        &config,
                        &tokens,
                        &palette,
                        &state,
                        &launcher,
                        &session,
                        Instant::now(),
                    )?;
                    std::thread::sleep(Duration::from_millis(15));
                }
                if view == "none" {
                    continue;
                }
                let what = format!("{style}-{name}-{view}");
                let p = &screen.placements;
                let bubble = if view == "app" { &p.windows } else { &p.folder }.content;
                let tile = tile.unwrap_or_else(|| panic!("{what}: no tile"));
                let off = middle(bubble) - middle(tile);
                println!("{what}: tile {:.1}, off {off:.1}", middle(tile));
                assert!(off.abs() < 1.0, "{what}: {off} off its tile");
                let image = screen.surface.pixels(&gpu)?;
                std::fs::write(folder.join(format!("bubble-{what}.bgra")), &image.bgra)?;
            }
        }
    }
    Ok(())
}

/// The notification centre: with a few notices, none, and more than fit.
#[test]
#[ignore = "writes pictures; needs a GPU and NORBANNER_PREVIEW"]
fn notification_centre() -> Result<()> {
    use crate::inbox::{Inbox, Kind, now};
    let Ok(folder) = std::env::var("NORBANNER_PREVIEW") else {
        return Ok(());
    };
    let folder = PathBuf::from(folder);
    register_class()?;
    crate::strings::set_language(norbanner_config::Language::Es);
    let gpu = Gpu::new()?;
    let rect = RECT {
        left: -20_000,
        top: 0,
        right: -20_000 + 1920,
        bottom: 1080,
    };
    let (launcher, session) = (LauncherState::default(), SessionState::default());
    let few = |inbox: &mut Inbox| {
        let at = now();
        inbox.push(
            Kind::Done,
            "Fondo cambiado",
            "Antes: montañas.jpg",
            at - 200_000,
        );
        inbox.push(
            Kind::Failed,
            "No se pudo poner ese fondo",
            "El video está dañado o usa un formato que Windows no puede reproducir en este equipo.",
            at - 9_000,
        );
        inbox.push(Kind::Charger, "Cargando", "45 %", at - 2_000);
        inbox.open();
        inbox.push(Kind::Timer, "Se acabó el tiempo", "15 min", at - 400);
        inbox.push(
            Kind::LowBattery,
            "Batería baja · 20 %",
            "Conecta pronto el cargador.",
            at - 70,
        );
        inbox.push(
            Kind::Update,
            "Norbanner 0.2.41",
            "Hay una versión nueva para instalar",
            at,
        );
    };
    for (name, style, side, dark) in [
        ("frame-left", "frame", Side::Left, true),
        ("islands-bottom", "islands", Side::Bottom, true),
        ("dock-top-light", "dock", Side::Top, false),
        ("empty", "float", Side::Bottom, true),
        ("many", "glass", Side::Right, true),
        ("unread", "islands", Side::Bottom, true),
    ] {
        let mut state = SystemState {
            clock: Clock::now(),
            ..Default::default()
        };
        if name != "empty" {
            few(&mut state.inbox);
        }
        if name == "many" {
            for n in 0..9 {
                state
                    .inbox
                    .push(Kind::Info, &format!("Aviso {n}"), "", now());
            }
        }
        let open = name != "unread";
        if open {
            state.inbox.open();
        }
        let mut config = norbanner_config::Config::default();
        config.bar.style = style.into();
        config.bar.side = side;
        config.appearance.anim_scale = 0.0;
        let palette = Theme::from_source(0x0030_60d0, dark, Variant::Fidelity).palette;
        let tokens = Tokens::for_scale(&config, 1.0);
        let mut screen = Screen::new(&gpu, 1, rect, 1.0)?;
        screen.inbox.set(open, 0.0, Instant::now());
        for _ in 0..4 {
            screen.dirty = true;
            screen.draw(
                &gpu,
                &config,
                &tokens,
                &palette,
                &state,
                &launcher,
                &session,
                Instant::now(),
            )?;
        }
        let bell = screen.bar_state.inbox.map(|r| r.center());
        let click = |(x, y): (f32, f32)| {
            let hit = screen.hit_at(x, y, |k| matches!(k, crate::ui::HitKind::Click(_)));
            hit.map(|h| h.kind.clone())
        };
        assert_eq!(
            bell.and_then(click),
            Some(crate::ui::HitKind::Click(
                crate::actions::Action::ToggleInbox
            )),
            "{name}"
        );
        let image = screen.surface.pixels(&gpu)?;
        std::fs::write(folder.join(format!("bar-inbox-{name}.bgra")), &image.bgra)?;
    }
    Ok(())
}

/// The Control Center and the Notification Center, in every appearance and
/// their main states, written as `panels-*.bgra`.
#[test]
#[ignore = "writes pictures; needs a GPU and NORBANNER_PREVIEW"]
fn corner_panels() -> Result<()> {
    use crate::{
        notifications::{NotificationAccess, NotificationItem},
        screen_recorder::{RecorderStatus, Recording},
    };
    use norbanner_shell::quick_toggles::{ToggleKind, ToggleValue};

    let Ok(folder) = std::env::var("NORBANNER_PREVIEW") else {
        return Ok(());
    };
    let folder = PathBuf::from(folder);
    // SAFETY: COM for this test thread.
    let _ = unsafe {
        windows::Win32::System::Com::CoInitializeEx(
            None,
            windows::Win32::System::Com::COINIT_MULTITHREADED,
        )
    };
    register_class()?;
    let gpu = Gpu::new()?;
    let (Some(wall), Some(back)) = (
        wallpaper::full(&folder.join("wall.png"), 4096),
        wallpaper::full(&folder.join("back.png"), 4096),
    ) else {
        anyhow::bail!("wall.png and back.png are needed");
    };
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64);
    let notice = |id, application: &str, title: &str, body: &str, ago| NotificationItem {
        app_id: String::new(),
        id,
        application: application.into(),
        title: title.into(),
        body: body.into(),
        created_unix_seconds: now - ago,
    };
    let wall = Arc::new(wall);
    let filled = || {
        let mut full = SystemState {
            clock: Clock::now(),
            wallpaper: Some((1, wall.clone())),
            ..Default::default()
        };
        full.keep_awake.prevent_sleep = true;
        for (kind, value) in [
            (ToggleKind::Wifi, ToggleValue::State { on: true }),
            (ToggleKind::Bluetooth, ToggleValue::State { on: false }),
            (ToggleKind::Microphone, ToggleValue::Unavailable),
            (ToggleKind::Focus, ToggleValue::SettingsShortcut),
            (ToggleKind::WindowsSettings, ToggleValue::SettingsShortcut),
        ] {
            full.quick_toggles.refresh(kind, value);
        }
        full.recordings = Some(Ok((0..3)
            .map(|i| Recording {
                path: format!("C:/Videos/{i}.mp4").into(),
                name: format!("Norbanner-17{i}5012345678-a-rather-long-recording-name.mp4"),
                bytes: 48 << (20 + i),
                modified: now - 3600 * i64::from(i + 1),
            })
            .collect()));
        full.notifications.access = NotificationAccess::Allowed;
        full.notifications.items = vec![
            notice(
                1,
                "Google Chrome",
                "Anna Petrova — Quarterly report",
                "Hi! I attached the latest numbers, could you look before Friday? 🎉\nmail.google.com",
                20,
            ),
            notice(
                2,
                "Unigram",
                "Команда Norbanner",
                "Новая сборка готова: проверьте панель управления и уведомления на разных экранах.",
                300,
            ),
            notice(
                3,
                "Snipping Tool",
                "Screenshot copied to clipboard",
                "Automatically saved to screenshots folder.",
                4000,
            ),
            notice(
                4,
                "Windows Security",
                "A very long notification title that cannot possibly fit on one line of the panel",
                "",
                90_000,
            ),
            notice(
                5,
                "Microsoft Edge",
                "Download finished",
                "installer.exe",
                100_000,
            ),
            notice(6, "System", "Updates are available", "", 200_000),
            notice(7, "Unigram", "Anna", "See you tomorrow", 400),
            notice(8, "Unigram", "Ivan", "The file is ready", 500),
        ];
        full
    };
    let full = filled();
    let mut recording = filled();
    recording.notifications.expanded = vec!["Unigram".into()];
    recording.recorder.status = RecorderStatus::Recording;
    recording.recorder.elapsed = Duration::from_secs(83);
    let mut bare = filled();
    bare.recordings = Some(Ok(Vec::new()));
    bare.notifications.items.clear();
    let mut denied = filled();
    denied.recorder.status = RecorderStatus::Failed;
    denied.recorder.error = Some("the capture source went away unexpectedly".into());
    denied.recordings = None;
    denied.notifications.access = NotificationAccess::Denied;
    denied.quick_toggles.begin(ToggleKind::Wifi);

    // Name, appearance, corner, dark, glass, state, screen size.
    type Case<'a> = (
        &'a str,
        &'a str,
        &'a str,
        bool,
        bool,
        &'a SystemState,
        (i32, i32),
    );
    let cases: [Case<'_>; 12] = [
        (
            "liquid-light",
            "theme",
            "bottomRight",
            true,
            true,
            &full,
            (1536, 864),
        ),
        (
            "glassDark",
            "glassDark",
            "bottomLeft",
            true,
            false,
            &recording,
            (1536, 864),
        ),
        (
            "glassLight",
            "glassLight",
            "topRight",
            false,
            true,
            &full,
            (1536, 864),
        ),
        ("white", "white", "topLeft", true, false, &full, (1536, 864)),
        (
            "neon",
            "neon",
            "bottomRight",
            true,
            false,
            &recording,
            (1536, 864),
        ),
        (
            "theme-dark",
            "theme",
            "bottomRight",
            true,
            false,
            &full,
            (1536, 864),
        ),
        (
            "theme-light",
            "theme",
            "bottomRight",
            false,
            true,
            &bare,
            (1536, 864),
        ),
        // A custom white theme with dark monochrome ink.
        (
            "white-theme",
            "theme",
            "bottomRight",
            false,
            false,
            &full,
            (1536, 864),
        ),
        (
            "states",
            "theme",
            "bottomRight",
            true,
            false,
            &denied,
            (1536, 864),
        ),
        (
            "720p",
            "theme",
            "bottomRight",
            true,
            false,
            &full,
            (1280, 720),
        ),
        (
            "small",
            "glassDark",
            "bottomRight",
            true,
            false,
            &full,
            (1024, 500),
        ),
        (
            "1440p",
            "theme",
            "bottomRight",
            true,
            true,
            &recording,
            (2560, 1440),
        ),
    ];
    let each = cases
        .into_iter()
        .flat_map(|case| [(case, false), (case, true)]);
    for ((name, style, corner, dark, glass, state, (w, h)), notices) in each {
        let mut config = norbanner_config::Config::default();
        config.appearance.neon_frame = false;
        config.control_center.style = style.into();
        config.control_center.corner = corner.into();
        config.theme.mode = if dark { Mode::Dark } else { Mode::Light };
        config.theme.liquid_glass = glass;
        let mut palette = Theme::from_source(0x0030_60d0, dark, Variant::Fidelity).palette;
        if glass {
            palette = palette.liquid(dark);
        }
        let rect = RECT {
            left: -20_000,
            top: 0,
            right: -20_000 + w,
            bottom: h,
        };
        let mut screen = Screen::new(&gpu, 1, rect, 1.0)?;
        (screen.rect.left, screen.rect.right) = (0, w);
        let drawer = if notices {
            &mut screen.notifications
        } else {
            &mut screen.quick_actions
        };
        drawer.set(true, 0.0, Instant::now());
        let tokens = Tokens::for_scale(&config, 1.0);
        for _ in 0..3 {
            screen.behind = gpu.picture(&back, back.width, back.height);
            screen.draw(
                &gpu,
                &config,
                &tokens,
                &palette,
                state,
                &LauncherState::default(),
                &SessionState::default(),
                Instant::now() + Duration::from_secs(5),
            )?;
        }
        let image = screen.surface.pixels(&gpu)?;
        std::fs::write(
            folder.join(format!(
                "panels-{name}-{}-{w}x{h}.bgra",
                if notices { "notices" } else { "control" }
            )),
            &image.bgra,
        )?;
    }
    // A new notification, out of each corner the center can use, and over
    // liquid glass in the dark and the light.
    for (corner, glass, dark) in [
        ("bottomRight", false, true),
        ("topRight", false, true),
        ("bottomLeft", false, true),
        ("topLeft", false, true),
        ("bottomRight", true, true),
        ("topRight", true, false),
    ] {
        let mut config = norbanner_config::Config::default();
        config.appearance.neon_frame = false;
        config.control_center.corner = corner.into();
        config.theme.mode = if dark { Mode::Dark } else { Mode::Light };
        config.theme.liquid_glass = glass;
        let mut palette = Theme::from_source(0x0030_60d0, dark, Variant::Fidelity).palette;
        if glass {
            palette = palette.liquid(dark);
        }
        let (w, h) = (1536, 864);
        let rect = RECT {
            left: -20_000,
            top: 0,
            right: -20_000 + w,
            bottom: h,
        };
        let mut screen = Screen::new(&gpu, 1, rect, 1.0)?;
        (screen.rect.left, screen.rect.right) = (0, w);
        let mut state = filled();
        state.notice = Some(crate::modules::notice::Notice {
            action: None,
            kind: crate::modules::notice::Kind::Message,
            title: "Python | Тесты".into(),
            body: "Unigram\n🤔 Что особенного в генераторе? Ставь 👍 если знал ответ, \
                   🔥 если нет"
                .into(),
            at: Instant::now(),
            from: Some(crate::modules::notice::Source {
                app: "Unigram".into(),
                icon: String::new(),
                more: 2,
                stay: Duration::from_secs(7),
            }),
            life: crate::modules::notice::Life::default(),
        });
        // An earlier one stays under it.
        if let Some(mut before) = state.notice.clone() {
            before.title = "Anna".into();
            before.body = "Unigram\nSee you tomorrow".into();
            state.earlier = vec![before];
        }
        let tokens = Tokens::for_scale(&config, 1.0);
        for _ in 0..3 {
            screen.behind = gpu.picture(&back, back.width, back.height);
            screen.draw(
                &gpu,
                &config,
                &tokens,
                &palette,
                &state,
                &LauncherState::default(),
                &SessionState::default(),
                Instant::now() + Duration::from_secs(2),
            )?;
        }
        std::fs::write(
            folder.join(format!(
                "panels-toast-{corner}{}-{w}x{h}.bgra",
                match (glass, dark) {
                    (false, _) => "",
                    (true, true) => "-glassdark",
                    (true, false) => "-glasslight",
                }
            )),
            &screen.surface.pixels(&gpu)?.bgra,
        )?;
    }
    Ok(())
}

/// Every dashboard page on a dark and a custom white theme, written as
/// `dash-*.bgra`.
#[test]
#[ignore = "writes pictures; needs a GPU and NORBANNER_PREVIEW"]
fn dashboard_pages() -> Result<()> {
    use crate::{
        modules::dashboard::Page,
        weather::{Day, Hour, Report},
    };

    let Ok(folder) = std::env::var("NORBANNER_PREVIEW") else {
        return Ok(());
    };
    let folder = PathBuf::from(folder);
    // SAFETY: COM for this test thread.
    let _ = unsafe {
        windows::Win32::System::Com::CoInitializeEx(
            None,
            windows::Win32::System::Com::COINIT_MULTITHREADED,
        )
    };
    register_class()?;
    let gpu = Gpu::new()?;
    let (Some(wall), Some(back)) = (
        wallpaper::full(&folder.join("wall.png"), 4096),
        wallpaper::full(&folder.join("back.png"), 4096),
    ) else {
        anyhow::bail!("wall.png and back.png are needed");
    };
    let mut state = SystemState {
        clock: Clock::now(),
        wallpaper: Some((1, Arc::new(wall))),
        user_name: "Akrom".into(),
        ..Default::default()
    };
    let mut song = crate::media::Track::default();
    song.title = "Rain Over Me".into();
    song.artist = "Pitbull, Marc Anthony".into();
    song.playing = true;
    state.media = Some(song);
    let mut sampler = norbanner_shell::sysinfo::Sampler::default();
    let _ = sampler.sample();
    std::thread::sleep(Duration::from_millis(300));
    // A graph's worth of samples.
    for _ in 0..24 {
        std::thread::sleep(Duration::from_millis(80));
        state.usage = sampler.sample();
    }
    state.battery = Some(norbanner_shell::system::Battery {
        percent: 79,
        charging: true,
        saver: false,
    });
    state.weather.report = Some(Report {
        location: "Tashkent".into(),
        temperature: 7.0,
        code: 2,
        is_day: true,
        feels_like: 4.0,
        humidity: 62,
        wind_kmh: 11.0,
        rain_chance: 20,
        sunrise: "07:45".into(),
        sunset: "17:02".into(),
        hourly: (0..8)
            .map(|i| Hour {
                hour: 10 + i * 2,
                code: 2,
                temperature: 5.0 + i as f32,
            })
            .collect(),
        forecast: (0..7)
            .map(|i| Day {
                year: 2026,
                month: 12,
                day: 23 + i,
                code: [0, 2, 61, 3, 71, 1, 45][i as usize],
                high: 9.0 - i as f32,
                low: -1.0 - i as f32,
                rain_chance: 10 * i,
                wind_kmh: 8.0 + i as f32,
                sunrise: "07:45".into(),
                sunset: "17:02".into(),
                hourly: (0..24)
                    .map(|hour| Hour {
                        hour,
                        code: 2,
                        temperature: 2.0 + (hour % 12) as f32,
                    })
                    .collect(),
            })
            .collect(),
    });
    let open = |id: &str| crate::state::DesktopApp {
        app_id: id.into(),
        windows: vec![1],
        ..Default::default()
    };
    state.desktop_apps = vec![
        [
            "explorer",
            "msedge",
            "Code",
            "browser",
            "WinStore.App",
            "WindowsTerminal",
            "steam",
            "claude",
        ]
        .map(|name| open(&format!("C:\\Apps\\{name}.exe")))
        .to_vec(),
        vec![open("C:\\Apps\\Telegram.exe")],
    ];
    let place = |rect, order| crate::previews::Place {
        rect,
        aspect: 16.0 / 9.0,
        order,
    };
    state.desktop_apps[0][1].windows = vec![2];
    state.desktop_apps[1][0].windows = vec![3];
    state.places = [
        (1, place([0.05, 0.08, 0.55, 0.7], 1)),
        (2, place([0.4, 0.22, 0.56, 0.68], 0)),
        (3, place([0.2, 0.1, 0.6, 0.8], 0)),
    ]
    .into_iter()
    .collect();
    state.small_wallpaper = state
        .wallpaper
        .as_ref()
        .map(|(_, image)| (7, image.clone()));
    for dark in [true, false] {
        for page in Page::ALL {
            let mut config = norbanner_config::Config::default();
            config.appearance.neon_frame = false;
            config.dashboard.sections = Page::ALL
                .iter()
                .map(|p| format!("{p:?}").to_lowercase())
                .collect();
            config.theme.mode = if dark { Mode::Dark } else { Mode::Light };
            let (seed, variant) = if dark {
                (0x0030_60d0, Variant::Fidelity)
            } else {
                (0x00ff_ffff, Variant::Monochrome)
            };
            let palette = Theme::from_source(seed, dark, variant).palette;
            let rect = RECT {
                left: -20_000,
                top: 0,
                right: -20_000 + 1536,
                bottom: 864,
            };
            let mut screen = Screen::new(&gpu, 1, rect, 1.0)?;
            (screen.rect.left, screen.rect.right) = (0, 1536);
            screen.dashboard.set(true, 0.0, Instant::now());
            screen.dash_state.page = page;
            let tokens = Tokens::for_scale(&config, 1.0);
            for _ in 0..4 {
                screen.behind = gpu.picture(&back, back.width, back.height);
                screen.draw(
                    &gpu,
                    &config,
                    &tokens,
                    &palette,
                    &state,
                    &LauncherState::default(),
                    &SessionState::default(),
                    Instant::now() + Duration::from_secs(5),
                )?;
                std::thread::sleep(Duration::from_millis(60));
            }
            let mode = if dark { "dark" } else { "light" };
            std::fs::write(
                folder.join(format!("dash-{page:?}-{mode}-1536x864.bgra")),
                &screen.surface.pixels(&gpu)?.bgra,
            )?;
        }
    }
    Ok(())
}
