// Reading the timeline (src-tauri/src/sequence): tracks of clips of assets' streams.
import type { Asset, Clip, EditedSpan, OpenedProject, Role, SeqTrack, Sequence, Stream } from "./types";

/** The name transcripts, waveforms and pauses use for a stream: `<asset>.<stream>`. */
export const streamKey = (asset: string, stream: string) => `${asset}.${stream}`;

export const clipEnd = (clip: Pick<Clip, "startUs" | "durationUs">) => clip.startUs + clip.durationUs;

/** The slowest and fastest a clip plays (src-tauri/src/sequence `MIN_SPEED`, `MAX_SPEED`). */
export const MIN_SPEED = 0.25;
export const MAX_SPEED = 8;

/** How fast a clip plays its media. */
export const clipSpeed = (clip: Pick<Clip, "speed">) => clip.speed ?? 1;

/** "2×", "1.25×". */
export const formatSpeed = (speed: number) => `${Number(speed.toFixed(2))}×`;

/** How much of its asset's time `offsetUs` of a clip's timeline time plays. */
export function clipSourceOffset(clip: Pick<Clip, "speed">, offsetUs: number): number {
  const speed = clipSpeed(clip);
  return speed === 1 ? offsetUs : Math.round(offsetUs * speed);
}

/** The asset time a clip plays at timeline time `editedUs`. */
export const clipSourceAt = (clip: Pick<Clip, "startUs" | "inUs" | "speed">, editedUs: number) =>
  clip.inUs + clipSourceOffset(clip, editedUs - clip.startUs);

/** Where a clip's media ends, in its asset's time. */
export const clipOut = (clip: Pick<Clip, "inUs" | "durationUs" | "speed">) => clip.inUs + clipSourceOffset(clip, clip.durationUs);

export const videoTracks = (sequence: Sequence) => sequence.tracks.filter((t) => t.kind === "video");
export const audioTracks = (sequence: Sequence) => sequence.tracks.filter((t) => t.kind === "audio");

/** "V1", "A2": the track's number among its kind. */
export function trackNumber(sequence: Sequence, trackId: string): string {
  const track = sequence.tracks.find((t) => t.id === trackId);
  if (!track) return "";
  const index = sequence.tracks.filter((t) => t.kind === track.kind).findIndex((t) => t.id === trackId);
  return `${track.kind === "video" ? "V" : "A"}${index + 1}`;
}

/** The user's name for a track, else its number. */
export const trackLabel = (sequence: Sequence, track: SeqTrack) => track.name || trackNumber(sequence, track.id);

export const assetById = (project: OpenedProject | null | undefined, id: string): Asset | undefined =>
  project?.assets.find((a) => a.id === id);

export const streamOf = (project: OpenedProject | null | undefined, clip: Pick<Clip, "asset" | "stream">): Stream | undefined =>
  assetById(project, clip.asset)?.streams.find((s) => s.id === clip.stream);

/** What a clip plays as: its track's role (when it suits), else its stream's. */
export function clipRole(project: OpenedProject | null | undefined, track: SeqTrack, clip: Clip): Role | undefined {
  const stream = streamOf(project, clip);
  if (!stream) return undefined;
  const picture = (role: Role) => role === "screen" || role === "webcam" || role === "overlay";
  if (track.role && picture(track.role) === (stream.kind === "picture")) return track.role;
  return stream.role;
}

/** "Recording · Microphone", or just the file name for a file's only stream of a kind. */
export function clipName(project: OpenedProject | null | undefined, clip: Clip): string {
  const asset = assetById(project, clip.asset);
  if (!asset) return "Missing media";
  const stream = asset.streams.find((s) => s.id === clip.stream);
  const sameKind = asset.streams.filter((s) => s.kind === stream?.kind).length;
  if (!stream || (asset.kind !== "recording" && sameKind <= 1)) return asset.name;
  return `${asset.name} · ${stream.name}`;
}

export function findClip(sequence: Sequence, clipId: string): { track: SeqTrack; clip: Clip } | undefined {
  for (const track of sequence.tracks) {
    const clip = track.clips.find((c) => c.id === clipId);
    if (clip) return { track, clip };
  }
  return undefined;
}

/** `ids` with every clip linked to one of them (leaving out locked tracks: they never change). */
export function withPartners(sequence: Sequence, ids: Iterable<string>): string[] {
  const chosen = new Set(ids);
  const links = new Set<string>();
  for (const track of sequence.tracks) for (const clip of track.clips) if (chosen.has(clip.id) && clip.link) links.add(clip.link);
  for (const track of sequence.tracks) {
    if (track.locked) continue;
    for (const clip of track.clips) if (clip.link && links.has(clip.link)) chosen.add(clip.id);
  }
  return [...chosen];
}

