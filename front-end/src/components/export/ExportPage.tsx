import React, { useEffect, useRef, useState } from "react";
import { ChevronRight } from "lucide-react";
import { api } from "../../lib/ipc";
import { withVersions } from "../../lib/shortVersions";
import { finishedFile, targetState, type TargetState } from "../../lib/exportTargets";
import { pausePlayback } from "../../lib/playbackControl";
import { formatTime } from "../../lib/format";
import type { ExportSettings, ExportStatus, PublishUpload, Short } from "../../lib/types";
import { useExportPage, type ExportPageView, type ExportStepNumber } from "../../stores/exportPageStore";
import { useProjectStore } from "../../stores/projectStore";
import { useShortsStore } from "../../stores/shortsStore";
import { useSettingsWindow } from "../../stores/settingsWindowStore";
import { cn } from "../ui";
import { useDeliveries } from "./DeliveryList";
import { ExportStep } from "./ExportStep";
import { UploadStep } from "./UploadStep";

const STATE_TONE: Record<TargetState["kind"], string> = {
  none: "text-studio-400",
  waiting: "text-studio-300",
  exporting: "text-accent-fg",
  failed: "text-danger-fg",
  changed: "text-suggest-fg",
  ready: "text-success-fg",
  uploaded: "text-success-fg",
};

const STEPS: { step: ExportStepNumber; label: string }[] = [
  { step: 1, label: "Export the file" },
  { step: 2, label: "Upload" },
];

const lengthOf = (short: Short) => short.lengthUs ?? short.sourceEndUs - short.sourceStartUs;

