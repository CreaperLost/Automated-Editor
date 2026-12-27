import React, { useMemo, useState } from "react";
import { ChevronLeft, Layers, RotateCcw, Trash2, Wrench } from "lucide-react";
import { version as appVersion } from "../../../package.json";
import { api } from "../../lib/ipc";
import type { PresetNewer, PresetView, ToolGroup } from "../../lib/types";
import { LIMIT_KEYS, blocks, cannotSave, changed, copyName, saveInput, textOf, type Inline, type Limits, type Names, type PresetText } from "../../lib/presetText";
import { useProjectStore } from "../../stores/projectStore";
import { Badge, Button, Notice, Segmented, Switch, cn } from "../ui";
import { GraphicKindsEditor } from "./GraphicKindsEditor";
import { presetsChanged } from "../presets/usePresets";

const day = (iso: string | undefined) => {
  if (!iso) return undefined;
  const at = new Date(iso);
  return Number.isNaN(at.getTime()) ? undefined : at.toLocaleDateString(undefined, { day: "numeric", month: "short", year: "numeric" });
};

/// A preset's edit page (UI-16), opened from a row of the Presets page: when to use it, the
/// agent's method (read with other presets and app passes as chips, or edited as Markdown) and
/// the user's own rules under it. A user's preset saves as a new version and can be deleted; a
/// built-in is never written over: it shows the version it shipped with, Take back returns to
/// the shipped text, and Save makes a new preset.
export const PresetEditPage: React.FC<{
  preset: PresetView;
  presets: PresetView[];
  tools: ToolGroup[] | undefined;
  /** The preset the open project follows. */
  projectPreset: string | null;
  /** What its built-in changed since it was copied (ORG-2). */
  newer?: PresetNewer;
  onOpen: (name: string | null) => void;
  /** The line after a save; kept by the Presets page, as a save as new opens the new preset. */
  notice: string | undefined;
  onNotice: (line: string | undefined) => void;
  onError: (message: string) => void;
}> = ({ preset, presets, tools, projectPreset, newer, onOpen, notice, onNotice: setNotice, onError }) => {
  const applyOpenedProject = useProjectStore((s) => s.applyOpenedProject);
  const [text, setText] = useState<PresetText>(() => textOf(preset));
  const [mode, setMode] = useState<"read" | "edit">(preset.method.trim() ? "read" : "edit");
  const taken = presets.map((p) => p.name);
  const [asName, setAsName] = useState(() => copyName(preset.name, taken));
  const [leaving, setLeaving] = useState(false);
  const [deleting, setDeleting] = useState(false);
  const [busy, setBusy] = useState(false);

  const names: Names = useMemo(
    () => ({
      presets: presets.map((p) => p.name).filter((n) => n !== preset.name),
      passes: (tools ?? []).flatMap((g) => g.tools.map((t) => t.name)),
    }),
    [presets, preset.name, tools],
  );
  const describe = useMemo(() => {
    const lines = new Map<string, string>();
    for (const p of presets) lines.set(`preset:${p.name}`, p.preset.description);
    for (const g of tools ?? []) for (const t of g.tools) lines.set(`pass:${t.name}`, `${g.group}: ${t.summary}`);
    return lines;
  }, [presets, tools]);

  const dirty = changed(preset, text);
  const blocked = cannotSave(preset, text, asName, taken);
  const edit = (part: Partial<PresetText>) => {
    setNotice(undefined);
    setText((now) => ({ ...now, ...part }));
  };

  /** The open project follows `name` instead (one undo step), when it followed `from`. */
  const follow = (from: string, name: string) => {
    const now = useProjectStore.getState().openedProject;
    if (!now || projectPreset !== from) return Promise.resolve(false);
    return api.projectPresetSet(now.projectHandle, now.revision, name).then((next) => {
      applyOpenedProject(next);
      return true;
    });
  };

  const save = () => {
    if (blocked || busy) return;
    const input = saveInput(preset, text, asName);
    setBusy(true);
    void api
      .presetSave(input, preset.builtin ? preset.name : undefined)
      .then(async (saved) => {
        presetsChanged();
        if (preset.builtin) {
          // A copy of the video's own preset: the video follows the copy, as it did the original.
          const followed = await follow(preset.name, saved.name);
          onOpen(saved.name);
          setNotice(followed ? `Saved as ${saved.name}; this video follows it` : `Saved as ${saved.name}`);
        } else {
          setNotice(`Saved as version ${saved.preset.version ?? 1}`);
        }
      })
      .catch((err) => onError(String(err)))
      .finally(() => setBusy(false));
  };

  const remove = () => {
    setBusy(true);
    void api
      .presetRemove(preset.name)
      .then(async () => {
        presetsChanged();
        await follow(preset.name, "Tutorial");
        onOpen(null);
      })
      .catch((err) => onError(String(err)))
      .finally(() => setBusy(false));
  };

  /** Takes the built-in's changes: `parts`, or every one this preset didn't change itself. */
  const takeBuiltin = (parts?: string[]) => {
    if (!newer) return;
    setBusy(true);
    void api
      .presetTakeBuiltin(preset.name, parts)
      .then(({ preset: saved, taken }) => {
        presetsChanged();
        setText(textOf(saved));
        setNotice(`Took ${taken.join(", ").toLowerCase() || "nothing"} from ${newer.builtin}: version ${saved.preset.version ?? 1}`);
      })
      .catch((err) => onError(String(err)))
      .finally(() => setBusy(false));
  };

  const changedOn = day(preset.preset.savedAt);
  const area = "w-full resize-y ui-field py-1.5 font-mono text-meta leading-relaxed";

  return (
    <form
      className="space-y-4 text-label"
      aria-label={`${preset.name} preset`}
      onSubmit={(event) => {
        event.preventDefault();
        save();
      }}
      onKeyDown={(event) => {
        // Escape would close Settings and lose what was typed.
        if (event.key === "Escape" && dirty) {
          event.stopPropagation();
          event.nativeEvent.stopImmediatePropagation();
          setLeaving(true);
        }
      }}
    >
      <div className="flex items-center gap-2">
        <Button type="button" size="sm" variant="ghost" icon={ChevronLeft} onClick={() => (dirty ? setLeaving(true) : onOpen(null))}>
          All presets
        </Button>
      </div>

      {leaving && (
        <Notice
          tone="suggest"
          className="rounded-control border"
          action={
            <span className="flex gap-2">
              <Button type="button" size="sm" variant="ghost" onClick={() => setLeaving(false)}>
                Keep editing
              </Button>
              <Button type="button" size="sm" variant="danger" onClick={() => onOpen(null)}>
                Leave without saving
              </Button>
            </span>
          }
        >
          Your changes to {preset.name} are not saved.
        </Notice>
      )}

      <header className="flex flex-wrap items-start gap-x-3 gap-y-1">
        <h3 className="flex-1 min-w-0 text-heading text-studio-100 truncate">{preset.name}</h3>
        <span className="flex items-center gap-2 text-meta text-studio-500">
          {preset.name === projectPreset && <Badge tone="accent">This video</Badge>}
          {preset.builtin ? (
            <span>Built in · ships with Aero Studio {appVersion}</span>
          ) : (
            <span>
              Version {preset.preset.version ?? 1}
              {changedOn && ` · ${changedOn}`}
            </span>
          )}
        </span>
      </header>

      {newer && !preset.builtin && <NewerNotice newer={newer} busy={busy || dirty} onTake={takeBuiltin} />}

      <label className="block space-y-1">
        <span className="text-studio-300 font-medium">When to use it</span>
        <textarea
          aria-label="When to use it"
          rows={2}
          value={text.description}
          onChange={(e) => edit({ description: e.target.value })}
          className="w-full h-16 resize-y ui-field py-1.5 leading-snug"
        />
        <span className="block text-meta text-studio-500">Your agent reads this to pick the preset for a video.</span>
      </label>

      <LimitsFields limits={text.limits} onChange={(limits) => edit({ limits })} />

      <div className="flex items-center justify-between gap-2">
        <span className="text-studio-300 font-medium">Method, your rules and graphics</span>
        <Segmented
          size="sm"
          label="Show the text"
          value={mode}
          onChange={setMode}
          options={[
            { value: "read", label: "Read" },
            { value: "edit", label: "Edit" },
          ]}
        />
      </div>

      {mode === "read" ? (
        <>
          <section aria-label="Method" className="rounded-control border border-studio-800 px-3 py-2 space-y-2">
            {text.method.trim() ? (
              <Markdown text={text.method} names={names} describe={describe} />
            ) : (
              <p className="text-studio-500">No method yet: the agent follows only the app&apos;s rules.</p>
            )}
          </section>
          <section aria-label="Your rules" className="rounded-control border border-studio-800 px-3 py-2 space-y-2">
            <h4 className="text-studio-300 font-medium">Your rules: they win over the method</h4>
            {text.rules.trim() ? (
              <Markdown text={text.rules} names={names} describe={describe} />
            ) : (
              <p className="text-studio-500">None yet.</p>
            )}
          </section>
          <section aria-label="Graphics" className="rounded-control border border-studio-800 px-3 py-2 space-y-2">
            <h4 className="text-studio-300 font-medium">Graphics: what calls for each one</h4>
            {(text.kinds ?? []).length === 0 && (
              <p className="text-studio-500">No list of its own: your agent picks from every graphic.</p>
            )}
            <ul className="space-y-1.5">
              {(text.kinds ?? []).map((kind) => (
                <li key={kind.name} className="text-studio-400 leading-snug">
                  <span className="font-semibold text-studio-200">{kind.name}</span>: {kind.trigger || kind.job}
                  {!!kind.graphics?.length && <span className="block text-meta text-studio-500">{kind.graphics.join(", ")}</span>}
                </li>
              ))}
            </ul>
            <p className="text-meta text-studio-500">The video&apos;s style decides how they look.</p>
          </section>
        </>
      ) : (
        <>
          <label className="block space-y-1">
            <span className="text-studio-400">Method: the agent&apos;s steps and questions (Markdown)</span>
            <textarea aria-label="Method" rows={16} value={text.method} onChange={(e) => edit({ method: e.target.value })} className={cn(area, "h-[45vh] min-h-48")} />
          </label>
          <label className="block space-y-1">
            <span className="text-studio-400">Your rules: they win over the method</span>
            <textarea
              aria-label="Rules"
              rows={5}
              placeholder={"- Never cut the first sentence.\n- Keep pauses before a demo."}
              value={text.rules}
              onChange={(e) => edit({ rules: e.target.value })}
              className={cn(area, "h-32")}
            />
          </label>
          <GraphicKindsEditor of={text} onChange={(next) => edit(next({ kinds: text.kinds, playbook: text.playbook }))} />
        </>
      )}

      {preset.builtin && (
        <label className="flex flex-wrap items-center gap-2 text-studio-400">
          <span className="shrink-0">Built in, so it saves as a new preset:</span>
          <input
            aria-label="Name of the new preset"
            value={asName}
            maxLength={40}
            onChange={(e) => setAsName(e.target.value)}
            className="ui-field flex-1 min-w-40"
          />
        </label>
      )}

      {deleting && (
        <Notice
          tone="danger"
          className="rounded-control border"
          action={
            <span className="flex gap-2">
              <Button type="button" size="sm" variant="ghost" onClick={() => setDeleting(false)}>
                Keep it
              </Button>
              <Button type="button" size="sm" variant="danger" disabled={busy} onClick={remove}>
                Delete
              </Button>
            </span>
          }
        >
          Delete {preset.name} for every project?{" "}
          {preset.name === projectPreset ? "This video then follows Tutorial." : "Projects following it follow Tutorial."} You
          can bring it back from the list of presets.
        </Notice>
      )}

      <div className="flex flex-wrap items-center gap-2 pt-1 border-t border-studio-800">
        {!preset.builtin && (
          <Button type="button" size="sm" variant="ghost" icon={Trash2} disabled={busy} onClick={() => setDeleting(true)}>
            Delete
          </Button>
        )}
        <Button
          type="button"
          size="sm"
          variant="ghost"
          icon={RotateCcw}
          disabled={!dirty || busy}
          title={preset.builtin ? "Back to the text it ships with" : "Back to the last saved version"}
          onClick={() => {
            setText(textOf(preset));
            setNotice(undefined);
          }}
        >
          Take back
        </Button>
        <span className={cn("flex-1 text-right text-meta", notice ? "text-audio-fg" : "text-studio-500")}>
          {notice ?? (dirty || preset.builtin ? blocked : null)}
        </span>
        <Button type="submit" size="sm" variant="primary" disabled={!!blocked || busy}>
          {preset.builtin ? "Save as new" : "Save"}
        </Button>
      </div>
    </form>
  );
};

