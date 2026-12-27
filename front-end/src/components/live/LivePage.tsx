import React, { useEffect, useMemo, useState } from "react";
import { ArrowDown, ArrowUp, CalendarClock, Clapperboard, Download, ImageIcon, Loader2, Plus, Radio, Scissors, Sparkles, Square, Trash2 } from "lucide-react";
import { api } from "../../lib/ipc";
import { errorMessage } from "../../lib/format";
import { dayText, lengthText, samePath } from "../../lib/home";
import { FIRST_STEPS, endTime, minutesText, moveStep, planKey, runTimes, streamState, streams, totalMinutes, whenText, type StreamState } from "../../lib/live";
import { soundSources } from "../../lib/sequence";
import { listenTo } from "../../lib/windowSync";
import type { HomeVideo, OpenedProject, RecordingFile, StreamPlan } from "../../lib/types";
import { pickedChannelId, usePickedChannel } from "../../stores/channelStore";
import { useHome } from "../../stores/homeStore";
import { useProjectStore } from "../../stores/projectStore";
import { FolderPicture } from "../home/FolderPicture";
import { Card, Page } from "../navigation/Page";
import { Badge, Button, IconButton, Notice, cn } from "../ui";

const STATE: Record<StreamState, { label: string; tone: "accent" | "suggest" | "success" }> = {
  planned: { label: "Planned", tone: "accent" },
  streamed: { label: "Streamed", tone: "suggest" },
  clipped: { label: "Clipped", tone: "success" },
};

/** Where the Live page sends a stream: its edit, its clips or its thumbnail. */
export type LiveGoes = "edit" | "clips" | "thumbnails";

export interface LiveActions {
  /** Opens the stream's project (unless it is the one open) and stays on Live; the project, or null. */
  onOpen: (video: HomeVideo) => Promise<OpenedProject | null>;
  onGo: (video: HomeVideo, goes: LiveGoes) => void;
}

const empty = (): StreamPlan => ({ steps: FIRST_STEPS.map((s) => ({ ...s })), notes: "" });

/** A new stream: its title and when, with a run list to start from. */
const NewStream: React.FC<{ onMade: (video: HomeVideo) => void; onCancel: () => void }> = ({ onMade, onCancel }) => {
  const [title, setTitle] = useState("");
  const [startsAt, setStartsAt] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string>();
  const make = async () => {
    setBusy(true);
    setError(undefined);
    try {
      onMade(await api.livePlanCreate(title, { ...empty(), startsAt: startsAt || undefined }, pickedChannelId()));
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setBusy(false);
    }
  };
  return (
    <Card title="Plan a stream" className="mt-6">
      <form
        className="flex flex-wrap items-end gap-3"
        onSubmit={(e) => {
          e.preventDefault();
          void make();
        }}
      >
        <label className="min-w-0 flex-1 basis-64">
          <span className="text-label text-studio-400">Title</span>
          <input autoFocus className="ui-field mt-1 w-full" value={title} maxLength={100} placeholder="GTA 6 myths, live" onChange={(e) => setTitle(e.target.value)} />
        </label>
        <label className="basis-56">
          <span className="text-label text-studio-400">Starts</span>
          <input type="datetime-local" className="ui-field mt-1 w-full" value={startsAt} onChange={(e) => setStartsAt(e.target.value)} />
        </label>
        <div className="flex gap-2">
          <Button type="submit" variant="primary" disabled={busy || !title.trim()} icon={busy ? Loader2 : undefined}>
            Make it
          </Button>
          <Button type="button" variant="ghost" onClick={onCancel}>
            Cancel
          </Button>
        </div>
      </form>
      <p className="mt-2 text-meta text-studio-500">It is a video like any other: it shows on Home, and its thumbnail is made on the Thumbnails page.</p>
      {error && (
        <Notice tone="danger" className="mt-3 rounded-control border">
          {error}
        </Notice>
      )}
    </Card>
  );
};

