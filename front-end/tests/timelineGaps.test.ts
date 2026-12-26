import test from "node:test";
import assert from "node:assert/strict";
import { timelineGaps } from "../src/lib/sequence";
import type { Clip, Sequence, SeqTrack } from "../src/lib/types";

const clip = (startUs: number, durationUs: number): Clip => ({ id: `c${startUs}`, asset: "rec", stream: "mic", startUs, inUs: 0, durationUs });
const sequence = (...tracks: { clips: Clip[]; locked?: boolean }[]) =>
  ({ tracks: tracks.map((t, i) => ({ id: `t${i}`, kind: "video", ...t }) as unknown as SeqTrack) }) as Sequence;

test("a gap is time with nothing on any track, the start included and the end left out", () => {
  const two = sequence({ clips: [clip(20, 30), clip(70, 10)] }, { clips: [clip(25, 35)] });
  assert.deepEqual(timelineGaps(two), [
    { startUs: 0, endUs: 20 },
    { startUs: 60, endUs: 70 },
  ]);
  assert.deepEqual(timelineGaps(sequence({ clips: [clip(0, 50), clip(50, 10)] })), []);
  assert.deepEqual(timelineGaps(sequence({ clips: [] })), []);
});

test("a locked track neither fills a gap nor makes one", () => {
  const locked = { clips: [clip(0, 100)], locked: true };
  assert.deepEqual(timelineGaps(sequence(locked, { clips: [clip(10, 20)] })), [{ startUs: 0, endUs: 10 }]);
  assert.deepEqual(timelineGaps(sequence(locked)), []);
});
