import test from "node:test";
import assert from "node:assert/strict";
(globalThis as unknown as { window: unknown }).window ??= globalThis;
import { dayText, lengthText, nextStep, samePath, stageText, stepsReached, toContinue, videoFacts } from "../src/lib/home";
import { shownSections } from "../src/lib/sections";
import { useProjectStore } from "../src/stores/projectStore";
import { useSection } from "../src/stores/sectionStore";
import type { HomeVideo, VideoStage } from "../src/lib/types";

const video = (stage: VideoStage, more: Partial<HomeVideo> = {}): HomeVideo => ({
  path: "/v", name: "V", stage, missing: false, changedAtMs: 1, durationUs: 0, recordings: [], shorts: 0, clips: 0, changedSinceExport: false, ...more,
});

test("every stage has a next step, and only an exported video's leads to the upload page", () => {
  const goes = (stage: VideoStage, more = {}) => nextStep(video(stage, more)).goes;
  assert.equal(goes("idea"), "record");
  assert.equal(goes("idea", { faceless: "long" }), "edit");
  assert.equal(goes("recorded"), "edit");
  assert.equal(goes("editing"), "edit");
  assert.equal(goes("ready"), "upload");
  assert.equal(goes("published"), "edit");
  assert.deepEqual((["idea", "recorded", "editing", "ready", "published"] as const).map(stepsReached), [1, 2, 3, 4, 5]);
});

test("a video's stage reads as a sentence", () => {
  assert.equal(stageText(video("recorded", { recordings: ["a"] })), "1 recording, not edited yet");
  assert.equal(stageText(video("recorded", { recordings: ["a", "b"] })), "2 recordings, not edited yet");
  assert.equal(stageText(video("editing", { changedSinceExport: true })), "Edited since the last export");
  assert.equal(stageText(video("published", { upload: "published", visibility: "private" })), "On YouTube, private");
  assert.equal(stageText(video("published", { upload: "scheduled" })), "Scheduled on YouTube");
  assert.equal(stageText(video("published", { upload: "submitting" })), "On its way to YouTube");
  assert.deepEqual(videoFacts(video("editing", { durationUs: 322_000_000, shorts: 1, clips: 2 })), ["5:22", "1 short", "2 clips"]);
  assert.equal(lengthText(3_725_000_000), "1:02:05");
});

test("days are told the way people say them", () => {
  const now = new Date(2026, 11, 25, 9).getTime();
  assert.equal(dayText(new Date(2026, 11, 25, 1).getTime(), now), "Today");
  assert.equal(dayText(new Date(2026, 11, 24, 23, 59).getTime(), now), "Yesterday");
  assert.equal(dayText(new Date(2026, 11, 20).getTime(), now), "5 days ago");
  assert.equal(dayText(new Date(2026, 11, 8).getTime(), now), "8 Dec");
  assert.equal(dayText(new Date(2025, 11, 8).getTime(), now), "8 Dec 2025");
  assert.equal(dayText(0, now), "");
});

test("Home puts first what is still being made, and knows one folder written two ways", () => {
  const list = [video("published", { path: "/a" }), video("editing", { path: "/b", missing: true }), video("recorded", { path: "/c" })];
  assert.equal(toContinue(list)?.path, "/c");
  assert.ok(samePath("C:\\Videos\\One\\", "c:/videos/one"));
  assert.ok(!samePath("C:/Videos/One", "C:/Videos/One 2"));
});

test("a section that is not finished is not shown", () => {
  const shown = shownSections().map((s) => s.id);
  assert.ok(shown.includes("home") && shown.includes("edit") && shown.includes("thumbnails") && shown.includes("ideas") && shown.includes("live"));
  for (const id of ["publish"] as const) assert.ok(!shown.includes(id as never), id);
});

test("the app opens on Home, and going between sections keeps the video open", () => {
  assert.equal(useSection.getState().section, "home");
  const project = { projectHandle: "p" } as never;
  useProjectStore.setState({ openedProject: project });
  useSection.getState().go("edit");
  useSection.getState().go("home");
  assert.equal(useProjectStore.getState().openedProject, project);
});
