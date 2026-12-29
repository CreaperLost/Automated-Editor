import test from "node:test";
import assert from "node:assert/strict";
(globalThis as unknown as { window: unknown }).window ??= globalThis;
import { DEFAULT_CHOICES, PRESETS, cameraFormat, cannotRecord, checkTakeOf, isRecording, triedText, gameplayText, levelText, meterFill, parseChoices, recordingWarning, resolved, takeOf, watchOf } from "../src/lib/recording";
import type { RecorderDevices, RecorderSession } from "../src/lib/types";

const devices: RecorderDevices = {
  sources: [
    { id: "window:1", name: "Game", sourceType: "window", width: 1, height: 1 },
    { id: "display:1", name: "One", sourceType: "display", width: 1, height: 1 },
  ],
  cameras: [{ id: "c1", name: "A", isDefault: false }, { id: "c2", name: "B", isDefault: true, formats: [{ width: 1280, height: 720, fps: 30 }] }],
  mics: [{ id: "m1", name: "M", isDefault: true }],
};
const session = (more: Partial<RecorderSession>): RecorderSession => ({ state: "recording", elapsedUs: 9_000_000, window: false, armed: false, keys: false, ...more });

test("stored choices keep what is known and start the rest afresh", () => {
  assert.deepEqual(parseChoices(null), DEFAULT_CHOICES);
  assert.deepEqual(parseChoices("nonsense"), DEFAULT_CHOICES);
  const kept = parseChoices({ mode: "gaming", mic: { on: false, id: "m1" }, micGainDb: 99, modes: { gaming: { fps: 30, size: "8K", keys: false } } });
  assert.equal(kept.mode, "gaming");
  assert.deepEqual(kept.mic, { on: false, id: "m1" });
  assert.equal(kept.micGainDb, 24);
  assert.deepEqual(kept.modes.gaming, { ...PRESETS.gaming, fps: 30, keys: false });
});

test("a device that is gone falls back to the usual one, and one turned off stays off", () => {
  const choices = { ...DEFAULT_CHOICES, screen: { on: true, id: "unplugged" }, camera: { on: true, id: "c1" }, mic: { on: false, id: "m1" } };
  const using = resolved(choices, devices);
  assert.equal(using.screen?.id, "display:1");
  assert.equal(using.camera?.id, "c1");
  assert.equal(using.mic, undefined);
});

test("the take carries the mode's settings, the video's name and only the devices that are on", () => {
  const choices = { ...DEFAULT_CHOICES, mode: "gaming" as const, camera: { on: false, id: null }, screen: { on: false, id: null } };
  const take = takeOf(choices, devices, "GTA 6");
  assert.equal(take.partOf, "GTA 6");
  assert.equal(take.keys, true);
  assert.equal(take.options.captureScreen, false);
  assert.equal(take.options.sourceId, "display:1", "a source is named even without the screen");
  assert.equal(take.options.gameMode, true);
  assert.equal(take.options.captureMouse, false);
  assert.equal(take.options.startDelayMs, 5000);
  assert.equal(take.options.videoBitrateBps, 30_000_000);
  assert.ok(!("cameraId" in take.options));
  assert.equal(take.options.micId, "m1");
  assert.ok(!("partOf" in takeOf(choices, devices, undefined)));
});

test("the camera is never asked for more than it gives", () => {
  const big = { ...PRESETS.gaming, cameraSize: "1080p" as const, cameraFps: 60 as const };
  assert.deepEqual(cameraFormat(big, devices.cameras[1].formats), { width: 1280, height: 720, fps: 30, mbps: 6 });
  assert.deepEqual(cameraFormat(big, [{ height: 1080, fps: 59.94 }]), { width: 1920, height: 1080, fps: 60, mbps: 10 });
  assert.equal(cameraFormat(big, undefined).height, 1080);
});

test("nothing to record says so", () => {
  const off = { on: false, id: null };
  assert.match(cannotRecord({ ...DEFAULT_CHOICES, screen: off, camera: off, mic: off, computerSound: false }, devices)!, /at least one/);
  assert.equal(cannotRecord(DEFAULT_CHOICES, devices), undefined);
});

test("a recording is one until its files are finished, also after an error", () => {
  for (const state of ["preparing", "recording", "paused", "stopping"] as const) assert.ok(isRecording(session({ state })));
  assert.ok(!isRecording(session({ state: "completed" })) && !isRecording(session({ state: "idle" })) && !isRecording(undefined));
  assert.ok(isRecording(session({ state: "error", projectPath: "/a" })) && !isRecording(session({ state: "error" })));
});

