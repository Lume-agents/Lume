import type { MascotVariant } from "$lib/effortMood";
import type { Surface } from "./surface";

export interface SceneSetup {
  cols: number;
  rows: number;
  /** Dark backdrops see the scene at night, light ones by day. */
  dark: boolean;
  mascot: MascotVariant;
  /** Columns on the left with a panel over them. Who lives in the scene stays out from under it. */
  side?: number;
}

/** What happens around the wallpaper. The first two ease between 0 and 1, so a scene never jumps. */
export interface Mood {
  /** Agents at work. */
  busy: number;
  /** An agent is waiting for an answer or an approval. */
  asking: number;
  /** How many agents are working right now. */
  agents: number;
  /** Local time of day, in minutes, for the clocks. */
  minutes: number;
}

export interface Scene {
  /** What never moves; painted once. */
  still(surface: Surface): void;
  /** What moves, painted over a copy of the still picture. Depends only on `time` (seconds) and `mood`. */
  live(surface: Surface, time: number, mood: Mood): void;
}

export type SceneFactory = (setup: SceneSetup) => Scene;
