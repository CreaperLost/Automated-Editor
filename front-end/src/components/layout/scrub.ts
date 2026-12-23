/** The line over the preview's bar (UI-20): where a place on it, or a key, goes in the video. */

/** What an arrow key moves by. */
const STEP_US = 1_000_000;

/** The time at `fraction` of the line, kept inside the video. */
export function atFraction(fraction: number, durationUs: number): number {
  return Math.round(Math.min(1, Math.max(0, fraction)) * durationUs);
}

/** Where a key goes from `atUs`, or null for a key the line does not use. */
export function scrubKey(key: string, atUs: number, durationUs: number): number | null {
  const to =
    key === "Home" ? 0 : key === "End" ? durationUs : key === "ArrowLeft" ? atUs - STEP_US : key === "ArrowRight" ? atUs + STEP_US : null;
  return to === null ? null : Math.min(durationUs, Math.max(0, to));
}
