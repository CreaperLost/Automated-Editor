import React from "react";
import { AlertTriangle, CircleSlash, Loader2, Pause, Play, RotateCcw, X } from "lucide-react";
import { isEnded, jobsLine, leftText, useJobsStore } from "../../stores/jobsStore";
import type { BackgroundJob, ExportStatus } from "../../lib/types";
import { Button, IconButton, Popover, cn } from "../ui";

const STATE_WORD: Record<BackgroundJob["state"], string> = {
  running: "Working",
  paused: "Paused",
  stopping: "Stopping…",
  failed: "Failed",
  stopped: "Stopped by you",
};

/** How far a task is, with Pause, Resume and Cancel, or Try again once it ended badly. */
export const JobRow: React.FC<{ job: BackgroundJob; short?: boolean }> = ({ job, short = false }) => {
  const ask = useJobsStore((s) => s.ask);
  const ended = isEnded(job);
  const percent = job.fraction !== undefined ? Math.round(job.fraction * 100) : undefined;
  const status = [job.state === "running" ? null : STATE_WORD[job.state], !ended && percent !== undefined ? `${percent}%` : null, leftText(job.leftS)]
    .filter(Boolean)
    .join(" · ");
  return (
    <div className="space-y-1 py-2" role="group" aria-label={job.title}>
      <div className="flex items-start gap-2">
        <div className="min-w-0 flex-1">
          <p className="text-label font-medium text-studio-100 wrap-break-word">{job.title}</p>
          {!short && <p className="text-meta text-studio-400">{job.why}</p>}
        </div>
        <div className="flex shrink-0 items-center gap-1">
          {job.canPause && job.state === "running" && (
            <IconButton icon={Pause} size="sm" label={`Pause: ${job.title}`} onClick={() => void ask(job.id, "pause")} />
          )}
          {job.state === "paused" && (
            <Button size="sm" variant="secondary" icon={Play} onClick={() => void ask(job.id, "resume")}>
              Resume
            </Button>
          )}
          {(job.state === "running" || job.state === "paused") && (
            <Button size="sm" variant="ghost" onClick={() => void ask(job.id, "cancel")}>
              Cancel
            </Button>
          )}
          {ended && job.canRetry && (
            <Button size="sm" variant="secondary" icon={RotateCcw} onClick={() => void ask(job.id, "again")}>
              {job.state === "failed" ? "Try again" : "Start again"}
            </Button>
          )}
          {ended && <IconButton icon={X} size="sm" label={`Put away: ${job.title}`} onClick={() => void ask(job.id, "dismiss")} />}
        </div>
      </div>
      {!ended && (
        <div className="h-1 overflow-hidden rounded-full bg-studio-800">
          <div
            className={cn("h-full transition-[width]", job.state === "paused" ? "bg-studio-500" : "bg-accent", percent === undefined && "animate-pulse")}
            style={{ width: `${percent ?? 100}%` }}
          />
        </div>
      )}
      {(status || job.detail) && (
        <p className={cn("text-meta wrap-break-word", job.state === "failed" ? "text-danger-fg" : "text-studio-400")}>
          {[status, job.detail].filter(Boolean).join(" · ")}
        </p>
      )}
    </div>
  );
};

const LOOK = {
  working: { icon: Loader2, tone: "text-accent-fg" },
  paused: { icon: Pause, tone: "text-studio-300" },
  failed: { icon: AlertTriangle, tone: "text-danger-fg" },
  stopped: { icon: CircleSlash, tone: "text-studio-400" },
} as const;

/** The bottom bar's line of what runs in the background; a click lists it all (UI-26). */
export const BackgroundJobs: React.FC<{ exportJob?: ExportStatus; onOpenExport: () => void }> = ({ exportJob, onOpenExport }) => {
  const jobs = useJobsStore((s) => s.jobs);
  const exporting = exportJob?.state === "queued" || exportJob?.state === "running";
  const error = useJobsStore((s) => s.error);
  const line = jobsLine(jobs);
  if (!line) return null;
  const { icon: Icon, tone } = LOOK[line.tone];
  return (
    <Popover
      label="In the background"
      align="left"
      width={420}
      trigger={({ open, toggle, ref }) => (
        <button
          ref={ref}
          type="button"
          aria-expanded={open}
          onClick={toggle}
          title="What runs in the background: click to see it all, pause or cancel"
          className={cn("flex min-w-0 max-w-md items-center gap-1.5 hover:underline", tone)}
        >
          <Icon className={cn("w-3.5 h-3.5 shrink-0", line.tone === "working" && "animate-spin")} aria-hidden />
          <span className="truncate">{line.text}</span>
        </button>
      )}
    >
      <p className="text-label font-semibold text-studio-100">In the background</p>
      <p className="text-meta text-studio-400">You can keep editing. What an export needs is finished before it starts.</p>
      {error && <p className="mt-1 text-meta text-danger-fg">{error}</p>}
      <div className="mt-1 divide-y divide-studio-800">
        {exporting && (
          <div className="flex items-start gap-2 py-2">
            <div className="min-w-0 flex-1">
              <p className="text-label font-medium text-studio-100">Exporting</p>
              <p className="text-meta text-studio-400">{exportJob.stage || "Writing the video"}</p>
            </div>
            <Button size="sm" variant="ghost" onClick={onOpenExport}>
              Open
            </Button>
          </div>
        )}
        {jobs.map((job) => (
          <JobRow key={job.id} job={job} />
        ))}
      </div>
    </Popover>
  );
};
