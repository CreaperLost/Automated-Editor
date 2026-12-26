import test from "node:test";
import assert from "node:assert/strict";
import { EMPTY_DRAFT, cannotDraw, findPhotos, keepReferences, nameFromPath, numbered, pickLimit, priceText, togglePicture, withReference, wrongReference } from "../src/lib/thumbnails";
import type { Photo } from "../src/lib/types";

const photo = (id: string, more: Partial<Photo> = {}): Photo => ({ id, file: `${id}.png`, label: id, added: "2026-12-26", ...more });

test("the price of what is about to be drawn", () => {
  assert.equal(priceText(1, 0.04), "about 4 cents");
  assert.equal(priceText(3, 0.04), "about 12 cents");
  assert.equal(priceText(1, 0.01), "about 1 cent");
  assert.equal(priceText(3, 0.5), "about $1.50");
});

test("people and styles are counted apart, and a full kind takes no more", () => {
  const photos = [...[1, 2, 3, 4, 5].map((n) => photo(`t${n}`)), photo("l1", { kind: "look" })];
  const four = ["t1", "t2", "t3", "t4"].reduce<string[]>((picked, id) => togglePicture(photos, picked, id), []);
  assert.equal(four.length, 4);
  assert.deepEqual(togglePicture(photos, four, "t5"), four);
  assert.ok(pickLimit(photos, four, "thing"));
  assert.equal(pickLimit(photos, four, "look"), undefined);
  assert.deepEqual(togglePicture(photos, four, "l1"), [...four, "l1"]);
  assert.deepEqual(togglePicture(photos, four, "t2"), ["t1", "t3", "t4"]);
});

test("anything to go on is enough to draw", () => {
  assert.ok(cannotDraw(EMPTY_DRAFT, " "));
  assert.equal(cannotDraw(EMPTY_DRAFT, "5 myths"), undefined);
  assert.equal(cannotDraw({ ...EMPTY_DRAFT, words: "WOW" }, ""), undefined);
});

test("a picture keeps its number in the text, whatever else is picked or left out", () => {
  const photos = [photo("face", { label: "My face" }), photo("car", { label: "Red car" }), photo("look", { kind: "look", label: "Yellow words" })];
  // Subjects count first, as the backend sends them.
  assert.deepEqual(numbered(photos, ["look", "face", "car"]), ["face", "car", "look"]);
  const text = "@1 beside @2, for @GTA6 and me@1.com";
  assert.equal(keepReferences(text, photos, ["look", "face"], ["look", "face", "car"], 1), "@1 beside @3, for @GTA6 and me@1.com");
  assert.equal(keepReferences("@1 beside @2", photos, ["face", "car"], ["car"], 1), "My face beside @1");
  // On a change @1 is the thumbnail itself.
  assert.equal(keepReferences("@2 on @1, near @3", photos, ["face", "car"], ["car"], 2), "My face on @1, near @2");
  assert.equal(wrongReference(text, 2), undefined);
  assert.equal(wrongReference("η @3 αριστερά", 2), "There is no picture @3.");
  assert.ok(cannotDraw({ ...EMPTY_DRAFT, brief: "@1 smiling" }, "title"));
  assert.deepEqual(withReference("near the car", 1, 4), { text: "near @1 the car", at: 7 });
  assert.deepEqual(withReference("", 2), { text: "@2 ", at: 3 });
});

test("the library is searched by name, topic and kind, newest first", () => {
  const photos = [
    photo("a", { label: "My face, shocked", topic: "GTA 6", added: "2026-12-01" }),
    photo("b", { label: "Burning car", topic: "GTA 6", added: "2026-12-20" }),
    photo("c", { label: "Yellow words", topic: "GTA 6", kind: "look" }),
  ];
  assert.deepEqual(findPhotos(photos, "thing", "gta").map((p) => p.id), ["b", "a"]);
  assert.deepEqual(findPhotos(photos, "thing", "gta face").map((p) => p.id), ["a"]);
  assert.deepEqual(findPhotos(photos, "look", "").map((p) => p.id), ["c"]);
});

test("a file's name is the first guess at what it shows", () => {
  assert.equal(nameFromPath("C:\\Pictures\\my-face_shocked.png"), "my face shocked");
  assert.equal(nameFromPath("/home/me/car.final.jpg"), "car.final");
});
