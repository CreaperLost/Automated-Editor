import { create } from "zustand";
import { errorMessage } from "../lib/format";
import { api } from "../lib/ipc";
import { EMPTY_DRAFT, FIRST, keepReferences, togglePicture, type DrawDraft } from "../lib/thumbnails";
import type { Photo, ThumbnailStudio } from "../lib/types";
import { useExportPage } from "./exportPageStore";

/** The page is about the full video: YouTube shows a short by a frame of it. */
const TARGET = "video";

/** The two boxes with a request: for new drawings, and for a change. */
export type RequestBox = "brief" | "change";

/** Who the picked pictures are for: new thumbnails, or the change to one. */
export type PicturesFor = "draft" | "edit";

/** What can be taken back, with one button. */
export type Undo = { text: string; kind: "removed"; id: string } | { text: string; kind: "used"; before: string | null };

interface ThumbnailStore {
  /** The project the rest belongs to. */
  handle: string | null;
  studio: ThumbnailStudio | null;
  photos: Photo[];
  /** The drawing shown large. Looking at one never makes it the thumbnail. */
  selected: string | null;
  draft: DrawDraft;
  /** What should be different on the selected one. */
  change: string;
  /** Pictures to put in with that change. */
  editPictures: string[];
  /** The box being improved. */
  improving: RequestBox | null;
  /** What stood in a box before it was improved; there while the improved text is in use. */
  before: Partial<Record<RequestBox, string>>;
  /** What is being drawn; it goes on while another page is open. */
  drawing: { count: number; change: boolean } | null;
  /** The picture of the library being changed. */
  changingPhoto: string | null;
  busy: boolean;
  error?: string;
  undo?: Undo;
  load: (handle: string) => Promise<void>;
  readPhotos: () => Promise<void>;
  select: (id: string) => void;
  edit: (draft: Partial<DrawDraft>) => void;
  setChange: (change: string) => void;
  pick: (id: string, into?: PicturesFor) => void;
  /** Has the text model rewrite a box's request, to read before drawing. */
  improve: (box: RequestBox, title: string) => Promise<void>;
  /** The user's own text again. */
  unimprove: (box: RequestBox) => void;
  /** Draws new ones, or with `change` changes the selected one. Paid. */
  draw: (title: string, change?: boolean) => Promise<void>;
  use: (id: string | null) => Promise<void>;
  remove: (id: string) => Promise<void>;
  takeBack: () => Promise<void>;
  addFile: () => Promise<void>;
  addFrame: (atUs: number) => Promise<void>;
  /** Adds to the library and picks it. */
  addPhoto: (add: () => Promise<Photo>, into?: PicturesFor) => Promise<boolean>;
  removePhoto: (id: string) => Promise<void>;
  changePhoto: (id: string, words: string) => Promise<boolean>;
  dismiss: () => void;
}

