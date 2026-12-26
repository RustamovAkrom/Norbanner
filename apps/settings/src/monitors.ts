import { useEffect, useState } from "react";
import { availableMonitors, getCurrentWindow } from "@tauri-apps/api/window";
import type { Config } from "./config";

export interface Screen { number: number; width: number; height: number }
interface Monitor { size: { width: number; height: number }; position: { x: number; y: number } }

/** In the order the shell numbers them: the main one first (it has the point
 * 0,0), then from left to right. */
export function screenOrder<T>(screens: T[], place: (screen: T) => Monitor): T[] {
  const other = ({ position: { x, y }, size }: Monitor) => Number(!(x <= 0 && y <= 0 && x + size.width > 0 && y + size.height > 0));
  return [...screens].sort((one, two) => {
    const [a, b] = [place(one), place(two)];
    return other(a) - other(b) || a.position.x - b.position.x || a.position.y - b.position.y;
  });
}

/** The screens with the numbers the shell gives them. */
export function numbered(monitors: Monitor[]): Screen[] {
  return screenOrder(monitors, (monitor) => monitor)
    .map(({ size }, number) => ({ number, width: size.width, height: size.height }));
}

/** The screens connected now; looked at again when the window is back in front. */
export function useScreens(): Screen[] {
  const [screens, setScreens] = useState<Screen[]>([]);
  useEffect(() => {
    let alive = true;
    let stop: (() => void) | undefined;
    const look = () => availableMonitors().then((found) => { if (alive) setScreens(numbered(found)); }).catch(() => {});
    void look();
    getCurrentWindow().onFocusChanged(({ payload }) => { if (payload) void look(); })
      .then((unlisten) => { if (alive) stop = unlisten; else unlisten(); }).catch(() => {});
    return () => { alive = false; stop?.(); };
  }, []);
  return screens;
}

/** The wallpaper only `number` shows; empty when it is the shared one. */
export const ownWallpaper = (config: Config, number: number) =>
  number === 0 ? "" : config.desktop.screens?.[String(number)]?.wallpaper ?? "";
