import React, { useState } from "react";
import { Check, ChevronDown, ChevronUp, ClipboardCheck, Download, FolderOpen, Loader2, Pencil, Plus, Sparkles, Trash2, Video, X } from "lucide-react";
import { useExportPage } from "../../stores/exportPageStore";
import { api } from "../../lib/ipc";
import { focusShortPlayback } from "../../lib/playbackControl";
import { switchStage, switchStarted } from "../../lib/switchTiming";
import { soundSources } from "../../lib/sequence";
import { useProjectStore } from "../../stores/projectStore";
import {
  findShorts,
  newShort,
  ofKind,
  removeShort,
  renameShort,
  runShorts,
  saveShorts,
  selectShort,
  setShortsError,
  useSelectedShort,
  useShortsStore,
} from "../../stores/shortsStore";
import { BottomBar, Button, DialogBackdrop, IconButton, Notice, Panel, Summary, useListKeysFor } from "../ui";
import type { Short } from "../../lib/types";
import { TakeForm } from "./TakeForm";
import { CheckPanel } from "../export/CheckPanel";
import { formatTime } from "../../lib/format";
import { versionKey } from "../../lib/shortVersions";

/// A gathered clip's pieces, in the order they play: each can move up or down or go (its
/// stretch of the clip's own timeline, own cuts and graphics included, goes with it).
const PieceList: React.FC<{ clip: Short; disabled: boolean }> = ({ clip, disabled }) => {
  const pieces = clip.pieces ?? [];
  const arrange = (order: number[], label: string) =>
    void runShorts(label, (p) => api.projectClipArrange(p.projectHandle, p.revision, clip.id, order));
  const indices = pieces.map((_, i) => i);
  const swap = (a: number, b: number) => {
    const order = [...indices];
    [order[a], order[b]] = [order[b], order[a]];
    return order;
  };
  return (
    <ol className="mt-1.5 pl-6 space-y-0.5" aria-label={`Pieces of ${clip.title}`} onClick={(e) => e.stopPropagation()}>
      {pieces.map((piece, i) => (
        <li key={`${piece.sourceStartUs}`} className="group/piece flex items-center gap-1 text-meta tabular-nums text-studio-400">
          <span className="flex-1 min-w-0 truncate">
            {i + 1}. {piece.editedStartUs !== undefined ? `from ${formatTime(piece.editedStartUs)} of the video` : "cut from the video since"},{" "}
            {((piece.sourceEndUs - piece.sourceStartUs) / 1e6).toFixed(1)}s
          </span>
          <IconButton size="sm" icon={ChevronUp} label={`Play piece ${i + 1} earlier`} disabled={disabled || i === 0} onClick={() => arrange(swap(i, i - 1), "Moving a piece")} />
          <IconButton size="sm" icon={ChevronDown} label={`Play piece ${i + 1} later`} disabled={disabled || i === pieces.length - 1} onClick={() => arrange(swap(i, i + 1), "Moving a piece")} />
          <IconButton size="sm" icon={X} label={`Remove piece ${i + 1} from the clip`} disabled={disabled || pieces.length < 2} onClick={() => arrange(indices.filter((j) => j !== i), "Removing a piece")} />
        </li>
      ))}
    </ol>
  );
};

