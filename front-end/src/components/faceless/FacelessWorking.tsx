import React from "react";
import { Bot, Loader2 } from "lucide-react";
import { useAgentStore } from "../../stores/agentStore";
import type { FacelessProduction, FacelessStageId, McpActivity, McpWorking } from "../../lib/types";
import { useNow } from "../agent/AgentActivity";

/** The stage each agent tool works on in a production. */
const STAGES: Record<string, FacelessStageId> = {
  faceless_research: "research",
  source_search: "research",
  faceless_sources: "research",
  faceless_script: "script",
  graphic_add: "visuals",
  graphic_set: "visuals",
  graphic_write_file: "visuals",
  graphic_render: "visuals",
  graphic_check: "visuals",
  publish: "package",
};

/** An agent seen within this long counts as still working between its calls. */
const RECENT_MS = 90_000;

/** The stage a call works on: its tool's, else (the script's reviews, `faceless` voice and
 * visuals, anything else) the production's next stage. */
function stageOf(tool: string, production: FacelessProduction): FacelessStageId | undefined {
  const stage = STAGES[tool];
  if (stage === "script" && production.next === "review") return "review";
  return stage ?? production.next;
}

const seconds = (ms: number) => {
  const s = Math.max(0, Math.round(ms / 1000));
  return s < 60 ? `${s} s` : `${Math.floor(s / 60)} min ${s % 60} s`;
};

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
  const recent = !!last && Date.now() - last.endedAtMs < RECENT_MS;
  useNow(working.length === 0 && recent);
  if (!production) return null;
  if (working.length > 0) return stageOf(working[working.length - 1].tool, production) ?? null;
  if (last && Date.now() - last.endedAtMs < RECENT_MS) return stageOf(last.tool, production) ?? null;
  return null;
}

/**
 * What the agent is doing now, so a production that is moving looks like it: each running call
 * with a spinner, what it does, how long it has run and its progress; between calls, how long
 * ago the last one finished. Nothing when no agent has called for a while.
 */
export const FacelessWorking: React.FC<{ production: FacelessProduction }> = ({ production }) => {
  const { working, last } = useAgentWork();
  const lastAt = last ? last.endedAtMs : 0;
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
                  {call.label}
                  {call.stopping ? " (stopping)" : ""}
                </span>
                <span className="shrink-0 tabular-nums text-studio-400">{seconds(now - call.startedAtMs)}</span>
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
        Your agent is working. Last step: {last.label}, {last.stopped ? "stopped" : last.ok ? "finished" : "failed"}{" "}
        {seconds(now - lastAt)} ago
      </span>
    </p>
  );
};
