import test from "node:test";
import assert from "node:assert/strict";
import { hashtag, madeCaption } from "../src/lib/places";

test("made hashtags are clean and said once, as the app makes them", () => {
  assert.equal(hashtag("#gaming"), "#gaming");
  assert.equal(hashtag("GTA 6's map"), "#GTA6smap");
  assert.equal(hashtag("2026"), undefined);
  assert.equal(hashtag("?!"), undefined);
  const tags = ["#gaming", "GTA 6's map", "Gaming", "2026", "?!", "Ελλάδα", "speed_run", "one", "two"];
  // The same caption `publish/places.rs` makes (its test `made_hashtags_are_clean_and_said_once`).
  assert.equal(madeCaption({ title: "Map", tags }), "Map\n\n#gaming #GTA6smap #Ελλάδα #speed_run #one");
  assert.equal(madeCaption({ title: "", tags: ["GTA 6", "gta6"] }), "#GTA6");
  assert.equal(madeCaption({ title: " Only ", tags: [] }), "Only");
});
