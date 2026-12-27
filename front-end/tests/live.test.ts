import test from "node:test";
import assert from "node:assert/strict";
import { endTime, minutesText, moveStep, planKey, runTimes, streamState, streams, totalMinutes, whenText } from "../src/lib/live";
import type { HomeVideo, StreamPlan, VideoStage } from "../src/lib/types";

const video = (name: string, stage: VideoStage, more: Partial<HomeVideo> = {}): HomeVideo => ({
  path: `/${name}`, name, stage, missing: false, changedAtMs: 1, durationUs: 0, recordings: [], shorts: 0, clips: 0, changedSinceExport: false, ...more,
});
const plan = (more: Partial<StreamPlan> = {}): StreamPlan => ({ steps: [], notes: "", ...more });

test("each step of the run list starts when the ones before it end", () => {
  const steps = [
    { text: "Hello", minutes: 5 },
    { text: "Rob every shop", minutes: 70 },
    { text: "Chat", minutes: 10 },
  ];
  assert.deepEqual(runTimes({ startsAt: "2026-12-30T20:00", steps }), ["20:00", "20:05", "21:15"]);
  assert.equal(endTime({ startsAt: "2026-12-30T20:00", steps }), "21:25");
  // With no start, the time into the stream.
  assert.deepEqual(runTimes({ steps }), ["0:00", "0:05", "1:15"]);
  assert.equal(endTime({ steps }), null);
  // Past midnight the clock goes round.
  assert.deepEqual(runTimes({ startsAt: "2026-12-30T23:50", steps }), ["23:50", "23:55", "01:05"]);
  assert.equal(totalMinutes(steps), 85);
  assert.equal(minutesText(85), "1 h 25 min");
  assert.equal(minutesText(45), "45 min");
});

test("a stream is planned until its recording is in, then clipped once it has clips", () => {
  assert.equal(streamState(video("a", "idea")), "planned");
  assert.equal(streamState(video("a", "recorded")), "streamed");
  assert.equal(streamState(video("a", "editing", { clips: 3 })), "clipped");
});

test("the Live list holds only streams: the next one coming first, then the latest", () => {
  const now = new Date("2026-12-27T12:00").getTime();
  const list = streams(
    [
      video("not a stream", "idea"),
      video("old", "editing", { stream: plan({ startsAt: "2026-12-01T20:00" }) }),
      video("next week", "idea", { stream: plan({ startsAt: "2027-01-03T20:00" }) }),
      video("tomorrow", "idea", { stream: plan({ startsAt: "2026-12-28T20:00" }) }),
      video("last night", "recorded", { stream: plan({ startsAt: "2026-12-26T20:00" }) }),
      video("gone", "idea", { missing: true, stream: plan() }),
    ],
    now,
  );
  assert.deepEqual(
    list.map((v) => v.name),
    ["tomorrow", "next week", "last night", "old"],
  );
});

test("steps move within the list, and a plan's key changes with what is kept", () => {
  const steps = [
    { text: "a", minutes: 1 },
    { text: "b", minutes: 2 },
  ];
  assert.deepEqual(moveStep(steps, 1, -1).map((s) => s.text), ["b", "a"]);
  assert.equal(moveStep(steps, 0, -1), steps);
  assert.notEqual(planKey(plan({ steps })), planKey(plan({ steps: moveStep(steps, 0, 1) })));
  assert.equal(planKey(plan({ link: undefined })), planKey(plan({ link: "" })));
  assert.equal(whenText(undefined), "No date yet");
  assert.match(whenText("2026-12-30T20:00"), /30 Dec, 20:00$/);
});
