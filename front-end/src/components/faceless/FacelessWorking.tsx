import React, { useEffect, useRef, useState } from "react";
import { Bot, Loader2 } from "lucide-react";
import { useAgentStore } from "../../stores/agentStore";
import type { FacelessProduction, FacelessStageId, McpActivity, McpWorking } from "../../lib/types";

/** What each agent tool does in a production, in words, and the stage it works on. */
const TOOLS: Record<string, { doing: string; stage?: FacelessStageId }> = {
  faceless_research: { doing: "Reading sources and checking facts", stage: "research" },
  source_search: { doing: "Searching for sources", stage: "research" },
  faceless_sources: { doing: "Looking at the research watchlist", stage: "research" },
  faceless_script: { doing: "Writing and checking the script", stage: "script" },
  graphic_add: { doing: "Adding graphics", stage: "visuals" },
  graphic_set: { doing: "Changing a graphic", stage: "visuals" },
  graphic_write_file: { doing: "Writing a graphic", stage: "visuals" },
  graphic_render: { doing: "Rendering a graphic", stage: "visuals" },
  graphic_check: { doing: "Checking a graphic", stage: "visuals" },
  publish: { doing: "Packaging the video", stage: "package" },
};

/** An agent seen within this long counts as still working between its calls. */
const RECENT_MS = 90_000;

const describe = (tool: string) => TOOLS[tool]?.doing ?? `Running ${tool}`;

/** The stage a call works on: its tool's, else (the script's reviews, `faceless` voice and
 * visuals, anything else) the production's next stage. */
function stageOf(tool: string, production: FacelessProduction): FacelessStageId | undefined {
  const stage = TOOLS[tool]?.stage;
  if (stage === "script" && production.next === "review") return "review";
  return stage ?? production.next;
}

/** Today's time for an activity's `HH:MM:SS`. */
function activityTime(activity: McpActivity): number {
  const [h, m, s] = activity.at.split(":").map(Number);
  const at = new Date();
  at.setHours(h, m, s, 0);
  // Just past midnight, a call from before it.
  if (at.getTime() > Date.now() + 60_000) at.setDate(at.getDate() - 1);
  return at.getTime();
}

const seconds = (ms: number) => {
  const s = Math.max(0, Math.round(ms / 1000));
  return s < 60 ? `${s} s` : `${Math.floor(s / 60)} min ${s % 60} s`;
};

/** Ticks once a second while `on`, so elapsed times count up. */
function useNow(on: boolean): number {
  const [now, setNow] = useState(Date.now);
  useEffect(() => {
    if (!on) return;
    setNow(Date.now());
    const timer = window.setInterval(() => setNow(Date.now()), 1000);
    return () => window.clearInterval(timer);
  }, [on]);
  return now;
}

/** The agent's calls running now, and its latest finished one. */
export function useAgentWork(): { working: McpWorking[]; last: McpActivity | undefined } {
  const working = useAgentStore((s) => s.status?.working);
  const last = useAgentStore((s) => s.status?.activity[0]);
  return { working: working ?? [], last };
}

/** The stage an agent is working on now: a running call's, or for a while after its last
 * call (it reads and writes between calls), that one's. */
export function useWorkingStage(production: FacelessProduction | null): FacelessStageId | null {
  const { working, last } = useAgentWork();
  const recent = !!last && Date.now() - activityTime(last) < RECENT_MS;
  useNow(working.length === 0 && recent);
  if (!production) return null;
  if (working.length > 0) return stageOf(working[working.length - 1].tool, production) ?? null;
  if (last && Date.now() - activityTime(last) < RECENT_MS) return stageOf(last.tool, production) ?? null;
  return null;
}

/**
 * What the agent is doing now, so a production that is moving looks like it: each running call
 * with a spinner, what it does, how long it has run and its progress; between calls, how long
 * ago the last one finished. Nothing when no agent has called for a while.
 */
export const FacelessWorking: React.FC<{ production: FacelessProduction }> = ({ production }) => {
  const { working, last } = useAgentWork();
  // When each call was first seen: the app does not say when it started.
  const seen = useRef(new Map<number, number>());
  for (const call of working) if (!seen.current.has(call.id)) seen.current.set(call.id, Date.now());
  for (const id of [...seen.current.keys()]) if (!working.some((w) => w.id === id)) seen.current.delete(id);

  const lastAt = last ? activityTime(last) : 0;
  const recent = !!last && Date.now() - lastAt < RECENT_MS;
  const now = useNow(working.length > 0 || recent);

  if (working.length > 0) {
    return (
      <ul className="space-y-1.5" role="status" aria-label="Your agent is working">
        {working.map((call) => {
          const stage = stageOf(call.tool, production);
          const label = production.stages.find((s) => s.id === stage)?.label;
          return (
            <li key={call.id} className="rounded-control border border-accent/40 bg-accent/10 px-2.5 py-1.5">
              <div className="flex items-center gap-2 text-meta">
                <Loader2 className="w-3.5 h-3.5 shrink-0 animate-spin text-accent-fg" aria-hidden />
                <span className="min-w-0 flex-1 truncate text-studio-100">
                  {label ? `${label}: ` : ""}
                  {describe(call.tool)}
                  {call.stopping ? " (stopping)" : ""}
                </span>
                <span className="shrink-0 tabular-nums text-studio-400">{seconds(now - (seen.current.get(call.id) ?? now))}</span>
              </div>
              {call.message && <p className="mt-0.5 pl-5.5 truncate text-meta text-studio-400">{call.message}</p>}
              <div className="mt-1 h-1 overflow-hidden rounded-full bg-studio-800">
                {call.fraction !== null ? (
                  <div className="h-full bg-accent transition-[width]" style={{ width: `${Math.round(call.fraction * 100)}%` }} />
                ) : (
                  <div className="h-full w-1/3 rounded-full bg-accent/70 progress-sweep" />
                )}
              </div>
            </li>
          );
        })}
      </ul>
    );
  }

  if (!recent || !last) return null;
  return (
    <p className="flex items-center gap-2 text-meta text-studio-400" role="status">
      <Bot className="w-3.5 h-3.5 shrink-0 text-accent-fg animate-pulse" aria-hidden />
      <span className="min-w-0 flex-1 truncate">
        Your agent is working: {describe(last.tool).toLowerCase()} {last.ok ? "finished" : "failed"}{" "}
        {seconds(now - lastAt)} ago
      </span>
    </p>
  );
};