/** The built-in this preset was copied from changed since (ORG-2): what changed, and a button
 *  that takes it. A part changed here too stays as it is unless taken on its own. */
const NewerNotice: React.FC<{ newer: PresetNewer; busy: boolean; onTake: (parts?: string[]) => void }> = ({ newer, busy, onTake }) => {
  const theirs = newer.parts.filter((p) => !p.yours);
  const yours = newer.parts.filter((p) => p.yours);
  return (
    <section aria-label={`${newer.builtin} is newer`} className="space-y-2 rounded-control border border-accent/30 bg-accent/10 px-3 py-2">
      <p className="text-studio-200">
        <span className="font-medium text-accent-fg">{newer.builtin} has changed</span> since this preset was copied from it.
        {busy && " Save or take back your edits first."}
      </p>
      {theirs.length > 0 && (
        <div className="flex flex-wrap items-center gap-2">
          <span className="text-meta text-studio-400">New in {newer.builtin}: {theirs.map((p) => p.label).join(", ")}.</span>
          <Button type="button" size="sm" variant="primary" disabled={busy} onClick={() => onTake()}>
            Take {theirs.length === 1 ? "it" : "them"}
          </Button>
        </div>
      )}
      {yours.length > 0 && (
        <div className="space-y-1">
          <p className="text-meta text-studio-400">
            Changed in both, so yours is kept. Taking {newer.builtin}&apos;s loses your change:
          </p>
          <div className="flex flex-wrap gap-1.5">
            {yours.map((p) => (
              <Button key={p.part} type="button" size="sm" variant="ghost" disabled={busy} onClick={() => onTake([p.part])}>
                Take {p.label.toLowerCase()} from {newer.builtin}
              </Button>
            ))}
          </div>
        </div>
      )}
      <p className="text-meta text-studio-500">Each take is a new version, so you can go back to this one.</p>
    </section>
  );
};

