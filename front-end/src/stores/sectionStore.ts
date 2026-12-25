import { create } from "zustand";
import type { Section } from "../lib/sections";
import { pausePlayback } from "../lib/playbackControl";

interface SectionStore {
  /** The section shown. The app opens on Home; a project that opens shows Edit. */
  section: Section;
  /** Shows a section. The open video stays open under it, paused. */
  go: (section: Section) => void;
}

export const useSection = create<SectionStore>((set) => ({
  section: "home",
  go: (section) => {
    if (section !== "edit") pausePlayback();
    set({ section });
  },
}));
