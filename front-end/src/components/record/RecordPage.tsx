import React, { useEffect, useRef, useState } from "react";
import { Check, Circle, EllipsisVertical, ExternalLink, FilePlus2, Folder, Gamepad2, House, Loader2, Mic, Monitor, MonitorPlay, Pause, Play, RefreshCw, Scissors, Square, Timer, TriangleAlert, Video, Volume2, type LucideIcon } from "lucide-react";
import { api } from "../../lib/ipc";
import { dayText, lengthText, samePath } from "../../lib/home";
import { errorMessage } from "../../lib/format";
import { FILE_MANAGER } from "../../lib/projectActions";
import { CAMERA_SIZES, COUNTDOWNS, GAIN_LIMIT_DB, MBPS, RATES, SIZES, cannotRecord, gameplayText, recordingWarning, resolved, takeOf, triedText, type NvidiaCheck, type Pick, type RecordMode } from "../../lib/recording";
import type { OpenedProject, ProjectIdea, RecorderDevices, RecorderSession, RecordingFile, TryReport } from "../../lib/types";
import { useProjectStore } from "../../stores/projectStore";
import { activeSession, useRecorder } from "../../stores/recorderStore";
import { pickedChannelId } from "../../stores/channelStore";
import { FolderPicture } from "../home/FolderPicture";
import { LivePreview } from "./LivePreview";
import { Card, Page } from "../navigation/Page";
import { Badge, Button, Fold, IconButton, Menu, Notice, Segmented, Switch, cn } from "../ui";

const MODES: { id: RecordMode; label: string; detail: string; icon: LucideIcon }[] = [
  { id: "gaming", label: "Gaming", detail: "Lightest on the game", icon: Gamepad2 },
  { id: "tutorial", label: "Tutorial", detail: "Follows clicks and keys", icon: MonitorPlay },
];

/** One thing to record: on or off, and which one. */
const SourceRow: React.FC<{
  icon: LucideIcon;
  label: string;
  pick: Pick;
  /** The one used now. */
  using?: string;
  none: string;
  groups: { label?: string; items: { id: string; name: string }[] }[];
  onChange: (pick: Pick) => void;
}> = ({ icon: Icon, label, pick, using, none, groups, onChange }) => {
  const empty = groups.every((g) => g.items.length === 0);
  const options = (items: { id: string; name: string }[]) =>
    items.map((item) => (
      <option key={item.id} value={item.id}>
        {item.name}
      </option>
    ));
  return (
    <div className="flex items-center gap-3">
      <Icon className={cn("h-5 w-5 shrink-0", pick.on && !empty ? "text-accent-fg" : "text-studio-500")} aria-hidden />
      <span className="w-24 shrink-0 text-label text-studio-200">{label}</span>
      <select
        aria-label={label}
        className="ui-field min-w-0 flex-1"
        disabled={!pick.on || empty}
        value={using ?? ""}
        onChange={(e) => onChange({ on: true, id: e.target.value })}
      >
        {!using && <option value="">{empty ? none : "Off"}</option>}
        {groups.map((g, i) => (g.label ? <optgroup key={i} label={g.label}>{options(g.items)}</optgroup> : <React.Fragment key={i}>{options(g.items)}</React.Fragment>))}
      </select>
      <Switch checked={pick.on && !empty} disabled={empty} onChange={(on) => onChange({ ...pick, on })} title={`Record the ${label.toLowerCase()}`} />
    </div>
  );
};

const Setting: React.FC<{ label: string; children: React.ReactNode }> = ({ label, children }) => (
  <div className="flex flex-wrap items-center justify-between gap-x-4 gap-y-1">
    <span className="text-label text-studio-300">{label}</span>
    {children}
  </div>
);

/**
 * Gaming: the NVIDIA app records the game, which catches every frame a game generates (DLSS, FSR),
 * and the recorder adds its video afterwards. Turning it on checks that the NVIDIA app is set up.
 */
