import { create } from "zustand";
import { api } from "../lib/ipc";
import { errorMessage } from "../lib/format";
import { checkTakeOf, isRecording, parseChoices, takeOf, type ModeSettings, type RecordChoices } from "../lib/recording";
import type { RecorderDevices, RecorderSession, RecorderView, RecordingFile, TryReport } from "../lib/types";
import { useProjectStore } from "./projectStore";

const KEY = "aeroedits.record.v1";
/** Moving between sections must not stop and start the recorder. */
const LET_GO_AFTER_MS = 1500;
const POLL_MS = 1000;

function loadChoices(): RecordChoices {
  try {
    return parseChoices(JSON.parse(window.localStorage.getItem(KEY) ?? "null"));
  } catch {
    return parseChoices(null);
  }
}

type Doing = "connecting" | "starting" | "pausing" | "ending";

interface RecorderStore {
  view: RecorderView | null;
  devices: RecorderDevices | null;
  recordings: RecordingFile[] | null;
  choices: RecordChoices;
  doing: Doing | null;
  error?: string;
  /** The recordings that ended since the app opened, to mark them in the list. */
  fresh: string[];
  /** The Record page is showing. */
  open: boolean;
  choose: (change: Partial<RecordChoices>) => void;
  setMode: (change: Partial<ModeSettings>) => void;
  /** Finds the recorder, and a recording it is making, without starting it. */
  look: () => Promise<void>;
  /** The page opened: connects, starting the recorder without a window. */
  enter: () => void;
  leave: () => void;
  connect: () => Promise<void>;
  readRecordings: () => Promise<void>;
  start: () => Promise<void>;
  pauseOrResume: () => Promise<void>;
  end: () => Promise<void>;
  /** Opens AeroShoot's own window. */
  openWindow: () => Promise<void>;
  /** The 10-second check (TRY-1) while it records, then while it is read. */
  trying: { phase: "recording" | "checking"; seconds: number; since: number } | null;
  /** What the last check found, until it is closed. */
  tried: TryReport | null;
  /** Records the check, ends it, and reads what is wrong. */
  tryTake: () => Promise<void>;
  closeTried: () => void;
}

export const activeSession = (view: RecorderView | null): RecorderSession | undefined => (isRecording(view?.session) ? view!.session : undefined);

let letGo: number | undefined;

