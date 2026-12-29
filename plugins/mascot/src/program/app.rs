//! Her window and her time: each tick looks around, moves her, and draws her
//! if she has to be.

use std::{
    cell::RefCell,
    collections::VecDeque,
    time::{Duration, Instant},
};

use anyhow::{Context, Result};
use norbanner_mascot::{
    Mascot, Pace, STAGE,
    poses::Pose,
    roam::{Area, Happening, Mood, Place as Around, Roamer},
    words::{About, Lang},
};
use windows::{
    Win32::{
        Foundation::{
            COLORREF, CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, HWND, LPARAM,
            LRESULT, POINT, WPARAM,
        },
        Graphics::Dwm::DwmFlush,
        System::{
            LibraryLoader::GetModuleHandleW,
            Power::{
                POWERBROADCAST_SETTING, RegisterPowerSettingNotification,
                UnregisterPowerSettingNotification,
            },
            RemoteDesktop::{
                NOTIFY_FOR_THIS_SESSION, WTSRegisterSessionNotification,
                WTSUnRegisterSessionNotification,
            },
            SystemServices::GUID_CONSOLE_DISPLAY_STATE,
            Threading::{
                CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, CreateMutexW, CreateWaitableTimerExW,
                SetWaitableTimer, TIMER_ALL_ACCESS,
            },
        },
        UI::{
            HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext},
            Input::KeyboardAndMouse::{
                GetAsyncKeyState, ReleaseCapture, SetCapture, VK_ESCAPE, VK_LBUTTON, VK_MBUTTON,
                VK_RBUTTON,
            },
            WindowsAndMessaging::{
                CreateWindowExW, DEVICE_NOTIFY_WINDOW_HANDLE, DefWindowProcW, DestroyWindow,
                DispatchMessageW, FindWindowW, GWL_EXSTYLE, GetCursorPos, GetSystemMetrics,
                HWND_TOPMOST, IDC_ARROW, IDC_HAND, LWA_ALPHA, LoadCursorW, MA_NOACTIVATE, MSG,
                MWMO_INPUTAVAILABLE, MsgWaitForMultipleObjectsEx, PBT_POWERSETTINGCHANGE,
                PM_REMOVE, PeekMessageW, PostMessageW, PostQuitMessage, QS_ALLINPUT,
                RegisterClassW, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN,
                SM_YVIRTUALSCREEN, SPI_GETCLIENTAREAANIMATION, SW_HIDE, SW_SHOWNOACTIVATE,
                SWP_NOACTIVATE, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SetCursor, SetCursorPos,
                SetLayeredWindowAttributes, SetPropW, SetWindowLongPtrW, SetWindowPos, ShowWindow,
                SystemParametersInfoW, TranslateMessage, WM_APP, WM_CAPTURECHANGED, WM_CLOSE,
                WM_DISPLAYCHANGE, WM_ENDSESSION, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEACTIVATE,
                WM_MOUSEMOVE, WM_POWERBROADCAST, WM_QUIT, WM_RBUTTONUP, WM_SETCURSOR,
                WM_SETTINGCHANGE, WM_WTSSESSION_CHANGE, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE,
                WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT,
                WS_POPUP, WTS_SESSION_LOCK, WTS_SESSION_UNLOCK,
            },
        },
    },
    core::{PCWSTR, w},
};

use super::{
    bubble::Words,
    food::{self, Food},
    gpu::{Gpu, Layer, Scene},
    log,
    panel::{Choice, Panel, Room, Sure},
    puppet::{Pipeline, Place},
    senses::{self, Around as World},
    settings::{self, Settings},
    theme::Theme,
};

const CLASS: PCWSTR = w!("NorbannerMascot");
/// Another start of the program calls her.
const WM_COME: u32 = WM_APP + 1;

/// Without anybody at the computer for this long, she stays where she is.
const AWAY: Duration = Duration::from_secs(150);
/// Away for longer than this, she notices who comes back.
const GONE: Duration = Duration::from_secs(600);
/// The pointer is not taken from who has just typed.
const TYPED: Duration = Duration::from_secs(8);

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

/// Runs with the app, unless it is already running with it.
fn with<R>(run: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|app| app.try_borrow_mut().ok()?.as_mut().map(run))
}

/// Everything made on the graphics card.
struct Stage {
    gpu: Gpu,
    scene: Scene,
    pipeline: Pipeline,
    her: Layer,
    bubble: Layer,
    panel: Layer,
}

impl Stage {
    fn new(hwnd: HWND) -> Result<Self> {
        let gpu = Gpu::new()?;
        let scene = Scene::new(&gpu, hwnd)?;
        Ok(Self {
            pipeline: Pipeline::new(&gpu.d3d, &gpu.factory, &gpu.dc)?,
            her: scene.layer()?,
            bubble: scene.layer()?,
            panel: scene.layer()?,
            scene,
            gpu,
        })
    }
}