const NvidiaSwitch: React.FC<{ on: boolean; onChange: (on: boolean) => void }> = ({ on, onChange }) => {
  const [note, setNote] = useState<string>();
  const [checking, setChecking] = useState(false);
  const turn = async (next: boolean) => {
    setNote(undefined);
    if (!next) return onChange(false);
    setChecking(true);
    try {
      const check = await api.recorderAsk<NvidiaCheck>({ cmd: "nvidia" });
      onChange(true);
      setNote(check.warning ?? `Its shortcut ${check.shortcut} starts and stops it. The game's video comes in at ${check.fps} fps once the recording ends.`);
    } catch (err) {
      setNote(errorMessage(err));
    } finally {
      setChecking(false);
    }
  };
  return (
    <div className="space-y-1">
      <Switch checked={on} disabled={checking} onChange={(next) => void turn(next)} label="The NVIDIA app records the game, for every generated frame" />
      {note && <p className="pl-12 text-meta text-studio-400">{note}</p>}
    </div>
  );
};

/** What to record and how, then the button (STU-5). */
const NewRecording: React.FC<{ devices: RecorderDevices; ownWindow: boolean }> = ({ devices, ownWindow }) => {
  const { choices, choose, setMode, start, doing, tryTake, tried, closeTried } = useRecorder();
  const settings = choices.modes[choices.mode];
  const using = resolved(choices, devices);
  const reason = cannotRecord(choices, devices);
  const starting = doing === "starting";
  return (
    <div className="space-y-5">
      <LivePreview devices={devices} />
      <div role="radiogroup" aria-label="What kind of recording" className="grid grid-cols-2 gap-3">
        {MODES.map(({ id, label, detail, icon: Icon }) => (
          <button
            key={id}
            type="button"
            role="radio"
            aria-checked={choices.mode === id}
            disabled={starting}
            onClick={() => choose({ mode: id })}
            className={cn(
              "flex flex-col items-center gap-1 rounded-control border px-3 py-3.5 text-center transition-colors",
              choices.mode === id ? "border-accent-hover bg-accent/10" : "border-studio-700 bg-studio-850 hover:border-studio-600",
            )}
          >
            <Icon className={cn("h-6 w-6", choices.mode === id ? "text-accent-fg" : "text-studio-300")} aria-hidden />
            <span className="text-body font-semibold text-studio-100">{label}</span>
            <span className="text-meta text-studio-400">
              {detail}, {choices.modes[id].fps} fps
            </span>
          </button>
        ))}
      </div>

      <div className="space-y-2.5">
        <SourceRow
          icon={Monitor}
          label="Screen"
          pick={choices.screen}
          using={using.screen?.id}
          none="No screen found"
          groups={[
            { label: "Screens", items: devices.sources.filter((s) => s.sourceType === "display").map((s) => ({ id: s.id, name: `${s.name} (${s.width}×${s.height})` })) },
            { label: "Windows", items: devices.sources.filter((s) => s.sourceType !== "display") },
          ]}
          onChange={(screen) => choose({ screen })}
        />
        <SourceRow icon={Video} label="Camera" pick={choices.camera} using={using.camera?.id} none="No camera found" groups={[{ items: devices.cameras }]} onChange={(camera) => choose({ camera })} />
        <SourceRow icon={Mic} label="Microphone" pick={choices.mic} using={using.mic?.id} none="No microphone found" groups={[{ items: devices.mics }]} onChange={(mic) => choose({ mic })} />
        <div className="flex items-center gap-3">
          <Volume2 className={cn("h-5 w-5 shrink-0", choices.computerSound ? "text-accent-fg" : "text-studio-500")} aria-hidden />
          <span className="min-w-0 flex-1 text-label text-studio-200">Computer sound</span>
          <Switch checked={choices.computerSound} onChange={(computerSound) => choose({ computerSound })} title="Record what the computer plays" />
        </div>
      </div>

      <Fold title="More settings" value={`${settings.size}, ${settings.fps} fps, ${settings.countdown ? `${settings.countdown} s countdown` : "no countdown"}`}>
        <div className="space-y-3 pb-3 pt-1">
          <Setting label="Picture size">
            <Segmented label="Picture size" value={settings.size} onChange={(size) => setMode({ size })} options={SIZES.map((v) => ({ value: v, label: v }))} />
          </Setting>
          <Setting label="Frames a second">
            <Segmented label="Frames a second" value={String(settings.fps)} onChange={(v) => setMode({ fps: Number(v) as 30 | 60 })} options={RATES.map((v) => ({ value: String(v), label: String(v) }))} />
          </Setting>
          <Setting label="Quality">
            <Segmented
              label="Quality"
              value={String(settings.mbps)}
              onChange={(v) => setMode({ mbps: Number(v) as 10 | 20 | 30 })}
              options={MBPS.map((v, i) => ({ value: String(v), label: ["Small file", "Good", "Best"][i], title: `${v} Mbps, about ${Math.round((v * 60) / 8)} MB a minute` }))}
            />
          </Setting>
          <Setting label="Camera size">
            <Segmented label="Camera size" value={settings.cameraSize} onChange={(cameraSize) => setMode({ cameraSize })} options={CAMERA_SIZES.map((v) => ({ value: v, label: v }))} />
          </Setting>
          <Setting label="Camera frames a second">
            <Segmented label="Camera frames a second" value={String(settings.cameraFps)} onChange={(v) => setMode({ cameraFps: Number(v) as 30 | 60 })} options={RATES.map((v) => ({ value: String(v), label: String(v) }))} />
          </Setting>
          <Setting label={`Microphone level: ${choices.micGainDb > 0 ? "+" : ""}${choices.micGainDb} dB`}>
            <input type="range" aria-label="Microphone level" min={-GAIN_LIMIT_DB} max={GAIN_LIMIT_DB} step={1} value={choices.micGainDb} onChange={(e) => choose({ micGainDb: Number(e.target.value) })} className="w-44 accent-accent-hover" />
          </Setting>
          <Setting label="Countdown">
            <Segmented label="Countdown" value={String(settings.countdown)} onChange={(v) => setMode({ countdown: Number(v) as 0 | 3 | 5 })} options={COUNTDOWNS.map((v) => ({ value: String(v), label: v ? `${v} s` : "Off" }))} />
          </Setting>
          <Switch checked={settings.keys} onChange={(keys) => setMode({ keys })} label="Page Up and Page Down record from any app" />
          <Switch checked={settings.mouse} onChange={(mouse) => setMode({ mouse })} label="Follow the mouse, for zooms" />
          <Switch checked={settings.keyboard} onChange={(keyboard) => setMode({ keyboard })} label="Note shortcuts, never what you type" />
          {choices.mode === "gaming" && <NvidiaSwitch on={settings.nvidia} onChange={(nvidia) => setMode({ nvidia })} />}
        </div>
      </Fold>

      <div className="flex flex-wrap items-center gap-3">
        <Button variant="primary" size="lg" icon={starting ? Loader2 : Circle} disabled={!!reason || !!doing} onClick={() => void start()} className="[&>svg]:fill-current">
          {starting ? "Starting…" : "Start recording"}
        </Button>
        <Button size="lg" icon={Timer} disabled={!!reason || !!doing} onClick={() => void tryTake()} title="Records 10 seconds and says if the mic, the room or the camera needs fixing. Nothing is kept.">
          10-second check
        </Button>
        <p className="min-w-0 flex-1 basis-56 text-label text-studio-400">
          {reason ??
            (settings.keys && !ownWindow
              ? "While this page is open, Page Up starts it from any app with no countdown. Then Page Up pauses and Page Down ends."
              : `${settings.countdown ? `It counts down ${settings.countdown} seconds first. ` : ""}You end it here.`)}
        </p>
      </div>
      {tried && <Tried report={tried} onClose={closeTried} />}
    </div>
  );
};

