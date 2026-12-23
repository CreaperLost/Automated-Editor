import React, { useEffect, useState } from "react";
import { CheckCircle2, ChevronDown, ChevronRight, Download, Film, FolderOpen, ListPlus, Upload, XCircle } from "lucide-react";
import { api, PREVIEW_FRAME_HEADER } from "../../lib/ipc";
import { seekPlayback } from "../../lib/playbackControl";
import { FILE_MANAGER } from "../../lib/projectActions";
import { useProjectStore } from "../../stores/projectStore";
import { useNotesStore } from "../../stores/notesStore";
import { useDebouncedSave } from "../../hooks/useDebouncedSave";
import { CheckPanel } from "./CheckPanel";
import { DeliveryList, type Deliveries } from "./DeliveryList";
import { activeExport, finishedFile } from "../../lib/exportTargets";
import { exportShorts, useShortsStore } from "../../stores/shortsStore";
import { ChangesSinceExport } from "./ChangesSinceExport";
import { SpendSummary } from "./SpendSummary";
import { ExportLog } from "./ExportLog";
import { Button, Segmented, cn } from "../ui";
import type {
  DeliveryView,
  ExportFileKind,
  ExportPreferences,
  ExportQuality,
  ExportSettings,
  ExportStatus,
  OpenedProject,
  Short,
} from "../../lib/types";
import { PresetMarks } from "../presets/PresetMarks";
import { useUiMode } from "../../stores/uiModeStore";

/** Base 16:9 sizes; the backend fits them to the canvas aspect ratio. */
const RESOLUTIONS = [
  { label: "720p", width: 1280, height: 720 },
  { label: "1080p", width: 1920, height: 1080 },
  { label: "1440p", width: 2560, height: 1440 },
  { label: "4K", width: 3840, height: 2160 },
] as const;
const FRAME_RATES = [24, 25, 30, 60] as const;
const QUALITIES: { key: ExportQuality | "custom"; label: string; hint: string }[] = [
  { key: "standard", label: "Standard", hint: "Smaller files for drafts and quick shares." },
  { key: "high", label: "High", hint: "Sharp screen text at a sensible size. Recommended." },
  { key: "max", label: "Max", hint: "Near lossless. Large files." },
  { key: "custom", label: "Bitrate", hint: "Set the average video bitrate yourself." },
];
const OTHER_FILES: { kind: ExportFileKind; label: string; hint: string }[] = [
  { kind: "srt", label: "SRT", hint: "Subtitles for YouTube and most players" },
  { kind: "vtt", label: "VTT", hint: "Subtitles for the web (WebVTT)" },
  { kind: "md", label: "Transcript", hint: "The words as Markdown, chapters as headings" },
  { kind: "txt", label: "Text", hint: "The words as plain text" },
  { kind: "wav", label: "Audio", hint: "The sound alone, as a WAV file" },
  { kind: "editor", label: "For editors", hint: "The cut as timeline files for Premiere, Resolve or Final Cut, with each graphic as a see-through MOV" },
];
const MIN_MBPS = 1;
const MAX_MBPS = 200;

const DEFAULT_PREFERENCES: ExportPreferences = { resolution: "1080p", fps: 60, quality: "high", mbps: 16 };

/** The export page's three buttons. Settings that fit none of them are shown under Advanced. */
const TIERS = [
  { key: "medium", label: "Medium", detail: "1080p · 60 fps · normal quality", prefs: { resolution: "1080p", fps: 60, quality: "high" } },
  { key: "high", label: "High", detail: "1080p · 60 fps · max quality", prefs: { resolution: "1080p", fps: 60, quality: "max" } },
  { key: "ultra", label: "Ultra", detail: "4K · 60 fps · max quality", prefs: { resolution: "4K", fps: 60, quality: "max" } },
] as const;

const tierOf = (p: ExportPreferences) =>
  TIERS.find((t) => t.prefs.resolution === p.resolution && t.prefs.fps === p.fps && t.prefs.quality === p.quality);

