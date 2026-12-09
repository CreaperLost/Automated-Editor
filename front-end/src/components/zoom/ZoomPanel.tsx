import React, { useRef, useState } from "react";
import { Check, Plus, RefreshCw, RotateCcw, SlidersHorizontal, Trash2, X } from "lucide-react";
import { useProjectStore } from "../../stores/projectStore";
import { useDebouncedSave } from "../../hooks/useDebouncedSave";
import { api } from "../../lib/ipc";
import { DEFAULT_ZOOM_SETTINGS, type OpenedProject, type ProjectZoom, type ZoomCurve, type ZoomSettings, type ZoomSuggestion } from "../../lib/types";
import { PresetMarks } from "../presets/PresetMarks";
import { Button, IconButton, Notice, Popover, Segmented, Switch, cn } from "../ui";
import { formatTime } from "../../lib/format";

const ORIGIN_LABEL = { click: "Click", dwell: "Hover", cluster: "Clicks", typing: "Typing" } as const;
/** One click, one undoable edit: preset amounts rather than a slider for saved zooms. */
const SCALES = [1.25, 1.5, 1.8, 2, 2.5, 3] as const;

/** Edited start and end of a zoom, or null when all of it was cut. */
function editedSpan(zoom: { editedRanges: { startUs: number; endUs: number }[] }): [number, number] | null {
  const ranges = zoom.editedRanges ?? [];
  if (ranges.length === 0) return null;
  return [Math.min(...ranges.map((r) => r.startUs)), Math.max(...ranges.map((r) => r.endUs))];
}

/** A row of the one list: a zoom on the timeline or a suggestion to accept. */
type Row = { kind: "zoom"; item: ProjectZoom } | { kind: "suggestion"; item: ZoomSuggestion };

function Slider(props: {
  label: string;
  value: number;
  min: number;
  max: number;
  step: number;
  format: (value: number) => string;
  onChange: (value: number) => void;
}) {
  return (
    <label className="block space-y-1.5">
      <div className="flex justify-between text-label">
        <span className="text-studio-400">{props.label}</span>
        <span className="font-mono tabular-nums text-meta text-studio-200">{props.format(props.value)}</span>
      </div>
      <input
        type="range"
        min={props.min}
        max={props.max}
        step={props.step}
        value={props.value}
        onChange={(event) => props.onChange(Number(event.target.value))}
        className="w-full h-1.5 cursor-pointer"
      />
    </label>
  );
}

