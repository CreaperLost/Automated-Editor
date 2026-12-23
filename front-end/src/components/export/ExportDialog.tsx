import React, { useEffect, useState } from "react";
import { CheckCircle2, ChevronDown, ChevronRight, Download, Film, FolderOpen, ListPlus, X, XCircle } from "lucide-react";
import { api, PREVIEW_FRAME_HEADER } from "../../lib/ipc";
import { seekPlayback } from "../../lib/playbackControl";
import { FILE_MANAGER } from "../../lib/projectActions";
import { useProjectStore } from "../../stores/projectStore";
import { useNotesStore } from "../../stores/notesStore";
import { useDebouncedSave } from "../../hooks/useDebouncedSave";
import { CheckPanel } from "./CheckPanel";
import { DeliveryList } from "./DeliveryList";
import { ChangesSinceExport } from "./ChangesSinceExport";
import { SpendSummary } from "./SpendSummary";
import { PackageCard } from "./PackageCard";
import { useUploadPage } from "../../stores/uploadPageStore";
import { ExportLog } from "./ExportLog";
import { Button, IconButton, Segmented, cn, DialogBackdrop } from "../ui";
import type {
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
import { useEscapeKey } from "../../hooks/useEscapeKey";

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
const NO_SHORTS: Short[] = [];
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

interface ExportDialogProps {
  aspectRatio: string;
  editedDurationUs: number;
  destination: string;
  exportJob?: ExportStatus;
  onChooseDestination: () => void;
  /** `queue`: wait behind the export running instead of being refused. */
  onStart: (settings: ExportSettings, queue?: boolean) => void;
  onCancel: () => void;
  onClose: () => void;
}

export const ExportDialog: React.FC<ExportDialogProps> = ({
  aspectRatio,
  editedDurationUs,
  destination,
  exportJob,
  onChooseDestination,
  onStart,
  onCancel,
  onClose,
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

  // The upload page lies over this one: Escape closes it first.
  const uploadPageOpen = useUploadPage((s) => !!s.open);
  useEscapeKey(() => {
    if (!uploadPageOpen) onClose();
  });

  const chosenSettings = (): ExportSettings => ({
    videoCodec: "h264",
    audioCodec: "aac",
    width: resolution.width,
    height: resolution.height,
    fps: preferences.fps,
    quality: custom ? "high" : (preferences.quality as ExportQuality),
    bitrateKbps: custom ? Math.round(preferences.mbps * 1000) : null,
  });
  // Which video this page is about: the whole edit, or one short or clip (PUB-4).
  const shorts = useProjectStore((s) => s.openedProject?.shorts) ?? NO_SHORTS;
  const [picked, setPicked] = useState(() => useProjectStore.getState().openedProject?.shortView ?? "video");
  const short = shorts.find((s) => s.id === picked);
  const target = short ? short.id : "video";
  const [started, setStarted] = useState<string>();
  const [startError, setStartError] = useState<string>();
  const start = (queue = false) => {
    if (custom && !mbpsValid) return;
    setStartError(undefined);
    if (short) {
      const handle = useProjectStore.getState().openedProject?.projectHandle;
      // Its progress shows in the list of exports below and in the bar at the bottom.
      if (handle)
        void api
          .projectShortExport(handle, short.id, chosenSettings(), queue || exporting)
          .then((status) => {
            if (status.state === "failed") setStartError(status.failure?.message ?? "The export did not start");
            else setStarted(status.jobId);
          })
          .catch((err) => setStartError(String(err)));
      return;
    }
    onStart(chosenSettings(), queue);
  };
  // The whole video at 9:16, queued behind any export running: it shows in the list of exports.
  const [vertical, setVertical] = useState<{ queued?: boolean; error?: string }>();
  const startVertical = async () => {
    if (!projectHandle || (custom && !mbpsValid)) return;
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
    const handle = useProjectStore.getState().openedProject?.projectHandle;
    const picture =
      short && handle
        ? api.shortPreviewFrame(handle, short.id, short.layout, 0)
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
  const projectHandle = useProjectStore((s) => s.openedProject?.projectHandle);
  const shortOnShow = useProjectStore((s) => !!s.openedProject?.shortView);
  const [saving, setSaving] = useState<ExportFileKind>();
  const [saved, setSaved] = useState<{ path?: string; error?: string }>();
  const saveFile = async (kind: ExportFileKind) => {
    if (!projectHandle) return;
    setSaving(kind);
    setSaved(undefined);
    try {
      const stem = destination?.replace(/\.[^./\\]*$/, "");
      const beside = stem ? (kind === "editor" ? `${stem} for editors` : `${stem}.${kind}`) : null;
      setSaved({ path: await api.exportFile(projectHandle, kind, null, beside) });
    } catch (err) {
      setSaved({ error: String(err) });
    } finally {
      setSaving(undefined);
    }
  };

  const field = (label: string, control: React.ReactNode, hint?: React.ReactNode) => (
    <div className="space-y-1.5">
      <div className="text-label font-medium text-studio-200">{label}</div>
      {control}
      {hint && <div className="text-meta text-studio-500">{hint}</div>}
    </div>
  );

  return (
    <DialogBackdrop onClose={onClose}>
      <div
        role="dialog"
        aria-modal="true"
        aria-labelledby="export-dialog-title"
        className="w-full max-w-3xl bg-studio-900 border border-studio-700 rounded-panel shadow-dialog overflow-hidden flex flex-col max-h-[90vh]"
      >
        <div className="px-6 py-4 border-b border-studio-800 flex items-start justify-between gap-4">
          <div>
            <h2 id="export-dialog-title" className="text-heading text-studio-100">
              Export video
            </h2>
            <p className="text-label text-studio-400">{short ? "An MP4 file of this short or clip" : "An MP4 file of the whole edit"}</p>
          </div>
          {shorts.length > 0 && (
            <label className="ml-auto flex min-w-0 items-center gap-2 text-label text-studio-300">
              This page is about
              <select className="ui-field max-w-64 min-w-0" value={target} onChange={(e) => { setPicked(e.target.value); setStarted(undefined); setStartError(undefined); }} aria-label="Which video">
                <option value="video">Full video</option>
                {shorts.map((s) => (
                  <option key={s.id} value={s.id}>
                    {s.take ? "Short" : "Clip"}: {s.title}
                  </option>
                ))}
              </select>
            </label>
          )}
          <IconButton icon={X} label="Close (Esc)" onClick={onClose} />
        </div>

        <div className="flex-1 min-h-0 overflow-y-auto">
          <div className="grid gap-6 p-6 md:grid-cols-[minmax(0,2fr)_minmax(0,3fr)]">
            {/* What comes out */}
            <div className="space-y-3">
              <div
                className="w-full rounded-control overflow-hidden border border-studio-700 bg-studio-950 flex items-center justify-center"
                style={{ aspectRatio: `${outWidth} / ${outHeight}`, maxHeight: 320 }}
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
            </div>

            {/* The choices, beside the picture */}
            <div className="space-y-3 min-w-0">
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
              {field(
                "Other files",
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
                  <Button
                    size="sm"
                    variant="secondary"
                    title="The whole video at 9:16: stacked as a short, the screen following the clicks and typing"
                    disabled={vertical?.queued}
                    onClick={() => void startVertical()}
                  >
                    {vertical?.queued ? "9:16 queued" : "9:16 version"}
                  </Button>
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
              </div>
              )}
            </fieldset>
            </div>
          </div>

          {projectHandle && (
            <PackageCard
              projectHandle={projectHandle}
              target={target}
              label={short ? short.title : "Full video"}
              refreshKey={`${revision}:${exportJob?.jobId}:${exportJob?.state}`}
            />
          )}

          <div className="px-6 pb-6">
            <CheckPanel
              disabled={exporting}
              onShow={(timeUs) => {
                seekPlayback(timeUs);
                onClose();
              }}
            />
          </div>

          {exportJob && exportJob.state !== "idle" && (
            <div className="mx-6 mb-6 space-y-2 rounded-control border border-studio-800 bg-studio-850 p-4">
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
          {projectHandle && (
            <ChangesSinceExport
              projectHandle={projectHandle}
              revision={revision}
              refreshKey={`${exportJob?.jobId}:${exportJob?.state}`}
              onShow={(timeUs) => {
                seekPlayback(timeUs);
                onClose();
              }}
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
          {projectHandle && (
            <DeliveryList projectHandle={projectHandle} revision={revision} refreshKey={`${exportJob?.jobId}:${exportJob?.state}:${saved?.path}:${started}`} />
          )}
          {projectHandle && (
            <div className="px-6 pb-6">
              <SpendSummary projectHandle={projectHandle} refreshKey={`${revision}:${exportJob?.state}`} />
            </div>
          )}
        </div>

        <div className="px-6 py-4 border-t border-studio-800 flex items-center justify-end gap-2">
          {startError && (
            <p role="alert" className="mr-auto min-w-0 truncate text-label text-danger-fg" title={startError}>
              {startError}
            </p>
          )}
          {started && !startError && <p className="mr-auto text-label text-studio-300">Exporting: see the list of exports above.</p>}
          {exporting ? (
            <>
              <Button variant="danger" icon={XCircle} onClick={onCancel}>
                Cancel export
              </Button>
              <Button
                variant="secondary"
                icon={ListPlus}
                disabled={custom && !mbpsValid}
                title="Export with these settings after the one running, from the edit as it is now"
                onClick={() => start(true)}
              >
                Add to queue
              </Button>
            </>
          ) : (
            <>
              <Button variant="ghost" onClick={onClose}>
                Close
              </Button>
              <Button variant="primary" size="lg" icon={Download} disabled={custom && !mbpsValid} onClick={() => start()}>
                {short ? (short.take ? "Export this short" : "Export this clip") : "Export video"}
              </Button>
            </>
          )}
        </div>
      </div>
    </DialogBackdrop>
  );
};
