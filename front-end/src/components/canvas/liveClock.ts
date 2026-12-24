/** The time a live graphic shows, run on between the preview's reports so it moves evenly. */
export interface LiveClock {
  shownUs: number;
  /** When (performance.now) `shownUs` was right. */
  atMs: number;
  /** The last report followed. */
  reportUs: number;
  playing: boolean;
}

/** Further off than this is a jump (a seek, a stall), not drift. */
const JUMP_US = 120_000;
/** How much of the drift is taken up on each screen refresh. */
const PULL = 0.1;

/** The clock at `nowMs`, following the preview's `report`. Paused, it is exactly the report. */
export function followClock(
  before: LiveClock | undefined,
  report: { atUs: number; playing: boolean; speed: number },
  nowMs: number,
): LiveClock {
  const exact = { shownUs: report.atUs, atMs: nowMs, reportUs: report.atUs, playing: report.playing };
  if (!report.playing || !before?.playing) return exact;
  const ranUs = (nowMs - before.atMs) * 1000 * report.speed;
  let shownUs = before.shownUs + ranUs;
  if (report.atUs !== before.reportUs) {
    const drift = report.atUs - shownUs;
    if (Math.abs(drift) > JUMP_US) return exact;
    // Never backwards while playing: a late report slows it down instead.
    shownUs = Math.max(before.shownUs, shownUs + drift * PULL);
  } else if (shownUs - report.atUs > JUMP_US * 2) {
    // The reports stopped: wait for them.
    shownUs = Math.max(before.shownUs, report.atUs + JUMP_US * 2);
  }
  return { shownUs, atMs: nowMs, reportUs: report.atUs, playing: true };
}
