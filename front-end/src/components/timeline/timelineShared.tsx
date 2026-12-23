import React, { useRef, useState } from "react";
import { cn } from "../ui";

/** Pointer distance, in pixels, inside which a dragged edge or clip snaps to a point. */
export const SNAP_PX = 8;
/** Pointer travel, in pixels, before a press on a clip becomes a drag. */
export const CLIP_DRAG_PX = 6;
/** Pointer travel, in pixels, before a Shift+drag on the ruler becomes a range selection. */
export const RANGE_DRAG_PX = 4;

export const MIN_TIMELINE_ZOOM = 1;
export const MAX_TIMELINE_ZOOM = 64;

/** Lane heights by kind of lane, remembered on this machine. */
const LANE_HEIGHT_KEY = "aeroedits.laneHeights.v3";
export const MIN_LANE_PX = 28;
export const MAX_LANE_PX = 240;
export const LANE_DEFAULTS = {
  "lane:zooms": 36,
  "lane:captions": 44,
} as const;
export type LaneKind = keyof typeof LANE_DEFAULTS;
/** The drop row for a new track, shown while something is dragged. */
export const NEW_TRACK_ROW_PX = 28;

/** A button on a track header. */
export const HDR_BUTTON =
  "h-7 w-7 shrink-0 inline-flex items-center justify-center rounded-control text-studio-400 hover:text-studio-100 hover:bg-studio-800 disabled:opacity-40 transition-colors";

/** The colour strip on a track header: what kind of track it is. */
export const TRACK_TONE = {
  video: "bg-video",
  audio: "bg-audio",
  caption: "bg-caption",
  zoom: "bg-zoom",
} as const;

function loadLaneHeights(): Record<string, number> {
  try {
    const stored = JSON.parse(window.localStorage.getItem(LANE_HEIGHT_KEY) ?? "null");
    if (stored && typeof stored === "object") return stored;
  } catch {
    // Storage can be unavailable; default heights still work.
  }
  return {};
}

/**
 * The heights the user gave rows by hand, remembered: a track's by its number ("V1"), a lane's by
 * its kind. A row without one fits by itself (`lib/laneFit.ts`).
 */
export function useLaneHeights() {
  const [heights, setHeights] = useState(loadLaneHeights);
  const save = (next: Record<string, number>) => {
    try {
      window.localStorage.setItem(LANE_HEIGHT_KEY, JSON.stringify(next));
    } catch {
      // Not remembering the height is harmless.
    }
    return next;
  };
  const height = (kind: LaneKind) => heights[kind] ?? LANE_DEFAULTS[kind];
  const byHand = (row: string): number | undefined => heights[row];
  const setHeight = (row: string, value: number | null) =>
    setHeights((current) => {
      const next = { ...current };
      if (value === null) delete next[row];
      else next[row] = Math.round(Math.max(MIN_LANE_PX, Math.min(MAX_LANE_PX, value)));
      return save(next);
    });
  /** Forgets the hand-given heights of `rows`. */
  const fitAll = (rows: string[]) => setHeights((current) => save(Object.fromEntries(Object.entries(current).filter(([row]) => !rows.includes(row)))));
  return { heights, height, byHand, setHeight, fitAll };
}

/** Between two rows of the timeline (`space-y-1`), and over the first and under the last (`py-1`). */
export const ROW_GAP_PX = 4;
export const LANES_PAD_PX = 4;

/** The grip under a lane header: drag to resize the row, double-click to let it fit by itself again. */
export const ResizeGrip: React.FC<{
  label: string;
  height: number;
  onResize: (height: number | null) => void;
}> = ({ label, height, onResize }) => {
  const drag = useRef<{ startY: number; startHeight: number } | null>(null);
  return (
    <div
      role="separator"
      aria-orientation="horizontal"
      aria-label={`Resize ${label}`}
      title="Drag to resize; double-click to let it fit by itself"
      className="absolute left-0 right-0 -bottom-1.5 h-3 z-10 cursor-ns-resize group flex items-center justify-center"
      onPointerDown={(event) => {
        if (event.button !== 0) return;
        event.preventDefault();
        event.currentTarget.setPointerCapture(event.pointerId);
        drag.current = { startY: event.clientY, startHeight: height };
      }}
      onPointerMove={(event) => {
        if (drag.current) onResize(drag.current.startHeight + event.clientY - drag.current.startY);
      }}
      onPointerUp={() => {
        drag.current = null;
      }}
      onPointerCancel={() => {
        drag.current = null;
      }}
      onDoubleClick={() => onResize(null)}
    >
      <span className="h-1 w-10 rounded-full bg-studio-700 group-hover:bg-accent-hover transition-colors" />
    </div>
  );
};

/**
 * One track header: a colour strip for the kind of track, an icon, the name (and a detail
 * line when the row is tall enough), and its buttons. It is exactly as tall as its lane.
 */
