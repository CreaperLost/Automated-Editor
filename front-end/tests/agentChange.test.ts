import test from "node:test";
import assert from "node:assert/strict";
import { STATE_WORD, changeState, changeText, detailLines, inOrder, inRuns } from "../src/lib/agentChange";
import type { ProposalBatch, ProposalItem } from "../src/lib/types";

const batch = (over: Partial<ProposalBatch>): ProposalBatch => ({
  id: "p-1",
  agent: "Claude",
  reason: "",
  createdAt: "2026-12-23T10:00:00Z",
  baseRevision: 3,
  kind: "action",
  status: "accepted",
  auto: false,
  appliedRevision: 4,
  summary: [],
  items: [],
  stale: false,
  canUndo: false,
  ...over,
});
const item = (kind: ProposalItem["kind"], at: number, state: ProposalItem["state"] = "pending"): ProposalItem => ({
  id: `i-${at}`,
  kind,
  state,
  text: "um",
  wordIds: [],
  editedStartUs: at * 1e6,
  editedEndUs: at * 1e6 + 1,
  alreadyCut: false,
  stale: false,
});

test("a change reads as one plain sentence with its time (UI-23)", () => {
  const effect = batch({
    action: "effects",
    summary: ["Added snap zoom fx-2, 0:32.0-0:33.0 on what the recording shows there.", "Revision 12; `undo` takes it back."],
  });
  assert.equal(changeText(effect), "Added a snap zoom at 0:32");
  assert.deepEqual(detailLines(effect), [effect.summary[0]]);
  assert.equal(changeText(batch({ action: "silence", summary: ["Cut 14 pauses.", "Length 5:26.10 → 5:20.10."] })), "Cut the pauses: the video is 6 s shorter");
  assert.equal(changeText(batch({ kind: "edits", reason: "Added a red arrow at 0:32. It points at the building." })), "Added a red arrow at 0:32");
  const cuts = [item("filler", 12, "accepted"), item("filler", 40, "accepted"), item("retake", 61, "rejected")];
  assert.equal(changeText(batch({ kind: "cuts", items: cuts })), "Cut 2 filler words from 0:12");
  assert.equal(changeText(batch({ kind: "cuts", status: "pending", items: [item("retake", 61)] })), "Cut out 1 repeated take at 1:01");
});

test("no row holds a tool's name, an id or a technical value", () => {
  const rows = [
    batch({ action: "graphic_write_file", summary: ["Wrote graphics/g-12ab/index.html (3 edits)."] }),
    batch({ action: "graphic_add", summary: ['Added "Key point" (clip c-9f) at 0:41.2.'] }),
    batch({ action: "something_new", summary: ["Set borderEdge to torn."] }),
    batch({ kind: "edits", reason: "Moved clip-7 by 250000 with `edits`" }),
    batch({ kind: "edits", reason: "Set data-cues=pop" }),
    batch({ kind: "rule", preset: "Gaming", reason: "Never cut the laughs." }),
  ].map(changeText);
  assert.deepEqual(rows, [
    "Rewrote a graphic",
    "Added “Key point” at 0:41",
    "Changed the video",
    "Changed the timeline",
    "Changed the timeline",
    "Added a rule to Gaming: never cut the laughs",
  ]);
});

test("each state has its own word, and what waits comes first", () => {
  const all = [
    batch({ id: "a" }),
    batch({ id: "b", status: "rejected" }),
    batch({ id: "c", status: "pending" }),
    batch({ id: "d", status: "undone" }),
    batch({ id: "e", status: "pending", stale: true }),
  ];
  assert.deepEqual(inOrder(all).map((b) => b.id), ["c", "e", "a", "b", "d"]);
  assert.equal(new Set(all.map((b) => STATE_WORD[changeState(b)])).size, 5);
});

test("a sound or clip is named, and a run of one kind is one line that opens (UI-28)", () => {
  const sound = (id: string, name: string, at: string) =>
    batch({ id, action: "library", summary: [`Placed ${name} at ${at} as clip c-1 (media a-2).`, "Revision 9; `undo` takes it back."] });
  assert.equal(changeText(sound("a", "pop", "1:48.20")), "Added the sound Pop at 1:48");
  assert.equal(
    changeText(batch({ action: "library", summary: ["Placed mind-blown at 0:05.00 as clip c-1 (media a-2), over the whole frame."] })),
    "Added the clip Mind blown at 0:05",
  );
  const listed = [
    sound("a", "pop", "1:55.00"),
    sound("b", "whoosh-fast", "1:30.00"),
    sound("c", "pop", "1:21.00"),
    batch({ id: "d", action: "graphic_add", summary: ['Added "Key point" at 0:41.2.'] }),
    batch({ id: "e", action: "silence", summary: ["Cut 14 pauses."] }),
    sound("f", "pop", "0:10.00"),
    { ...sound("g", "pop", "0:09.00"), status: "undone" as const },
    sound("h", "pop", "0:08.00"),
  ];
  const runs = inRuns(listed);
  assert.deepEqual(runs.map((r) => r.text), ["Added 3 sounds, 1:21 to 1:55", null, null, null, null, null]);
  assert.deepEqual(runs.flatMap((r) => r.batches.map((b) => b.id)), listed.map((b) => b.id));
});
