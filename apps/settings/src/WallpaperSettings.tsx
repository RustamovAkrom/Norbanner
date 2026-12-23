import { useEffect, useState } from "react";
import { Card, Row, Segmented, Toggle } from "./controls";
import { ColourPicker } from "./ColourEditor";
import { pickAnimation, pickFolder, wallpaperFolder, type Config, type Patch, type WallpaperFolder } from "./config";
import type { Texts } from "./i18n";

interface Props { t: Texts; config: Config; change: (patch: Patch<Config>) => void }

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