/** The 10-second check while it records and is read (TRY-1). */
const Trying: React.FC<{ phase: "recording" | "checking"; seconds: number; since: number }> = ({ phase, seconds, since }) => {
  const [now, setNow] = useState(Date.now());
  useEffect(() => {
    const timer = window.setInterval(() => setNow(Date.now()), 250);
    return () => window.clearInterval(timer);
  }, []);
  const left = Math.max(0, Math.ceil(seconds - (now - since) / 1000));
  return (
    <div className="flex items-center gap-4" role="status" aria-label="10-second check">
      {phase === "recording" ? <span className="h-4 w-4 shrink-0 animate-pulse rounded-full bg-danger" aria-hidden /> : <Loader2 className="h-5 w-5 shrink-0 animate-spin text-studio-300" aria-hidden />}
      <div className="min-w-0">
        <p className="font-display text-display tabular-nums text-studio-100">{phase === "recording" ? `${left} s` : "Checking…"}</p>
        <p className="text-label text-studio-400">
          {phase === "recording" ? "Talk the way you will in the video, and sit where you will sit." : "Reading the sound and the camera. The check's recording is thrown away after."}
        </p>
      </div>
    </div>
  );
};

/** What the 10-second check found: each problem with its fix, then what is fine. */
const Tried: React.FC<{ report: TryReport; onClose: () => void }> = ({ report, onClose }) => {
  // It comes in under the buttons, often below the window's edge: brought into sight once.
  const ref = useRef<HTMLElement>(null);
  // In braces: Chromium's scrollIntoView answers a promise, which React would call as a cleanup.
  useEffect(() => {
    ref.current?.scrollIntoView?.({ block: "nearest", behavior: "smooth" });
  }, [report]);
  return (
    <section ref={ref} aria-label="What the check found" className="space-y-2 rounded-control border border-studio-700 bg-studio-850 p-3">
      <div className="flex items-center gap-2">
        <p className="min-w-0 flex-1 text-body font-semibold text-studio-100">{triedText(report)}</p>
        <Button size="sm" onClick={onClose}>
          Close
        </Button>
      </div>
      {report.problems.length > 0 && (
        <ul className="space-y-2">
          {report.problems.map((problem) => (
            <li key={problem.id} className="flex items-start gap-2">
              <TriangleAlert className="mt-0.5 h-4 w-4 shrink-0 text-suggest-fg" aria-hidden />
              <div className="min-w-0">
                <p className="text-body text-studio-100">{problem.what}</p>
                <p className="text-label text-studio-400">{problem.fix}</p>
              </div>
            </li>
          ))}
        </ul>
      )}
      {report.good.length > 0 && (
        <ul className="space-y-1">
          {report.good.map((line) => (
            <li key={line} className="flex items-center gap-2 text-label text-accent-fg">
              <Check className="h-4 w-4 shrink-0" aria-hidden /> {line}
            </li>
          ))}
        </ul>
      )}
      {report.notChecked.map((line) => (
        <p key={line} className="text-meta text-studio-500">
          {line}
        </p>
      ))}
      {report.problems.length > 0 && <p className="text-meta text-studio-500">Fix them, then check again.</p>}
    </section>
  );
};

