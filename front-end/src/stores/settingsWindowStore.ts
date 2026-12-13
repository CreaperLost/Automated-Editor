import { create } from "zustand";

/** The pages of the Settings window (UI-15), in the order its side list shows them. */
export const SETTINGS_PAGES = ["general", "accounts", "agents", "presets", "shortcuts"] as const;
export type SettingsPage = (typeof SETTINGS_PAGES)[number];

interface SettingsWindowStore {
  /** The page shown; null while Settings is closed. */
  page: SettingsPage | null;
  openSettings: (page: SettingsPage) => void;
  closeSettings: () => void;
}

/** Which page of Settings is open: File's entries, the Agent panel and the Preset menu open it. */
export const useSettingsWindow = create<SettingsWindowStore>((set) => ({
  page: null,
  openSettings: (page) => set({ page }),
  closeSettings: () => set({ page: null }),
}));
