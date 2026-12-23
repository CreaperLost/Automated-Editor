import React, { Suspense, useEffect, useRef, useState } from "react";
import {
  DockviewDefaultTab,
  DockviewReact,
  type DockviewReadyEvent,
  type DockviewTheme,
  type IDockviewPanelHeaderProps,
  type IDockviewPanelProps,
} from "dockview-react";
import "dockview-react/dist/styles/dockview.css";
import "./dockTheme.css";
import { InspectorPanel } from "../inspector/InspectorPanel";
import { useAgentStore } from "../../stores/agentStore";
import { TimelineStudio } from "../timeline/TimelineStudio";
import { TranscriptPanel } from "../transcript/TranscriptPanel";
import { StagePanel } from "./StagePanel";
import { useShortsWorkspace } from "../shorts/useShortsWorkspace";
import { useProjectStore } from "../../stores/projectStore";
import {
  BARE_PANELS,
  isShortsWorkspace,
  requestPanel,
  restoreLayout,
  saveLayout,
  setActiveDockApi,
  setActiveWorkspace,
  showPendingPanel,
  videoShape,
  type DockPanelId,
} from "./dockLayout";
import { FillAction, useFillKey } from "./fillWindow";
import { useWorkspaceStore } from "../../stores/workspaceStore";
import { useSettingsStore } from "../../stores/settingsStore";
import { listenTo } from "../../lib/windowSync";
import type { DockviewApi } from "dockview-react";

const THEME: DockviewTheme = {
  name: "aeroedits",
  className: "dockview-theme-aero",
  colorScheme: "dark",
  gap: 6,
};

/// `relative`: text only screen readers get is placed by its nearest positioned parent. Without
/// one here it was the dock, which then scrolled down to where a long list would end (UI-28).
const fill = (node: React.ReactNode) => (
  <div data-panel-body className="relative h-full w-full min-h-0 min-w-0 overflow-hidden">
    <Suspense fallback={null}>{node}</Suspense>
  </div>
);

// The Edit layout's own panels (preview, transcript, timeline, inspector) come with the editor;
// the rest load the first time they are shown.
const MediaPanel = React.lazy(() => import("../media/MediaPanel").then((m) => ({ default: m.MediaPanel })));
const ChaptersPanel = React.lazy(() => import("../chapters/ChaptersPanel").then((m) => ({ default: m.ChaptersPanel })));
const AgentPanel = React.lazy(() => import("../agent/AgentPanel").then((m) => ({ default: m.AgentPanel })));
const ShortsListPanel = React.lazy(() => import("../shorts/ShortsListPanel").then((m) => ({ default: m.ShortsListPanel })));
const CleanupPanel = React.lazy(() => import("../cleanup/CleanupPanel").then((m) => ({ default: m.CleanupPanel })));
const NotesPanel = React.lazy(() => import("../review/NotesPanel").then((m) => ({ default: m.NotesPanel })));
const SearchPanel = React.lazy(() => import("../review/SearchPanel").then((m) => ({ default: m.SearchPanel })));
const FacelessPanel = React.lazy(() => import("../faceless/FacelessPanel").then((m) => ({ default: m.FacelessPanel })));

const COMPONENTS: Record<DockPanelId, React.FunctionComponent<IDockviewPanelProps>> = {
  preview: () => fill(<StagePanel />),
  transcript: () => fill(<TranscriptPanel />),
  inspector: () => fill(<InspectorPanel />),
  media: () => fill(<MediaPanel />),
  chapters: () => fill(<ChaptersPanel />),
  agent: () => fill(<AgentPanel />),
  cleanup: () => fill(<CleanupPanel />),
  notes: () => fill(<NotesPanel />),
  search: () => fill(<SearchPanel />),
  timeline: () => fill(<Timeline />),
  shorts: () => fill(<ShortsListPanel />),
  faceless: () => fill(<FacelessPanel />),
};

/// The timeline, saying so when it is a short's own.
function Timeline() {
  const showsShort = useProjectStore((s) => !!s.openedProject?.shortView);
  if (!showsShort) return <TimelineStudio />;
  return (
    <section className="h-full flex flex-col min-h-0" aria-label="Short timeline">
      <div className="shrink-0 px-3 py-1.5 text-meta text-studio-400 border-b border-studio-800 bg-accent/5">
        This short's own timeline. Cuts, deleted words, muted noises, splits and clips here change only the short
        (the video stays as it is); fixing a word's spelling fixes it in the video too.
      </div>
      <div className="flex-1 min-h-0">
        <TimelineStudio />
      </div>
    </section>
  );
}

