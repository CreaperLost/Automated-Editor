import test from "node:test";
import assert from "node:assert/strict";
import { presetGroups, presetKind } from "../src/lib/presetList";
import type { PresetView } from "../src/lib/types";

const preset = (name: string, builtin: boolean, description: string): PresetView => ({
  name,
  builtin,
  preset: { description, style: "App", values: {}, short: {}, choices: {} },
  method: "",
  rules: "",
  folder: null,
  summary: "",
});

const all = [
  preset("Tutorial", true, "Screen tutorials with a voice."),
  preset("Shorts", true, "Vertical shorts from a fresh take."),
  preset("Clips", true, "Clips cut from the long video."),
  preset("Faceless long", true, "A narrated explainer."),
  preset("Gaming neon", false, "My gaming videos, captions on."),
];

test("UI-15: presets group by kind, every one once", () => {
  assert.equal(presetKind(all[0]), "Whole videos");
  assert.equal(presetKind(all[2]), "Shorts and clips");
  const groups = presetGroups(all, "");
  assert.deepEqual(
    groups.map((g) => [g.kind, g.presets.map((p) => p.name)]),
    [
      ["Whole videos", ["Tutorial", "Faceless long"]],
      ["Shorts and clips", ["Shorts", "Clips"]],
      ["Your presets", ["Gaming neon"]],
    ],
  );
});

test("UI-15: search finds by name and description, any case, and drops empty kinds", () => {
  assert.deepEqual(
    presetGroups(all, "GAMING").map((g) => [g.kind, g.presets.map((p) => p.name)]),
    [["Your presets", ["Gaming neon"]]],
  );
  assert.deepEqual(
    presetGroups(all, " fresh take ").flatMap((g) => g.presets.map((p) => p.name)),
    ["Shorts"],
  );
  assert.deepEqual(presetGroups(all, "nothing like this"), []);
});
