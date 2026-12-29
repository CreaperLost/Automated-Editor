import test from "node:test";
import assert from "node:assert/strict";
import { copyStillInFlight, freeStyleName, styleCounts, styleDescription, styleGroups } from "../src/lib/styleList";
import type { PartsView, Style, StyleView } from "../src/lib/types";

const look = (extra: Partial<Style> = {}): Style =>
  ({
    parts: { colours: "app", type: "app", motion: "app" },
    captions: { style: "pop" },
    ...extra,
  }) as unknown as Style;

const style = (name: string, builtin: boolean, design = "", extra: Partial<Style> = {}): StyleView => ({
  name,
  builtin,
  style: look(extra),
  folder: builtin ? null : `/styles/${name}`,
  logoPath: null,
  design,
});

const parts = {
  colours: [{ name: "app", builtin: true, part: { label: "App", description: "White and near-black with one blue." } }],
} as unknown as PartsView;

const all = [
  style("App", true),
  style("Afterglow", true, "# Afterglow\n\nA dark room that lights up. The glow is the progress."),
  style("Gaming neon", false, "Dark with neon green. Big captions.", {
    ownGraphics: [{ kind: "number", graphic: "kill-count" }],
    sound: { cues: [{ role: "pop", sound: "pop-1" }, { role: "whoosh", sound: "w-2" }] },
  }),
];

test("UI-17: a style's description is its design's first sentence, else its palette's", () => {
  assert.equal(styleDescription(all[1], parts), "A dark room that lights up.");
  assert.equal(styleDescription(all[2], parts), "Dark with neon green.");
  assert.equal(styleDescription(all[0], parts), "White and near-black with one blue.");
  assert.equal(styleDescription(all[0]), "");
});

test("UI-17: counts name own graphics and sounds only when there are some", () => {
  assert.equal(styleCounts(all[2]), "1 own graphic · 2 sounds · captions pop");
  assert.equal(styleCounts(all[0]), "captions pop");
});

test("UI-17: styles split into the user's own and built-ins; search reads names and descriptions", () => {
  const groups = styleGroups(all, "", parts);
  assert.deepEqual(groups.own.map((s) => s.name), ["Gaming neon"]);
  assert.deepEqual(groups.builtin.map((s) => s.name), ["App", "Afterglow"]);
  assert.deepEqual(styleGroups(all, " LIGHTS UP ", parts).builtin.map((s) => s.name), ["Afterglow"]);
  assert.deepEqual(styleGroups(all, "one blue", parts).builtin.map((s) => s.name), ["App"]);
  const none = styleGroups(all, "nothing like this", parts);
  assert.equal(none.own.length + none.builtin.length, 0);
});

test("UI-17: a copy's name is free", () => {
  assert.equal(freeStyleName(all, "Afterglow own"), "Afterglow own");
  assert.equal(freeStyleName(all, "gaming NEON"), "gaming NEON 2");
});

test("an import and an export say what they did", async () => {
  const { exportedNotice, importedNotice } = await import("../src/lib/styleList");
  assert.equal(importedNotice({ name: "Neon", was: "Neon", parts: [], missing: [] }), "Added “Neon”.");
  assert.equal(
    importedNotice({ name: "Neon 2", was: "Neon", parts: ["palette Neon 2"], missing: ['sound "pop-1" (pop)'] }),
    'Added “Neon” as “Neon 2”: that name was taken. With it: palette Neon 2. Not on this computer: sound "pop-1" (pop).',
  );
  assert.equal(
    exportedNotice({ path: "/x/Neon.aerostyle", parts: ["palette Neon"], leftOut: ["reference a.mp4 (40 MB): too big"] }),
    "Saved /x/Neon.aerostyle. It carries palette Neon. Left out: reference a.mp4 (40 MB): too big.",
  );
});

test("the Style panel's copy of a built-in is in flight only while its project still wears the built-in", () => {
  const copy = { project: "p1", from: "GTA 6", name: "My gta 6 2" };
  // Saving: the project still wears the built-in, so later changes go into the copy.
  assert.equal(copyStillInFlight(copy, "p1", "GTA 6"), copy);
  // The project wears the copy: nothing in flight, the draft follows the project.
  assert.equal(copyStillInFlight(copy, "p1", "My gta 6 2"), undefined);
  // Another project wearing the same built-in shows the built-in, not the first project's copy.
  assert.equal(copyStillInFlight(copy, "p2", "GTA 6"), undefined);
  assert.equal(copyStillInFlight(undefined, "p1", "GTA 6"), undefined);
});
