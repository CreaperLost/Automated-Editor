import React, { useEffect, useRef, useState } from "react";
import { AlertTriangle, Gauge, Pause, Play } from "lucide-react";
import { useProjectStore } from "../../stores/projectStore";
import { PREVIEW_FPS, PREVIEW_RESOLUTIONS, usePreviewQualityStore } from "../../stores/previewQualityStore";
import { formatBinding, useHotkeyStore } from "../../stores/hotkeyStore";
import { PLAYBACK_SPEEDS, seekPlayback, setPlaybackSpeed, togglePlayback } from "../../lib/playbackControl";
import { formatTimeUs } from "../../hooks/useTimeline";
import { Popover, Segmented, cn } from "../ui";
import { FillButton } from "./fillWindow";
import { atFraction, scrubKey } from "./scrub";

/** A bar button that shows its current choice ("1x", "720p"). */
const choiceClass = (open: boolean, className?: string) =>
  cn(
    "h-7 shrink-0 rounded-control border px-1.5 font-mono text-meta tabular-nums transition-colors",
    open ? "border-accent/40 bg-accent/20 text-accent-fg" : "border-transparent text-studio-300 hover:bg-studio-800 hover:text-studio-100",
    className,
  );

/// Playback speed, one click away.
const SpeedButton: React.FC = () => {
  const speed = useProjectStore((s) => s.playbackSpeed);
  return (
    <Popover
      label="Playback speed"
      width={236}
      trigger={({ open, toggle, ref }) => (
        <button
          ref={ref}
          type="button"
          aria-label={`Playback speed: ${speed}x`}
          aria-expanded={open}
          title="Playback speed. L plays; L again plays at 2x; K stops."
          onClick={toggle}
          className={choiceClass(open)}
        >
          {speed}x
        </button>
      )}
    >
      {(close) => (
        <Segmented<number>
          label="Playback speed"
          size="sm"
          className="w-full [&>button]:flex-1"
          value={speed}
          onChange={(value) => {
            close();
            void setPlaybackSpeed(value);
          }}
          options={PLAYBACK_SPEEDS.map((value) => ({ value, label: `${value}x` }))}
        />
      )}
    </Popover>
  );
};

/// Preview resolution and frame rate behind one button that shows the resolution, with the rate
/// actually drawn and what the recorder noted.
export const PreviewQualityControls: React.FC<{ notes?: string[] }> = ({ notes = [] }) => {
  const quality = usePreviewQualityStore((s) => s.quality);
  const measuredFps = usePreviewQualityStore((s) => s.measuredFps);
  const error = usePreviewQualityStore((s) => s.error);
  const init = usePreviewQualityStore((s) => s.init);
  const setQuality = usePreviewQualityStore((s) => s.setQuality);
  const isPlaying = useProjectStore((s) => s.isPlaying);

  useEffect(() => {
    void init();
  }, [init]);

  if (!quality) return null;
  const resolution = PREVIEW_RESOLUTIONS.find((r) => r.value === quality.resolution)?.label ?? `${quality.resolution}p`;
  const noted = notes.length > 0 ? `, ${notes.length} recorder ${notes.length === 1 ? "note" : "notes"}` : "";
  return (
    <Popover
      label="Preview quality"
      width={320}
      trigger={({ open, toggle, ref }) => (
        <button
          ref={ref}
          type="button"
          aria-label={`Preview quality: ${resolution}${noted}`}
          aria-expanded={open}
          title={error ?? "Preview quality. The export is not affected."}
          onClick={toggle}
          className={cn(choiceClass(open), "inline-flex items-center gap-1", error && "text-danger-fg")}
        >
          {resolution}
          {(notes.length > 0 || error) && <AlertTriangle className={cn("w-3.5 h-3.5", error ? "text-danger-fg" : "text-suggest-fg")} aria-hidden />}
        </button>
      )}
    >
      <div className="space-y-2.5">
        <p className="text-label font-semibold text-studio-100">
          Preview quality <span className="ml-1 font-normal text-meta text-studio-400">the export is not affected</span>
        </p>
        <div className="space-y-1">
          <p className="text-meta text-studio-400">Size</p>
          <Segmented<number>
            label="Preview resolution"
            size="sm"
            className="w-full [&>button]:flex-1"
            value={quality.resolution}
            onChange={(value) => setQuality({ resolution: value })}
            options={PREVIEW_RESOLUTIONS}
          />
        </div>
        <div className="space-y-1">
          <p className="text-meta text-studio-400">Frames a second</p>
          <Segmented<number>
            label="Preview frame rate"
            size="sm"
            className="w-full [&>button]:flex-1"
            value={quality.fps}
            onChange={(value) => setQuality({ fps: value })}
            options={PREVIEW_FPS.map((o) => ({ value: o.value, label: o.value === 0 ? "Source" : String(o.value) }))}
          />
        </div>
        <p className="flex items-center gap-1.5 text-meta text-studio-400">
          <Gauge className="w-3.5 h-3.5 shrink-0" aria-hidden />
          {isPlaying && measuredFps !== null ? `Drawing ${measuredFps} frames a second` : "Play to see the rate it draws"}
        </p>
        {error && <p className="text-meta text-danger-fg">{error}</p>}
        {notes.map((note) => (
          <p key={note} className="flex items-start gap-1.5 text-meta text-suggest-fg">
            <AlertTriangle className="mt-0.5 w-3.5 h-3.5 shrink-0" aria-hidden />
            {note}
          </p>
        ))}
      </div>
    </Popover>
  );
};

