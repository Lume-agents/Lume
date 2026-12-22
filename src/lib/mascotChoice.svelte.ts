import { listen } from "@tauri-apps/api/event";
import type { Preferences } from "$lib/domain";
import { normalizeMascot, type MascotVariant } from "$lib/effortMood";
import { loadPreferences } from "$lib/lume";

/** The mascot chosen in Appearance, shared by everything in this window that draws it. */
export const mascotChoice = $state<{ variant: MascotVariant }>({ variant: "new" });

let following = false;

/** Reads the saved choice once and keeps up with changes made in any window. */
export function followMascotChoice() {
  if (following || typeof window === "undefined" || !("__TAURI_INTERNALS__" in window)) return;
  following = true;
  void loadPreferences().then((preferences) => (mascotChoice.variant = normalizeMascot(preferences.mascot)));
  void listen<Preferences>("lume://preferences-changed", ({ payload }) => {
    mascotChoice.variant = normalizeMascot(payload.mascot);
  }).catch(() => undefined);
}

/** The phone mirrors the computer's choice when it reads its appearance. */
export function useMascot(value: unknown) {
  mascotChoice.variant = normalizeMascot(value);
}
