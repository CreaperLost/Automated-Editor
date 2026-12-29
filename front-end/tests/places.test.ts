import test from "node:test";
import assert from "node:assert/strict";
import { accountProblems, hashtag, madeCaption, troubleOf } from "../src/lib/places";
import type { PublishAccounts } from "../src/lib/types";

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

test("an account Zernio wants reconnected stops the post to its place", () => {
  const accounts: PublishAccounts = {
    connected: true,
    channel: "yt",
    channels: [{ id: "yt", place: "youtube", name: "Aero", active: true, trouble: "needs reconnecting in Zernio" }],
    others: [
      { id: "tt", place: "tiktok", name: "aero", active: true },
      { id: "ig", place: "instagram", name: "aero.gr", active: false },
    ],
    picked: { tiktok: "tt", instagram: "ig" },
    dashboard: "https://zernio.com",
  };
  assert.equal(troubleOf(accounts.others[0]), undefined);
  // An older answer with no words for it still says something.
  assert.equal(troubleOf(accounts.others[1]), "inactive");
  assert.deepEqual(accountProblems(accounts, ["youtube", "tiktok", "instagram"]), [
    "YouTube account Aero: needs reconnecting in Zernio",
    "Instagram account aero.gr: inactive",
  ]);
  assert.deepEqual(accountProblems(accounts, ["tiktok"]), []);
  assert.deepEqual(accountProblems(null, ["youtube"]), []);
});
