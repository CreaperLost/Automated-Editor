import { assetById, clipSourceAt, clipOut } from "./sequence";
import type { NoteAnchor, OpenedProject } from "./types";

/// Notes on a short (UI-29). A note is held to a moment of the recording, so the short's own
/// timeline says where one plays in it.

/** The recording's moment at `timeUs` of the timeline on show; the longest recording's if several play. */
export function momentOf(project: OpenedProject, timeUs: number): NoteAnchor | null {
  const at = Math.min(timeUs, project.durationUs - 1);
  const here = project.sequence.tracks
    .flatMap((t) => t.clips)
    .filter((c) => c.startUs <= at && at < c.startUs + c.durationUs)
    .map((clip) => ({ clip, asset: assetById(project, clip.asset) }))
    .filter(({ asset }) => asset)
    .sort((a, b) => Number(b.asset!.kind === "recording") - Number(a.asset!.kind === "recording") || b.asset!.durationUs - a.asset!.durationUs);
  return here.length > 0 ? { media: here[0].clip.asset, sourceUs: Math.round(clipSourceAt(here[0].clip, at)) } : null;
}

/** Where the moment `note` is held to plays on the timeline on show, or null. */
export function placeOf(project: OpenedProject, note: NoteAnchor): number | null {
  for (const clip of project.sequence.tracks.flatMap((t) => t.clips)) {
    if (clip.asset !== note.media || note.sourceUs < clip.inUs || note.sourceUs >= clipOut(clip)) continue;
    return Math.round(clip.startUs + (note.sourceUs - clip.inUs) / (clip.speed ?? 1));
  }
  return null;
}
