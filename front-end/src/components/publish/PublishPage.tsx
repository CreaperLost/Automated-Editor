import React, { useEffect, useState } from "react";
import { ExternalLink, House } from "lucide-react";
import { api } from "../../lib/ipc";
import { withVersions } from "../../lib/shortVersions";
import { finishedFile, targetState, type TargetState } from "../../lib/exportTargets";
import { placeName } from "../../lib/places";
import { formatTime } from "../../lib/format";
import type { IdeasVideo, PublishUpload, Short, YourChannel } from "../../lib/types";
import { useProjectStore } from "../../stores/projectStore";
import { useExportPage } from "../../stores/exportPageStore";
import { useSection } from "../../stores/sectionStore";
import { useSettingsWindow } from "../../stores/settingsWindowStore";
import { Page } from "../navigation/Page";
import { useDeliveries } from "../export/DeliveryList";
import { UploadStep } from "../export/UploadStep";
import { Button, cn } from "../ui";

const TONE: Record<TargetState["kind"], string> = {
  none: "text-studio-400",
  waiting: "text-studio-300",
  exporting: "text-accent-fg",
  failed: "text-danger-fg",
  changed: "text-suggest-fg",
  ready: "text-success-fg",
  uploaded: "text-success-fg",
};

const STATUS: Record<string, string> = {
  submitting: "sent, no answer yet",
  submitted: "with Zernio",
  scheduled: "scheduled",
  published: "posted",
  draft: "draft",
  failed: "failed",
  partial: "failed",
};

const compact = (n: number) => (n >= 1_000_000 ? `${(n / 1_000_000).toFixed(1)}M` : n >= 1000 ? `${Math.round(n / 1000)}k` : String(n));

/** A channel's newest videos, long and short together, newest first. */
const newest = (c: YourChannel, n: number) =>
  [...c.long, ...c.shorts].sort((a, b) => (a.ageDays ?? 1e9) - (b.ageDays ?? 1e9)).slice(0, n);

/**
 * How George's own uploads do (STU-7), from the last refresh in Ideas: each against the channel's
 * usual views. A video posted from this page is marked.
 */
const HowTheyDo: React.FC<{ posted: Set<string> }> = ({ posted }) => {
  const [yours, setYours] = useState<YourChannel[] | null>(null);
  const go = useSection((s) => s.go);
  useEffect(() => {
    void api
      .ideasPage()
      .then((p) => setYours(p?.yours ?? []))
      .catch(() => setYours([]));
  }, []);
  if (!yours) return null;
  const row = (v: IdeasVideo) => (
    <li key={v.id} className="text-meta">
      <button type="button" className="block w-full truncate text-left text-studio-200 hover:underline" title={v.title} onClick={() => void api.openUrl(v.url)}>
        {posted.has(v.id) && <span className="text-accent-fg">● </span>}
        {v.title}
      </button>
      <span className="text-studio-400">
        {v.ratio !== undefined && <span className={cn("font-medium", v.ratio >= 1 ? "text-success-fg" : "text-studio-300")}>×{v.ratio} usual · </span>}
        {v.views !== undefined ? `${v.viewsExact ? "" : "~"}${compact(v.views)} views` : "views unknown"}
        {v.short ? " · short" : ""}
      </span>
    </li>
  );
  return (
    <section aria-label="How your videos do" className="border-t border-studio-800 px-4 py-3">
      <h2 className="text-meta font-medium text-studio-300">How your videos do</h2>
      {yours.length === 0 ? (
        <p className="mt-1 text-meta text-studio-500">
          Mark your own channel as yours in Ideas to see each video against your usual views.{" "}
          <button type="button" className="text-accent-fg hover:underline" onClick={() => go("ideas")}>
            Open Ideas
          </button>
        </p>
      ) : (
        yours.map((c) => (
          <div key={c.url} className="mt-1.5">
            <p className="text-meta text-studio-400">
              {c.name}
              {c.longUsual !== undefined && ` · usual ${compact(c.longUsual)}`}
              {c.shortUsual !== undefined && `, shorts ${compact(c.shortUsual)}`}
            </p>
            <ul className="mt-1 space-y-1">{newest(c, 5).map(row)}</ul>
          </div>
        ))
      )}
      {yours.length > 0 && <p className="mt-1.5 text-meta text-studio-500">From the last refresh in Ideas.</p>}
    </section>
  );
};

const lengthOf = (short: Short) => short.lengthUs ?? short.sourceEndUs - short.sourceStartUs;

/**
 * The Publish section (STU-3): the open video and its shorts and clips on the left, each with where
 * it stands, every post made so far and how the channel's newest videos do (STU-7); on the right the same Upload step as the Export page, on
 * the same saved package (title, description, chapters, captions, places, private or scheduled).
 * Making the file stays on the Export page.
 */
export const PublishPage: React.FC = () => {
  const project = useProjectStore((s) => s.openedProject);
  const go = useSection((s) => s.go);
  if (!project) {
    return (
      <Page
        title="Publish"
        detail="No video is open. Open one on Home to send it to YouTube, TikTok or Instagram."
        actions={
          <Button icon={House} onClick={() => go("home")}>
            Go to Home
          </Button>
        }
      />
    );
  }
  return <PublishVideo key={project.projectHandle} projectHandle={project.projectHandle} />;
};

