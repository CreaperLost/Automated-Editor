import React, { useEffect, useState } from "react";
import { Check, ChevronsUpDown, Clapperboard, EllipsisVertical, FilePlus2, Film, Folder, FolderOpen, Plus, Scissors, Tv, X } from "lucide-react";
import { STAGES, dayText, nextStep, samePath, stageText, stepsReached, toContinue, videoFacts, type NextGoes } from "../../lib/home";
import { FILE_MANAGER } from "../../lib/projectActions";
import { api } from "../../lib/ipc";
import type { FindHit, HomeVideo, StudioChannel } from "../../lib/types";
import { useChannels, usePickedChannel } from "../../stores/channelStore";
import { useHome } from "../../stores/homeStore";
import { useSettingsWindow } from "../../stores/settingsWindowStore";
import { ChannelDot, channelEntries, channelLabel } from "../navigation/ChannelSwitcher";
import { useProjectStore } from "../../stores/projectStore";
import { Card, Page } from "../navigation/Page";
import { Badge, Button, IconButton, Menu, MenuButton, Notice, cn, type MenuEntry } from "../ui";
import { FindBox } from "./FindBox";
import { FolderPicture } from "./FolderPicture";

export interface NewVideoActions {
  onEditRecording: () => void;
  onStartEmpty: () => void;
  onFaceless: () => void;
  onOpenFolder: () => void;
}

/** The ways to start or open a video, each once: the menu and an empty Home list the same. */
const waysToStart = (on: NewVideoActions) => [
  { icon: Film, label: "Edit a recording", detail: "Start from a .aero recording: zooms from your clicks, the camera and every sound track.", go: on.onEditRecording },
  { icon: FilePlus2, label: "Start an empty project", detail: "Build a video from imported clips, images and audio.", go: on.onStartEmpty },
  { icon: Clapperboard, label: "Faceless video", detail: "Long or short, made from a topic: research, script, narration and graphics, no camera.", go: on.onFaceless },
  { icon: FolderOpen, label: "Open a project or recording folder…", detail: "One that is not on Home.", go: on.onOpenFolder },
];

export const NewVideoMenu: React.FC<{ busy: boolean } & NewVideoActions> = ({ busy, ...on }) => {
  const channel = usePickedChannel();
  const heading: MenuEntry = channel
    ? { kind: "heading", label: `In ${channel.name}`, detail: `It starts with the ${channel.preset} preset${channel.style ? ` and the ${channel.style} style` : ""}.` }
    : { kind: "heading", label: "In no channel", detail: "Pick a channel in the side bar first, and the video starts with its look." };
  return (
    <Menu
      label="New video"
      align="right"
      width={320}
      entries={[heading, ...waysToStart(on).map(({ icon, label, detail, go }): MenuEntry => ({ icon, label, hint: detail, onSelect: go, disabled: busy }))]}
      trigger={({ open, toggle, ref }) => (
        <MenuButton ref={ref} open={open} onClick={toggle} icon={Plus} className="border-accent-hover/40! bg-accent! text-white! hover:bg-accent-hover! [&>svg]:text-white!">
          New video
        </MenuButton>
      )}
    />
  );
};

/** Five steps with their names, for the video Home puts first. */
const Steps: React.FC<{ video: HomeVideo }> = ({ video }) => {
  const reached = stepsReached(video.stage);
  return (
    <ol aria-label="How far it is" className="flex max-w-xl">
      {STAGES.map((stage, i) => {
        const done = i + 1 < reached || video.stage === "published";
        const now = i + 1 === reached && !done;
        return (
          <li key={stage.id} aria-current={now ? "step" : undefined} className="relative flex flex-1 flex-col items-center gap-1.5">
            {i > 0 && <span className={cn("absolute right-1/2 top-3.5 h-0.5 w-full", i < reached ? "bg-accent-hover" : "bg-studio-700")} aria-hidden />}
            <span
              className={cn(
                "relative z-10 inline-flex h-7 w-7 items-center justify-center rounded-full border text-meta font-semibold",
                done ? "border-accent-hover bg-accent text-white" : now ? "border-accent-hover bg-studio-900 text-accent-fg ring-4 ring-accent/20" : "border-studio-600 bg-studio-900 text-studio-400",
              )}
            >
              {done ? <Check className="h-4 w-4" aria-hidden /> : i + 1}
            </span>
            <span className={cn("text-meta", now ? "font-semibold text-studio-100" : "text-studio-400")}>{stage.label}</span>
          </li>
        );
      })}
    </ol>
  );
};