/// What she is saying.
struct Saying {
    words: Words,
    from: Instant,
    until: Instant,
    /// Where its tail was drawn.
    tail: f32,
    drawn: bool,
}

/// A button pressed on her.
struct Press {
    from: [f64; 2],
    /// From the pointer to her feet.
    feet: [f64; 2],
    held: bool,
    /// Where the pointer has just been.
    trail: VecDeque<(Instant, [f64; 2])>,
}

struct App {
    hwnd: HWND,
    stage: Option<Stage>,
    /// When to try again after the graphics card failed.
    again: Instant,
    /// The window's top-left corner.
    origin: (i32, i32),
    her: Mascot,
    roamer: Roamer,
    around: Around,
    /// The screens with a film or a game.
    filled: Vec<Area>,
    world: World,
    settings: Settings,
    lang: Lang,
    last: Instant,
    drawn: Option<Instant>,
    looked: Option<Instant>,
    checked: Option<Instant>,
    /// Where the window she stands on was.
    window: Option<(isize, [i32; 4])>,
    pointer: Option<[f64; 2]>,
    press: Option<Press>,
    takes_mouse: bool,
    /// The pointer is on her, with nothing in between.
    on_her: bool,
    typed: Option<Instant>,
    input: u32,
    away_for: Duration,
    locked: bool,
    dark: bool,
    hidden: bool,
    saying: Option<Saying>,
    quiet: Instant,
    word_at: Instant,
    thrown: bool,
    pose: Pose,
    panel: Option<Panel>,
    /// Whether a button of the mouse was down.
    clicking: bool,
    leaves: Option<Instant>,
    seed: u64,
    restful: bool,
}

/// How long until the next tick.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Wait {
    /// The screen's next frame.
    Frame,
    Some(Duration),
}

pub fn run() -> Result<()> {
    // SAFETY: Plain calls at the start of the program; the mutex lives until
    // it ends.
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _one = CreateMutexW(None, true, w!("Local\\NorbannerMascot"))?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            if let Ok(other) = FindWindowW(CLASS, None) {
                PostMessageW(Some(other), WM_COME, WPARAM(0), LPARAM(0))?;
            }
            return Ok(());
        }
    }
    let hwnd = window()?;
    let _ = food::open_mouth(hwnd, |food| {
        with(|app| app.fed(food));
    })
    .inspect_err(|error| log(&format!("she cannot be given files: {error}")));
    let app = App::new(hwnd)?;
    APP.with(|kept| *kept.borrow_mut() = Some(app));
    // SAFETY: Our own window, on its thread; everything registered is undone
    // at the end.
    unsafe {
        let _ = WTSRegisterSessionNotification(hwnd, NOTIFY_FOR_THIS_SESSION);
        let screen = RegisterPowerSettingNotification(
            HANDLE(hwnd.0),
            &GUID_CONSOLE_DISPLAY_STATE,
            DEVICE_NOTIFY_WINDOW_HANDLE,
        );
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        turns()?;
        if let Ok(screen) = screen {
            let _ = UnregisterPowerSettingNotification(screen);
        }
        let _ = WTSUnRegisterSessionNotification(hwnd);
    }
    food::close_mouth(hwnd);
    let app = APP.with(|kept| kept.borrow_mut().take());
    drop(app);
    // SAFETY: Our own window.
    unsafe {
        let _ = DestroyWindow(hwnd);
    }
    Ok(())
}

/// Messages and ticks, in turns, until she leaves.
fn turns() -> Result<()> {
    // SAFETY: A timer of our own, closed at the end; messages are handled as
    // Windows says to.
    unsafe {
        let timer = CreateWaitableTimerExW(
            None,
            None,
            CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
            TIMER_ALL_ACCESS.0,
        )?;
        let mut message = MSG::default();
        loop {
            while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                if message.message == WM_QUIT {
                    let _ = CloseHandle(timer);
                    return Ok(());
                }
                let _ = TranslateMessage(&message);
                DispatchMessageW(&message);
            }
            match with(App::tick).unwrap_or(Wait::Some(Duration::from_millis(50))) {
                // Windows' own clock: she moves with the screen.
                Wait::Frame => {
                    if DwmFlush().is_err() {
                        std::thread::sleep(Duration::from_millis(15));
                    }
                }
                Wait::Some(time) => {
                    let due = -i64::try_from(time.as_nanos() / 100)
                        .unwrap_or(500_000)
                        .max(1);
                    SetWaitableTimer(timer, &due, 0, None, None, false)?;
                    MsgWaitForMultipleObjectsEx(
                        Some(&[timer]),
                        1000,
                        QS_ALLINPUT,
                        MWMO_INPUTAVAILABLE,
                    );
                }
            }
        }
    }
}

