import { useEffect, useState } from "react";
import { Card, Row, Segmented, Toggle } from "./controls";
import { ColourPicker } from "./ColourEditor";
import { canUndoSetup, loadSetup, pickAnimation, pickFolder, pickSetup, saveSetup, undoSetup, wallpaperFolder, type Config, type Patch, type SetupInfo, type WallpaperFolder } from "./config";
import type { Texts } from "./i18n";

interface Props { t: Texts; config: Config; change: (patch: Patch<Config>) => void }

interface SetupProps {
  t: Texts;
  /** Saves what was just changed, before the setup is read or replaced. */
  settle: () => Promise<void>;
  /** Another setup is in place. */
  onLoaded: (config: Config) => void;
}

/** The whole setup in one file: to keep it, or take it to another computer. */
export function SetupCard({ t, settle, onLoaded }: SetupProps) {
  const [busy, setBusy] = useState(false);
  const [found, setFound] = useState<SetupInfo | null>(null);
  const [undo, setUndo] = useState(false);
  const [said, setSaid] = useState<{ text: string; failed?: boolean }>({ text: "" });
  useEffect(() => { canUndoSetup().then(setUndo).catch(() => {}); }, []);

  const run = async (action: () => Promise<string>) => {
    setBusy(true);
    setSaid({ text: "" });
    try {
      setSaid({ text: await action() });
    } catch (e) {
      setSaid({ failed: true, text: String(e) === "newer" ? t.setupNewer : t.setupError.replace("{error}", String(e)) });
    } finally {
      setBusy(false);
    }
  };
  const save = () => run(async () => {
    await settle();
    const saved = await saveSetup(t.setupFiles, t.setupName);
    if (!saved) return "";
    return [t.setupSaved.replace("{path}", saved.path), saved.engine ? t.setupEngine : ""].join(" ");
  });
  const choose = () => run(async () => { setFound(await pickSetup(t.setupFiles)); return ""; });
  const load = ({ path }: SetupInfo) => run(async () => {
    await settle();
    const { config, missingFonts, leftOut } = await loadSetup(path);
    setFound(null);
    setUndo(true);
    onLoaded(config);
    return [
      t.setupLoaded,
      leftOut ? t.setupLeftOut.replace("{count}", String(leftOut)) : "",
      missingFonts.length ? t.setupFonts.replace("{fonts}", missingFonts.join(", ")) : "",
    ].join(" ");
  });
  const goBack = () => run(async () => {
    await settle();
    onLoaded(await undoSetup());
    setUndo(false);
    return t.setupUndone;
  });

  const summary = found && [
    fileName(found.path),
    found.moves ? t.setupHasVideo : found.wallpaper ? t.setupHasPicture : "",
    t.setupHasWidgets.replace("{count}", String(found.widgets)),
    found.screens.map((s) => s.replace(/x/g, "×").replace(/\+/g, " + ")).join(", "),
  ].filter(Boolean).join(" · ");
  return <Card id="wallpaper-setup" title={t.setup} hint={t.setupHint}>
    <div className="folder-status" data-kind={said.failed ? "missing" : undefined} role="status">
      {busy ? t.setupBusy : found && !said.failed ? <><strong>{summary}</strong><br />{t.setupAsk}</> : said.text.trim() || t.setupPrivacy}
    </div>
    <div className="folder-actions">
      {found ? <>
        <button type="button" className="text-link" disabled={busy} onClick={() => setFound(null)}>{t.setupCancel}</button>
        <button type="button" className="tonal-button" disabled={busy} onClick={() => void load(found)}>{t.setupLoad}</button>
      </> : <>
        {undo ? <button type="button" className="text-link" disabled={busy} onClick={() => void goBack()}>{t.setupUndo}</button> : null}
        <button type="button" className="tonal-button" disabled={busy} onClick={() => void choose()}>{t.setupChoose}</button>
        <button type="button" className="tonal-button" disabled={busy} onClick={() => void save()}>{t.setupSave}</button>
      </>}
    </div>
  </Card>;
}

/** The video or GIF the desktop plays: chosen by hand, one thing at a time
 * with the picture. */
