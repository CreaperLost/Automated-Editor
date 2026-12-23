import React, { useEffect, useState } from "react";
import { Pencil, Upload } from "lucide-react";
import { api } from "../../lib/ipc";
import type { DeliveryView, PublishAccounts, PublishPackageView } from "../../lib/types";
import { useSettingsWindow } from "../../stores/settingsWindowStore";
import { useUploadPage } from "../../stores/uploadPageStore";
import { Button, cn } from "../ui";
import { ChannelPicture, channelOf } from "./AsOnYouTube";
import { PackageEditor, packageGaps } from "./PackageEditor";

/** What the chosen video goes on YouTube with (PUB-4): read at a glance, changed under Edit, at
 *  any time, also while it exports. Once it is exported, the way to the upload page. */
export const PackageCard: React.FC<{
  projectHandle: string;
  /** `video`, or a short's or clip's id. */
  target: string;
  label: string;
  refreshKey: string;
}> = ({ projectHandle, target, label, refreshKey }) => {
  const [view, setView] = useState<PublishPackageView | null>(null);
  const [accounts, setAccounts] = useState<PublishAccounts | null>(null);
  const [exported, setExported] = useState<DeliveryView>();
  const [editing, setEditing] = useState(false);
  const changes = useUploadPage((s) => s.changes);
  const pageOpen = useUploadPage((s) => !!s.open);
  const show = useUploadPage((s) => s.show);
  const settingsOpen = useSettingsWindow((s) => s.page !== null);
  const openSettings = useSettingsWindow((s) => s.openSettings);
  useEffect(() => {
    if (!settingsOpen) void api.publishAccounts().then(setAccounts).catch(() => undefined);
  }, [settingsOpen]);
  useEffect(() => {
    let current = true;
    void api
      .exportDeliveries(projectHandle)
      .then((rows) => {
        if (!current) return;
        const made = rows.filter((r) => r.state === "completed" && r.outputPath && !r.missing && !r.request.file && (r.request.shortId ?? "video") === target);
        setExported(made.find((r) => !r.older) ?? made[0]);
      })
      .catch(() => undefined);
    return () => {
      current = false;
    };
  }, [projectHandle, target, refreshKey]);

  const gaps = packageGaps(view);
  const channel = channelOf(accounts);
  return (
    <section aria-label={`YouTube: ${label}`} className="mx-6 mb-6 rounded-control border border-studio-800 p-3 space-y-3">
      <div className="flex items-center gap-2">
        <h3 className="text-label font-medium text-studio-200">On YouTube</h3>
        <span className={cn("min-w-0 truncate text-meta", gaps.length ? "text-studio-400" : "text-success-fg")}>
          {view ? (gaps.length ? `Still needs ${gaps.join(", ")}` : "Ready") : ""}
        </span>
        <div className="ml-auto flex items-center gap-2 text-meta text-studio-300">
          {channel ? (
            <>
              <ChannelPicture name={channel.name} picture={channel.picture} className="h-5 w-5 text-meta!" />
              <span className="max-w-40 truncate">{channel.name}</span>
            </>
          ) : (
            <span className="text-studio-500">{accounts ? "No channel connected" : "Reading the channel…"}</span>
          )}
          <Button size="sm" variant="ghost" onClick={() => openSettings("accounts")}>
            {channel ? "Change channel…" : "Connect…"}
          </Button>
        </div>
      </div>
      {!editing && view && (
        <div className="flex gap-3">
          <div className="h-[81px] w-36 shrink-0 overflow-hidden rounded-control border border-studio-800 bg-studio-950 flex items-center justify-center">
            {view.thumbnailData ? (
              <img src={view.thumbnailData} alt={`${label}: the thumbnail`} className="h-full w-full object-contain" />
            ) : (
              <span className="text-meta text-studio-500">No thumbnail</span>
            )}
          </div>
          <div className="min-w-0 flex-1 space-y-1">
            <p className={cn("text-body font-medium line-clamp-2", view.package.title.trim() ? "text-studio-100" : "text-studio-500")}>
              {view.package.title.trim() || "No title yet"}
            </p>
            <p className="line-clamp-2 text-meta text-studio-400">{view.package.description.trim() || "No description yet"}</p>
            {view.package.tags.length > 0 && <p className="truncate text-meta text-studio-500">{view.package.tags.join(", ")}</p>}
            {(view.package.agentSet?.length ?? 0) > 0 && (
              <p className="text-meta text-accent-fg">Set by your agent: {view.package.agentSet!.map((f) => (f === "aiDisclosure" ? "AI label" : f)).join(", ")}</p>
            )}
          </div>
        </div>
      )}
      {/* Mounted while closed too: the lines above read what it reads. */}
      <div className={cn(!editing && "hidden")}>
        <PackageEditor
          key={`${projectHandle}:${target}`}
          projectHandle={projectHandle}
          target={target}
          onChange={setView}
          refreshKey={`${changes}:${pageOpen}`}
        />
      </div>
      <div className="flex items-center gap-2">
        <Button size="sm" variant="secondary" icon={Pencil} aria-expanded={editing} onClick={() => setEditing((e) => !e)}>
          {editing ? "Done" : "Edit"}
        </Button>
        <Button
          size="sm"
          variant="secondary"
          icon={Upload}
          disabled={!exported}
          onClick={() => exported && show(projectHandle, { target, label, file: exported.outputPath!, older: exported.older })}
        >
          Look it over and upload…
        </Button>
        <span className="text-meta text-studio-500">
          {exported ? (exported.older ? "The export is older than the edit." : "Nothing goes up before you press Upload there.") : "Export it first."}
        </span>
      </div>
    </section>
  );
};
