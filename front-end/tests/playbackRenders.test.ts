import { closePage, dom } from "./dom";
import test, { after } from "node:test";
import assert from "node:assert/strict";
import React, { Profiler, act } from "react";
import { createRoot } from "react-dom/client";
import { mockIPC, clearMocks } from "@tauri-apps/api/mocks";
import { EffectsOverlay } from "../src/components/canvas/EffectsOverlay";
import { NotesOverlay } from "../src/components/canvas/NotesOverlay";
import { useProjectStore } from "../src/stores/projectStore";

for (const name of ["ResizeObserver"]) {
  (globalThis as Record<string, unknown>)[name] ??= class { observe() {} unobserve() {} disconnect() {} };
  (dom as unknown as Record<string, unknown>)[name] ??= (globalThis as Record<string, unknown>)[name];
}
const h = React.createElement;
after(() => {
  clearMocks();
  closePage();
});

/** How often each overlay renders while the video plays 120 frames, and once paused there. */
async function rendersWhilePlaying(Overlay: React.FC<{ aspect: number }>) {
  mockIPC(async (cmd) => (cmd === "project_effects_at" || cmd === "notes_list" ? [] : null));
  useProjectStore.setState({ currentTimeUs: 0, isPlaying: true });
  const box = document.createElement("div");
  document.body.appendChild(box);
  const root = createRoot(box);
  let renders = 0;
  await act(async () => {
    root.render(h(Profiler, { id: "overlay", onRender: () => void renders++ }, h(Overlay, { aspect: 16 / 9 })));
  });
  const mounted = renders;
  for (let frame = 1; frame <= 120; frame++) {
    await act(async () => useProjectStore.setState({ currentTimeUs: frame * 16_667 }));
  }
  const playing = renders - mounted;
  await act(async () => useProjectStore.setState({ isPlaying: false }));
  const paused = renders - mounted - playing;
  await act(async () => root.unmount());
  box.remove();
  return { playing, paused };
}

// The overlays sit over the preview all the time; they only use the playhead while paused.
test("the effects over the preview do not re-render as the video plays", async () => {
  const { playing, paused } = await rendersWhilePlaying(EffectsOverlay);
  assert.equal(playing, 0);
  assert.ok(paused >= 1, "pausing shows the effects of that moment");
});

test("the notes over the preview do not re-render as the video plays", async () => {
  const { playing, paused } = await rendersWhilePlaying(NotesOverlay);
  assert.equal(playing, 0);
  assert.ok(paused >= 1, "pausing shows the notes of that moment");
});