/// Panels stay open: there is no close button, so none can be lost.
/// The preview and the timeline have no title bar: alone in their group, a thin strip to drag.
const Tab: React.FC<IDockviewPanelHeaderProps> = (props) => {
  if (!BARE_PANELS.includes(props.api.id as DockPanelId)) return <DockviewDefaultTab {...props} hideClose />;
  return (
    <div data-bare-tab className="h-full" title={`${props.api.title}: drag to move this panel`}>
      <DockviewDefaultTab {...props} hideClose />
    </div>
  );
};

/// The editor workspace. Drag a panel's tab onto another panel's edge to dock it there, or
/// onto its middle to share a tab group; drag the gaps between panels to resize them.
export const DockWorkspace: React.FC = () => {
  const workspace = useWorkspaceStore((s) => s.workspace);
  useShortsWorkspace(isShortsWorkspace(workspace) ? workspace : null);
  // The shape of the video decides where the preview goes (UI-29).
  const shape = useSettingsStore((s) => videoShape(workspace, s.canvas.aspectRatio));
  const apiRef = useRef<DockviewApi | null>(null);
  // The screen and shape whose layout is showing, and a pending save of it.
  const shown = useRef({ workspace, shape });
  const saveTimer = useRef(0);

  useFillKey(() => apiRef.current);

  // Registered again when the effect runs again (React 19's StrictMode runs it twice in
  // development, after the dock is ready), cleared when the workspace goes.
  useEffect(() => {
    if (apiRef.current) setActiveDockApi(apiRef.current);
    return () => setActiveDockApi(null);
  }, []);

  // An agent shows the user a moment (back to the video, the playhead in view), or hands them
  // joins to listen to (the Joins panel comes forward).
  useEffect(() => {
    const unlisteners = [
      listenTo<{ atUs: number }>("aeroedits-agent-show", (payload) => {
        if (isShortsWorkspace(useWorkspaceStore.getState().workspace)) useWorkspaceStore.getState().setWorkspace("edit");
        const store = useProjectStore.getState();
        store.setCurrentTimeUs(payload.atUs);
        store.revealPlayhead();
      }),
      listenTo("aeroedits-joins-updated", () => requestPanel("joins")),
    ];
    return () => unlisteners.forEach((fn) => fn());
  }, []);

  // Switching screen or shape: keep this one's arrangement, then show the other's.
  useEffect(() => {
    const api = apiRef.current;
    const was = shown.current;
    if (!api || (was.workspace === workspace && was.shape === shape)) return;
    window.clearTimeout(saveTimer.current);
    api.exitMaximizedGroup();
    saveLayout(api, was.workspace, was.shape);
    shown.current = { workspace, shape };
    setActiveWorkspace(workspace, shape);
    restoreLayout(api, workspace, shape);
    showPendingPanel(api);
  }, [workspace, shape]);

  // The Agent tab says how many batches wait, so a new one is noticed without taking focus.
  const waiting = useAgentStore((s) => s.proposals?.batches.filter((b) => b.status === "pending").length ?? 0);
  const [ready, setReady] = useState(false);
  useEffect(() => {
    apiRef.current?.getPanel("agent")?.api.setTitle(waiting > 0 ? `Agent (${waiting})` : "Agent");
  }, [waiting, ready, workspace, shape]);

  const onReady = (event: DockviewReadyEvent) => {
    apiRef.current = event.api;
    setActiveDockApi(event.api);
    setActiveWorkspace(shown.current.workspace, shown.current.shape);
    restoreLayout(event.api, shown.current.workspace, shown.current.shape);
    showPendingPanel(event.api);
    setReady(true);
    event.api.onDidLayoutChange(() => {
      window.clearTimeout(saveTimer.current);
      const target = shown.current;
      saveTimer.current = window.setTimeout(() => saveLayout(event.api, target.workspace, target.shape), 250);
    });
  };

  return (
    <DockviewReact
      className="h-full w-full"
      theme={THEME}
      components={COMPONENTS}
      defaultTabComponent={Tab}
      rightHeaderActionsComponent={FillAction}
      disableFloatingGroups
      onReady={onReady}
    />
  );
};
