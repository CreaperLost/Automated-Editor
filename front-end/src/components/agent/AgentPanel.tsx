import React, { useMemo, useState } from "react";
import { AlertTriangle, Bot, Check, ChevronDown, Clapperboard, Clock, Minus, Play, Scissors, Settings2, Undo2, X, type LucideIcon } from "lucide-react";
import { api } from "../../lib/ipc";
import { seekPlayback } from "../../lib/playbackControl";
import type { ProposalBatch, ProposalItem, ProposalOutcome } from "../../lib/types";
import { useAgentStore } from "../../stores/agentStore";
import { useProjectStore } from "../../stores/projectStore";
import { selectShort } from "../../stores/shortsStore";
import { useWorkspaceStore } from "../../stores/workspaceStore";
import { formatTimeUs } from "../../hooks/useTimeline";
import { Badge, Button, EmptyState, Help, IconButton, Notice, Switch, TopBar, cn } from "../ui";
import { STATE_WORD, changeState, changeText, detailLines, inOrder, inRuns, type ChangeState } from "../../lib/agentChange";
import { errorMessage } from "../../lib/format";
import { useSettingsWindow } from "../../stores/settingsWindowStore";
import { AgentStatus, AgentSteps, PlanChecklist } from "./AgentActivity";

const KIND_LABEL: Record<ProposalItem["kind"], string> = { filler: "Filler", retake: "Retake", drink: "Drink", cut: "Cut" };
/** Lines of an edit batch's diff shown before "Show all". */
const SUMMARY_LINES = 4;

const STATE_LOOK: Record<ChangeState, { icon: LucideIcon; tone: string }> = {
  waiting: { icon: Clock, tone: "bg-suggest/15 text-suggest-fg" },
  outdated: { icon: AlertTriangle, tone: "bg-danger/15 text-danger-fg" },
  accepted: { icon: Check, tone: "bg-success/15 text-success-fg" },
  refused: { icon: X, tone: "bg-danger/15 text-danger-fg" },
  undone: { icon: Undo2, tone: "bg-studio-800 text-studio-300" },
  withdrawn: { icon: Minus, tone: "bg-studio-800 text-studio-400" },
};

function since(iso: string) {
  const seconds = Math.max(0, (Date.now() - Date.parse(iso)) / 1000);
  if (!Number.isFinite(seconds)) return "";
  if (seconds < 60) return "just now";
  if (seconds < 3600) return `${Math.floor(seconds / 60)} min ago`;
  if (seconds < 86_400) return `${Math.floor(seconds / 3600)} h ago`;
  return new Date(iso).toLocaleDateString();
}

const ItemRow: React.FC<{
  item: ProposalItem;
  checked: boolean;
  onToggle: () => void;
  canChoose: boolean;
}> = ({ item, checked, onToggle, canChoose }) => {
  const waiting = item.state === "pending";
  const note = item.alreadyCut ? "Already cut" : item.stale ? "Out of date" : null;
  return (
    <li className={cn("flex items-start gap-2 px-2 py-1.5", !waiting && "opacity-60")}>
      {canChoose && waiting ? (
        <input
          type="checkbox"
          checked={checked}
          onChange={onToggle}
          disabled={item.stale}
          aria-label={`Include "${item.text}"`}
          className="mt-0.5 h-3.5 w-3.5 shrink-0 accent-(--color-accent,#14b8a6)"
        />
      ) : (
        <span className="mt-0.5 w-3.5 shrink-0 text-center text-meta">
          {item.state === "accepted" ? <Check className="w-3.5 h-3.5 text-success-fg" /> : item.state === "rejected" ? "–" : ""}
        </span>
      )}
      <div className="min-w-0 flex-1">
        <div className="flex items-center gap-1.5">
          <span className="font-mono text-meta tabular-nums text-studio-500">
            {item.editedStartUs !== null ? formatTimeUs(item.editedStartUs) : "--:--.--"}
          </span>
          {item.kind !== "cut" && <Badge tone={item.kind === "filler" ? "suggest" : "neutral"}>{KIND_LABEL[item.kind]}</Badge>}
          {note && <span className="text-meta text-studio-500">{note}</span>}
        </div>
        <p className={cn("text-body text-studio-100 wrap-break-word", item.state === "accepted" && "line-through")}>
          &ldquo;{item.text}&rdquo;
        </p>
        {item.reason && <p className="text-meta text-studio-500 italic">{item.reason}</p>}
      </div>
      {item.editedStartUs !== null && (
        <IconButton
          icon={Play}
          size="sm"
          label="Play from just before it"
          onClick={() => seekPlayback(Math.max(0, (item.editedStartUs ?? 0) - 1_000_000))}
        />
      )}
    </li>
  );
};