/** The recording being made. */
const Running: React.FC<{ session: RecorderSession }> = ({ session }) => {
  const { doing, pauseOrResume, end } = useRecorder();
  const paused = session.state === "paused";
  const warning = recordingWarning(session);
  const name = session.projectPath?.split(/[/\\]/).filter(Boolean).pop()?.replace(/\.aero$/, "");
  const waiting = session.state === "preparing" || session.state === "stopping" || !!doing;
  return (
    <div className="space-y-4" role="status" aria-label="Recording">
      <div className="flex items-center gap-4">
        <span className={cn("h-4 w-4 shrink-0 rounded-full", session.state === "recording" ? "animate-pulse bg-danger" : "bg-studio-500")} aria-hidden />
        <div className="min-w-0">
          <p className="font-display text-display tabular-nums text-studio-100">{lengthText(session.elapsedUs)}</p>
          <p className="truncate text-label text-studio-400">
            {session.state === "preparing" ? "Counting down…" : session.state === "stopping" || doing === "ending" ? "Finishing the files…" : paused ? "Paused" : "Recording"}
            {name && `: ${name}`}
          </p>
        </div>
      </div>
      {warning && (
        <Notice tone="suggest" className="rounded-control border">
          {warning}
        </Notice>
      )}
      <div className="flex flex-wrap gap-2">
        <Button size="lg" icon={paused ? Play : Pause} disabled={waiting} onClick={() => void pauseOrResume()}>
          {paused ? "Carry on" : "Pause"}
        </Button>
        <Button size="lg" variant="danger" icon={doing === "ending" ? Loader2 : Square} disabled={waiting} onClick={() => void end()}>
          End recording
        </Button>
      </div>
      <p className="text-label text-studio-400">
        {session.keys ? "Page Up pauses, Page Down ends it, from any app. " : ""}You can go on working here, or close this app: the recording runs on its own.
      </p>
    </div>
  );
};

