import type { DrawingKind, Photo, PhotoKind } from "./types";

/** Pictures of each kind one drawing takes, as the backend allows. */
export const MOST: Record<PhotoKind, number> = { thing: 4, look: 3 };
export const COUNTS = [1, 2, 3] as const;

/** What a drawing is asked for, as typed on the page. */
export interface DrawDraft {
  words: string;
  brief: string;
  /** Ids of the library's pictures. */
  pictures: string[];
  count: number;
}

export const EMPTY_DRAFT: DrawDraft = { words: "", brief: "", pictures: [], count: 3 };

/** "about 8 cents": said on every button that draws. */
export function priceText(count: number, priceUsd: number): string {
  const cents = Math.max(1, Math.round(count * priceUsd * 100));
  return cents >= 100 ? `about $${(cents / 100).toFixed(2)}` : `about ${cents} cent${cents === 1 ? "" : "s"}`;
}

const kindOf = (photos: Photo[], id: string): PhotoKind => photos.find((p) => p.id === id)?.kind ?? "thing";

/** Why another picture of this kind can't be picked, or nothing. */
export function pickLimit(photos: Photo[], picked: string[], kind: PhotoKind): string | undefined {
  const used = picked.filter((id) => kindOf(photos, id) === kind).length;
  if (used < MOST[kind]) return undefined;
  return kind === "look" ? `Copies at most ${MOST.look} styles at once` : `Takes at most ${MOST.thing} pictures at once`;
}

/** Picks a picture, or leaves it out again; past the limit nothing changes. */
export function togglePicture(photos: Photo[], picked: string[], id: string): string[] {
  if (picked.includes(id)) return picked.filter((other) => other !== id);
  return pickLimit(photos, picked, kindOf(photos, id)) ? picked : [...picked, id];
}

/**
 * The picked pictures in the order of their numbers: people and things, then styles. The backend
 * sends them in this order (`Ask::sent`), so @2 on the page is picture 2 for both models.
 */
export const numbered = (photos: Photo[], picked: string[]): string[] => [
  ...picked.filter((id) => kindOf(photos, id) === "thing"),
  ...picked.filter((id) => kindOf(photos, id) === "look"),
];

/** On a change, @1 is the thumbnail being changed. */
export const FIRST = { draft: 1, edit: 2 } as const;

const REFERENCE = /(?<![\p{L}\p{N}])@(\d+)(?![\p{L}\p{N}])/gu;

/** `text` after other pictures are picked: each @2 stays on its picture, and one left out gives its name. */
export function keepReferences(text: string, photos: Photo[], before: string[], after: string[], first: number): string {
  const [was, is] = [numbered(photos, before), numbered(photos, after)];
  return text.replace(REFERENCE, (whole, n: string) => {
    const id = was[Number(n) - first];
    if (id === undefined) return whole;
    const now = is.indexOf(id);
    return now < 0 ? (photos.find((p) => p.id === id)?.label ?? whole) : `@${now + first}`;
  });
}

/** What is wrong with the @ numbers of `text`, when `count` pictures go with it. */
export function wrongReference(text: string, count: number): string | undefined {
  const wrong = [...text.matchAll(REFERENCE)].find((m) => Number(m[1]) < 1 || Number(m[1]) > count);
  return wrong && `There is no picture ${wrong[0]}.`;
}

/** `text` with `@n` put in at `at`, spaced from the words around it; and where the cursor goes. */
export function withReference(text: string, n: number, at = text.length): { text: string; at: number } {
  const [left, right] = [text.slice(0, at), text.slice(at)];
  const put = `${left && !/\s$/.test(left) ? " " : ""}@${n}${/^[\s.,;:!?]/.test(right) ? "" : " "}`;
  return { text: left + put + right, at: at + put.length };
}

/** Why nothing can be drawn yet, or nothing. The video's title is enough to draw from. */
export function cannotDraw(draft: DrawDraft, title: string): string | undefined {
  if (!draft.words.trim() && !draft.brief.trim() && !title.trim()) return "Say what it shows, or the words on it.";
  return wrongReference(draft.brief, draft.pictures.length);
}

/** The library's pictures of one kind that match every word typed, newest first. */
export function findPhotos(photos: Photo[], kind: PhotoKind, search: string): Photo[] {
  const wanted = search.toLowerCase().split(/\s+/).filter(Boolean);
  return photos
    .filter((p) => (p.kind ?? "thing") === kind)
    .filter((p) => {
      const text = `${p.label} ${p.topic ?? ""}`.toLowerCase();
      return wanted.every((word) => text.includes(word));
    })
    .sort((a, b) => b.added.localeCompare(a.added));
}

/** A picture's name before the user gives one: its file's, without the ending. */
export const nameFromPath = (path: string) =>
  (path.split(/[/\\]/).pop() ?? "").replace(/\.[^.]+$/, "").replace(/[-_]+/g, " ").trim().slice(0, 120);

const KINDS: Record<DrawingKind, string> = {
  drawn: "Drawn",
  changed: "Changed with words",
  picture: "Your own picture",
  frame: "Frame of the video",
  earlier: "Set on the Export page or by your agent",
};

export const kindText = (kind: DrawingKind) => KINDS[kind];
