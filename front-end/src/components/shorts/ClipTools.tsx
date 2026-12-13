import React, { useState } from "react";
import { Crosshair, Layers, Repeat, RotateCcw, ScanSearch } from "lucide-react";
import { api } from "../../lib/ipc";
import { useProjectStore } from "../../stores/projectStore";
import { runShorts, selectShort } from "../../stores/shortsStore";
import { Button, SliderField } from "../ui";
import { InspectorSection } from "../inspector/InspectorSection";
import type { ScreenFraming, Short, StackPart } from "../../lib/types";

/** A clip or one of its pieces (from 1), as a select's value. */
interface Part {
  clip: Short;
  piece?: number;
  label: string;
  lengthUs: number;
}

const keyOf = (p: { clip: Short; piece?: number }) => `${p.clip.id}#${p.piece ?? 0}`;

/** What can be stacked: a clip of one stretch whole, a gathered clip piece by piece. */
export function stackParts(clips: Short[]): Part[] {
  return clips.flatMap((clip): Part[] => {
    const pieces = clip.pieces ?? [];
    if (pieces.length > 1)
      return pieces.map((p, i) => ({
        clip,
        piece: i + 1,
        label: `${clip.title}, piece ${i + 1}`,
        lengthUs: p.sourceEndUs - p.sourceStartUs,
      }));
    if (clip.editedStartUs === undefined || clip.editedEndUs === undefined) return [];
    return [{ clip, label: clip.title, lengthUs: clip.lengthUs ?? clip.editedEndUs - clip.editedStartUs }];
  });
}

/** The framing a clip shows now: the first of its screen pictures framed by hand. */
export function framingOf(clip: Short): ScreenFraming | undefined {
  return Object.values(clip.layout.screenClips ?? {})[0];
}

const seconds = (us: number) => `${(us / 1e6).toFixed(1)} s`;

/** Whole clip, or one of its pieces (from 1). */
const PieceSelect: React.FC<{ clip: Short; value: number; onChange: (piece: number) => void; label: string }> = ({ clip, value, onChange, label }) => {
  const count = clip.pieces?.length ?? 0;
  if (count < 2) return null;
  return (
    <label className="grid grid-cols-[minmax(0,7rem)_minmax(0,1fr)] items-center gap-2">
      <span className="text-label text-studio-400">Where</span>
      <select aria-label={label} value={value} onChange={(e) => onChange(Number(e.target.value))} className="ui-field h-control-sm! text-meta! px-2! min-w-0">
        <option value={0}>Whole clip</option>
        {Array.from({ length: count }, (_, i) => (
          <option key={i} value={i + 1}>
            Piece {i + 1}
          </option>
        ))}
      </select>
    </label>
  );
};

/**
 * A clip's gameplay tools (GAM-1): framing its screen by hand (keep a HUD out of 9:16), a slow
 * replay of its end, and a new clip of it stacked with another, as sections of its Look panel.
 * Each change is one undo step.
 */
