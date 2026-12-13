import { useEffect } from "react";
import { api } from "./ipc";
import type { CleanupSettings, OpenedProject } from "./types";
import { useJumpCutStore } from "../stores/jumpCutStore";
import { useNoiseStore } from "../stores/noiseStore";
import { useProjectStore } from "../stores/projectStore";

/** A blip length picked and not saved yet. */
let pendingBlipMaxMs: number | undefined;
/** "Mute me instead of cut" picked and not saved yet. */
let pendingMuteOnly: boolean | undefined;
/** "Keep game moments" and its action sensitivity picked and not saved yet. */
let pendingSecondaryGuard: CleanupSettings["secondaryGuard"] | undefined;
let pendingActionSensitivity: number | undefined;

/** The panels' settings as the project keeps them (what its preset gives unless changed). */
function fromPanels(current: CleanupSettings): CleanupSettings {
  const { silenceConfig, gapConfig } = useJumpCutStore.getState();
  const { sensitivity } = useNoiseStore.getState();
  return {
    ...current,
    silence: {
      thresholdDb: silenceConfig.thresholdDb,
      minDurationMs: silenceConfig.minDurationMs,
      paddingMs: silenceConfig.paddingMs,
    },
    gaps: {
      minDurationMs: gapConfig.minDurationMs,
      paddingMs: gapConfig.paddingMs,
      refineWordEdges: gapConfig.refineWordEdges ?? current.gaps.refineWordEdges,
      edgeThresholdDb: gapConfig.edgeThresholdDb ?? current.gaps.edgeThresholdDb,
      keepSoundEvents: gapConfig.keepSoundEvents ?? current.gaps.keepSoundEvents,
    },
    mouthNoiseSensitivity: sensitivity,
    blipMaxMs: pendingBlipMaxMs ?? current.blipMaxMs,
    muteOnly: pendingMuteOnly ?? current.muteOnly,
    secondaryGuard: pendingSecondaryGuard ?? current.secondaryGuard,
    actionSensitivity: pendingActionSensitivity ?? current.actionSensitivity,
  };
}

/** Sets whether the video's cutting passes mute only the microphones (GAM-3). */
export function changeMuteOnly(on: boolean) {
  pendingMuteOnly = on;
  saveCleanupSoon();
}

/** Sets whether a game sound scanned with the mic keeps game speech and action (GAM-2). */
export function changeKeepGameMoments(on: boolean) {
  pendingSecondaryGuard = on ? "keepGameMoments" : "anySound";
  saveCleanupSoon();
}

/** Sets how much input or game loudness counts as action for "Keep game moments" (0 to 1). */
export function changeActionSensitivity(level: number) {
  pendingActionSensitivity = level;
  saveCleanupSoon();
}

/** Sets the project's blip length (0 turns blip removal off), saved with the panels' settings. */
export function changeBlipMaxMs(ms: number) {
  pendingBlipMaxMs = ms;
  saveCleanupSoon();
}

/** Puts the project's cleanup settings into the Cleanup panels whenever they change (a new
 *  project, its preset, undo). */
export function useCleanupFromProject(project: OpenedProject | null) {
  const cleanup = project?.cleanup;
  const key = cleanup ? JSON.stringify(cleanup) : "";
  useEffect(() => {
    if (!cleanup) return;
    const jumpCuts = useJumpCutStore.getState();
    const now = fromPanels(cleanup);
    if (JSON.stringify(now) === key) return;
    jumpCuts.configureSilence({ ...jumpCuts.silenceConfig, ...cleanup.silence, autoLevel: undefined });
    jumpCuts.configureGaps({ ...jumpCuts.gapConfig, ...cleanup.gaps });
    useNoiseStore.getState().configure({ sensitivity: cleanup.mouthNoiseSensitivity });
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [key]);
}

let timer: ReturnType<typeof setTimeout> | undefined;

/** Saves the panels' settings as the project's, a moment after the last change (one undo
 *  step); they then show as changed from the preset. */
export function saveCleanupSoon() {
  if (timer) clearTimeout(timer);
  timer = setTimeout(() => {
    const project = useProjectStore.getState().openedProject;
    if (!project?.cleanup) return;
    const next = fromPanels(project.cleanup);
    if (JSON.stringify(next) === JSON.stringify(project.cleanup)) return;
    void api
      .projectCleanupSet(project.projectHandle, project.revision, next)
      .then((updated) => useProjectStore.getState().applyOpenedProject(updated))
      .catch(() => undefined)
      .finally(() => {
        if (pendingBlipMaxMs === next.blipMaxMs) pendingBlipMaxMs = undefined;
        if (pendingMuteOnly === next.muteOnly) pendingMuteOnly = undefined;
        if (pendingSecondaryGuard === next.secondaryGuard) pendingSecondaryGuard = undefined;
        if (pendingActionSensitivity === next.actionSensitivity) pendingActionSensitivity = undefined;
      });
  }, 600);
}
