import React, { useEffect, useMemo, useState } from "react";
import { createPortal } from "react-dom";
import { Globe, Plus, Search } from "lucide-react";
import { api } from "../../lib/ipc";
import type { PresetView, ToolGroup } from "../../lib/types";
import { presetGroups } from "../../lib/presetList";
import { useProjectStore } from "../../stores/projectStore";
import { Badge, Button, DialogBackdrop, Switch, cn } from "../ui";
import { presetsChanged, usePresets } from "../presets/usePresets";
import { useSettingsWindow } from "../../stores/settingsWindowStore";
import { PresetEditPage } from "./PresetEditPage";
import { RemovedList } from "./RemovedList";

const day = (iso: string | undefined) => {
  if (!iso) return undefined;
  const at = new Date(iso);
  return Number.isNaN(at.getTime()) ? undefined : at.toLocaleDateString(undefined, { day: "numeric", month: "short", year: "numeric" });
};

/// Presets, a page of Settings (UI-15): every preset by kind, with its description, version and
/// when it last changed; search; New preset; and, under the list, what the agent can do in the
/// app, in plain-word groups. A row opens the preset's edit page (UI-16).
export const PresetsPage: React.FC<{ onError: (message: string) => void }> = ({ onError }) => {
  const project = useProjectStore((s) => s.openedProject);
  const view = usePresets(project?.projectHandle, project?.revision);
  const [query, setQuery] = useState("");
  const editing = useSettingsWindow((s) => s.preset);
  const openPreset = useSettingsWindow((s) => s.openPreset);
  const [notice, setNotice] = useState<string>();
  const [creating, setCreating] = useState(false);
  const [tools, setTools] = useState<ToolGroup[]>();
  const [toolNames, setToolNames] = useState(false);

  useEffect(() => {
    void api
      .agentTools()
      .then(setTools)
      .catch((err) => onError(String(err)));
  }, [onError]);

  const presets = useMemo(() => view?.presets ?? [], [view]);
  const groups = useMemo(() => presetGroups(presets, query), [presets, query]);
  const open = (name: string | null) => {
    if (name !== editing) setNotice(undefined);
    openPreset(name);
  };

  if (editing) {
    const preset = presets.find((p) => p.name.toLowerCase() === editing.toLowerCase());
    if (!preset) {
      return (
        <div className="space-y-3 text-label text-studio-400">
          <p>Opening {editing}…</p>
          <Button size="sm" variant="ghost" onClick={() => open(null)}>
            All presets
          </Button>
        </div>
      );
    }
    return (
      <PresetEditPage
        key={preset.name}
        preset={preset}
        presets={presets}
        tools={tools}
        projectPreset={view?.projectPreset ?? null}
        newer={view?.newer?.[preset.name]}
        onOpen={open}
        notice={notice}
        onNotice={setNotice}
        onError={onError}
      />
    );
  }

  return (
    <div className="space-y-5 text-label">
      <p className="text-studio-400">
        A preset is what the app and your agent do for one kind of video: its settings, the agent&apos;s method and your
        rules. Click one to read or change when to use it, its method and your rules.
      </p>

      <div className="flex items-center gap-2">
        <label className="relative flex-1 min-w-0">
          <Search className="absolute left-2 top-1/2 -translate-y-1/2 w-3.5 h-3.5 text-studio-500" aria-hidden />
          <input
            type="search"
            aria-label="Search presets"
            placeholder="Search by name or description"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            className="ui-field w-full pl-7"
          />
        </label>
        <Button size="sm" variant="primary" icon={Plus} onClick={() => setCreating(true)} disabled={!view}>
          New preset
        </Button>
      </div>

      {view && groups.length === 0 && <p className="text-studio-500">No preset matches “{query.trim()}”.</p>}
      {groups.map(({ kind, presets: rows }) => {
        return (
          <section key={kind} className="space-y-1.5">
            <h3 className="text-label font-semibold text-studio-300">{kind}</h3>
            <ul aria-label={kind} className="divide-y divide-studio-800/60 rounded-control border border-studio-800">
              {rows.map((p) => {
                const changed = day(p.preset.savedAt);
                return (
                  <li key={p.name}>
                    <button
                      type="button"
                      onClick={() => open(p.name)}
                      className="w-full flex items-start gap-3 px-3 py-2 text-left hover:bg-studio-850 focus-visible:bg-studio-850 outline-hidden"
                    >
                      <span className="min-w-0 flex-1">
                        <span className="flex items-center gap-2">
                          <span className="font-medium text-studio-100 truncate">{p.name}</span>
                          {p.name === view?.projectPreset && <Badge tone="accent">This video</Badge>}
                          {view?.newer?.[p.name] && <Badge tone="suggest">{view.newer[p.name].builtin} is newer</Badge>}
                        </span>
                        <span className="block text-meta text-studio-400 line-clamp-2">{p.preset.description}</span>
                      </span>
                      <span className="shrink-0 text-right text-meta text-studio-500">
                        <span className="block">{p.builtin ? "Built in" : `Version ${p.preset.version ?? 1}`}</span>
                        {changed && <span className="block">{changed}</span>}
                      </span>
                    </button>
                  </li>
                );
              })}
            </ul>
          </section>
        );
      })}

      {!!view?.removed?.length && (
        <RemovedList
          noun="presets"
          removed={view.removed}
          onBringBack={(id) =>
            api
              .presetBringBack(id)
              .then((back) => {
                presetsChanged();
                setNotice(undefined);
                open(back.name);
              })
              .catch((err) => onError(String(err)))
          }
        />
      )}

      <section className="space-y-2 pt-1">
        <div className="flex items-center justify-between gap-3">
          <h3 className="text-label font-semibold text-studio-300">What the agent can do</h3>
          <Switch checked={toolNames} onChange={setToolNames} label="Show tool names" />
        </div>
        <p className="text-meta text-studio-400">
          Every preset&apos;s method uses these. Actions marked online send data to a service you set up in Accounts.
        </p>
        {tools?.map((group) => (
          <details key={group.group} className="group rounded-control border border-studio-800">
            <summary className="flex items-center justify-between gap-2 px-3 py-1.5 cursor-pointer select-none text-studio-200">
              <span>{group.group}</span>
              <span className="text-meta text-studio-500">{group.tools.length}</span>
            </summary>
            <ul className="divide-y divide-studio-800/60 border-t border-studio-800">
              {group.tools.map((tool) => (
                <li key={tool.name} className="flex items-start gap-2 px-3 py-1.5 text-meta">
                  {toolNames && <span className="w-28 sm:w-36 shrink-0 font-mono text-studio-300 break-all">{tool.name}</span>}
                  <span className="min-w-0 flex-1 text-studio-400">{tool.summary}</span>
                  {tool.online && (
                    <span className="shrink-0 inline-flex items-center gap-1 text-studio-500" title="Goes online">
                      <Globe className="w-3 h-3" aria-hidden /> online
                    </span>
                  )}
                </li>
              ))}
            </ul>
          </details>
        ))}
      </section>

      {creating &&
        createPortal(
          <NewPresetDialog
            presets={presets}
            onClose={() => setCreating(false)}
            onSaved={(name) => {
              setCreating(false);
              presetsChanged();
              setQuery("");
              // Open the new one, so its method and rules can be written straight away.
              open(name);
            }}
            onError={onError}
          />,
          document.body,
        )}
    </div>
  );
};