/** A preset's Markdown, with other presets and app passes as chips. */
const LIMIT_FIELDS: { key: (typeof LIMIT_KEYS)[number]; label: string; unit: string; max: number }[] = [
  { key: "stickerGapS", label: "A sticker at most every", unit: "seconds", max: 600 },
  { key: "zoomsPerMinute", label: "Snap zooms and camera punches", unit: "a minute", max: 60 },
  { key: "memesPerMinute", label: "Meme clips", unit: "a minute", max: 60 },
];

/** How often the agent may place reactions. The app keeps these; what you place yourself is
 *  never limited. Empty is no limit. */
const LimitsFields: React.FC<{ limits: Limits; onChange: (limits: Limits) => void }> = ({ limits, onChange }) => (
  <fieldset className="space-y-1.5">
    <legend className="text-studio-300 font-medium">Limits for your agent</legend>
    <div className="flex flex-wrap gap-x-5 gap-y-2">
      {LIMIT_FIELDS.map((f) => (
        <label key={f.key} className="flex items-center gap-2 text-studio-400">
          <span>{f.label}</span>
          <input
            type="number"
            min={0}
            max={f.max}
            step={1}
            aria-label={`${f.label} (${f.unit})`}
            placeholder="none"
            value={limits[f.key] ?? ""}
            onChange={(e) => {
              const n = e.target.value === "" ? undefined : Number(e.target.value);
              onChange({ ...limits, [f.key]: n });
            }}
            className="ui-field w-20 py-1 text-right tabular-nums"
          />
          <span className="whitespace-nowrap text-meta text-studio-500">{f.unit}</span>
        </label>
      ))}
      <Switch
        checked={limits.freezeFrames !== false}
        onChange={(on) => onChange({ ...limits, freezeFrames: on ? undefined : false })}
        label="Freeze frames"
        title="The hype pass may hold the picture on its strongest shocks and fails."
      />
    </div>
    <span className="block text-meta text-studio-500">The app keeps these when your agent places things and says what it left out. Empty is no limit; what you place yourself is never limited.</span>
  </fieldset>
);

