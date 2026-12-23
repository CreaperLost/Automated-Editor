import test from "node:test";
import assert from "node:assert/strict";
import { fitRows, rowKind, type FitRow } from "../src/lib/laneFit";
import type { Clip } from "../src/lib/types";

const row = (id: string, kind: FitRow["kind"], hand?: number): FitRow => ({ id, kind, hand });
const total = (m: Map<string, number>) => [...m.values()].reduce((a, b) => a + b, 0);

test("a few rows share the room, picture and voice first, and never grow past reading size", () => {
  const h = fitRows([row("V2", "extra"), row("V1", "main"), row("A1", "main"), row("A2", "extra")], 240, 28);
  assert.ok(h.get("V1")! > h.get("A2")! && h.get("V1") === h.get("A1"));
  assert.ok(total(h) <= 240 && total(h) >= 236);
  assert.equal(fitRows([row("V1", "main")], 900, 28).get("V1"), 96);
});

test("an empty row stays the lowest", () => {
  const h = fitRows([row("V1", "main"), row("A3", "empty")], 300, 28);
  assert.equal(h.get("A3"), 28);
});

test("many rows go down to the least, then the timeline scrolls", () => {
  const h = fitRows(Array.from({ length: 14 }, (_, i) => row(`A${i}`, i < 2 ? "main" : "extra")), 230, 28);
  assert.ok([...h.values()].every((v) => v === 28));
  const seven = fitRows(Array.from({ length: 7 }, (_, i) => row(`A${i}`, i < 2 ? "main" : "extra")), 230, 28);
  assert.ok(total(seven) <= 230 && [...seven.values()].every((v) => v >= 28));
});

test("a row sized by hand keeps its size and the others fit around it", () => {
  const h = fitRows([row("V1", "main", 140), row("A1", "main"), row("A2", "extra")], 260, 28);
  assert.equal(h.get("V1"), 140);
  assert.ok(total(h) <= 260 && h.get("A1")! > h.get("A2")!);
});

test("what a row holds decides its kind", () => {
  const clips = [{}] as unknown as Clip[];
  assert.equal(rowKind({ kind: "audio", clips }, ["mic"], false), "main");
  assert.equal(rowKind({ kind: "audio", clips, role: "music" }, ["mic"], false), "extra");
  assert.equal(rowKind({ kind: "video", clips }, ["overlay"], false), "extra");
  assert.equal(rowKind({ kind: "video", clips }, [undefined], true), "main");
  assert.equal(rowKind({ kind: "video", clips: [] }, [], false), "empty");
});
