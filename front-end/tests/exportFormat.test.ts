import test from "node:test";
import assert from "node:assert/strict";
import { DEFAULT_PREFERENCES, redrawNote, tierOf } from "../src/lib/exportFormat";

test("the quality buttons fit a video at any frame rate", () => {
  assert.equal(tierOf({ ...DEFAULT_PREFERENCES, fps: 30 })?.key, "medium");
  assert.equal(tierOf({ ...DEFAULT_PREFERENCES, resolution: "4K", quality: "max" })?.key, "ultra");
  assert.equal(tierOf({ ...DEFAULT_PREFERENCES, resolution: "720p" }), undefined);
});

test("a change says what it draws again, only when there is something", () => {
  assert.equal(redrawNote(0), undefined);
  assert.match(redrawNote(1) ?? "", /^The graphic is drawn again/);
  assert.match(redrawNote(89) ?? "", /^All 89 graphics are drawn again/);
});
