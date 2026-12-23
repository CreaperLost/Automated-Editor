import React, { useEffect, useState } from "react";
import { AlertTriangle, Bot, Check, Circle, Hand, Loader2 } from "lucide-react";
import { api } from "../../lib/ipc";
import { agentLine, elapsed, isStalled, stallText, type AgentLine } from "../../lib/agentActivity";
import { errorMessage } from "../../lib/format";
import type { McpWorking } from "../../lib/types";
import { useAgentStore } from "../../stores/agentStore";
import { requestPanel } from "../layout/dockLayout";
import { Button, Fold, cn } from "../ui";

/** The time, once a second while `on`, so clocks count up. */
export function useNow(on: boolean): number {
  const [now, setNow] = useState(Date.now);
  useEffect(() => {
    if (!on) return;
    setNow(Date.now());
    const timer = window.setInterval(() => setNow(Date.now()), 1000);
    return () => window.clearInterval(timer);
  }, [on]);
  return now;
}

/** What the agents are doing now, kept current; null when there is nothing to say. */
function useAgentLine(): { line: AgentLine | null; now: number } {
  const status = useAgentStore((s) => s.status);
  const waiting = useAgentStore((s) => s.proposals?.batches.filter((b) => b.status === "pending").length ?? 0);
  // Ticks only while the sentence can change by itself.
  const [live, setLive] = useState(true);
  const now = useNow(live);
  // A status newer than the last tick must not read as in the future.
  const at = live ? now : Date.now();
  const line = agentLine(status, waiting, at);
  const moving = (status?.working.length ?? 0) > 0 || (line !== null && (status?.activity.length ?? 0) > 0);
  useEffect(() => setLive(moving), [moving]);
  return { line, now: at };
}

const LOOK: Record<AgentLine["state"], { icon: typeof Bot; card: string; tone: string }> = {
  working: { icon: Loader2, card: "border-accent/30 bg-accent/10", tone: "text-accent-fg" },
  between: { icon: Bot, card: "border-studio-700 bg-studio-850", tone: "text-studio-300" },
  waiting: { icon: Hand, card: "border-suggest/40 bg-suggest/10", tone: "text-suggest-fg" },
  stalled: { icon: AlertTriangle, card: "border-danger/40 bg-danger/10", tone: "text-danger-fg" },
  stopped: { icon: AlertTriangle, card: "border-danger/40 bg-danger/10", tone: "text-danger-fg" },
};

const StopButton: React.FC<{ call: McpWorking; onError: (message: string) => void }> = ({ call, onError }) =>
  call.stopping ? (
    <span className="shrink-0 text-meta text-studio-400">Stopping…</span>
  ) : (
    <Button
      size="sm"
      variant="secondary"
      aria-label={`Stop: ${call.label}`}
      onClick={() =>
        void api
          .mcpStopCall(call.id)
          .then(useAgentStore.getState().setStatus)
          .catch((err) => onError(errorMessage(err)))
      }
    >
      Stop
    </Button>
  );

/** A step's sentence; a click shows the tool behind it. */
const StepName: React.FC<{ label: string; tool: string; className?: string }> = ({ label, tool, className }) => {
  const [shown, setShown] = useState(false);
  return (
    <button
      type="button"
      onClick={() => setShown(!shown)}
      title={shown ? undefined : "Show the tool's name"}
      aria-expanded={shown}
      className={cn("min-w-0 flex-1 truncate text-left hover:text-white", className)}
    >
      {label}
      {shown && <span className="ml-1.5 font-mono text-studio-500">{tool}</span>}
    </button>
  );
};

/** The top of the Agent panel: one sentence with a clock, then each running call and, folded,
 *  the last finished ones. */
