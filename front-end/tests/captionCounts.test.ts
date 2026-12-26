import test from "node:test";
import assert from "node:assert/strict";
import { captionCountsText, captionLeftOut, captionTrackMeta } from "../src/lib/captionCounts";

test("the caption track header counts what was split, joined, held and hidden", () => {
  assert.equal(captionTrackMeta(12), "12 shown");
  assert.equal(captionTrackMeta(12, { split: 0, joined: 0, held: 0, hidden: 0 }), "12 shown");
  assert.equal(captionTrackMeta(12, { split: 2, joined: 1, held: 3, hidden: 4 }), "12 shown · 2 split · 1 joined · 3 held · 4 hidden");
  assert.equal(captionTrackMeta(5, { split: 0, joined: 0, held: 1, hidden: 0 }), "5 shown · 1 held");
});

test("with key lines only, captions with no emphasis word are counted as not shown", () => {
  assert.equal(captionLeftOut({}, true), true);
  assert.equal(captionLeftOut({ emphasis: "w-1" }, true), false);
  assert.equal(captionLeftOut({}, false), false);
  assert.equal(captionTrackMeta(522, undefined, 998), "522 shown · 998 not shown");
});

test("the counts read as sentences, for the track and for one caption", () => {
  const counts = { split: 1, joined: 2, held: 1, hidden: 3 };
  assert.equal(captionCountsText(undefined, 800), "");
  assert.equal(
    captionCountsText(counts, 800),
    "1 caption split by hand.\n2 breaks joined by hand.\n1 short caption joined to the one before so it stays 0.8 s on screen.\n3 words hidden.",
  );
  assert.equal(
    captionCountsText(counts, 1500, true),
    "Starts at a break made by hand.\nJoined by hand over 2 breaks.\n1 short caption joined in so it stays 1.5 s on screen.\n3 words hidden here.",
  );
});
