import type { GameplayImport, RecorderDevices, RecorderSession, TryReport } from "./types";

/** What is being recorded (STU-5). Each kind starts from its own settings and keeps the user's changes. */
export type RecordMode = "gaming" | "tutorial";

export const SIZES = ["1080p", "1440p", "4K"] as const;
export const RATES = [30, 60] as const;
export const MBPS = [10, 20, 30] as const;
export const COUNTDOWNS = [0, 3, 5] as const;
export const CAMERA_SIZES = ["720p", "1080p"] as const;
export const GAIN_LIMIT_DB = 24;

export interface ModeSettings {
  size: (typeof SIZES)[number];
  fps: (typeof RATES)[number];
  mbps: (typeof MBPS)[number];
  /** Seconds before it records. */
  countdown: (typeof COUNTDOWNS)[number];
  mouse: boolean;
  keyboard: boolean;
  /** Page Up and Page Down work from any app. */
  keys: boolean;
  cameraSize: (typeof CAMERA_SIZES)[number];
  cameraFps: (typeof RATES)[number];
  /** Gaming: the NVIDIA app records the game, which then replaces the screen in the recording. */
  nvidia: boolean;
}

/** As AeroShoot's own two modes start. */
export const PRESETS: Record<RecordMode, ModeSettings> = {
  // Hooks on every mouse move would cost the game; the countdown is time to go back to it.
  gaming: { size: "1080p", fps: 60, mbps: 30, countdown: 5, mouse: false, keyboard: false, keys: true, cameraSize: "720p", cameraFps: 30, nvidia: false },
  // Page Up and Page Down are for scrolling here.
  tutorial: { size: "1080p", fps: 30, mbps: 20, countdown: 3, mouse: true, keyboard: true, keys: false, cameraSize: "720p", cameraFps: 30, nvidia: false },
};

/** A device picked, kept while it is off or unplugged; no id is the usual one. */
export interface Pick {
  on: boolean;
  id: string | null;
}

export interface RecordChoices {
  mode: RecordMode;
  modes: Record<RecordMode, ModeSettings>;
  screen: Pick;
  camera: Pick;
  mic: Pick;
  computerSound: boolean;
  micGainDb: number;
}

export const DEFAULT_CHOICES: RecordChoices = {
  mode: "tutorial",
  modes: PRESETS,
  screen: { on: true, id: null },
  camera: { on: true, id: null },
  mic: { on: true, id: null },
  computerSound: true,
  micGainDb: 0,
};

const oneOf = <T>(allowed: readonly T[], value: unknown, otherwise: T): T => ((allowed as readonly unknown[]).includes(value) ? (value as T) : otherwise);
const flag = (value: unknown, otherwise: boolean) => (typeof value === "boolean" ? value : otherwise);

/** Choices as stored, with anything unknown as it starts. */
export function parseChoices(stored: unknown): RecordChoices {
  const raw = (stored && typeof stored === "object" ? stored : {}) as Partial<Record<keyof RecordChoices, never>> & { modes?: Partial<Record<RecordMode, Partial<ModeSettings>>> };
  const pick = (value: unknown): Pick => {
    const p = (value ?? {}) as Partial<Pick>;
    return { on: flag(p.on, true), id: typeof p.id === "string" && p.id ? p.id : null };
  };
  const mode = (name: RecordMode): ModeSettings => {
    const m: Partial<ModeSettings> = raw.modes?.[name] ?? {};
    const start = PRESETS[name];
    return {
      size: oneOf(SIZES, m.size, start.size),
      fps: oneOf(RATES, m.fps, start.fps),
      mbps: oneOf(MBPS, m.mbps, start.mbps),
      countdown: oneOf(COUNTDOWNS, m.countdown, start.countdown),
      mouse: flag(m.mouse, start.mouse),
      keyboard: flag(m.keyboard, start.keyboard),
      keys: flag(m.keys, start.keys),
      cameraSize: oneOf(CAMERA_SIZES, m.cameraSize, start.cameraSize),
      cameraFps: oneOf(RATES, m.cameraFps, start.cameraFps),
      nvidia: flag(m.nvidia, start.nvidia),
    };
  };
  const gain = Number(raw.micGainDb ?? 0);
  return {
    mode: oneOf(["gaming", "tutorial"] as const, raw.mode, DEFAULT_CHOICES.mode),
    modes: { gaming: mode("gaming"), tutorial: mode("tutorial") },
    screen: pick(raw.screen),
    camera: pick(raw.camera),
    mic: pick(raw.mic),
    computerSound: flag(raw.computerSound, true),
    micGainDb: Number.isFinite(gain) ? Math.max(-GAIN_LIMIT_DB, Math.min(GAIN_LIMIT_DB, gain)) : 0,
  };
}

