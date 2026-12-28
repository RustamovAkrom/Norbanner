import { invoke } from "@tauri-apps/api/core";

export type Language = "system" | "en" | "es" | "fr" | "pt" | "zh" | "hi" | "ar" | "bn" | "ru" | "uz";
export type Mode = "dark" | "light" | "system";
export type SchemeSource = "wallpaper" | "accent" | "custom";
export const VARIANTS = [
  "tonalSpot", "vibrant", "expressive", "neutral", "monochrome",
  "fidelity", "content", "rainbow", "fruitSalad",
] as const;
export type VariantId = typeof VARIANTS[number];

export const LYRICS_ANIMATIONS = ["beautiful", "sweep", "word", "line", "fade"] as const;
export type LyricsAnimation = typeof LYRICS_ANIMATIONS[number];
/** Where the lyrics are looked up: every server at once, or only one. */
export const LYRICS_SOURCES = ["auto", "lrclib", "unison", "betterLyrics", "netease", "kugou", "qq"] as const;
export type LyricsSource = typeof LYRICS_SOURCES[number];

export interface Entry { id: string; enabled: boolean }
export const BAR_MONITOR_MODES = ["all", "primary", "selected"] as const;
export type BarMonitorMode = typeof BAR_MONITOR_MODES[number];
/** A connected monitor, as `list_monitors` reports it. */
export interface MonitorInfo {
  id: string; name: string; deviceName: string; primary: boolean;
  width: number; height: number; x: number; y: number; scale: number;
}
export const HOVER_EFFECTS = ["lift", "glow", "tile", "none"] as const;
export type HoverEffect = typeof HOVER_EFFECTS[number];
export const DESKTOP_ICON_SIZES = ["small", "medium", "large", "custom"] as const;
export type DesktopIconSize = typeof DESKTOP_ICON_SIZES[number];
/** The bar's named icon sizes on its 20-100 scale. */
export const BAR_ICON_STEPS = { small: 35, medium: 50, large: 75 } as const;
/** A widget on the desktop, as `shell.json` keeps it. */
export interface DeskWidget {
  kind: string; style: string; color: string; color2?: string; background: string; screen: number;
  x: number; y: number; width: number; height: number;
  text: string; parts: string[]; font: string; tilt: number; tiltY?: number; depth?: boolean; dateFree?: boolean; dateX?: number; dateY?: number; dateSize?: number; drip?: string; note?: number;
  bars?: number; flow?: string; grow?: string; sense?: string; tone?: string; look?: string; blend?: string;
}
/** An arrangement of the desktop saved as a theme. */
export interface DeskTheme {
  name: string; widgets: DeskWidget[]; arrange: "free" | "categories"; hoverEffect: HoverEffect;
}
export interface Scale { scale: number }

export type LogoFit = "cover" | "contain";
export type BarStyle = "frame" | "islands" | "glass" | "float" | "dock";