const PublishVideo: React.FC<{ projectHandle: string }> = ({ projectHandle }) => {
  const project = useProjectStore((s) => s.openedProject);
  const go = useSection((s) => s.go);
  const changes = useExportPage((s) => s.changes);
  const [uploaded, setUploaded] = useState(0);
  const deliveries = useDeliveries(projectHandle, project?.revision ?? 0, String(uploaded));
  const shorts = withVersions(project?.shorts ?? []);
  const targets = ["video", ...shorts.map((s) => s.id)];
  const [target, setTarget] = useState("video");
  const picked = targets.includes(target) ? target : "video";
  const shortOf = (id: string) => shorts.find((s) => s.id === id);
  const labelOf = (id: string) => shortOf(id)?.title ?? "Full video";
  const lengthUs = (id: string) => (shortOf(id) ? lengthOf(shortOf(id)!) : project?.shortView ? undefined : project?.durationUs);

  // Every post of the video and its shorts, for the list and each one's state.
  const [uploads, setUploads] = useState<Record<string, PublishUpload[]>>({});
  const ids = targets.join("|");
  useEffect(() => {
    let current = true;
    for (const id of ids.split("|")) {
      void api
        .publishPackage(projectHandle, id)
        .then((view) => current && setUploads((all) => ({ ...all, [id]: view?.uploads ?? [] })))
        .catch(() => undefined);
    }
    return () => {
      current = false;
    };
  }, [projectHandle, ids, uploaded, changes]);
  const posts = Object.values(uploads)
    .flat()
    .sort((a, b) => b.attemptedAt.localeCompare(a.attemptedAt));

  const finished = finishedFile(deliveries.rows, picked);
  const exportIt = (id: string) => {
    useExportPage.getState().show(projectHandle, [id], 1);
    go("edit");
  };

  return (
    <div className="flex min-h-0 flex-1 gap-1.5 p-1.5 max-lg:flex-col max-lg:overflow-y-auto">
      <nav aria-label="Videos to publish" className="w-64 shrink-0 flex flex-col rounded-panel border border-studio-800 bg-studio-900 max-lg:w-full">
        <div className="border-b border-studio-800 px-4 py-3">
          <h1 className="font-display text-title text-studio-100">Publish</h1>
          <p className="truncate text-meta text-studio-400">{project?.name ?? "This video"} and its shorts</p>
        </div>
        <ul className="min-h-0 overflow-y-auto p-2 space-y-1.5 max-lg:max-h-60">
          {targets.map((id) => {
            const at = targetState(deliveries.rows, uploads[id] ?? [], id);
            const long = lengthUs(id);
            return (
              <li key={id}>
                <button
                  type="button"
                  aria-current={id === picked || undefined}
                  onClick={() => setTarget(id)}
                  className={cn(
                    "w-full rounded-control border px-3 py-2 text-left transition-colors",
                    id === picked ? "border-accent-hover/70 bg-accent/10" : "border-studio-800 bg-studio-850 hover:border-studio-600",
                  )}
                >
                  <span className="block truncate text-label font-medium text-studio-100">{labelOf(id)}</span>
                  <span className={cn("block text-meta", TONE[at.kind])}>
                    {long !== undefined && <span className="tabular-nums">{formatTime(long)} · </span>}
                    {at.text}
                  </span>
                </button>
              </li>
            );
          })}
        </ul>
        <div className="min-h-0 flex-1 overflow-y-auto">
        <section aria-label="Posts so far" className="border-t border-studio-800 px-4 py-3">
          <h2 className="text-meta font-medium text-studio-300">Posts so far</h2>
          {posts.length === 0 ? (
            <p className="mt-1 text-meta text-studio-500">None yet. Nothing goes out without your click.</p>
          ) : (
            <ul className="mt-1 space-y-1.5">
              {posts.map((u) => {
                const link = u.youtubeId ? `https://studio.youtube.com/video/${u.youtubeId}/edit` : u.link;
                return (
                  <li key={u.id} className="text-meta">
                    <span className="block truncate text-studio-200">
                      {placeName(u.place)} · {labelOf(u.target)}
                    </span>
                    <span className={cn("text-studio-400", u.status === "failed" && "text-danger-fg")}>
                      {new Date(u.attemptedAt).toLocaleDateString()} · {STATUS[u.status] ?? u.status}
                    </span>
                    {link && (
                      <button type="button" className="ml-2 inline-flex items-center gap-1 text-accent-fg hover:underline" onClick={() => void api.openUrl(link)}>
                        Open <ExternalLink className="h-3 w-3" />
                      </button>
                    )}
                  </li>
                );
              })}
            </ul>
          )}
        </section>
        <HowTheyDo posted={new Set(posts.flatMap((u) => (u.youtubeId ? [u.youtubeId] : [])))} />
        </div>
      </nav>
      <section aria-label={`Publish ${labelOf(picked)}`} className="flex-1 min-w-0 flex overflow-hidden rounded-panel border border-studio-800 bg-studio-900 max-lg:flex-col max-lg:overflow-visible">
        <UploadStep
          key={`${projectHandle}:${picked}`}
          projectHandle={projectHandle}
          target={picked}
          label={labelOf(picked)}
          file={finished?.outputPath}
          older={finished?.older}
          onOpenAccounts={() => useSettingsWindow.getState().openSettings("accounts")}
          onExport={() => exportIt(picked)}
          onUploaded={() => setUploaded((n) => n + 1)}
        />
      </section>
    </div>
  );
};
