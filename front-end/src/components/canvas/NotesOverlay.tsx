import React, { useEffect, useRef, useState } from "react";
import { Circle, Eraser, MessageSquarePlus, Square } from "lucide-react";
import { useProjectStore } from "../../stores/projectStore";
import { useNotesStore } from "../../stores/notesStore";
import { seekPlayback } from "../../lib/playbackControl";
import { formatTime } from "../../lib/format";
import type { NoteMark } from "../../lib/types";
import { Button, IconButton, Segmented, cn } from "../ui";
import { useFittedCanvas } from "./fittedCanvas";

/** How near the playhead is to a note's moment for its mark to show. */
const NEAR_US = 250_000;
/** A drag shorter than this, in pixels, is a click. */
const MIN_DRAG = 6;

/// The Note button in the bar under the preview: a note at the playhead.
export const NoteTool: React.FC = () => {
  const drafting = useNotesStore((s) => !!s.draft);
  const start = useNotesStore((s) => s.start);
  return (
    <button
      type="button"
      title="Pause and write a note for the agent at this moment"
      aria-pressed={drafting}
      disabled={drafting}
      onClick={() => void start()}
      className={cn(
        "flex items-center gap-1 h-7 px-1.5 rounded-control text-meta transition-colors",
        drafting ? "bg-accent text-white" : "text-studio-400 hover:text-studio-100 hover:bg-studio-800",
      )}
    >
      <MessageSquarePlus className="w-3.5 h-3.5" />
      <span>Note</span>
    </button>
  );
};

/// The note being written, between the preview and its bar, so it covers none of the picture.
export const NoteForm: React.FC = () => {
  const draft = useNotesStore((s) => s.draft);
  const error = useNotesStore((s) => s.error);
  const { change, cancel, save, clearError } = useNotesStore.getState();
  const away = useProjectStore((s) => !!draft && Math.abs(s.currentTimeUs - draft.atUs) > NEAR_US);
  if (!draft) {
    return error ? (
      <button type="button" role="alert" title="Hide this" onClick={clearError} className="shrink-0 px-3 py-2 text-left text-label text-danger-fg border-t border-studio-800">
        {error}
      </button>
    ) : null;
  }
  return (
    <form
      aria-label="New note"
      className="shrink-0 px-3 py-2 space-y-2 border-t border-studio-800 bg-studio-900"
      onSubmit={(e) => {
        e.preventDefault();
        void save();
      }}
      onKeyDown={(e) => {
        if (e.key !== "Escape") return;
        e.stopPropagation();
        cancel();
      }}
    >
      <div className="flex flex-wrap items-center gap-2">
        <span className="font-mono text-meta tabular-nums text-studio-200">Note at {formatTime(draft.atUs)}</span>
        <Segmented
          size="sm"
          label="Mark shape"
          value={draft.shape}
          onChange={(shape) => change({ shape, mark: draft.mark && { ...draft.mark, shape } })}
          options={[
            { value: "circle", label: <Circle className="w-3.5 h-3.5" aria-label="Circle" />, title: "Circle" },
            { value: "box", label: <Square className="w-3.5 h-3.5" aria-label="Box" />, title: "Box" },
          ]}
        />
        {draft.mark && <IconButton icon={Eraser} size="sm" label="Remove the mark" onClick={() => change({ mark: null })} />}
        {away ? (
          <button type="button" className="text-meta text-accent-fg hover:underline" onClick={() => seekPlayback(draft.atUs)}>
            Back to its moment
          </button>
        ) : (
          <span className="text-meta text-studio-500">{draft.mark ? "Drag again to redraw it" : "Drag on the picture to mark a spot (optional)"}</span>
        )}
      </div>
      <div className="flex items-end gap-2">
        <textarea
          // A note started again at another moment takes the keys again.
          key={draft.atUs}
          autoFocus
          rows={2}
          maxLength={1000}
          aria-label="What the agent should do here"
          placeholder="What should the agent do here?"
          value={draft.text}
          onChange={(e) => change({ text: e.target.value })}
          onKeyDown={(e) => {
            if (e.key !== "Enter" || e.shiftKey || e.nativeEvent.isComposing) return;
            e.preventDefault();
            void save();
          }}
          className="flex-1 min-w-0 resize-none px-2 py-1 rounded-control bg-studio-850 border border-studio-700 text-label text-studio-100 placeholder:text-studio-500"
        />
        <Button size="sm" variant="ghost" onClick={cancel}>
          Cancel
        </Button>
        <Button size="sm" variant="primary" type="submit" disabled={!draft.text.trim()}>
          Save
        </Button>
      </div>
      {error && <p role="alert" className="text-label text-danger-fg">{error}</p>}
    </form>
  );
};