/** The same five steps as short bars, for a line of the list. */
const StepBars: React.FC<{ video: HomeVideo }> = ({ video }) => {
  const reached = stepsReached(video.stage);
  return (
    <span className="flex gap-1" role="img" aria-label={`Step ${reached} of 5: ${STAGES[reached - 1].label}`}>
      {STAGES.map((stage, i) => (
        <span key={stage.id} className={cn("h-1.5 w-7 rounded-full", i < reached ? "bg-accent-hover" : "bg-studio-700")} />
      ))}
    </span>
  );
};

/** The channel a video belongs to, shown while Home lists all of them. */
const ChannelBadge: React.FC<{ channel: StudioChannel }> = ({ channel }) => (
  <Badge title={channelLabel(channel)}>
    <span className="inline-flex items-center gap-1.5">
      <ChannelDot channel={channel} className="h-2 w-2" />
      {channel.name}
    </span>
  </Badge>
);

const Facts: React.FC<{ video: HomeVideo; open: boolean; channel?: StudioChannel }> = ({ video, open, channel }) => (
  <span className="flex flex-wrap items-center gap-1.5">
    {open && <Badge tone="accent">Open now</Badge>}
    {channel && <ChannelBadge channel={channel} />}
    {videoFacts(video).map((fact) => (
      <Badge key={fact}>{fact}</Badge>
    ))}
  </span>
);

/**
 * Home (STU-2): every video with its stage, picture and next step. The list is read from the
 * project folders each time the page shows; nothing in it is typed in or kept apart.
 */
export const HomePage: React.FC<
  {
    busy: boolean;
    onGo: (video: HomeVideo, goes: NextGoes) => void;
    onShowFolder: (path: string) => void;
    /** Opens what the search found, at its moment. */
    onFound: (hit: FindHit) => void;
  } & NewVideoActions