export const AgentStatus: React.FC<{ onError: (message: string) => void }> = ({ onError }) => {
  const { line, now } = useAgentLine();
  const working = useAgentStore((s) => s.status?.working) ?? [];
  const activity = useAgentStore((s) => s.status?.activity) ?? [];
  if (!line && activity.length === 0) return null;
  const look = line && LOOK[line.state];
  const Icon = look?.icon;
  // One call is the sentence itself: only its progress goes under it.
  const alone = working.length === 1 ? working[0] : null;
  return (
    <div className="shrink-0 px-3 pt-2.5">
      {line && look && Icon && (
        <section role="status" aria-label="What the agent is doing" className={cn("rounded-control border px-2.5 py-2", look.card)}>
          <div className="flex items-center gap-2 text-label">
            <Icon className={cn("h-4 w-4 shrink-0", look.tone, line.state === "working" && "animate-spin")} aria-hidden />
            {alone && line.state === "working" ? (
              <StepName label={line.text} tool={alone.tool} className="font-medium text-studio-100" />
            ) : (
              <p className="min-w-0 flex-1 font-medium text-studio-100 line-clamp-3" title={line.text}>
                {line.text}
              </p>
            )}
            {line.clock && <span className="shrink-0 font-mono text-meta tabular-nums text-studio-400">{line.clock}</span>}
            {alone && <StopButton call={alone} onError={onError} />}
          </div>
          {alone && <Progress call={alone} />}
          {alone && line.state === "stalled" && (
            <p className="mt-1 text-meta text-studio-400">
              {alone.label} · {elapsed(now - alone.startedAtMs)}
            </p>
          )}
          {working.length > 1 && (
            <ul className="mt-1.5 space-y-1.5" aria-label="Running now">
              {working.map((call) => (
                <li key={call.id}>
                  <div className="flex items-center gap-2 text-meta">
                    <StepName label={call.label} tool={call.tool} className="text-studio-200" />
                    <span className="font-mono tabular-nums text-studio-400">{elapsed(now - call.startedAtMs)}</span>
                    <StopButton call={call} onError={onError} />
                  </div>
                  {isStalled(call, now) && <p className="text-meta text-danger-fg">{stallText(call, now)}</p>}
                  <Progress call={call} />
                </li>
              ))}
            </ul>
          )}
        </section>
      )}
      {activity.length > 0 && (
        <Fold title="Last steps" value={activity[0].label} className="border-t-0">
          <ul className="max-h-40 space-y-0.5 overflow-y-auto pb-2" aria-label="Last steps">
            {activity.slice(0, 20).map((step) => (
              <li key={step.id} className="flex items-center gap-2 text-meta">
                <span className="w-9 shrink-0 font-mono text-studio-500">{step.at.slice(0, 5)}</span>
                <StepName label={step.label} tool={step.tool} className={step.ok ? "text-studio-200" : "text-danger-fg"} />
                <span className="shrink-0 font-mono tabular-nums text-studio-500" title={step.error}>
                  {step.stopped ? "stopped" : step.ok ? elapsed(step.millis) : "failed"}
                </span>
              </li>
            ))}
          </ul>
        </Fold>
      )}
    </div>
  );
};

const Progress: React.FC<{ call: McpWorking }> = ({ call }) => (
  <>
    {call.message && <p className="mt-0.5 truncate text-meta text-studio-400">{call.message}</p>}
    {call.fraction !== null && (
      <div className="mt-1 h-1 overflow-hidden rounded-full bg-studio-800">
        <div className="h-full bg-accent" style={{ width: `${Math.round(call.fraction * 100)}%` }} />
      </div>
    )}
  </>
);

/** The same sentence in the editor's top bar; a click opens the Agent panel. */
export const AgentPill: React.FC = () => {
  const { line } = useAgentLine();
  if (!line) return null;
  const look = LOOK[line.state];
  const Icon = look.icon;
  return (
    <button
      type="button"
      onClick={() => requestPanel("agent")}
      title={`${line.text}\nClick to open the Agent panel.`}
      aria-label={`Agent: ${line.text}`}
      className={cn(
        "inline-flex h-7 max-w-[16rem] shrink items-center gap-1.5 rounded-full border px-2.5 text-meta text-studio-200 hover:text-white min-w-0",
        look.card,
      )}
    >
      <Icon className={cn("h-3.5 w-3.5 shrink-0", look.tone, line.state === "working" && "animate-spin")} aria-hidden />
      <span className="hidden truncate lg:inline">{line.text}</span>
      {line.clock && <span className="hidden shrink-0 font-mono tabular-nums text-studio-400 lg:inline">{line.clock}</span>}
    </button>
  );
};

/** The project's plan as a checklist, when it has one. */
export const PlanChecklist: React.FC = () => {
  const plan = useAgentStore((s) => s.plan);
  if (!plan || plan.items.length === 0) return null;
  const done = plan.items.filter((i) => i.done).length;
  const next = plan.items.find((i) => !i.done);
  return (
    <div className="shrink-0 px-3">
      <Fold
        title={
          <>
            Plan <span className="ml-1 text-meta font-normal text-studio-400">{`${done} of ${plan.items.length} done`}</span>
          </>
        }
        value={next?.text ?? "All done"}
        className="border-t-0"
      >
        <ul className="max-h-48 space-y-1 overflow-y-auto pb-2" aria-label="The agent's plan">
          {plan.items.map((item, i) => (
            <li key={i} className={cn("flex items-start gap-2 text-meta", item.done ? "text-studio-500" : "text-studio-200")}>
              {item.done ? (
                <Check className="mt-0.5 h-3.5 w-3.5 shrink-0 text-success-fg" aria-label="Done" />
              ) : (
                <Circle className="mt-0.5 h-3.5 w-3.5 shrink-0 text-studio-500" aria-label="To do" />
              )}
              <span className="min-w-0 flex-1 wrap-break-word">{item.text}</span>
            </li>
          ))}
        </ul>
      </Fold>
    </div>
  );
};