export const ClipTools: React.FC<{ clip: Short; clips: Short[]; disabled: boolean }> = ({ clip, clips, disabled }) => {
  const framed = framingOf(clip);
  const [framePiece, setFramePiece] = useState(0);
  const [focusX, setFocusX] = useState(framed?.focusX ?? 0.5);
  const [focusY, setFocusY] = useState(framed?.focusY ?? 0.5);
  const [zoom, setZoom] = useState(framed?.zoom ?? 1);
  const [replayPiece, setReplayPiece] = useState(0);
  const [replayS, setReplayS] = useState(3);
  const [speed, setSpeed] = useState(0.5);

  const parts = stackParts(clips);
  const mine = parts.filter((p) => p.clip.id === clip.id);
  const [topKey, setTopKey] = useState(() => (mine[0] ? keyOf(mine[0]) : ""));
  const top = parts.find((p) => keyOf(p) === topKey) ?? mine[0];
  const others = parts.filter((p) => !top || keyOf(p) !== keyOf(top));
  const [bottomKey, setBottomKey] = useState("");
  const bottom = others.find((p) => keyOf(p) === bottomKey) ?? others.find((p) => p.clip.id !== clip.id) ?? others[0];
  const [topAt, setTopAt] = useState(0);
  const [bottomAt, setBottomAt] = useState(0);

  const piece = (n: number) => (n > 0 ? n : null);
  const frame = (framing: ScreenFraming | null) =>
    void runShorts(framing ? "Framing the clip" : "Resetting the framing", (p) =>
      api.projectClipFrame(p.projectHandle, p.revision, clip.id, piece(framePiece), framing),
    );
  const reset = () => {
    setFocusX(0.5);
    setFocusY(0.5);
    setZoom(1);
    frame(null);
  };
  const replay = () =>
    void runShorts("Adding a slow replay", (p) => api.projectClipReplay(p.projectHandle, p.revision, clip.id, piece(replayPiece), replayS, speed));
  const stack = async () => {
    if (!top || !bottom) return;
    const half = (part: Part, atS: number): StackPart => ({ clip: part.clip.id, piece: part.piece, alignUs: Math.round(atS * 1e6) });
    const before = new Set(clips.map((c) => c.id));
    const title = `${top.clip.title} + ${bottom.clip.title}`.slice(0, 60);
    await runShorts("Stacking two clips", (p) => api.projectClipStack(p.projectHandle, p.revision, title, half(top, topAt), half(bottom, bottomAt)));
    const made = useProjectStore.getState().openedProject?.shorts?.find((s) => !before.has(s.id));
    if (made) selectShort(made.id);
  };

  const pct = (v: number) => `${Math.round(v * 100)}%`;
  const partOption = (p: Part) => (
    <option key={keyOf(p)} value={keyOf(p)}>
      {p.label} ({seconds(p.lengthUs)})
    </option>
  );
  const select = "ui-field h-control-sm! text-meta! px-2! min-w-0";
  const row = "grid grid-cols-[minmax(0,7rem)_minmax(0,1fr)] items-center gap-2";

  return (
    <>
      <InspectorSection id="clip-framing" title="Framing" icon={Crosshair} help="Frame this clip's screen by hand, to keep a game's HUD out of 9:16. It replaces the zoom and pan above for this clip.">
        <p className="text-meta text-studio-500">{framed ? `Now: ${pct(framed.focusX)} across, ${pct(framed.focusY)} down, ${framed.zoom.toFixed(1)}x.` : "Now: the clip's own zoom and pan."}</p>
        <PieceSelect clip={clip} value={framePiece} onChange={setFramePiece} label="Frame which part" />
        <SliderField label="Across" value={focusX} min={0} max={1} step={0.05} onChange={setFocusX} format={pct} parse={(t) => parseFloat(t) / 100} help="The point to centre on, left (0%) to right (100%)" />
        <SliderField label="Down" value={focusY} min={0} max={1} step={0.05} onChange={setFocusY} format={pct} parse={(t) => parseFloat(t) / 100} help="The point to centre on, top (0%) to bottom (100%)" />
        <SliderField label="Zoom" value={zoom} min={1} max={3} step={0.1} unit="x" onChange={setZoom} format={(v) => v.toFixed(1)} />
        <div className="flex gap-1.5">
          <Button size="sm" variant="secondary" icon={ScanSearch} disabled={disabled} onClick={() => frame({ focusX, focusY, zoom })} className="flex-1">
            Apply framing
          </Button>
          <Button size="sm" variant="ghost" icon={RotateCcw} disabled={disabled || !framed} onClick={reset} title="Back to the clip's own zoom and pan">
            Reset
          </Button>
        </div>
      </InspectorSection>
      <InspectorSection id="clip-replay" title="Slow replay" icon={Repeat}>
        <PieceSelect clip={clip} value={replayPiece} onChange={setReplayPiece} label="Replay which part" />
        <SliderField label="Replay" value={replayS} min={0.5} max={10} step={0.5} unit="s" onChange={setReplayS} help="How much of the end plays again" />
        <SliderField label="Speed" value={speed} min={0.25} max={1} step={0.05} unit="x" onChange={setSpeed} format={(v) => v.toFixed(2)} />
        <p className="text-meta text-studio-500">The end plays again right after, slower and with no sound. The clip gets longer.</p>
        <Button size="sm" variant="secondary" icon={Repeat} disabled={disabled} onClick={replay} className="w-full">
          Add slow replay
        </Button>
      </InspectorSection>
      <InspectorSection id="clip-stack" title="Stack with…" icon={Layers}>
        {!top || !bottom ? (
          <p className="text-meta text-studio-500">Make another clip first. A stack plays two clips at once, one above the other.</p>
        ) : (
          <>
            {mine.length > 1 && (
              <label className={row}>
                <span className="text-label text-studio-400">Top</span>
                <select aria-label="Top half" value={keyOf(top)} onChange={(e) => setTopKey(e.target.value)} className={select}>
                  {mine.map(partOption)}
                </select>
              </label>
            )}
            <label className={row}>
              <span className="text-label text-studio-400">Bottom</span>
              <select aria-label="Bottom half" value={keyOf(bottom)} onChange={(e) => setBottomKey(e.target.value)} className={select}>
                {others.map(partOption)}
              </select>
            </label>
            <SliderField label="Top at" value={topAt} min={0} max={Math.max(0, top.lengthUs / 1e6)} step={0.1} unit="s" onChange={setTopAt} help="A moment in each half, seconds from its start: the two play at the same time" />
            <SliderField label="Bottom at" value={bottomAt} min={0} max={Math.max(0, bottom.lengthUs / 1e6)} step={0.1} unit="s" onChange={setBottomAt} />
            <p className="text-meta text-studio-500">Makes a new clip: the two play together, lined up on these moments, with the top one's sound.</p>
            <Button size="sm" variant="secondary" icon={Layers} disabled={disabled} onClick={() => void stack()} className="w-full">
              Make stacked clip
            </Button>
          </>
        )}
      </InspectorSection>
    </>
  );
};
