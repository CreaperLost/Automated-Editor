import { create } from "zustand";
import { errorMessage } from "../lib/format";
import { sketchImage } from "../lib/sketch";
import { api } from "../lib/ipc";
import { EMPTY_DRAFT, FIRST, MOST_OF_CHARACTER, isChannelLink, keepReferences, linksIn, videoLink, nameFromPath, numbered, pickLimit, sameStep, stepsTo, togglePicture, type DrawDraft, type RefineStep } from "../lib/thumbnails";
import type { Channel, Photo, SheetAsk, ThumbnailStudio } from "../lib/types";
import { forgetPhoto } from "../components/thumbnails/StudioPicture";
import { useExportPage } from "./exportPageStore";

/** The page is about the full video: YouTube shows a short by a frame of it. */
const TARGET = "video";

/** The two boxes with a request: for new drawings, and for a change. */
export type RequestBox = "brief" | "change";

/** Who the picked pictures are for: new thumbnails, the change to one, or a character sheet. */
export type PicturesFor = "draft" | "edit" | "character";

/** The page's parts. */
export type StudioView = "make" | "refine" | "character" | "grab" | "gallery";

/** A picture and what came of changing it, in order; `at` is the one shown. */
export type Refine = { steps: RefineStep[]; at: number };

/** What was done, and what takes it back with one button. One saved already has nothing to take back. */
export type Undo = { text: string; kind: "saved"; id?: string } | { text: string; kind: "removed"; id: string } | { text: string; kind: "used"; before: string | null };

interface ThumbnailStore {
  /** The project the rest belongs to. */
  handle: string | null;
  studio: ThumbnailStudio | null;
  photos: Photo[];
  view: StudioView;
  /** What the Refine part works on. */
  refine: Refine | null;
  /** The character to draw from every side; it stays when another video is opened. */
  character: SheetAsk;
  /** The sheet shown large. */
  sheet: string | null;
  sheeting: boolean;
  /** Ids of what was grabbed since the app started, newest first. */
  grabbed: string[];
  grabbing: boolean;
  /** A channel's latest videos, to pick which thumbnails to keep. `kept` are video ids kept already. */
  channel: (Channel & { picked: string[]; kept: string[] }) | null;
  /** How far keeping the picked ones has come. */
  keeping: { done: number; of: number } | null;
  /** The drawing shown large. Looking at one never makes it the thumbnail. */
  selected: string | null;
  draft: DrawDraft;
  /** What should be different on the picture being refined. */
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
  setView: (view: StudioView) => void;
  /** Opens a picture in the Refine part, with what it was changed from. */
  openRefine: (step: RefineStep) => void;
  closeRefine: () => void;
  stepAt: (at: number) => void;
  editCharacter: (character: Partial<SheetAsk>) => void;
  /** Asks for picture files of the character, and adds them to the library. */
  addCharacterFiles: () => Promise<void>;
  /** Draws the character sheet. Paid. */
  drawSheet: () => Promise<void>;
  /** Gives the character of the sheet's name that sheet, for the faceless videos' cast. */
  addToCast: (id: string) => Promise<void>;
  /** Gets the thumbnails of the YouTube links in `text` into the library. Answers the links that failed. */
  grab: (text: string) => Promise<string[]>;
  pickVideo: (id: string) => void;
  /** Picks every video of the channel not kept yet, or none. */
  pickAllVideos: (all: boolean) => void;
  /** Keeps the picked videos' thumbnails in the library, under the channel's name. */
  keepPicked: () => Promise<void>;
  closeChannel: () => void;
  /** Keeps a drawing in the library, for every video. */
  saveToGallery: (id: string, label: string) => Promise<void>;
  /** Copies one of the library's pictures to a file. */
  saveAs: (id: string) => Promise<void>;
  /** Picks one of the library's pictures for the next thumbnails, and shows them. */
  makeWith: (id: string) => void;
  select: (id: string) => void;
  edit: (draft: Partial<DrawDraft>) => void;
  setChange: (change: string) => void;
  pick: (id: string, into?: PicturesFor) => void;
  /** Has the text model rewrite a box's request, to read before drawing. */
  improve: (box: RequestBox, title: string) => Promise<void>;
  /** The user's own text again. */
  unimprove: (box: RequestBox) => void;
  /** Draws new ones, or with `change` changes the one being refined. Paid. */
  draw: (title: string, change?: boolean) => Promise<void>;
  use: (id: string | null) => Promise<void>;
  remove: (id: string) => Promise<void>;
  takeBack: () => Promise<void>;
  /** Answers the id of the picture added, or null. */
  addFile: () => Promise<string | null>;
  addFrame: (atUs: number) => Promise<void>;
  /** Adds to the library and picks it. */
  addPhoto: (add: () => Promise<Photo>, into?: PicturesFor) => Promise<boolean>;
  removePhoto: (id: string) => Promise<void>;
  changePhoto: (id: string, words: string) => Promise<Photo | null>;
  dismiss: () => void;
}

