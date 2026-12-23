import test, { after } from "node:test";
import assert from "node:assert/strict";
import { closePage, dom } from "./dom";
import { DockviewApi, createDockview } from "dockview-core";
import {
  applyPreset, DOCK_PANELS, fittedLayout, restoreLayout, saveLayout, savedLayout, setActiveDockApi, setActiveWorkspace,
  resetWorkspaceLayout, videoShape, workspacePanels, type DockJson, type DockPanelId, type Workspace,
} from "../src/components/layout/dockLayout";

import { panelUnder, toggleFill } from "../src/components/layout/fillWindow";

const store = new Map<string, string>();
Object.defineProperty(dom, "localStorage", { configurable: true, value: {
  getItem: (k: string) => store.get(k) ?? null, setItem: (k: string, v: string) => void store.set(k, v), removeItem: (k: string) => void store.delete(k),
} });
for (const name of ["ResizeObserver", "IntersectionObserver"]) {
  (globalThis as Record<string, unknown>)[name] ??= class { observe() {} unobserve() {} disconnect() {} };
  (dom as unknown as Record<string, unknown>)[name] ??= (globalThis as Record<string, unknown>)[name];
}
for (const name of ["MouseEvent", "PointerEvent", "DragEvent", "Element", "DOMRect", "MutationObserver", "requestAnimationFrame", "cancelAnimationFrame", "CustomEvent"]) {
  (globalThis as Record<string, unknown>)[name] ??= (dom as unknown as Record<string, unknown>)[name];
}
const docks: DockviewApi[] = [];
after(() => {
  for (const api of docks) api.dispose();
  closePage();
});

function dock(width = 1428, height = 808): DockviewApi {
  const box = document.createElement("div");
  document.body.appendChild(box);
  const api = createDockview(box, { createComponent: () => ({ element: document.createElement("div"), init: () => undefined }) });
  api.layout(width, height, true);
  docks.push(api);
  return api;
}
const mates = (api: DockviewApi, id: DockPanelId) => api.getPanel(id)!.group.panels.map((p) => p.id);
const start = (workspace: Workspace, shape: "wide" | "tall", api = dock()) => {
  setActiveWorkspace(workspace, shape);
  restoreLayout(api, workspace, shape);
  return api;
};

test("every screen has the same tools in the same order, and the timeline gets 45% of the height or more", () => {
  for (const [workspace, shape] of [["edit", "wide"], ["edit", "tall"], ["shorts", "tall"], ["clips", "tall"], ["faceless", "wide"], ["faceless", "tall"]] as const) {
    for (const [w, h] of [[1428, 808], [1908, 988], [1268, 620]]) {
      const api = dock(w, h);
      applyPreset(api, shape === "wide" ? "editing" : "tall", workspace);
      assert.deepEqual(mates(api, "inspector"), ["inspector", "media", "agent", "notes", "cleanup"]);
      assert.deepEqual(api.panels.map((p) => p.id).sort(), workspacePanels(workspace).sort());
      const timeline = api.getPanel("timeline")!.group.api;
      assert.ok(timeline.height >= h * 0.45, `${workspace} ${shape}: ${timeline.height} of ${h}`);
      if (shape === "wide") assert.ok(timeline.width >= w - 4);
      else assert.ok(api.getPanel("preview")!.group.api.height >= h - 4 && timeline.width < w * 0.8);
      assert.ok(api.getPanel("inspector")!.group.api.width >= 380, `tools ${api.getPanel("inspector")!.group.api.width} at ${w}`);
    }
  }
});

test("the shape of the video decides, whatever the screen", () => {
  assert.equal(videoShape("edit", "9:16"), "tall");
  assert.equal(videoShape("faceless", "16:9"), "wide");
  assert.equal(videoShape("shorts", "16:9"), "tall");
});

