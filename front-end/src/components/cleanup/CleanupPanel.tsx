import React, { Suspense } from "react";
import { CLEANUP_PAGES, useCleanupPage, type CleanupPage } from "../../stores/cleanupStore";
import { useProjectStore } from "../../stores/projectStore";
import { useWorkspaceStore } from "../../stores/workspaceStore";
import { EmptyState, Tabs } from "../ui";

const JumpCutsPanel = React.lazy(() => import("./JumpCutsPanel").then((m) => ({ default: m.JumpCutsPanel })));
const NoisesPanel = React.lazy(() => import("./NoisesPanel").then((m) => ({ default: m.NoisesPanel })));
const JoinsPanel = React.lazy(() => import("../review/JoinsPanel").then((m) => ({ default: m.JoinsPanel })));
const ZoomPanel = React.lazy(() => import("../zoom/ZoomPanel").then((m) => ({ default: m.ZoomPanel })));

/** Joins and zooms are the video's, not a short's. */
const VIDEO_ONLY: Partial<Record<CleanupPage, string>> = {
  joins: "Joins are listened to in the whole video.",
  zoom: "Zooms are set in the video. A short follows them with “Follow the video's zooms” in the Inspector.",
};

/// Everything that cleans a recording up, a page each (UI-29). The same pages in every screen.
export const CleanupPanel: React.FC = () => {
  const { page, setPage } = useCleanupPage();
  const workspace = useWorkspaceStore((s) => s.workspace);
  const short = useProjectStore((s) => !!s.openedProject?.shortView) || workspace === "shorts" || workspace === "clips";
  const elsewhere = short ? VIDEO_ONLY[page] : undefined;
  return (
    <div className="h-full flex flex-col min-h-0 bg-studio-900">
      <div className="shrink-0 p-2 flex border-b border-studio-800">
        <Tabs<CleanupPage>
          label="Clean up page"
          size="sm"
          variant="segment"
          className="flex-1 h-8"
          value={page}
          onChange={setPage}
          items={(Object.keys(CLEANUP_PAGES) as CleanupPage[]).map((value) => ({ value, label: CLEANUP_PAGES[value] }))}
        />
      </div>
      <div className="relative flex-1 min-h-0 overflow-hidden">
        {elsewhere ? (
          <EmptyState action={{ label: "Open in Edit", onClick: () => useWorkspaceStore.getState().setWorkspace("edit") }}>{elsewhere}</EmptyState>
        ) : (
          <Suspense fallback={null}>
            {page === "jumpCuts" ? <JumpCutsPanel /> : page === "noises" ? <NoisesPanel /> : page === "joins" ? <JoinsPanel /> : <ZoomPanel />}
          </Suspense>
        )}
      </div>
    </div>
  );
};
