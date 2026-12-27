import React, { useCallback, useEffect, useState } from "react";
import { Check, EllipsisVertical, Lightbulb, ListChecks, Loader2, Play, RefreshCw, Square, Undo2, X } from "lucide-react";
import { api } from "../../lib/ipc";
import { errorMessage } from "../../lib/format";
import { ageText, filterVideos, lengthOf, ratioTone, refreshedText, timesText, viewsText, type VideoFilter } from "../../lib/ideas";
import type { Idea, IdeaStatus, IdeasChannel, IdeasFormat, IdeasPage as Page_, IdeasVideo, OpenedProject, YourChannel } from "../../lib/types";
import { usePickedChannel } from "../../stores/channelStore";
import { useJobsStore } from "../../stores/jobsStore";
import { useSettingsWindow } from "../../stores/settingsWindowStore";
import { Card, Page } from "../navigation/Page";
import { Badge, Button, IconButton, Menu, Notice, Segmented, Tabs, cn, type MenuEntry } from "../ui";

type Tab = "ideas" | "yours" | "videos" | "formats" | "channels";

const open = (url: string) => void api.openUrl(url);

/** "28×" coloured by how far over the channel's usual it is. */
const Times: React.FC<{ ratio?: number; className?: string }> = ({ ratio, className }) => {
  const tone = ratioTone(ratio);
  return (
    <span
      title="Views against the channel's usual (its median of the last 30)"
      className={cn("tabular-nums font-semibold", tone === "hit" ? "text-success-fg" : tone === "good" ? "text-accent-fg" : "text-studio-400", className)}
    >
      {timesText(ratio)}
    </span>
  );
};

/** One video in a line: its numbers, its channel and title, a link to it. */
const VideoLine: React.FC<{ video: IdeasVideo; showFormats?: boolean; compact?: boolean; daily?: boolean }> = ({ video, showFormats = true, compact = false, daily = false }) => (
  <button
    type="button"
    onClick={() => open(video.url)}
    title="Open on YouTube"
    className={cn(
      "group grid w-full grid-cols-[3.25rem_1fr] items-baseline gap-x-3 rounded-control px-2 py-1.5 text-left hover:bg-studio-850",
      !compact && "sm:grid-cols-[3.25rem_4.5rem_8.5rem_1fr]",
    )}
  >
    <Times ratio={video.ratio} className="text-body" />
    {!compact && <span className="hidden text-label tabular-nums text-studio-300 sm:block">{viewsText(video.views, video.viewsExact)}</span>}
    {!compact && <span className="hidden truncate text-label text-studio-400 sm:block">{video.channel}</span>}
    <span className="min-w-0">
      <span className="block truncate text-body text-studio-100 group-hover:underline">{video.title}</span>
      <span className="block truncate text-meta text-studio-400">
        <span className={cn(!compact && "sm:hidden")}>
          {video.channel && `${video.channel} · `}
          {viewsText(video.views, video.viewsExact)} ·{" "}
        </span>
        {ageText(video.ageDays, video.dateExact)}
        {lengthOf(video) && ` · ${lengthOf(video)}`}
        {daily && video.perDay !== undefined && ` · ${viewsText(video.perDay)} a day`}
        {daily && video.growth !== undefined && ` · ${viewsText(video.growth)} a day since the refresh before`}
        {showFormats && video.formats.length > 0 && <span className="text-suggest-fg"> · {video.formats.join(", ")}</span>}
      </span>
    </span>
  </button>
);

/** One of your channels: its usual, then its newest long videos and shorts against it (STU-7). */
const YourChannelCard: React.FC<{ channel: YourChannel }> = ({ channel }) => {
  const usual = (views: number | undefined, kind: string) => (views === undefined ? `too few ${kind} for a usual` : `usually ${viewsText(views)} a ${kind.replace(/s$/, "")}`);
  const list = (title: string, videos: IdeasVideo[]) =>
    videos.length > 0 && (
      <div className="mt-3">
        <h3 className="px-2 text-label font-semibold text-studio-300">{title}</h3>
        <div className="-mx-2 mt-1">
          {videos.map((v) => (
            <VideoLine key={v.id} video={{ ...v, channel: "" }} showFormats={false} compact daily />
          ))}
        </div>
      </div>
    );
  return (
    <Card
      title={channel.name}
      actions={
        <Button size="sm" variant="ghost" onClick={() => open(channel.url)}>
          Open on YouTube
        </Button>
      }
    >
      <p className="text-label text-studio-400">
        {[channel.subscribers !== undefined && `${viewsText(channel.subscribers)} subscribers`, usual(channel.longUsual, "long videos"), usual(channel.shortUsual, "shorts")].filter(Boolean).join(" · ")}
      </p>
      {channel.long.length + channel.shorts.length === 0 && <p className="mt-3 text-body text-studio-400">No videos read yet. Refresh to read them.</p>}
      {list("Long videos", channel.long)}
      {list("Shorts", channel.shorts)}
    </Card>
  );
};

