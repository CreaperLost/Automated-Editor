import React, { useEffect, useState } from "react";
import { Check, Loader2, Plus, Trash2, X } from "lucide-react";
import { useProjectStore } from "../../stores/projectStore";
import { api } from "../../lib/ipc";
import { draftsOf, momentAt, partsToPlace, playsAt, type PartDraft } from "../../lib/parts";
import type { MediaMoment, PartKind, PartsPlaced } from "../../lib/types";
import { errorMessage } from "../../lib/format";
import { BottomBar, Button, EmptyState, Help, IconButton, Segmented, Summary } from "../ui";
import { formatChapterTime } from "./ChaptersPanel";

const KIND_NAMES: Record<PartKind, string> = { myth: "Myth", mission: "Mission", step: "Step" };

/// The video's parts (AUTO-4): say where each starts and where it is answered, then the app
/// places what the preset gives it. The agent fills the same list.
export const PartsList: React.FC<{ seek: (us: number) => void }> = ({ seek }) => {
  const project = useProjectStore((s) => s.openedProject);
  const applyOpenedProject = useProjectStore((s) => s.applyOpenedProject);
  const [drafts, setDrafts] = useState<PartDraft[]>([]);
  const [changed, setChanged] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string>();
  const [placedNow, setResult] = useState<PartsPlaced>();

  // Not where they play: a cut elsewhere must not throw away a list being written.
  const saved = JSON.stringify(project?.parts ?? [], (key, value) => (key === "editedUs" ? undefined : value));
  // Another project, an undo or the agent's own list: show what is there now.
  useEffect(() => {
    setDrafts(draftsOf(project?.parts ?? []));
    setChanged(false);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [project?.projectHandle, saved]);
  useEffect(() => setResult(undefined), [project?.projectHandle]);

  if (!project) return null;
  const kinds = project.partKinds ?? [];
  // What the last run said holds until the edit changes (an undo takes it all back).
  const result = placedNow?.project.revision === project.revision ? placedNow : undefined;
  const edit = (next: PartDraft[]) => {
    setDrafts(next);
    setChanged(true);
    setResult(undefined);
    setError(undefined);
  };
  const change = (key: string, patch: Partial<PartDraft>) => edit(drafts.map((d) => (d.key === key ? { ...d, ...patch } : d)));

  const here = (): MediaMoment | null => {
    const at = momentAt(project, useProjectStore.getState().currentTimeUs);
    if (!at) setError("Move the playhead onto a recording first.");
    return at;
  };
  const add = (kind: PartKind) => {
    const at = here();
    if (at) edit([...drafts, { key: `new-${Date.now().toString(36)}`, kind, title: "", at, answers: [] }]);
  };
  const answer = (draft: PartDraft, isTrue: boolean) => {
    const at = here();
    if (at) change(draft.key, { answers: [...draft.answers, { at, isTrue }] });
  };

  const place = async () => {
    const { parts, cut } = partsToPlace(project, drafts);
    if (cut.length > 0) {
      setError(`Where "${cut[0] || "a part"}" starts was cut. Remove it, or add it again where it starts now.`);
      return;
    }
    setBusy(true);
    setError(undefined);
    try {
      const placed = await api.projectPartsPlace(project.projectHandle, project.revision, parts);
      applyOpenedProject(placed.project);
      setResult(placed);
      setChanged(false);
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setBusy(false);
    }
  };

  const order = [...drafts].sort((a, b) => (playsAt(project, a.at) ?? Infinity) - (playsAt(project, b.at) ?? Infinity));
  const unnamed = drafts.some((d) => !d.title.trim());
  const said = result ? [...result.parts.flatMap((p) => p.notes.map((n) => `${p.label}: ${n}`)), ...result.notes] : [];
  const count = result?.parts.reduce((n, p) => n + p.pieces.length, 0) ?? 0;

  return (
    <div className="flex min-h-full flex-col">
      <div className="flex-1 space-y-2 p-2">
        {error && (
          <p role="alert" className="text-meta text-danger-fg bg-danger/10 border border-danger/30 rounded-control p-2">
            {error}
          </p>
        )}
        {kinds.map((kind) => (
          <Button key={kind} size="sm" variant="secondary" icon={Plus} disabled={busy} onClick={() => add(kind)} title="Add one that starts where the playhead is">
            {KIND_NAMES[kind]} starts here
          </Button>
        ))}
        {drafts.length === 0 && (
          <EmptyState>
            No parts yet.
            <Help>
              Move the playhead to where a myth starts and press the button, then mark where it is answered. The app then places its title, card,
              verdict, sounds and chapter. Your agent can fill this list too.
            </Help>
          </EmptyState>
        )}
        <ul className="space-y-2" aria-label="Parts">
          {order.map((draft) => {
            const at = playsAt(project, draft.at);
            return (
              <li key={draft.key} className="space-y-1.5 rounded-control border border-studio-700 bg-studio-900 p-2">
                <div className="flex items-center gap-1.5">
                  <button
                    type="button"
                    disabled={at === null}
                    onClick={() => at !== null && seek(at)}
                    title={at === null ? "This moment was cut" : "Jump here"}
                    className={`shrink-0 font-mono text-meta ${at === null ? "text-studio-600 line-through" : "text-accent-fg"}`}
                  >
                    {at === null ? "cut" : formatChapterTime(at)}
                  </button>
                  <span className="shrink-0 text-meta text-studio-400">
                    {KIND_NAMES[draft.kind]}
                    {draft.number ? ` #${draft.number}` : ""}
                  </span>
                  <input
                    aria-label="What it says"
                    placeholder="What it says, in a short line"
                    value={draft.title}
                    maxLength={100}
                    disabled={busy}
                    onChange={(e) => change(draft.key, { title: e.target.value })}
                    onKeyDown={(e) => {
                      e.stopPropagation();
                      if (e.key === "Enter") e.currentTarget.blur();
                    }}
                    className="min-w-0 flex-1 rounded-sm border border-studio-700 bg-transparent px-1 py-0.5 text-studio-100 outline-hidden focus:border-accent-hover"
                  />
                  <IconButton
                    icon={Trash2}
                    size="sm"
                    label={`Remove ${draft.title || "this part"}`}
                    disabled={busy}
                    onClick={() => edit(drafts.filter((d) => d.key !== draft.key))}
                  />
                </div>
                {draft.answers.map((a, n) => {
                  const when = playsAt(project, a.at);
                  return (
                    <div key={n} className="flex flex-wrap items-center gap-1.5 pl-2 text-meta">
                      <button
                        type="button"
                        disabled={when === null}
                        onClick={() => when !== null && seek(when)}
                        className={`font-mono ${when === null ? "text-studio-600 line-through" : "text-accent-fg"}`}
                      >
                        {when === null ? "cut" : formatChapterTime(when)}
                      </button>
                      <Segmented<"busted" | "confirmed">
                        label="The answer"
                        size="sm"
                        value={a.isTrue ? "confirmed" : "busted"}
                        onChange={(v) => change(draft.key, { answers: draft.answers.map((b, m) => (m === n ? { ...b, isTrue: v === "confirmed" } : b)) })}
                        options={[
                          { value: "busted", label: "Busted" },
                          { value: "confirmed", label: "Confirmed" },
                        ]}
                      />
                      <IconButton
                        icon={X}
                        size="sm"
                        label="Remove this answer"
                        disabled={busy}
                        onClick={() => change(draft.key, { answers: draft.answers.filter((_, m) => m !== n) })}
                      />
                    </div>
                  );
                })}
                {draft.kind === "myth" && (
                  <div className="flex flex-wrap gap-1.5 pl-2">
                    <Button size="sm" variant="ghost" icon={X} disabled={busy} onClick={() => answer(draft, false)} title="It is answered where the playhead is">
                      Busted here
                    </Button>
                    <Button size="sm" variant="ghost" icon={Check} disabled={busy} onClick={() => answer(draft, true)} title="It is answered where the playhead is">
                      Confirmed here
                    </Button>
                  </div>
                )}
              </li>
            );
          })}
        </ul>
        {said.length > 0 && (
          <ul aria-label="What to know" className="list-disc space-y-1 pl-5 text-meta text-studio-400">
            {said.map((line, n) => (
              <li key={n}>{line}</li>
            ))}
          </ul>
        )}
      </div>
      {(drafts.length > 0 || changed) && (
        <div className="sticky bottom-0 bg-studio-900">
          <BottomBar>
          <Summary className="flex-1">
            {busy
              ? "Placing them…"
              : result
                ? `${count} ${count === 1 ? "piece" : "pieces"} on the timeline. Undo takes them back.`
                : unnamed
                  ? "Give each part its line first."
                  : changed
                    ? "What you changed by hand stays."
                    : "Placed."}
          </Summary>
          <Button size="sm" variant="primary" icon={busy ? Loader2 : Check} disabled={busy || !changed || unnamed} onClick={() => void place()}>
            Place them
          </Button>
          </BottomBar>
        </div>
      )}
    </div>
  );
};