export const useThumbnails = create<ThumbnailStore>((set, get) => {
  /** Shows `studio` when its project is still the one on the page. */
  const show = (handle: string, studio: ThumbnailStudio, selected?: string) => {
    if (get().handle !== handle) return;
    set((s) => {
      const there = (id?: string | null) => !!id && studio.drawings.some((d) => d.id === id);
      const next = [selected, s.selected, studio.drawings.find((d) => d.inUse)?.id, studio.drawings[0]?.id].find(there);
      return { studio, selected: next ?? null };
    });
  };
  const put = (box: RequestBox, text: string) =>
    set((s) => (box === "brief" ? { draft: { ...s.draft, brief: text } } : { change: text }));
  /** Other pictures picked: what is typed goes on naming the same ones. */
  const repick = (s: ThumbnailStore, into: PicturesFor, pictures: string[]): Partial<ThumbnailStore> => {
    const box = into === "edit" ? "change" : "brief";
    const was = into === "edit" ? s.editPictures : s.draft.pictures;
    const keep = (text: string) => keepReferences(text, s.photos, was, pictures, FIRST[into]);
    const own = s.before[box];
    const before = own === undefined ? s.before : { ...s.before, [box]: keep(own) };
    return into === "edit" ? { editPictures: pictures, change: keep(s.change), before } : { draft: { ...s.draft, pictures, brief: keep(s.draft.brief) }, before };
  };
  const forget = (box: RequestBox) => set((s) => ({ before: { ...s.before, [box]: undefined } }));
  const askOf = (title: string, change: boolean) => {
    const { draft, selected, change: asked, editPictures, before } = get();
    return {
      brief: change ? asked : draft.brief,
      words: change ? "" : draft.words,
      title,
      pictures: change ? editPictures : draft.pictures,
      from: change ? selected : null,
      count: change ? 1 : draft.count,
      asWritten: before[change ? "change" : "brief"] !== undefined,
    };
  };
  /** One change at a time; what goes wrong is said on the page. */
  const run = async (work: (handle: string) => Promise<void>) => {
    const { handle, busy } = get();
    if (!handle || busy) return;
    set({ busy: true, error: undefined });
    try {
      await work(handle);
    } catch (err) {
      if (get().handle === handle) set({ error: errorMessage(err) });
    } finally {
      set({ busy: false });
    }
  };
  /** The Export page reads the thumbnail again. */
  const tellExport = () => useExportPage.setState((s) => ({ changes: s.changes + 1 }));

  return {
    handle: null,
    studio: null,
    photos: [],
    selected: null,
    draft: EMPTY_DRAFT,
    change: "",
    editPictures: [],
    improving: null,
    before: {},
    drawing: null,
    changingPhoto: null,
    busy: false,

    load: async (handle) => {
      if (get().handle !== handle) set({ handle, studio: null, selected: null, draft: EMPTY_DRAFT, change: "", editPictures: [], before: {}, error: undefined, undo: undefined });
      try {
        show(handle, await api.thumbnailStudio(handle, TARGET));
      } catch (err) {
        if (get().handle === handle) set({ error: errorMessage(err) });
      }
    },
    readPhotos: async () => {
      try {
        const photos = (await api.photosList()) ?? [];
        // One removed elsewhere (by an agent, on the Export page) is no longer picked.
        const there = (ids: string[]) => ids.filter((id) => photos.some((p) => p.id === id));
        set((s) => {
          const draft = repick(s, "draft", there(s.draft.pictures));
          return { ...draft, ...repick({ ...s, ...draft }, "edit", there(s.editPictures)), photos };
        });
      } catch (err) {
        set({ error: errorMessage(err) });
      }
    },
    select: (selected) => set({ selected }),
    edit: (draft) => {
      set((s) => ({ draft: { ...s.draft, ...draft } }));
      // An emptied box starts afresh.
      if (draft.brief !== undefined && !draft.brief.trim()) forget("brief");
    },
    setChange: (change) => {
      set({ change });
      if (!change.trim()) forget("change");
    },
    pick: (id, into = "draft") =>
      set((s) => repick(s, into, togglePicture(s.photos, into === "edit" ? s.editPictures : s.draft.pictures, id))),

    improve: async (box, title) => {
      const { handle, improving, selected } = get();
      if (!handle || improving || (box === "change" && !selected)) return;
      const ask = askOf(title, box === "change");
      set({ improving: box, error: undefined });
      try {
        const better = await api.thumbnailImprove(handle, ask);
        if (get().handle !== handle) return;
        // Improved twice, the way back still leads to the user's own words.
        set((s) => ({ before: { ...s.before, [box]: s.before[box] ?? ask.brief } }));
        put(box, better.brief);
      } catch (err) {
        if (get().handle === handle) set({ error: errorMessage(err) });
      } finally {
        set({ improving: null });
      }
    },
    unimprove: (box) => {
      put(box, get().before[box] ?? "");
      forget(box);
    },

    draw: async (title, change = false) => {
      const { handle, selected, drawing, improving, change: asked } = get();
      if (!handle || drawing || improving || (change && !selected)) return;
      const ask = askOf(title, change);
      const { count } = ask;
      set({ drawing: { count, change }, error: undefined });
      try {
        const drew = await api.thumbnailDraw(handle, TARGET, ask);
        const here = get().handle === handle;
        if (here && drew.failed.length > 0) set({ error: `${drew.made.length} of ${count} drawn. ${drew.failed.join(". ")}` });
        // What was typed meanwhile is for the next change.
        if (here && change && get().change === asked) {
          get().setChange("");
          set({ editPictures: [] });
        }
        if (here) show(handle, await api.thumbnailStudio(handle, TARGET), drew.made[0]);
      } catch (err) {
        if (get().handle === handle) set({ error: errorMessage(err) });
      } finally {
        set({ drawing: null });
      }
    },

    use: (id) =>
      run(async (handle) => {
        const before = get().studio?.drawings.find((d) => d.inUse)?.id ?? null;
        show(handle, await api.thumbnailUse(handle, TARGET, id), id ?? undefined);
        set({ undo: { kind: "used", before, text: id ? "This is the video's thumbnail now." : "The video has no thumbnail now: YouTube picks a frame." } });
        tellExport();
      }),
    remove: (id) =>
      run(async (handle) => {
        show(handle, await api.thumbnailRemove(handle, id));
        set({ undo: { kind: "removed", id, text: "Thumbnail removed." } });
      }),
    takeBack: () =>
      run(async (handle) => {
        const { undo } = get();
        if (!undo) return;
        if (undo.kind === "removed") show(handle, await api.thumbnailRestore(handle, undo.id), undo.id);
        else {
          show(handle, await api.thumbnailUse(handle, TARGET, undo.before), undo.before ?? undefined);
          tellExport();
        }
        set({ undo: undefined });
      }),
    addFile: () =>
      run(async (handle) => {
        const path = await api.pickWallpaperSource();
        if (!path) return;
        const id = await api.thumbnailAddFile(handle, TARGET, path);
        show(handle, await api.thumbnailStudio(handle, TARGET), id);
      }),
    addFrame: (atUs) =>
      run(async (handle) => {
        const id = await api.thumbnailAddFrame(handle, TARGET, atUs);
        show(handle, await api.thumbnailStudio(handle, TARGET), id);
      }),

    addPhoto: async (add, into) => {
      set({ busy: true, error: undefined });
      try {
        const added = await add();
        await get().readPhotos();
        get().pick(added.id, into);
        return true;
      } catch (err) {
        set({ error: errorMessage(err) });
        return false;
      } finally {
        set({ busy: false });
      }
    },
    removePhoto: async (id) => {
      set({ busy: true, error: undefined });
      try {
        await api.photoRemove(id);
        await get().readPhotos();
      } catch (err) {
        set({ error: errorMessage(err) });
      } finally {
        set({ busy: false });
      }
    },
    changePhoto: async (id, words) => {
      if (get().changingPhoto) return false;
      set({ changingPhoto: id, error: undefined });
      try {
        await api.photoChange(get().handle, id, words);
        await get().readPhotos();
        return true;
      } catch (err) {
        set({ error: errorMessage(err) });
        return false;
      } finally {
        set({ changingPhoto: null });
      }
    },
    dismiss: () => set({ error: undefined, undo: undefined }),
  };
});