const STATUS: Record<IdeaStatus, { label: string; tone: "accent" | "suggest" | "success" | "neutral" }> = {
  idea: { label: "Idea", tone: "accent" },
  making: { label: "Making", tone: "suggest" },
  made: { label: "Made", tone: "success" },
  dropped: { label: "Dropped", tone: "neutral" },
};

const IdeaCard: React.FC<{
  idea: Idea;
  busy: boolean;
  /** Making it starts a faceless video. */
  faceless: boolean;
  onMake: () => void;
  onStatus: (status: IdeaStatus) => void;
}> = ({ idea, busy, faceless, onMake, onStatus }) => {
  const entries: MenuEntry[] =
    idea.status === "dropped"
      ? [{ label: "Bring it back", icon: Undo2, onSelect: () => onStatus(idea.project ? "making" : "idea") }]
      : [
          { label: "Mark as made", icon: Check, onSelect: () => onStatus("made"), disabled: idea.status === "made" },
          { label: "Drop it", icon: X, onSelect: () => onStatus("dropped"), danger: true },
        ];
  return (
    <Card label={idea.title} className={cn(idea.status === "dropped" && "opacity-60")}>
      <div className="flex items-start gap-3">
        <div className="min-w-0 flex-1">
          <h3 className="text-title text-studio-100">{idea.title}</h3>
          <div className="mt-1.5 flex flex-wrap gap-1.5">
            <Badge tone={STATUS[idea.status].tone}>{STATUS[idea.status].label}</Badge>
            <Badge>{idea.length === "short" ? "Short" : "Long video"}</Badge>
            {idea.format && <Badge tone="suggest">{idea.format}</Badge>}
          </div>
        </div>
        <Menu
          label={`More for ${idea.title}`}
          align="right"
          width={200}
          entries={entries}
          trigger={({ toggle, ref }) => <IconButton ref={ref} icon={EllipsisVertical} label="More" onClick={toggle} />}
        />
      </div>
      {idea.why && <p className="mt-3 text-body text-studio-300">{idea.why}</p>}
      {idea.sources.length > 0 && (
        <div className="mt-3">
          <h4 className="mb-1 text-meta font-semibold uppercase tracking-wide text-studio-500">From</h4>
          <div className="-mx-2">
            {idea.sources.map((v) => (
              <VideoLine key={v.id} video={v} showFormats={false} compact />
            ))}
          </div>
        </div>
      )}
      {idea.record.length > 0 && (
        <div className="mt-3">
          <h4 className="mb-1 text-meta font-semibold uppercase tracking-wide text-studio-500">To record</h4>
          <ol className="space-y-1">
            {idea.record.map((step, i) => (
              <li key={i} className="flex gap-2 text-body text-studio-200">
                <span className="w-5 shrink-0 text-right tabular-nums text-studio-500">{i + 1}.</span>
                <span className="min-w-0">{step}</span>
              </li>
            ))}
          </ol>
        </div>
      )}
      {idea.status !== "dropped" && idea.status !== "made" && (
        <div className="mt-4 flex flex-wrap items-center gap-2">
          <Button variant={idea.project ? "secondary" : "primary"} icon={idea.project ? Play : ListChecks}
            disabled={busy}
            onClick={onMake}
            title={idea.project ? undefined : faceless ? "Starts a faceless video on this idea, in this niche's kind" : "Makes a video with this list of what to record, and opens Record"}
          >
            {idea.project ? "Open its video" : "Make it"}
          </Button>
          {!idea.project && <span className="text-meta text-studio-400">Makes a video with this list to record, and opens Record.</span>}
        </div>
      )}
    </Card>
  );
};

