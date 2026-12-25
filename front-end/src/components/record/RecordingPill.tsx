import React from "react";
import { lengthText } from "../../lib/home";
import { useSection } from "../../stores/sectionStore";
import { activeSession, useRecorder } from "../../stores/recorderStore";
import { cn } from "../ui";

/** In the side bar while something records, in every section: how long, and the way back to it. */
export const RecordingPill: React.FC<{ narrow: boolean }> = ({ narrow }) => {
  const session = useRecorder((s) => activeSession(s.view));
  const go = useSection((s) => s.go);
  if (!session) return null;
  const text = session.state === "paused" ? "Paused" : session.state === "recording" ? "Recording" : "Recorder busy";
  const time = lengthText(session.elapsedUs);
  return (
    <button
      type="button"
      title={`${text}, ${time}. Click for the controls.`}
      onClick={() => go("record")}
      className={cn("flex h-10 items-center justify-center gap-2 rounded-control bg-danger/15 text-label font-medium text-danger-fg hover:bg-danger/25 max-sm:w-12", narrow ? "sm:w-10" : "sm:justify-start sm:gap-3 sm:px-3")}
    >
      <span className="flex h-5 w-5 shrink-0 items-center justify-center" aria-hidden>
        <span className={cn("h-2.5 w-2.5 rounded-full bg-danger", session.state === "recording" && "animate-pulse")} />
      </span>
      <span className={cn("tabular-nums max-sm:sr-only", narrow && "sm:sr-only")}>
        {text} {time}
      </span>
    </button>
  );
};