const Markdown: React.FC<{ text: string; names: Names; describe: Map<string, string> }> = ({ text, names, describe }) => {
  const shown = useMemo(() => blocks(text, names), [text, names]);
  const line = (parts: Inline[]) =>
    parts.map((part, i) => {
      switch (part.kind) {
        case "text":
          return <React.Fragment key={i}>{part.text}</React.Fragment>;
        case "bold":
          return (
            <strong key={i} className="font-semibold text-studio-100">
              {part.text}
            </strong>
          );
        case "code":
          return (
            <code key={i} className="font-mono text-meta text-studio-200 bg-studio-850 rounded-sm px-1">
              {part.text}
            </code>
          );
        case "preset":
          return (
            <Badge key={i} tone="accent" className="align-baseline" title={describe.get(`preset:${part.name}`)}>
              <Layers className="w-3 h-3" aria-hidden />
              {part.name}
            </Badge>
          );
        case "pass":
          return (
            <Badge key={i} tone="zoom" className="align-baseline font-mono" title={describe.get(`pass:${part.name}`)}>
              <Wrench className="w-3 h-3" aria-hidden />
              {part.name}
            </Badge>
          );
      }
    });
  return (
    <div className="space-y-2 text-studio-300 leading-relaxed">
      {shown.map((block, i) => {
        switch (block.kind) {
          case "heading":
            return block.level <= 1 ? (
              <h4 key={i} className="text-body font-semibold text-studio-100">
                {line(block.line)}
              </h4>
            ) : (
              <h5 key={i} className="font-semibold text-studio-200 pt-1">
                {line(block.line)}
              </h5>
            );
          case "paragraph":
            return <p key={i}>{line(block.line)}</p>;
          case "list": {
            const List = block.ordered ? "ol" : "ul";
            return (
              <List key={i} className={cn("pl-5 space-y-1", block.ordered ? "list-decimal" : "list-disc")}>
                {block.items.map((item, j) => (
                  <li key={j}>{line(item)}</li>
                ))}
              </List>
            );
          }
          case "mode":
            return (
              <div key={i} className="flex items-center gap-2 text-meta text-studio-500">
                <span className="h-px flex-1 bg-studio-800" />
                {block.end
                  ? "end of that part"
                  : block.mode === "steps"
                    ? "only when run step by step"
                    : "only when run automatically"}
                <span className="h-px flex-1 bg-studio-800" />
              </div>
            );
        }
      })}
    </div>
  );
};