const FormatCard: React.FC<{ format: IdeasFormat; onVideos: () => void }> = ({ format, onVideos }) => (
  <Card label={format.name} className="flex flex-col">
    <div className="flex items-baseline gap-3">
      <h3 className="min-w-0 flex-1 text-title text-studio-100">{format.name}</h3>
      <Times ratio={format.score} className="text-display" />
    </div>
    <p className="mt-0.5 text-meta text-studio-400">
      {format.videos} video{format.videos === 1 ? "" : "s"} on {format.channels} channel{format.channels === 1 ? "" : "s"}, {format.lastWeek} this week
      {format.bestLength && `, best ${format.bestLength}`}
      {!format.sure && format.videos > 0 && ". Too few to be sure"}
    </p>
    {format.note && <p className="mt-2 text-body text-studio-300">{format.note}</p>}
    {format.madeByYou && (
      <button type="button" onClick={() => open(format.madeByYou!.url)} className="mt-2 text-left text-meta text-suggest-fg hover:underline">
        You made one {ageText(format.madeByYou.ageDays)}, so it is not suggested: “{format.madeByYou.title}”
      </button>
    )}
    {format.best.length > 0 ? (
      <div className="-mx-2 mt-2 flex-1">
        {format.best.map((v) => (
          <VideoLine key={v.id} video={v} showFormats={false} compact />
        ))}
      </div>
    ) : (
      <p className="mt-2 flex-1 text-meta text-studio-500">No video of theirs in the last 30 days.</p>
    )}
    {format.videos > format.best.length && (
      <Button variant="ghost" size="sm" className="mt-2 self-start" onClick={onVideos}>
        All {format.videos} videos
      </Button>
    )}
  </Card>
);

const TAGS: Record<IdeasChannel["tag"], string> = { mine: "Yours", peer: "Your size", big: "Sets trends" };

const ChannelRow: React.FC<{ channel: IdeasChannel }> = ({ channel }) => (
  <button type="button" onClick={() => open(channel.url)} className="group flex w-full items-start gap-3 rounded-control px-2 py-2 text-left hover:bg-studio-850">
    <div className="min-w-0 flex-1">
      <div className="flex flex-wrap items-center gap-2">
        <span className="text-body font-medium text-studio-100 group-hover:underline">{channel.name}</span>
        <Badge tone={channel.tag === "mine" ? "accent" : channel.tag === "peer" ? "suggest" : "neutral"}>{TAGS[channel.tag]}</Badge>
      </div>
      <p className="truncate text-meta text-studio-400">
        {channel.note ?? `@${channel.handle}`}
      </p>
      {channel.problem && <p className="text-meta text-danger-fg">Not read last time: {channel.problem}</p>}
    </div>
    <div className="shrink-0 text-right text-meta text-studio-400">
      <div className="tabular-nums text-label text-studio-200">{channel.longMedian !== undefined ? `${viewsText(channel.longMedian, false)} usual` : "–"}</div>
      <div>
        {channel.onTopic} of {channel.longRead} on the topic
      </div>
      {channel.newestDays !== undefined && <div>newest {ageText(channel.newestDays)}</div>}
    </div>
  </button>
);