const BatchCard: React.FC<{
  batch: ProposalBatch;
  busy: boolean;
  onAccept: (batch: ProposalBatch, itemIds: string[] | null) => void;
  onReject: (batch: ProposalBatch) => void;
  onUndo: (batch: ProposalBatch) => void;
}> = ({ batch, busy, onAccept, onReject, onUndo }) => {
  // Cuts the user unticked; everything waiting is ticked at first.
  const [unticked, setUnticked] = useState<Set<string>>(() => new Set());
  const [allLines, setAllLines] = useState(false);
  const waiting = batch.status === "pending";
  const state = changeState(batch);
  const { icon: StateIcon, tone } = STATE_LOOK[state];
  // What waits shows what it would do; the rest opens on a click.
  const [opened, setOpened] = useState(waiting);
  const text = changeText(batch);
  const choosable = batch.items.filter((i) => i.state === "pending" && !i.stale);
  const chosen = choosable.filter((i) => !unticked.has(i.id));
  const summary = batch.kind === "cuts" ? [] : detailLines(batch);
  const folded = summary.length > SUMMARY_LINES + 1 && !allLines;
  const lines = folded ? summary.slice(0, SUMMARY_LINES) : summary;

  return (
    <li className={cn("rounded-control border", waiting ? "border-studio-700 bg-studio-850" : "border-studio-800")}>
      <button
        type="button"
        aria-expanded={opened}
        onClick={() => setOpened(!opened)}
        className="w-full flex items-start gap-2.5 px-2.5 py-2 text-left rounded-control hover:bg-studio-800/60"
      >
        <span
          title={STATE_WORD[state]}
          className={cn("mt-px h-5 w-5 shrink-0 inline-flex items-center justify-center rounded-full", tone)}
        >
          <StateIcon className="h-3 w-3" aria-hidden />
          <span className="sr-only">{STATE_WORD[state]}: </span>
        </span>
        <span className={cn("min-w-0 flex-1 text-body wrap-break-word", waiting || state === "accepted" ? "text-studio-100" : "text-studio-400")}>
          {text}
        </span>
        <span className="mt-0.5 shrink-0 text-meta text-studio-500">{since(batch.decidedAt ?? batch.createdAt)}</span>
      </button>

      {opened && (
      <>
      <div className="px-3 pb-2 space-y-1.5">
        <p className="text-meta text-studio-500">
          {STATE_WORD[state]} · by {batch.agent}
          {batch.auto && batch.kind !== "action" ? " · applied by Autopilot" : ""}
        </p>
        {batch.kind !== "action" && batch.reason && batch.reason !== text && <p className="text-label text-studio-200">{batch.reason}</p>}
        {lines.length > 0 && (
          <div
            className={cn(
              "text-meta text-studio-400 whitespace-pre-line",
              batch.kind === "edits" && "font-mono whitespace-pre-wrap rounded-sm border border-studio-800 bg-studio-950 px-2 py-1.5",
            )}
          >
            {lines.join("\n")}
            {folded && (
              <button type="button" className="block mt-1 font-sans text-accent-fg hover:underline" onClick={() => setAllLines(true)}>
                Show all {summary.length} changes
              </button>
            )}
          </div>
        )}
        {batch.kind === "rule" && waiting && (
          <p className="text-meta text-studio-400">
            Accepting adds it to {batch.preset}'s rules for every project (a built-in preset gets a copy). Rejecting changes nothing.
          </p>
        )}
        {batch.kind === "stock" && waiting && (
          <p className="text-meta text-studio-400">
            Accepting downloads these from their sites into the project's media and imports them with their licences. Rejecting downloads nothing.
          </p>
        )}
        {batch.stale && waiting && (
          <p className="text-meta text-danger-fg">
            The video changed after this was proposed, so it can no longer be applied. Ask the agent to propose it again.
          </p>
        )}
      </div>

      {batch.items.length > 0 && (
        <ul className="border-t border-studio-800 divide-y divide-studio-800/60">
          {batch.items.map((item) => (
            <ItemRow
              key={item.id}
              item={item}
              canChoose={waiting}
              checked={!unticked.has(item.id)}
              onToggle={() =>
                setUnticked((current) => {
                  const next = new Set(current);
                  if (next.has(item.id)) next.delete(item.id);
                  else next.add(item.id);
                  return next;
                })
              }
            />
          ))}
        </ul>
      )}
      </>
      )}

      {(waiting || (opened && batch.canUndo)) && (
        <div
          className={cn(
            "flex items-center gap-2 px-3 py-2 border-t border-studio-800",
            // Under a long list of cuts the buttons stay in view.
            waiting && "sticky bottom-0 rounded-b-control bg-studio-850",
          )}
        >
          {waiting && !batch.stale && (
            <Button
              size="sm"
              variant="primary"
              icon={batch.kind === "cuts" ? Scissors : Check}
              disabled={busy || (batch.kind === "cuts" && chosen.length === 0)}
              onClick={() =>
                onAccept(batch, batch.kind === "cuts" && chosen.length < choosable.length ? chosen.map((i) => i.id) : null)
              }
              title="Applies it as one step; Undo takes it back"
            >
              {batch.kind === "cuts" ? `Apply ${chosen.length} cut${chosen.length === 1 ? "" : "s"}` : "Accept"}
            </Button>
          )}
          {waiting && (
            <Button size="sm" variant="ghost" icon={X} disabled={busy} onClick={() => onReject(batch)}>
              Reject{batch.kind === "cuts" && batch.status === "pending" && chosen.length < choosable.length ? " all" : ""}
            </Button>
          )}
          {batch.short && (
            <Button
              size="sm"
              variant="ghost"
              icon={Clapperboard}
              className={batch.canUndo ? undefined : "ml-auto"}
              title="Open the short in the Shorts tab"
              onClick={() => {
                useWorkspaceStore.getState().setWorkspace("shorts");
                selectShort(batch.short);
              }}
            >
              Show the short
            </Button>
          )}
          {batch.canUndo && (
            <Button size="sm" variant="secondary" icon={Undo2} disabled={busy} onClick={() => onUndo(batch)} className="ml-auto">
              Undo
            </Button>
          )}
        </div>
      )}
    </li>
  );
};