fn desktop() -> (i32, i32, i32, i32) {
    // SAFETY: Plain queries.
    unsafe {
        (
            GetSystemMetrics(SM_XVIRTUALSCREEN),
            GetSystemMetrics(SM_YVIRTUALSCREEN),
            GetSystemMetrics(SM_CXVIRTUALSCREEN),
            GetSystemMetrics(SM_CYVIRTUALSCREEN),
        )
    }
}

const STYLE: u32 = WS_EX_NOREDIRECTIONBITMAP.0
    | WS_EX_TOOLWINDOW.0
    | WS_EX_TOPMOST.0
    | WS_EX_NOACTIVATE.0
    | WS_EX_LAYERED.0;

fn window() -> Result<HWND> {
    let (x, y, width, height) = desktop();
    // SAFETY: A popup of our own class, destroyed at the end.
    unsafe {
        let instance = GetModuleHandleW(None)?;
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(procedure),
            hInstance: instance.into(),
            hCursor: LoadCursorW(None, IDC_HAND)?,
            lpszClassName: CLASS,
            ..Default::default()
        });
        let hwnd = CreateWindowExW(
            windows::Win32::UI::WindowsAndMessaging::WINDOW_EX_STYLE(STYLE) | WS_EX_TRANSPARENT,
            CLASS,
            w!("Norbanner mascot"),
            WS_POPUP,
            x,
            y,
            width,
            height,
            None,
            None,
            Some(instance.into()),
            None,
        )?;
        SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA)?;
        // As large as the desktop, it is no full-screen program: the
        // taskbar stays.
        let _ = SetPropW(hwnd, w!("NonRudeHWND"), Some(HANDLE(1 as _)));
        Ok(hwnd)
    }
}

unsafe extern "system" fn procedure(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_LBUTTONDOWN => {
            with(App::pressed);
        }
        WM_LBUTTONUP => {
            with(App::released);
        }
        WM_CAPTURECHANGED => {
            with(App::released);
        }
        // Off her, the mouse is given back at once.
        WM_MOUSEMOVE => {
            with(App::reach);
        }
        WM_RBUTTONUP => {
            with(App::ask);
        }
        // A hand on her and on what can be pressed; an arrow elsewhere.
        WM_SETCURSOR if with(|app| app.idle_panel()) == Some(true) => {
            // SAFETY: Windows' own cursor.
            unsafe {
                SetCursor(LoadCursorW(None, IDC_ARROW).ok());
            }
            return LRESULT(1);
        }
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_COME => {
            with(App::called);
        }
        WM_DISPLAYCHANGE | WM_SETTINGCHANGE => {
            with(App::fit);
        }
        WM_WTSSESSION_CHANGE => {
            with(|app| match wparam.0 as u32 {
                WTS_SESSION_LOCK => app.locked = true,
                WTS_SESSION_UNLOCK => app.locked = false,
                _ => {}
            });
        }
        WM_POWERBROADCAST if wparam.0 as u32 == PBT_POWERSETTINGCHANGE => {
            // SAFETY: Windows hands the setting with this message.
            if let Some(setting) = unsafe { (lparam.0 as *const POWERBROADCAST_SETTING).as_ref() }
                && setting.PowerSetting == GUID_CONSOLE_DISPLAY_STATE
            {
                with(|app| app.dark = setting.Data[0] == 0);
            }
        }
        WM_CLOSE => {
            if with(App::leave).is_none() {
                // SAFETY: Ends our own loop.
                unsafe { PostQuitMessage(0) };
            }
        }
        WM_ENDSESSION if wparam.0 != 0 => {
            // SAFETY: As above.
            unsafe { PostQuitMessage(0) };
        }
        // SAFETY: Everything else is Windows' to handle.
        _ => return unsafe { DefWindowProcW(hwnd, message, wparam, lparam) },
    }
    LRESULT(0)
}

fn down(key: windows::Win32::UI::Input::KeyboardAndMouse::VIRTUAL_KEY) -> bool {
    // SAFETY: Plain query.
    unsafe { GetAsyncKeyState(i32::from(key.0)) < 0 }
}

