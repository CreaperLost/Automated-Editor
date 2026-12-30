import test from "node:test";
import assert from "node:assert/strict";
import { hitParts, hitWhere, searchedText } from "../src/lib/find";
import type { FindHit } from "../src/lib/types";

const hit = (more: Partial<FindHit>): FindHit => ({ kind: "said", path: "/p", name: "P", project: true, sourceUs: 0, text: "", exact: true, ...more });

test("a hit's words show the match apart", () => {
  assert.deepEqual(hitParts("…fly to the [Vice City airport] and land…"), ["…fly to the ", "Vice City airport", " and land…"]);
  assert.deepEqual(hitParts("Settings in front for 15 s"), ["Settings in front for 15 s", "", ""]);
});

test("where a hit opens is said plainly", () => {
  assert.equal(hitWhere(hit({ atUs: 65_000_000 })), "At 1:05");
  assert.equal(hitWhere(hit({ atUs: 5_000_000, project: false })), "At 0:05 of the recording");
  assert.equal(hitWhere(hit({ atUs: 5_000_000, status: "cut" })), "Cut from the edit, near 0:05");
  assert.equal(hitWhere(hit({ sourceUs: 3_000_000, status: "notPlaced" })), "Not in the edit (at 0:03 of its media)");
});

test("what was not searched is named", () => {
  const results = { hits: [], total: 0, projects: 2, recordings: 1, notTranscribed: [] as string[] };
  assert.equal(searchedText(results), "Searched 2 videos and 1 recording not in a video.");
  assert.equal(
    searchedText({ ...results, notTranscribed: ["A"] }),
    "Searched 2 videos and 1 recording not in a video. What you said in A wasn't searched: it has no transcript yet.",
  );
  assert.match(searchedText({ ...results, notTranscribed: ["A", "B", "C", "D", "E"] }), /in A, B, C and 2 more wasn't/);
});
