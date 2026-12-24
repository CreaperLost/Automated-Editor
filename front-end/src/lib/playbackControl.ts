import { api } from "./ipc";
import { useProjectStore } from "../stores/projectStore";

/**
 * Play/pause and seeking. The playback engine plays one thing at a time: the video, or (in
 * the Shorts workspace) one short. A short keeps its own playhead; the video gets the engine
 * back, at its old place, when Shorts is left.
 */
export function togglePlayback() {
  const { openedProject, viewShort, playbackShortId, isPlaying, currentTimeUs, applyPlaybackStatus } =
    useProjectStore.getState();
  if (!openedProject) return;
  const handle = openedProject.projectHandle;
  const done = (promise: Promise<Parameters<typeof applyPlaybackStatus>[0]>) =>
    void promise.then(applyPlaybackStatus).catch((err) => console.warn("[Playback] toggle failed:", err));
  if (viewShort) {
    if (isPlaying && playbackShortId === viewShort) {
      // Paused, the short stays in the engine: this window keeps its live preview.
      done(api.playbackPause(handle));
    } else {
      done(api.playbackFocusShort(handle, viewShort, currentTimeUs, true));
    }
    return;
  }
  // The video: a short still has playback; take the video back and play it.
  if (playbackShortId) {
    done(api.playbackFocusShort(handle, null, 0, true));
    return;
  }
  done(isPlaying ? api.playbackPause(handle) : api.playbackPlay(handle));
}

export function seekPlayback(timeUs: number) {
  const { openedProject, viewShort, playbackShortId, durationUs, setCurrentTimeUs, applyPlaybackStatus } =
    useProjectStore.getState();
  const target = Math.max(0, Math.min(timeUs, durationUs));
  // A short's own playhead moves on its own while the engine plays the video.
  if (!openedProject || (viewShort && playbackShortId !== viewShort)) {
    setCurrentTimeUs(target);
    return;
  }
  // The playhead goes there at once: while a big project opens, the engine takes seconds to
  // answer, and the next jump starts from here. An older answer meanwhile doesn't pull it back.
  useProjectStore.setState((s) => ({ currentTimeUs: target, seeksPending: s.seeksPending + 1 }));
  const answered = () => useProjectStore.setState((s) => ({ seeksPending: Math.max(0, s.seeksPending - 1) }));
  void api.playbackSeek(openedProject.projectHandle, target).then(
    (status) => {
      answered();
      applyPlaybackStatus(status);
    },
    (err) => {
      answered();
      console.warn("[Playback] seek failed:", err);
    },
  );
}

/**
 * Plays the shown timeline from `startUs` and pauses at `endUs` (a range, UI-18). The engine
 * first takes what this window shows: the short being edited, or the video.
 */
export async function playRange(startUs: number, endUs: number) {
  const { openedProject, viewShort, playbackShortId, applyPlaybackStatus } = useProjectStore.getState();
  if (!openedProject || endUs <= startUs) return;
  const handle = openedProject.projectHandle;
  try {
    const want = viewShort ?? null;
    if ((playbackShortId ?? null) !== want) applyPlaybackStatus(await api.playbackFocusShort(handle, want, startUs, false));
    applyPlaybackStatus(await api.playbackPlayRange(handle, startUs, endUs));
  } catch (err) {
    console.warn("[Playback] play range failed:", err);
  }
}

/** The playback speeds offered: normal, a quarter faster, half as fast again, double. */
export const PLAYBACK_SPEEDS = [1, 1.25, 1.5, 2] as const;

/** Plays at `speed`, carrying on if it is playing. */
export function setPlaybackSpeed(speed: number) {
  const { openedProject, applyPlaybackStatus } = useProjectStore.getState();
  if (!openedProject) return Promise.resolve();
  return api
    .playbackSetSpeed(openedProject.projectHandle, speed)
    .then(applyPlaybackStatus)
    .catch((err) => console.warn("[Playback] speed failed:", err));
}

/**
 * L, as in Premiere: plays from the playhead; pressed again while playing (L L), plays at 2x.
 */
export function shuttleForward() {
  const { isPlaying, playbackSpeed } = useProjectStore.getState();
  if (!isPlaying) {
    togglePlayback();
    return;
  }
  if (playbackSpeed !== 2) void setPlaybackSpeed(2);
}

/** K, as in Premiere: stops. */
export function pausePlayback() {
  if (useProjectStore.getState().isPlaying) togglePlayback();
}

/** The short being handed the engine, while that is on its way. */
let focusing: string | null = null;

/**
 * Gives the engine to short `shortId` from `startUs`, paused. Asking again for the short already
 * on its way does nothing: a second focus would seek and throw away the frame being drawn.
 */
export function focusShortPlayback(projectHandle: string, shortId: string, startUs = 0) {
  if (focusing === shortId) return Promise.resolve();
  focusing = shortId;
  return api
    .playbackFocusShort(projectHandle, shortId, startUs, false)
    .then((status) => useProjectStore.getState().applyPlaybackStatus(status))
    .catch(() => undefined)
    .finally(() => {
      if (focusing === shortId) focusing = null;
    });
}

/** Hands playback back to the video if a short has it. */
export function releaseShortPlayback() {
  const { openedProject, playbackShortId, applyPlaybackStatus } = useProjectStore.getState();
  if (!openedProject || !playbackShortId) return;
  void api
    .playbackFocusShort(openedProject.projectHandle, null)
    .then(applyPlaybackStatus)
    .catch(() => undefined);
}
