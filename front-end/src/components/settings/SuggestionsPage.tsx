import React, { useCallback, useEffect, useState } from "react";
import { Check, X } from "lucide-react";
import { api } from "../../lib/ipc";
import type { Suggestion, SuggestionsView } from "../../lib/types";
import { useProjectStore } from "../../stores/projectStore";
import { useSettingsWindow } from "../../stores/settingsWindowStore";
import { Badge, Button } from "../ui";
import { presetsChanged } from "../presets/usePresets";
import { stylesChanged } from "../graphics/graphicsEvents";

const day = (iso: string | undefined) => {
  if (!iso) return "";
  const at = new Date(iso);
  return Number.isNaN(at.getTime()) ? "" : at.toLocaleDateString(undefined, { day: "numeric", month: "short" });
};

const who = (s: Suggestion) => (s.by === "app" ? "Found by the app" : `Suggested by ${s.by}`);

/// Suggestions, a page of Settings (LOOP-1): changes to presets and styles learned from what the
/// user corrected in several videos. Each waits for Accept or Skip; nothing changes before. A
/// skipped one never comes back. Accepted and skipped ones are listed under them.
export const SuggestionsPage: React.FC<{ onError: (message: string) => void }> = ({ onError }) => {
  const recent = useProjectStore((s) => s.recentProjects);
  const applyOpenedProject = useProjectStore((s) => s.applyOpenedProject);
  const openPreset = useSettingsWindow((s) => s.openPreset);
  const openStyle = useSettingsWindow((s) => s.openStyle);
  const [view, setView] = useState<SuggestionsView>();
  const [read, setRead] = useState(0);
  const [busy, setBusy] = useState<string>();

  useEffect(() => {
    let live = true;
    void api
      .suggestions(recent)
      .then((next) => {
        if (!live) return;
        setView(next);
        setRead(next.projects);
      })
      .catch((err) => onError(String(err)));
    return () => {
      live = false;
    };
  }, [recent, onError]);

  const decide = useCallback(
    async (s: Suggestion, accept: boolean) => {
      setBusy(s.id);
      try {
        const next = accept ? await api.suggestionAccept(s.id) : await api.suggestionSkip(s.id);
        setView(next);
        if (accept) {
          if (s.kind === "preset") presetsChanged();
          else stylesChanged();
          if (next.project) await applyOpenedProject(next.project);
        }
      } catch (err) {
        onError(String(err));
      } finally {
        setBusy(undefined);
      }
    },
    [applyOpenedProject, onError],
  );

  if (!view) return <p className="text-label text-studio-400">Reading your videos…</p>;
  const open = (s: Suggestion) => (s.kind === "preset" ? openPreset(s.savedIn ?? s.name) : openStyle(s.savedIn ?? s.name));

  return (
    <div className="space-y-3 text-label">
      <p className="text-meta text-studio-400">
        Changes learned from what you corrected in more than one video
        {read > 0 ? ` (${read} read)` : ""}. Nothing changes until you accept it. A skipped one is never suggested
        again.
      </p>
      {view.waiting.length === 0 ? (
        <p className="rounded-control border border-studio-800 px-3 py-3 text-studio-400">
          Nothing to suggest yet. When you change the same setting, or turn down the same kind of cut, in two videos, it
          shows here.
        </p>
      ) : (
        <ul aria-label="Waiting suggestions" className="space-y-2">
          {view.waiting.map((s) => (
            <li key={s.id} className="rounded-control border border-studio-700 bg-studio-850/40 px-3 py-2 space-y-1.5">
              <div className="flex flex-wrap items-center gap-2">
                <Badge tone="suggest">{s.kind === "preset" ? "Preset" : "Style"}</Badge>
                <span className="font-medium text-studio-100">{s.name}</span>
                <span className="text-meta text-studio-500">
                  {who(s)} · {day(s.createdAt)}
                </span>
              </div>
              <ul className="space-y-0.5 text-studio-200">
                {s.lines.map((line) => (
                  <li key={line}>{line}</li>
                ))}
              </ul>
              <p className="text-meta text-studio-400">
                {s.why}
                {s.projects.length > 0 ? ` Videos: ${s.projects.join(", ")}.` : ""}
              </p>
              <div className="flex gap-2 pt-0.5">
                <Button size="sm" variant="primary" icon={Check} disabled={!!busy} onClick={() => void decide(s, true)}>
                  Accept
                </Button>
                <Button size="sm" variant="ghost" icon={X} disabled={!!busy} onClick={() => void decide(s, false)}>
                  Skip
                </Button>
              </div>
            </li>
          ))}
        </ul>
      )}
      {view.decided.length > 0 && (
        <details className="rounded-control border border-studio-800">
          <summary className="flex items-center justify-between gap-2 px-3 py-1.5 cursor-pointer select-none text-studio-300">
            <span>Decided</span>
            <span className="text-meta text-studio-500">{view.decided.length}</span>
          </summary>
          <ul aria-label="Decided suggestions" className="divide-y divide-studio-800/60 border-t border-studio-800">
            {view.decided.map((s) => (
              <li key={s.id} className="flex items-center gap-3 px-3 py-1.5">
                <span className="min-w-0 flex-1">
                  <span className="block truncate text-studio-200">{s.lines.join("; ")}</span>
                  <span className="block text-meta text-studio-500">
                    {s.state === "accepted" ? `Accepted into ${s.savedIn ?? s.name}` : `Skipped (${s.name})`} ·{" "}
                    {day(s.decidedAt)}
                  </span>
                </span>
                {s.state === "accepted" && (
                  <Button size="sm" variant="ghost" onClick={() => open(s)}>
                    Open
                  </Button>
                )}
              </li>
            ))}
          </ul>
        </details>
      )}
    </div>
  );
};
