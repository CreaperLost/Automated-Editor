import type { DockviewApi } from "dockview-react";
import { isCleanupPage, useCleanupPage, type CleanupPage } from "../../stores/cleanupStore";

/// The editor's dockable panels (UI-29). The same ones, in the same places, in every screen;
/// only what the video is made of (the first tabs on the left) differs.
export const DOCK_PANELS = {
  preview: { title: "Preview", minimumWidth: 200, minimumHeight: 160 },
  shorts: { title: "Shorts", minimumWidth: 220, minimumHeight: 120 },
  faceless: { title: "Steps", minimumWidth: 220, minimumHeight: 120 },
  transcript: { title: "Transcript", minimumWidth: 220, minimumHeight: 110 },
  chapters: { title: "Chapters", minimumWidth: 220, minimumHeight: 110 },
  search: { title: "Search", minimumWidth: 220, minimumHeight: 110 },
  inspector: { title: "Inspector", minimumWidth: 240, minimumHeight: 160 },
  media: { title: "Media", minimumWidth: 220, minimumHeight: 110 },
  agent: { title: "Agent", minimumWidth: 240, minimumHeight: 160 },
  notes: { title: "Notes", minimumWidth: 240, minimumHeight: 160 },
  cleanup: { title: "Clean up", minimumWidth: 240, minimumHeight: 160 },
  timeline: { title: "Timeline", minimumWidth: 360, minimumHeight: 140 },
} as const;

export type DockPanelId = keyof typeof DOCK_PANELS;

/** What the video is made of, and the tools: the two tab groups, each in its order. */
const LEFT: readonly DockPanelId[] = ["shorts", "faceless", "transcript", "chapters", "search"];
const TOOLS: readonly DockPanelId[] = ["inspector", "media", "agent", "notes", "cleanup"];

/** Panels without a title bar: a thin strip to drag them by instead (`dockTheme.css`). */
export const BARE_PANELS: readonly DockPanelId[] = ["preview", "timeline"];

/** The screens of the editor window. */
export const WORKSPACES = {
  edit: { label: "Edit" },
  shorts: { label: "Shorts" },
  clips: { label: "Clips" },
  faceless: { label: "Faceless" },
} as const;

export type Workspace = keyof typeof WORKSPACES;

/** Shorts (made from a take) and Clips (cut from the video) share their panels. */
export function isShortsWorkspace(workspace: Workspace): workspace is "shorts" | "clips" {
  return workspace === "shorts" || workspace === "clips";
}

/** The panels `workspace` shows. */
export function workspacePanels(workspace: Workspace): DockPanelId[] {
  const shorts = isShortsWorkspace(workspace);
  return (Object.keys(DOCK_PANELS) as DockPanelId[]).filter((id) => {
    if (id === "shorts") return shorts;
    if (id === "faceless") return workspace === "faceless";
    return id !== "chapters" || !shorts;
  });
}

/**
 * The shape of the video on show: it alone decides where the preview goes. Wide: the timeline
 * runs under everything. Tall: the preview has the whole height on the right.
 */
export type VideoShape = "wide" | "tall";

export function videoShape(workspace: Workspace, aspectRatio: string): VideoShape {
  return isShortsWorkspace(workspace) || aspectRatio === "9:16" ? "tall" : "wide";
}

/** The arrangements in the File menu, by the shape they are for; the first is the default. */
export const LAYOUT_PRESETS = {
  editing: { shape: "wide", label: "Editing", hint: "Transcript, tools and preview over a full-width timeline" },
  transcript: { shape: "wide", label: "Transcript", hint: "The transcript stands the whole height on the left, for editing by text" },
  review: { shape: "wide", label: "Review", hint: "A large preview; every tab in one column on the right" },
  tall: { shape: "tall", label: "Tall preview", hint: "The video has the window's whole height on the right; the timeline ends beside it" },
  over: { shape: "tall", label: "Preview over the timeline", hint: "The timeline runs the whole width under a smaller preview" },
} as const;

