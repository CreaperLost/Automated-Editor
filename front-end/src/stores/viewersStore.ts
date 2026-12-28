import { create } from "zustand";
import { api } from "../lib/ipc";
import { errorMessage } from "../lib/format";
import type { ViewersView } from "../lib/types";
import { useProjectStore } from "./projectStore";
import { listenTo } from "../lib/windowSync";

/** Where real viewers left the posted video, and the retention review's guesses (VIEW-1). */
interface ViewersStore {
  view: ViewersView | null;
  fetching: boolean;
  error: string | null;
  refresh: () => Promise<void>;
  /** Asks YouTube (a few seconds): `link`, else the newest upload of the video. */
  fetch: (link?: string) => Promise<void>;
}

let generation = 0;

export const useViewersStore = create<ViewersStore>((set) => ({
  view: null,
  fetching: false,
  error: null,
  refresh: async () => {
    const handle = useProjectStore.getState().openedProject?.projectHandle;
    const mine = ++generation;
    if (!handle) return set({ view: null, error: null });
    try {
      const view = await api.publishViewers(handle);
      if (mine === generation) set({ view });
    } catch {
      if (mine === generation) set({ view: null });
    }
  },
  fetch: async (link) => {
    const handle = useProjectStore.getState().openedProject?.projectHandle;
    if (!handle) return;
    const mine = ++generation;
    set({ fetching: true, error: null });
    try {
      const view = await api.publishViewersFetch(handle, link);
      if (mine === generation) set({ view, fetching: false });
    } catch (error) {
      if (mine === generation) set({ fetching: false, error: errorMessage(error) });
    }
  },
}));

/** Keeps the marks where they play: at each revision (a cut moves them) and when the agent reads them. */
export function startViewersSync(): () => void {
  const refresh = () => void useViewersStore.getState().refresh();
  let handle: string | undefined;
  let revision: number | undefined;
  const follow = () => {
    const project = useProjectStore.getState().openedProject;
    if (project?.projectHandle === handle && project?.revision === revision) return;
    if (project?.projectHandle !== handle) useViewersStore.setState({ view: null, error: null });
    handle = project?.projectHandle;
    revision = project?.revision;
    refresh();
  };
  follow();
  const unsubscribe = useProjectStore.subscribe(follow);
  const unlisten = listenTo("aeroedits-viewers", refresh);
  return () => {
    unsubscribe();
    unlisten();
  };
}
