import { create } from "zustand";
import { api } from "../lib/ipc";
import { errorMessage, formatTime } from "../lib/format";
import type { NoteAnchor, NoteMark, NoteView } from "../lib/types";
import { useProjectStore } from "./projectStore";
import { listenTo } from "../lib/windowSync";
import { momentOf } from "../lib/shortNotes";
import { requestPanel } from "../components/layout/dockLayout";

/** The note being written: held to what played when it was started, whatever is cut meanwhile. */
export interface NoteDraft {
  /** Where it was started, on the edited timeline. */
  atUs: number;
  at: NoteAnchor;
  shape: NoteMark["shape"];
  mark: NoteMark | null;
  text: string;
  /** Written on a short or clip: its name and the time in it, told to the agent with the note. */
  short?: string;
}

interface NotesStore {
  /** The open project's notes, oldest first. */
  notes: NoteView[];
  draft: NoteDraft | null;
  error: string | null;
  /** Pauses and starts a note at `atUs`, else at the playhead. */
  start: (atUs?: number) => Promise<void>;
  change: (part: Partial<Pick<NoteDraft, "shape" | "mark" | "text">>) => void;
  cancel: () => void;
  save: () => Promise<void>;
  refresh: () => Promise<void>;
  edit: (id: string, text: string) => Promise<void>;
  close: (id: string, done: boolean) => Promise<void>;
  remove: (id: string) => Promise<void>;
  clearError: () => void;
}

let generation = 0;

const openHandle = () => useProjectStore.getState().openedProject?.projectHandle;

export const useNotesStore = create<NotesStore>((set, get) => {
  /** Shows the notes a call answers, unless a later call or another project came first. Says whether it worked. */
  const show = async (ask: (handle: string) => Promise<NoteView[]>): Promise<boolean> => {
    const mine = ++generation;
    const handle = openHandle();
    if (!handle) {
      set({ notes: [] });
      return false;
    }
    try {
      const notes = await ask(handle);
      if (mine === generation && openHandle() === handle) set({ notes, error: null });
      return true;
    } catch (err) {
      if (openHandle() === handle) set({ error: errorMessage(err) });
      return false;
    }
  };

  return {
    notes: [],
    draft: null,
    error: null,
    start: async (atUs) => {
      const { openedProject, isPlaying, applyPlaybackStatus } = useProjectStore.getState();
      if (!openedProject) return;
      const handle = openedProject.projectHandle;
      try {
        if (isPlaying) applyPlaybackStatus(await api.playbackPause(handle));
        if (atUs !== undefined) applyPlaybackStatus(await api.playbackSeek(handle, Math.round(atUs)));
        const moment = Math.round(atUs ?? useProjectStore.getState().currentTimeUs);
        // A short on show has its own time: the note is held to the recording under it.
        const short = openedProject.shorts?.find((s) => s.id === openedProject.shortView);
        const at = openedProject.shortView ? momentOf(openedProject, moment) : await api.projectNoteAnchor(handle, moment);
        if (!at) throw new Error("Nothing plays there to note");
        if (openHandle() !== handle) return;
        // Started again elsewhere, a note keeps its words; its mark was of the other picture.
        const had = get().draft;
        set({ draft: { atUs: moment, at, shape: had?.shape ?? "circle", mark: null, text: had?.text ?? "", short: short && `${short.take ? "Short" : "Clip"} "${short.title}" at ${formatTime(moment)}` }, error: null });
        requestPanel("preview");
      } catch (err) {
        set({ error: errorMessage(err) });
      }
    },
    change: (part) => {
      const { draft } = get();
      if (draft) set({ draft: { ...draft, ...part } });
    },
    cancel: () => set({ draft: null, error: null }),
    save: async () => {
      const { draft } = get();
      if (!draft?.text.trim()) return;
      // Kept until it is saved, so a failure loses no words.
      const saved = await show((handle) => api.projectNoteAdd(handle, draft.at, draft.short ? `${draft.short}: ${draft.text}` : draft.text, draft.mark));
      if (saved && get().draft?.at === draft.at) set({ draft: null });
    },
    refresh: async () => void (await show((handle) => api.projectNotes(handle))),
    edit: async (id, text) => void (await show((handle) => api.projectNoteEdit(handle, id, text))),
    close: async (id, done) => void (await show((handle) => api.projectNoteClose(handle, id, done))),
    remove: async (id) => void (await show((handle) => api.projectNoteDelete(handle, id))),
    clearError: () => set({ error: null }),
  };
});

/**
 * Keeps the notes current: when an agent closes one, and at each revision (a cut moves them).
 * Returns the unsubscribe.
 */
export function startNotesSync(): () => void {
  const refresh = () => void useNotesStore.getState().refresh();
  let handle: string | undefined;
  let revision: number | undefined;
  const follow = () => {
    const project = useProjectStore.getState().openedProject;
    if (project?.projectHandle === handle && project?.revision === revision) return;
    // Another project's notes leave at once.
    if (project?.projectHandle !== handle) useNotesStore.setState({ notes: [], draft: null, error: null });
    handle = project?.projectHandle;
    revision = project?.revision;
    refresh();
  };
  follow();
  const unsubscribe = useProjectStore.subscribe(follow);
  const unlisten = listenTo("aeroedits-notes-updated", refresh);
  return () => {
    unsubscribe();
    unlisten();
  };
}
