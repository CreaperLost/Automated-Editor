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
  library: "Added from the library",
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
/** A library id ("whoosh-fast") as a name ("Whoosh fast"). */
const named = (id: string) => {
  const words = id.replace(/[-_]+/g, " ").trim();
  return words.charAt(0).toUpperCase() + words.slice(1);
};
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
  // "Placed whoosh-fast at 0:01.00 as clip …": from the library, by its name.
  const placed = batch.action === "library" ? /^Placed (\S+) at \S+ as clip/.exec(first)?.[1] : undefined;
  if (placed) return `Added the ${/over the whole frame/.test(first) ? "clip" : "sound"} ${named(placed)}${at}`;
  const cues = batch.action === "library" ? /^Placed (\d+) cues? at/.exec(first)?.[1] : undefined;
  if (cues) return `Added ${some(Number(cues), "sound", "sounds")} to the graphics`;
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

/** A run of changes of one kind reads as one line (UI-28); `text` null: shown one by one. */
export interface ChangeRun {
  text: string | null;
  batches: ProposalBatch[];
}

/** Changes of one kind in a row, this many or more, fold into one line. */
const RUN_LENGTH = 3;

/** What a change is one of, for a run: the start of the line, one and many. */
function sortOf(batch: ProposalBatch): [verb: string, one: string, many: string] | null {
  if (batch.kind !== "action" || batch.status === "pending") return null;
  const text = actionText(batch);
  if (/^Added the sound /.test(text)) return ["Added", "sound", "sounds"];
  if (/^Added the clip /.test(text)) return ["Added", "clip", "clips"];
  if (batch.action === "graphic_add") return ["Added", "graphic", "graphics"];
  if (batch.action === "graphic_set") return ["Changed graphics", "time", "times"];
  if (batch.action === "graphic_write_file") return ["Rewrote graphics", "time", "times"];
  const effect = /^(Added|Moved|Removed|Ended) an? /.exec(text);
  if (batch.action === "effects" && effect) return [effect[1], "effect", "effects"];
  return null;
}

/** `batches` (as listed) with every run of one kind, one outcome and one agent put together. */
export function inRuns(batches: ProposalBatch[]): ChangeRun[] {
  const runs: { key: string | null; batches: ProposalBatch[] }[] = [];
  for (const batch of batches) {
    const sort = sortOf(batch);
    const key = sort && [...sort, batch.status, batch.agent].join("|");
    const last = runs[runs.length - 1];
    if (last && key !== null && last.key === key) last.batches.push(batch);
    else runs.push({ key, batches: [batch] });
  }
  return runs.flatMap(({ batches: run }): ChangeRun[] => {
    if (run.length < RUN_LENGTH) return run.map((batch) => ({ text: null, batches: [batch] }));
    const [verb, one, many] = sortOf(run[0])!;
    const times = run
      .map((b) => TIME.exec(detailLines(b)[0] ?? "")?.[1])
      .filter((t): t is string => !!t)
      .sort((a, b) => seconds(a) - seconds(b));
    const [from, to] = [times[0], times[times.length - 1]];
    const when = !from ? "" : from === to ? ` at ${from}` : `, ${from} to ${to}`;
    return [{ text: `${verb} ${some(run.length, one, many)}${when}`, batches: run }];
  });
}

/** What waits for the user first, then what happened, newest first (the order they come in). */
export function inOrder(batches: ProposalBatch[]): ProposalBatch[] {
  return [...batches.filter((b) => b.status === "pending"), ...batches.filter((b) => b.status !== "pending")];
}