/** The stream's plan: when, the run list with the time each step starts, notes and its link. */
const PlanEditor: React.FC<{ video: HomeVideo; onSaved: (video: HomeVideo) => void }> = ({ video, onSaved }) => {
  const saved = video.stream ?? empty();
  const [plan, setPlan] = useState<StreamPlan>(saved);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string>();
  const savedKey = planKey(saved);
  useEffect(() => setPlan(saved), [video.path, savedKey]);
  const changed = planKey(plan) !== savedKey;
  const times = runTimes(plan);
  const total = totalMinutes(plan.steps);
  const ends = endTime(plan);
  const setStep = (i: number, change: Partial<StreamPlan["steps"][number]>) => setPlan((p) => ({ ...p, steps: p.steps.map((s, n) => (n === i ? { ...s, ...change } : s)) }));
  const save = async () => {
    setBusy(true);
    setError(undefined);
    try {
      onSaved(await api.livePlanSave(video.path, plan));
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setBusy(false);
    }
  };
  return (
    <div className="space-y-4">
      <label className="block max-w-xs">
        <span className="text-label text-studio-400">Starts</span>
        <input type="datetime-local" className="ui-field mt-1 w-full" value={plan.startsAt ?? ""} onChange={(e) => setPlan((p) => ({ ...p, startsAt: e.target.value || undefined }))} />
      </label>
      <div>
        <p className="text-label text-studio-400">Run list</p>
        <ol className="mt-1.5 space-y-1.5">
          {plan.steps.map((step, i) => (
            <li key={i} className="flex items-center gap-2">
              <span className="w-12 shrink-0 text-right text-label tabular-nums text-studio-400">{times[i]}</span>
              <input aria-label={`Step ${i + 1}`} className="ui-field min-w-0 flex-1" value={step.text} maxLength={120} onChange={(e) => setStep(i, { text: e.target.value })} />
              <label className="flex shrink-0 items-center gap-1 text-meta text-studio-500">
                <input
                  aria-label={`Minutes for step ${i + 1}`}
                  type="number"
                  min={0}
                  max={600}
                  className="ui-field w-20 text-right tabular-nums"
                  value={step.minutes}
                  onChange={(e) => setStep(i, { minutes: Math.max(0, Math.min(600, Math.round(Number(e.target.value) || 0))) })}
                />
                min
              </label>
              <span className="flex shrink-0 max-sm:hidden">
                <IconButton icon={ArrowUp} label="Earlier" disabled={i === 0} onClick={() => setPlan((p) => ({ ...p, steps: moveStep(p.steps, i, -1) }))} />
                <IconButton icon={ArrowDown} label="Later" disabled={i === plan.steps.length - 1} onClick={() => setPlan((p) => ({ ...p, steps: moveStep(p.steps, i, 1) }))} />
              </span>
              <IconButton icon={Trash2} label="Remove the step" onClick={() => setPlan((p) => ({ ...p, steps: p.steps.filter((_, n) => n !== i) }))} />
            </li>
          ))}
        </ol>
        <div className="mt-2 flex flex-wrap items-center gap-3">
          <Button size="sm" variant="ghost" icon={Plus} className="-ml-2.5" disabled={plan.steps.length >= 40} onClick={() => setPlan((p) => ({ ...p, steps: [...p.steps, { text: "", minutes: 10 }] }))}>
            Add a step
          </Button>
          <span className="text-label text-studio-400">
            {minutesText(total)} in all{ends ? `, ends at ${ends}` : ""}
          </span>
        </div>
      </div>
      <label className="block">
        <span className="text-label text-studio-400">Notes</span>
        <textarea className="ui-field mt-1 min-h-20 w-full" value={plan.notes} maxLength={4000} placeholder="What to say, what to show, what to ask chat" onChange={(e) => setPlan((p) => ({ ...p, notes: e.target.value }))} />
      </label>
      <label className="block">
        <span className="text-label text-studio-400">The stream on YouTube</span>
        <input className="ui-field mt-1 w-full" value={plan.link ?? ""} placeholder="https://www.youtube.com/live/…" onChange={(e) => setPlan((p) => ({ ...p, link: e.target.value || undefined }))} />
      </label>
      <div className="flex flex-wrap items-center gap-3">
        <Button variant="primary" disabled={!changed || busy} icon={busy ? Loader2 : undefined} onClick={() => void save()}>
          {changed ? "Save the plan" : "Saved"}
        </Button>
        {changed && (
          <Button variant="ghost" onClick={() => setPlan(saved)}>
            Undo changes
          </Button>
        )}
      </div>
      {error && (
        <Notice tone="danger" className="rounded-control border">
          {error}
        </Notice>
      )}
    </div>
  );
};