/** The sound clips among `ids` (on audio tracks, not locked), and whether every one of them is muted. */
export function soundOf(sequence: Sequence, ids: Iterable<string>): { ids: string[]; muted: boolean } {
  const chosen = new Set(ids);
  const clips = sequence.tracks
    .filter((t) => t.kind === "audio" && !t.locked)
    .flatMap((t) => t.clips.filter((c) => chosen.has(c.id)));
  return { ids: clips.map((c) => c.id), muted: clips.length > 0 && clips.every((c) => c.mix?.muted) };
}

export const clipAt = (track: SeqTrack, us: number) => track.clips.find((c) => c.startUs <= us && us < clipEnd(c));

/** Time where nothing plays on any unlocked track, before the last clip's end: what `closeGaps` closes. */
export function timelineGaps(sequence: Sequence): EditedSpan[] {
  const clips = sequence.tracks.filter((t) => !t.locked).flatMap((t) => t.clips);
  clips.sort((a, b) => a.startUs - b.startUs);
  const gaps: EditedSpan[] = [];
  let end = 0;
  for (const clip of clips) {
    if (clip.startUs > end) gaps.push({ startUs: end, endUs: clip.startUs });
    end = Math.max(end, clipEnd(clip));
  }
  return gaps;
}

/** Every clip edge, sorted and unique, with 0. */
export function sequenceEdges(sequence: Sequence): number[] {
  const edges = new Set<number>([0]);
  for (const track of sequence.tracks) for (const clip of track.clips) {
    edges.add(clip.startUs);
    edges.add(clipEnd(clip));
  }
  return [...edges].sort((a, b) => a - b);
}

/**
 * The time on `assetId`'s own clock at timeline time `editedUs`, through its topmost picture
 * clip there (its screen first): where zooms and webcam focus are anchored.
 */
export function sourceAt(project: OpenedProject, assetId: string, editedUs: number, role: Role = "screen"): number | null {
  const tracks = videoTracks(project.sequence).reverse();
  const pick = (want?: Role) => {
    for (const track of tracks) {
      const clip = clipAt(track, editedUs);
      if (clip && clip.asset === assetId && (!want || clipRole(project, track, clip) === want)) {
        return clipSourceAt(clip, editedUs);
      }
    }
    return null;
  };
  return pick(role) ?? pick();
}

/** The recorded time in `[a, b)` of an asset's own clock: a recorder pause holds none. */
function recordedBetween(pauses: { startUs: number; endUs: number }[] | undefined, a: number, b: number): number {
  let recorded = 0;
  let cursor = a;
  for (const pause of [...(pauses ?? [])].sort((x, y) => x.startUs - y.startUs)) {
    recorded += Math.max(0, Math.min(b, pause.startUs) - cursor);
    cursor = Math.max(cursor, Math.min(b, pause.endUs));
  }
  return recorded + Math.max(0, b - cursor);
}

/**
 * Where cut time can be put back on a track: two clips of one source side by side with recorded
 * time missing between. A recorder pause alone is no cut.
 */
export function cutJoins(project: OpenedProject, track: SeqTrack): { clipId: string; atUs: number; gapUs: number }[] {
  const joins = [];
  for (let i = 0; i + 1 < track.clips.length; i++) {
    const left = track.clips[i];
    const right = track.clips[i + 1];
    const asset = assetById(project, left.asset);
    const out = clipOut(left);
    // Pieces of a clip played faster or slower can be a microsecond or two apart in the media.
    const slack = clipSpeed(left) === 1 ? 0 : Math.ceil(clipSpeed(left));
    if (
      asset?.kind !== "image" &&
      left.asset === right.asset &&
      left.stream === right.stream &&
      clipSpeed(left) === clipSpeed(right) &&
      clipEnd(left) === right.startUs &&
      out + slack < right.inUs
    ) {
      const gapUs = recordedBetween(asset?.pauses, out, right.inUs);
      if (gapUs > 0) joins.push({ clipId: left.id, atUs: right.startUs, gapUs });
    }
  }
  return joins;
}

/** A sound that can be transcribed, scanned for pauses or captioned. */
export interface SoundSource {
  key: string;
  label: string;
  speech: boolean;
  /** Some clip plays it on the timeline. */
  placed: boolean;
}

/**
 * Every sound stream in the project: speech first, then what is on the timeline. Speech is what
 * the timeline plays as speech (the sound's own role, or its track's), else its own role.
 */