/** The Ideas section (TRK-5): what the followed channels do, and what to make next. */
export const IdeasPage: React.FC<{ onOpened: (opened: OpenedProject) => void }> = ({ onOpened }) => {
  const [page, setPage] = useState<Page_ | null>(null);
  const [slug, setSlug] = useState<string | undefined>();
  const [tab, setTab] = useState<Tab>("ideas");
  const [filter, setFilter] = useState<VideoFilter>("all");
  const [format, setFormat] = useState<string>("");
  const [error, setError] = useState<string | null>(null);
  const [said, setSaid] = useState<string | null>(null);
  const [refreshing, setRefreshing] = useState(false);
  const [busy, setBusy] = useState(false);
  const job = useJobsStore((s) => s.jobs.find((j) => j.kind === "research" && (j.state === "running" || j.state === "stopping")));
  const askJob = useJobsStore((s) => s.ask);

  const load = useCallback(
    (profile?: string) =>
      api
        .ideasPage(profile)
        .then((p) => {
          setPage(p);
          setSlug(p.slug);
        })
        .catch((e) => setError(errorMessage(e))),
    [],
  );
  // A channel picked shows its own research only (STU-9); one with none shows nothing.
  const channel = usePickedChannel();
  const channelProfile = channel?.profile;
  const noResearch = !!channel && !channelProfile;
  const openSettings = useSettingsWindow((s) => s.openSettings);
  useEffect(() => {
    if (noResearch) setPage(null);
    else void load(channelProfile);
  }, [load, channelProfile, noResearch]);

  const refresh = async () => {
    if (!page) return;
    setRefreshing(true);
    setError(null);
    setSaid(null);
    try {
      setSaid((await api.ideasRefresh(page.slug)).replace(/ Next: .*$/, ""));
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setRefreshing(false);
      void load(page.slug);
    }
  };

  const make = async (idea: Idea) => {
    if (!page) return;
    setBusy(true);
    setError(null);
    try {
      onOpened(await api.ideaMake(page.slug, idea.title));
    } catch (e) {
      setError(errorMessage(e));
      void load(page.slug);
    } finally {
      setBusy(false);
    }
  };

  /** A niche of the list, or a starter niche added first (TRK-7). */
  const pickNiche = async (value: string) => {
    if (!value.startsWith("add:")) return void load(value);
    setBusy(true);
    setError(null);
    try {
      const added = await api.ideasAddNiche(value.slice(4));
      setSlug(added.slug);
      setPage(added);
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  };

  const status = async (idea: Idea, to: IdeaStatus) => {
    if (!page) return;
    try {
      setPage(await api.ideaStatus(page.slug, idea.title, to));
    } catch (e) {
      setError(errorMessage(e));
    }
  };

  const open_ = page?.ideas.filter((i) => i.status !== "dropped") ?? [];
  const dropped = page?.ideas.filter((i) => i.status === "dropped") ?? [];
  const videos = page ? filterVideos(page.videos, filter, format || undefined) : [];
  const when = refreshedText(page?.refreshed);

  return (
    <Page
      title="Ideas"
      detail={page ? `${channel ? `${channel.name}, from ` : ""}${page.title}: ${page.channels.length} channels followed${when ? `. ${when}` : ""}` : "What to make next"}
      actions={
        page && (
          <>
            {(page.profiles.length > 1 || page.starters.length > 0) && !channel && (
              <select aria-label="Niche" className="ui-field" value={slug} disabled={busy} onChange={(e) => void pickNiche(e.target.value)}>
                {page.profiles.map((p) => (
                  <option key={p.slug} value={p.slug}>
                    {p.title}
                  </option>
                ))}
                {page.starters.length > 0 && (
                  <optgroup label="Add a niche">
                    {page.starters.map((p) => (
                      <option key={p.slug} value={`add:${p.slug}`}>
                        {p.title}
                      </option>
                    ))}
                  </optgroup>
                )}
              </select>
            )}
            {refreshing ? (
              <>
                <span className="inline-flex items-center gap-2 text-label text-studio-300">
                  <Loader2 className="h-4 w-4 animate-spin" aria-hidden />
                  {job?.fraction !== undefined ? `Reading channels, ${Math.round(job.fraction * 100)}%` : "Reading channels"}
                </span>
                <Button icon={Square} disabled={!job || job.state === "stopping"} onClick={() => job && void askJob(job.id, "cancel")}>
                  Stop
                </Button>
              </>
            ) : (
              <Button icon={RefreshCw} onClick={() => void refresh()} title={`Reads the latest videos of the ${page.channels.length} channels: about a minute`}>
                Refresh
              </Button>
            )}
          </>
        )
      }
    >
      <div className="mt-4 space-y-3">
        {error && (
          <Notice tone="danger" onDismiss={() => setError(null)} className="rounded-control border">
            {error}
          </Notice>
        )}
        {said && (
          <Notice tone="accent" onDismiss={() => setSaid(null)} className="rounded-control border">
            {said}
          </Notice>
        )}
        {noResearch && channel && (
          <Notice tone="suggest" className="rounded-control border">
            {channel.name} follows no channels yet, so it has no ideas here.{" "}
            <button type="button" className="underline" onClick={() => openSettings("channels")}>
              Pick its research in Settings › Channels
            </button>
          </Notice>
        )}
        {page && !page.refreshed && !refreshing && (
          <Notice tone="suggest" className="rounded-control border">
            Nothing read yet. Refresh reads the latest videos of the {page.channels.length} channels, in about a minute.
          </Notice>
        )}
        {page?.refreshed?.old && !refreshing && (
          <Notice tone="suggest" className="rounded-control border">
            These numbers are {page.refreshed.daysAgo} days old. Refresh before you pick an idea.
          </Notice>
        )}
      </div>

      {page && (
        <>
          <Tabs
            label="Ideas pages"
            className="mt-4 overflow-x-auto border-b border-studio-800 [&>button]:shrink-0 [&>button]:whitespace-nowrap"
            value={tab}
            onChange={setTab}
            items={[
              { value: "ideas", label: `Ideas${open_.length ? ` (${open_.length})` : ""}` },
              { value: "yours", label: "Yours" },
              { value: "videos", label: "Videos" },
              { value: "formats", label: "Formats" },
              { value: "channels", label: "Channels" },
            ]}
          />
          <div className="mt-4 pb-8">
            {tab === "ideas" && (
              <div className="space-y-4">
                {open_.length === 0 && (
                  <Card>
                    <div className="flex gap-3">
                      <Lightbulb className="mt-0.5 h-5 w-5 shrink-0 text-accent-fg" aria-hidden />
                      <div className="text-body text-studio-300">
                        <p className="text-studio-100">No ideas kept yet.</p>
                        <p className="mt-1">
                          Ask your agent “What {page.title.replace(/ creators$/i, "")} video should I make next?”. It reads these channels and keeps five ideas here, each with the videos it
                          comes from{page.language ? `, a title in ${page.language}` : ""} and what to record.
                        </p>
                      </div>
                    </div>
                  </Card>
                )}
                <div className="grid gap-4 lg:grid-cols-2">
                  {open_.map((idea) => (
                    <IdeaCard key={idea.title} idea={idea} busy={busy} faceless={page.faceless} onMake={() => void make(idea)} onStatus={(to) => void status(idea, to)} />
                  ))}
                </div>
                {dropped.length > 0 && (
                  <details className="rounded-panel border border-studio-800 bg-studio-900 p-4">
                    <summary className="cursor-pointer text-label text-studio-300">Dropped ({dropped.length})</summary>
                    <div className="mt-3 grid gap-4 lg:grid-cols-2">
                      {dropped.map((idea) => (
                        <IdeaCard key={idea.title} idea={idea} busy={busy} faceless={page.faceless} onMake={() => void make(idea)} onStatus={(to) => void status(idea, to)} />
                      ))}
                    </div>
                  </details>
                )}
              </div>
            )}

            {tab === "videos" && (
              <Card>
                <div className="mb-3 flex flex-wrap items-center gap-2">
                  <Segmented
                    label="Length"
                    size="sm"
                    value={filter}
                    onChange={setFilter}
                    options={[
                      { value: "all", label: "All" },
                      { value: "long", label: "Long" },
                      { value: "shorts", label: "Shorts" },
                    ]}
                  />
                  <select aria-label="Format" className="ui-field min-w-0 max-w-full" value={format} onChange={(e) => setFormat(e.target.value)}>
                    <option value="">Every format</option>
                    {page.formats.map((f) => (
                      <option key={f.name} value={f.name}>
                        {f.name}
                      </option>
                    ))}
                  </select>
                  <span className="text-meta text-studio-400">
                    {videos.length} on the topic, last 30 days, best first
                  </span>
                </div>
                <div className="-mx-2 hidden grid-cols-[3.25rem_4.5rem_8.5rem_1fr] gap-x-3 px-2 pb-1 text-meta font-semibold uppercase tracking-wide text-studio-500 sm:grid">
                  <span title="Views against the channel's usual">×</span>
                  <span>Views</span>
                  <span>Channel</span>
                  <span>Video</span>
                </div>
                <div className="-mx-2">
                  {videos.map((v) => (
                    <VideoLine key={v.id} video={v} />
                  ))}
                  {videos.length === 0 && <p className="px-2 py-3 text-body text-studio-400">No video here.</p>}
                </div>
                <p className="mt-3 text-meta text-studio-500">× is views against the channel's usual (its median of the last 30). ~ is rounded by YouTube.</p>
              </Card>
            )}

            {tab === "formats" && (
              <div className="grid gap-4 md:grid-cols-2 xl:grid-cols-3">
                {page.formats.map((f) => (
                  <FormatCard
                    key={f.name}
                    format={f}
                    onVideos={() => {
                      setFormat(f.name);
                      setFilter("all");
                      setTab("videos");
                    }}
                  />
                ))}
              </div>
            )}

            {tab === "yours" && (
              <div className="space-y-4">
                {page.yours.length === 0 ? (
                  <Card>
                    <p className="text-body text-studio-400">None of these channels is yours. Ask your agent to follow your channel, tagged as yours, with a link to it.</p>
                  </Card>
                ) : (
                  page.yours.map((c) => <YourChannelCard key={c.url} channel={c} />)
                )}
                <p className="text-meta text-studio-500">
                  Each number is views against the channel's own usual: the middle of its last 30 long videos, or 30 shorts. Public numbers only; “~” means YouTube rounded it.
                </p>
              </div>
            )}

            {tab === "channels" && (
              <Card title={`${page.channels.length} channels`}>
                <div className="-mx-2 divide-y divide-studio-800">
                  {page.channels.map((c) => (
                    <ChannelRow key={c.id} channel={c} />
                  ))}
                </div>
                <p className="mt-3 text-meta text-studio-500">Your agent adds and removes channels: “follow this channel” with a link.</p>
              </Card>
            )}
          </div>
        </>
      )}
    </Page>
  );
};

export default IdeasPage;
