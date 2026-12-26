import test from "node:test";
import assert from "node:assert/strict";
import { blocks, cannotSave, copyName, inline, saveInput, textOf } from "../src/lib/presetText";
import type { PresetView } from "../src/lib/types";

const names = { presets: ["Shorts", "Faceless long"], passes: ["transcribe", "status"] };

const preset = (name: string, builtin: boolean, extra: Partial<PresetView["preset"]> = {}): PresetView => ({
  name,
  builtin,
  preset: { description: "Screen tutorials.", style: "App", values: {}, short: {}, choices: {}, ...extra },
  method: "# Preset\n\n- `transcribe` first.",
  rules: "",
  folder: null,
  summary: "",
});

test("UI-16: app passes in code and other presets in words are chips", () => {
  assert.deepEqual(inline("Run `transcribe`, then `provider: auto`; make Shorts and Faceless long.", names), [
    { kind: "text", text: "Run " },
    { kind: "pass", name: "transcribe" },
    { kind: "text", text: ", then " },
    { kind: "code", text: "provider: auto" },
    { kind: "text", text: "; make " },
    { kind: "preset", name: "Shorts" },
    { kind: "text", text: " and " },
    { kind: "preset", name: "Faceless long" },
    { kind: "text", text: "." },
  ]);
  // Only whole names, as written: "shorts" in a sentence and "Shortscut" stay words.
  assert.deepEqual(inline("Vertical shorts, a Shortscut, **Thorough.**", names), [
    { kind: "text", text: "Vertical shorts, a Shortscut, " },
    { kind: "bold", text: "Thorough." },
  ]);
});

test("UI-16: the method reads as headings, lists, paragraphs and its step/auto parts", () => {
  const shown = blocks(
    "# Preset: Tutorial\n\nRun the steps.\n<!-- steps -->\n- Ask first\n  and wait.\n- `status`\n<!-- /steps -->\n<!-- note -->\n1. One\n2. Two",
    names,
  );
  assert.deepEqual(
    shown.map((b) => b.kind),
    ["heading", "paragraph", "mode", "list", "mode", "list"],
  );
  const list = shown[3];
  assert.ok(list.kind === "list" && !list.ordered && list.items.length === 2);
  assert.deepEqual(list.items[0], [{ kind: "text", text: "Ask first and wait." }]);
  assert.deepEqual(list.items[1], [{ kind: "pass", name: "status" }]);
  assert.ok(shown[2].kind === "mode" && shown[2].mode === "steps" && !shown[2].end);
  assert.ok(shown[5].kind === "list" && shown[5].ordered);
});

test("UI-16: a built-in is never written over; it saves as a new preset", () => {
  const tutorial = preset("Tutorial", true);
  const taken = ["Tutorial", "Shorts", "My tutorial"];
  assert.equal(copyName("Tutorial", taken), "My tutorial 2");
  const text = { ...textOf(tutorial), method: "# Mine" };
  assert.equal(cannotSave(tutorial, text, "Tutorial", taken), "There is already a preset of that name.");
  assert.equal(cannotSave(tutorial, text, " ", taken), "Name the new preset.");
  assert.equal(cannotSave(tutorial, text, "Gaming", taken), null);
  const input = saveInput(tutorial, text, " Gaming ");
  assert.equal(input.name, "Gaming");
  assert.equal(input.previous, null);
  assert.equal(input.method, "# Mine");
});

test("UI-16: a user's preset saves as its next version, only when changed", () => {
  const gaming = preset("Gaming", false, { version: 3, savedAt: "2026-12-01T10:00:00Z" });
  assert.equal(cannotSave(gaming, textOf(gaming), "", []), "Nothing changed.");
  assert.equal(cannotSave(gaming, { ...textOf(gaming), description: "  " }, "", []), "Say when to use it.");
  const text = { ...textOf(gaming), description: "My gaming videos. ", rules: "- Keep the kills." };
  assert.equal(cannotSave(gaming, text, "", []), null);
  const input = saveInput(gaming, text, "ignored");
  assert.equal(input.name, "Gaming");
  assert.equal(input.previous, "Gaming");
  assert.equal(input.preset.description, "My gaming videos.");
  assert.equal(input.preset.version, 3);
  assert.equal(input.rules, "- Keep the kills.");
});

test("AUTO-4: the limits are the preset's choices; empty is none, the rest kept", () => {
  const gaming = preset("Gaming", false, { version: 1 });
  gaming.preset.choices = { review: "fast", limits: { stickerGapS: 10, zoomsPerMinute: 6 } };
  const text = textOf(gaming);
  assert.deepEqual(text.limits, { stickerGapS: 10, zoomsPerMinute: 6 });
  assert.equal(cannotSave(gaming, text, "", []), "Nothing changed.");
  const fewer = { ...text, limits: { stickerGapS: 20, zoomsPerMinute: undefined, memesPerMinute: 2 } };
  assert.equal(cannotSave(gaming, fewer, "", []), null);
  const input = saveInput(gaming, fewer, "");
  assert.deepEqual(input.preset.choices, { review: "fast", limits: { stickerGapS: 20, memesPerMinute: 2 } });
  const none = saveInput(gaming, { ...text, limits: {} }, "");
  assert.deepEqual(input.preset.choices.review, "fast");
  assert.ok(!("limits" in none.preset.choices));
});

test("AUTO-4: freeze frames off is kept, on is left out", () => {
  const gta = preset("GTA", false, { version: 1 });
  gta.preset.choices = { limits: { stickerGapS: 10, freezeFrames: false } };
  const text = textOf(gta);
  assert.equal(text.limits.freezeFrames, false);
  const on = { ...text, limits: { ...text.limits, freezeFrames: undefined } };
  assert.equal(cannotSave(gta, on, "", []), null);
  assert.deepEqual(saveInput(gta, on, "").preset.choices, { limits: { stickerGapS: 10 } });
  assert.deepEqual(saveInput(gta, text, "").preset.choices, { limits: { stickerGapS: 10, freezeFrames: false } });
});