/** AeroShoot is missing, too old to be driven, or on a Mac: what can be done instead. */
const OnlyOpened: React.FC = () => {
  const { view, openWindow } = useRecorder();
  if (!view?.installed)
    return <p className="text-body text-studio-400">AeroShoot, the recorder, is not installed on this computer. Install it, then open this page again. Recordings already made can still be used.</p>;
  return (
    <div className="space-y-3">
      <div className="flex flex-wrap items-center gap-3">
        <Button variant="primary" size="lg" icon={ExternalLink} onClick={() => void openWindow()}>
          Open recorder
        </Button>
        <p className="min-w-0 flex-1 basis-56 text-label text-studio-400">Then record in its window. In its Gaming mode, Page Up starts and pauses, Page Down ends. Come back here when it is done.</p>
      </div>
      {view.version && (
        <p className="text-label text-studio-500">This is AeroShoot {view.version}. From 0.2.0 on you choose the screen, camera and microphone here, and start from this page.</p>
      )}
    </div>
  );
};

/** The record list of the idea the open video was made from, ticked off as it is recorded (STU-6). */
const ToRecord: React.FC<{ path: string }> = ({ path }) => {
  const [idea, setIdea] = useState<ProjectIdea | null>(null);
  const [problem, setProblem] = useState<string>();
  useEffect(() => {
    let live = true;
    setIdea(null);
    api
      .projectIdea(path)
      .then((found) => live && setIdea(found))
      .catch(() => live && setIdea(null));
    return () => {
      live = false;
    };
  }, [path]);
  if (!idea || idea.record.length === 0) return null;
  const done = new Set(idea.done);
  const tick = async (index: number, on: boolean) => {
    setProblem(undefined);
    try {
      setIdea(await api.projectIdeaTick(path, index, on));
    } catch (err) {
      setProblem(errorMessage(err));
    }
  };
  return (
    <Card title="To record" actions={<span className="text-label text-studio-400">{`${done.size} of ${idea.record.length} done`}</span>}>
      <p className="text-body font-semibold text-studio-100">{idea.title}</p>
      {idea.why && <p className="mt-1 text-label text-studio-400">{idea.why}</p>}
      {problem && (
        <Notice tone="danger" className="mt-3 rounded-control border" onDismiss={() => setProblem(undefined)}>
          {problem}
        </Notice>
      )}
      <ol className="mt-3 space-y-1.5">
        {idea.record.map((step, i) => (
          <li key={i}>
            <label className="flex cursor-pointer items-start gap-3 rounded-control px-1 py-1 hover:bg-studio-850">
              <input type="checkbox" checked={done.has(i)} onChange={(e) => void tick(i, e.target.checked)} className="mt-0.5 h-4 w-4 shrink-0 accent-accent-hover" />
              <span className={cn("text-body", done.has(i) ? "text-studio-500 line-through" : "text-studio-200")}>{step}</span>
            </label>
          </li>
        ))}
      </ol>
      {done.size === idea.record.length && <p className="mt-3 text-label text-accent-fg">All recorded. Go to the edit when you are ready.</p>}
    </Card>
  );
};

