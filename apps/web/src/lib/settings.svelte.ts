// User preferences, kept in localStorage (per-device convenience only).

import { parseSettings, type Settings } from "./preferences";

export type { Settings } from "./preferences";

const KEY = "fastscan.settings.v1";

function load(): Settings {
  try {
    const raw = localStorage.getItem(KEY);
    return parseSettings(raw ? JSON.parse(raw) : undefined);
  } catch {
    return parseSettings(undefined);
  }
}

const state = $state<Settings>(load());

export const settings = {
  get value(): Settings {
    return state;
  },
  update(patch: Partial<Settings>): void {
    Object.assign(state, patch);
    try {
      localStorage.setItem(KEY, JSON.stringify(state));
    } catch {
      // Storage can be unavailable (private mode); keep the in-memory value.
    }
  },
};