/** After the stream: its recording comes in, then the clip pass finds its best moments. */
const AfterStream: React.FC<{ video: HomeVideo; state: StreamState; onChanged: () => void } & LiveActions> = ({ video, state, onChanged, onOpen, onGo }) => {
  const [recordings, setRecordings] = useState<RecordingFile[] | null>(null);
  const [picked, setPicked] = useState("");
  const [link, setLink] = useState(video.stream?.link ?? "");
  const [doing, setDoing] = useState<string | null>(null);
  const [progress, setProgress] = useState<{ fraction: number; message: string } | null>(null);
  const [error, setError] = useState<string>();
  const [notice, setNotice] = useState<string>();
  useEffect(() => setLink(video.stream?.link ?? ""), [video.stream?.link]);
  useEffect(() => {
    if (state !== "planned") return;
    let live = true;
    void api
      .recordingsList()
      .then((list) => {
        if (!live) return;
        setRecordings(list);
        setPicked((p) => p || list[0]?.path || "");
      })
      .catch(() => live && setRecordings([]));
    return () => {
      live = false;
    };
  }, [state]);
  useEffect(() => listenTo<{ fraction: number; message: string }>("media-link-progress", setProgress), []);

  const run = async (what: string, work: (project: OpenedProject) => Promise<OpenedProject | void>) => {
    setDoing(what);
    setError(undefined);
    setNotice(undefined);
    try {
      const project = await onOpen(video);
      if (!project) return;
      const next = await work(project);
      if (next) await useProjectStore.getState().applyOpenedProject(next);
      onChanged();
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setDoing(null);
      setProgress(null);
    }
  };
  const fromRecording = () => run("Bringing in the recording", (p) => api.projectRecordingAdd(p.projectHandle, picked));
  const fromLink = () => run("Downloading the stream", (p) => api.projectStreamFromLink(p.projectHandle, link.trim()));
  const findMoments = () =>
    run("Finding the best moments", async (project) => {
      const handle = project.projectHandle;
      const sounds = soundSources(project).filter((s) => s.placed);
      const voices = sounds.filter((s) => s.speech);
      for (const voice of voices.length > 0 ? voices : sounds.slice(0, 1)) {
        const written = await api.transcriptGet(handle, voice.key).catch(() => null);
        if (written) continue;
        setDoing("Writing down what is said");
        await api.transcriptRun(handle, voice.key);
        useProjectStore.getState().bumpCaptions();
      }
      setDoing("Finding the best moments");
      const before = (project.shorts ?? []).filter((s) => !s.take).length;
      const next = await api.projectShortsGenerate(handle);
      const found = (next.shorts ?? []).filter((s) => !s.take).length - before;
      setNotice(`Found ${found} ${found === 1 ? "clip" : "clips"}. They are in Edit, under Clips; undo takes them back.`);
      return next;
    });

  // A two-hour stream is read in parts of about 20 minutes, one AI call each.
  const parts = Math.max(1, video.durationUs > 30 * 60e6 ? Math.round(video.durationUs / (20 * 60e6)) : 1);

  return (
    <div className="space-y-3">
      {state === "planned" ? (
        <>
          <p className="text-body text-studio-300">When the stream is over, bring in its recording.</p>
          <div className="flex flex-wrap items-center gap-2">
            <select aria-label="Recording" className="ui-field min-w-0 flex-1 basis-64" value={picked} disabled={!recordings?.length || !!doing} onChange={(e) => setPicked(e.target.value)}>
              {recordings === null && <option value="">Reading the recordings…</option>}
              {recordings?.length === 0 && <option value="">No AeroShoot recordings yet</option>}
              {recordings?.map((r) => (
                <option key={r.path} value={r.path}>
                  {r.name} · {dayText(r.createdAtMs)} · {lengthText(r.durationUs)}
                </option>
              ))}
            </select>
            <Button icon={doing === "Bringing in the recording" ? Loader2 : Clapperboard} disabled={!picked || !!doing} onClick={() => void fromRecording()}>
              Use this recording
            </Button>
          </div>
          <div className="flex flex-wrap items-center gap-2">
            <input aria-label="The finished stream's link" className="ui-field min-w-0 flex-1 basis-64" value={link} placeholder="Or the finished stream's YouTube link" disabled={!!doing} onChange={(e) => setLink(e.target.value)} />
            <Button icon={doing === "Downloading the stream" ? Loader2 : Download} disabled={!link.trim().startsWith("http") || !!doing} onClick={() => void fromLink()}>
              Download it
            </Button>
            {doing === "Downloading the stream" && (
              <IconButton icon={Square} label="Stop the download" onClick={() => void api.projectMediaLinkStop()} />
            )}
          </div>
          <p className="text-meta text-studio-500">A download of two hours at 1080p takes a few minutes and about 2 to 4 GB.</p>
        </>
      ) : (
        <>
          <p className="text-body text-studio-300">
            {lengthText(video.durationUs)} streamed{video.clips > 0 ? `, ${video.clips} ${video.clips === 1 ? "clip" : "clips"} so far` : ""}.
          </p>
          <div className="flex flex-wrap items-center gap-2">
            <Button variant={state === "streamed" ? "primary" : "secondary"} icon={doing ? Loader2 : Sparkles} disabled={!!doing} onClick={() => void findMoments()}>
              {state === "clipped" ? "Find more moments" : "Find the best moments"}
            </Button>
            {video.clips > 0 && (
              <Button icon={Scissors} disabled={!!doing} onClick={() => onGo(video, "clips")}>
                See the clips
              </Button>
            )}
          </div>
          <p className="text-meta text-studio-500">
            Writes down what is said first if that is not done yet. Then the AI reads the stream{" "}
            {parts > 1 ? `in ${parts} parts of about 20 minutes, one call each, and keeps up to 3 clips from each` : "in one call"}: a few
            cents in all. It shows in the list of background work at the bottom, where it can be stopped.
          </p>
        </>
      )}
      {doing && (
        <p className="flex items-center gap-2 text-label text-studio-300" aria-live="polite">
          <Loader2 className="h-4 w-4 animate-spin" aria-hidden /> {progress ? `${progress.message} (${Math.round(progress.fraction * 100)}%)` : `${doing}…`}
        </p>
      )}
      {notice && (
        <Notice tone="accent" className="rounded-control border" onDismiss={() => setNotice(undefined)}>
          {notice}
        </Notice>
      )}
      {error && (
        <Notice tone="danger" className="rounded-control border" onDismiss={() => setError(undefined)}>
          {error}
        </Notice>
      )}
    </div>
  );
};

