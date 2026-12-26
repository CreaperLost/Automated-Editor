import test from "node:test";
import assert from "node:assert/strict";
import { PAPER, blockAt, erased, markOf, newBlock, placed, resized, shownItems, strokePath, type Block, type SketchItem, type Stroke } from "../src/lib/sketch";

const line = (id: string, ...points: [number, number][]): Stroke => ({ kind: "stroke", id, colour: "#000", points });
const words = newBlock([], "words", "w");
const face = newBlock([words], { photo: "face" }, "f");

test("a box stays whole on the paper, moved or resized", () => {
  assert.deepEqual([placed(words, { x: -50, y: 9999 })].map((b) => [b.x, b.y]), [[0, PAPER.h - words.h]]);
  const wide = resized(words, 9999, 9999);
  assert.deepEqual([wide.x, wide.y, wide.x + wide.w, wide.y + wide.h], [words.x, words.y, PAPER.w, PAPER.h]);
  const small = resized(words, 0, 0);
  assert.ok(small.w > 0 && small.h > 0 && small.x === words.x);
  // New ones start on the paper, however many there are.
  let all: SketchItem[] = [];
  for (let n = 0; n < 12; n++) {
    const block = newBlock(all, n % 2 ? "thing" : { photo: `p${n}` }, `${n}`);
    assert.deepEqual(placed(block, {}), block);
    all = [...all, block];
  }
});

test("the box on top is the one taken", () => {
  const over: Block = { ...face, id: "over", x: words.x, y: words.y };
  assert.equal(blockAt([words, over], words.x + 5, words.y + 5)?.id, "over");
  assert.equal(blockAt([over, words], words.x + 5, words.y + 5)?.id, "w");
  assert.equal(blockAt([words], 1270, 700), undefined);
});

test("the eraser takes the lines it touches, between their points too, and no box", () => {
  const items = [words, line("a", [0, 0], [400, 0]), line("dot", [600, 600])];
  assert.deepEqual(erased(items, 200, 10).map((i) => i.id), ["w", "dot"]);
  assert.deepEqual(erased(items, 605, 600).map((i) => i.id), ["w", "a"]);
  assert.equal(erased(items, 200, 100).length, 3);
  assert.equal(strokePath([[1, 2], [3, 4]]), "M1 2 L3 4");
  assert.match(strokePath([[1, 2]]), /^M1,2 l/);
});

test("a picture's box goes by its number, and leaves with its picture", () => {
  assert.deepEqual(shownItems([words, face], []).map((i) => i.id), ["w"]);
  assert.equal(shownItems([words, face], ["face"]).length, 2);
  assert.deepEqual(markOf(face, ["car", "face"], { face: "My face" }, ""), ["picture 2", "My face"]);
  assert.deepEqual(markOf(words, [], {}, "5 MYTHS"), ["words", "5 MYTHS"]);
  assert.deepEqual(markOf(newBlock([], "thing", "t"), [], {}, ""), ["something"]);
});
