import assert from "node:assert/strict";
import test from "node:test";
import { followClock, type LiveClock } from "../src/components/canvas/liveClock.ts";

test("paused, the graphic shows exactly the preview's time", () => {
  const a = followClock(undefined, { atUs: 5_000_000, playing: false, speed: 1 }, 100);
  assert.equal(a.shownUs, 5_000_000);
  assert.equal(followClock(a, { atUs: 4_000_000, playing: false, speed: 1 }, 116).shownUs, 4_000_000);
});

test("playing, it moves evenly between uneven reports and stays close", () => {
  for (const speed of [1, 2]) {
    let clock: LiveClock | undefined;
    let report = 0;
    let last = 0;
    for (let ms = 0; ms < 5_000; ms += 1000 / 60) {
      // The preview reports about 15 times a second, a little late.
      if (ms - report >= 66) report = ms;
      clock = followClock(clock, { atUs: Math.max(0, report - 20) * 1000 * speed, playing: true, speed }, ms);
      const step = clock.shownUs - last;
      if (ms > 500) {
        assert.ok(step > 5_000 * speed && step < 25_000 * speed, `a step of ${step} at ${ms}`);
        assert.ok(Math.abs(clock.shownUs - ms * 1000 * speed) < 70_000 * speed, `off at ${ms}`);
      }
      last = clock.shownUs;
    }
  }
});

test("a jump is followed at once, and it waits when the reports stop", () => {
  const start = followClock(undefined, { atUs: 1_000_000, playing: true, speed: 1 }, 0);
  assert.equal(followClock(start, { atUs: 9_000_000, playing: true, speed: 1 }, 16).shownUs, 9_000_000);
  let clock = start;
  for (let ms = 16; ms < 3_000; ms += 16) clock = followClock(clock, { atUs: 1_000_000, playing: true, speed: 1 }, ms);
  assert.ok(clock.shownUs <= 1_250_000);
});