/** What Page Up starts follows the page: armed while it can record, with what is chosen now. */
function useArmed(session: RecorderSession | undefined, devices: RecorderDevices | null, video: string | undefined) {
  const choices = useRecorder((s) => s.choices);
  const ready = !!session && !session.window && !!devices && !cannotRecord(choices, devices) && choices.modes[choices.mode].keys;
  const take = ready ? JSON.stringify(takeOf(choices, devices, video)) : "";
  useEffect(() => {
    if (!session) return;
    void api
      .recorderAsk(take ? { cmd: "arm", ...JSON.parse(take) } : { cmd: "disarm" })
      .catch((err) => useRecorder.setState({ error: errorMessage(err) }));
    // Again when the recorder is a new one.
  }, [take, !session]);
}

/**
 * Record (STU-4, STU-5): choose what to record, start, pause and end it, and put a recording in
 * the open video or in a new one. The recorder records in a process of its own (REC-1), so a frozen
 * editor never costs a recording; the page shows what it sees and hears before it starts.
 */
export const RecordPage: React.FC<{
  onChangeVideo: () => void;
  onOpenEdit: () => void;
  onOpened: (project: OpenedProject) => void;
  onShowFolder: (path: string) => void;
}> = ({ onChangeVideo, onOpenEdit, onOpened, onShowFolder }) => {
  const { view, devices, recordings, doing, error, fresh, trying, enter, leave, connect, readRecordings } = useRecorder();
  const project = useProjectStore((s) => s.openedProject);
  const [adding, setAdding] = useState<string>();
  const [problem, setProblem] = useState<string>();
  const running = activeSession(view);

  useEffect(() => {
    enter();
    // Back from AeroShoot's window: its recording is in the list.
    window.addEventListener("focus", readRecordings);
    return () => {
      window.removeEventListener("focus", readRecordings);
      leave();
    };
  }, [enter, leave, readRecordings]);
  useArmed(view?.session, devices, project?.name);

  const playing = new Set(project?.sequence.tracks.flatMap((t) => t.clips.map((c) => c.asset)) ?? []);
  const inVideo = (recording: RecordingFile) => !!project?.assets.some((a) => a.kind === "recording" && playing.has(a.id) && samePath(a.path, recording.path));
  const act = async (recording: RecordingFile, work: () => Promise<void>) => {
    setAdding(recording.path);
    setProblem(undefined);
    try {
      await work();
    } catch (err) {
      setProblem(errorMessage(err));
    } finally {
      setAdding(undefined);
    }
  };
  const useIt = (recording: RecordingFile) =>
    act(recording, async () => {
      const handle = useProjectStore.getState().openedProject?.projectHandle;
      if (handle) await useProjectStore.getState().applyOpenedProject(await api.projectRecordingAdd(handle, recording.path));
    });
  const makeVideo = (recording: RecordingFile) => act(recording, async () => onOpened(await api.projectCreate(recording.name, undefined, recording.path, pickedChannelId())));

  return (
    <Page
      title="Record"
      detail={project ? <>For: {project.name}</> : "No video is open. A recording can become a new one."}
      actions={
        <>
          {project && (
            <Button icon={Scissors} onClick={onOpenEdit}>
              Go to the edit
            </Button>
          )}
          <Button icon={House} onClick={onChangeVideo}>
            {project ? "Change video" : "Pick a video"}
          </Button>
        </>
      }
    >
      <div className="mt-6 grid grid-cols-1 items-start gap-4 xl:grid-cols-2">
        <Card title={trying ? "10-second check" : running ? "Recording now" : "New recording"}>
          {error && (
            <Notice
              tone="danger"
              className="mb-4 rounded-control border"
              action={
                !running && view?.driven ? (
                  <Button size="sm" onClick={() => void connect()}>
                    Try again
                  </Button>
                ) : undefined
              }
            >
              {error}
            </Notice>
          )}
          {trying ? (
            <Trying {...trying} />
          ) : running ? (
            <Running session={running} />
          ) : view && !view.driven ? (
            <OnlyOpened />
          ) : view?.session && devices ? (
            <NewRecording devices={devices} ownWindow={view.session.window} />
          ) : !view || doing === "connecting" ? (
            <p className="flex items-center gap-2 text-body text-studio-400">
              <Loader2 className="h-4 w-4 animate-spin" aria-hidden /> Getting the recorder ready…
            </p>
          ) : (
            !error && (
              <div className="flex flex-wrap items-center gap-3">
                <Button variant="primary" size="lg" onClick={() => void connect()}>
                  Get the recorder ready
                </Button>
                <p className="text-label text-studio-400">The recorder was closed.</p>
              </div>
            )
          )}
        </Card>

        <div className="space-y-4">
          {project?.projectPath && <ToRecord path={project.projectPath} />}
          <Card title="Your recordings" actions={<IconButton icon={RefreshCw} label="Read the list again" onClick={() => void readRecordings()} />}>
            {problem && (
              <Notice tone="danger" className="mb-3 rounded-control border" onDismiss={() => setProblem(undefined)}>
                {problem}
              </Notice>
            )}
            {gameplayText(view?.session?.gameplay) && (
              <Notice tone={view?.session?.gameplay?.state === "failed" ? "danger" : "suggest"} className="mb-3 rounded-control border">
                {gameplayText(view?.session?.gameplay)}
              </Notice>
            )}
            {recordings === null ? (
              <p className="text-body text-studio-400">Reading the list…</p>
            ) : recordings.length === 0 ? (
              <p className="text-body text-studio-400">None yet. They are kept in Documents, in AeroShootRec.</p>
            ) : (
              <ul className="divide-y divide-studio-800">
                {recordings.map((recording) => {
                  const busy = adding === recording.path;
                  const used = inVideo(recording);
                  const now = !!running?.projectPath && samePath(running.projectPath, recording.path);
                  return (
                    <li key={recording.path} className="flex items-center gap-3 py-2.5 first:pt-0 last:pb-0">
                      <FolderPicture path={recording.path} className="w-20 sm:w-24" />
                      <div className="min-w-0 flex-1">
                        <p className="flex items-center gap-2">
                          <span className="truncate text-body font-semibold text-studio-100" title={recording.path}>
                            {recording.name}
                          </span>
                          {fresh.some((path) => samePath(path, recording.path)) && <Badge tone="accent">New</Badge>}
                        </p>
                        <p className="truncate text-label text-studio-400">
                          {now
                            ? "Recording now"
                            : [dayText(recording.createdAtMs), recording.finished ? lengthText(recording.durationUs) : "did not end properly", recording.camera && "camera", !recording.microphone && "no microphone"]
                                .filter(Boolean)
                                .join(" · ")}
                        </p>
                      </div>
                      {now ? null : used ? (
                        <span className="flex shrink-0 items-center gap-1.5 text-label text-accent-fg">
                          <Check className="h-4 w-4" aria-hidden /> <span className="max-sm:sr-only">In this video</span>
                        </span>
                      ) : (
                        <Button icon={busy ? Loader2 : undefined} disabled={!!adding} onClick={() => void (project ? useIt(recording) : makeVideo(recording))}>
                          {project ? "Use in this video" : "Make a video"}
                        </Button>
                      )}
                      <Menu
                        label={`More for ${recording.name}`}
                        align="right"
                        entries={[
                          { label: "Make a new video from it", icon: FilePlus2, onSelect: () => void makeVideo(recording), disabled: !!adding || now },
                          { label: `Show in ${FILE_MANAGER}`, icon: Folder, onSelect: () => onShowFolder(recording.path) },
                        ]}
                        trigger={({ open, toggle, ref }) => <IconButton ref={ref} icon={EllipsisVertical} label={`More for ${recording.name}`} aria-haspopup="menu" aria-expanded={open} onClick={toggle} />}
                      />
                    </li>
                  );
                })}
              </ul>
            )}
          </Card>
        </div>
      </div>
    </Page>
  );
};