export function AnimatedWallpaper({ t, config, change }: Props) {
  const playing = config.desktop.liveWallpaper ?? "";
  const set = (liveWallpaper: string) => change({ desktop: liveWallpaper ? { liveWallpaper, musicWallpaper: false } : { liveWallpaper } });
  return <Card id="wallpaper-animated" title={t.wallpaperAnimated} hint={t.wallpaperAnimatedHint}>
    <div className="folder-status" title={playing || undefined}>{playing ? fileName(playing) : t.hotkeyNone}</div>
    <div className="folder-actions">
      {playing ? <button type="button" className="text-link" onClick={() => set("")}>{t.wallpaperAnimatedOff}</button> : null}
      <button type="button" className="tonal-button"
        onClick={() => { pickAnimation(t.wallpaperFiles).then((path) => { if (path) set(path); }).catch(() => {}); }}>
        {t.wallpaperAnimatedChoose}
      </button>
    </div>
  </Card>;
}

/** The word being sung, over a gradient that turns with the hits. */
export function MusicalWallpaper({ t, config, change }: Props) {
  const [right, setRight] = useState(true);
  const { musicWallpaper = false, musicColor = "song", musicLeft, musicRight } = config.desktop;
  const own = musicColor === "own";
  const from = musicLeft || "#1c0204";
  const to = musicRight || "#e5141e";
  const set = (left: string, end: string) => change({ desktop: { musicColor: "own", musicLeft: left, musicRight: end } });
  return <Card id="wallpaper-music" title={t.wallpaperMusic} hint={t.wallpaperMusicHint}>
    <Row label={t.wallpaperMusicOn} hint={t.wallpaperMusicOnHint}>
      <Toggle label={t.wallpaperMusicOn} checked={musicWallpaper}
        onChange={(on) => change({ desktop: { musicWallpaper: on } })} />
    </Row>
    <Row label={t.wallpaperMusicColour}>
      <Segmented label={t.wallpaperMusicColour} value={own ? "own" : musicColor === "theme" ? "theme" : "song"}
        options={[
          { value: "song", label: t.wallpaperMusicSong },
          { value: "theme", label: t.wallpaperMusicTheme },
          { value: "own", label: t.wallpaperMusicOwn },
        ]}
        onChange={(source) => source === "own" ? set(from, to) : change({ desktop: { musicColor: source } })} />
    </Row>
    {own ? <div className="gradient-editor">
      <div className="gradient-strip" style={{ background: `linear-gradient(90deg, ${from}, ${to})` }} aria-hidden="true" />
      <Segmented label={t.wallpaperMusicColour} value={right ? "right" : "left"}
        options={[{ value: "left", label: t.wallpaperMusicLeft }, { value: "right", label: t.wallpaperMusicRight }]}
        onChange={(side) => setRight(side === "right")} />
      <ColourPicker key={String(right)} t={t} label={right ? t.wallpaperMusicRight : t.wallpaperMusicLeft}
        value={(right ? to : from).toLowerCase()} onChange={(colour) => right ? set(from, colour) : set(colour, to)} />
    </div> : null}
  </Card>;
}

/** Where the launcher's `>wallpaper` looks, and whether it has been chosen. */
export function WallpaperFolderCard({ t, config, change }: Props) {
  const configured = config.paths.wallpaperDir;
  const [folder, setFolder] = useState<WallpaperFolder | null>(null);
  useEffect(() => {
    let alive = true;
    wallpaperFolder(configured).then((found) => { if (alive) setFolder(found); }).catch(() => {});
    return () => { alive = false; };
  }, [configured]);
  const text = !folder ? "…"
    : (folder.kind === "chosen" ? t.folderFiles : folder.kind === "missing" ? t.folderMissing : t.folderUnset)
      .replace("{path}", folder.path).replace("{count}", String(folder.count));
  const set = (wallpaperDir: string) => change({ paths: { wallpaperDir } });
  return <Card id="wallpaper-dir" title={t.wallpaperDir} hint={t.wallpaperDirHint}>
    <div className="folder-status" data-kind={folder?.kind} role="status">{text}</div>
    <div className="folder-actions">
      {configured ? <button type="button" className="text-link" onClick={() => set("")}>{t.folderDefault}</button> : null}
      <button type="button" className="tonal-button"
        onClick={() => { pickFolder().then((path) => { if (path) set(path); }).catch(() => {}); }}>
        {t.folderChoose}
      </button>
    </div>
  </Card>;
}

const fileName = (path: string) => path.split(/[\\/]/).pop() || path;