export type LayoutPreset = keyof typeof LAYOUT_PRESETS;

export function layoutPresets(shape: VideoShape): LayoutPreset[] {
  return (Object.keys(LAYOUT_PRESETS) as LayoutPreset[]).filter((id) => LAYOUT_PRESETS[id].shape === shape);
}

/** How much of the height the timeline gets. */
const TIMELINE_SHARE = 0.49;
/** What the preview panel has around its picture: the bar under it, the strip over it, margins. */
const PREVIEW_CHROME = { width: 14, height: 74 };
/** The five tools' tabs fit in this. */
const TOOLS_PX = 412;
const LEFT_PX = 300;
/** The title bar and the status bar over and under the dock. */
const WINDOW_BARS_PX = 92;

function panel(id: DockPanelId) {
  const { title, minimumWidth, minimumHeight } = DOCK_PANELS[id];
  return { id, component: id, title, minimumWidth, minimumHeight };
}

/// The panels of `ids` that `workspace` has, as one tab group at `position`, the first in front.
function addGroup(api: DockviewApi, workspace: Workspace, ids: readonly DockPanelId[], place: object) {
  const [first, ...rest] = ids.filter((id) => workspacePanels(workspace).includes(id));
  api.addPanel({ ...panel(first), ...place });
  for (const id of rest) api.addPanel({ ...panel(id), position: { referencePanel: first, direction: "within" }, inactive: true });
  return first;
}

/// Replaces the current layout with `preset`, with the panels of `workspace`.
export function applyPreset(api: DockviewApi, preset: LayoutPreset, workspace: Workspace) {
  api.clear();
  const width = api.width || window.innerWidth;
  const height = api.height || window.innerHeight - WINDOW_BARS_PX;
  const timeline = Math.round(height * TIMELINE_SHARE);
  /** The preview's width that shows a picture of `aspect` whole at `panelHeight`. */
  const previewWidth = (panelHeight: number, aspect: number, most: number) =>
    Math.round(Math.min(most, (panelHeight - PREVIEW_CHROME.height) * aspect + PREVIEW_CHROME.width));
  api.addPanel(panel("preview"));
  const beside = (direction: "left" | "right" | "below", initial: object) => ({ position: { referencePanel: "preview", direction }, ...initial });
  switch (preset) {
    case "tall": {
      const preview = previewWidth(height, 9 / 16, width * 0.45);
      const rest = width - preview;
      api.addPanel({ ...panel("timeline"), ...beside("left", { initialWidth: rest }) });
      const left = addGroup(api, workspace, LEFT, { position: { referencePanel: "timeline", direction: "above" }, initialHeight: height - timeline });
      addGroup(api, workspace, TOOLS, { position: { referencePanel: left, direction: "right" }, initialWidth: Math.max(Math.min(TOOLS_PX, rest * 0.6), Math.round(rest * 0.54)) });
      break;
    }
    case "review": {
      const column = Math.max(TOOLS_PX, Math.round(width * 0.3));
      const tools = addGroup(api, workspace, TOOLS, beside("right", { initialWidth: column }));
      for (const id of LEFT) {
        if (workspacePanels(workspace).includes(id)) api.addPanel({ ...panel(id), position: { referencePanel: tools, direction: "within" }, inactive: true });
      }
      api.addPanel({ ...panel("timeline"), position: { direction: "below" }, initialHeight: Math.round(height * 0.35) });
      break;
    }
    case "transcript": {
      const left = Math.max(LEFT_PX, Math.round(width * 0.3));
      api.addPanel({ ...panel("timeline"), ...beside("below", { initialHeight: timeline }) });
      addGroup(api, workspace, LEFT, { position: { direction: "left" }, initialWidth: left });
      addGroup(api, workspace, TOOLS, beside("left", { initialWidth: Math.min(TOOLS_PX, (width - left) / 2) }));
      break;
    }
    default: {
      const preview = previewWidth(height - timeline, preset === "over" ? 9 / 16 : 16 / 9, width - LEFT_PX - TOOLS_PX);
      const rest = width - preview;
      const tools = Math.max(TOOLS_PX, Math.round(rest * 0.52));
      addGroup(api, workspace, TOOLS, beside("left", { initialWidth: rest }));
      addGroup(api, workspace, LEFT, { position: { referencePanel: "inspector", direction: "left" }, initialWidth: rest - tools });
      api.addPanel({ ...panel("timeline"), position: { direction: "below" }, initialHeight: timeline });
    }
  }
  nameShortsPanel(api, workspace);
  api.getPanel("preview")?.api.setActive();
}

