import { create } from "zustand";
import { api } from "../lib/ipc";
import { errorMessage } from "../lib/format";
import { listenTo } from "../lib/windowSync";
import type { BackgroundJob, JobAsk } from "../lib/types";

interface JobsStore {
  /** What runs in the background (UI-26), the oldest first; failed and stopped tasks stay. */
  jobs: BackgroundJob[];
  error: string | null;
  ask: (id: number, ask: JobAsk) => Promise<void>;
}

export const useJobsStore = create<JobsStore>((set) => ({
  jobs: [],
  error: null,
  ask: async (id, ask) => {
    set({ error: null });
    try {
      set({ jobs: await api.jobsAsk(id, ask) });
    } catch (err) {
      set({ error: errorMessage(err) });
    }
  },
}));

/** Follows the list for as long as the window is open; returns how to stop. */
export function followJobs(): () => void {
  const read = () =>
    void api
      .jobsList()
      .then((jobs) => useJobsStore.setState({ jobs: jobs ?? [] }))
      .catch(() => undefined);
  read();
  return listenTo<BackgroundJob[]>("aeroedits-jobs", (jobs) => useJobsStore.setState({ jobs }));
}

export const isEnded = (job: BackgroundJob) => job.state === "failed" || job.state === "stopped";

/** "about 40 s left", "about 3 min left". */
export function leftText(seconds: number | undefined): string | null {
  if (seconds === undefined) return null;
  if (seconds < 5) return "nearly done";
  if (seconds < 90) return `about ${Math.ceil(seconds / 5) * 5} s left`;
  return `about ${Math.round(seconds / 60)} min left`;
}

/** The bottom bar's one line: what runs, else what needs a look; null when there is nothing. */
export function jobsLine(jobs: BackgroundJob[]): { text: string; tone: "working" | "paused" | "failed" | "stopped" } | null {
  const working = jobs.filter((j) => j.state === "running" || j.state === "stopping");
  if (working.length > 0) {
    const first = working[0];
    const percent = first.fraction !== undefined ? ` ${Math.round(first.fraction * 100)}%` : "";
    const more = working.length > 1 ? ` and ${working.length - 1} more` : "";
    return { text: `${first.title}${percent}${more}`, tone: "working" };
  }
  const paused = jobs.filter((j) => j.state === "paused");
  if (paused.length > 0) return { text: `Paused: ${paused[0].title}${paused.length > 1 ? ` and ${paused.length - 1} more` : ""}`, tone: "paused" };
  const failed = jobs.filter((j) => j.state === "failed");
  if (failed.length > 0) return { text: failed.length === 1 ? `Failed: ${failed[0].title}` : `${failed.length} background tasks failed`, tone: "failed" };
  return jobs.length > 0 ? { text: jobs.length === 1 ? `Stopped: ${jobs[0].title}` : `${jobs.length} background tasks stopped`, tone: "stopped" } : null;
}
