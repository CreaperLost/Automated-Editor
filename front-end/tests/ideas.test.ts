import test from "node:test";
import assert from "node:assert/strict";
import { ageText, filterVideos, ratioTone, refreshedText, timesText, viewsText } from "../src/lib/ideas";
import type { IdeasVideo } from "../src/lib/types";

test("numbers read the way the agent's answers write them", () => {
  assert.equal(viewsText(4_960_000, false), "~5.0M");
  assert.equal(viewsText(246_000), "246K");
  assert.equal(viewsText(1_234), "1.2K");
  assert.equal(viewsText(undefined), "views not known");
  assert.equal(viewsText(999_700), "1.0M");
  assert.equal(viewsText(999_400), "999K");
  assert.equal(viewsText(9_970), "10K");
  assert.equal(viewsText(9_940), "9.9K");
  assert.equal(timesText(27.94), "28×");
  assert.equal(timesText(2.46), "2.5×");
  assert.equal(timesText(undefined), "–");
  assert.equal(ratioTone(3), "hit");
  assert.equal(ratioTone(1.6), "good");
  assert.equal(ratioTone(0.4), "usual");
  assert.equal(ageText(0.4), "today");
  assert.equal(ageText(14.7, false), "about 14 days ago");
  assert.equal(refreshedText({ daysAgo: 0 }), "Refreshed today");
  assert.equal(refreshedText(undefined), null);
});

test("the videos table filters by length and format", () => {
  const v = (id: string, short: boolean, formats: string[]): IdeasVideo => ({ id, url: "", title: id, channel: "c", tag: "big", viewsExact: true, dateExact: true, short, formats, onTopic: true });
  const all = [v("a", false, ["Break in unseen"]), v("b", true, []), v("c", false, [])];
  assert.deepEqual(filterVideos(all, "long").map((x) => x.id), ["a", "c"]);
  assert.deepEqual(filterVideos(all, "shorts").map((x) => x.id), ["b"]);
  assert.deepEqual(filterVideos(all, "all", "Break in unseen").map((x) => x.id), ["a"]);
});
