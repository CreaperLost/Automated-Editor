import test from "node:test";
import assert from "node:assert/strict";
import { afterRewrite, graphicOnScreen, NO_RENDER_MS } from "../src/lib/graphicUpdate";
import type { Sequence } from "../src/lib/types";

const clip = (asset: string, startUs: number, durationUs: number) => ({ id: `c-${asset}`, asset, stream: "picture", startUs, inUs: 0, durationUs });
const sequence = (hidden = false): Sequence => ({
  magnetic: true,
  tracks: [
    { id: "v1", kind: "video", clips: [clip("screen", 0, 10_000_000)] },
    { id: "g1", kind: "video", hidden, clips: [clip("card", 1_000_000, 2_000_000)] },
  ],
});

test("a graphic is on screen only inside its clip on a track that shows", () => {
  const at = (us: number, hidden = false) => graphicOnScreen(sequence(hidden), "card", us);
  assert.deepEqual([at(999_999), at(1_000_000), at(2_999_999), at(3_000_000)], [false, true, true, false]);
  assert.equal(at(2_000_000, true), false);
  assert.equal(graphicOnScreen(sequence(), "gone", 2_000_000), false);
});

test("a rewritten graphic is announced once its new picture is drawn", () => {
  const fresh = { graphic: "card", name: "Card", sinceMs: 0, rendering: false };
  const started = { ...fresh, rendering: true };
  // Not before its render starts, unless none does.
  assert.equal(afterRewrite(fresh, "idle", 200), "wait");
  assert.equal(afterRewrite(fresh, "idle", NO_RENDER_MS), "show");
  assert.equal(afterRewrite(fresh, "queued", 60_000), "wait");
  assert.equal(afterRewrite(started, "rendering", 60_000), "wait");
  assert.equal(afterRewrite(started, "idle", 900), "show");
  // An old failure is not this render's; a new one leaves the old picture up.
  assert.equal(afterRewrite(fresh, "failed", 200), "wait");
  assert.equal(afterRewrite(started, "failed", 900), "forget");
});
