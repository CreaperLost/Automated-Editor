import test from "node:test";
import assert from "node:assert/strict";
import { popoverPlace } from "../src/components/ui";

const view = { width: 1440, height: 900 };

test("a popover sits under its trigger, right edges lined up", () => {
  const place = popoverPlace({ left: 1300, right: 1330, bottom: 100 }, 300, "right", view);
  assert.deepEqual(place, { left: 1030, top: 106, width: 300, maxHeight: 630 });
});

test("a popover never leaves the window, even from a narrow panel at its edge", () => {
  // A right-aligned popover from a trigger near the left edge (it was cut off inside the panel).
  assert.equal(popoverPlace({ left: 20, right: 50, bottom: 100 }, 300, "right", view).left, 8);
  // A left-aligned one near the right edge.
  assert.equal(popoverPlace({ left: 1400, right: 1430, bottom: 100 }, 300, "left", view).left, 1132);
  // On a phone it is no wider than the window.
  const phone = popoverPlace({ left: 300, right: 330, bottom: 200 }, 400, "right", { width: 390, height: 844 });
  assert.deepEqual([phone.left, phone.width], [8, 374]);
});

test("a popover low in the window scrolls inside what is left", () => {
  assert.equal(popoverPlace({ left: 100, right: 130, bottom: 800 }, 300, "left", view).maxHeight, 120);
  assert.equal(popoverPlace({ left: 100, right: 130, bottom: 600 }, 300, "left", view).maxHeight, 286);
});

test("a popover from the bar at the bottom opens upwards, inside the window", () => {
  const place = popoverPlace({ left: 200, right: 420, top: 836, bottom: 852 }, 420, "left", { width: 1280, height: 860 });
  assert.equal(place.top, undefined);
  assert.equal(place.bottom, 860 - 836 + 6);
  assert.ok(place.maxHeight <= 830);
});
