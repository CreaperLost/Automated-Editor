import { create } from "zustand";

/** The pages of the Settings window (UI-15), in the order its side list shows them. */
export const SETTINGS_PAGES = ["general", "accounts", "agents", "presets", "shortcuts"] as const;
export type SettingsPage = (typeof SETTINGS_PAGES)[number];

interface SettingsWindowStore {
  /** The page shown; null while Settings is closed. */
  page: SettingsPage | null;
  /** On the Presets page, the preset whose edit page (UI-16) is open; null for the list. */
  preset: string | null;
  openSettings: (page: SettingsPage) => void;
  /** Opens Settings at preset `name`'s edit page, or at the list with null. */
  openPreset: (name: string | null) => void;
  closeSettings: () => void;
}

/** Which page of Settings is open: File's entries, the Agent panel and the Preset menu open it. */
export const useSettingsWindow = create<SettingsWindowStore>((set) => ({
  page: null,
  preset: null,
  openSettings: (page) => set({ page, preset: null }),
  openPreset: (preset) => set({ page: "presets", preset }),
  closeSettings: () => set({ page: null, preset: null }),
}));
