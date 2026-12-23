import type { SeqTrack } from "./types";

/// Timeline rows that fit the height by themselves (UI-31): every track shows without scrolling,
/// down to a height that can still be read and clicked; below that the timeline scrolls.

/** What a row holds, by how much room it needs. */
export type RowKind = "main" | "extra" | "empty";

const SHARE: Record<RowKind, number> = { main: 3, extra: 1.5, empty: 0 };
/** As high as a row gets by itself. */
const MOST: Record<RowKind, number> = { main: 96, extra: 60, empty: 28 };

export interface FitRow {
  id: string;
  kind: RowKind;
  /** The height the user gave it, which it keeps. */
  hand?: number;
}

/** Picture and voice are the main rows; graphics, effects and music need less; empty rows least. */
export function rowKind(track: Pick<SeqTrack, "kind" | "role" | "clips">, roles: (string | undefined)[], bottomPicture: boolean): RowKind {
  if (track.clips.length === 0) return "empty";
  const role = track.role ?? roles.find(Boolean);
  if (track.kind === "audio") return role === "music" || role === "effects" || role === "background" ? "extra" : "main";
  return bottomPicture || role === "screen" || role === "webcam" ? "main" : "extra";
}

/** Each row's height in `room` pixels (gaps already taken off), none under `least`. */
export function fitRows(rows: FitRow[], room: number, least: number): Map<string, number> {
  const heights = new Map<string, number>();
  for (const row of rows) heights.set(row.id, row.hand ?? least);
  let open = rows.filter((r) => r.hand === undefined && SHARE[r.kind] > 0);
  let left = room - [...heights.values()].reduce((sum, h) => sum + h, 0);
  while (left >= 1 && open.length > 0) {
    const shares = open.reduce((sum, r) => sum + SHARE[r.kind], 0);
    const each = left / shares;
    const next: FitRow[] = [];
    for (const row of open) {
      const was = heights.get(row.id)!;
      const now = Math.min(MOST[row.kind], was + each * SHARE[row.kind]);
      heights.set(row.id, now);
      left -= now - was;
      if (now < MOST[row.kind]) next.push(row);
    }
    // Nobody reached the most: the room is given out.
    if (next.length === open.length) break;
    open = next;
  }
  for (const [id, height] of heights) heights.set(id, Math.floor(height));
  return heights;
}