/** Keeps the choices as `project`'s export settings (its preset's unless changed here). */
function savePreferences(project: OpenedProject, preferences: ExportPreferences) {
  if (JSON.stringify(project.export) === JSON.stringify(preferences)) return;
  if (preferences.mbps < MIN_MBPS || preferences.mbps > MAX_MBPS || !Number.isFinite(preferences.mbps)) return;
  void api
    .projectExportSet(project.projectHandle, project.revision, preferences)
    .then((updated) => useProjectStore.getState().applyOpenedProject(updated))
    .catch(() => undefined);
}

/** Mirrors `fit_export_size` in src-tauri/src/project/layout.rs for the size label. */
function fittedSize(width: number, height: number, aspect: string): [number, number] {
  const even = (value: number) => value & ~1;
  switch (aspect) {
    case "9:16":
      return [even(height), even(Math.floor((height * 16) / 9))];
    case "4:3":
      return [even(Math.floor((height * 4) / 3)), even(height)];
    case "1:1":
      return [even(height), even(height)];
    default:
      return [width, height];
  }
}

function formatBytes(bytes: number): string {
  if (bytes >= 1e9) return `${(bytes / 1e9).toFixed(1)} GB`;
  return `${Math.max(1, Math.round(bytes / 1e6))} MB`;
}

export interface ExportStepProps {
  projectHandle: string;
  /** The short or clip the page is about; none is the full video. */
  short?: Short;
  /** Everything Export was clicked for. */
  targets: string[];
  aspectRatio: string;
  editedDurationUs: number;
  destination: string;
  exportJob?: ExportStatus;
  deliveries: Deliveries;
  onChooseDestination: () => void;
  /** `queue`: wait behind the export running instead of being refused. */
  onStart: (settings: ExportSettings, queue?: boolean) => void;
  onCancel: () => void;
  /** Back to editing, where a moment can be seen. */
  onClose: () => void;
  onUpload: (row?: DeliveryView) => void;
  /** A subtitle file and the like was saved: the list of exports has it. */
  onSaved: () => void;
}

