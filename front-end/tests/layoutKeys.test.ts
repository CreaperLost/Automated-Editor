import test from "node:test";
import assert from "node:assert/strict";
import { switchChange } from "../src/stores/layoutsStore";
import { BUILT_IN_LAYOUTS, DEFAULT_LAYOUT_TRACK, type LayoutSection, type OpenedProject } from "../src/lib/types";

const section = (id: string, startUs: number, endUs: number, auto = false): LayoutSection => ({
  id, sourceStartUs: startUs, sourceEndUs: endUs, transition: "cut", auto,
  layout: BUILT_IN_LAYOUTS[0].layout, editedRanges: [{ startUs, endUs }],
});

const project = (sections: LayoutSection[]) => ({
  projectHandle: "one", revision: 1, durationUs: 100_000_000,
  layouts: { ...DEFAULT_LAYOUT_TRACK, sections },
}) as unknown as OpenedProject;

const next = BUILT_IN_LAYOUTS[1];

test("a layout key over a section swaps its layout and keeps its exact timing", () => {
  const change = switchChange(project([section("a", 10_000_000, 20_000_000)]), 15_000_000, next.layout, next.name);
  assert.deepEqual(change, { op: "update", id: "a", layout: next.layout, name: next.name });
});

test("the section that plays wins: made by hand over picked, then the shorter", () => {
  const sections = [section("picked", 0, 50_000_000, true), section("long", 0, 40_000_000), section("short", 10_000_000, 20_000_000)];
  const change = switchChange(project(sections), 15_000_000, next.layout, next.name);
  assert.equal(change.op === "update" && change.id, "short");
});

test("the base key over a section shows the base there, same timing", () => {
  assert.deepEqual(switchChange(project([section("a", 0, 5_000_000)]), 1_000_000, null), { op: "update", id: "a", base: true });
});

test("over the base a layout key runs from the playhead to the next section", () => {
  const change = switchChange(project([section("a", 30_000_000, 40_000_000)]), 12_000_000, next.layout, next.name);
  assert.deepEqual(change, { op: "add", startUs: 12_000_000, endUs: 30_000_000, layout: next.layout, name: next.name });
});