// ---- Keeping the user's arrangement ------------------------------------------------------------

/** dockview's JSON, as far as it is read here. */
interface LeafNode { type: "leaf"; size?: number; data: { id?: string; views: string[]; activeView?: string } }
interface BranchNode { type: "branch"; size?: number; data: GridNode[] }
type GridNode = LeafNode | BranchNode;
export interface DockJson {
  grid: { root: GridNode; [key: string]: unknown };
  panels: Record<string, Record<string, unknown>>;
  activeGroup?: string;
}

/**
 * One arrangement for each shape, whatever the screen: `last` is the screen it was last changed
 * in. A panel that screen lacks (the list of shorts, in Edit) keeps its place in the
 * arrangement of the screen that has it.
 */
interface Saved {
  last: Workspace;
  screens: Partial<Record<Workspace, DockJson>>;
}

const storageKey = (shape: VideoShape) => `aeroedits.dockLayout.${shape}.v3`;
/** Where arrangements were kept before all screens shared one. */
const OLD_KEYS = ["edit.v1", "shorts.v1", "shorts.v2", "clips.v1", "clips.v2", "faceless.v1"].map((k) =>
  k === "edit.v1" ? "aeroedits.dockLayout.v1" : `aeroedits.dockLayout.${k}`,
);

const leaves = (node: GridNode): LeafNode[] => (node.type === "leaf" ? [node] : node.data.flatMap(leaves));

/** `node` with only the panels in `keep`; what a group left empty held goes to its neighbour. */
function pruned(node: GridNode, keep: readonly string[]): GridNode | null {
  if (node.type === "leaf") {
    const views = node.data.views.filter((id) => keep.includes(id));
    if (views.length === 0) return null;
    const activeView = node.data.activeView && views.includes(node.data.activeView) ? node.data.activeView : views[0];
    return { ...node, data: { ...node.data, views, activeView } };
  }
  const data: GridNode[] = [];
  let spare = 0;
  for (const child of node.data) {
    const kept = pruned(child, keep);
    if (!kept) {
      const before = data[data.length - 1];
      if (before) before.size = (before.size ?? 0) + (child.size ?? 0);
      else spare += child.size ?? 0;
      continue;
    }
    data.push({ ...kept, size: (kept.size ?? 0) + spare });
    spare = 0;
  }
  return data.length > 0 ? { ...node, data } : null;
}

/**
 * The saved arrangement `json` for a screen with the panels `wanted`: panels it lacks (another
 * screen's, or gone from the app) leave it, and one it does not know yet (new in this version,
 * or the screen's own) joins its tab group: where `own`, the screen's arrangement, had it, else
 * the group it is in by default. Everything else stays. Null when nothing usable is left.
 */
