import type { SketchItem } from "./sketch";
import type { DrawingKind, Photo, PhotoKind, ThumbnailDrawing } from "./types";

/** Pictures of each kind one drawing takes, as the backend allows. */
export const MOST: Record<PhotoKind, number> = { thing: 4, look: 3 };
/** Pictures one character sheet is made from. */
export const MOST_OF_CHARACTER: Record<PhotoKind, number> = { thing: 6, look: 0 };
export const COUNTS = [1, 2, 3] as const;

/** What a drawing is asked for, as typed on the page. */
export interface DrawDraft {
  words: string;
  brief: string;
  /** Ids of the library's pictures. */
  pictures: string[];
  /** Where things go, drawn by hand. Empty: the image model chooses. */
  sketch: SketchItem[];
  count: number;
}

export const EMPTY_DRAFT: DrawDraft = { words: "", brief: "", pictures: [], sketch: [], count: 3 };

/** "about 8 cents": said on every button that draws. */
export function priceText(count: number, priceUsd: number): string {
  const cents = Math.max(1, Math.round(count * priceUsd * 100));
  return cents >= 100 ? `about $${(cents / 100).toFixed(2)}` : `about ${cents} cent${cents === 1 ? "" : "s"}`;
}

const kindOf = (photos: Photo[], id: string): PhotoKind => photos.find((p) => p.id === id)?.kind ?? "thing";

/** Why another picture of this kind can't be picked, or nothing. */
export function pickLimit(photos: Photo[], picked: string[], kind: PhotoKind, most = MOST): string | undefined {
  const used = picked.filter((id) => kindOf(photos, id) === kind).length;
  if (used < most[kind]) return undefined;
  return kind === "look" ? `Copies at most ${most.look} styles at once` : `Takes at most ${most.thing} pictures at once`;
}

/** Picks a picture, or leaves it out again; past the limit nothing changes. */
export function togglePicture(photos: Photo[], picked: string[], id: string, most = MOST): string[] {
  if (picked.includes(id)) return picked.filter((other) => other !== id);
  return pickLimit(photos, picked, kindOf(photos, id), most) ? picked : [...picked, id];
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

/** The library's pictures of one kind, or of all, that match every word typed, newest first. */
export function findPhotos(photos: Photo[], kind: PhotoKind | "all", search: string): Photo[] {
  const wanted = search.toLowerCase().split(/\s+/).filter(Boolean);
  return photos
    .filter((p) => kind === "all" || (p.kind ?? "thing") === kind)
    .filter((p) => {
      const text = `${p.label} ${p.topic ?? ""}`.toLowerCase();
      return wanted.every((word) => text.includes(word));
    })
    .sort((a, b) => b.added.localeCompare(a.added));
}

/** A picture's name before the user gives one: its file's, without the ending. */
export const nameFromPath = (path: string) =>
  (path.split(/[/\\]/).pop() ?? "").replace(/\.[^.]+$/, "").replace(/[-_]+/g, " ").trim().slice(0, 120);

/** The character sheets, newest first. */
export const sheetsOf = (photos: Photo[]) => findPhotos(photos, "thing", "").filter((p) => p.sheet);

/** A picture being refined: a thumbnail of the video, or one of the library. */
export type RefineStep = { drawing: string } | { photo: string };

export const sameStep = (a: RefineStep, b: RefineStep) => ("drawing" in a ? "drawing" in b && a.drawing === b.drawing : "photo" in b && a.photo === b.photo);

/** What drawing `id` was changed from, first to last, ending with itself. One removed ends the way back. */
export function stepsTo(drawings: ThumbnailDrawing[], photos: Photo[], id: string): RefineStep[] {
  const steps: RefineStep[] = [];
  let at = drawings.find((d) => d.id === id);
  while (at && !steps.some((s) => "drawing" in s && s.drawing === at?.id)) {
    steps.unshift({ drawing: at.id });
    const { from, fromPhoto } = at.about;
    if (!from && fromPhoto && photos.some((p) => p.id === fromPhoto)) steps.unshift({ photo: fromPhoto });
    at = from ? drawings.find((d) => d.id === from) : undefined;
  }
  return steps;
}

/** Changes asked for often, one press each. */
export const FIXES: Record<PhotoKind, string[]> = {
  look: ["Brighter, with more contrast", "Simpler background", "Bigger subject", "Bigger words", "Fewer things in it"],
  thing: ["Brighter, with softer light", "Plain background", "Sharper and cleaner"],
};

/** `text` with one more thing asked for; one already there is not asked twice. */
export function withFix(text: string, fix: string): string {
  const own = text.trim();
  if (own.toLowerCase().includes(fix.toLowerCase())) return text;
  return own ? `${own.replace(/[.,;]$/, "")}. ${fix}` : fix;
}

/** The links in what was pasted, each once. */
export const linksIn = (text: string): string[] => [
  ...new Set(
    text
      .split(/[\s,]+/)
      .filter(Boolean)
      .map((link) => (/^((www|m)\.)?youtu(be\.com|\.be)\//i.test(link) ? `https://${link}` : link)),
  ),
];

/** Whether a pasted link is a YouTube channel's, not a video's: `@name`, `/channel/…`, `/c/…`, `/user/…`. */
export const isChannelLink = (link: string): boolean => {
  if (/^@[^\s/]+$/.test(link)) return true;
  const at = /^https?:\/\/((www|m)\.)?youtube\.com\/([^/?#]+)(\/[^/?#]+)?/i.exec(link);
  if (!at) return false;
  const [first, second] = [at[3], at[4]];
  return first.startsWith("@") || (["channel", "c", "user"].includes(first.toLowerCase()) && !!second);
};

/** The link of a video by its id. */
export const videoLink = (id: string) => `https://www.youtube.com/watch?v=${id}`;

/** "1.2M views · 16 Dec 2026". */
export function videoFacts(views: number | undefined, published: string): string {
  const count =
    views === undefined
      ? ""
      : views >= 1e6
        ? `${(views / 1e6).toFixed(views >= 1e7 ? 0 : 1).replace(/\.0$/, "")}M views`
        : views >= 1e3
          ? `${(views / 1e3).toFixed(views >= 1e4 ? 0 : 1).replace(/\.0$/, "")}K views`
          : `${views} ${views === 1 ? "view" : "views"}`;
  const day = new Date(published);
  const when = Number.isNaN(day.getTime()) ? "" : day.toLocaleDateString("en-GB", { day: "numeric", month: "short", year: "numeric" });
  return [count, when].filter(Boolean).join(" · ");
}

/** What a thumbnail is called in the gallery: its video, and its words or its number. */
export const galleryName = (video: string, drawing: ThumbnailDrawing) =>
  `${video.slice(0, 60)}: ${drawing.about.words.trim() || `thumbnail ${drawing.number}`}`.slice(0, 120);

const KINDS: Record<DrawingKind, string> = {
  drawn: "Drawn",
  changed: "Changed with words",
  picture: "Your own picture",
  frame: "Frame of the video",
  earlier: "Set on the Export page or by your agent",
};

export const kindText = (kind: DrawingKind) => KINDS[kind];
