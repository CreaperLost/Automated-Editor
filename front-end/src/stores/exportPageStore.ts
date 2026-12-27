import { create } from "zustand";
import type { PublishPlace, PublishRelease } from "../lib/types";

/** 1: Export the file. 2: Upload (YouTube, TikTok, Instagram). */
export type ExportStepNumber = 1 | 2;

/** An upload an agent asks for; it waits for the user's button (PUB-4). */
export interface AskedUpload {
  target: string;
  file: string;
  release: PublishRelease;
  /** Where the agent asked it to go (STU-10). */
  places?: PublishPlace[];
}

export interface ExportPageView {
  projectHandle: string;
  /** What Export was clicked for: `video`, or shorts' and clips' ids. One of them has no list. */
  targets: string[];
  /** The one the page is about now. */
  target: string;
  step: ExportStepNumber;
  asked?: AskedUpload;
}

interface ExportPageStore {
  /** The page in place of the editor (UI-32); null while editing. */
  open: ExportPageView | null;
  /** Bumped when an agent wrote a package, so what is on screen reads it again. */
  changes: number;
  show: (projectHandle: string, targets: string[], step?: ExportStepNumber) => void;
  /** An agent's upload: step 2, on the video it asks for. Never uploads by itself. */
  ask: (projectHandle: string, asked: AskedUpload) => void;
  pick: (target: string) => void;
  setStep: (step: ExportStepNumber) => void;
  close: () => void;
}

export const useExportPage = create<ExportPageStore>((set) => ({
  open: null,
  changes: 0,
  show: (projectHandle, targets, step = 1) => set({ open: { projectHandle, targets, target: targets[0] ?? "video", step } }),
  ask: (projectHandle, asked) =>
    set((s) => {
      const targets = s.open?.projectHandle === projectHandle && s.open.targets.includes(asked.target) ? s.open.targets : [asked.target];
      return { changes: s.changes + 1, open: { projectHandle, targets, target: asked.target, step: 2, asked } };
    }),
  pick: (target) => set((s) => ({ open: s.open && { ...s.open, target } })),
  setStep: (step) => set((s) => ({ open: s.open && { ...s.open, step } })),
  close: () => set({ open: null }),
}));