export function fittedLayout(json: DockJson, wanted: readonly DockPanelId[], own?: DockJson): DockJson | null {
  const root = pruned(json.grid.root, wanted);
  if (!root) return null;
  const groups = leaves(root);
  for (const id of wanted) {
    if (groups.some((g) => g.data.views.includes(id))) continue;
    const mates = own ? (leaves(own.grid.root).find((g) => g.data.views.includes(id))?.data.views ?? []) : [];
    const usual = LEFT.includes(id) ? LEFT : TOOLS.includes(id) ? TOOLS : [];
    const group = [...mates, ...usual].map((mate) => groups.find((g) => g.data.views.includes(mate))).find(Boolean);
    if (!group) return null;
    const order = Object.keys(DOCK_PANELS);
    const at = group.data.views.findIndex((v) => order.indexOf(v) > order.indexOf(id));
    group.data.views.splice(at < 0 ? group.data.views.length : at, 0, id);
    // The screen's own list opens in front.
    if (id === "shorts" || id === "faceless") group.data.activeView = id;
  }
  const panels: DockJson["panels"] = {};
  // The window's own tab, as every saved panel names it.
  const tabComponent = Object.values(json.panels)[0]?.tabComponent;
  for (const id of wanted) {
    const { title, minimumWidth, minimumHeight } = DOCK_PANELS[id];
    panels[id] = { ...json.panels[id], id, contentComponent: id, title, minimumWidth, minimumHeight };
    if (tabComponent) panels[id].tabComponent = tabComponent;
  }
  const activeGroup = groups.some((g) => g.data.id === json.activeGroup) ? json.activeGroup : groups[0].data.id;
  return { ...json, grid: { ...json.grid, root }, panels, activeGroup };
}

/** How the panels both screens have are grouped, to tell whether one arrangement moved on. */
function grouping(json: DockJson, shared: readonly string[]) {
  return JSON.stringify(leaves(json.grid.root).map((g) => g.data.views.filter((id) => shared.includes(id)).sort()).filter((g) => g.length > 0));
}

function loadSaved(shape: VideoShape): Saved | null {
  try {
    const saved = JSON.parse(window.localStorage.getItem(storageKey(shape)) ?? "null") as Saved | null;
    return saved?.last && saved.screens?.[saved.last] ? saved : null;
  } catch {
    return null;
  }
}

/** The arrangement to show `workspace` in, from what was saved for `shape`. */
export function savedLayout(workspace: Workspace, shape: VideoShape): DockJson | null {
  const saved = loadSaved(shape);
  if (!saved) return null;
  const wanted = workspacePanels(workspace);
  const latest = saved.screens[saved.last]!;
  // Clips and Shorts are one screen here.
  const own = saved.screens[workspace] ?? (isShortsWorkspace(workspace) ? (saved.screens.shorts ?? saved.screens.clips) : undefined);
  if (own && own !== latest) {
    // A panel only this screen has, standing alone: a tab of another group would lose its place.
    const others = Object.keys(latest.panels);
    const alone = leaves(own.grid.root).some((g) => g.data.views.every((id) => !others.includes(id)));
    const shared = wanted.filter((id) => others.includes(id));
    if (alone && grouping(own, shared) === grouping(latest, shared)) return fittedLayout(own, wanted);
  }
  return fittedLayout(latest, wanted, own);
}

/// Shows `workspace` in the arrangement kept for `shape`, or the default one.
export function restoreLayout(api: DockviewApi, workspace: Workspace, shape: VideoShape) {
  try {
    for (const key of OLD_KEYS) window.localStorage.removeItem(key);
    const layout = savedLayout(workspace, shape);
    if (layout) {
      api.fromJSON(layout as unknown as Parameters<DockviewApi["fromJSON"]>[0]);
      const ids = new Set(api.panels.map((p) => p.id));
      if (workspacePanels(workspace).every((id) => ids.has(id))) {
        nameShortsPanel(api, workspace);
        return;
      }
    }
  } catch {
    // Unreadable storage or a layout dockview can't read: start from the default.
  }
  applyPreset(api, layoutPresets(shape)[0], workspace);
}