> = ({ busy, onGo, onShowFolder, onFound, ...start }) => {
  const { videos, error, hidden, refresh, setHidden } = useHome();
  const openPath = useProjectStore((s) => (s.openedProject ? s.projectPath : null));
  const removeRecent = useProjectStore((s) => s.removeRecentProject);
  const [showHidden, setShowHidden] = useState(false);
  const channels = useChannels((s) => s.channels) ?? [];
  const picked = useChannels((s) => s.picked);
  const pick = useChannels((s) => s.pick);
  const channel = usePickedChannel();
  const openSettings = useSettingsWindow((s) => s.openSettings);

  useEffect(() => void refresh(), [refresh]);

  const isHidden = (video: HomeVideo) => hidden.some((path) => samePath(path, video.path));
  const channelOf = (video: HomeVideo) => channels.find((c) => c.id === video.channel);
  // A channel picked shows only its own videos; those in none show under All channels.
  const every = videos ?? [];
  const all = channel ? every.filter((v) => v.channel === channel.id) : every;
  const unsorted = channel ? every.filter((v) => !v.missing && !channelOf(v)).length : 0;
  const putIn = (video: HomeVideo, id: string | null) =>
    void api
      .projectChannelSet(video.path, id)
      .then(refresh)
      .catch((err) => useHome.setState({ error: String(err) }));
  const shown = all.filter((v) => showHidden || !isHidden(v));
  const hiddenCount = all.filter(isHidden).length;
  const first = toContinue(shown.filter((v) => !isHidden(v)));
  const rest = shown.filter((v) => v !== first);
  const isOpen = (video: HomeVideo) => !!openPath && samePath(openPath, video.path);

  const menu = (video: HomeVideo): MenuEntry[] =>
    video.missing
      ? [
          {
            label: "Take off the list",
            icon: X,
            onSelect: () => {
              removeRecent(video.path);
              void refresh();
            },
          },
        ]
      : [
          { label: "Open the edit", icon: Scissors, onSelect: () => onGo(video, "edit"), disabled: busy },
          { label: `Show in ${FILE_MANAGER}`, icon: Folder, onSelect: () => onShowFolder(video.path) },
          {
            kind: "submenu",
            label: channelOf(video) ? `Channel: ${channelOf(video)?.name}` : "Put in a channel",
            icon: Tv,
            entries: [
              ...channels.map((c): MenuEntry => ({ label: channelLabel(c), checked: video.channel === c.id, onSelect: () => putIn(video, c.id) })),
              { kind: "separator" },
              { label: "No channel", checked: !channelOf(video), onSelect: () => putIn(video, null) },
            ],
          },
          { kind: "separator" },
          isHidden(video)
            ? { label: "Put back on Home", icon: Plus, onSelect: () => setHidden(video.path, false) }
            : { label: "Take off Home", hint: "The project stays on your computer.", icon: X, onSelect: () => setHidden(video.path, true) },
        ];
  const more = (video: HomeVideo) => (
    <Menu
      label={`More for ${video.name}`}
      align="right"
      width={260}
      entries={menu(video)}
      trigger={({ open, toggle, ref }) => <IconButton ref={ref} icon={EllipsisVertical} label={`More for ${video.name}`} aria-haspopup="menu" aria-expanded={open} onClick={toggle} />}
    />
  );
  const next = (video: HomeVideo, primary: boolean) => {
    const step = nextStep(video);
    return (
      <Button variant={primary && !step.done ? "primary" : "secondary"} disabled={busy} onClick={() => onGo(video, step.goes)}>
        {step.label}
      </Button>
    );
  };

  return (
    <Page
      title="Home"
      detail={channel ? `${channelLabel(channel)}: its videos and their next step` : "Every video and its next step"}
      actions={
        <>
          {/* On a phone the side bar is along the bottom, without the switcher. */}
          <span className="sm:hidden">
            <Menu
              label="Channels"
              width={260}
              entries={channelEntries(channels, picked, pick, () => openSettings("channels"))}
              trigger={({ open, toggle, ref }) => (
                <MenuButton ref={ref} open={open} onClick={toggle} icon={ChevronsUpDown}>
                  {channel?.name ?? "All channels"}
                </MenuButton>
              )}
            />
          </span>
          <NewVideoMenu busy={busy} {...start} />
        </>
      }
    >
      {channel && unsorted > 0 && (
        <Notice tone="accent" className="mt-5 rounded-control border">
          {unsorted === 1 ? "1 video has" : `${unsorted} videos have`} no channel yet, so {channel.name} doesn&apos;t show{" "}
          {unsorted === 1 ? "it" : "them"}. In All channels, ⋮ › Put in a channel sorts each one.{" "}
          <button type="button" className="underline" onClick={() => pick("all")}>
            Show all channels
          </button>
        </Notice>
      )}
      {error && (
        <Notice tone="danger" className="mt-5 rounded-control border">
          Your videos could not be read: {error}
        </Notice>
      )}
      {every.length > 0 && <FindBox busy={busy} onOpen={onFound} />}
      {videos === null && !error && <p className="mt-8 text-body text-studio-400">Reading your videos…</p>}

      {videos !== null && shown.length === 0 && (
        <div className="mt-6 grid gap-3 sm:grid-cols-2">
          {waysToStart(start).map(({ icon: Icon, label, detail, go }) => (
            <button
              key={label}
              type="button"
              onClick={go}
              disabled={busy}
              className="flex items-start gap-3 rounded-panel border border-studio-700 bg-studio-900 p-4 text-left transition-colors hover:border-studio-600 hover:bg-studio-850 disabled:opacity-50"
            >
              <span className="inline-flex h-10 w-10 shrink-0 items-center justify-center rounded-control bg-studio-800 text-studio-200">
                <Icon className="h-5 w-5" aria-hidden />
              </span>
              <span className="min-w-0">
                <span className="block text-body font-semibold text-studio-100">{label}</span>
                <span className="mt-0.5 block text-label text-studio-400">{detail}</span>
              </span>
            </button>
          ))}
        </div>
      )}

      {first && (
        <Card label="Continue" className="mt-6">
          <div className="flex flex-col gap-5 lg:flex-row lg:items-center">
            <button type="button" aria-label={`Open ${first.name}`} disabled={busy} onClick={() => onGo(first, "edit")} className="block w-full shrink-0 rounded-control sm:w-80 lg:w-96">
              <FolderPicture path={first.path}>
                <Badge className="absolute left-2 top-2 bg-studio-950/80!">Continue</Badge>
              </FolderPicture>
            </button>
            <div className="min-w-0 flex-1 space-y-4">
              <div className="flex items-start gap-2">
                <div className="min-w-0 flex-1 space-y-1.5">
                  <h2 className="truncate text-heading text-studio-100" title={first.name}>
                    {first.name}
                  </h2>
                  <p className="text-body text-studio-400">
                    {stageText(first)}. Last changed: {dayText(first.changedAtMs).toLowerCase()}.
                  </p>
                  <Facts video={first} open={isOpen(first)} channel={channel ? undefined : channelOf(first)} />
                </div>
                {more(first)}
              </div>
              <Steps video={first} />
              <div className="flex flex-wrap gap-2">
                {next(first, true)}
                {nextStep(first).goes !== "edit" && (
                  <Button icon={Scissors} disabled={busy} onClick={() => onGo(first, "edit")}>
                    Open the edit
                  </Button>
                )}
              </div>
            </div>
          </div>
        </Card>
      )}

      {rest.length > 0 && (
        <section className="mt-7" aria-label="Other videos">
          <h2 className="text-title text-studio-100">{first ? "Other videos" : "Videos"}</h2>
          <ul className="mt-3 divide-y divide-studio-800 rounded-panel border border-studio-800 bg-studio-900">
            {rest.map((video) => (
              <li key={video.path} className={cn("flex items-center gap-3 px-3 py-3 sm:gap-4 sm:px-4", (video.missing || isHidden(video)) && "opacity-60")}>
                <button
                  type="button"
                  disabled={busy || video.missing}
                  onClick={() => onGo(video, "edit")}
                  title={video.path}
                  aria-label={`Open ${video.name}`}
                  className="group flex min-w-0 flex-1 items-center gap-3 rounded-control text-left sm:gap-4"
                >
                  <FolderPicture path={video.path} className="w-20 sm:w-28" />
                  <span className="min-w-0 flex-1 space-y-1">
                    <span className="block truncate text-body font-semibold text-studio-100 group-hover:text-accent-fg">{video.name}</span>
                    {video.missing ? (
                      <span className="block truncate text-label text-studio-400">Its folder is not there any more</span>
                    ) : (
                      <>
                        <span className="block truncate text-label text-studio-400">
                          {stageText(video)} · {dayText(video.changedAtMs)}
                        </span>
                        <span className="hidden sm:block">
                          <Facts video={video} open={isOpen(video)} channel={channel ? undefined : channelOf(video)} />
                        </span>
                      </>
                    )}
                  </span>
                </button>
                {!video.missing && (
                  <>
                    <span className="hidden md:block">
                      <StepBars video={video} />
                    </span>
                    <span className="hidden w-36 justify-end sm:flex">{next(video, false)}</span>
                  </>
                )}
                {more(video)}
              </li>
            ))}
          </ul>
        </section>
      )}

      {hiddenCount > 0 && (
        <Button variant="ghost" className="mt-3" onClick={() => setShowHidden((on) => !on)}>
          {showHidden ? "Hide what I took off Home" : `Show ${hiddenCount} taken off Home`}
        </Button>
      )}
    </Page>
  );
};