/// A clip's versions (other hooks and colours over it, made when asked): each exports on its
/// own, all at once, or goes. Each plays the clip as it is now, so a change to it reaches all.
const VersionList: React.FC<{ short: Short; projectHandle: string; disabled: boolean }> = ({ short, projectHandle, disabled }) => {
  const versions = short.versions ?? [];
  const exportThese = (keys: string[]) => useExportPage.getState().show(projectHandle, keys);
  const remove = (id: string) =>
    void saveShorts((list) => list.map((s) => (s.id === short.id ? { ...s, versions: (s.versions ?? []).filter((v) => v.id !== id) } : s)));
  return (
    <div className="mt-1.5 pl-6" onClick={(e) => e.stopPropagation()}>
      <div className="flex items-center gap-1 text-meta text-studio-400">
        <span className="flex-1">
          {versions.length} version{versions.length === 1 ? "" : "s"}: changes to this {short.take ? "short" : "clip"} reach every one
        </span>
        <Button size="sm" variant="ghost" icon={Download} disabled={disabled} onClick={() => exportThese(versions.map((v) => versionKey(short, v)))}>
          Export all
        </Button>
      </div>
      <ol className="space-y-0.5" aria-label={`Versions of ${short.title}`}>
        {versions.map((version) => (
          <li key={version.id} className="flex items-center gap-1 text-meta tabular-nums text-studio-400">
            <span className="flex-1 min-w-0 truncate" title={version.hook ? "Opens on another line, then plays the clip" : "Plays the clip in other colours"}>
              {version.name}
              {version.lengthUs !== undefined ? ` · ${(version.lengthUs / 1e6).toFixed(1)}s` : " · its hook was cut from the video"}
            </span>
            <IconButton size="sm" icon={Download} label={`Export ${version.name}`} disabled={disabled} onClick={() => exportThese([versionKey(short, version)])} />
            <IconButton size="sm" icon={X} label={`Remove ${version.name}`} disabled={disabled} onClick={() => remove(version.id)} />
          </li>
        ))}
      </ol>
    </div>
  );
};