/** Mirrors `norbanner_config::Config` (`shell.json`). */
export interface Config {
  version: number;
  appearance: {
    rounding: Scale;
    spacing: Scale;
    padding: Scale;
    font: { family: { sans: string; mono: string; material: string }; size: Scale };
    animScale: number;
    startupAnimation: boolean;
    shutdownAnimation: boolean;
    neonFrame?: boolean;
    /** `#rrggbb`; empty follows the song's cover. */
    neonColor?: string;
    /** Neon wave speed, tube width, glow reach, beat expansion and brightness. */
    neonSpeed?: number;
    neonWidth?: number;
    neonHeight?: number;
    neonExpand?: number;
    neonIntensity?: number;
    performance?: "max" | "balanced" | "visual";
    transparency: { enabled: boolean; base: number; layers: number };
  };
  theme: {
    source: SchemeSource; sourceColor: string; mode: Mode; variant: string;
    /** More colours for the custom source; empty ones follow `sourceColor`. */
    customSecondary?: string; customTertiary?: string; customSurface?: string; customText?: string;
    /** The whole shell as clear glass, and how much it is tinted (0-1). */
    liquidGlass?: boolean; glassTint?: number; glassBlur?: number; glassBend?: number;
    /** The glass around the windows: blurred, only its edge, or with the bar as a pane like the menus. */
    glassFrame?: "soft" | "clear" | "pane";
    /** How much shows through the bar and the frame (0-1). */
    frameTransparency?: number;
  };
  general: {
    language: Language;
    replaceTaskbar: boolean;
    /** Nothing of the Windows taskbar can show, even if Windows brings it up. */
    taskbarOff?: boolean;
    hideStart?: boolean;
    reserveSpace: boolean;
    checkUpdates: boolean;
    autoUpdate: boolean;
  };
  border: { thickness: number; rounding: number; smoothing: number };
  bar: {
    /** The screen edge the bar sits on. */
    side: "left" | "right" | "top" | "bottom";
    /** One with the frame, or one of the looks that go without it. */
    style?: BarStyle;
    /** Items gathered in the middle on a glass island. */
    centered?: boolean;
    /** Size of its app icons. */
    iconSize?: DesktopIconSize;
    /** 20-100, used when `iconSize` is `custom`; 50 is medium. */
    customIconSize?: number;
    persistent: boolean;
    scale?: number;
    /** Which monitors show the bar, and the chosen ids in `selected` mode. */
    monitors: { mode: BarMonitorMode; selected: string[] };
    /** What the active-window item reads on the bare desktop; blank uses "Norbanner". */
    defaultTitle?: string;
    /** Image file for the logo; empty uses Norbanner's. */
    logo: string;
    /** `cover` fills its square, cropping the rest; `contain` shows it whole. */
    logoFit?: LogoFit;
    /** 0 (square) to 100 (circle). */
    logoRounding?: number;
    showOnHover: boolean;
    dragThreshold: number;
    entries: Entry[];
    statusIcons: Entry[];
    workspaces: { shown: number; activeIndicator: boolean; showWindows: boolean; maxWindowIcons: number; perMonitor: boolean };
    clock: { showIcon: boolean; showDate: boolean; showSeconds: boolean };
    scrollActions: { workspaces: boolean; volume: boolean; brightness: boolean };
    popouts: { activeWindow: boolean; tray: boolean; statusIcons: boolean };
  };
  dashboard: {
    /** Ordered dashboard tabs; mirrors the Rust Dashboard.sections field. */
    sections?: string[];
    enabled: boolean; showOnHover: boolean; dragThreshold: number; resourceUpdateInterval: number;
    /** The screen edge the dashboard opens from. */
    side: "left" | "right" | "top" | "bottom";
    /** The lyrics island, how its lyrics move, and the dashboard's size (1 = normal). */
    lyrics: boolean; lyricsAnimation: LyricsAnimation; scale: number;
    /** The lyrics server: `auto` asks them all. */
    lyricsSource?: LyricsSource;
    /** How the playing song looks: the cover filling the card, or round. */
    mediaStyle?: "front" | "classic";
    /** Arrangement of the Performance page gauges. */
    performanceStyle?: "rings" | "tiles" | "caelestia";
    /** Cards of the Performance page's Caelestia layout. */
    performanceCards?: string[];
    /** Parts of the Weather page beside the current weather. */
    weatherSections?: string[];
    /** Arrangement of the main Dashboard page. */
    layoutStyle?: "classic" | "showcase" | "compact";
    /** Widgets shown on the main Dashboard page. */
    widgets?: {
      weather: boolean; profile: boolean; clock: boolean; calendar: boolean;
      resources: boolean; media: boolean; shelf: boolean; bongo: boolean;
    };
    /** Which side the media column takes. */
    mediaPosition?: "left" | "right";
    /** Widget sizes and gaps, 1 = normal. */
    mediaScale?: number; calendarScale?: number; bongoScale?: number; spacing?: number;
    /** Card paint, opacity, blur, corner rounding and motion. */
    cardStyle?: "theme" | "glass" | "elevated" | "outline";
    opacity?: number; blur?: number; rounding?: number;
    animations?: boolean; responsive?: boolean;
    /** Where the bongo cat sits and whether its frames move. */
    bongoPosition?: "footer" | "media"; bongoAnimation?: boolean; hoverTabs?: boolean;
    /** Custom BongoCat image or animated GIF; empty restores the bundled mascot. */
    bongoAvatar?: string;
  };
  launcher: {
    enabled: boolean; showOnHover: boolean; dragThreshold: number;
    /** The screen edge the launcher opens from. */
    side: "left" | "right" | "top" | "bottom";
    actionPrefix: string; hotkey: string; enableCalculator: boolean;
    galleryStyle: "cinematic" | "minimal" | "neon";
    galleryAnimation: boolean;
    /** Keys that run a command (`wallpaper` → `ctrl+shift+w`). */
    shortcuts?: Record<string, string>;
    /** What Win+1 … Win+9 do; Ctrl+Win+number does the other. */
    winNumbers?: "apps" | "desktops";
    /** Settings has been opened once (its launcher button stops glowing). */
    settingsSeen?: boolean;
    /** Apps that lead the start menu, and apps it leaves out. */
    favouriteApps?: string[];
    hiddenApps?: string[];
  };
  osd: {
    enabled: boolean; hideDelay: number; enableBrightness: boolean; enableMicrophone: boolean;
    /** Each app's volume beside the main one. */
    enableMixer?: boolean;
    /** Notices for low battery, sound output and lock keys. */
    notices?: boolean;
    /** Say which song starts. */
    nowPlaying?: boolean;
    /** Clicking the bar's volume icon opens the mixer instead of muting. */
    volumeIconOpensMixer?: boolean;
    /** Where along the edge the sliders come out. */
    position?: "top" | "center" | "bottom";
  };
  session: {
    enabled: boolean; dragThreshold: number; hotkey: string;
    /** Ask before shutting down or restarting, in Norbanner's own UI. */
    confirmPower?: boolean;
  };
  /** Minutes without input before each step; 0 for never. */
  idle?: {
    lockAfter?: number;
    screenOffAfter?: number;
    sleepAfter?: number;
    notWhilePlaying?: boolean;
    notWhileCharging?: boolean;
  };
  controlCenter: {
    enabled: boolean;
    corner: "topLeft" | "topRight" | "bottomLeft" | "bottomRight";
    style: "glassDark" | "glassLight" | "white" | "neon" | "theme";
    offsetX: number;
    offsetY: number;
    openDelay: number;
    hideDelay: number;
  };
  quickActions?: {
    /** The Notification Center in the corner opposite the Control Center. */
    notificationsEnabled?: boolean;
    /** A popup of Norbanner's own for a new notification. */
    notificationPopups?: boolean;
    popupSeconds?: number;
    popupStack?: number;
    mutedApps?: string[];
    hideWindowsBanners?: boolean;
  };
  services: {
    useTwelveHourClock: boolean; maxVolume: number; audioIncrement: number;
    brightnessIncrement: number; weatherLocation: string; useFahrenheit: boolean;
  };
  paths: { wallpaperDir: string };
  /** Norbanner's own desktop; its widgets are arranged on the desktop itself. */
  desktop: {
    enabled: boolean;
    /** Desktop icon size preset. */
    iconSize?: DesktopIconSize;
    /** Custom desktop icon size, in logical pixels (16–64). */
    customIconSize?: number;
    /** Draw the wallpaper behind the desktop (off shows the real one). */
    wallpaper?: boolean;
    /** Read the colours from the screen itself instead of the wallpaper file. */
    sampleScreen?: boolean;
    /** What an icon does under the pointer. */
    hoverEffect?: HoverEffect;
    /** Folders in the theme's colours instead of Windows' yellow. */
    themedFolders?: boolean;
    /** Themed folders as clear glass over the blurred wallpaper. */
    glassFolders?: boolean;
    /** Show the files and shortcuts of the Desktop folder. */
    icons?: boolean;
    /** The GIF or video that plays as the wallpaper; empty for none. */
    liveWallpaper?: string;
    /** What each screen has of its own, by its number ("1", "2"…). */
    screens?: Record<string, { wallpaper?: string; music?: string }>;
    /** What does not fit on the main screen goes to the others. */
    spread?: boolean;
    /** The word being sung over a gradient, in place of the wallpaper. */
    musicWallpaper?: boolean;
    /** Its colours: `song`, `theme` or `own`. */
    musicColor?: string;
    /** The user's own, at each side of the gradient (`#rrggbb`). */
    musicLeft?: string;
    musicRight?: string;
    arrange?: "free" | "categories";
    widgets?: DeskWidget[];
    themes?: DeskTheme[];
  };
}

