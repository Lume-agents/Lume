import type { LiveWallpaper } from "$lib/domain";

export type WallpaperSceneId = Exclude<LiveWallpaper["scene"], "none">;

/** The scenes a saved preference may name. Kept apart from the scenes themselves, which only load once drawn. */
export const wallpaperSceneIds: WallpaperSceneId[] = ["studio", "skyline", "ridge", "coast", "camp", "orbit", "pond", "aurora", "valley", "contours"];

export const defaultLiveWallpaper: LiveWallpaper = { scene: "none", strength: 70, texture: "dots", motion: true, themed: true, reactive: true };
export const weakestWallpaper = 20;

export function normalizeLiveWallpaper(value: Partial<LiveWallpaper> | undefined): LiveWallpaper {
  const flag = (input: unknown) => (typeof input === "boolean" ? input : true);
  return {
    scene: wallpaperSceneIds.find((id) => id === value?.scene) ?? "none",
    strength: Number.isFinite(value?.strength) ? Math.max(weakestWallpaper, Math.min(100, Math.round(value!.strength!))) : defaultLiveWallpaper.strength,
    texture: value?.texture === "pixels" ? "pixels" : "dots",
    motion: flag(value?.motion),
    themed: flag(value?.themed),
    reactive: flag(value?.reactive),
  };
}
