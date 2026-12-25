import { create } from "zustand";
import { api } from "../lib/ipc";
import type { HomeVideo } from "../lib/types";
import { samePath } from "../lib/home";
import { useProjectStore } from "./projectStore";

const HIDDEN_KEY = "aeroedits.homeHidden";

function loadHidden(): string[] {
  try {
    const stored: unknown = JSON.parse(window.localStorage.getItem(HIDDEN_KEY) ?? "[]");
    return Array.isArray(stored) ? stored.filter((p): p is string => typeof p === "string") : [];
  } catch {
    return [];
  }
}

interface HomeStore {
  /** Null until read once; kept while other sections show, so Home comes back at once. */
  videos: HomeVideo[] | null;
  error?: string;
  /** Videos taken off Home: the projects stay on disk. */
  hidden: string[];
  refresh: () => Promise<void>;
  setHidden: (path: string, hidden: boolean) => void;
}

let latest = 0;

export const useHome = create<HomeStore>((set, get) => ({
  videos: null,
  hidden: loadHidden(),
  refresh: async () => {
    const call = ++latest;
    try {
      const videos = await api.homeVideos(useProjectStore.getState().recentProjects);
      if (call === latest) set({ videos, error: undefined });
    } catch (err) {
      if (call === latest) set({ error: String(err) });
    }
  },
  setHidden: (path, hide) => {
    const hidden = get().hidden.filter((p) => !samePath(p, path));
    if (hide) hidden.push(path);
    try {
      window.localStorage.setItem(HIDDEN_KEY, JSON.stringify(hidden));
    } catch {
      // Not remembering it is harmless.
    }
    set({ hidden });
  },
}));