impl App {
    fn new(hwnd: HWND) -> Result<Self> {
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(1, |d| d.as_millis() as u64 | 1);
        let areas = senses::areas();
        // On the main screen, whose corner is where everything starts.
        let main = (areas.iter())
            .find(|a| a.left >= 0.0 && a.left < 200.0 && a.top >= 0.0 && a.top < 200.0)
            .or(areas.first())
            .copied()
            .context("no screen")?;
        let x = main.left + (main.right - main.left) * 0.8;
        let now = Instant::now();
        let (left, top, ..) = desktop();
        let mut app = Self {
            hwnd,
            stage: Some(Stage::new(hwnd)?),
            again: now,
            origin: (left, top),
            her: Mascot::new(seed),
            // From above: she drops in.
            roamer: Roamer::new([x, main.top + (main.bottom - main.top) * 0.25], seed),
            around: Around {
                areas,
                ..Around::default()
            },
            filled: Vec::new(),
            world: World::watch(),
            settings: Settings::load(),
            lang: settings::language(),
            last: now,
            drawn: None,
            looked: None,
            checked: None,
            window: None,
            pointer: None,
            press: None,
            takes_mouse: false,
            on_her: false,
            typed: None,
            input: 0,
            away_for: Duration::ZERO,
            locked: false,
            dark: false,
            hidden: false,
            saying: None,
            quiet: now,
            word_at: now + Duration::from_secs(80),
            thrown: false,
            pose: Pose::Normal,
            panel: None,
            clicking: false,
            leaves: None,
            seed,
            restful: false,
        };
        app.quick();
        app.measure();
        Ok(app)
    }