/** A nested partial: only what changes is sent; objects merge on save. */
export type Patch<T> = { [K in keyof T]?: T[K] extends unknown[] ? T[K] : T[K] extends object ? Patch<T[K]> : T[K] };

/** Applies `patch` to `config` the way `norbanner_config::patch` merges it. */
export function merge<T>(config: T, patch: Patch<T>): T {
  const out: Record<string, unknown> = { ...(config as Record<string, unknown>) };
  for (const [key, value] of Object.entries(patch as Record<string, unknown>)) {
    const current = out[key];
    out[key] = value !== null && typeof value === "object" && !Array.isArray(value)
      && current !== null && typeof current === "object" && !Array.isArray(current)
      ? merge(current, value as Patch<typeof current>)
      : value;
  }
  return out as T;
}

export type Palette = Record<string, string>;

export const loadConfig = () => invoke<Config>("get_config");
export const defaultConfig = () => invoke<Config>("default_config");
/** The connected monitors, with the stable ids `bar.monitors` stores. */
export const listMonitors = () => invoke<MonitorInfo[]>("list_monitors");
export const saveConfig = (patch: Patch<Config>) => invoke<Config>("set_config", { patch });
/** `live`: the animated wallpaper, whose colours count while it plays. */
export const schemePreview = (theme: Config["theme"], live: string) => invoke<Palette>("scheme_preview", { theme, live });
/** Windows' open dialog for an image; the path, or null when cancelled. */
export const pickLogo = (filter: string) => invoke<string | null>("pick_logo", { filter });
/** A picture, GIF or video for the wallpaper, and whether it moves (the shell
 * plays those; Windows shows the others). */