export function saveLayout(api: DockviewApi, workspace: Workspace = activeWorkspace, shape: VideoShape = activeShape) {
  // A panel filling the window (UI-30) is not an arrangement.
  if (api.hasMaximizedGroup()) return;
  try {
    const screens = loadSaved(shape)?.screens ?? {};
    // Shorts and Clips have the same panels: one entry.
    if (isShortsWorkspace(workspace)) delete screens[workspace === "shorts" ? "clips" : "shorts"];
    const saved: Saved = { last: workspace, screens: { ...screens, [workspace]: api.toJSON() as unknown as DockJson } };
    window.localStorage.setItem(storageKey(shape), JSON.stringify(saved));
  } catch {
    // Not remembering the layout is harmless.
  }
}

// ---- The dock on show --------------------------------------------------------------------------

let activeApi: DockviewApi | null = null;
let activeWorkspace: Workspace = "edit";
let activeShape: VideoShape = "wide";

/// Which screen and shape the dock shows (saves go under them).
export function setActiveWorkspace(workspace: Workspace, shape: VideoShape) {
  activeWorkspace = workspace;
  activeShape = shape;
}

export function setActiveDockApi(api: DockviewApi | null) {
  activeApi = api;
  // Development only: lets the browser preview arrange panels from the console.
  if (import.meta.env?.DEV) (window as unknown as { __aeroDock?: DockviewApi | null }).__aeroDock = api;
}

/// The dock showing now, if any.
export function activeDock(): DockviewApi | null {
  return activeApi;
}

export function applyPresetToWorkspace(preset: LayoutPreset) {
  if (!activeApi || LAYOUT_PRESETS[preset].shape !== activeShape) return;
  activeApi.exitMaximizedGroup();
  applyPreset(activeApi, preset, activeWorkspace);
  saveLayout(activeApi);
}

/** The list is of shorts in Shorts and of clips in Clips. */
export function nameShortsPanel(api: DockviewApi, workspace: Workspace) {
  api.getPanel("shorts")?.api.setTitle(workspace === "clips" ? "Clips" : "Shorts");
}

/// Puts the arrangement back to the default for the shape on show.
export function resetWorkspaceLayout() {
  applyPresetToWorkspace(layoutPresets(activeShape)[0]);
}

/// A panel to bring to the front once the workspace switching to shows (see `requestPanel`).
let pendingPanel: DockPanelId | null = null;

function bringForward(api: DockviewApi, id: DockPanelId) {
  const wanted = api.getPanel(id);
  // Another panel fills the window: the one asked for would stay hidden.
  if (wanted && api.hasMaximizedGroup() && !wanted.api.isMaximized()) api.exitMaximizedGroup();
  wanted?.api.setActive();
}

/// Brings a panel, or a page of Clean up, to the front; a panel this screen lacks in the one made
/// for it (the list of shorts in Shorts, the rest in Edit).
export function requestPanel(ask: DockPanelId | CleanupPage) {
  if (isCleanupPage(ask)) useCleanupPage.getState().setPage(ask);
  const id: DockPanelId = isCleanupPage(ask) ? "cleanup" : ask;
  // Joins and zooms are the video's.
  const videoOnly = (ask === "joins" || ask === "zoom") && isShortsWorkspace(activeWorkspace);
  const here = workspacePanels(activeWorkspace).includes(id) && !videoOnly;
  const target: Workspace = here ? activeWorkspace : id === "shorts" ? "shorts" : "edit";
  if (target !== activeWorkspace) {
    pendingPanel = id;
    switchWorkspace?.(target);
    return;
  }
  if (activeApi) bringForward(activeApi, id);
}

/// The panel `requestPanel` asked for while the workspace switched, in front now.
export function showPendingPanel(api: DockviewApi) {
  const id = pendingPanel;
  pendingPanel = null;
  if (id) bringForward(api, id);
}

/// How `requestPanel` switches workspace (the workspace store registers it, so this file needs
/// not import it).
let switchWorkspace: ((workspace: Workspace) => void) | null = null;
export function setWorkspaceSwitcher(switcher: (workspace: Workspace) => void) {
  switchWorkspace = switcher;
}