test("a silent microphone is told, but not in the first seconds or while paused", () => {
  assert.match(recordingWarning(session({ micLastSampleAgeMs: 5000 }))!, /microphone/);
  assert.equal(recordingWarning(session({ micLastSampleAgeMs: 5000, elapsedUs: 1 })), undefined);
  assert.equal(recordingWarning(session({ micLastSampleAgeMs: 5000, state: "paused" })), undefined);
  assert.equal(recordingWarning(session({ micLastSampleAgeMs: 20, cameraLastSampleAgeMs: null })), undefined);
  assert.match(recordingWarning(session({ firstTerminalError: { message: "disk full" } }))!, /disk full/);
});

test("the live preview watches what would be recorded", () => {
  const watch = watchOf({ ...DEFAULT_CHOICES, camera: { on: false, id: null }, micGainDb: 6 }, devices);
  assert.deepEqual(watch, { on: true, sourceId: "display:1", captureScreen: true, captureSystemAudio: true, cameraId: "", micId: "m1", micGainDb: 6 });
  const nothing = { ...DEFAULT_CHOICES, screen: { on: false, id: null }, camera: { on: false, id: null }, mic: { on: false, id: null }, computerSound: false };
  assert.equal(watchOf(nothing, devices).on, false);
});

test("a meter fills from -60 dB to 0 and says what the level means", () => {
  assert.equal(meterFill(undefined), 0);
  assert.equal(meterFill(-90), 0);
  assert.equal(meterFill(-30), 0.5);
  assert.equal(meterFill(3), 1);
  assert.equal(levelText(undefined), "Nothing heard");
  assert.equal(levelText(-50), "Very quiet");
  assert.equal(levelText(-18), "Good");
  assert.equal(levelText(-1), "Too loud: turn it down");
});

test("the NVIDIA app records the game only in Gaming, and its import is said in words", () => {
  const gaming = { ...DEFAULT_CHOICES, mode: "gaming" as const, modes: { ...PRESETS, gaming: { ...PRESETS.gaming, nvidia: true }, tutorial: { ...PRESETS.tutorial, nvidia: true } } };
  assert.equal(takeOf(gaming, devices, undefined).options.nvidiaGameplay, true);
  assert.equal(takeOf({ ...gaming, mode: "tutorial" }, devices, undefined).options.nvidiaGameplay, false);
  assert.equal(parseChoices({ modes: { gaming: { nvidia: true } } }).modes.gaming.nvidia, true);
  assert.equal(gameplayText({ state: "converting", progress: 0.42, warnings: [] }), "Adding the game's video to the recording: 42%");
  assert.equal(gameplayText({ state: "done", progress: 1, warnings: [] }), undefined);
  assert.match(gameplayText({ state: "failed", progress: 0, error: "No video", warnings: [] }) ?? "", /not added: No video/);
});

test("the 10-second check records what the take would, in its own folder, with nothing extra", () => {
  const choices = { ...DEFAULT_CHOICES, mode: "gaming" as const, modes: { ...DEFAULT_CHOICES.modes, gaming: { ...PRESETS.gaming, nvidia: true, countdown: 5 as const, keys: true } } };
  const take = takeOf(choices, devices, "GTA 6");
  const check = checkTakeOf(take, "C:\\Temp\\check");
  assert.equal("partOf" in check, false, "never a part of the video");
  assert.equal(check.keys, false);
  assert.equal(check.options.projectDir, "C:\\Temp\\check");
  assert.equal(check.options.startDelayMs, 0);
  assert.equal(check.options.nvidiaGameplay, false);
  assert.equal(check.options.captureMouse, false);
  assert.equal(check.options.micId, take.options.micId);
  assert.equal(check.options.cameraId, take.options.cameraId);
  assert.equal(check.options.micGainDb, take.options.micGainDb);
});

test("the check's heading counts what to fix", () => {
  const problem = { id: "quiet" as const, what: "", fix: "" };
  assert.equal(triedText({ problems: [], good: ["x"], notChecked: [] }), "All good. Start the take.");
  assert.equal(triedText({ problems: [], good: [], notChecked: ["camera off"] }), "Nothing wrong in what was checked.");
  assert.equal(triedText({ problems: [problem], good: [], notChecked: [] }), "One thing to fix before the take.");
  assert.equal(triedText({ problems: [problem, problem], good: [], notChecked: [] }), "2 things to fix before the take.");
});