export const pickWallpaper = (filter: string) => invoke<{ path: string; moves: boolean } | null>("pick_wallpaper", { filter });
export const pickAnimation = (filter: string) => invoke<string | null>("pick_animation", { filter });
/** A small data URI of a picture or video on the computer. */
export const mediaPreview = (path: string) => invoke<string | null>("media_preview", { path });
export const pickFolder = () => invoke<string | null>("pick_folder");
/** The folder `>wallpaper` lists: the chosen one, one that is gone, or the
 * user's pictures while none is chosen. */
export interface WallpaperFolder { kind: "chosen" | "missing" | "pictures"; path: string; count: number }
export const wallpaperFolder = (configured: string) => invoke<WallpaperFolder>("wallpaper_folder", { configured });
/** Sets an image file from the computer as the wallpaper. */
export const applyWallpaperFile = async (path: string) => {
  await invoke<void>("apply_wallpaper_file", { path });
  wallpaperRequest = undefined;
  wallpaperSelectionRequest = undefined;
};
/** Whether Wallpaper Engine owns the visible wallpaper. */
export const wallpaperEngineRunning = () => invoke<boolean>("wallpaper_engine_running");
/** Puts Windows' own desktop back (a solid colour). */
export const clearWallpaper = async () => {
  await invoke<void>("clear_wallpaper");
  wallpaperRequest = undefined;
  wallpaperSelectionRequest = undefined;
};
/** What a setup file has. */
export interface SetupInfo { path: string; theme: boolean; oneScreen: boolean; wallpaper: boolean; moves: boolean; widgets: number; screens: string[] }
/** Asks where and saves the whole setup there, or only its look, or only one `screen`'s; null when cancelled. `engine`:
 * Wallpaper Engine's wallpaper is not in it. */
