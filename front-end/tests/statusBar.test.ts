import test from "node:test";
import assert from "node:assert/strict";
(globalThis as unknown as { window: unknown }).window ??= globalThis;
import { countOf } from "../src/components/navigation/StatusBar";

test("the status bar counts take shorts and clips apart", () => {
  assert.equal(countOf([]), "");
  assert.equal(countOf([{}, {}]), " · 2 clips");
  assert.equal(countOf([{ take: { camera: "c" } }]), " · 1 short");
  assert.equal(countOf([{ take: {} }, { take: {} }, {}]), " · 2 shorts · 1 clip");
});