    fn chance(&mut self) -> f64 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 7;
        self.seed ^= self.seed << 17;
        (self.seed >> 11) as f64 / (1_u64 << 53) as f64
    }

    /// Whether Windows' animations are on; without them she only changes
    /// pose.
    fn quick(&mut self) {
        let mut on = windows::core::BOOL::from(true);
        // SAFETY: Out-pointer to a local of the right type.
        unsafe {
            let _ = SystemParametersInfoW(
                SPI_GETCLIENTAREAANIMATION,
                0,
                Some((&raw mut on).cast()),
                SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
            );
        }
        self.her.still = !on.as_bool();
    }

    /// Her size on the screen she is on.
    fn measure(&mut self) {
        let scale = senses::scale_at(self.roamer.at);
        self.around.unit = self.settings.tall() * scale / STAGE.3;
        self.around.mood = self.settings.mood();
    }

    /// The screens changed.
    fn fit(&mut self) {
        let (x, y, width, height) = desktop();
        self.origin = (x, y);
        // SAFETY: Our own window.
        unsafe {
            let _ = SetWindowPos(
                self.hwnd,
                Some(HWND_TOPMOST),
                x,
                y,
                width,
                height,
                SWP_NOACTIVATE,
            );
        }
        self.quick();
        self.lang = settings::language();
        self.looked = None;
        self.drawn = None;
    }

    /// A point of the desktop in her own units.
    fn to_hers(&self, [x, y]: [f64; 2]) -> [f64; 2] {
        let [fx, fy] = self.roamer.at;
        let unit = self.around.unit;
        [(x - fx) / unit + 330.0, (y - fy) / unit + self.her.ground()]
    }

    /// Opens her panel beside her.
    fn ask(&mut self) {
        self.reach();
        let on_panel = |(panel, at): (&Panel, _)| panel.holds(at);
        if self.press.is_some()
            || self.leaves.is_some()
            || self.panel.as_ref().zip(self.pointer).is_some_and(on_panel)
        {
            return;
        }
        let Some(area) = self.roamer.area(&self.around) else {
            return;
        };
        let ([x, y], unit) = (self.roamer.at, self.around.unit);
        let room = Room {
            screen: [area.left, area.top, area.right, area.bottom],
            // Her tail is at her left hand.
            her: [x - 175.0 * unit, y - 540.0 * unit, x + 290.0 * unit, y],
            scale: senses::scale_at(self.roamer.at),
        };
        self.saying = None;
        self.panel = Some(Panel::open(&self.settings, self.lang, Theme::load(), &room));
    }

    /// Whether the pointer is on her panel, but on nothing to press.
    fn idle_panel(&self) -> bool {
        let Some((panel, at)) = self.panel.as_ref().zip(self.pointer) else {
            return false;
        };
        panel.holds(at) && !panel.offers()
    }

    fn pressed(&mut self) {
        self.reach();
        let Some(at) = self.pointer else { return };
        // SAFETY: Our own window.
        unsafe { SetCapture(self.hwnd) };
        if let Some(panel) = self.panel.as_mut().filter(|p| p.holds(at)) {
            let choice = panel.press(at);
            self.choose(choice);
            return;
        }
        self.panel = None;
        let [x, y] = self.roamer.at;
        self.press = Some(Press {
            from: at,
            feet: [x - at[0], y - at[1]],
            held: false,
            trail: VecDeque::new(),
        });
    }

    fn released(&mut self) {
        if let Some(panel) = self.panel.as_mut() {
            let choice = panel.release(self.pointer);
            // SAFETY: As below.
            let _ = unsafe { ReleaseCapture() };
            self.choose(choice);
            return;
        }
        let Some(press) = self.press.take() else {
            return;
        };
        // SAFETY: Ours, if it is anyone's; the message it sends finds no
        // press.
        let _ = unsafe { ReleaseCapture() };
        if !press.held {
            self.her.touch(self.to_hers(press.from));
            self.roamer.stay(3.0);
            return;
        }
        let speed = match (press.trail.front(), press.trail.back()) {
            (Some((t0, a)), Some((t1, b))) if t1 > t0 => {
                let dt = (*t1 - *t0).as_secs_f64().max(0.02);
                [(b[0] - a[0]) / dt, (b[1] - a[1]) / dt]
            }
            _ => [0.0; 2],
        };
        self.her.put_down();
        self.roamer.let_go(speed, self.around.unit);
        self.thrown = speed[0].hypot(speed[1]) > 900.0;
    }

    /// Follows the pointer that holds her.
    fn carry(&mut self, now: Instant) {
        let (Some(press), Some(at)) = (&mut self.press, self.pointer) else {
            return;
        };
        let unit = self.around.unit;
        if !press.held && (at[0] - press.from[0]).hypot(at[1] - press.from[1]) < 6.0 {
            return;
        }
        let began = !std::mem::replace(&mut press.held, true);
        let to = [at[0] + press.feet[0], at[1] + press.feet[1]];
        let [x, y] = self.roamer.at;
        press.trail.push_back((now, at));
        while press
            .trail
            .front()
            .is_some_and(|(t, _)| now - *t > Duration::from_millis(90))
        {
            press.trail.pop_front();
        }
        if began {
            self.roamer.hold();
        }
        self.her.carry((to[0] - x) / unit, (to[1] - y) / unit);
        self.roamer.at = to;
        if began {
            self.say(About::Held, 0.5);
        }
    }

    fn fed(&mut self, food: Food) {
        match food {
            Food::Offered(some) => {
                self.her.offer(some);
                self.roamer.stay(2.0);
            }
            Food::Given(files) => {
                self.her.eat(files.iter().any(|f| f.is_dir()));
                self.roamer.stay(8.0);
                self.say(About::Eaten, 1.0);
                // Norbanner may take a moment to answer.
                let _ = std::thread::Builder::new().spawn(move || {
                    for file in files {
                        senses::norbanner(&format!("shelf add {}", file.display()));
                    }
                });
            }
        }
    }

    /// Whether she comes when called.
    fn called(&mut self) {
        self.her.play(Pose::Waving, 1.5);
        self.say(About::CameToPointer, 1.0);
        self.roamer.come();
    }

    fn choose(&mut self, choice: Option<Choice>) {
        let Some(choice) = choice else { return };
        match choice {
            Choice::Do(pose, seconds) => {
                self.roamer.stay(seconds);
                self.her.play(pose, seconds);
                return;
            }
            Choice::Change(settings, sure) => {
                if sure == Sure::Kept {
                    settings.save();
                }
                self.settings = settings;
                self.measure();
                return;
            }
            Choice::Walk => self.roamer.stroll(&self.around),
            Choice::Come => self.roamer.come(),
            Choice::Bye => self.leave(),
            Choice::Close => {}
        }
        self.panel = None;
    }

    /// She says goodbye and goes; asked twice, she goes at once.
    fn leave(&mut self) {
        let now = Instant::now();
        if self.leaves.is_some() || self.hidden {
            self.leaves = Some(now);
            return;
        }
        self.leaves = Some(now + Duration::from_millis(1300));
        self.roamer.stay(5.0);
        self.her.play(Pose::Farewell, 5.0);
        self.say(About::Bye, 1.0);
    }

    /// Says something about this, as likely as `chance` (0–1).
    fn say(&mut self, about: About, chance: f64) {
        let now = Instant::now();
        let sure = chance >= 1.0;
        if !self.settings.talks || self.hidden || (!sure && now < self.quiet) {
            return;
        }
        if self.chance() >= chance {
            return;
        }
        let pick = self.chance();
        let text = about.line(self.lang, pick);
        let Some(stage) = &self.stage else { return };
        let scale = senses::scale_at(self.roamer.at) as f32;
        match Words::new(&stage.gpu, text, scale) {
            Ok(words) => {
                let long = Duration::from_millis(1900 + 55 * text.chars().count() as u64);
                self.saying = Some(Saying {
                    words,
                    from: now,
                    until: now + long,
                    tail: 0.5,
                    drawn: false,
                });
                self.quiet = now + long + Duration::from_secs(5);
            }
            Err(error) => log(&format!("she cannot speak: {error:#}")),
        }
    }

    /// Now and then, a word about how things are.
    fn chat(&mut self, now: Instant) {
        if now < self.word_at {
            return;
        }
        let (least, most) = match self.around.mood {
            Mood::Calm => (240.0, 600.0),
            Mood::Playful => (110.0, 320.0),
            Mood::Naughty => (70.0, 200.0),
        };
        let wait = least + (most - least) * self.chance();
        self.word_at = now + Duration::from_secs_f64(wait);
        let asleep = matches!(self.pose, Pose::Sleeping | Pose::AsleepInBlanket);
        if self.around.away || asleep || self.press.is_some() {
            return;
        }
        let world = self.world.world();
        let mut about = vec![About::Bored, About::Bored];
        for (so, what) in [
            (world.music, About::Music),
            (world.weak, About::Weak),
            (world.raining, About::Raining),
            (world.cold, About::Cold),
            (senses::hour() < 5, About::Late),
        ] {
            if so {
                about.push(what);
            }
        }
        let i = (self.chance() * about.len() as f64) as usize;
        self.say(about[i.min(about.len() - 1)], 1.0);
    }

    /// Whether the mouse is hers where it is now.
    fn reach(&mut self) {
        let mut point = POINT::default();
        // SAFETY: Out-pointer to a local.
        if unsafe { GetCursorPos(&mut point) }.is_ok() {
            self.pointer = Some([f64::from(point.x), f64::from(point.y)]);
        }
        let on_panel = (self.panel.as_ref().zip(self.pointer)).is_some_and(|(p, at)| p.holds(at));
        self.on_her = !on_panel
            && self
                .pointer
                .is_some_and(|at| self.her.spot(self.to_hers(at)).is_some());
        let takes = self.press.is_some() || on_panel || self.on_her;
        if takes == self.takes_mouse {
            return;
        }
        self.takes_mouse = takes;
        let style = if takes {
            STYLE
        } else {
            STYLE | WS_EX_TRANSPARENT.0
        };
        // SAFETY: Our own window.
        unsafe { SetWindowLongPtrW(self.hwnd, GWL_EXSTYLE, style as isize) };
    }

    /// Whether she should not be seen now: a film, a game, a locked computer
    /// or a dark screen.
    fn hide(&mut self, now: Instant) -> bool {
        if self
            .checked
            .is_none_or(|at| now - at > Duration::from_millis(500))
        {
            self.checked = Some(now);
            self.see(now);
            let [x, y] = self.roamer.at;
            let there = |a: &Area| x >= a.left && x < a.right && y > a.top && y <= a.bottom;
            let hidden =
                self.locked || self.dark || senses::game() || self.filled.iter().any(there);
            if hidden != self.hidden {
                self.hidden = hidden;
                // SAFETY: Our own window.
                unsafe {
                    let _ = ShowWindow(self.hwnd, if hidden { SW_HIDE } else { SW_SHOWNOACTIVATE });
                }
                if hidden {
                    self.saying = None;
                    self.panel = None;
                    self.released();
                    if let Some(stage) = &self.stage {
                        stage.pipeline.rest();
                        stage.gpu.rest();
                    }
                } else {
                    // The time that went by is not hers.
                    self.last = now;
                    self.looked = None;
                    self.fit();
                }
            }
        }
        self.hidden
    }

    /// Looks at the windows, more often while it matters.
    fn look(&mut self, now: Instant) {
        // The window she is on may be moving: seen each time.
        let window = self.roamer.window();
        let moved = window.is_some_and(|id| {
            let at = senses::window_at(id);
            let before = self.window.filter(|(w, _)| *w == id).map(|(_, r)| r);
            self.window = at.map(|r| (id, r));
            before.is_some() && at != before
        });
        let often = if self.roamer.moving() { 150 } else { 500 };
        if !moved
            && self
                .looked
                .is_some_and(|at| now - at < Duration::from_millis(often))
        {
            return;
        }
        self.see(now);
    }

    fn see(&mut self, now: Instant) {
        self.looked = Some(now);
        let windows = senses::windows();
        self.around.areas = senses::areas();
        // She does not go where there is a film.
        let film = |a: &Area| {
            let (x, y) = ((a.left + a.right) / 2.0, (a.top + a.bottom) / 2.0);
            (windows.filled.iter()).any(|f| x > f.left && x < f.right && y > f.top && y < f.bottom)
        };
        if self.around.areas.iter().any(|a| !film(a)) {
            self.around.areas.retain(|a| !film(a));
        }
        self.around.ledges = windows.ledges;
        self.filled = windows.filled;
        self.measure();
    }

    fn feel(&mut self, now: Instant) {
        let before = self.pointer;
        self.reach();
        let (input, ago) = senses::last_input();
        let ago = Duration::from_millis(u64::from(ago));
        if ago < Duration::from_secs(2) && self.away_for > GONE {
            self.say(About::Back, 1.0);
        }
        self.away_for = ago;
        let clicks = [VK_LBUTTON, VK_RBUTTON, VK_MBUTTON].into_iter().any(down);
        let began = clicks && !std::mem::replace(&mut self.clicking, clicks);
        if let Some(panel) = &mut self.panel {
            let inside = self.pointer.filter(|at| panel.holds(*at));
            let choice = panel.pointer(inside);
            // A click elsewhere closes it, as it does any menu.
            if down(VK_ESCAPE) || (began && inside.is_none()) {
                self.panel = None;
            } else {
                self.choose(choice);
            }
        }
        // She waits by her panel.
        self.around.away = ago > AWAY || self.panel.is_some();
        let taking = self.roamer.takes().is_some();
        // Something was used, and not the mouse: the keyboard.
        if input != self.input && !clicks && !taking && before == self.pointer {
            self.typed = Some(now);
        }
        self.input = input;
        self.around.may_take = !clicks
            && !down(VK_ESCAPE)
            && self.panel.is_none()
            && self.leaves.is_none()
            && self.filled.is_empty()
            && self.typed.is_none_or(|at| now - at > TYPED);
        self.around.pointer = self.pointer;
        // Her eyes.
        let far = self.pointer.map(|at| self.to_hers(at));
        if self.on_her && self.press.is_none() {
            self.her.look_at(far);
        } else if ago > Duration::from_secs(5) {
            self.her.glance(None);
        } else {
            self.her.glance(far);
        }
    }

    fn tick(&mut self) -> Wait {
        let now = Instant::now();
        if self.leaves.is_some_and(|at| now >= at) {
            // SAFETY: Ends our own loop.
            unsafe { PostQuitMessage(0) };
            return Wait::Some(Duration::from_millis(50));
        }
        if self.hide(now) {
            return Wait::Some(Duration::from_millis(500));
        }
        let gone = now.saturating_duration_since(self.last);
        // On a quick screen, every other frame is enough.
        if gone < Duration::from_millis(11) {
            return Wait::Frame;
        }
        self.last = now;
        self.feel(now);
        self.look(now);
        self.carry(now);
        self.her.world(self.world.world());
        let seconds = gone.as_secs_f64();
        self.roamer.pass(seconds, &self.around, &mut self.her);
        self.her.pass(seconds);
        if let Some([x, y]) = self.roamer.takes() {
            // SAFETY: Only moves the pointer.
            let _ = unsafe { SetCursorPos(x.round() as i32, y.round() as i32) };
        }
        self.remark();
        self.chat(now);
        let pace = self.her.pace();
        let every = match pace {
            // The panel answers the pointer at once.
            _ if self.panel.is_some() => Wait::Frame,
            Pace::Lively => Wait::Frame,
            Pace::Calm => Wait::Some(Duration::from_millis(33)),
            Pace::Drowsy => Wait::Some(Duration::from_millis(90)),
        };
        // Quiet for good, what was only kept to be quick is given back.
        let rests = pace == Pace::Drowsy && self.panel.is_none();
        if rests
            && !self.restful
            && let Some(stage) = &self.stage
        {
            stage.pipeline.rest();
            stage.gpu.rest();
        }
        self.restful = rests;
        if let Err(error) = self.draw(now) {
            log(&format!("she cannot be drawn: {error:#}"));
            // The graphics card may have gone (a new driver): all again.
            self.stage = None;
            self.again = now + Duration::from_secs(2);
        }
        every
    }

    /// A word on what has just happened to her.
    fn remark(&mut self) {
        for what in std::mem::take(&mut self.roamer.happened) {
            match what {
                Happening::Climbed => self.say(About::Climbed, 0.3),
                Happening::LostGround => self.say(About::LostGround, 0.7),
                Happening::Thud | Happening::Bumped if self.thrown => {
                    self.say(About::Thrown, 0.8);
                }
                Happening::Thud | Happening::Bumped => {}
                Happening::CameToPointer => self.say(About::CameToPointer, 0.5),
                Happening::TookPointer => self.say(About::TookPointer, 1.0),
                Happening::LetPointerGo => self.say(About::LetPointerGo, 1.0),
            }
        }
        if self.roamer.on_ground() {
            if self.drawn.is_some() && self.pose == Pose::Normal && self.greets() {
                let about = match senses::hour() {
                    5..12 => About::Morning,
                    12..19 => About::Afternoon,
                    19..23 => About::Evening,
                    _ => About::Night,
                };
                self.her.play(Pose::Waving, 2.8);
                self.roamer.stay(3.0);
                self.say(about, 1.0);
            }
            self.thrown = false;
        }
        let pose = self.her.pose();
        if pose != self.pose {
            self.pose = pose;
            match pose {
                Pose::Petted => self.say(About::Petted, 0.4),
                Pose::Annoyed => self.say(About::PettedTooMuch, 1.0),
                _ => {}
            }
        }
    }

    /// Once, when she has just arrived.
    fn greets(&mut self) -> bool {
        thread_local! {
            static GREETED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
        }
        !GREETED.replace(true)
    }

    fn draw(&mut self, now: Instant) -> Result<()> {
        if self.stage.is_none() {
            if now < self.again {
                return Ok(());
            }
            self.stage = Some(Stage::new(self.hwnd)?);
            if let Some(saying) = &mut self.saying {
                saying.drawn = false;
            }
            if let Some(panel) = &mut self.panel {
                panel.stale = true;
            }
        }
        let Some(stage) = &mut self.stage else {
            return Ok(());
        };
        let unit = self.around.unit;
        let (left, top, width, height) = STAGE;
        // Whole pixels for the picture; what is left, inside of it.
        let x = self.roamer.at[0] - f64::from(self.origin.0) - 330.0 * unit;
        let y = self.roamer.at[1] - f64::from(self.origin.1) - self.her.ground() * unit;
        let (px, py) = ((x + left * unit).floor(), (y + top * unit).floor());
        let size = (
            (width * unit).ceil() as u32 + 1,
            (height * unit).ceil() as u32 + 1,
        );
        let look = (self.her).look(self.settings.outfit(), self.settings.accessory());
        let frame = self.her.frame(&look);
        stage.pipeline.dye(self.settings.dyes());
        let (gpu, pipeline) = (&stage.gpu, &stage.pipeline);
        stage.her.draw(&stage.scene, size, |canvas| {
            let (view, whole) = canvas.target(gpu)?;
            let place = Place {
                scale: unit as f32,
                offset: (
                    canvas.at.x as f32 + (x - px) as f32,
                    canvas.at.y as f32 + (y - py) as f32,
                ),
            };
            pipeline.paint(
                &gpu.d3d,
                &gpu.ctx,
                &view,
                whole,
                &frame,
                place,
                canvas.rect(),
                1.0,
            )
        })?;
        stage.her.place((px as i32, py as i32), 1.0)?;
        if self.saying.as_ref().is_some_and(|s| now >= s.until) {
            self.saying = None;
            stage.bubble.clear()?;
        }
        if let Some(saying) = &mut self.saying {
            let (w, h) = saying.words.size();
            // Over her head, inside the screen.
            let head = self.roamer.at[1] + (self.her.head() - 172.0 - self.her.ground()) * unit;
            let middle = self.roamer.at[0];
            let (w, h) = (f64::from(w), f64::from(h));
            let (mut bx, mut by) = (middle - w * 0.35, head - h);
            if let Some(area) = self.roamer.area(&self.around) {
                bx = bx.clamp(area.left + 4.0, (area.right - w - 4.0).max(area.left + 4.0));
                by = by.max(area.top + 4.0);
            }
            let tail = ((middle - bx) / w).clamp(0.0, 1.0) as f32;
            if !saying.drawn || (tail - saying.tail).abs() > 0.02 {
                let words = &saying.words;
                stage.bubble.draw(&stage.scene, words.size(), |canvas| {
                    words.draw(gpu, canvas, tail)
                })?;
                (saying.drawn, saying.tail) = (true, tail);
            }
            let come = (now - saying.from).as_secs_f32() / 0.15;
            let go = (saying.until - now).as_secs_f32() / 0.25;
            stage.bubble.place(
                (
                    (bx - f64::from(self.origin.0)).round() as i32,
                    (by - f64::from(self.origin.1)).round() as i32,
                ),
                come.min(go).clamp(0.0, 1.0),
            )?;
        }
        match &mut self.panel {
            None => stage.panel.clear()?,
            Some(panel) => {
                if panel.stale {
                    (stage.panel)
                        .draw(&stage.scene, panel.size(), |canvas| panel.draw(gpu, canvas))?;
                }
                let ([x, y], solid) = panel.place(self.her.still);
                stage.panel.place(
                    (
                        (x - f64::from(self.origin.0)).round() as i32,
                        (y - f64::from(self.origin.1)).round() as i32,
                    ),
                    solid,
                )?;
            }
        }
        stage.scene.show()?;
        self.drawn = Some(now);
        Ok(())
    }
}