export const saveSetup = (filter: string, name: string, theme: boolean, screen: number | null = null) => invoke<{ path: string; engine: boolean } | null>("save_setup", { filter, name, theme, screen });
/** Asks for a setup file and says what is in it, changing nothing. */
export const pickSetup = (filter: string) => invoke<SetupInfo | null>("pick_setup", { filter });
/** `screen`: only that one takes the wallpaper and widgets; null for everything. */
export const loadSetup = (path: string, screen: number | null = null) => invoke<{ config: Config; missingFonts: string[] }>("load_setup", { path, screen });
/** A template in the `templates` folder of the project's repository. */
export interface Template { file: string; name: string; size: number; preview: string | null }
/** Reads the list from GitHub: only when the user asks. */
export const listTemplates = () => invoke<Template[]>("list_templates");
export const templatePreview = (file: string) => invoke<string>("template_preview", { file });
/** Downloads a template and says what is in it, changing nothing. */
export const fetchTemplate = (file: string) => invoke<SetupInfo>("fetch_template", { file });
/** How everything was before a large change (`why`), at `when` (milliseconds). */
export interface Moment { when: number; why: "import" | "template" | "theme" | "back" | "manual"; name: string }
/** The moments to go back to, the last one first. */
export const listHistory = () => invoke<Moment[]>("list_history");
/** Keeps how everything is now: on request, or before a desktop `theme` is put on. */
export const keepMoment = (theme: string | null = null) => invoke<void>("keep_moment", { theme });
/** Puts everything as it was then. `pictureGone`: its wallpaper is not on this computer any more. */
export const returnTo = (when: number) => invoke<{ config: Config; pictureGone: boolean }>("return_to", { when });
/** The font families installed on the computer. */
export const listFonts = () => invoke<string[]>("list_fonts");
/** A data URI preview of the image at `path`, or null if it cannot be shown. */
export const logoPreview = (path: string, cover: boolean) => invoke<string | null>("logo_preview", { path, cover });
export const getAutostart = () => invoke<boolean>("get_autostart");
export const setAutostart = (enabled: boolean) => invoke<void>("set_autostart", { enabled });

export interface UpdateInfo {
  version: string;
  /** Release page with the notes, if the manifest has one. */
  notes: string | null;
}

/** Resolves to the newer version available, or null when up to date. */
export const checkUpdate = () => invoke<UpdateInfo | null>("check_update");
export const installUpdate = () => invoke<void>("install_update");
export const openReleaseNotes = (url: string) => invoke<void>("open_release_notes", { url });
/** Fixed project URL, opened only when the user asks. */
export const openRepository = () => invoke<void>("open_repository");
/** Puts the desktop in edit mode (the shell must be running). */
export const editDesktop = () => invoke<void>("edit_desktop");
export const claudeStatusCommand = () => invoke<string>("claude_status_command");

let wallpaperRequest: Promise<string | null> | undefined;
/** One bounded native read per Settings process, including React StrictMode. */
export const loadWallpaperPreview = () =>
  wallpaperRequest ??= invoke<string | null>("wallpaper_preview").catch(() => null);
/** Reads the wallpaper again next time (it may have changed outside Settings). */
export const forgetWallpaperPreview = () => { wallpaperRequest = undefined; wallpaperSelectionRequest = undefined; };
let wallpaperSelectionRequest: Promise<number | null> | undefined;
/** Share overlapping reads from StrictMode or quick section navigation. */
export const loadWallpaperSelection = () => {
  if (wallpaperSelectionRequest) return wallpaperSelectionRequest;
  const request = invoke<number | null>("wallpaper_selection").finally(() => {
    if (wallpaperSelectionRequest === request) wallpaperSelectionRequest = undefined;
  });
  wallpaperSelectionRequest = request;
  return request;
};
export const applyWallpaper = async (id: number, preview: string) => {
  await invoke<void>("apply_wallpaper", { id });
  // Original images stay in native storage; Settings uses only the small preview.
  wallpaperRequest = Promise.resolve(preview);
  wallpaperSelectionRequest = undefined;
};