/** A new preset: a name and the preset it starts as a copy of. */
const NewPresetDialog: React.FC<{
  presets: PresetView[];
  onClose: () => void;
  onSaved: (name: string) => void;
  onError: (message: string) => void;
}> = ({ presets, onClose, onSaved, onError }) => {
  const [name, setName] = useState("");
  const [from, setFrom] = useState(presets[0]?.name ?? "");
  const trimmed = name.trim();
  const clash = presets.some((p) => p.name.toLowerCase() === trimmed.toLowerCase());
  const source = presets.find((p) => p.name === from);
  const save = () => {
    if (!trimmed || clash || !source) return;
    // The copy starts as its own first version, not approved on any edit.
    const { version: _version, savedAt: _savedAt, approved: _approved, ...preset } = source.preset;
    void api
      .presetSave({ name: trimmed, previous: null, preset, method: source.method, rules: source.rules }, source.name)
      .then(() => onSaved(trimmed))
      .catch((err) => onError(String(err)));
  };
  return (
    <DialogBackdrop onClose={onClose} selectable>
      <form
        role="dialog"
        aria-modal="true"
        aria-label="New preset"
        className="w-full max-w-sm flex flex-col gap-3 rounded-panel border border-studio-700 bg-studio-900 shadow-dialog p-4"
        onSubmit={(event) => {
          event.preventDefault();
          save();
        }}
        onKeyDown={(event) => {
          if (event.key === "Escape") onClose();
        }}
      >
        <h2 className="text-body font-semibold text-studio-100">New preset</h2>
        <p className="text-label text-studio-400 leading-relaxed">
          It starts as a copy of another preset: its settings, method and rules. Any project can follow it.
        </p>
        <input
          autoFocus
          aria-label="Preset name"
          placeholder="Name, e.g. Gaming"
          maxLength={40}
          value={name}
          onChange={(e) => setName(e.target.value)}
          className="ui-field"
        />
        <label className="flex items-center gap-2 text-label text-studio-400">
          <span className="shrink-0">Start from</span>
          <select aria-label="Start from" value={from} onChange={(e) => setFrom(e.target.value)} className={cn("ui-field flex-1")}>
            {presets.map((p) => (
              <option key={p.name} value={p.name}>
                {p.name}
              </option>
            ))}
          </select>
        </label>
        {clash && <p className="text-meta text-danger-fg">There is already a preset of that name.</p>}
        <div className="flex justify-end gap-2">
          <Button type="button" variant="ghost" onClick={onClose}>
            Cancel
          </Button>
          <Button type="submit" variant="primary" disabled={!trimmed || clash || !source}>
            Make it
          </Button>
        </div>
      </form>
    </DialogBackdrop>
  );
};
