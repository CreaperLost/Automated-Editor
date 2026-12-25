import type { HomeVideo, VideoStage } from "./types";

/** The stages a video goes through, as Home's steps name them. */
export const STAGES: { id: VideoStage; label: string }[] = [
  { id: "idea", label: "Idea" },
  { id: "recorded", label: "Recorded" },
  { id: "editing", label: "Editing" },
  { id: "ready", label: "Ready" },
  { id: "published", label: "Published" },
];

/** How many of the steps are reached: 1 for an idea, 5 once it is out. */
export const stepsReached = (stage: VideoStage) => STAGES.findIndex((s) => s.id === stage) + 1;

/** Whether two paths name one folder, however each is written (`C:/a`, `c:\a\`). */
export function samePath(a: string, b: string): boolean {
  const key = (p: string) => p.replace(/\\/g, "/").replace(/\/+$/, "").toLowerCase();
  return key(a) === key(b);
}

/** Where a next step leads: the Record page, the editor, or the upload step of its Export page. */
export type NextGoes = "record" | "edit" | "upload";

export interface NextStep {
  label: string;
  goes: NextGoes;
  /** Nothing is left to do: a quiet button. */
  done?: boolean;
}

/** What a video needs next. None of these starts an export or an upload by itself. */
export function nextStep(video: HomeVideo): NextStep {
  switch (video.stage) {
    case "idea":
      // A faceless video is written, not recorded: its own tab says what comes next.
      return video.faceless ? { label: "Carry on", goes: "edit" } : { label: "Record", goes: "record" };
    case "recorded":
      return { label: "Start editing", goes: "edit" };
    case "editing":
      return { label: "Carry on editing", goes: "edit" };
    case "ready":
      return { label: "Upload", goes: "upload" };
    case "published":
      return { label: "Open", goes: "edit", done: true };
  }
}

const count = (n: number, one: string) => `${n} ${one}${n === 1 ? "" : "s"}`;

/** `17:32`, or `1:02:05` past an hour. */
export function lengthText(us: number): string {
  const total = Math.max(0, Math.round(us / 1_000_000));
  const two = (n: number) => String(n).padStart(2, "0");
  const minutes = Math.floor(total / 60) % 60;
  const hours = Math.floor(total / 3600);
  return hours > 0 ? `${hours}:${two(minutes)}:${two(total % 60)}` : `${minutes}:${two(total % 60)}`;
}

/** Where a video stands, in a sentence. */
export function stageText(video: HomeVideo): string {
  switch (video.stage) {
    case "idea":
      return video.faceless ? "Being written" : "Nothing recorded yet";
    case "recorded":
      return video.recordings.length > 0 ? `${count(video.recordings.length, "recording")}, not edited yet` : "Not edited yet";
    case "editing":
      return video.changedSinceExport ? "Edited since the last export" : "Being edited";
    case "ready":
      return "Exported, not uploaded yet";
    case "published":
      if (video.upload === "scheduled") return "Scheduled on YouTube";
      if (video.upload !== "published") return "On its way to YouTube";
      return video.visibility ? `On YouTube, ${video.visibility}` : "On YouTube";
  }
}

/** What else the project holds: its length, shorts and clips. */
export function videoFacts(video: HomeVideo): string[] {
  return [
    video.durationUs > 0 && lengthText(video.durationUs),
    video.faceless && `Faceless, ${video.faceless}`,
    video.shorts > 0 && count(video.shorts, "short"),
    video.clips > 0 && count(video.clips, "clip"),
  ].filter((fact): fact is string => !!fact);
}

/** "Today", "Yesterday", "3 days ago", then the date. */
export function dayText(ms: number, now = Date.now()): string {
  if (!ms) return "";
  const midnight = (t: number) => new Date(t).setHours(0, 0, 0, 0);
  const days = Math.round((midnight(now) - midnight(ms)) / 86_400_000);
  if (days <= 0) return "Today";
  if (days === 1) return "Yesterday";
  if (days < 7) return `${days} days ago`;
  const date = new Date(ms);
  const sameYear = date.getFullYear() === new Date(now).getFullYear();
  return date.toLocaleDateString("en-GB", { day: "numeric", month: "short", year: sameYear ? undefined : "numeric" });
}

/** The video Home puts first: the one changed last that is still being made. */
export const toContinue = (videos: HomeVideo[]): HomeVideo | undefined => videos.find((v) => !v.missing && v.stage !== "published");
