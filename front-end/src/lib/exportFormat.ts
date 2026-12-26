import type { ExportPreferences } from "./types";

/** Base 16:9 sizes; the backend fits them to the canvas aspect ratio. */
export const RESOLUTIONS = [
  { label: "720p", width: 1280, height: 720 },
  { label: "1080p", width: 1920, height: 1080 },
  { label: "1440p", width: 2560, height: 1440 },
  { label: "4K", width: 3840, height: 2160 },
];
export const FRAME_RATES = [24, 25, 30, 60];

export const DEFAULT_PREFERENCES: ExportPreferences = { resolution: "1080p", fps: 60, quality: "high", mbps: 16 };

/** The export page's three buttons: a size and a quality. The frame rate is the video's own, set
 *  from its recordings (FPS-1), so no button changes it. */
export const TIERS = [
  { key: "medium", label: "Medium", detail: "normal quality", prefs: { resolution: "1080p", quality: "high" } },
  { key: "high", label: "High", detail: "max quality", prefs: { resolution: "1080p", quality: "max" } },
  { key: "ultra", label: "Ultra", detail: "max quality", prefs: { resolution: "4K", quality: "max" } },
] as const;

export const tierOf = (p: ExportPreferences) =>
  TIERS.find((t) => t.prefs.resolution === p.resolution && t.prefs.quality === p.quality);

/** What a change of size or frame rate costs in a video with graphics. */
export const redrawNote = (graphics: number): string | undefined =>
  graphics > 0
    ? `${graphics === 1 ? "The graphic is" : `All ${graphics} graphics are`} drawn again for this, which can take a while.`
    : undefined;