export const HeaderRow: React.FC<{
  height: number;
  tone: keyof typeof TRACK_TONE;
  icon: React.ComponentType<{ className?: string }>;
  name: React.ReactNode;
  meta?: React.ReactNode;
  title?: string;
  grip?: React.ReactNode;
  actions?: React.ReactNode;
  dim?: boolean;
  selected?: boolean;
}> = ({ height, tone, icon: Icon, name, meta, title, grip, actions, dim, selected }) => (
  <div
    className={cn(
      "group/header relative flex items-center gap-2 pl-3 pr-1.5 border-b border-studio-800/60 hover:bg-studio-850/60",
      selected && "bg-studio-850/60",
    )}
    style={{ height }}
    title={title}
  >
    <span className={cn("absolute left-0 top-1.5 bottom-1.5 w-[3px] rounded-r", TRACK_TONE[tone])} aria-hidden />
    {grip}
    <Icon className={cn("w-4 h-4 shrink-0", dim ? "text-studio-600" : "text-studio-400")} aria-hidden />
    <div className={cn("min-w-0 flex-1", height >= 40 && "leading-tight")}>
      <div className={cn("text-label font-medium truncate", dim ? "text-studio-500" : "text-studio-100")}>{name}</div>
      {/* A low row has room for the name only. */}
      {meta && height >= 40 && <div className="text-meta text-studio-500 truncate">{meta}</div>}
    </div>
    {actions && <div className="flex items-center gap-0.5 shrink-0">{actions}</div>}
  </div>
);

/** How tall a folded helper lane is: a strip that still shows where its items are. */
export const FOLDED_LANE_PX = 14;
const FOLD_OPEN_MS = 120;
const FOLD_CLOSE_MS = 350;

/**
 * Which helper lane (captions, zooms, layouts, sound effects) is open. The others fold to a thin
 * strip; hovering a strip's header or lane opens it, leaving folds it again after a moment.
 */
export function useLaneFold() {
  const [open, setOpen] = useState<string | null>(null);
  const timer = useRef<number | undefined>(undefined);
  const later = (next: string | null, ms: number) => {
    window.clearTimeout(timer.current);
    timer.current = window.setTimeout(() => setOpen(next), ms);
  };
  return {
    open,
    enter: (id: string) => (open === id ? window.clearTimeout(timer.current) : later(id, FOLD_OPEN_MS)),
    leave: () => later(null, FOLD_CLOSE_MS),
  };
}
export type LaneFold = ReturnType<typeof useLaneFold>;

/**
 * A helper lane's header or lane, folded to a strip unless open. Folded, its content is squeezed
 * to the strip with words hidden, so the strip still shows where its items sit; the header
 * strip shows the name small.
 */
export const FoldRow: React.FC<{
  id: string;
  fold: LaneFold;
  height: number;
  label?: string;
  tone?: keyof typeof TRACK_TONE;
  children: React.ReactNode;
}> = ({ id, fold, height, label, tone, children }) => {
  if (!children) return null;
  const folded = fold.open !== id;
  return (
    <div
      className={cn("relative transition-[height] duration-150 ease-out", folded && "overflow-hidden")}
      style={{ height: folded ? FOLDED_LANE_PX : height }}
      onPointerEnter={() => fold.enter(id)}
      onPointerLeave={fold.leave}
      onFocus={() => fold.enter(id)}
    >
      <div
        className={cn("origin-top transition-transform duration-150 ease-out", folded && "lane-folded pointer-events-none")}
        style={{ transform: folded ? `scaleY(${FOLDED_LANE_PX / height})` : undefined }}
        aria-hidden={folded || undefined}
      >
        {children}
      </div>
      {folded && label && (
        <div className="absolute inset-0 flex items-center gap-2 pl-3 text-[10px] font-medium uppercase tracking-wide text-studio-400 bg-studio-900">
          <span className={cn("absolute left-0 top-0.5 bottom-0.5 w-[3px] rounded-r", tone && TRACK_TONE[tone])} aria-hidden />
          {label}
        </div>
      )}
    </div>
  );
};

/** What the timeline's lanes need to place things: the scale, and the pointer in time. */
export interface TimelineView {
  durationUs: number;
  pxPerUs: number;
  /** The playhead now. Read it in handlers: the timeline does not re-render as it moves. */
  nowUs: () => number;
  /** Percent of the lane for a time. */
  pct: (us: number) => string;
  clientXToUs: (clientX: number) => number;
  /** How far, in time, the snap distance is at this zoom. */
  snapUs: () => number;
  seekToUs: (us: number) => void;
}

/** A divider between groups of toolbar controls. */
export const ToolbarDivider: React.FC = () => <span className="mx-1 h-5 w-px shrink-0 bg-studio-800" aria-hidden />;
