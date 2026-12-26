import { useEffect, useState } from "react";
import { Card, Row, Segmented, Toggle } from "./controls";
import { ColourPicker } from "./ColourEditor";
import { mediaPreview, pickAnimation, pickFolder, pickWallpaper, wallpaperFolder, type Config, type Patch, type WallpaperFolder } from "./config";
import { ownWallpaper, useScreens, type Screen } from "./monitors";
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

/** A wallpaper for each screen: the main one shows the shared one, and each of
 * the others that one or its own. */
export function ScreenWallpapers({ t, config, change, shared }: Props & { shared: string | null }) {
  const screens = useScreens();
  const set = (number: number, wallpaper: string) => change({ desktop: { screens: { [number]: { wallpaper, music: "" } } } });
  return <Card id="wallpaper-screens" title={t.screenWallpapers} hint={t.screenWallpapersHint}>
    {screens.length > 1 ? <div className="screen-grid">
      {screens.map((screen) => <ScreenTile key={screen.number} t={t} screen={screen} shared={shared}
        own={ownWallpaper(config, screen.number)} musical={config.desktop.screens?.[String(screen.number)]?.music === "on"} set={(path) => set(screen.number, path)} />)}
    </div> : <div className="folder-status share-status">{t.screenOnlyOne}</div>}
  </Card>;
}

function ScreenTile({ t, screen, shared, own, musical, set }: { t: Texts; screen: Screen; shared: string | null; own: string; musical: boolean; set: (path: string) => void }) {
  const [preview, setPreview] = useState<string | null>(null);
  useEffect(() => {
    let alive = true;
    setPreview(null);
    if (own) mediaPreview(own).then((uri) => { if (alive) setPreview(uri); }).catch(() => {});
    return () => { alive = false; };
  }, [own]);
  const picture = own ? preview : shared;
  const name = t.screenNumber.replace("{number}", String(screen.number + 1));
  return <div className="screen-tile" role="group" aria-label={name}>
    <div className="screen-picture" style={{ aspectRatio: `${screen.width} / ${screen.height}`, backgroundImage: picture ? `url(${picture})` : undefined }}>
      <span>{screen.number + 1}</span>
    </div>
    <strong>{screen.number === 0 ? `${name} · ${t.screenMain}` : name}</strong>
    <small title={own || undefined}>{musical ? t.wallpaperMusic : own ? fileName(own) : screen.number === 0 ? t.screenMainHint : t.screenShared}</small>
    {screen.number === 0 ? null : <div className="screen-actions">
      <button type="button" className="tonal-button" aria-label={`${t.screenChoose} ${name}`}
        onClick={() => { pickWallpaper(t.wallpaperFiles).then((picked) => { if (picked) set(picked.path); }).catch(() => {}); }}>
        {t.screenChoose}
      </button>
      {own || musical ? <button type="button" className="text-link" onClick={() => set("")}>{t.screenSame}</button> : null}
    </div>}
  </div>;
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
