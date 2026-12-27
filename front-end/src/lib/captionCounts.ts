import type { CaptionCounts } from "./types";

const plural = (n: number, one: string) => `${n} ${one}${n === 1 ? "" : "s"}`;

/** Whether the picture leaves a caption out: with key lines only, one with no emphasis word that no myth makes a key line. */
export const captionLeftOut = (cue: { emphasis?: string; key?: boolean }, keyLinesOnly?: boolean) =>
  !!keyLinesOnly && !cue.emphasis && !cue.key;

/** The caption track's header detail: how many show, how many key lines only leaves out, then what was split, joined or hidden. */
export function captionTrackMeta(shown: number, counts?: CaptionCounts, leftOut = 0): string {
  const parts = [`${shown} shown`];
  if (leftOut) parts.push(`${leftOut} not shown`);
  if (counts?.split) parts.push(`${counts.split} split`);
  if (counts?.joined) parts.push(`${counts.joined} joined`);
  if (counts?.held) parts.push(`${counts.held} held`);
  if (counts?.hidden) parts.push(`${counts.hidden} hidden`);
  return parts.join(" · ");
}

/**
 * The counts in sentences, one a line: for the track's header tooltip, or a caption's own
 * (`one`). Empty when nothing was split, joined or hidden.
 */
export function captionCountsText(counts: CaptionCounts | undefined, minOnScreenMs: number, one = false): string {
  if (!counts) return "";
  const seconds = `${Math.round((minOnScreenMs || 0) / 100) / 10} s`;
  const lines: string[] = [];
  if (one) {
    if (counts.split) lines.push("Starts at a break made by hand.");
    if (counts.joined) lines.push(`Joined by hand over ${plural(counts.joined, "break")}.`);
    if (counts.held) lines.push(`${plural(counts.held, "short caption")} joined in so it stays ${seconds} on screen.`);
    if (counts.hidden) lines.push(`${plural(counts.hidden, "word")} hidden here.`);
    return lines.join("\n");
  }
  if (counts.split) lines.push(`${plural(counts.split, "caption")} split by hand.`);
  if (counts.joined) lines.push(`${plural(counts.joined, "break")} joined by hand.`);
  if (counts.held) lines.push(`${plural(counts.held, "short caption")} joined to the one before so it stays ${seconds} on screen.`);
  if (counts.hidden) lines.push(`${plural(counts.hidden, "word")} hidden.`);
  return lines.join("\n");
}