export const useRecorder = create<RecorderStore>((set, get) => {
  /** Takes a session's new state; one that ended puts its recording in the list. */
  const setSession = (session: RecorderSession | undefined) => {
    const { view, fresh } = get();
    if (!view) return;
    const ended = isRecording(view.session) && !isRecording(session) ? session?.finished?.projectPath : undefined;
    set({ view: { ...view, session }, ...(ended && !fresh.includes(ended) ? { fresh: [...fresh, ended] } : {}) });
    if (ended) void get().readRecordings();
  };
  const run = async (doing: Doing, work: () => Promise<RecorderSession>) => {
    if (get().doing) return;
    set({ doing, error: undefined });
    try {
      setSession(await work());
    } catch (err) {
      set({ error: errorMessage(err) });
      await get().look();
    } finally {
      set({ doing: null });
    }
  };
  return {
    view: null,
    devices: null,
    recordings: null,
    choices: loadChoices(),
    doing: null,
    fresh: [],
    open: false,
    trying: null,
    tried: null,
    choose: (change) => {
      const choices = { ...get().choices, ...change };
      try {
        window.localStorage.setItem(KEY, JSON.stringify(choices));
      } catch {
        // Not remembering it is harmless.
      }
      set({ choices });
    },
    setMode: (change) => {
      const { choices, choose } = get();
      choose({ modes: { ...choices.modes, [choices.mode]: { ...choices.modes[choices.mode], ...change } } });
    },
    look: async () => {
      try {
        const view = await api.recorderView();
        if (get().view) {
          setSession(view.session);
          set((s) => ({ view: { ...view, session: s.view?.session } }));
        } else set({ view });
      } catch (err) {
        set({ error: errorMessage(err) });
      }
    },
    enter: () => {
      window.clearTimeout(letGo);
      set({ open: true });
      void get().readRecordings();
      void get()
        .look()
        .then(() => (get().open && get().view?.driven ? get().connect() : undefined));
    },
    leave: () => {
      set({ open: false });
      window.clearTimeout(letGo);
      letGo = window.setTimeout(() => {
        if (get().view?.driven) void api.recorderLetGo().catch(() => undefined);
      }, LET_GO_AFTER_MS);
    },
    connect: async () => {
      if (get().doing) return;
      set({ doing: "connecting", error: undefined });
      try {
        const view = await api.recorderConnect();
        const devices = await api.recorderAsk<RecorderDevices>({ cmd: "devices" });
        set({ view, devices });
      } catch (err) {
        set({ error: errorMessage(err) });
      } finally {
        set({ doing: null });
      }
    },
    readRecordings: async () => {
      try {
        set({ recordings: await api.recordingsList() });
      } catch (err) {
        set({ error: errorMessage(err) });
      }
    },
    start: () => {
      const { choices, devices } = get();
      if (!devices) return Promise.resolve();
      const take = takeOf(choices, devices, useProjectStore.getState().openedProject?.name);
      return run("starting", () => api.recorderAsk({ cmd: "start", ...take }));
    },
    pauseOrResume: () => run("pausing", () => api.recorderAsk({ cmd: get().view?.session?.state === "paused" ? "resume" : "pause" })),
    end: () => run("ending", () => api.recorderAsk({ cmd: "stop" })),
    tryTake: async () => {
      const { choices, devices, doing, trying } = get();
      if (!devices || doing || trying) return;
      set({ error: undefined, tried: null });
      let recording = false;
      try {
        const plan = await api.recordingTryPlan();
        set({ trying: { phase: "recording", seconds: plan.seconds, since: Date.now() } });
        const take = checkTakeOf(takeOf(choices, devices, undefined), plan.folder);
        const started = await api.recorderAsk<RecorderSession>({ cmd: "start", ...take });
        recording = true;
        set({ trying: { phase: "recording", seconds: plan.seconds, since: Date.now() } });
        await new Promise((done) => window.setTimeout(done, plan.seconds * 1000));
        set({ trying: { phase: "checking", seconds: plan.seconds, since: Date.now() } });
        const ended = await api.recorderAsk<RecorderSession>({ cmd: "stop" });
        recording = false;
        const path = ended.finished?.projectPath ?? ended.projectPath ?? started.projectPath;
        if (!path) throw new Error("The recorder did not say where it saved the check.");
        set({ tried: await api.recordingTryCheck(path) });
      } catch (err) {
        set({ error: errorMessage(err) });
        if (recording) await api.recorderAsk({ cmd: "stop" }).catch(() => undefined);
      } finally {
        set({ trying: null });
        await get().look();
      }
    },
    closeTried: () => set({ tried: null }),
    openWindow: async () => {
      set({ error: undefined });
      try {
        if (get().view?.session) setSession(await api.recorderAsk<RecorderSession>({ cmd: "show" }));
        else await api.recorderOpen();
      } catch (err) {
        set({ error: errorMessage(err) });
      }
    },
  };
});

/**
 * Follows the recorder: once when the app starts (a recording may be running from before), then
 * every second while the Record page shows or something records. Returns how to stop.
 */
export function followRecorder(): () => void {
  void useRecorder.getState().look();
  let asking = false;
  const timer = window.setInterval(() => {
    const { view, open, doing, look } = useRecorder.getState();
    // Asked while starting too: the countdown shows as "preparing".
    if (asking || !view?.driven || doing === "connecting" || !(activeSession(view) || (open && view.session) || doing)) return;
    asking = true;
    void look().finally(() => (asking = false));
  }, POLL_MS);
  return () => window.clearInterval(timer);
}