/// Step 1 of the Export page (UI-32): the file. The choices in the middle; on the right what comes
/// out, the check of the edit, and the button.
export const ExportStep: React.FC<ExportStepProps> = ({
  projectHandle,
  short,
  targets,
  aspectRatio,
  editedDurationUs,
  destination,
  exportJob,
  deliveries,
  onChooseDestination,
  onStart,
  onCancel,
  onClose,
  onUpload,
  onSaved,
}) => {
  const [preferences, setPreferences] = useState<ExportPreferences>(
    () => useProjectStore.getState().openedProject?.export ?? DEFAULT_PREFERENCES,
  );
  // Saved a moment after the last change, to the project it was made in.
  const { schedule } = useDebouncedSave(500);
  const update = (patch: Partial<ExportPreferences>) => {
    const next = { ...preferences, ...patch };
    setPreferences(next);
    schedule((project) => savePreferences(project, next));
  };
  const tier = tierOf(preferences);
  // Settings the buttons don't cover (a preset's own, say) open Advanced.
  const [advanced, setAdvanced] = useState(() => !tierOf(preferences) || useUiMode.getState().advanced);

  const exporting = exportJob?.state === "queued" || exportJob?.state === "running";
  const resolution = RESOLUTIONS.find((r) => r.label === preferences.resolution) ?? RESOLUTIONS[1];
  const custom = preferences.quality === "custom";
  const mbpsValid = Number.isFinite(preferences.mbps) && preferences.mbps >= MIN_MBPS && preferences.mbps <= MAX_MBPS;
  // Before its frames an export renders the graphics: that step's own progress shows then.
  const preparing = !!exportJob && exportJob.progressNumerator === 0 && exportJob.stageFraction != null;
  const progress = preparing
    ? Math.min(1, exportJob.stageFraction ?? 0)
    : exportJob && exportJob.progressDenominator > 0
      ? Math.min(1, exportJob.progressNumerator / exportJob.progressDenominator)
      : 0;

  const chosenSettings = (): ExportSettings => ({
    videoCodec: "h264",
    audioCodec: "aac",
    width: resolution.width,
    height: resolution.height,
    fps: preferences.fps,
    quality: custom ? "high" : (preferences.quality as ExportQuality),
    bitrateKbps: custom ? Math.round(preferences.mbps * 1000) : null,
  });
  const target = short ? short.id : "video";
  const several = targets.length > 1;
  const active = activeExport(deliveries.rows, target);
  const finished = finishedFile(deliveries.rows, target);
  const [startError, setStartError] = useState<string>();
  // Between the press and the list knowing about it, a second press would export them twice.
  const waiting = useShortsStore((s) => targets.some((id) => s.exports[id]?.state === "waiting" || s.exports[id]?.state === "running"));
  const start = (queue = false, ids = targets) => {
    if (custom && !mbpsValid) return;
    setStartError(undefined);
    // Each short's progress shows in the list on the left and in the exports below.
    const shortIds = ids.filter((id) => id !== "video");
    if (ids.includes("video")) onStart(chosenSettings(), queue || several);
    if (shortIds.length > 0) {
      void exportShorts(shortIds, chosenSettings()).then(() => {
        const failed = Object.values(useShortsStore.getState().exports).find((e) => e.state === "failed");
        if (failed) setStartError(failed.message ?? "The export failed");
      });
    }
  };
  // The whole video at 9:16, queued behind any export running: it shows in the list of exports.
  const [vertical, setVertical] = useState<{ queued?: boolean; error?: string }>();
  const startVertical = async () => {
    if (custom && !mbpsValid) return;
    try {
      await api.projectVerticalExport(projectHandle, chosenSettings(), true);
      setVertical({ queued: true });
    } catch (err) {
      setVertical({ error: String(err) });
    }
  };
  const revision = useProjectStore((s) => s.openedProject?.revision ?? 0);

  const seconds = (short ? short.sourceEndUs - short.sourceStartUs : editedDurationUs) / 1e6;
  const shape = short ? "9:16" : aspectRatio;
  const [outWidth, outHeight] = fittedSize(resolution.width, resolution.height, shape);
  const quality = QUALITIES.find((q) => q.key === preferences.quality);
  const length = `${Math.floor(seconds / 60)}:${String(Math.floor(seconds % 60)).padStart(2, "0")}`;

  // The frame at the playhead, from the playback engine, as a picture of what is exported.
  const [thumbnail, setThumbnail] = useState<string>();
  useEffect(() => {
    let url: string | undefined;
    let current = true;
    setThumbnail(undefined);
    const picture =
      short
        ? api.shortPreviewFrame(projectHandle, short.id, short.layout, 0)
        : api.previewFrame(0, 0).then((buffer) => (buffer.byteLength <= PREVIEW_FRAME_HEADER ? null : buffer.slice(PREVIEW_FRAME_HEADER)));
    void picture
      .then((jpeg) => {
        if (!jpeg || !current) return;
        url = URL.createObjectURL(new Blob([jpeg], { type: "image/jpeg" }));
        setThumbnail(url);
      })
      .catch(() => undefined);
    return () => {
      current = false;
      if (url) URL.revokeObjectURL(url);
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [target]);

  // Subtitles, transcript, sound and the editors' folder go beside the video, named like it.
  const shortOnShow = useProjectStore((s) => !!s.openedProject?.shortView);
  const [saving, setSaving] = useState<ExportFileKind>();
  const [saved, setSaved] = useState<{ path?: string; error?: string }>();
  const saveFile = async (kind: ExportFileKind) => {
    setSaving(kind);
    setSaved(undefined);
    try {
      const stem = destination?.replace(/\.[^./\\]*$/, "");
      // A short's files are named after it, beside the project.
      const beside = stem && !short ? (kind === "editor" ? `${stem} for editors` : `${stem}.${kind}`) : null;
      setSaved({ path: await api.exportFile(projectHandle, kind, short?.id ?? null, beside) });
      onSaved();
    } catch (err) {
      setSaved({ error: String(err) });
    } finally {
      setSaving(undefined);
    }
  };

  // Open by itself while something waits or runs.
  const busyList = deliveries.rows.some((r) => r.state === "queued" || r.state === "running");
  const [pastOpen, setPastOpen] = useState(false);
  useEffect(() => {
    if (busyList) setPastOpen(true);
  }, [busyList]);

  const field = (label: string, control: React.ReactNode, hint?: React.ReactNode) => (
    <div className="space-y-1.5">
      <div className="text-label font-medium text-studio-200">{label}</div>
      {control}
      {hint && <div className="text-meta text-studio-500">{hint}</div>}
    </div>
  );

  const canStart = !(custom && !mbpsValid);
  const showsIt = (useProjectStore((s) => s.openedProject?.shortView) ?? "video") === target;
  const goTo = (timeUs: number) => {
    seekPlayback(timeUs);
    onClose();
  };
  return (
    <>
      <div className="flex-1 min-w-0 overflow-y-auto px-6 py-5 max-lg:flex-none max-lg:overflow-visible" aria-label="Export the file" role="region">
        <div className="mx-auto max-w-3xl space-y-5">
          <PresetMarks part="export" />
          <fieldset disabled={exporting} className="space-y-5 min-w-0 disabled:opacity-60">
              {field(
                "Quality",
                <div role="radiogroup" aria-label="Export quality" className="grid grid-cols-3 gap-2">
                  {TIERS.map((t) => (
                    <button
                      key={t.key}
                      type="button"
                      role="radio"
                      aria-checked={tier?.key === t.key}
                      onClick={() => update(t.prefs)}
                      className={cn(
                        "rounded-control border px-3 py-2.5 text-left transition-colors",
                        tier?.key === t.key
                          ? "border-accent bg-accent/15 text-studio-100"
                          : "border-studio-700 bg-studio-850 text-studio-300 hover:border-studio-500",
                      )}
                    >
                      <div className="text-body font-medium">{t.label}</div>
                      <div className="text-meta text-studio-400">{t.detail}</div>
                    </button>
                  ))}
                </div>,
                tier ? undefined : "Your own settings, under Advanced.",
              )}
              {!short && field(
                "Save to",
                <div className="flex items-center gap-2">
                  <span
                    className="ui-field flex-1 min-w-0 flex items-center truncate font-mono text-meta! select-text"
                    title={destination}
                  >
                    {destination || "Next to the project folder"}
                  </span>
                  <Button variant="secondary" icon={FolderOpen} onClick={onChooseDestination}>
                    Change…
                  </Button>
                </div>,
              )}
            {/* Subtitles and the like can be saved while a video exports. */}
          </fieldset>
              {field(
                "Also save",
                <div className="flex flex-wrap gap-2">
                  {OTHER_FILES.map((file) => (
                    <Button
                      key={file.kind}
                      size="sm"
                      variant="secondary"
                      title={file.hint}
                      disabled={saving !== undefined}
                      onClick={() => void saveFile(file.kind)}
                    >
                      {saving === file.kind ? "Saving…" : file.label}
                    </Button>
                  ))}
                  {!short && <Button
                    size="sm"
                    variant="secondary"
                    title="The whole video at 9:16: stacked as a short, the screen following the clicks and typing"
                    disabled={vertical?.queued}
                    onClick={() => void startVertical()}
                  >
                    {vertical?.queued ? "9:16 queued" : "9:16 version"}
                  </Button>}
                </div>,
                vertical?.error ? (
                  <span role="alert" className="text-danger-fg">
                    {vertical.error}
                  </span>
                ) : saved?.error ? (
                  <span role="alert" className="text-danger-fg">
                    {saved.error}
                  </span>
                ) : saved?.path ? (
                  <span className="flex items-center gap-2">
                    <span className="flex-1 min-w-0 truncate font-mono select-text" title={saved.path}>
                      Saved {saved.path}
                    </span>
                    <button type="button" className="shrink-0 underline hover:text-studio-200" onClick={() => void api.showInFinder(saved.path!)}>
                      Show
                    </button>
                  </span>
                ) : (
                  "Subtitles and the transcript follow the cuts, as the captions do. Graphics go in a folder, named by where each starts. Saved beside the video."
                ),
              )}
          {!short && (
            <ChangesSinceExport
              projectHandle={projectHandle}
              revision={revision}
              refreshKey={`${exportJob?.jobId}:${exportJob?.state}`}
              onShow={goTo}
              onNote={
                shortOnShow
                  ? undefined
                  : (timeUs) => {
                      onClose();
                      void useNotesStore.getState().start(timeUs);
                    }
              }
            />
          )}
          <fieldset disabled={exporting} className="space-y-5 min-w-0 disabled:opacity-60">
              <button
                type="button"
                aria-expanded={advanced}
                onClick={() => setAdvanced(!advanced)}
                className="inline-flex items-center gap-1 text-label text-studio-400 hover:text-studio-100"
              >
                {advanced ? <ChevronDown className="w-4 h-4" /> : <ChevronRight className="w-4 h-4" />}
                Advanced
              </button>
              {advanced && (
              <div className="space-y-5 border-l border-studio-800 pl-4">
              {field(
                "Resolution",
                <Segmented
                  label="Resolution"
                  className="w-full"
                  value={resolution.label}
                  onChange={(label) => update({ resolution: label })}
                  options={RESOLUTIONS.map((r) => ({ value: r.label, label: r.label }))}
                />,
                <>Output size {outWidth} × {outHeight} (the canvas shape, {shape}). Preview quality does not change this.</>,
              )}
              {field(
                "Frame rate",
                <Segmented
                  label="Frame rate"
                  className="w-full"
                  value={preferences.fps}
                  onChange={(fps) => update({ fps })}
                  options={FRAME_RATES.map((fps) => ({ value: fps, label: `${fps} fps` }))}
                />,
              )}
              {field(
                "Encoding",
                <Segmented
                  label="Encoding quality"
                  className="w-full"
                  value={preferences.quality}
                  onChange={(q) => update({ quality: q })}
                  options={QUALITIES.map((q) => ({ value: q.key, label: q.label }))}
                />,
                quality?.hint,
              )}
              {custom && (
                <label className="flex items-center gap-2">
                  <input
                    type="number"
                    min={MIN_MBPS}
                    max={MAX_MBPS}
                    step={1}
                    value={Number.isFinite(preferences.mbps) ? preferences.mbps : ""}
                    onChange={(event) => update({ mbps: event.target.valueAsNumber })}
                    aria-label="Video bitrate in megabits per second"
                    className={cn("ui-field w-24 font-mono", !mbpsValid && "border-danger!")}
                  />
                  <span className="text-label text-studio-400">Mbps</span>
                  {mbpsValid ? (
                    <span className="ml-auto text-label text-studio-400">
                      About {formatBytes(((preferences.mbps * 1e6 + 192_000) * seconds) / 8)}
                    </span>
                  ) : (
                    <span className="ml-auto text-label text-danger-fg">
                      {MIN_MBPS} to {MAX_MBPS} Mbps
                    </span>
                  )}
                </label>
              )}
              </div>
              )}
          </fieldset>
          <details className="rounded-control border border-studio-800 px-4 py-2.5 text-label" open={pastOpen} onToggle={(e) => setPastOpen(e.currentTarget.open)}>
            <summary className="cursor-pointer text-studio-200">
              {deliveries.rows.length > 0 ? `Exports of this project (${deliveries.rows.length}) and money spent` : "Money spent on this video"}
            </summary>
            <div className="mt-3 space-y-3">
              <DeliveryList projectHandle={projectHandle} revision={revision} deliveries={deliveries} onUpload={onUpload} />
              <SpendSummary projectHandle={projectHandle} refreshKey={`${revision}:${exportJob?.state}`} />
            </div>
          </details>
        </div>
      </div>

      <aside aria-label="What comes out" className="max-lg:w-full max-lg:max-w-none max-lg:min-w-0 max-lg:border-l-0 max-lg:border-t w-[44%] max-w-[640px] min-w-[340px] shrink-0 flex flex-col border-l border-studio-800">
        <div className="flex-1 min-h-0 overflow-y-auto p-4 space-y-4">
              <div
                className="mx-auto max-w-full rounded-control overflow-hidden border border-studio-700 bg-studio-950 flex items-center justify-center"
                style={{ aspectRatio: `${outWidth} / ${outHeight}`, ...(outHeight > outWidth ? { height: "48vh" } : { width: "100%", maxHeight: "48vh" }) }}
              >
                {thumbnail ? (
                  <img src={thumbnail} alt={short ? `${short.title}: its first frame` : "The video at the playhead"} className="w-full h-full object-contain" />
                ) : (
                  <Film className="w-8 h-8 text-studio-600" aria-hidden />
                )}
              </div>
              <div className="space-y-0.5">
                <p className="text-body font-medium text-studio-100 tabular-nums">
                  {length} · {outWidth} × {outHeight} · {preferences.fps} fps
                </p>
                <p className="text-label text-studio-400">MP4 · H.264 video · AAC audio · {shape} canvas</p>
              </div>
          <CheckPanel key={target} shortId={short?.id} disabled={exporting} onShow={showsIt ? goTo : undefined} />
          {!short && exportJob && exportJob.state !== "idle" && (
            <div className="space-y-2 rounded-control border border-studio-800 bg-studio-850 p-4">
              <div className="flex items-center justify-between text-label">
                <span className="flex items-center gap-2 font-medium capitalize text-studio-100">
                  {exportJob.state === "completed" && <CheckCircle2 className="w-4 h-4 text-success" />}
                  {exportJob.state === "completed" ? "Exported" : exportJob.state}
                </span>
                <span className="font-mono tabular-nums text-studio-400">{Math.round(progress * 100)}%</span>
              </div>
              <div className="h-1.5 rounded-full bg-studio-800 overflow-hidden">
                <div
                  className={`h-full transition-[width] ${exportJob.state === "failed" ? "bg-danger" : exportJob.state === "completed" ? "bg-success" : "bg-accent-hover"}`}
                  style={{ width: `${progress * 100}%` }}
                />
              </div>
              {exporting && exportJob.stage && (
                <p className="text-meta text-studio-400 truncate" title={exportJob.stage}>
                  {exportJob.stage}
                  {preparing ? " (graphics render first)" : ""}
                </p>
              )}
              {exportJob.failure && (
                <p role="alert" className="text-label text-danger-fg">
                  {exportJob.failure.message}
                </p>
              )}
              {exportJob.state === "completed" && exportJob.outputPath && (
                <div className="flex items-center gap-2">
                  <span className="flex-1 min-w-0 truncate font-mono text-meta text-studio-300 select-text" title={exportJob.outputPath}>
                    {exportJob.outputPath}
                  </span>
                  <Button size="sm" variant="secondary" icon={FolderOpen} onClick={() => void api.showInFinder(exportJob.outputPath!)}>
                    Show in {FILE_MANAGER}
                  </Button>
                </div>
              )}
              <ExportLog lines={exportJob.log ?? []} failed={exportJob.state === "failed"} />
            </div>
          )}
          {short && active && (
            <div className="space-y-2 rounded-control border border-studio-800 bg-studio-850 p-4" role="status">
              <p className="text-label text-studio-100">{active.state === "running" ? `Exporting ${Math.round(active.progress * 100)}%` : "Waiting its turn"}</p>
              <div className="h-1.5 rounded-full bg-studio-800 overflow-hidden">
                <div className="h-full bg-accent-hover transition-[width]" style={{ width: `${active.progress * 100}%` }} />
              </div>
            </div>
          )}
        </div>
        <div className="shrink-0 border-t border-studio-800 p-4 space-y-2">
          {startError && (
            <p role="alert" className="text-label text-danger-fg">
              {startError}
            </p>
          )}
          {finished && !finished.older && !active && (
            <Button variant="secondary" className="w-full" icon={Upload} onClick={() => onUpload()}>
              Next: upload to YouTube
            </Button>
          )}
          {active || (!short && exporting) ? (
            <div className="flex gap-2">
              <Button variant="danger" className="flex-1" icon={XCircle} onClick={() => (short && active ? deliveries.run(api.exportCancel(active.jobId)) : onCancel())}>
                Cancel export
              </Button>
              <Button
                variant="secondary"
                className="flex-1"
                icon={ListPlus}
                disabled={!canStart}
                title="Export with these settings after the one running, from the edit as it is now"
                onClick={() => start(true, [target])}
              >
                Add to queue
              </Button>
            </div>
          ) : (
            <Button variant="primary" size="lg" className="w-full" icon={Download} disabled={!canStart || waiting} onClick={() => start(exporting)}>
              {several ? `Export ${targets.length} videos` : short ? (short.take ? "Export this short" : "Export this clip") : "Export video"}
            </Button>
          )}
        </div>
      </aside>
    </>
  );
};
