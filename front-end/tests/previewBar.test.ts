import test from "node:test";
import assert from "node:assert/strict";
import { atFraction, scrubKey } from "../src/components/layout/scrub";

const MINUTE = 60_000_000;

test("a place on the line over the preview's bar is a time inside the video (UI-20)", () => {
  assert.equal(atFraction(0.5, MINUTE), 30_000_000);
  assert.equal(atFraction(-0.2, MINUTE), 0);
  assert.equal(atFraction(1.4, MINUTE), MINUTE);
  assert.equal(atFraction(0.5, 0), 0);
});

test("the line's keys stay inside the video and leave the others alone", () => {
  assert.equal(scrubKey("Home", 5_000_000, MINUTE), 0);
  assert.equal(scrubKey("End", 5_000_000, MINUTE), MINUTE);
  assert.equal(scrubKey("ArrowLeft", 400_000, MINUTE), 0);
  assert.equal(scrubKey("ArrowRight", 5_000_000, MINUTE), 6_000_000);
  assert.equal(scrubKey(" ", 5_000_000, MINUTE), null);
});
