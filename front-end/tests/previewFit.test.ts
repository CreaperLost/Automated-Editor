import test from "node:test";
import assert from "node:assert/strict";
import { fills, fittedPanel } from "../src/components/layout/previewFit";

// The panel is the picture's box with a tab bar, a margin and the playback bar around it.
const around = { width: 14, height: 100 };
const panelOf = (box: { width: number; height: number }) => ({ width: box.width + around.width, height: box.height + around.height });

test("the preview panel takes the shape of what it shows (UI-19)", () => {
  for (const aspect of [16 / 9, 9 / 16, 1, 4 / 3]) {
    for (const box of [{ width: 1000, height: 300 }, { width: 400, height: 700 }]) {
      for (const lead of ["width", "height"] as const) {
        const panel = panelOf(box);
        const next = fittedPanel(panel, box, aspect, lead);
        // The side that leads stays; the picture then fills its box.
        assert.equal(next[lead], panel[lead]);
        assert.ok(fills({ width: next.width - around.width, height: next.height - around.height }, aspect));
      }
    }
  }
});

test("only thin bars are left alone", () => {
  assert.ok(fills({ width: 1603, height: 900 }, 16 / 9));
  assert.ok(!fills({ width: 1610, height: 900 }, 16 / 9));
  assert.ok(fills({ width: 1600, height: 903 }, 16 / 9));
  assert.ok(!fills({ width: 1600, height: 910 }, 16 / 9));
});
