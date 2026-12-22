import type { Sequence } from "./types";

/** A graphic an agent rewrote, waiting for its new picture. */
export interface RewrittenGraphic {
  graphic: string;
  name: string;
  /** When it was rewritten. */
  sinceMs: number;
  /** Its render has started since. */
  rendering: boolean;
}

/** With no render this long after the rewrite, the preview already shows it. */
export const NO_RENDER_MS = 5_000;

/** Whether `graphic` is on screen at `atUs`: inside one of its clips on a track that shows. */
export function graphicOnScreen(sequence: Sequence, graphic: string, atUs: number): boolean {
  return sequence.tracks.some(
    (track) =>
      track.kind === "video" &&
      !track.hidden &&
      track.clips.some((clip) => clip.asset === graphic && atUs >= clip.startUs && atUs < clip.startUs + clip.durationUs),
  );
}

/** What to do about a rewritten graphic now that its render is in `state`: keep waiting, say it
 *  is updated, or forget it (its render failed: the old picture still shows). */
export function afterRewrite(update: RewrittenGraphic, state: string, now: number): "wait" | "show" | "forget" {
  if (state === "queued" || state === "rendering") return "wait";
  const settled = update.rendering || now - update.sinceMs >= NO_RENDER_MS;
  // Before its new render starts, a failure is the last render's.
  if (!settled) return "wait";
  return state === "failed" ? "forget" : "show";
}
