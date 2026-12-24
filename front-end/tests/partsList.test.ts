import test from "node:test";
import assert from "node:assert/strict";
import { momentAt, partsToPlace, playsAt, type PartDraft } from "../src/lib/parts";
import type { OpenedProject } from "../src/lib/types";

/** A recording cut at 4 s (its 4 to 6 s are gone) then played at double speed, a graphic over it. */
const project = {
  assets: [
    { id: "rec", kind: "recording" },
    { id: "g", kind: "graphic" },
  ],
  sequence: {
    tracks: [
      {
        kind: "video",
        clips: [
          { id: "c1", asset: "rec", stream: "s", startUs: 0, inUs: 0, durationUs: 4_000_000 },
          { id: "c2", asset: "rec", stream: "s", startUs: 4_000_000, inUs: 6_000_000, durationUs: 2_000_000, speed: 2 },
        ],
      },
      { kind: "video", clips: [{ id: "c3", asset: "g", stream: "p", startUs: 1_000_000, inUs: 0, durationUs: 1_000_000 }] },
    ],
  },
} as unknown as OpenedProject;
const at = (sourceUs: number) => ({ media: "rec", sourceUs });

test("a moment stays on its recording through cuts and speed", () => {
  assert.equal(playsAt(project, at(3_000_000)), 3_000_000);
  assert.equal(playsAt(project, at(5_000_000)), null, "cut");
  assert.equal(playsAt(project, at(8_000_000)), 5_000_000);
  // Under the graphic: the recording, never the graphic's own clock.
  assert.deepEqual(momentAt(project, 1_500_000), at(1_500_000));
  assert.deepEqual(momentAt(project, 5_000_000), at(8_000_000));
  assert.equal(momentAt(project, 9_000_000), null);
});

test("the list goes to the app in the order it plays, without cut answers", () => {
  const draft = (title: string, start: number, answers: number[]): PartDraft => ({
    key: title,
    kind: "myth",
    title: ` ${title} `,
    at: at(start),
    answers: answers.map((us) => ({ at: at(us), isTrue: true })),
  });
  const { parts, cut } = partsToPlace(project, [draft("late", 7_000_000, []), draft("first", 1_000_000, [5_000_000, 3_000_000]), draft("gone", 4_500_000, [])]);
  assert.deepEqual(
    parts.map((p) => [p.title, p.atUs, p.answers]),
    [
      ["first", 1_000_000, [{ atUs: 3_000_000, isTrue: true, quick: false }]],
      ["late", 4_500_000, []],
    ],
  );
  assert.deepEqual(cut.map((t) => t.trim()), ["gone"]);
});
