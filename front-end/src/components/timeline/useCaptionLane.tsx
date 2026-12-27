import React, { useEffect, useState } from "react";
import { Captions, Combine, EyeOff, Pencil, Scissors, Sparkles } from "lucide-react";
import { Button, type MenuEntry } from "../ui";
import { api } from "../../lib/ipc";
import { captionCountsText, captionLeftOut, captionTrackMeta } from "../../lib/captionCounts";
import type { CaptionCueView, CaptionEdit, CaptionTrackView } from "../../lib/types";
import { useProjectStore } from "../../stores/projectStore";
import { HeaderRow, ResizeGrip, type TimelineView } from "./timelineShared";

/** A caption's words, each with whether it is the emphasis word. */
function emphasized(cue: CaptionCueView): [string, boolean][] {
  const words = cue.text.split(" ");
  if (words.length !== cue.wordIds.length) return [[cue.text, false]];
  return words.map((word, i) => [word, cue.wordIds[i] === cue.emphasis]);
}

/**
 * The caption track: the captioned transcript's cues, editable in place. Double-click to edit
 * text, drag to move, drag an edge to retime; with one selected, S splits it at the playhead,
 * Delete hides it.
 */
export function useCaptionLane({
  view,
  height,
  onResize,
  onError,
  onPicked,
  suppressClick,
  hint,
}: {
  view: TimelineView;
  height: number;
  onResize: (height: number | null) => void;
  onError: (message?: string) => void;
  onPicked: () => void;
  suppressClick: React.MutableRefObject<boolean>;
  hint: (action: "split" | "deleteSelection") => string;
}) {
  const openedProject = useProjectStore((s) => s.openedProject);
  const captionsVersion = useProjectStore((s) => s.captionsVersion);
  const bumpCaptions = useProjectStore((s) => s.bumpCaptions);
  const [track, setTrack] = useState<CaptionTrackView>({ cues: [] });
  const [selected, setSelected] = useState<number | null>(null);
  const [typing, setTyping] = useState<{ index: number; text: string } | null>(null);
  const [drag, setDrag] = useState<{ index: number; side: "start" | "end" | "move"; startX: number; deltaUs: number; pointerId: number } | null>(null);
  const { durationUs } = view;

  useEffect(() => {
    if (!openedProject) return;
    let active = true;
    void api
      .projectCaptionCues(openedProject.projectHandle)
      .then((next) => active && setTrack(next))
      .catch(() => active && setTrack({ cues: [] }));
    return () => {
      active = false;
    };
    // Cues change with the sequence, the transcript and the caption settings, not with every
    // edit (a layout slider makes many).
  }, [openedProject?.projectHandle, openedProject?.sequence, captionsVersion, JSON.stringify(openedProject?.captions ?? null)]);
  useEffect(() => setSelected(null), [openedProject?.projectHandle]);

  /** Changes `of`, a caption, in the transcript its words are from. */
  const edit = async (of: CaptionCueView, change: CaptionEdit) => {
    if (!openedProject) return false;
    try {
      const next = await api.transcriptCaptionEdit(openedProject.projectHandle, of.trackId, change);
      if (next.project) useProjectStore.getState().applyOpenedProject(next.project);
      setTrack(next);
      onError(undefined);
      bumpCaptions();
      return true;
    } catch (err) {
      onError(String(err));
      return false;
    }
  };
  const cue = selected !== null ? track.cues[selected] : undefined;
  /** The word of `of` at the playhead, or -1. */
  const wordAtPlayhead = (of: CaptionCueView) => {
    const now = view.nowUs();
    return now >= of.endUs ? -1 : of.wordStartsUs.filter((start) => start <= now).length - 1;
  };
  /** Where `of` splits at the playhead: the first word at or after it, not the first word. */
  const splitIndex = (of: CaptionCueView) => of.wordStartsUs.findIndex((start, i) => i > 0 && start >= view.nowUs());
  /** A new caption starts at the first word at or after the playhead. */
  const splitCue = (index = selected) => {
    const cue = index !== null ? track.cues[index] : undefined;
    if (!cue) return;
    const at = splitIndex(cue);
    if (at <= 0) {
      onError("Put the playhead between two words of the caption to split it.");
      return;
    }
    void edit(cue, { kind: "split", wordId: cue.wordIds[at] });
  };
  // Only into the caption before it from the same recording.
  const canMerge = (index: number | null) => index !== null && !!track.cues[index] && track.cues[index - 1]?.trackId === track.cues[index].trackId;
  const mergeable = canMerge(selected);
  const mergeCue = (index = selected) => {
    const cue = index !== null ? track.cues[index] : undefined;
    if (!cue || !canMerge(index)) return;
    void edit(cue, { kind: "merge", wordId: cue.wordIds[0] });
  };
  /** The word at the playhead becomes the caption's emphasis word, or stops being it. */
  const emphasizeWord = (index = selected) => {
    const cue = index !== null ? track.cues[index] : undefined;
    if (!cue) return;
    const word = wordAtPlayhead(cue);
    if (word < 0) {
      onError("Put the playhead on the word of the caption to draw in the accent.");
      return;
    }
    const wordId = cue.wordIds[word];
    void edit(cue, { kind: "emphasis", wordIds: [wordId], on: cue.emphasis !== wordId });
  };
  const hideCue = (index = selected) => {
    const cue = index !== null ? track.cues[index] : undefined;
    if (!cue) return;
    void edit(cue, { kind: "hide", wordIds: cue.wordIds, hidden: true });
    setSelected(null);
  };
  /** The right-click menu on caption `index` (UI-18): it is selected, and each entry is a button's or key's. */
  const menuFor = (index: number): { label: string; entries: MenuEntry[] } | null => {
    const item = track.cues[index];
    if (!item) return null;
    setSelected(index);
    onPicked();
    const word = wordAtPlayhead(item);
    const onWord = word >= 0 && view.nowUs() >= item.startUs;
    return {
      label: "Caption",
      entries: [
        { label: "Edit the text", icon: Pencil, onSelect: () => setTyping({ index, text: item.text }) },
        {
          label: "Split at playhead",
          icon: Scissors,
          hint: hint("split").replace(/^ \(|\)$/g, "") || undefined,
          disabled: !onWord || splitIndex(item) <= 0,
          disabledReason: "The playhead is not between two of its words",
          onSelect: () => splitCue(index),
        },
        {
          label: "Join to the one before",
          icon: Combine,
          disabled: !canMerge(index),
          disabledReason: "No caption before it from the same recording",
          onSelect: () => mergeCue(index),
        },
        {
          label: onWord && item.emphasis === item.wordIds[word] ? "Stop the emphasis" : "Emphasis on the word at playhead",
          icon: Sparkles,
          disabled: !onWord,
          disabledReason: "The playhead is not on one of its words",
          onSelect: () => emphasizeWord(index),
        },
        { kind: "separator" },
        {
          label: "Hide",
          icon: EyeOff,
          hint: hint("deleteSelection").replace(/^ \(|\)$/g, "") || undefined,
          danger: true,
          onSelect: () => hideCue(index),
        },
      ],
    };
  };
  const endDrag = () => {
    const current = drag;
    setDrag(null);
    if (!current || Math.abs(current.deltaUs) < 10_000) return;
    const moved = track.cues[current.index];
    if (!moved) return;
    const startUs = current.side === "end" ? moved.startUs : Math.max(0, moved.startUs + current.deltaUs);
    const endUs = current.side === "start" ? moved.endUs : moved.endUs + current.deltaUs;
    void edit(moved, { kind: "retime", wordIds: moved.wordIds, startUs, endUs });
  };
  const dragHandlers = (index: number, side: "start" | "end" | "move") => ({
    onPointerDown: (event: React.PointerEvent<HTMLElement>) => {
      if (event.button !== 0 || typing) return;
      event.stopPropagation();
      event.currentTarget.setPointerCapture(event.pointerId);
      setSelected(index);
      onPicked();
      setDrag({ index, side, startX: event.clientX, deltaUs: 0, pointerId: event.pointerId });
    },
    onPointerMove: (event: React.PointerEvent<HTMLElement>) => {
      if (!drag || drag.pointerId !== event.pointerId || view.pxPerUs <= 0) return;
      event.stopPropagation();
      const deltaUs = Math.round((event.clientX - drag.startX) / view.pxPerUs);
      if (deltaUs !== drag.deltaUs) setDrag({ ...drag, deltaUs });
    },
    onPointerUp: (event: React.PointerEvent<HTMLElement>) => {
      event.stopPropagation();
      suppressClick.current = true;
      endDrag();
    },
    onPointerCancel: () => setDrag(null),
  });

  const shown = !!track.trackId;
  const keyLinesOnly = openedProject?.captions?.keyLinesOnly;
  const leftOut = track.cues.filter((item) => captionLeftOut(item, keyLinesOnly)).length;
  const minOnScreenMs = openedProject?.captions?.minOnScreenMs ?? 0;
  const header = shown ? (
    <HeaderRow
      key="captions"
      height={height}
      tone="caption"
      icon={Captions}
      name="Captions"
      meta={openedProject?.captions?.enabled ? captionTrackMeta(track.cues.length - leftOut, track.counts, leftOut) : "Off in export"}
      title={captionCountsText(track.counts, minOnScreenMs) || undefined}
      grip={<ResizeGrip label="the captions track" height={height} onResize={onResize} />}
      actions={
        cue && (
          <>
            <Button size="sm" variant="ghost" onClick={() => splitCue()} title={`Split the caption at the playhead${hint("split")}`}>
              Split
            </Button>
            <Button size="sm" variant="ghost" onClick={() => mergeCue()} disabled={!mergeable} title="Join this caption to the one before it">
              Merge
            </Button>
            <Button
              size="sm"
              variant="ghost"
              onClick={() => emphasizeWord()}
              title="Draw the word at the playhead in the accent (the caption's emphasis word); again to stop"
            >
              Emphasis
            </Button>
            <Button
              size="sm"
              variant="ghost"
              onClick={() => hideCue()}
              className="text-danger-fg hover:bg-danger/15!"
              title={`Hide this caption (the sound stays)${hint("deleteSelection")}`}
            >
              Hide
            </Button>
          </>
        )
      }
    />
  ) : null;

  const lane = shown ? (
    <div key="captions" data-track-row="captions" className="relative rounded-md bg-studio-850/30" style={{ height }}>
      {durationUs > 0 &&
        track.cues.map((item, index) => {
          const isSelected = index === selected;
          const dragged = drag?.index === index ? drag : null;
          const startUs = dragged && dragged.side !== "end" ? item.startUs + dragged.deltaUs : item.startUs;
          const endUs = dragged && dragged.side !== "start" ? item.endUs + dragged.deltaUs : item.endUs;
          const editing = typing?.index === index;
          const off = captionLeftOut(item, keyLinesOnly);
          return (
            <div
              key={`${item.trackId}-${item.wordIds[0]}-${index}`}
              role="button"
              data-caption-index={index}
              aria-label={`Caption: ${item.text}`}
              aria-pressed={isSelected}
              className={`absolute top-1 bottom-1 rounded-control border overflow-hidden flex items-center px-2 cursor-grab ${
                isSelected
                  ? "bg-caption-fill border-accent-fg ring-2 ring-accent-hover/70 z-10"
                  : off
                    ? "bg-transparent border-dashed border-studio-700 opacity-50 hover:opacity-100"
                    : "bg-caption-fill/90 border-caption/60 hover:border-caption"
              } ${item.underGraphic ? "opacity-50 border-dashed" : ""}`}
              style={{
                left: view.pct(Math.max(0, startUs)),
                width: view.pct(Math.max(1, endUs - startUs)),
                minWidth: editing ? 160 : undefined,
              }}
              title={`${item.text}${off ? "\nNot shown in the video: key lines only is on. Emphasis on one of its words shows it." : ""}${item.key && keyLinesOnly && !item.emphasis ? "\nShown: a myth is said or answered here." : ""}${item.underGraphic ? "\nA graphic fills the frame over this caption, so it isn't shown there." : ""}${item.counts ? `\n${captionCountsText(item.counts, minOnScreenMs, true)}` : ""}\nDouble-click to edit the text, drag to move it, drag an edge to retime. With it selected: S splits at the playhead, Delete hides it.`}
              onClick={(event) => {
                event.stopPropagation();
                setSelected(index);
                onPicked();
              }}
              onDoubleClick={(event) => {
                event.stopPropagation();
                setTyping({ index, text: item.text });
              }}
              {...dragHandlers(index, "move")}
            >
              {editing ? (
                <input
                  autoFocus
                  aria-label="Caption text"
                  value={typing.text}
                  onChange={(e) => setTyping({ index, text: e.target.value })}
                  onPointerDown={(e) => e.stopPropagation()}
                  onKeyDown={(e) => {
                    if (e.key === "Enter") {
                      const text = typing.text.trim();
                      setTyping(null);
                      if (text && text !== item.text) void edit(item, { kind: "setText", wordIds: item.wordIds, text });
                    } else if (e.key === "Escape") {
                      setTyping(null);
                    }
                  }}
                  onBlur={() => setTyping(null)}
                  className="w-full bg-studio-950 text-meta text-white px-1.5 h-6 rounded-sm outline-hidden border border-caption"
                />
              ) : (
                <span className="text-meta text-studio-100 truncate pointer-events-none">
                  {emphasized(item).map(([word, on], i) => (
                    <React.Fragment key={i}>
                      {i > 0 && " "}
                      {on ? <strong className="text-accent-fg">{word}</strong> : word}
                    </React.Fragment>
                  ))}
                </span>
              )}
              {!editing &&
                (["start", "end"] as const).map((side) => (
                  <div
                    key={side}
                    role="separator"
                    aria-label={`Retime the caption ${side}`}
                    className={`absolute inset-y-0 w-1.5 cursor-ew-resize opacity-0 hover:opacity-100 hover:bg-caption/80 ${
                      side === "start" ? "left-0" : "right-0"
                    }`}
                    onClick={(event) => event.stopPropagation()}
                    {...dragHandlers(index, side)}
                  />
                ))}
            </div>
          );
        })}
    </div>
  ) : null;

  return {
    header,
    lane,
    /** A caption is selected: S and Delete act on it. */
    active: !!cue,
    splitCue: () => splitCue(),
    hideCue: () => hideCue(),
    menuFor,
    clear: () => setSelected(null),
  };
}