/**
 * Live (STU-11): plan a stream, and make videos from one. A stream is a project with its plan
 * beside it; after the stream its recording comes in and the clip pass finds its best moments.
 */
export const LivePage: React.FC<LiveActions> = (actions) => {
  const { videos, error, refresh } = useHome();
  const [adding, setAdding] = useState(false);
  const [chosen, setChosen] = useState<string | null>(null);
  useEffect(() => void refresh(), [refresh]);
  // Like Home: only the picked channel's streams, or every one.
  const channel = usePickedChannel();
  const list = useMemo(() => streams((videos ?? []).filter((v) => !channel || v.channel === channel.id)), [videos, channel]);
  const current = list.find((v) => chosen && samePath(v.path, chosen)) ?? list[0];
  const state = current && streamState(current);

  return (
    <Page
      title="Live"
      detail="Plan a stream, then make videos from it"
      actions={
        <Button variant="primary" icon={Plus} onClick={() => setAdding(true)} disabled={adding}>
          Plan a stream
        </Button>
      }
    >
      {error && (
        <Notice tone="danger" className="mt-5 rounded-control border">
          Your videos could not be read: {error}
        </Notice>
      )}
      {adding && (
        <NewStream
          onCancel={() => setAdding(false)}
          onMade={(video) => {
            setAdding(false);
            setChosen(video.path);
            void refresh();
          }}
        />
      )}
      {videos !== null && list.length === 0 && !adding && (
        <div className="mt-6 flex items-start gap-3 rounded-panel border border-studio-700 bg-studio-900 p-4">
          <Radio className="mt-0.5 h-5 w-5 shrink-0 text-accent-fg" aria-hidden />
          <p className="text-body text-studio-300">
            No streams yet. Plan one: its title, when it starts and a run list. After it, bring in its recording and the app finds the moments worth
            posting as clips. Going live itself stays in your own streaming program.
          </p>
        </div>
      )}
      {list.length > 0 && current && state && (
        <div className="mt-6 grid grid-cols-1 items-start gap-4 lg:grid-cols-[18rem_minmax(0,1fr)]">
          <nav aria-label="Streams" className="space-y-1.5">
            {list.map((v) => {
              const s = streamState(v);
              const on = samePath(v.path, current.path);
              return (
                <button
                  key={v.path}
                  type="button"
                  aria-current={on ? "true" : undefined}
                  onClick={() => setChosen(v.path)}
                  className={cn("flex w-full items-center gap-3 rounded-control border p-2 text-left transition-colors", on ? "border-accent/50 bg-studio-850" : "border-studio-800 bg-studio-900 hover:bg-studio-850")}
                >
                  <FolderPicture path={v.path} className="w-16 shrink-0" />
                  <span className="min-w-0 flex-1">
                    <span className="block truncate text-body font-semibold text-studio-100">{v.name}</span>
                    <span className="flex items-center gap-1.5 text-meta text-studio-400">
                      <Badge tone={STATE[s].tone}>{STATE[s].label}</Badge>
                      <span className="truncate">{whenText(v.stream?.startsAt)}</span>
                    </span>
                  </span>
                </button>
              );
            })}
          </nav>
          <div className={cn("flex min-w-0 flex-col gap-4", state !== "planned" && "flex-col-reverse")}>
            <Card
              title={current.name}
              actions={
                <>
                  <Button size="sm" icon={ImageIcon} onClick={() => actions.onGo(current, "thumbnails")}>
                    Thumbnail
                  </Button>
                  <Button size="sm" icon={Scissors} onClick={() => actions.onGo(current, "edit")}>
                    Open the edit
                  </Button>
                </>
              }
            >
              <p className="-mt-1 mb-4 flex items-center gap-2 text-label text-studio-400">
                <CalendarClock className="h-4 w-4" aria-hidden /> {whenText(current.stream?.startsAt)}
                <Badge tone={STATE[state].tone}>{STATE[state].label}</Badge>
              </p>
              <PlanEditor video={current} onSaved={() => void refresh()} />
            </Card>
            <Card title="After the stream">
              <AfterStream key={current.path} video={current} state={state} onChanged={() => void refresh()} {...actions} />
            </Card>
          </div>
        </div>
      )}
    </Page>
  );
};