export function soundSources(project: OpenedProject | null | undefined): SoundSource[] {
  if (!project) return [];
  const placed = new Set<string>();
  const spoken = new Set<string>();
  for (const track of project.sequence.tracks) {
    for (const clip of track.clips) {
      const key = streamKey(clip.asset, clip.stream);
      placed.add(key);
      if (clipRole(project, track, clip) === "mic") spoken.add(key);
    }
  }
  const sounds = project.assets.flatMap((asset) =>
    asset.streams
      .filter((s) => s.kind === "sound")
      .map((stream) => {
        const key = streamKey(asset.id, stream.id);
        const several = asset.streams.filter((s) => s.kind === "sound").length > 1;
        return {
          key,
          label: asset.kind === "recording" || several ? `${shortLabel(asset.name)} · ${stream.name}` : shortLabel(asset.name, 32),
          speech: placed.has(key) ? spoken.has(key) : stream.role === "mic",
          placed: placed.has(key),
        };
      }),
  );
  return sounds.sort((a, b) => Number(b.speech) - Number(a.speech) || Number(b.placed) - Number(a.placed));
}

/** `text` cut to `max` characters with an ellipsis, so lists and pickers keep their width. */
export function shortLabel(text: string, max = 24): string {
  return text.length <= max ? text : `${text.slice(0, max - 1).trimEnd()}…`;
}

/**
 * Snaps a block of `durationUs` starting near `startUs` so its start or end lands on a nearby
 * point (the playhead, clip edges), when within `snapUs`.
 */
export function snapStart(startUs: number, durationUs: number, points: number[], snapUs: number): number {
  let best = startUs;
  let bestDistance = snapUs;
  for (const point of points) {
    for (const candidate of [point, point - durationUs]) {
      const distance = Math.abs(candidate - startUs);
      if (distance < bestDistance) {
        best = candidate;
        bestDistance = distance;
      }
    }
  }
  return Math.max(0, Math.round(best));
}

/** How long a clip of this asset starts out (images show for 5 s). */
export const defaultClipUs = (asset: Asset) =>
  asset.kind === "image" || asset.kind === "graphic" ? Math.min(5_000_000, asset.durationUs) : asset.durationUs;

/** The kinds of track an asset's streams go on. */
export const assetKinds = (asset: Asset | undefined) => ({
  video: !!asset?.streams.some((s) => s.kind === "picture"),
  audio: !!asset?.streams.some((s) => s.kind === "sound"),
});

const RULER_STEPS_US = [
  100_000, 200_000, 500_000, 1_000_000, 2_000_000, 5_000_000, 10_000_000, 15_000_000,
  30_000_000, 60_000_000, 120_000_000, 300_000_000, 600_000_000, 1_800_000_000, 3_600_000_000,
];

/** The smallest ruler step that keeps labels at least `minPx` apart. */
export function rulerStepUs(pxPerUs: number, minPx = 72): number {
  if (!(pxPerUs > 0)) return RULER_STEPS_US[RULER_STEPS_US.length - 1];
  return RULER_STEPS_US.find((step) => step * pxPerUs >= minPx) ?? RULER_STEPS_US[RULER_STEPS_US.length - 1];
}

/** `m:ss`, with tenths when the step is under a second. */
export function formatRulerLabel(timeUs: number, stepUs: number): string {
  const tenths = Math.round(timeUs / 100_000);
  const minutes = Math.floor(tenths / 600);
  const seconds = String(Math.floor((tenths % 600) / 10)).padStart(2, "0");
  return stepUs < 1_000_000 ? `${minutes}:${seconds}.${tenths % 10}` : `${minutes}:${seconds}`;
}

const sameFields = <T extends object>(a: T, b: T) => {
  const keys = Object.keys(a) as (keyof T)[];
  return keys.length === Object.keys(b).length && keys.every((key) => Object.is(a[key], b[key]));
};

/**
 * `next` with every clip and track that did not change taken from `previous`, so components
 * that compare by identity (each clip on the timeline) re-render only for what an edit changed.
 */
export function shareSequence(previous: Sequence | undefined, next: Sequence): Sequence {
  if (!previous) return next;
  const oldTracks = new Map(previous.tracks.map((t) => [t.id, t]));
  let allSame = previous.tracks.length === next.tracks.length && previous.magnetic === next.magnetic;
  const tracks = next.tracks.map((track, index) => {
    const old = oldTracks.get(track.id);
    if (!old) {
      allSame = false;
      return track;
    }
    const oldClips = new Map(old.clips.map((c) => [c.id, c]));
    let clipsSame = old.clips.length === track.clips.length;
    const clips = track.clips.map((clip, i) => {
      const was = oldClips.get(clip.id);
      if (was && sameFields(was, clip)) {
        if (old.clips[i] !== was) clipsSame = false;
        return was;
      }
      clipsSame = false;
      return clip;
    });
    const { clips: _a, ...fields } = track;
    const { clips: _b, ...oldFields } = old;
    const shared = clipsSame && sameFields(fields, oldFields) ? old : { ...track, clips: clipsSame ? old.clips : clips };
    if (shared !== old || previous.tracks[index] !== old) allSame = false;
    return shared;
  });
  return allSame ? previous : { ...next, tracks };
}

