import type { SequenceEdit } from "./types";

/**
 * Paste (UI-18): a copy of the copied clips, with their partners, sound, look and speed, from
 * `atUs`, as one undo step. Copied clips no longer on the timeline are left out; none left:
 * nothing to paste.
 */
export function pasteEdit(copied: string[], onTimeline: (id: string) => boolean, atUs: number): SequenceEdit | null {
  const clipIds = copied.filter(onTimeline);
  return clipIds.length ? { kind: "duplicate", clipIds, atUs: Math.max(0, Math.round(atUs)) } : null;
}