test("a moved panel and a new width survive a restart, in another window size too", () => {
  store.clear();
  const api = start("edit", "wide");
  api.getPanel("search")!.api.moveTo({ group: api.getPanel("inspector")!.group, position: "center" });
  api.getPanel("inspector")!.group.api.setSize({ width: 500 });
  saveLayout(api);
  const again = start("edit", "wide");
  assert.ok(mates(again, "search").includes("inspector"));
  assert.equal(again.getPanel("inspector")!.group.api.width, api.getPanel("inspector")!.group.api.width);
  const large = start("edit", "wide", dock(1908, 988));
  assert.ok(mates(large, "search").includes("inspector"));
  assert.ok(large.getPanel("timeline")!.group.api.height > 450 && large.getPanel("timeline")!.group.api.width >= 1900);
  // Faceless shows the same arrangement, with its steps added.
  const faceless = start("faceless", "wide");
  assert.ok(mates(faceless, "search").includes("inspector") && mates(faceless, "faceless").includes("transcript"));
});

test("an update keeps the arrangement: a gone panel leaves, a new one joins its group", () => {
  store.clear();
  const api = start("edit", "wide");
  api.getPanel("media")!.api.moveTo({ group: api.getPanel("transcript")!.group, position: "center" });
  const text = JSON.stringify(api.toJSON()).replaceAll('"notes"', '"oldNotes"');
  const fitted = fittedLayout(JSON.parse(text) as DockJson, workspacePanels("edit"))!;
  const next = dock();
  next.fromJSON(fitted as never);
  assert.ok(!next.getPanel("oldNotes") && mates(next, "notes").includes("agent") && mates(next, "media").includes("transcript"));
  assert.equal(next.panels.length, workspacePanels("edit").length);
});

test("the list of shorts standing alone keeps its place after a visit to a tall video in Edit", () => {
  store.clear();
  const api = start("shorts", "tall");
  api.getPanel("shorts")!.api.moveTo({ group: api.getPanel("transcript")!.group, position: "top" });
  assert.deepEqual(mates(api, "shorts"), ["shorts"]);
  saveLayout(api);
  const edit = start("edit", "tall");
  saveLayout(edit);
  assert.equal(edit.getPanel("shorts"), undefined);
  assert.deepEqual(mates(start("clips", "tall"), "shorts"), ["shorts"]);
});

test("Reset puts the default back, and a broken save falls back to it", () => {
  store.clear();
  const api = start("edit", "wide");
  setActiveDockApi(api);
  api.getPanel("agent")!.api.moveTo({ group: api.getPanel("transcript")!.group, position: "center" });
  saveLayout(api);
  resetWorkspaceLayout();
  assert.ok(mates(api, "agent").includes("inspector"));
  assert.ok(mates(start("edit", "wide"), "agent").includes("inspector"));
  setActiveDockApi(null);
  store.set("aeroedits.dockLayout.wide.v3", "{broken");
  assert.equal(savedLayout("edit", "wide"), null);
  assert.equal(start("edit", "wide").panels.length, workspacePanels("edit").length);
  assert.ok(Object.keys(DOCK_PANELS).length > 0);
});

test("filling the window with a panel and back leaves the layout as it was, and is never saved", () => {
  store.clear();
  const api = start("edit", "wide");
  api.getPanel("inspector")!.group.api.setSize({ width: 480 });
  saveLayout(api);
  const before = JSON.stringify(api.toJSON().grid);
  const saved = store.get("aeroedits.dockLayout.wide.v3");
  const body = api.getPanel("timeline")!.group.element.querySelector(".dv-content-container")!;
  assert.equal(panelUnder(api, body), "timeline");
  const kept = api.getPanel("transcript");
  toggleFill(api, "timeline");
  assert.ok(api.hasMaximizedGroup() && api.getPanel("timeline")!.group.api.height >= 800);
  saveLayout(api);
  assert.equal(store.get("aeroedits.dockLayout.wide.v3"), saved);
  toggleFill(api, "preview");
  assert.ok(!api.hasMaximizedGroup());
  assert.equal(JSON.stringify(api.toJSON().grid), before);
  assert.equal(api.getPanel("transcript"), kept);
});