/** Clips narrower than this on screen, side by side, draw as one run: each is too thin to see or aim at. */
export const RUN_CLIP_PX = 3;

export type DrawnClip = { clip: Clip; index: number; run?: undefined } | { run: Clip[]; index: number; clip?: undefined };

/**
 * The clips of a track as they are drawn. Neighbouring clips thinner than `RUN_CLIP_PX`, of one
 * stream and with no visible space between them, become a run; `apart` clips (selected, missing)
 * stay on their own. A timeline cut thousands of times, zoomed out, then costs a few elements.
 */
export function groupDenseClips(clips: { clip: Clip; index: number }[], pxPerUs: number, apart: (clip: Clip) => boolean): DrawnClip[] {
  const out: DrawnClip[] = [];
  let run: Clip[] = [];
  let runIndex = 0;
  const close = () => {
    if (run.length === 1) out.push({ clip: run[0], index: runIndex });
    else if (run.length > 1) out.push({ run, index: runIndex });
    run = [];
  };
  for (const { clip, index } of clips) {
    if (clip.durationUs * pxPerUs >= RUN_CLIP_PX || apart(clip)) {
      close();
      out.push({ clip, index });
      continue;
    }
    const last = run[run.length - 1];
    if (last && (last.asset !== clip.asset || last.stream !== clip.stream || (clip.startUs - clipEnd(last)) * pxPerUs >= 1)) close();
    if (run.length === 0) runIndex = index;
    run.push(clip);
  }
  close();
  return out;
}

/** The clip of a run (in order) at `us`, or the one nearest it in a gap. */
export function runClipAt(run: Clip[], us: number): Clip {
  let lo = 0;
  let hi = run.length - 1;
  while (lo < hi) {
    const mid = (lo + hi) >> 1;
    if (clipEnd(run[mid]) <= us) lo = mid + 1;
    else hi = mid;
  }
  const clip = run[lo];
  const before = run[lo - 1];
  return before && us < clip.startUs && us - clipEnd(before) < clip.startUs - us ? before : clip;
}

/**
 * Marks at `atUs` as drawn: one each, or a band from `atUs` to `toUs` over those less than a
 * pixel apart. Marks that close have no room for anything to press.
 */
export function groupDenseMarks<T extends { atUs: number }>(marks: T[], pxPerUs: number): (T | { atUs: number; toUs: number; count: number })[] {
  const out: (T | { atUs: number; toUs: number; count: number })[] = [];
  for (let i = 0; i < marks.length; ) {
    let last = i;
    while (last + 1 < marks.length && (marks[last + 1].atUs - marks[last].atUs) * pxPerUs < 1) last++;
    out.push(last === i ? marks[i] : { atUs: marks[i].atUs, toUs: marks[last].atUs, count: last - i + 1 });
    i = last + 1;
  }
  return out;
}

/** The muted stretches (the sound's own time) over a run, on the timeline: joined when they would touch on screen. */
export function runMutes(run: Clip[], mutes: { startUs: number; endUs: number }[], pxPerUs: number): { startUs: number; endUs: number }[] {
  const sorted = [...mutes].sort((a, b) => a.startUs - b.startUs);
  const marks: { startUs: number; endUs: number }[] = [];
  for (const clip of run) {
    const out = clipOut(clip);
    let lo = 0;
    let hi = sorted.length;
    while (lo < hi) {
      const mid = (lo + hi) >> 1;
      if (sorted[mid].endUs <= clip.inUs) lo = mid + 1;
      else hi = mid;
    }
    const perSource = clip.durationUs / Math.max(1, out - clip.inUs);
    for (let i = lo; i < sorted.length && sorted[i].startUs < out; i++) {
      const startUs = clip.startUs + (Math.max(sorted[i].startUs, clip.inUs) - clip.inUs) * perSource;
      const endUs = clip.startUs + (Math.min(sorted[i].endUs, out) - clip.inUs) * perSource;
      const last = marks[marks.length - 1];
      if (last && (startUs - last.endUs) * pxPerUs < 1) last.endUs = Math.max(last.endUs, endUs);
      else marks.push({ startUs, endUs });
    }
  }
  return marks;
}
