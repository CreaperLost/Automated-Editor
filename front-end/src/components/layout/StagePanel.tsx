import React, { useEffect, useRef } from "react";
import { NativePreviewHost } from "../canvas/NativePreviewHost";
import { EffectTools, EffectsOverlay } from "../canvas/EffectsOverlay";
import { NoteForm, NoteTool, NotesOverlay } from "../canvas/NotesOverlay";
import { useNotesStore } from "../../stores/notesStore";
import { GraphicUpdated } from "../canvas/GraphicUpdated";
import { useProjectStore } from "../../stores/projectStore";
import { useSettingsStore } from "../../stores/settingsStore";
import { api } from "../../lib/ipc";
import { useWorkspaceStore } from "../../stores/workspaceStore";
import { PreviewBar } from "./PreviewBar";
import { activeDock } from "./dockLayout";
import { keepPreviewShape } from "./previewFit";
import { Plus, Scissors, Sparkles, Video } from "lucide-react";
import { findShorts, newShort, useShortsStore } from "../../stores/shortsStore";
import { soundSources } from "../../lib/sequence";
import { Button } from "../ui";

export { PreviewQualityControls } from "./PreviewBar";

function aspectValue(ratio: string): number {
  switch (ratio) {
    case "9:16":
      return 9 / 16;
    case "4:3":
      return 4 / 3;
    case "1:1":
      return 1;
    default:
      return 16 / 9;
  }
}

/// What the preview shows in Shorts or Clips before there is one: what the tab is for, and on
/// Clips the two ways to start.
const NoShortsYet: React.FC<{ clips: boolean; canFind: boolean }> = ({ clips, canFind }) => {
  const busy = useShortsStore((s) => s.busy);
  const hasMain = useShortsStore((s) => !!s.main);
  const Icon = clips ? Scissors : Video;
  return (
    <div className="max-w-sm flex flex-col items-center gap-3 text-center">
      <span className="h-12 w-12 rounded-full bg-studio-850 border border-studio-700 inline-flex items-center justify-center">
        <Icon className="w-5 h-5 text-accent-fg" aria-hidden />
      </span>
      <h2 className="text-body font-semibold text-studio-100">{clips ? "No clips yet" : "No shorts yet"}</h2>
      <p className="text-label text-studio-400 leading-relaxed">
        {clips
          ? "A clip is a part of this video cut out to stand on its own. Find them with AI once the video is transcribed, or start one by hand."
          : "A short is you, on camera, telling one part of this video, with its footage under you. Record the take, then add it with the form on the left."}
      </p>
      {clips && (
        <div className="flex gap-2 pt-1">
          <Button variant="primary" icon={Sparkles} disabled={!!busy || !canFind} onClick={findShorts}>
            Find with AI
          </Button>
          <Button variant="secondary" icon={Plus} disabled={!!busy || !hasMain} onClick={newShort}>
            New clip
          </Button>
        </div>
      )}
    </div>
  );
};

/// The preview stage: the video (in Shorts, the picked short, 9:16), and under it the playback
/// bar.
export const StagePanel: React.FC = () => {
  const project = useProjectStore((s) => s.openedProject);
  const playbackShortId = useProjectStore((s) => s.playbackShortId);
  const viewShort = useProjectStore((s) => s.viewShort);
  const workspace = useWorkspaceStore((s) => s.workspace);
  const inShorts = workspace === "shorts" || workspace === "clips";
  const drafting = useNotesStore((s) => !!s.draft);
  const aspectRatio = useSettingsStore((s) => s.canvas.aspectRatio);

  // The panel takes the shape of what it shows (UI-19).
  const showsAspect = project?.shortView ? 9 / 16 : aspectValue(aspectRatio);
  const aspectRef = useRef(showsAspect);
  aspectRef.current = showsAspect;
  const stageRef = useRef<HTMLDivElement | null>(null);
  const hasPicture = !!project && !(inShorts && !(project.shorts ?? []).some((s) => (workspace === "shorts") === !!s.take));
  useEffect(() => {
    const box = stageRef.current?.querySelector<HTMLElement>("[data-native-preview-host]");
    return box ? keepPreviewShape(activeDock, box, () => aspectRef.current) : undefined;
  }, [hasPicture, project?.projectHandle, showsAspect]);

  if (!project) return null;
  const playingShort = project.shorts?.find((short) => short.id === playbackShortId);
  const showsShort = !!project.shortView;
  // Shorts with none made yet: nothing to show but the way to make one.
  const noShorts = !hasPicture;

  return (
    <div className="h-full flex flex-col min-w-0 min-h-0 overflow-hidden bg-studio-900">
      {playbackShortId && playbackShortId !== viewShort && (
        // A short has the engine while the video is on show (an agent focused it).
        <div className="m-2 mb-0 flex items-center gap-2 rounded-control border border-accent/50 bg-accent/10 px-2 py-1 text-meta text-accent-fg">
          <span className="flex-1 truncate">
            Playing the short {playingShort ? `"${playingShort.title}"` : ""}
          </span>
          <button
            type="button"
            onClick={() =>
              void api
                .playbackFocusShort(project.projectHandle, null)
                .then(useProjectStore.getState().applyPlaybackStatus)
                .catch(() => undefined)
            }
            className="px-2 py-0.5 rounded-sm border border-accent/60 hover:bg-accent/15"
          >
            Back to the video
          </button>
        </div>
      )}
      {project.durationUs === 0 && !noShorts && (
        <p className="m-2 mb-0 shrink-0 rounded-control border border-accent/40 bg-accent/10 px-3 py-2 text-label text-accent-fg">
          {showsShort
            ? "Part of this short was cut from the video; adjust it on its timeline."
            : project.assets.length > 0
            ? "The timeline is empty. Drag media from the Media panel onto it, or Undo."
            : "This project starts empty. Import video, images or audio in the Media panel, then drag them onto the timeline."}
        </p>
      )}

      <div ref={stageRef} className="flex-1 min-h-0 overflow-hidden m-1.5 rounded-control bg-studio-950 flex items-center justify-center">
        {noShorts ? (
          <NoShortsYet clips={workspace === "clips"} canFind={soundSources(project).length > 0} />
        ) : (
          <NativePreviewHost key={project.projectHandle} fitAspectRatio={showsAspect}>
            {!showsShort && !drafting && <EffectsOverlay aspect={aspectValue(aspectRatio)} />}
            {!showsShort && <NotesOverlay aspect={aspectValue(aspectRatio)} />}
            <GraphicUpdated />
          </NativePreviewHost>
        )}
      </div>

      {!showsShort && !noShorts && <NoteForm />}
      <PreviewBar
        aspect={showsShort ? "9:16" : aspectRatio}
        aspectTitle={showsShort ? "Shorts are vertical: 1080 × 1920" : "The canvas shape (change it in Inspector › Video)"}
        notes={project.diagnostics}
        tools={
          !showsShort && !noShorts ? (
            <>
              {!drafting && <EffectTools />}
              <NoteTool />
            </>
          ) : undefined
        }
      />
    </div>
  );
};
