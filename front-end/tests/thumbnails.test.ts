import test from "node:test";
import assert from "node:assert/strict";
import { EMPTY_DRAFT, MOST_OF_CHARACTER, cannotDraw, findPhotos, galleryName, isChannelLink, keepReferences, linksIn, videoFacts, videoLink, nameFromPath, numbered, pickLimit, priceText, sheetsOf, stepsTo, togglePicture, withFix, withReference, wrongReference } from "../src/lib/thumbnails";
import type { Photo, ThumbnailDrawing } from "../src/lib/types";

const photo = (id: string, more: Partial<Photo> = {}): Photo => ({ id, file: `${id}.png`, label: id, added: "2026-12-26", ...more });

const drawing = (number: number, about: Partial<ThumbnailDrawing["about"]> = {}): ThumbnailDrawing => ({
  id: `d${number}`,
  target: "video",
  number,
  kind: "changed",
  about: { asked: "", words: "", pictures: [], notes: [], ...about },
  at: "2026-12-26",
  inUse: false,
});

test("a refined picture leads back to what it was changed from", () => {
  const all = [drawing(1, { fromPhoto: "map" }), drawing(2, { from: "d1" }), drawing(3, { from: "d2" }), drawing(4, { from: "gone" })];
  const library = [photo("map", { kind: "look" })];
  assert.deepEqual(stepsTo(all, library, "d3"), [{ photo: "map" }, { drawing: "d1" }, { drawing: "d2" }, { drawing: "d3" }]);
  // One that was deleted ends the way back.
  assert.deepEqual(stepsTo(all, [], "d2"), [{ drawing: "d1" }, { drawing: "d2" }]);
  assert.deepEqual(stepsTo(all, library, "d4"), [{ drawing: "d4" }]);
  assert.deepEqual(stepsTo(all, library, "nothing"), []);
});

test("a character sheet takes six pictures and no style, and is found again", () => {
  const library = [..."abcdefg"].map((id) => photo(id)).concat(photo("look", { kind: "look" }), photo("s1", { sheet: "Mara", added: "2026-12-27" }), photo("s2", { sheet: "Joe", added: "2026-12-28" }));
  const picked = [..."abcdefg", "look"].reduce<string[]>((ids, id) => togglePicture(library, ids, id, MOST_OF_CHARACTER), []);
  assert.deepEqual(picked, [..."abcdef"]);
  assert.match(pickLimit(library, picked, "thing", MOST_OF_CHARACTER) ?? "", /6 pictures/);
  assert.deepEqual(sheetsOf(library).map((p) => p.id), ["s2", "s1"]);
});

test("common changes are added to what is typed, once", () => {
  assert.equal(withFix("", "Bigger words"), "Bigger words");
  assert.equal(withFix("Darker sky. ", "Bigger words"), "Darker sky. Bigger words");
  assert.equal(withFix("bigger words, please", "Bigger words"), "bigger words, please");
});

test("several links can be pasted at once, with or without https", () => {
  assert.deepEqual(linksIn(" https://youtu.be/a\nyoutube.com/watch?v=b, https://youtu.be/a "), ["https://youtu.be/a", "https://youtube.com/watch?v=b"]);
  assert.deepEqual(linksIn("  "), []);
  // What is no link is still tried, so the page says what is wrong with it.
  assert.deepEqual(linksIn("myths"), ["myths"]);
});

test("a saved thumbnail is named after its video, within the library's limit", () => {
  assert.equal(galleryName("GTA 6", drawing(3)), "GTA 6: thumbnail 3");
  assert.equal(galleryName("GTA 6", drawing(3, { words: "5 MYTHS" })), "GTA 6: 5 MYTHS");
  assert.ok(galleryName("x".repeat(200), drawing(3, { words: "y".repeat(80) })).length <= 120);
});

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

test("a channel's link is told from a video's", () => {
  for (const link of ["@someone", "https://www.youtube.com/@someone", "https://m.youtube.com/@some.one/videos", "https://youtube.com/channel/UCX6OQ3DkcsbYNE6H8uQQuVA", "https://www.youtube.com/c/Someone"]) {
    assert.ok(isChannelLink(link), link);
  }
  for (const link of ["https://www.youtube.com/watch?v=dQw4w9WgXcQ", "https://youtu.be/dQw4w9WgXcQ", "https://www.youtube.com/shorts/dQw4w9WgXcQ", "https://www.youtube.com/channel", "myths", "https://example.com/@someone"]) {
    assert.ok(!isChannelLink(link), link);
  }
  assert.equal(videoLink("dQw4w9WgXcQ"), "https://www.youtube.com/watch?v=dQw4w9WgXcQ");
});

test("a channel's video says its views and day", () => {
  assert.equal(videoFacts(2_400_000, "2026-12-16T17:00:07+00:00"), "2.4M views · 16 Dec 2026");
  assert.equal(videoFacts(12_345_678, "x"), "12M views");
  assert.equal(videoFacts(1_000, ""), "1K views");
  assert.equal(videoFacts(1, ""), "1 view");
  assert.equal(videoFacts(undefined, "2026-01-02T00:00:00Z"), "2 Jan 2026");
});
