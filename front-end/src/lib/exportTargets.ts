import type { DeliveryView, PublishUpload } from "./types";

/// What the Export page is about, and where each video on it stands (UI-32).

/**
 * What Export was clicked for: in Edit and Faceless the full video, in Shorts and Clips the ticked
 * ones, or with none ticked the one that is open.
 */
export function exportTargets(workspace: string, shown: string[], ticked: ReadonlySet<string>, openId: string | undefined): string[] {
  if (workspace !== "shorts" && workspace !== "clips") return ["video"];
  const chosen = shown.filter((id) => ticked.has(id));
  return chosen.length > 0 ? chosen : [openId ?? "video"];
}

const ofTarget = (rows: DeliveryView[], target: string) => rows.filter((r) => !r.request.file && (r.request.shortId ?? "video") === target);

/** The finished file of `target` to upload: the newest edit's if there is one. */
export function finishedFile(rows: DeliveryView[], target: string): DeliveryView | undefined {
  const made = ofTarget(rows, target).filter((r) => r.state === "completed" && r.outputPath && !r.missing);
  return made.find((r) => !r.older) ?? made[0];
}

/** The export of `target` that runs or waits, if any. */
export const activeExport = (rows: DeliveryView[], target: string) => {
  const mine = ofTarget(rows, target);
  return mine.find((r) => r.state === "running") ?? mine.find((r) => r.state === "queued");
};

export type TargetState = { kind: "none" | "exporting" | "waiting" | "failed" | "changed" | "ready" | "uploaded"; text: string; progress?: number };

export function targetState(rows: DeliveryView[], uploads: PublishUpload[], target: string): TargetState {
  const active = activeExport(rows, target);
  if (active?.state === "running") return { kind: "exporting", text: `Exporting ${Math.round(active.progress * 100)}%`, progress: active.progress };
  if (active) return { kind: "waiting", text: "Waiting its turn" };
  const file = finishedFile(rows, target);
  if (file?.older) return { kind: "changed", text: "Changed since the export" };
  if (uploads.some((u) => u.status !== "failed" && u.status !== "partial" && u.status !== "draft" && u.status !== "submitting")) return { kind: "uploaded", text: "Uploaded" };
  if (file) return { kind: "ready", text: "Ready to upload" };
  if (ofTarget(rows, target)[0]?.state === "failed") return { kind: "failed", text: "The export failed" };
  return { kind: "none", text: "Not exported yet" };
}
