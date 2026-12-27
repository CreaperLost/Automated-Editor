import type { HomeVideo, StreamPlan, StreamStep } from "./types";

/** Where a stream is: planned (nothing recorded yet), streamed (its recording is in), or clipped. */
export type StreamState = "planned" | "streamed" | "clipped";

export function streamState(video: HomeVideo): StreamState {
  if (video.stage === "idea") return "planned";
  return video.clips > 0 ? "clipped" : "streamed";
}

/** The streams among Home's videos: the next planned one first, then the rest by start, newest first. */
export function streams(videos: HomeVideo[], now = Date.now()): HomeVideo[] {
  const at = (v: HomeVideo) => (v.stream?.startsAt ? new Date(v.stream.startsAt).getTime() : v.changedAtMs);
  const coming = (v: HomeVideo) => streamState(v) === "planned" && at(v) >= now - 6 * 3_600_000;
  return videos
    .filter((v) => v.stream && !v.missing)
    .sort((a, b) => Number(coming(b)) - Number(coming(a)) || (coming(a) ? at(a) - at(b) : at(b) - at(a)));
}

const two = (n: number) => String(n).padStart(2, "0");

/** `1 h 05 min`, `45 min`. */
export function minutesText(minutes: number): string {
  const h = Math.floor(minutes / 60);
  return h > 0 ? `${h} h ${two(minutes % 60)} min` : `${minutes} min`;
}

/**
 * When each step of the run list starts: the clock time when the stream has a start
 * (`20:10`), else the time into the stream (`0:10`).
 */
export function runTimes(plan: Pick<StreamPlan, "startsAt" | "steps">): string[] {
  const start = plan.startsAt ? new Date(plan.startsAt) : null;
  const valid = start && !Number.isNaN(start.getTime());
  let into = 0;
  return plan.steps.map((step) => {
    const at = into;
    into += Math.max(0, step.minutes || 0);
    if (valid) {
      const t = new Date(start.getTime() + at * 60_000);
      return `${two(t.getHours())}:${two(t.getMinutes())}`;
    }
    return `${Math.floor(at / 60)}:${two(at % 60)}`;
  });
}

/** When the run list ends, from its start (`22:15`), or null with no start. */
export function endTime(plan: Pick<StreamPlan, "startsAt" | "steps">): string | null {
  if (!plan.startsAt) return null;
  const start = new Date(plan.startsAt);
  if (Number.isNaN(start.getTime())) return null;
  const t = new Date(start.getTime() + totalMinutes(plan.steps) * 60_000);
  return `${two(t.getHours())}:${two(t.getMinutes())}`;
}

export const totalMinutes = (steps: StreamStep[]) => steps.reduce((sum, s) => sum + Math.max(0, s.minutes || 0), 0);

/** `Tue 30 Dec, 20:00`, or `No date yet`. */
export function whenText(startsAt: string | undefined): string {
  if (!startsAt) return "No date yet";
  const t = new Date(startsAt);
  if (Number.isNaN(t.getTime())) return "No date yet";
  const day = t.toLocaleDateString("en-GB", { weekday: "short", day: "numeric", month: "short" });
  return `${day}, ${two(t.getHours())}:${two(t.getMinutes())}`;
}

/** A run list to start from: what most streams have. */
export const FIRST_STEPS: StreamStep[] = [
  { text: "Hello, and what today is about", minutes: 5 },
  { text: "The main part", minutes: 60 },
  { text: "Questions from chat", minutes: 10 },
  { text: "What is next, and goodbye", minutes: 5 },
];

/** The step at `index` moved by `by` (-1 up, 1 down), the list kept whole. */
export function moveStep(steps: StreamStep[], index: number, by: -1 | 1): StreamStep[] {
  const to = index + by;
  if (to < 0 || to >= steps.length) return steps;
  const next = steps.slice();
  [next[index], next[to]] = [next[to], next[index]];
  return next;
}

/** The plan as saved, so an unchanged one is not saved again. */
export const planKey = (plan: StreamPlan) => JSON.stringify([plan.startsAt ?? "", plan.steps, plan.notes, plan.link ?? ""]);