/** Several changes of one kind in a row, as one line that opens. */
const RunCard: React.FC<{ text: string; batches: ProposalBatch[]; children: React.ReactNode }> = ({ text, batches, children }) => {
  const [opened, setOpened] = useState(false);
  const state = changeState(batches[0]);
  const { icon: StateIcon, tone } = STATE_LOOK[state];
  return (
    <li className="rounded-control border border-studio-800">
      <button
        type="button"
        aria-expanded={opened}
        onClick={() => setOpened(!opened)}
        className="w-full flex items-start gap-2.5 px-2.5 py-2 text-left rounded-control hover:bg-studio-800/60"
      >
        <span title={STATE_WORD[state]} className={cn("mt-px h-5 w-5 shrink-0 inline-flex items-center justify-center rounded-full", tone)}>
          <StateIcon className="h-3 w-3" aria-hidden />
          <span className="sr-only">{STATE_WORD[state]}: </span>
        </span>
        <span className={cn("min-w-0 flex-1 text-body wrap-break-word", state === "accepted" ? "text-studio-100" : "text-studio-400")}>{text}</span>
        <span className="mt-0.5 shrink-0 text-meta text-studio-500">{since(batches[0].decidedAt ?? batches[0].createdAt)}</span>
        <ChevronDown className={cn("mt-1 h-3.5 w-3.5 shrink-0 text-studio-500 transition-transform", opened && "rotate-180")} aria-hidden />
      </button>
      {opened && <ul className="space-y-1.5 px-2 pb-2">{children}</ul>}
    </li>
  );
};