/// The Export page (UI-32): in place of the editor, in two steps. One video has no list; several
/// ticked ones stand on the left, each with where it is. Step 2 opens at any time.
export const ExportPage: React.FC<{
  page: ExportPageView;
  aspectRatio: string;
  destination: string;
  exportJob?: ExportStatus;
  onChooseDestination: () => void;
  onStart: (settings: ExportSettings, queue?: boolean) => void;
  onCancel: () => void;
}> = ({ page, aspectRatio, destination, exportJob, onChooseDestination, onStart, onCancel }) => {
  const { projectHandle, step, asked } = page;
  const { pick, setStep, close, changes } = useExportPage();
  const project = useProjectStore((s) => s.openedProject);
  const revision = project?.revision ?? 0;
  const [saves, setSaves] = useState(0);
  // Shorts report on their own: the list is read again as each one starts and ends.
  const shortExports = useShortsStore((s) => Object.values(s.exports).map((e) => e.state).join());
  const deliveries = useDeliveries(projectHandle, revision, `${exportJob?.jobId}:${exportJob?.state}:${saves}:${shortExports}`);
  // A short's versions export as shorts of their own (VAR-1).
  const shorts = withVersions(project?.shorts ?? []);
  // A short deleted meanwhile (by an agent) leaves the page.
  const targets = page.targets.filter((id) => id === "video" || shorts.some((s) => s.id === id));
  const target = targets.includes(page.target) ? page.target : (targets[0] ?? "video");
  const shortOf = (id: string) => shorts.find((s) => s.id === id);
  const short = shortOf(target);
  const labelOf = (id: string) => shortOf(id)?.title ?? "Full video";
  const lengthUs = (id: string) => (shortOf(id) ? lengthOf(shortOf(id)!) : (project?.shortView ? undefined : project?.durationUs));

  // What went up, for each one's state.
  const [uploads, setUploads] = useState<Record<string, PublishUpload[]>>({});
  const [uploaded, setUploaded] = useState(0);
  const ids = targets.join("|");
  useEffect(() => {
    let current = true;
    for (const id of ids.split("|").filter(Boolean)) {
      void api
        .publishPackage(projectHandle, id)
        .then((view) => current && setUploads((all) => ({ ...all, [id]: view?.uploads ?? [] })))
        .catch(() => undefined);
    }
    return () => {
      current = false;
    };
  }, [projectHandle, ids, uploaded, changes]);
  const stateOf = (id: string) => targetState(deliveries.rows, uploads[id] ?? [], id);

  // The editor's own playback stops under the page, and the keys belong to the page.
  const root = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (useProjectStore.getState().isPlaying) void pausePlayback();
    root.current?.focus();
  }, []);
  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key !== "Escape" || event.defaultPrevented) return;
      // A window or menu over the page closes first; in a field Escape only leaves the field.
      if (document.querySelectorAll("[data-modal]").length > 1 || document.querySelector("[role='menu']")) return;
      const field = (event.target as HTMLElement | null)?.closest<HTMLElement>("input, textarea, select");
      if (field) field.blur();
      else close();
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [close]);

  const ask = asked?.target === target ? asked : undefined;
  const finished = finishedFile(deliveries.rows, target);
  // The agent's file, until the user exports a newer edit.
  const askedOlder = ask && deliveries.rows.find((r) => r.outputPath === ask.file)?.older;
  const useAsked = ask && !(askedOlder && finished && !finished.older);
  const file = useAsked ? ask.file : finished?.outputPath;
  const older = useAsked ? askedOlder : finished?.older;
  const state = stateOf(target);
  const length = lengthUs(target);

  return (
    <div ref={root} tabIndex={-1} data-modal data-export-page className="absolute inset-0 z-40 flex gap-1.5 bg-studio-950 p-1.5 outline-hidden">
      {targets.length > 1 && (
        <nav aria-label="Selected for export" className="w-64 shrink-0 flex flex-col rounded-panel border border-studio-800 bg-studio-900">
          <p className="border-b border-studio-800 px-4 py-3 text-label font-medium text-studio-200">{targets.length} selected</p>
          <ul className="flex-1 min-h-0 overflow-y-auto p-2 space-y-1.5">
            {targets.map((id) => {
              const at = stateOf(id);
              const long = lengthUs(id);
              return (
                <li key={id}>
                  <button
                    type="button"
                    aria-current={id === target || undefined}
                    onClick={() => pick(id)}
                    className={cn(
                      "w-full rounded-control border px-3 py-2 text-left transition-colors",
                      id === target ? "border-accent-hover/70 bg-accent/10" : "border-studio-800 bg-studio-850 hover:border-studio-600",
                    )}
                  >
                    <span className="block truncate text-label font-medium text-studio-100">{labelOf(id)}</span>
                    <span className={cn("block text-meta", STATE_TONE[at.kind])}>
                      {long !== undefined && <span className="tabular-nums">{formatTime(long)} · </span>}
                      {at.text}
                    </span>
                    {at.progress !== undefined && (
                      <span className="mt-1 block h-1 overflow-hidden rounded-full bg-studio-800">
                        <span className="block h-full bg-accent-hover" style={{ width: `${at.progress * 100}%` }} />
                      </span>
                    )}
                  </button>
                </li>
              );
            })}
          </ul>
        </nav>
      )}
      <section className="flex-1 min-w-0 flex flex-col overflow-hidden rounded-panel border border-studio-800 bg-studio-900" aria-label="Export">
        <div className="shrink-0 flex items-center gap-1 border-b border-studio-800 px-4 py-2">
          {STEPS.map((s) => (
            <React.Fragment key={s.step}>
              {s.step > 1 && <ChevronRight className="h-4 w-4 text-studio-600" aria-hidden />}
              <button
                type="button"
                aria-current={step === s.step ? "step" : undefined}
                onClick={() => setStep(s.step)}
                className={cn(
                  "inline-flex items-center gap-2 rounded-full py-1 pl-1.5 pr-3 text-label transition-colors",
                  step === s.step ? "bg-accent/15 font-semibold text-studio-100" : "text-studio-400 hover:text-studio-100",
                )}
              >
                <span className={cn("inline-flex h-5 w-5 items-center justify-center rounded-full text-meta font-semibold", step === s.step ? "bg-accent text-white" : "bg-studio-700 text-studio-200")}>{s.step}</span>
                {s.label}
              </button>
            </React.Fragment>
          ))}
          <p className="ml-auto min-w-0 truncate text-label">
            <span className="font-semibold text-studio-100">{labelOf(target)}</span>{" "}
            <span className={cn("text-meta", STATE_TONE[state.kind])}>
              {length !== undefined && `${formatTime(length)} · `}
              {state.text}
            </span>
          </p>
        </div>
        {/* In a narrow window the choices stand over the picture instead of beside it. */}
        <div className="flex-1 min-h-0 flex max-lg:flex-col max-lg:overflow-y-auto">
          {step === 1 ? (
            <ExportStep
              projectHandle={projectHandle}
              short={short}
              targets={targets}
              aspectRatio={aspectRatio}
              editedDurationUs={project?.durationUs ?? 0}
              destination={destination}
              exportJob={exportJob}
              deliveries={deliveries}
              onChooseDestination={onChooseDestination}
              onStart={onStart}
              onCancel={onCancel}
              onClose={close}
              onUpload={(row) => {
                const id = row?.request.shortId ?? (row ? "video" : target);
                if (targets.includes(id)) {
                  pick(id);
                  setStep(2);
                } else useExportPage.getState().show(projectHandle, [id], 2);
              }}
              onSaved={() => setSaves((n) => n + 1)}
            />
          ) : (
            <UploadStep
              key={`${projectHandle}:${target}:${ask?.file ?? ""}`}
              projectHandle={projectHandle}
              target={target}
              label={labelOf(target)}
              file={file}
              older={older}
              asked={ask?.release}
              askedPlaces={ask?.places}
              onOpenAccounts={() => useSettingsWindow.getState().openSettings("accounts")}
              onExport={() => setStep(1)}
              onUploaded={() => setUploaded((n) => n + 1)}
            />
          )}
        </div>
      </section>
    </div>
  );
};