/** `refine` without the pictures that are gone. */
function stillThere(refine: Refine | null, gone: (step: RefineStep) => boolean): Refine | null {
  if (!refine || !refine.steps.some(gone)) return refine;
  const shown = refine.steps[refine.at];
  const steps = refine.steps.filter((s) => !gone(s));
  const at = steps.indexOf(shown);
  return steps.length > 0 ? { steps, at: at < 0 ? steps.length - 1 : at } : null;
}

const NO_REFINE = { refine: null, change: "", editPictures: [] };

export const useThumbnails = create<ThumbnailStore>((set, get) => {
  /** Shows `studio` when its project is still the one on the page. */
  const show = (handle: string, studio: ThumbnailStudio, selected?: string) => {
    if (get().handle !== handle) return;
    set((s) => {
      const there = (id?: string | null) => !!id && studio.drawings.some((d) => d.id === id);
      const next = [selected, s.selected, studio.drawings.find((d) => d.inUse)?.id, studio.drawings[0]?.id].find(there);
      return { studio, selected: next ?? null, refine: stillThere(s.refine, (step) => "drawing" in step && !there(step.drawing)) };
    });
  };
  const put = (box: RequestBox, text: string) =>
    set((s) => (box === "brief" ? { draft: { ...s.draft, brief: text } } : { change: text }));
  /** Other pictures picked: what is typed goes on naming the same ones. */
  const repick = (s: ThumbnailStore, into: Exclude<PicturesFor, "character">, pictures: string[]): Partial<ThumbnailStore> => {
    const box = into === "edit" ? "change" : "brief";
    const was = into === "edit" ? s.editPictures : s.draft.pictures;
    const keep = (text: string) => keepReferences(text, s.photos, was, pictures, FIRST[into]);
    const own = s.before[box];
    const before = own === undefined ? s.before : { ...s.before, [box]: keep(own) };
    return into === "edit" ? { editPictures: pictures, change: keep(s.change), before } : { draft: { ...s.draft, pictures, brief: keep(s.draft.brief) }, before };
  };
  const forget = (box: RequestBox) => set((s) => ({ before: { ...s.before, [box]: undefined } }));
  const refining = () => {
    const { refine } = get();
    return refine?.steps[refine.at];
  };
  /** What came of changing `from` is the next step, when it is still the one being refined. */
  const step = (from: RefineStep, to: RefineStep) =>
    set((s) => {
      if (!s.refine?.steps.some((one) => sameStep(one, from))) return {};
      const steps = [...s.refine.steps.filter((one) => !sameStep(one, to)), to];
      return { refine: { steps, at: steps.length - 1 } };
    });
  /** What was typed meanwhile is for the next change. */
  const asked = (text: string) => {
    if (get().change !== text) return;
    get().setChange("");
    set({ editPictures: [] });
  };
  const askOf = (title: string, change: boolean) => {
    const { draft, photos, change: asked, editPictures, before } = get();
    const from = change ? refining() : undefined;
    return {
      brief: change ? asked : draft.brief,
      words: change ? "" : draft.words,
      title,
      pictures: change ? editPictures : draft.pictures,
      from: from && "drawing" in from ? from.drawing : null,
      fromPhoto: from && "photo" in from ? from.photo : null,
      sketch: change ? null : sketchImage(draft.sketch, numbered(photos, draft.pictures), Object.fromEntries(photos.map((p) => [p.id, p.label])), draft.words),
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
    view: "make",
    refine: null,
    character: { name: "", notes: "", pictures: [] },
    sheet: null,
    sheeting: false,
    grabbed: [],
    grabbing: false,
    channel: null,
    keeping: null,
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
      if (get().handle !== handle) set({ handle, studio: null, selected: null, draft: EMPTY_DRAFT, ...NO_REFINE, before: {}, error: undefined, undo: undefined });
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
          return {
            ...draft,
            ...repick({ ...s, ...draft }, "edit", there(s.editPictures)),
            photos,
            character: { ...s.character, pictures: there(s.character.pictures) },
            refine: stillThere(s.refine, (step) => "photo" in step && !photos.some((p) => p.id === step.photo)),
          };
        });
      } catch (err) {
        set({ error: errorMessage(err) });
      }
    },
    // What was said about one part is not carried to the next; a way back to a thumbnail is.
    setView: (view) => set((s) => ({ view, error: undefined, undo: s.undo?.kind === "saved" ? undefined : s.undo })),
    openRefine: (step) => {
      const { studio, photos } = get();
      const steps = "drawing" in step ? stepsTo(studio?.drawings ?? [], photos, step.drawing) : [step];
      if (steps.length === 0) return;
      set({ ...NO_REFINE, refine: { steps, at: steps.length - 1 } });
      get().setView("refine");
      forget("change");
    },
    closeRefine: () => {
      set(NO_REFINE);
      forget("change");
    },
    stepAt: (at) => set((s) => ({ refine: s.refine && { ...s.refine, at } })),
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
      set((s) => {
        if (into === "character") return { character: { ...s.character, pictures: togglePicture(s.photos, s.character.pictures, id, MOST_OF_CHARACTER) } };
        return repick(s, into, togglePicture(s.photos, into === "edit" ? s.editPictures : s.draft.pictures, id));
      }),

    improve: async (box, title) => {
      const { handle, improving } = get();
      const from = refining();
      if (!handle || improving || (box === "change" && !from)) return;
      const ask = askOf(title, box === "change");
      set({ improving: box, error: undefined });
      try {
        const better = await api.thumbnailImprove(handle, ask);
        // Another picture may be the one refined by now.
        if (get().handle !== handle || (box === "change" && refining() !== from)) return;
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
      const { handle, drawing, improving, photos, changingPhoto } = get();
      const from = refining();
      if (!handle || drawing || improving || (change && (!from || changingPhoto))) return;
      const ask = askOf(title, change);
      // A person or thing keeps its shape and stays in the library.
      if (change && from && "photo" in from && photos.find((p) => p.id === from.photo)?.kind !== "look") {
        const made = await get().changePhoto(from.photo, ask.brief);
        if (!made) return;
        asked(ask.brief);
        step(from, { photo: made.id });
        return;
      }
      const { count } = ask;
      set({ drawing: { count, change }, error: undefined });
      try {
        const drew = await api.thumbnailDraw(handle, TARGET, ask);
        const here = get().handle === handle;
        if (here && drew.failed.length > 0) set({ error: `${drew.made.length} of ${count} drawn. ${drew.failed.join(". ")}` });
        if (here && change) asked(ask.brief);
        if (here) show(handle, await api.thumbnailStudio(handle, TARGET), drew.made[0]);
        if (get().handle === handle && change && from && drew.made[0]) step(from, { drawing: drew.made[0] });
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
        else if (undo.kind === "saved") {
          if (undo.id) await api.photoRemove(undo.id);
          if (undo.id) forgetPhoto(undo.id);
          await get().readPhotos();
        } else {
          show(handle, await api.thumbnailUse(handle, TARGET, undo.before), undo.before ?? undefined);
          tellExport();
        }
        set({ undo: undefined });
      }),
    addFile: async () => {
      let added: string | null = null;
      await run(async (handle) => {
        const path = await api.pickWallpaperSource();
        if (!path) return;
        const id = await api.thumbnailAddFile(handle, TARGET, path);
        show(handle, await api.thumbnailStudio(handle, TARGET), id);
        added = id;
      });
      return added;
    },
    addFrame: (atUs) =>
      run(async (handle) => {
        const id = await api.thumbnailAddFrame(handle, TARGET, atUs);
        show(handle, await api.thumbnailStudio(handle, TARGET), id);
      }),

    editCharacter: (character) => set((s) => ({ character: { ...s.character, ...character } })),
    addCharacterFiles: async () => {
      if (get().busy) return;
      set({ busy: true, error: undefined });
      try {
        const paths = (await api.pickLookPictures()) ?? [];
        const { name, pictures } = get().character;
        const room = MOST_OF_CHARACTER.thing - pictures.length;
        const added: string[] = [];
        for (const [n, path] of paths.slice(0, room).entries()) {
          const label = name.trim() ? `${name.trim()}, picture ${pictures.length + n + 1}` : nameFromPath(path).padEnd(3, ".");
          try {
            added.push((await api.photoAdd(path, label, "thing", name.trim())).id);
          } catch (err) {
            set({ error: `${nameFromPath(path)}: ${errorMessage(err)}` });
          }
        }
        await get().readPhotos();
        set((s) => ({ character: { ...s.character, pictures: [...s.character.pictures, ...added] } }));
        if (paths.length > room) set({ error: `A sheet takes ${MOST_OF_CHARACTER.thing} pictures: the last ${paths.length - room} were left out.` });
      } catch (err) {
        set({ error: errorMessage(err) });
      } finally {
        set({ busy: false });
      }
    },
    drawSheet: async () => {
      const { sheeting, character, handle } = get();
      if (sheeting) return;
      set({ sheeting: true, error: undefined });
      try {
        const made = await api.photoSheet(handle, character);
        await get().readPhotos();
        set({ sheet: made.id });
      } catch (err) {
        set({ error: errorMessage(err) });
      } finally {
        set({ sheeting: false });
      }
    },
    addToCast: (id) =>
      run(async () => {
        const { name } = await api.characterFromSheet(id);
        set({ undo: { kind: "saved", text: `${name} is in your cast with this sheet. Settings, Characters shows it.` } });
      }),

    grab: async (text) => {
      const all = linksIn(text);
      if (get().grabbing || get().keeping || all.length === 0) return all;
      set({ grabbing: true, error: undefined });
      const [got, failed, why]: [string[], string[], string[]] = [[], [], []];
      // A channel's link lists its videos to pick from; one channel at a time.
      const channels = all.filter(isChannelLink);
      const links = all.filter((link) => !isChannelLink(link));
      if (channels.length > 0) {
        try {
          const channel = await api.photoChannel(channels[0]);
          set({ channel: { ...channel, picked: [], kept: [] } });
        } catch (err) {
          failed.push(channels[0]);
          why.push(errorMessage(err));
        }
        if (channels.length > 1) {
          failed.push(...channels.slice(1));
          why.push("One channel at a time: the others stay in the box");
        }
      }
      // One after another: YouTube is asked twice for each.
      for (const link of links) {
        try {
          got.push((await api.photoAddLink(link, "")).id);
        } catch (err) {
          failed.push(link);
          why.push(links.length > 1 ? `${link}: ${errorMessage(err)}` : errorMessage(err));
        }
      }
      if (got.length > 0) await get().readPhotos();
      set((s) => ({ grabbing: false, grabbed: [...new Set([...got, ...s.grabbed])], ...(why.length > 0 ? { error: why.join(". ") } : {}) }));
      return failed;
    },
    pickVideo: (id) =>
      set(({ channel }) => {
        if (!channel || channel.kept.includes(id)) return {};
        const picked = channel.picked.includes(id) ? channel.picked.filter((p) => p !== id) : [...channel.picked, id];
        return { channel: { ...channel, picked } };
      }),
    pickAllVideos: (all) =>
      set(({ channel }) => (channel ? { channel: { ...channel, picked: all ? channel.videos.map((v) => v.id).filter((id) => !channel.kept.includes(id)) : [] } } : {})),
    keepPicked: async () => {
      const channel = get().channel;
      if (!channel || get().keeping || get().grabbing || channel.picked.length === 0) return;
      // In the channel's order, so the gallery reads like the channel.
      const picked = channel.videos.map((v) => v.id).filter((id) => channel.picked.includes(id));
      set({ keeping: { done: 0, of: picked.length }, error: undefined });
      const [got, kept, why]: [string[], string[], string[]] = [[], [], []];
      for (const id of picked) {
        try {
          got.push((await api.photoAddLink(videoLink(id), channel.name)).id);
          kept.push(id);
        } catch (err) {
          const title = channel.videos.find((v) => v.id === id)?.title ?? id;
          why.push(`${title}: ${errorMessage(err)}`);
        }
        set({ keeping: { done: got.length + why.length, of: picked.length } });
      }
      if (got.length > 0) await get().readPhotos();
      set((s) => ({
        keeping: null,
        grabbed: [...new Set([...got, ...s.grabbed])],
        channel: s.channel && s.channel.name === channel.name ? { ...s.channel, picked: s.channel.picked.filter((id) => !kept.includes(id)), kept: [...s.channel.kept, ...kept] } : s.channel,
        ...(why.length > 0 ? { error: why.join(". ") } : {}),
      }));
    },
    closeChannel: () => set((s) => (s.keeping ? {} : { channel: null })),
    saveToGallery: (id, label) =>
      run(async (handle) => {
        const before = get().photos;
        const saved = await api.thumbnailSave(handle, id, label);
        const had = before.some((p) => p.id === saved.id);
        await get().readPhotos();
        set({ undo: had ? { kind: "saved", text: "It is in the gallery already." } : { kind: "saved", id: saved.id, text: "Saved to the gallery." } });
      }),
    saveAs: async (id) => {
      set({ error: undefined });
      try {
        await api.photoSaveAs(id);
      } catch (err) {
        set({ error: errorMessage(err) });
      }
    },
    makeWith: (id) => {
      const { draft, photos, pick, setView } = get();
      setView("make");
      if (draft.pictures.includes(id)) return;
      const limit = pickLimit(photos, draft.pictures, photos.find((p) => p.id === id)?.kind ?? "thing");
      if (limit) set({ error: `${limit}: leave one out first.` });
      else pick(id);
    },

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
        forgetPhoto(id);
        // Its id can be given again, so it can't be taken back or shown as grabbed.
        set((s) => ({ grabbed: s.grabbed.filter((one) => one !== id), undo: s.undo?.kind === "saved" && s.undo.id === id ? undefined : s.undo }));
        await get().readPhotos();
      } catch (err) {
        set({ error: errorMessage(err) });
      } finally {
        set({ busy: false });
      }
    },
    changePhoto: async (id, words) => {
      if (get().changingPhoto) return null;
      set({ changingPhoto: id, error: undefined });
      try {
        const made = await api.photoChange(get().handle, id, words);
        await get().readPhotos();
        return made;
      } catch (err) {
        set({ error: errorMessage(err) });
        return null;
      } finally {
        set({ changingPhoto: null });
      }
    },
    dismiss: () => set({ error: undefined, undo: undefined }),
  };
});