/// What connected agents propose: batches of cuts and timeline edits with their reasons, to
/// accept (one undo step each), reject or undo. Not a chat: the agent is talked to in its own app.
export const AgentPanel: React.FC = () => {
  const proposals = useAgentStore((s) => s.proposals);
  const status = useAgentStore((s) => s.status);
  const setProposals = useAgentStore((s) => s.setProposals);
  const setStatus = useAgentStore((s) => s.setStatus);
  const openSettings = useSettingsWindow((s) => s.openSettings);
  const openedProject = useProjectStore((s) => s.openedProject);
  const applyOpenedProject = useProjectStore((s) => s.applyOpenedProject);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);

  const batches = proposals?.batches ?? [];
  const runs = useMemo(() => inRuns(inOrder(batches)), [batches]);

  const run = async (work: () => Promise<ProposalOutcome | void>, done: string) => {
    setBusy(true);
    setError(null);
    setNotice(null);
    const handle = useProjectStore.getState().openedProject?.projectHandle;
    try {
      const outcome = await work();
      // Another project was opened meanwhile: its panel has nothing to say about this one.
      if (useProjectStore.getState().openedProject?.projectHandle !== handle) return;
      if (outcome) {
        if (outcome.project) applyOpenedProject(outcome.project);
        setProposals(outcome.proposals);
      }
      if (outcome?.proposals.warning) setError(outcome.proposals.warning);
      else setNotice(done);
    } catch (err) {
      if (useProjectStore.getState().openedProject?.projectHandle !== handle) return;
      setError(errorMessage(err));
      void useAgentStore.getState().refresh();
    } finally {
      setBusy(false);
    }
  };

  /** The batches shown are the open project's: only then do their ids name its batches. */
  const shownHere = proposals?.projectHandle === openedProject?.projectHandle;

  const accept = (batch: ProposalBatch, itemIds: string[] | null) => {
    if (!openedProject || !shownHere) return;
    void run(
      () => api.proposalAccept(openedProject.projectHandle, openedProject.revision, batch.id, itemIds, true),
      batch.kind === "stock"
        ? "Downloaded and imported. Undo takes the import back."
        : batch.kind === "rule"
        ? `Added the rule to ${batch.preset}'s rules, or to its copy when ${batch.preset} is built in (the batch says which). Edit them in the Library to take it back.`
        : "Done. Undo takes it back.",
    );
  };
  const reject = (batch: ProposalBatch) => {
    if (!openedProject || !shownHere) return;
    void run(async () => {
      setProposals(await api.proposalReject(openedProject.projectHandle, batch.id, null, true));
    }, "Not accepted. Nothing changed.");
  };
  const undo = (batch: ProposalBatch) => {
    if (!openedProject || !shownHere) return;
    void run(
      () => api.proposalUndo(openedProject.projectHandle, openedProject.revision, batch.id),
      batch.kind === "action" ? "Taken back." : "Taken back; it waits for you again.",
    );
  };

  const lastRun = shownHere ? proposals?.lastRun : undefined;
  const undoRun = () => {
    if (!openedProject || !lastRun) return;
    void run(
      () => api.proposalUndoRun(openedProject.projectHandle, openedProject.revision),
      `Undid ${lastRun.agent}'s run (${lastRun.changes} change${lastRun.changes === 1 ? "" : "s"}). Undo brings it back.`,
    );
  };

  const connected = status?.connected ?? [];
  const detail = !status?.enabled
    ? "Agents off"
    : connected.length === 0
      ? "No agent connected"
      : connected.join(", ");

  return (
    <div className="h-full flex flex-col min-h-0 bg-studio-900">
      <TopBar
        title={
          <>
            Agent <span className="ml-1 font-normal text-meta text-studio-500">{detail}</span>
          </>
        }
        icon={Bot}
        actions={
          <>
            <Switch
              checked={!!status?.autopilot}
              disabled={!status}
              onChange={(autopilot) =>
                void api
                  .mcpSetAutopilot(autopilot)
                  .then(setStatus)
                  .catch((err) => setError(errorMessage(err)))
              }
              label={<span className="text-meta">Autopilot</span>}
              title="Apply agents' proposals as they arrive, without waiting for you. Each stays here to undo."
            />
            <IconButton icon={Settings2} size="sm" label="AI agents…" onClick={() => openSettings("agents")} />
          </>
        }
      />
      {error && (
        <Notice tone="danger" onDismiss={() => setError(null)}>
          {error}
        </Notice>
      )}
      {notice && !error && <Notice onDismiss={() => setNotice(null)}>{notice}</Notice>}
      {status?.autopilot && (
        <Notice tone="suggest">Autopilot is on: proposals are applied as they arrive.</Notice>
      )}
      <AgentStatus onError={setError} />

      <div data-agent-list className="relative flex-1 min-h-0 overflow-y-auto p-3 space-y-2.5">
      <AgentSteps />
      <PlanChecklist />
      {openedProject && lastRun && (
        <div className="rounded-control border border-studio-800 bg-studio-850 px-2.5 py-2">
          <div className="flex items-center gap-2">
            <div className="min-w-0 text-meta">
              <p className="text-studio-200 truncate" title={lastRun.agent}>
                Last run by {lastRun.agent}
              </p>
              <p className="text-studio-500">
                {lastRun.changes} change{lastRun.changes === 1 ? "" : "s"} ·{" "}
                {lastRun.undone ? (lastRun.blockedBy ? "undone" : "undone; Undo brings it back") : since(lastRun.endedAt)}
              </p>
            </div>
            {lastRun.canUndo && (
              <Button
                size="sm"
                variant="secondary"
                icon={Undo2}
                disabled={busy}
                onClick={undoRun}
                className="ml-auto shrink-0"
                title="Takes back everything it changed as one step; Undo brings it back"
              >
                Undo the run
              </Button>
            )}
          </div>
          {!lastRun.canUndo && !lastRun.undone && lastRun.blockedBy && (
            <p className="mt-1 text-meta text-studio-500">
              {lastRun.blockedBy} came after it, so it can&rsquo;t be undone in one step. Undo that first.
            </p>
          )}
        </div>
      )}

      <ul className="space-y-2.5">
        {!openedProject ? (
          <li>
            <EmptyState className="m-0">Open a project to see what agents propose.</EmptyState>
          </li>
        ) : runs.length === 0 ? (
          <li>
            {!status?.enabled ? (
              <EmptyState className="m-0" action={{ label: "Set up agents", icon: Bot, onClick: () => openSettings("agents") }}>
                Your own AI agent proposes edits here.
                <Help>Let an AI agent you already use (Claude, Codex, …) read this project and propose cuts and edits here.</Help>
              </EmptyState>
            ) : (
              <EmptyState className="m-0">
                Nothing yet.
                <Help>
                  Ask your agent, for example: "Clean up the open Aero Studio project: mouth noises, silences, fillers and zooms." Everything it does is listed here, each with Undo.
                </Help>
              </EmptyState>
            )}
          </li>
        ) : (
          runs.map((run) => {
            const cards = run.batches.map((batch) => (
              <BatchCard key={batch.id} batch={batch} busy={busy} onAccept={accept} onReject={reject} onUndo={undo} />
            ));
            return run.text === null ? cards : <RunCard key={run.batches[run.batches.length - 1].id} text={run.text} batches={run.batches}>{cards}</RunCard>;
          })
        )}
      </ul>
      </div>
    </div>
  );
};