/** The devices these choices mean now: the one picked if it is there, else the usual one. */
export function resolved(choices: RecordChoices, devices: RecorderDevices) {
  const find = <T extends { id: string }>(list: T[], pick: Pick, usual: (item: T) => boolean): T | undefined =>
    pick.on ? (list.find((d) => d.id === pick.id) ?? list.find(usual) ?? list[0]) : undefined;
  return {
    screen: find(devices.sources, choices.screen, (s) => s.sourceType === "display"),
    camera: find(devices.cameras, choices.camera, (c) => c.isDefault),
    mic: find(devices.mics, choices.mic, (m) => m.isDefault),
  };
}

const CAMERA_PIXELS = { "720p": [1280, 720], "1080p": [1920, 1080] } as const;

/** The camera settings chosen, lowered to what the camera gives: nothing is blown up. */
export function cameraFormat(settings: ModeSettings, formats: { height: number; fps: number }[] | undefined) {
  // 29.97 counts as 30; a camera that lists nothing is asked for what was chosen.
  const gives = (height: number, fps: number) => !formats?.length || formats.some((f) => f.height >= height && f.fps + 1 >= fps);
  const size = settings.cameraSize === "1080p" && gives(1080, 30) ? "1080p" : "720p";
  const [width, height] = CAMERA_PIXELS[size];
  return { width, height, fps: settings.cameraFps === 60 && gives(height, 60) ? 60 : 30, mbps: size === "1080p" ? 10 : 6 };
}

/** Why nothing can be recorded with these choices, or undefined. */
export function cannotRecord(choices: RecordChoices, devices: RecorderDevices): string | undefined {
  const { screen, camera, mic } = resolved(choices, devices);
  if (!screen && !camera && !mic && !choices.computerSound) return "Turn on at least one thing to record.";
  if (devices.sources.length === 0) return "No screen was found.";
  return undefined;
}

/** The recording as the recorder takes it (`docs/architecture.md#recorder-control`), for `start` and `arm`. */
export function takeOf(choices: RecordChoices, devices: RecorderDevices, video: string | undefined) {
  const settings = choices.modes[choices.mode];
  const { screen, camera, mic } = resolved(choices, devices);
  const cam = cameraFormat(settings, camera?.formats);
  // A recording without the screen still names one.
  const source = screen ?? devices.sources.find((s) => s.sourceType === "display") ?? devices.sources[0];
  return {
    ...(video ? { partOf: video } : {}),
    keys: settings.keys,
    options: {
      sourceId: source?.id ?? "",
      captureScreen: !!screen,
      captureSystemAudio: choices.computerSound,
      fps: settings.fps,
      resolution: settings.size,
      videoBitrateBps: settings.mbps * 1_000_000,
      captureMouse: settings.mouse,
      captureKeyboard: settings.keyboard,
      gameMode: choices.mode === "gaming",
      nvidiaGameplay: choices.mode === "gaming" && settings.nvidia,
      startDelayMs: settings.countdown * 1000,
      ...(mic ? { micId: mic.id, micGainDb: choices.micGainDb } : {}),
      ...(camera ? { cameraId: camera.id, cameraWidth: cam.width, cameraHeight: cam.height, cameraFps: cam.fps, cameraBitrateBps: cam.mbps * 1_000_000 } : {}),
    },
  };
}