/// Everything about zooms in one place (UI-11): a top bar to add one, reload them and set the
/// amount (the other auto-zoom settings and help in a popover); one list in time order where
/// suggestions wait to be accepted; the selected zoom's amount and follow in a row under it.
/// The timeline's zoom lane still shows them and lets you drag their timing.
export const ZoomPanel: React.FC = () => {
  const openedProject = useProjectStore((s) => s.openedProject);
  const applyOpenedProject = useProjectStore((s) => s.applyOpenedProject);
  const applyPlaybackStatus = useProjectStore((s) => s.applyPlaybackStatus);
  const pending = useProjectStore((s) => s.pendingZoomSuggestions);
  const diagnostics = useProjectStore((s) => s.zoomDiagnostics);
  const selectedZoomId = useProjectStore((s) => s.selectedZoomId);
  const setSelectedZoomId = useProjectStore((s) => s.setSelectedZoomId);
  const selection = useProjectStore((s) => s.timelineSelection);
  const durationUs = useProjectStore((s) => s.durationUs);
  // The project's settings, shown at once while a change is being saved.
  const saved = openedProject?.zoomSettings ?? DEFAULT_ZOOM_SETTINGS;
  const [draft, setDraft] = useState<ZoomSettings | null>(null);
  const settings = draft ?? saved;
  // A change still waiting when the panel closes (another workspace) is saved then, not lost.
  const settingsSave = useDebouncedSave(350);
  const setSettings = (patch: Partial<ZoomSettings>) => {
    const next = { ...settings, ...patch };
    setDraft(next);
    settingsSave.schedule((project) => {
      api
        .projectZoomSettingsSet(project.projectHandle, project.revision, next)
        .then((updated) => {
          applyOpenedProject(updated);
          setDraft(null);
          setError(undefined);
        })
        .catch((err) => setError(String(err)));
    });
  };
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string>();
  const listRef = useRef<HTMLUListElement>(null);

  const zooms = [...(openedProject?.zooms ?? [])].sort(
    (a, b) => (editedSpan(a)?.[0] ?? Infinity) - (editedSpan(b)?.[0] ?? Infinity),
  );
  const suggestions = [...pending].sort(
    (a, b) => (editedSpan(a)?.[0] ?? Infinity) - (editedSpan(b)?.[0] ?? Infinity),
  );

  const run = async (work: (project: OpenedProject) => Promise<OpenedProject>) => {
    const project = useProjectStore.getState().openedProject;
    if (!project || busy) return;
    setBusy(true);
    setError(undefined);
    try {
      applyOpenedProject(await work(project));
    } catch (err) {
      setError(String(err));
    } finally {
      setBusy(false);
    }
  };

  const seek = (us: number) => {
    if (!openedProject) return;
    void api
      .playbackSeek(openedProject.projectHandle, us)
      .then(applyPlaybackStatus)
      .catch(() => undefined);
  };

  const focus = (zoom: ProjectZoom | ZoomSuggestion) => {
    setSelectedZoomId(zoom.id);
    const span = editedSpan(zoom);
    if (span) seek(span[0]);
  };

  const addZoom = () => {
    const currentTimeUs = useProjectStore.getState().currentTimeUs;
    const useSelection = selection && selection.endUs - selection.startUs >= 3;
    const startUs = useSelection ? selection.startUs : Math.max(0, currentTimeUs - 600_000);
    const endUs = useSelection
      ? selection.endUs
      : Math.min(durationUs, Math.max(startUs + 2_000_000, currentTimeUs + 1_400_000));
    void run((project) =>
      api.projectZoomAdd(project.projectHandle, project.revision, {
        editedStartUs: startUs,
        editedEndUs: endUs,
        centerX: 0.5,
        centerY: 0.5,
        scale: settings.clickScale,
      }),
    );
  };

  const optionsChanged = JSON.stringify(settings) !== JSON.stringify(DEFAULT_ZOOM_SETTINGS);

  if (!openedProject) return null;

  /** Zooms and suggestions in one list, in time order (a cut one last). */
  const rows: Row[] = [
    ...zooms.map((zoom): Row => ({ kind: "zoom", item: zoom })),
    ...suggestions.map((item): Row => ({ kind: "suggestion", item })),
  ].sort((a, b) => (editedSpan(a.item)?.[0] ?? Infinity) - (editedSpan(b.item)?.[0] ?? Infinity));
  const selectedRow = rows.find((row) => row.item.id === selectedZoomId);
  const selectedZoom = selectedRow?.kind === "zoom" ? (selectedRow.item as ProjectZoom) : undefined;

  const accept = (ids: string[]) => void run((project) => api.projectZoomAccept(project.projectHandle, project.revision, ids));
  const dismiss = (ids: string[]) => void run((project) => api.projectZoomDismiss(project.projectHandle, project.revision, ids));
  const remove = (id: string) => void run((project) => api.projectZoomDelete(project.projectHandle, project.revision, id));
  const setScale = (zoom: ProjectZoom, scale: number) =>
    void run((project) => api.projectZoomUpdate(project.projectHandle, project.revision, { ...zoom, scale }));

  const onListKey = (event: React.KeyboardEvent) => {
    const at = rows.findIndex((row) => row.item.id === selectedZoomId);
    const row = rows[at];
    const key = event.key.toLowerCase();
    if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      const next = rows[Math.max(0, Math.min(rows.length - 1, at < 0 ? 0 : at + (event.key === "ArrowDown" ? 1 : -1)))];
      if (next) {
        focus(next.item);
        listRef.current?.querySelector<HTMLElement>(`[data-zoom="${next.item.id}"]`)?.scrollIntoView({ block: "nearest" });
      }
    } else if (key === "a" && row?.kind === "suggestion") accept([row.item.id]);
    else if (key === "d" && row?.kind === "suggestion") dismiss([row.item.id]);
    else if ((event.key === "Delete" || event.key === "Backspace") && row?.kind === "zoom") remove(row.item.id);
    else if (/^[1-6]$/.test(event.key) && row?.kind === "zoom") setScale(row.item as ProjectZoom, SCALES[Number(event.key) - 1]);
    else return;
    event.preventDefault();
    event.stopPropagation();
  };

  const scaleChoices: number[] = SCALES.includes(settings.clickScale as (typeof SCALES)[number])
    ? [...SCALES]
    : [...SCALES, settings.clickScale].sort((a, b) => a - b);

  const moreSettings = (
    <div className="space-y-3">
      <p className="text-meta text-studio-400 leading-relaxed">
        A few strong zooms, not many: activity close together is one zoom, the camera follows the mouse through it, and
        only the strongest moments are kept. These settings belong to the project; changing an amount changes every
        automatic zoom. Drag a zoom on the timeline's zoom lane to retime it.
      </p>
      <Slider
        label="Zoom amount"
        value={settings.clickScale}
        min={1.1}
        max={4}
        step={0.05}
        format={(v) => `${v.toFixed(2)}×`}
        onChange={(clickScale) => setSettings({ clickScale })}
      />
      <Slider
        label="Hover zoom (mouse resting)"
        value={settings.hoverScale}
        min={1}
        max={4}
        step={0.05}
        format={(v) => (v <= 1 ? "Off" : `${v.toFixed(2)}×`)}
        onChange={(hoverScale) => setSettings({ hoverScale })}
      />
      <Slider
        label="Zooms per 5 minutes of edit"
        value={settings.zoomsPerFiveMinutes}
        min={1}
        max={30}
        step={1}
        format={(v) => `${v}`}
        onChange={(zoomsPerFiveMinutes) => setSettings({ zoomsPerFiveMinutes })}
      />
      <Slider
        label="Join activity closer than"
        value={settings.mergeGapMs}
        min={0}
        max={10000}
        step={250}
        format={(v) => `${(v / 1000).toFixed(1)} s`}
        onChange={(mergeGapMs) => setSettings({ mergeGapMs })}
      />
      <Slider
        label="Transition"
        value={settings.transitionMs}
        min={0}
        max={3000}
        step={50}
        format={(v) => (v ? `${v} ms` : "cut")}
        onChange={(transitionMs) => setSettings({ transitionMs })}
      />
      {settings.transitionMs > 0 && (
        <div className="flex items-center justify-between gap-3">
          <span className="text-label text-studio-200" title="How the zoom moves over its transition">
            Glide
          </span>
          <Segmented<ZoomCurve>
            label="How zooms glide in and out"
            size="sm"
            value={settings.curve ?? "smooth"}
            onChange={(curve) => setSettings({ curve })}
            options={[
              { value: "smooth", label: "Smooth" },
              { value: "snappy", label: "Snappy" },
              { value: "gentle", label: "Gentle" },
              { value: "linear", label: "Even" },
            ]}
          />
        </div>
      )}
      <Slider
        label="Shortest zoom"
        value={settings.minHoldMs}
        min={500}
        max={20000}
        step={100}
        format={(v) => `${(v / 1000).toFixed(1)} s`}
        onChange={(minHoldMs) => setSettings({ minHoldMs })}
      />
      <Switch checked={settings.follow} onChange={(follow) => setSettings({ follow })} label="Follow the mouse while zoomed" />
      {settings.follow && (
        <Slider
          label="Camera"
          value={settings.followMs}
          min={100}
          max={3000}
          step={50}
          format={(v) => (v < 450 ? "Snappy" : v < 1100 ? "Smooth" : "Calm") + ` · ${v} ms`}
          onChange={(followMs) => setSettings({ followMs })}
        />
      )}
      {optionsChanged && (
        <Button size="sm" variant="ghost" icon={RotateCcw} onClick={() => setSettings(DEFAULT_ZOOM_SETTINGS)}>
          Reset to the defaults
        </Button>
      )}
      <PresetMarks part="zoomSettings" />
      {diagnostics.length > 0 && (
        <ul className="space-y-0.5 list-disc pl-4 text-meta text-studio-500">
          {diagnostics.map((note, index) => (
            <li key={index}>{note}</li>
          ))}
        </ul>
      )}
    </div>
  );

  return (
    <div className="h-full flex flex-col min-h-0 bg-studio-900 text-label select-none">
      <div className="shrink-0 p-2 flex items-center gap-1.5 border-b border-studio-800">
        <Button
          variant="primary"
          size="sm"
          icon={Plus}
          disabled={busy || durationUs < 3}
          onClick={addZoom}
          title="Zoom into the timeline selection, or around the playhead when nothing is selected"
        >
          {selection ? "On selection" : "Add"}
        </Button>
        <IconButton
          icon={RefreshCw}
          size="sm"
          disabled={busy}
          label="Reload zooms from the recording: the automatic ones are found again with these settings (dismissed ones too); zooms you added or changed stay; undo brings the old ones back"
          onClick={() => void run((project) => api.projectZoomReload(project.projectHandle, project.revision))}
        />
        <select
          aria-label="Zoom amount for automatic zooms"
          title="Zoom amount: every automatic zoom"
          value={settings.clickScale}
          onChange={(e) => setSettings({ clickScale: Number(e.target.value) })}
          className="ui-field min-w-0 flex-1"
        >
          {scaleChoices.map((scale) => (
            <option key={scale} value={scale}>
              {Number(scale.toFixed(2))}×
            </option>
          ))}
        </select>
        <Popover
          label="Auto-zoom settings"
          trigger={({ open, toggle, ref }) => (
            <IconButton
              ref={ref}
              icon={SlidersHorizontal}
              size="sm"
              label="Auto-zoom settings and help"
              aria-expanded={open}
              className={cn(open && "bg-studio-800")}
              onClick={toggle}
            />
          )}
        >
          {moreSettings}
        </Popover>
      </div>
      {error && (
        <Notice tone="danger" onDismiss={() => setError(undefined)}>
          {error}
        </Notice>
      )}

      <div className="shrink-0 px-2 h-8 flex items-center gap-1 border-b border-studio-800/60">
        <span className="flex-1 min-w-0 truncate text-meta text-studio-400">
          {zooms.length} zoom{zooms.length === 1 ? "" : "s"}
          {suggestions.length > 0 && <span className="text-suggest-fg"> · {suggestions.length} suggested</span>}
        </span>
        {suggestions.length > 0 && (
          <>
            <Button size="sm" variant="ghost" icon={Check} disabled={busy} onClick={() => accept(suggestions.map((s) => s.id))}>
              All
            </Button>
            <IconButton
              icon={X}
              size="sm"
              disabled={busy}
              label="Dismiss all suggestions"
              onClick={() => dismiss(suggestions.map((s) => s.id))}
            />
          </>
        )}
      </div>

      <div className="flex-1 min-h-0 overflow-y-auto p-1">
        {rows.length === 0 ? (
          <p className="p-2 text-meta text-studio-500">
            {diagnostics.length > 0 ? `No auto-zoom: ${diagnostics[diagnostics.length - 1]}` : "No zooms yet. Add one, or reload them from the recording."}
          </p>
        ) : (
          <ul
            ref={listRef}
            role="listbox"
            aria-label="Zooms and suggestions"
            tabIndex={0}
            onKeyDown={onListKey}
            className="outline-none"
            title="Up and down move, A accepts, D dismisses, Delete removes, 1–6 pick the amount"
          >
            {rows.map((row) => {
              const span = editedSpan(row.item);
              const selected = row.item.id === selectedZoomId;
              const suggestion = row.kind === "suggestion";
              const zoom = row.item as ProjectZoom;
              const origin = !suggestion && zoom.source === "manual" ? "Manual" : ORIGIN_LABEL[row.item.origin];
              return (
                <li
                  key={row.item.id}
                  data-zoom={row.item.id}
                  role="option"
                  aria-selected={selected}
                  onClick={() => {
                    focus(row.item);
                    window.setTimeout(() => listRef.current?.focus({ preventScroll: true }));
                  }}
                  className={cn(
                    "group flex items-center gap-2 rounded-control px-2 h-8 cursor-pointer",
                    selected ? "bg-accent-hover/15 ring-1 ring-inset ring-accent/50" : "hover:bg-studio-850",
                    suggestion && "text-suggest-fg",
                  )}
                >
                  <span className="font-mono tabular-nums text-studio-400 w-14 shrink-0">{span ? formatTime(span[0]) : "cut"}</span>
                  <span className={cn("flex-1 min-w-0 truncate", suggestion ? "italic" : "text-studio-200")}>
                    {origin} · {row.item.scale.toFixed(1)}×
                    {span && <span className="text-studio-500 not-italic"> · {((span[1] - span[0]) / 1e6).toFixed(1)}s</span>}
                  </span>
                  {suggestion ? (
                    <>
                      <IconButton
                        icon={Check}
                        size="sm"
                        tabIndex={-1}
                        disabled={busy}
                        label="Accept this zoom (A)"
                        onClick={(event) => {
                          event.stopPropagation();
                          accept([row.item.id]);
                        }}
                      />
                      <IconButton
                        icon={X}
                        size="sm"
                        tabIndex={-1}
                        disabled={busy}
                        label="Dismiss this zoom (D)"
                        onClick={(event) => {
                          event.stopPropagation();
                          dismiss([row.item.id]);
                        }}
                      />
                    </>
                  ) : (
                    <IconButton
                      icon={Trash2}
                      size="sm"
                      tabIndex={-1}
                      disabled={busy}
                      label="Delete this zoom (Delete; undoable)"
                      className="opacity-0 group-hover:opacity-100 focus:opacity-100"
                      onClick={(event) => {
                        event.stopPropagation();
                        remove(row.item.id);
                      }}
                    />
                  )}
                </li>
              );
            })}
          </ul>
        )}
      </div>

      {selectedZoom && (
        <div className="shrink-0 p-2 space-y-1.5 border-t border-studio-800">
          <div className="flex items-center gap-1" role="group" aria-label="Zoom amount">
            {SCALES.map((scale, index) => (
              <button
                key={scale}
                type="button"
                disabled={busy}
                title={`${scale}× (${index + 1})`}
                aria-pressed={Math.abs(selectedZoom.scale - scale) < 0.01}
                onClick={() => setScale(selectedZoom, scale)}
                className={cn(
                  "flex-1 h-7 rounded-control font-mono text-meta disabled:opacity-40",
                  Math.abs(selectedZoom.scale - scale) < 0.01 ? "bg-accent text-white" : "bg-studio-850 text-studio-300 hover:bg-studio-800",
                )}
              >
                {scale}×
              </button>
            ))}
          </div>
          {settings.follow && (
            <label className="flex items-center gap-2 text-meta text-studio-300">
              <input
                type="checkbox"
                checked={!selectedZoom.fixed}
                disabled={busy}
                onChange={(e) =>
                  void run((project) =>
                    api.projectZoomUpdate(project.projectHandle, project.revision, { ...selectedZoom, fixed: !e.target.checked }),
                  )
                }
              />
              Follow the mouse (off: stays on its center)
            </label>
          )}
        </div>
      )}
    </div>
  );
};