/// Notes on the preview: while one is written, a drag draws its circle or box; while paused, the
/// open notes of this moment show where they point. `aspect` is the canvas shape.
export const NotesOverlay: React.FC<{ aspect: number }> = ({ aspect }) => {
  const ref = useRef<HTMLDivElement | null>(null);
  const canvas = useFittedCanvas(ref, aspect);
  const notes = useNotesStore((s) => s.notes);
  const draft = useNotesStore((s) => s.draft);
  const change = useNotesStore((s) => s.change);
  const currentTimeUs = useProjectStore((s) => s.currentTimeUs);
  const isPlaying = useProjectStore((s) => s.isPlaying);
  const [drag, setDrag] = useState<{ x0: number; y0: number; x1: number; y1: number } | null>(null);
  const near = (us: number | null) => us !== null && !isPlaying && Math.abs(us - currentTimeUs) <= NEAR_US;
  const drawing = !!draft && near(draft.atUs);
  useEffect(() => {
    if (!drawing) setDrag(null);
  }, [drawing]);

  /** The pointer in shares of the canvas, kept inside it. */
  const at = (event: React.PointerEvent) => {
    const box = event.currentTarget.getBoundingClientRect();
    const share = (v: number) => Math.min(Math.max(v, 0), 1);
    return { x: share((event.clientX - box.left) / box.width), y: share((event.clientY - box.top) / box.height) };
  };
  const dragged: NoteMark | null = drag &&
    draft && {
      shape: draft.shape,
      x: Math.min(drag.x0, drag.x1),
      y: Math.min(drag.y0, drag.y1),
      w: Math.abs(drag.x1 - drag.x0),
      h: Math.abs(drag.y1 - drag.y0),
    };
  const finish = () => {
    if (dragged && dragged.w * canvas.w >= MIN_DRAG && dragged.h * canvas.h >= MIN_DRAG) change({ mark: dragged });
    setDrag(null);
  };
  const drawn = dragged ?? draft?.mark;
  const here = draft ? [] : notes.filter((n) => !n.closed && near(n.editedUs));
  const plain = here.filter((n) => !n.mark);

  return (
    <div ref={ref} className="absolute inset-0">
      <div className="absolute" style={{ left: canvas.x, top: canvas.y, width: canvas.w, height: canvas.h }}>
        {here.map((n) => n.mark && <MarkShape key={n.id} mark={n.mark} label={n.text} />)}
        {plain.length > 0 && (
          <div className="absolute left-2 top-2 max-w-[70%] space-y-1">
            {plain.map((n) => (
              <NoteLabel key={n.id}>{n.text}</NoteLabel>
            ))}
          </div>
        )}
        {drawing && drawn && <MarkShape mark={drawn} />}
        {drawing && (
          <div
            data-note-drawing
            className="absolute inset-0 pointer-events-auto cursor-crosshair touch-none"
            onPointerDown={(e) => {
              // The words keep the keys.
              e.preventDefault();
              e.currentTarget.setPointerCapture(e.pointerId);
              const p = at(e);
              setDrag({ x0: p.x, y0: p.y, x1: p.x, y1: p.y });
            }}
            onPointerMove={(e) => {
              if (!drag) return;
              const p = at(e);
              setDrag({ ...drag, x1: p.x, y1: p.y });
            }}
            onPointerUp={finish}
            onPointerCancel={() => setDrag(null)}
          />
        )}
      </div>
    </div>
  );
};

const NoteLabel: React.FC<{ children: React.ReactNode }> = ({ children }) => (
  <p className="w-fit max-w-full truncate rounded-sm bg-black/75 px-1.5 py-0.5 text-meta text-white">{children}</p>
);

/** A circle or box on the canvas, with the note's words by it: under it, or over it near the bottom. */
const MarkShape: React.FC<{ mark: NoteMark; label?: string }> = ({ mark, label }) => {
  const pct = (v: number) => `${v * 100}%`;
  const above = mark.y + mark.h > 0.88;
  // From the side with more room, so the words stay on the picture.
  const right = mark.x + mark.w / 2 > 0.5;
  return (
    <>
      <div
        className={cn(
          "absolute border-[3px] border-suggest shadow-[0_0_0_1px_rgba(0,0,0,0.6),inset_0_0_0_1px_rgba(0,0,0,0.6)]",
          mark.shape === "circle" ? "rounded-[50%]" : "rounded-xs",
        )}
        style={{ left: pct(mark.x), top: pct(mark.y), width: pct(mark.w), height: pct(mark.h) }}
      />
      {label && (
        <div
          className={cn("absolute flex max-w-[60%]", right && "justify-end")}
          style={{
            ...(right ? { right: pct(1 - mark.x - mark.w) } : { left: pct(mark.x) }),
            ...(above ? { bottom: `calc(${pct(1 - Math.max(mark.y, 0.08))} + 4px)` } : { top: `calc(${pct(mark.y + mark.h)} + 4px)` }),
          }}
        >
          <NoteLabel>{label}</NoteLabel>
        </div>
      )}
    </>
  );
};
