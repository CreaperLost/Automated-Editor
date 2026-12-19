import React from "react";
import { Check, Circle, Loader2, RefreshCw } from "lucide-react";
import { cn } from "../ui";
import type { FacelessStage } from "../../lib/types";

const STATE_TEXT = {
  todo: "Not done yet",
  done: "Done",
  stale: "Out of date: something before it changed, so do it again",
} as const;

/** A production's stages in order: done, out of date, or still to do; the next one stands out,
 * and the one an agent is working on now spins. */
export const StageRail: React.FC<{ stages: FacelessStage[]; next?: string; working?: string | null; compact?: boolean }> = ({
  stages,
  next,
  working,
  compact,
}) => (
  <ol className="flex items-center gap-1 min-w-0 flex-wrap" aria-label="Stages">
    {stages.map((stage, index) => {
      const busy = stage.id === working;
      const Icon = busy ? Loader2 : stage.state === "done" ? Check : stage.state === "stale" ? RefreshCw : Circle;
      const isNext = stage.id === next;
      return (
        <li key={stage.id} className="flex items-center gap-1">
          {index > 0 && <span className="w-2 h-px bg-studio-700" aria-hidden />}
          <span
            title={`${stage.label}: ${busy ? "your agent is working on it now" : STATE_TEXT[stage.state]}${isNext && !busy ? " (next)" : ""}`}
            className={cn(
              "inline-flex items-center gap-1 rounded-full border px-2 whitespace-nowrap",
              compact ? "h-5 text-meta" : "h-6 text-label",
              stage.state === "done" && !busy && "border-success/40 bg-success/10 text-success-fg",
              stage.state === "stale" && !busy && "border-suggest/40 bg-suggest/10 text-suggest-fg",
              stage.state === "todo" && !isNext && "border-studio-700 text-studio-500",
              (busy || (stage.state === "todo" && isNext)) && "border-accent/60 bg-accent/10 text-accent-fg",
            )}
          >
            <Icon className={cn("w-3 h-3", busy && "animate-spin")} aria-hidden />
            {stage.label}
          </span>
        </li>
      );
    })}
  </ol>
);