/** The playhead's time; only this re-renders as it moves. */
const PlayheadTime: React.FC = () => {
  const currentTimeUs = useProjectStore((s) => s.currentTimeUs);
  return <span className="font-semibold text-studio-100">{formatTimeUs(currentTimeUs)}</span>;
};

/// The line over the bar: drag or click it to go anywhere in the video, without the timeline.
const ScrubLine: React.FC = () => {
  const durationUs = useProjectStore((s) => s.durationUs);
  const currentTimeUs = useProjectStore((s) => s.currentTimeUs);
  const startKey = useHotkeyStore((s) => s.bindings.goToStart[0]);
  const ref = useRef<HTMLDivElement>(null);
  // Where it is dragged to; the preview is asked for one picture a frame at most.
  const [held, setHeld] = useState<number | null>(null);
  const wanted = useRef<number | null>(null);
  const frame = useRef(0);
  useEffect(() => () => cancelAnimationFrame(frame.current), []);

  const go = (clientX: number) => {
    const box = ref.current?.getBoundingClientRect();
    if (!box) return;
    const at = atFraction((clientX - box.left) / box.width, durationUs);
    setHeld(at);
    wanted.current = at;
    if (!frame.current) {
      frame.current = requestAnimationFrame(() => {
        frame.current = 0;
        if (wanted.current !== null) seekPlayback(wanted.current);
      });
    }
  };
  const stop = () => setHeld(null);
  const at = held ?? currentTimeUs;
  const share = durationUs > 0 ? Math.min(1, Math.max(0, at / durationUs)) * 100 : 0;
  return (
    <div
      ref={ref}
      role="slider"
      tabIndex={durationUs > 0 ? 0 : -1}
      aria-label="Place in the video"
      aria-valuemin={0}
      aria-valuemax={durationUs}
      aria-valuenow={Math.round(at)}
      aria-valuetext={formatTimeUs(at)}
      aria-disabled={durationUs === 0}
      title={`Drag to go anywhere${startKey ? `; ${formatBinding(startKey)} goes to the start` : ""}`}
      onPointerDown={(event) => {
        if (event.button !== 0 || durationUs === 0) return;
        event.currentTarget.setPointerCapture(event.pointerId);
        go(event.clientX);
      }}
      onPointerMove={(event) => held !== null && go(event.clientX)}
      onPointerUp={stop}
      onPointerCancel={stop}
      onLostPointerCapture={stop}
      onKeyDown={(event) => {
        const next = scrubKey(event.key, currentTimeUs, durationUs);
        if (next === null || event.ctrlKey || event.metaKey || event.altKey) return;
        event.preventDefault();
        event.stopPropagation();
        seekPlayback(next);
      }}
      className="group shrink-0 h-3 flex items-center cursor-pointer touch-none focus-visible:outline-none"
    >
      <div className="relative w-full h-1 bg-studio-700">
        <div className="absolute inset-y-0 left-0 bg-accent" style={{ width: `${share}%` }} />
        <div
          className="absolute top-1/2 h-3 w-3 -translate-y-1/2 rounded-full bg-accent-hover group-focus-visible:ring-2 group-focus-visible:ring-accent-fg"
          style={{ left: `calc(${share}% - ${(share / 100) * 12}px)` }}
        />
      </div>
    </div>
  );
};

/// The bar under a preview (UI-20, version C): a line to drag through the video, then play and
/// where the playhead is; on the right a note, the effects, the speed and the preview's quality.
/// Used for the video and for shorts alike.
export const PreviewBar: React.FC<{
  /** Recorder notes worth a look, inside the quality button. */
  notes?: string[];
  /** Tools for the picture (a note, the screen effects), before the speed. */
  tools?: React.ReactNode;
}> = ({ notes = [], tools }) => {
  const project = useProjectStore((s) => s.openedProject);
  const durationUs = useProjectStore((s) => s.durationUs);
  const isPlaying = useProjectStore((s) => s.isPlaying);
  const bindings = useHotkeyStore((s) => s.bindings);
  const playKey = bindings.playPause[0] ? ` (${formatBinding(bindings.playPause[0])})` : "";

  return (
    <div className="shrink-0 bg-studio-900" data-preview-bar>
      <ScrubLine />
      <div className="h-10 flex items-center gap-1 px-2">
        <button
          type="button"
          disabled={!project}
          onClick={() => togglePlayback()}
          aria-label={isPlaying ? "Pause" : "Play"}
          title={`${isPlaying ? "Pause" : "Play"}${playKey}`}
          className="h-8 w-8 shrink-0 inline-flex items-center justify-center rounded-full bg-accent hover:bg-accent-hover text-white disabled:opacity-40 transition-colors"
        >
          {isPlaying ? <Pause className="w-4 h-4 fill-white" /> : <Play className="w-4 h-4 fill-white ml-0.5" />}
        </button>
        <div className="px-1.5 font-mono text-label tabular-nums whitespace-nowrap" aria-label="Playhead time">
          <PlayheadTime />
          <span className="mx-1 text-studio-600">/</span>
          <span className="text-studio-400">{formatTimeUs(durationUs)}</span>
        </div>
        <span className="flex-1" />
        {tools}
        <SpeedButton />
        <PreviewQualityControls notes={notes} />
        <FillButton panel="preview" />
      </div>
    </div>
  );
};
