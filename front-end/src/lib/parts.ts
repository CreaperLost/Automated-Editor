/** The video's parts (AUTO-4) as the Chapters panel edits them, before the app places them. */
import { clipAt, clipEnd, clipOut, clipSourceAt, clipSpeed } from "./sequence";
import type { MediaMoment, OpenedProject, PartKind, VideoPart } from "./types";

export interface PartDraft {
  key: string;
  kind: PartKind;
  /** Set by hand or by the agent; empty: one after the part before. */
  number?: number;
  title: string;
  at: MediaMoment;
  said?: MediaMoment;
  answers: { at: MediaMoment; isTrue: boolean; quick?: boolean }[];
}

/** Where a moment of a recording plays now, or null when it was cut. */
export function playsAt(project: OpenedProject, at: MediaMoment): number | null {
  const tracks = project.sequence.tracks;
  for (const track of [...tracks.filter((t) => t.kind === "video")].reverse().concat(tracks.filter((t) => t.kind === "audio"))) {
    const clip = track.clips.find((c) => c.asset === at.media && c.inUs <= at.sourceUs && at.sourceUs < clipOut(c));
    if (clip) return Math.min(clipEnd(clip) - 1, clip.startUs + Math.round((at.sourceUs - clip.inUs) / clipSpeed(clip)));
  }
  return null;
}

/** The recording's moment under the playhead: the top picture that is not a graphic or a still, else a sound. */
export function momentAt(project: OpenedProject, us: number): MediaMoment | null {
  const tracks = project.sequence.tracks;
  const still = new Set(project.assets.filter((a) => a.kind === "graphic" || a.kind === "image").map((a) => a.id));
  for (const track of [...tracks.filter((t) => t.kind === "video")].reverse().concat(tracks.filter((t) => t.kind === "audio"))) {
    const clip = clipAt(track, us);
    if (clip && !still.has(clip.asset)) return { media: clip.asset, sourceUs: Math.round(clipSourceAt(clip, us)) };
  }
  return null;
}

export const draftsOf = (parts: VideoPart[]): PartDraft[] =>
  parts.map((p) => ({ key: p.id, kind: p.kind, number: p.number, title: p.title, at: p.at, said: p.said, answers: p.answers ?? [] }));

/** The list in the order it plays, as the app takes it, and the titles whose start was cut. */
export function partsToPlace(project: OpenedProject, drafts: PartDraft[]) {
  const cut: string[] = [];
  const parts = drafts
    .flatMap((d) => {
      const atUs = playsAt(project, d.at);
      if (atUs === null) {
        cut.push(d.title);
        return [];
      }
      const answers = d.answers.flatMap((a) => {
        const at = playsAt(project, a.at);
        return at === null ? [] : [{ atUs: at, isTrue: a.isTrue, quick: a.quick ?? false }];
      });
      const saidUs = d.said ? playsAt(project, d.said) : null;
      return [{ kind: d.kind, number: d.number ?? null, title: d.title.trim(), atUs, saidUs, answers }];
    })
    .sort((a, b) => a.atUs - b.atUs);
  return { parts, cut };
}
