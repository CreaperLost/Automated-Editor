import React, { useEffect, useState } from "react";
import { ExternalLink, Film, Loader2, RefreshCw, Upload } from "lucide-react";
import { api } from "../../lib/ipc";
import { packageSaver } from "../../lib/packageSaver";
import type { PublishAccounts, PublishPackageView, PublishRelease } from "../../lib/types";
import { PackageEditor } from "./PackageEditor";
import { Button, IconButton, Segmented, cn } from "../ui";
import { useExportPage } from "../../stores/exportPageStore";
import { useSettingsWindow } from "../../stores/settingsWindowStore";
import { AsOnYouTube, ChannelPicture, channelOf } from "./AsOnYouTube";

const STATUS_TEXT: Record<string, string> = {
  submitting: "Sent, no answer yet: upload again to check (it won't post twice)",
  submitted: "With Zernio",
  scheduled: "Scheduled",
  published: "On YouTube",
  draft: "Draft in Zernio",
  failed: "Failed",
  partial: "Failed",
};

/** The time an hour from now. */
const inAnHour = () => localTime(new Date(Date.now() + 3600_000));

/** `d` for the date-time field (local time, minutes). */
function localTime(d: Date) {
  d.setSeconds(0, 0);
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}T${pad(d.getHours())}:${pad(d.getMinutes())}`;
}

const WHO: Record<PublishRelease["kind"], string> = { private: "private", scheduled: "scheduled", draft: "as a draft" };

/**
 * Step 2 of the Export page (UI-32, PUB-1, PUB-2): the title, description, tags and thumbnail, open
 * to change at any time; on the right the finished file, the channel, who sees it and the button.
 * The upload goes to YouTube through Zernio: private, scheduled or a draft, and only on the user's
 * click. Every call is for `projectHandle`, the project whose export this is; the back end refuses
 * them once another project is open.
 */
export const UploadStep: React.FC<{
  projectHandle: string;
  target: string;
  label: string;
  /** The finished export; none until there is one. */
  file?: string;
  /** The export is older than the edit. */
  older?: boolean;
  /** An agent asks for this upload, with this release. */
  asked?: PublishRelease;
  onOpenAccounts: () => void;
  /** To step 1, to make the file. */
  onExport: () => void;
  /** It went up, or its state was read again. */
  onUploaded?: () => void;
}> = ({ projectHandle, target, label, file, older, asked, onOpenAccounts, onExport, onUploaded }) => {
  const [view, setView] = useState<PublishPackageView | null>(null);
  const [accounts, setAccounts] = useState<PublishAccounts | null>(null);
  const [release, setRelease] = useState<PublishRelease["kind"]>(asked?.kind ?? "private");
  const [at, setAt] = useState(() => (asked?.kind === "scheduled" ? localTime(new Date(asked.at)) : inAnHour()));
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState<string>();
  const [done, setDone] = useState<string>();

  const [playing, setPlaying] = useState<{ url?: string; error?: string }>({});
  const [size, setSize] = useState<{ width: number; height: number; durationUs: number }>();
  const changes = useExportPage((s) => s.changes);

  const settingsOpen = useSettingsWindow((s) => s.page !== null);
  useEffect(() => {
    // Read again when Settings closes: the channel may be another.
    if (!settingsOpen) void api.publishAccounts().then(setAccounts).catch(() => undefined);
  }, [target, settingsOpen]);
  useEffect(() => {
    let current = true;
    setPlaying({});
    setSize(undefined);
    if (!file) return;
    void api
      .exportPlayable(projectHandle, file)
      .then((url) => current && setPlaying({ url }))
      .catch((err) => current && setPlaying({ error: String(err) }));
    return () => {
      current = false;
    };
  }, [projectHandle, file]);

  const run = async (what: string, work: () => Promise<void>) => {
    setBusy(what);
    setError(undefined);
    try {
      await work();
    } catch (err) {
      setError(String(err));
    } finally {
      setBusy(null);
    }
  };

  const upload = () =>
    run("upload", async () => {
      if (!file) return;
      // The fields are locked from here on. Send the last change and wait for every save to
      // land; a failed save or a package that isn't ready stops the upload (GAP-016).
      const saved = await packageSaver.flush(projectHandle, target);
      setView(saved);
      if (saved.problem) throw new Error(saved.problem);
      const r: PublishRelease =
        release === "scheduled" ? { kind: "scheduled", at: new Date(at).toISOString() } : { kind: release };
      const result = await api.publishUpload(projectHandle, target, file, r);
      setDone(
        result.youtubeId
          ? `Uploaded (${STATUS_TEXT[result.status] ?? result.status}${result.visibility ? `, YouTube says ${result.visibility}` : ""}).`
          : `Sent to Zernio: ${STATUS_TEXT[result.status] ?? result.status}.`,
      );
      setView(await api.publishPackage(projectHandle, target));
      onUploaded?.();
    });

  const channel = channelOf(accounts);
  // Known once the file is read; a short or clip is upright.
  const tall = size ? size.height > size.width : target !== "video";
  const field = "w-full rounded-control border border-studio-700 bg-studio-950 px-2 text-label text-studio-100 placeholder:text-studio-600 focus:outline-hidden focus:border-accent";

  const goes = release === "scheduled" ? "Schedule on" : "Upload to";
  const waits = !file ? "The upload waits for the finished file." : (view?.problem && `${view.problem}.`) || (accounts && !channel ? "Connect a channel first." : undefined);
  return (
    <>
      <div className="flex-1 min-w-0 overflow-y-auto px-6 py-5 space-y-6 max-lg:flex-none max-lg:overflow-visible" aria-label="Upload to YouTube" role="region">
        {asked && !done && (
          <p className="rounded-control border border-accent/40 bg-accent/10 px-4 py-2.5 text-label text-studio-100">
            Your agent wants to upload this. Look it over: nothing goes up until you press the button on the right.
          </p>
        )}
        <PackageEditor
          key={`${projectHandle}:${target}`}
          projectHandle={projectHandle}
          target={target}
          file={file}
          durationUs={size?.durationUs}
          onChange={setView}
          refreshKey={`${changes}:${done ?? ""}`}
          locked={busy === "upload"}
        />
        {view && (
          <section className="max-w-80 space-y-1.5">
            <p className="text-meta text-studio-400">In a list on YouTube</p>
            <AsOnYouTube view={view} accounts={accounts} durationUs={size?.durationUs} />
          </section>
        )}
      </div>

      <aside aria-label="The finished video" className={cn("max-lg:w-full max-lg:max-w-none max-lg:min-w-0 max-lg:border-l-0 max-lg:border-t shrink-0 flex flex-col border-l border-studio-800", tall ? "w-[36%] max-w-[460px] min-w-[320px]" : "w-[44%] max-w-[640px] min-w-[340px]")}>
        <div className="flex-1 min-h-0 overflow-y-auto p-4 space-y-4">
          <div className="space-y-1.5">
            {!file ? (
              <div className={cn("mx-auto flex flex-col items-center justify-center gap-3 rounded-control border border-dashed border-studio-700 p-4 text-center", tall ? "aspect-9/16 max-h-[48vh]" : "aspect-video w-full")}>
                <Film className="h-6 w-6 text-studio-500" aria-hidden />
                <p className="text-label text-studio-400">The finished video plays here once it is exported. You can fill in the rest meanwhile.</p>
                <Button size="sm" variant="secondary" onClick={onExport}>
                  Export the file
                </Button>
              </div>
            ) : (
              <>
            {playing.error ? (
              <p className="rounded-control border border-studio-800 p-4 text-meta text-danger-fg">It can&apos;t be played here: {playing.error}</p>
            ) : (
              <video
                src={playing.url}
                controls
                preload="metadata"
                aria-label={`${label}: the finished video`}
                className={cn("mx-auto rounded-control bg-black", tall ? "aspect-9/16 max-h-[48vh]" : "aspect-video w-full")}
                onLoadedMetadata={(e) => {
                  const v = e.currentTarget;
                  setSize({ width: v.videoWidth, height: v.videoHeight, durationUs: Math.round(v.duration * 1e6) });
                }}
                onError={() => playing.url && setPlaying({ error: "the window could not open the file" })}
              />
            )}
            <p className="truncate font-mono text-meta text-studio-500 select-text" title={file}>
              {size ? `${size.width}×${size.height} · ` : ""}
              {file.split(/[\\/]/).pop()}
            </p>
                {older && (
                  <p className="text-meta text-suggest-fg">
                    You changed the edit after this export.{" "}
                    <button type="button" className="underline hover:text-studio-100" onClick={onExport}>
                      Export again
                    </button>{" "}
                    to upload the edit as it is now.
                  </p>
                )}
              </>
            )}
          </div>
          <div className="space-y-1.5">
            <p className="text-meta text-studio-400">Upload to</p>
            <div className="flex items-center gap-3 rounded-control border border-studio-700 px-3 py-2">
              {accounts?.connected && channel ? (
                <>
                  <ChannelPicture name={channel.name} picture={channel.picture} className="h-8 w-8" />
                  <span className="min-w-0 flex-1 truncate text-label font-medium text-studio-100">{channel.name}</span>
                </>
              ) : (
                <span className="flex-1 text-label text-studio-500">{accounts ? "No channel connected" : "Reading the channel…"}</span>
              )}
              <Button size="sm" variant="ghost" onClick={onOpenAccounts}>
                {channel ? "Change channel…" : "Connect…"}
              </Button>
            </div>
          </div>
          <div className="space-y-1.5">
            <p className="text-meta text-studio-400">Who sees it</p>
            <div className="flex flex-wrap items-center gap-3">
            <Segmented
              label="Release"
              value={release}
              onChange={setRelease}
              options={[
                { value: "private", label: "Private", title: "On YouTube now, visible only to you" },
                { value: "scheduled", label: "Scheduled", title: "Public at the time you set" },
                { value: "draft", label: "Draft", title: "Kept in Zernio; nothing reaches YouTube" },
              ]}
            />
            {release === "scheduled" && (
              <input type="datetime-local" value={at} onChange={(e) => setAt(e.target.value)} className={cn(field, "h-8 w-56")} />
            )}
            </div>
          </div>
          {error && <p className="text-meta text-danger-fg">{error}</p>}
          {done && <p className="text-meta text-success-fg">{done}</p>}
          {view && view.uploads.length > 0 && (
            <ul className="space-y-1">
              {view.uploads.map((u) => (
                <li key={u.id} className="flex items-center gap-2 text-meta text-studio-400">
                  <span className="text-studio-300">{new Date(u.attemptedAt).toLocaleString()}</span>
                  <span>{u.release.kind}</span>
                  <span className={cn(u.status === "failed" && "text-danger-fg")}>{STATUS_TEXT[u.status] ?? u.status}</span>
                  {u.visibility && <span>· YouTube says {u.visibility}</span>}
                  {u.postId && (
                    <IconButton
                      icon={RefreshCw}
                      size="sm"
                      label="Read the status again"
                      onClick={() =>
                        void run("refresh", async () => {
                          await api.publishRefresh(projectHandle, u.id);
                          setView(await api.publishPackage(projectHandle, target));
                          onUploaded?.();
                        })
                      }
                    />
                  )}
                  {u.youtubeId && (
                    <button
                      type="button"
                      className="inline-flex items-center gap-1 text-accent-fg hover:underline"
                      onClick={() => void api.openUrl(`https://studio.youtube.com/video/${u.youtubeId}/edit`)}
                    >
                      Open in YouTube Studio <ExternalLink className="w-3 h-3" />
                    </button>
                  )}
                </li>
              ))}
            </ul>
          )}
          <p className="text-meta text-studio-500">
            Ads can't be turned on through an upload: check Monetization in YouTube Studio after it arrives.
          </p>
        </div>
        <div className="shrink-0 border-t border-studio-800 p-4 space-y-2">
          {waits && <p className="text-meta text-studio-400">{waits}</p>}
          <Button
            className="w-full"
            variant="primary"
            size="lg"
            icon={busy === "upload" ? Loader2 : Upload}
            disabled={!file || !!busy || !accounts?.connected || !channel || !view || !!view.problem}
            onClick={() => void upload()}
          >
            {busy === "upload" ? "Uploading…" : `${goes} ${channel?.name ?? "YouTube"}${release === "scheduled" ? "" : `, ${WHO[release]}`}`}
          </Button>
        </div>
      </aside>
    </>
  );
};
