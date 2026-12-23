import { create } from "zustand";

/** The pages of the Clean up panel (UI-29), in order. */
export const CLEANUP_PAGES = {
  jumpCuts: "Jump cuts",
  noises: "Mouth noises",
  joins: "Joins",
  zoom: "Zoom",
} as const;

export type CleanupPage = keyof typeof CLEANUP_PAGES;

export const isCleanupPage = (id: string): id is CleanupPage => id in CLEANUP_PAGES;

/** Which page of Clean up is open; the same one in every screen. */
export const useCleanupPage = create<{ page: CleanupPage; setPage: (page: CleanupPage) => void }>((set) => ({
  page: "jumpCuts",
  setPage: (page) => set({ page }),
}));
