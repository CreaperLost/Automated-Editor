import React, { useEffect, useRef, useState } from "react";
import { RangeRow } from "./InspectorSection";
import { api } from "../../lib/ipc";
import { NEUTRAL_GRADE } from "../../lib/types";
import type { ClipColour as Found, ColourFrom, Grade } from "../../lib/types";
import { useJobsStore } from "../../stores/jobsStore";
import { Button, Switch } from "../ui";

/** The five colour sliders, shared by the style's colours and a clip's own. */
export const GradeSliders: React.FC<{ grade: Grade; onChange: (value: Partial<Grade>) => void }> = ({ grade, onChange }) => (
  <>
    <RangeRow label="Brightness (stops)" value={grade.exposure} min={-2} max={2} step={0.1} unit="" onChange={(exposure) => onChange({ exposure })} />
    <RangeRow label="Contrast" value={grade.contrast} min={-1} max={1} step={0.05} unit="" onChange={(contrast) => onChange({ contrast })} />
    <RangeRow label="Saturation" value={grade.saturation} min={-1} max={1} step={0.05} unit="" onChange={(saturation) => onChange({ saturation })} />
    <RangeRow label="Warmth" value={grade.warmth} min={-1} max={1} step={0.05} unit="" onChange={(warmth) => onChange({ warmth })} />
    <RangeRow label="Tint (green to magenta)" value={grade.tint} min={-1} max={1} step={0.05} unit="" onChange={(tint) => onChange({ tint })} />
  </>
);

/**
 * A clip's own colour (GRD-1), for a shot that looks different from the rest. Off, it plays with
 * the style's. Saved a moment after a slider stops, as one undo step.
 */
export const ClipColour: React.FC<{
  handle: string;
  clipId: string;
  grade?: Grade;
  /** Another camera is on the timeline, so this one can be matched to it. */
  canMatch: boolean;
  disabled: boolean;
  /** How many selected picture clips get it. */
  clips: number;
  onSave: (grade: Grade | null) => void;
}> = ({ handle, clipId, grade, canMatch, disabled, clips, onSave }) => {
  const [draft, setDraft] = useState<Grade>();
  const [asked, setAsked] = useState(false);
  const [note, setNote] = useState<string>();
  const timer = useRef<number | undefined>(undefined);
  const shown = useRef(clipId);
  shown.current = clipId;
  const saved = JSON.stringify(grade ?? null);
  const job = useJobsStore((s) => s.jobs.find((j) => j.kind === "colour" && ["running", "paused", "stopping"].includes(j.state)));
  const ask = useJobsStore((s) => s.ask);
  useEffect(() => () => window.clearTimeout(timer.current), [clipId]);
  useEffect(() => setNote(undefined), [clipId]);
  useEffect(() => setDraft(undefined), [clipId, saved]);
  const look = draft ?? (grade && { ...NEUTRAL_GRADE, ...grade });
  const measuring = asked || !!job;

  const change = (value: Partial<Grade>) => {
    const next = { ...NEUTRAL_GRADE, ...look, ...value };
    setDraft(next);
    setNote(undefined);
    window.clearTimeout(timer.current);
    timer.current = window.setTimeout(() => onSave(next), 350);
  };
  const take = async (from: ColourFrom, said: (found: Found) => string | undefined) => {
    window.clearTimeout(timer.current);
    setAsked(true);
    setNote(undefined);
    try {
      const found = await api.clipColour(handle, clipId, from);
      // Another clip was picked while it measured: that one is not touched.
      if (shown.current !== clipId) return;
      onSave(found.grade);
      setNote(said(found));
    } catch (err) {
      if (shown.current === clipId) setNote(String(err).includes("Measuring was stopped") ? "Stopped. Nothing was changed." : String(err));
    } finally {
      setAsked(false);
    }
  };
  const unsure = "Nothing in the picture is clearly grey, so check the warmth by eye.";

  return (
    <div className="space-y-2">
      <Switch
        checked={!!look}
        disabled={disabled || measuring}
        onChange={(on) => (on ? void take("look", () => undefined) : onSave(null))}
        label={clips > 1 ? `Own colour for these ${clips} clips` : "Own colour for this clip"}
        title="For a shot that looks different from the rest. Off, it plays with the style's colour."
      />
      {look && (
        <>
          <div className="flex flex-wrap items-center gap-1">
            <Button
              size="sm"
              variant="secondary"
              disabled={disabled || measuring}
              onClick={() => void take("auto", (f) => (f.balanced ? "Set from this clip's picture." : unsure))}
              title="Fix brightness and white balance from this clip's own picture"
            >
              Auto
            </Button>
            {canMatch && (
              <Button
                size="sm"
                variant="secondary"
                disabled={disabled || measuring}
                onClick={() => void take("mainCamera", (f) => (f.balanced ? "Matched to your main camera." : unsure))}
                title="Make this camera look like the one that plays most"
              >
                Match the main camera
              </Button>
            )}
            {job && (
              <>
                <span role="status" className="text-meta text-studio-400">
                  {job.state === "paused" ? "Paused" : job.state === "stopping" ? "Stopping…" : `Measuring ${Math.round((job.fraction ?? 0) * 100)}%`}
                </span>
                <Button size="sm" variant="ghost" onClick={() => void ask(job.id, "cancel")} disabled={job.state === "stopping"}>
                  Stop
                </Button>
              </>
            )}
          </div>
          {note && <p role="status" className="text-meta text-studio-400">{note}</p>}
          <GradeSliders grade={look} onChange={change} />
        </>
      )}
      {!look && note && <p role="status" className="text-meta text-studio-400">{note}</p>}
    </div>
  );
};
