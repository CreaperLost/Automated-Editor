import type { ProposalBatch, ProposalItem } from "./types";

/** What became of a change an agent made or proposed (UI-23). */
export type ChangeState = "waiting" | "outdated" | "accepted" | "refused" | "undone" | "withdrawn";

export function changeState(batch: ProposalBatch): ChangeState {
  if (batch.status === "pending") return batch.stale ? "outdated" : "waiting";
  if (batch.status === "accepted") return "accepted";
  if (batch.status === "rejected") return "refused";
  return batch.status === "undone" ? "undone" : "withdrawn";
}

/** The word that goes with each state's icon. */
export const STATE_WORD: Record<ChangeState, string> = {
  waiting: "Waiting for you",
  outdated: "Out of date",
  accepted: "Accepted",
  refused: "Not accepted",
  undone: "Taken back",
  withdrawn: "Withdrawn by the agent",
};

/** What each of the app's actions did, in the past tense. */
const ACTIONS: Record<string, string> = {
  silence: "Cut the pauses",
  gaps: "Closed the gaps",
  fillers: "Cut filler words",
  mouth_noises: "Muted mouth noises",
  zooms: "Changed the zooms",
  layouts: "Changed the layouts",
  effects: "Changed the effects",
  chapters: "Updated the chapters",
  captions: "Edited the captions",
  clips: "Changed the clips",
  shorts: "Changed the shorts",
  short_from_take: "Made a short from a take",
  short_footage: "Put footage under a short",
  bring_in_line: "Brought in a line",
  graphic_add: "Added a graphic",
  graphic_set: "Changed a graphic",
  graphic_write_file: "Rewrote a graphic",
  library: "Used something from the library",
  media_import: "Imported media",
  speed: "Changed the speed",
  settings: "Changed the settings",
  check: "Fixed what the check found",
};

/** A time as the app writes it (`0:32`, `1:02:03`, `0:32.5`), to the second. */
const TIME = /\b(\d{1,2}(?::\d{2}){1,2})(?:\.\d+)?\b/;
/** Ids, code and units nobody but a programmer reads. */
const TECHNICAL = /`|\b\w+_\w+\b|\b[a-z]{1,8}-[0-9a-f]*\d[0-9a-f]*\b|\b\d{5,}\b|[a-z][A-Z]|[{}<>=]|\brevision\b/;

const clock = (us: number) => {
  const s = Math.floor(us / 1e6);
  return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`;
};
const seconds = (time: string) => time.split(":").reduce((sum, part) => sum * 60 + Number(part), 0);
const some = (n: number, one: string, many: string) => `${n} ${n === 1 ? one : many}`;
const lower = (text: string) => text.charAt(0).toLowerCase() + text.slice(1);

/** The lines of a change worth reading: not the ones written for the agent. */
export function detailLines(batch: ProposalBatch): string[] {
  return batch.summary.filter((line) => !/^Revision \d+/.test(line));
}

/** An agent's own sentence, when anyone can read it: its first one, with no full stop. */
function readable(text: string): string | null {
  const first = text.trim().split(/(?<=[.!?])\s+|\n/)[0]?.replace(/[.\s]+$/, "") ?? "";
  return first.length >= 4 && first.length <= 140 && !TECHNICAL.test(first) ? first.charAt(0).toUpperCase() + first.slice(1) : null;
}

function cutsText(items: ProposalItem[], done: boolean): string {
  const taken = done ? items.filter((i) => i.state === "accepted") : items;
  const cut = taken.length > 0 ? taken : items;
  const n = (kind: ProposalItem["kind"]) => cut.filter((i) => i.kind === kind).length;
  const parts = [
    n("filler") && some(n("filler"), "filler word", "filler words"),
    n("retake") && some(n("retake"), "repeated take", "repeated takes"),
    n("drink") && some(n("drink"), "sip", "sips"),
    n("cut") && some(n("cut"), "part", "parts"),
  ].filter(Boolean) as string[];
  const list = parts.length > 1 ? `${parts.slice(0, -1).join(", ")} and ${parts[parts.length - 1]}` : (parts[0] ?? "nothing");
  const starts = cut.map((i) => i.editedStartUs).filter((us): us is number => us !== null);
  const at = starts.length === 0 ? "" : ` ${cut.length === 1 ? "at" : "from"} ${clock(Math.min(...starts))}`;
  return `${done ? "Cut" : "Cut out"} ${list}${at}`;
}

function actionText(batch: ProposalBatch): string {
  const lines = detailLines(batch);
  const first = lines[0] ?? batch.reason;
  const time = TIME.exec(first)?.[1];
  const at = time ? ` at ${time}` : "";
  if (batch.action === "effects") {
    // "Added snap zoom fx-2, 0:32.0-0:33.0 on what the recording shows there."
    const effect = /^(Added|Moved|Removed|Ended) (?:the )?([a-z][a-z ]+?)(?= \S*\d|,|\.|$)/.exec(first);
    if (effect) return `${effect[1]} ${/^[aeiou]/.test(effect[2]) ? "an" : "a"} ${effect[2]}${at}`;
  }
  const base = ACTIONS[batch.action ?? ""] ?? "Changed the video";
  const name = /["“]([^"”]{2,40})["”]/.exec(first)?.[1];
  if (name && (batch.action === "graphic_add" || batch.action === "library") && !TECHNICAL.test(name)) return `Added “${name}”${at}`;
  const length = lines.map((l) => /^Length (\S+) → (\S+?)\.?$/.exec(l)).find(Boolean);
  if (length) {
    const change = seconds(length[2]) - seconds(length[1]);
    if (Math.abs(change) >= 1) return `${base}: the video is ${Math.round(Math.abs(change))} s ${change < 0 ? "shorter" : "longer"}`;
  }
  return base + at;
}

/** A change in one plain sentence: what it did (or would do) to the video, and when. */
export function changeText(batch: ProposalBatch): string {
  const done = batch.status === "accepted" || batch.status === "undone";
  const own = readable(batch.reason);
  if (batch.kind === "cuts") return cutsText(batch.items, done);
  if (batch.kind === "action") return actionText(batch);
  if (batch.kind === "rule") return `${done ? "Added" : "Add"} a rule to ${batch.preset ?? "a preset"}${own ? `: ${lower(own)}` : ""}`;
  if (batch.kind === "stock") return own ?? `${done ? "Added" : "Add"} stock clips from Pexels`;
  if (batch.kind === "hype") return own ?? `${done ? "Added" : "Add"} sounds and effects to the big moments`;
  return own ?? `${done ? "Changed" : "Change"} the timeline`;
}

/** What waits for the user first, then what happened, newest first (the order they come in). */
export function inOrder(batches: ProposalBatch[]): ProposalBatch[] {
  return [...batches.filter((b) => b.status === "pending"), ...batches.filter((b) => b.status !== "pending")];
}