/// The list of one tab: in Shorts the shorts made from a take (your camera and voice, footage
/// from the video under it), in Clips the clips cut from the video. Pick one to show and edit
/// it, rename, tick for export; new ones from a take, or by hand or the AI provider.
export const ShortsListPanel: React.FC = () => {
  const project = useProjectStore((s) => s.openedProject);
  const selected = useSelectedShort();
  const { busy, error, notice, checked, exports, renaming, kind } = useShortsStore();
  const hasMain = useShortsStore((s) => !!s.main);
  const [takeOpen, setTakeOpen] = useState(false);
  const [checking, setChecking] = useState(false);
  const shorts = (project?.shorts ?? []).filter((s) => ofKind(s, kind));
  const open = (s: Short) => {
    if (!project) return;
    if (s.id !== selected?.id) {
      switchStarted(s.id);
      // The engine starts on the short now, while the panels redraw.
      void focusShortPlayback(project.projectHandle, s.id, 0).then(() => switchStage("engine focused", s.id));
    }
    selectShort(s.id);
  };
  const toggleChecked = (id: string, on: boolean) => {
    const next = new Set(checked);
    if (on) next.add(id);
    else next.delete(id);
    useShortsStore.setState({ checked: next });
  };
  const keys = useListKeysFor(shorts, {
    onMove: open,
    onPlay: open,
    onSelect: (s) => toggleChecked(s.id, !checked.has(s.id)),
    onRemove: (s) => !busy && removeShort(s.id),
    extra: (event, s) => {
      if (event.key !== "F2") return false;
      useShortsStore.setState({ renaming: s.id });
      return true;
    },
  });
  if (!project) return null;

  const takes = kind === "shorts";
  const hasSpeech = soundSources(project).length > 0;
  const toExport = shorts.some((s) => checked.has(s.id)) ? shorts.filter((s) => checked.has(s.id)) : shorts;
  const setRenaming = (id: string | null) => useShortsStore.setState({ renaming: id });
  // A Shorts tab with nothing in it opens on what it is for.
  const showTake = takes && (takeOpen || shorts.length === 0);

  const anyChecked = shorts.some((s) => checked.has(s.id));
  const word = takes ? "short" : "clip";
  return (
    <Panel
      className="text-label"
      scroll={false}
      bodyClassName="flex flex-col"
      bottom={
        shorts.length > 0 && (
          <BottomBar>
            <Summary className="flex-1">
              {anyChecked ? `${toExport.length} of ${shorts.length} chosen` : `${shorts.length} ${word}${shorts.length === 1 ? "" : "s"}`}
            </Summary>
            <Button size="sm" variant="primary" icon={Download} disabled={!!busy} onClick={() => useExportPage.getState().show(project.projectHandle, toExport.map((s) => s.id))}>
              Export {anyChecked ? toExport.length : "all"}
            </Button>
          </BottomBar>
        )
      }
      top={
      <div className="shrink-0 flex flex-wrap gap-1.5 p-2 border-b border-studio-800">
        {takes ? (
          <>
            <Button
              size="sm"
              variant={showTake ? "ghost" : "secondary"}
              icon={Video}
              className="w-full"
              disabled={!!busy}
              aria-expanded={showTake}
              onClick={() => setTakeOpen((open) => !(open || shorts.length === 0))}
              title="Your camera and voice telling one part of this video; footage and graphics from it go under the take"
            >
              New short from a take
            </Button>
            {showTake && (
              <div className="w-full">
                <TakeForm onDone={() => setTakeOpen(false)} />
              </div>
            )}
          </>
        ) : (
          <>
            <Button size="sm" variant="secondary" icon={Plus} disabled={!!busy || !hasMain} onClick={newShort} className="flex-1">
              New clip
            </Button>
            <Button
              size="sm"
              variant="secondary"
              icon={busy === "Finding shorts" ? Loader2 : Sparkles}
              className={`flex-1 ${busy === "Finding shorts" ? "[&>svg]:animate-spin" : ""}`}
              disabled={!!busy || !hasSpeech}
              onClick={findShorts}
              title="Ask the AI provider from Transcription and AI settings for moments that work on their own. Adds them as new clips; the clips you have and your shorts stay (undoable)."
            >
              Find with AI
            </Button>
          </>
        )}
        {selected && ofKind(selected, kind) && (
          <Button
            size="sm"
            variant="secondary"
            icon={ClipboardCheck}
            className="w-full"
            onClick={() => setChecking(true)}
            title="Problems a viewer would notice in this one, as its export plays it, such as a graphic over the face or under Shorts' and TikTok's bars"
          >
            Check &quot;{selected.title}&quot;
          </Button>
        )}
      </div>
      }
    >
      {checking && selected && ofKind(selected, kind) && (
        <DialogBackdrop onClose={() => setChecking(false)} selectable>
          <div
            role="dialog"
            aria-modal="true"
            aria-label={`Check of ${selected.title}`}
            className="w-full max-w-2xl flex flex-col gap-3 rounded-panel border border-studio-700 bg-studio-900 shadow-dialog p-4"
            onKeyDown={(event) => {
              if (event.key === "Escape") setChecking(false);
            }}
          >
            <h2 className="text-body font-semibold text-studio-100">{selected.title}</h2>
            <CheckPanel key={selected.id} shortId={selected.id} />
            <div className="flex justify-end">
              <Button variant="primary" onClick={() => setChecking(false)}>
                Done
              </Button>
            </div>
          </div>
        </DialogBackdrop>
      )}

      {error && (
        <Notice tone="danger" onDismiss={() => setShortsError(undefined)}>
          {error}
        </Notice>
      )}
      {notice && (
        <Notice tone="accent" onDismiss={() => useShortsStore.setState({ notice: undefined })}>
          {notice}
        </Notice>
      )}

      <ul
        ref={keys.listRef}
        tabIndex={0}
        onKeyDown={keys.onKeyDown}
        className="flex-1 min-h-0 overflow-y-auto p-2 space-y-1.5 outline-none"
        aria-label={takes ? "Shorts" : "Clips"}
        role="listbox"
        aria-multiselectable
        title="Up and down: open · Space: choose for export · F2: rename · Delete: remove"
      >
        {shorts.map((s, index) => {
          const ok = s.editedStartUs !== undefined && s.editedEndUs !== undefined;
          const row = exports[s.id];
          return (
            <li
              key={s.id}
              role="option"
              aria-selected={checked.has(s.id)}
              onPointerDown={keys.rowProps(index).onPointerDown}
              onClick={() => open(s)}
              className={`group rounded-control border px-3 py-2.5 cursor-pointer transition-colors ${
                s.id === selected?.id
                  ? "border-accent-hover/70 bg-accent/10 shadow-[inset_2px_0_0_rgb(var(--accent-hover))]"
                  : "border-studio-800 bg-studio-850 hover:border-studio-600"
              } ${index === keys.cursor ? "ring-1 ring-inset ring-accent/50" : ""}`}
            >
              <div className="flex items-center gap-2 min-h-7">
                <input
                  type="checkbox"
                  aria-label={`Select ${s.title} for export`}
                  checked={checked.has(s.id)}
                  onClick={(e) => e.stopPropagation()}
                  onChange={(e) => toggleChecked(s.id, e.target.checked)}
                  className="w-4 h-4"
                />
                {renaming === s.id ? (
                  <input
                    autoFocus
                    aria-label="Short title (also the file name)"
                    defaultValue={s.title}
                    maxLength={100}
                    onClick={(e) => e.stopPropagation()}
                    onBlur={(e) => {
                      setRenaming(null);
                      const title = e.target.value.trim();
                      if (title && title !== s.title) renameShort(s.id, title);
                    }}
                    onKeyDown={(e) => {
                      if (e.key === "Enter") e.currentTarget.blur();
                      if (e.key === "Escape") setRenaming(null);
                    }}
                    className="ui-field h-7! flex-1 min-w-0"
                  />
                ) : (
                  <>
                    <span
                      className="flex-1 truncate font-medium text-studio-100"
                      title={[s.title, s.idea && `Idea: ${s.idea}`, s.reason && `AI: ${s.reason}`].filter(Boolean).join("\n")}
                      onDoubleClick={(e) => {
                        e.stopPropagation();
                        setRenaming(s.id);
                      }}
                    >
                      {s.title}
                    </span>
                    <button
                      type="button"
                      aria-label={`Rename ${s.title}`}
                      title="Rename (the title is also the file name)"
                      onClick={(e) => {
                        e.stopPropagation();
                        setRenaming(s.id);
                      }}
                      className="h-7 w-7 shrink-0 inline-flex items-center justify-center rounded-control text-studio-500 hover:text-studio-100 hover:bg-studio-700 opacity-0 group-hover:opacity-100 focus:opacity-100"
                    >
                      <Pencil className="w-3.5 h-3.5" />
                    </button>
                    <button
                      type="button"
                      aria-label={`Delete ${s.title}`}
                      title="Delete this short (Undo brings it back)"
                      disabled={!!busy}
                      onClick={(e) => {
                        e.stopPropagation();
                        removeShort(s.id);
                      }}
                      className="h-7 w-7 shrink-0 inline-flex items-center justify-center rounded-control text-studio-500 hover:text-danger-fg hover:bg-danger/15 opacity-0 group-hover:opacity-100 focus:opacity-100 disabled:opacity-40"
                    >
                      <Trash2 className="w-3.5 h-3.5" />
                    </button>
                  </>
                )}
              </div>
              <div className="mt-1 pl-6 text-meta tabular-nums text-studio-500">
                {s.take
                  ? `From a take · ${((s.lengthUs ?? 0) / 1e6).toFixed(1)}s`
                  : s.pieces && s.pieces.length > 1
                    ? `${s.pieces.length} pieces · ${((s.lengthUs ?? 0) / 1e6).toFixed(1)}s`
                  : s.edit
                    ? `Own timeline · ${((s.lengthUs ?? 0) / 1e6).toFixed(1)}s`
                    : ok
                    ? `${formatTime(s.editedStartUs!)} · ${((s.editedEndUs! - s.editedStartUs!) / 1e6).toFixed(1)}s`
                    : "Part of it was cut; adjust it on its timeline"}
              </div>
              {s.id === selected?.id && (s.pieces?.length ?? 0) > 1 && <PieceList clip={s} disabled={!!busy} />}
              {s.id === selected?.id && (s.versions?.length ?? 0) > 0 && <VersionList short={s} projectHandle={project.projectHandle} disabled={!!busy} />}
              {row && (
                <div className="mt-1 pl-6 flex items-center gap-1 text-meta">
                  {row.state === "completed" ? (
                    <>
                      <Check className="w-3 h-3 text-audio-fg" />
                      <span className="text-audio-fg">Exported</span>
                      {row.path && (
                        <button
                          type="button"
                          onClick={(e) => {
                            e.stopPropagation();
                            void api.showInFinder(row.path!);
                          }}
                          className="ml-auto flex items-center gap-1 text-studio-300 hover:text-white"
                        >
                          <FolderOpen className="w-3 h-3" /> Show
                        </button>
                      )}
                    </>
                  ) : row.state === "failed" ? (
                    <span className="text-danger-fg truncate" title={row.message}>
                      Failed: {row.message}
                    </span>
                  ) : (
                    <span className="text-accent-fg">
                      {row.state === "waiting" ? "Waiting" : `Exporting ${Math.round(row.progress * 100)}%`}
                    </span>
                  )}
                </div>
              )}
            </li>
          );
        })}
      </ul>
    </Panel>
  );
};