/** Whether a recording is being made, paused or finished right now. */
export const isRecording = (session: RecorderSession | undefined): boolean =>
  !!session && (["preparing", "recording", "paused", "stopping"].includes(session.state) || (session.state === "error" && !!session.projectPath));

/** What a running recording has to say, worst first; undefined when all is well. */
export function recordingWarning(session: RecorderSession): string | undefined {
  if (session.firstTerminalError) return `Something stopped working: ${session.firstTerminalError.message}. End the recording and check it.`;
  if (session.problem) return session.problem;
  if (session.state !== "recording" || session.elapsedUs < 3_000_000) return undefined;
  const quiet = (age: number | null | undefined) => typeof age === "number" && age > 3000;
  if (quiet(session.micLastSampleAgeMs)) return "Nothing has come from the microphone for a few seconds.";
  if (quiet(session.cameraLastSampleAgeMs)) return "No picture has come from the camera for a few seconds.";
  return undefined;
}

/** What the live preview shows for these choices: the recorder's `preview` request (REC-1). */
export function watchOf(choices: RecordChoices, devices: RecorderDevices) {
  const { screen, camera, mic } = resolved(choices, devices);
  return {
    on: !!(screen || camera || mic || choices.computerSound),
    sourceId: screen?.id ?? "",
    captureScreen: !!screen,
    captureSystemAudio: choices.computerSound,
    cameraId: camera?.id ?? "",
    micId: mic?.id ?? "",
    micGainDb: choices.micGainDb,
  };
}

/** The live preview's answer: a picture when it changed, and the sound peaks in dBFS. */
export interface RecorderLook {
  sequence: number;
  picture?: string;
  micPeakDb?: number;
  systemAudioPeakDb?: number;
}

/** The quietest level a meter shows. */
export const METER_FLOOR_DB = -60;

/** How full a meter is, 0 to 1, for a peak in dBFS; nothing heard is empty. */
export const meterFill = (db: number | undefined): number =>
  typeof db === "number" && Number.isFinite(db) ? Math.max(0, Math.min(1, (db - METER_FLOOR_DB) / -METER_FLOOR_DB)) : 0;

/** What a meter's peak means, in words. */
export function levelText(db: number | undefined): string {
  if (typeof db !== "number" || !Number.isFinite(db) || db <= METER_FLOOR_DB) return "Nothing heard";
  if (db > -3) return "Too loud: turn it down";
  if (db < -40) return "Very quiet";
  return "Good";
}

/** Whether the NVIDIA app can record the game on this computer (the recorder's `nvidia`). */
export interface NvidiaCheck {
  shortcut: string;
  folder: string;
  fps: number;
  warning?: string | null;
}

/** What adding the NVIDIA app's gameplay is doing, in words; undefined when there is nothing to say. */
export function gameplayText(gameplay: GameplayImport | undefined): string | undefined {
  switch (gameplay?.state) {
    case "waiting":
      return "Waiting for the NVIDIA app to finish its video…";
    case "aligning":
      return "Lining the game's video up with the recording…";
    case "converting":
      return `Adding the game's video to the recording: ${Math.round(gameplay.progress * 100)}%`;
    case "failed":
      return `The game's video was not added: ${gameplay.error ?? "something went wrong"}`;
    default:
      return undefined;
  }
}

/**
 * The 10-second check (TRY-1): the same mic, camera and screen as the take, saved in the check's
 * own folder with no countdown, no keys, no NVIDIA video and no mouse or key notes.
 */
export function checkTakeOf(take: ReturnType<typeof takeOf>, folder: string) {
  return {
    keys: false,
    options: { ...take.options, projectDir: folder, projectName: "10-second check", startDelayMs: 0, nvidiaGameplay: false, captureMouse: false, captureKeyboard: false },
  };
}

/** What the check found, in one line for its heading. */
export function triedText(report: TryReport): string {
  const n = report.problems.length;
  if (n === 0) return report.notChecked.length ? "Nothing wrong in what was checked." : "All good. Start the take.";
  return n === 1 ? "One thing to fix before the take." : `${n} things to fix before the take.`;
}
