import test from "node:test";
import assert from "node:assert/strict";
import { pasteEdit } from "../src/lib/clipPaste";

test("paste copies the copied clips still on the timeline to the playhead", () => {
  const there = new Set(["a", "b"]);
  assert.deepEqual(pasteEdit(["a", "gone", "b"], (id) => there.has(id), 2_500_000.4), {
    kind: "duplicate",
    clipIds: ["a", "b"],
    atUs: 2_500_000,
  });
  assert.equal(pasteEdit(["gone"], (id) => there.has(id), 0), null);
  assert.equal(pasteEdit([], () => true, 0), null);
});
