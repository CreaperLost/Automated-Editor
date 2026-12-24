import React, { useEffect, useRef, useState } from "react";
import { Layers, Trash2 } from "lucide-react";
import { ClipColour } from "./ClipColour";
import { InspectorSection, MoreSettings, NumberGrid, RangeRow } from "./InspectorSection";
import { useProjectStore } from "../../stores/projectStore";
import { clickHint } from "../../stores/hotkeyStore";
import { useSettingsStore } from "../../stores/settingsStore";
import { api } from "../../lib/ipc";
import {
  MAX_SPEED,
  MIN_SPEED,
  assetById,
  clipName,
  clipRole,
  clipSpeed,
  findClip,
  formatSpeed,
  streamOf,
  trackNumber,
} from "../../lib/sequence";
import { layoutFromSettings } from "../../lib/types";
import type { Fit, LicenceKind, OpenedProject, Role, ScreenLook, SeqTrack, SequenceEdit } from "../../lib/types";
import { cropOffFor, setCropFor } from "../../lib/windowCrop";
import { Help, Switch } from "../ui";

const FITS: { value: Fit; label: string }[] = [
  { value: "contain", label: "Fit inside the frame" },
  { value: "cover", label: "Fill the frame (crop edges)" },
  { value: "top", label: "Fill the top half" },
  { value: "bottom", label: "Fill the bottom half" },
];

/** Speeds one click away; any other is typed in. */
const SPEEDS = [0.5, 1, 1.5, 2, 4];

const PICTURE_ROLES: { value: Role; label: string }[] = [
  { value: "screen", label: "Screen: canvas layout, zooms, cursor" },
  { value: "webcam", label: "Camera: in the bubble" },
  { value: "overlay", label: "Overlay: over the whole canvas" },
];
const SOUND_ROLES: { value: Role; label: string }[] = [
  { value: "mic", label: "Speech: transcribed and captioned" },
  { value: "background", label: "Background: game, desktop" },
  { value: "music", label: "Music: kept under the speech" },
  { value: "effects", label: "Sound effects" },
];

const LICENCES: { value: LicenceKind | ""; label: string }[] = [
  { value: "", label: "Not known" },
  { value: "cc0", label: "CC0: no rights reserved" },
  { value: "publicDomain", label: "Public domain" },
  { value: "noCredit", label: "Free to use, no credit needed" },
  { value: "creditRequired", label: "Needs credit" },
  { value: "nonCommercial", label: "Not for monetised videos" },
  { value: "unknown", label: "Unclear" },
];

/** A number field committed on blur or Enter. */
const NumberField: React.FC<{
  label: string;
  value: number;
  min: number;
  max: number;
  step: number;
  disabled?: boolean;
  onCommit: (value: number) => void;
}> = ({ label, value, min, max, step, disabled, onCommit }) => (
  <label className="flex items-center justify-between text-label text-studio-300">
    <span>{label}</span>
    <input
      key={value}
      aria-label={label}
      type="number"
      min={min}
      max={max}
      step={step}
      defaultValue={value}
      disabled={disabled}
      onBlur={(event) => onCommit(Number(event.target.value))}
      onKeyDown={(event) => {
        if (event.key === "Enter") onCommit(Number((event.target as HTMLInputElement).value));
      }}
      className="w-24 bg-studio-950 px-2 py-1 rounded-sm border border-studio-700 text-right"
    />
  </label>
);

const FULL_FRAME: ScreenLook = { cropLeft: 0, cropTop: 0, cropRight: 0, cropBottom: 0, scalePct: 100 };

/**
 * A video track's own screen framing (size and crop), for footage the recording's framing
 * doesn't suit. Off, a recording takes the Video page's and a file shows whole. Saved a moment
 * after a slider stops, as one undo step.
 */
const TrackLookControl: React.FC<{
  track: SeqTrack;
  recording: boolean;
  /** The framing it shows while it has none of its own. */
  current: ScreenLook;
  disabled: boolean;
  onSave: (look: ScreenLook | null) => void;
}> = ({ track, recording, current, disabled, onSave }) => {
  const [draft, setDraft] = useState<ScreenLook>();
  const timer = useRef<number | undefined>(undefined);
  useEffect(() => () => window.clearTimeout(timer.current), []);
  useEffect(() => setDraft(undefined), [track.id, JSON.stringify(track.look ?? null)]);
  const look = draft ?? track.look;
  const change = (patch: Partial<ScreenLook>) => {
    const next = { ...(look ?? current), ...patch };
    setDraft(next);
    window.clearTimeout(timer.current);
    timer.current = window.setTimeout(() => onSave(next), 350);
  };
  return (
    <div className="space-y-2">
      <Switch
        checked={!!look}
        disabled={disabled}
        onChange={(on) => onSave(on ? current : null)}
        label="Own framing for this track"
        title="Size and crop this track's screen clips their own way, instead of the Video page's Screen settings. The frame's corners and shadow stay the style's."
      />
      {look ? (
        <>
          <RangeRow
            label="Size"
            value={look.scalePct}
            min={40}
            max={100}
            unit="%"
            onChange={(scalePct) => change({ scalePct })}
          />
          <NumberGrid
            title="Crop"
            min={0}
            max={45}
            step={0.5}
            unit="%"
            fields={[
              { key: "cropLeft", label: "Left", value: look.cropLeft },
              { key: "cropRight", label: "Right", value: look.cropRight },
              { key: "cropTop", label: "Top", value: look.cropTop },
              { key: "cropBottom", label: "Bottom", value: look.cropBottom },
            ]}
            onChange={(key, value) => change({ [key]: value })}
          />
        </>
      ) : (
        <p className="text-meta text-studio-500">
          {recording
            ? "Sized and cropped like the screen on the Video page."
            : "Shown whole: a file never takes the recording's crop or size."}
        </p>
      )}
    </div>
  );
};

/// The clip selected on the timeline: what its stream is, how it fills the frame, where it
/// starts, and removing it. Every change is one undoable edit.
export const TrackClipSection: React.FC = () => {
  const openedProject = useProjectStore((s) => s.openedProject);
  const applyOpenedProject = useProjectStore((s) => s.applyOpenedProject);
  const selectedIds = useProjectStore((s) => s.selectedClipIds);
  const setSelectedIds = useProjectStore((s) => s.setSelectedClipIds);
  const [error, setError] = useState<string>();
  const [busy, setBusy] = useState(false);
  const canvas = useSettingsStore((s) => s.canvas);
  const cameraBubble = useSettingsStore((s) => s.cameraBubble);

  const found =openedProject && selectedIds[0] ? findClip(openedProject.sequence, selectedIds[0]) : undefined;
  if (!openedProject || !found) return null;
  const { track, clip } = found;
  const asset = assetById(openedProject, clip.asset);
  const stream = streamOf(openedProject, clip);
  const role = clipRole(openedProject, track, clip);
  const partners = clip.link
    ? openedProject.sequence.tracks.flatMap((t) => t.clips).filter((c) => c.link === clip.link && c.id !== clip.id).length
    : 0;

  const run = async (work: () => Promise<OpenedProject>) => {
    if (busy) return;
    setBusy(true);
    setError(undefined);
    try {
      applyOpenedProject(await work());
    } catch (err) {
      setError(String(err));
    } finally {
      setBusy(false);
    }
  };
  const edit = (change: SequenceEdit) =>
    run(() => api.projectSequenceEdit(openedProject.projectHandle, openedProject.revision, change));
  const setStart = (seconds: number) => {
    const startUs = Math.round(seconds * 1e6);
    if (!Number.isFinite(startUs) || startUs < 0 || startUs === clip.startUs) return;
    void edit({ kind: "moveClips", clipIds: [clip.id], deltaUs: startUs - clip.startUs });
  };
  const setRole = (next: Role) => {
    if (!stream || next === stream.role) return;
    void run(() =>
      api.projectMediaRoles(openedProject.projectHandle, openedProject.revision, clip.asset, [{ stream: stream.id, role: next }]),
    );
  };
  const roles = stream?.kind === "sound" ? SOUND_ROLES : PICTURE_ROLES;
  const speed = clipSpeed(clip);
  const setSpeed = (next: number) => {
    if (!Number.isFinite(next)) return;
    const clamped = Math.min(MAX_SPEED, Math.max(MIN_SPEED, next));
    if (Math.abs(clamped - speed) < 0.0005) return;
    void edit({ kind: "setSpeed", clipIds: selectedIds.length ? selectedIds : [clip.id], speed: clamped });
  };

  // A colour goes to every selected picture: a camera cut into pieces is set in one go.
  const pictures = openedProject.sequence.tracks
    .filter((t) => t.kind === "video" && !t.locked)
    .flatMap((t) => t.clips)
    .filter((c) => c.id === clip.id || (selectedIds.includes(c.id) && assetById(openedProject, c.asset)?.kind !== "graphic"))
    .map((c) => c.id);
  // Another camera on the timeline, which this clip's colour can be matched to.
  const otherCamera = openedProject.sequence.tracks.some((t) =>
    t.clips.some((c) => c.asset !== clip.asset && streamOf(openedProject, c)?.role === "webcam"),
  );

  // The window crop for this clip's stretch of the recording.
  const firstRecording = openedProject.assets.find((a) => a.kind === "recording")?.id;
  const cropsHere = role === "screen" && asset?.kind === "recording" && canvas.windowCrop;
  const [clipFrom, clipTo] = [clip.inUs, clip.inUs + clip.durationUs];
  const cropOff = cropOffFor(canvas.windowCropOff, clip.asset, clipFrom, clipTo, firstRecording);
  const setClipCrop = (on: boolean) => {
    const windowCropOff = setCropFor(canvas.windowCropOff, clip.asset, clipFrom, clipTo, on, firstRecording);
    const layout = layoutFromSettings({ ...canvas, windowCropOff }, cameraBubble, openedProject.layout);
    void run(() => api.projectLayoutUpdate(openedProject.projectHandle, openedProject.revision, layout));
  };

  return (
    <InspectorSection id="track-clip" title={`Clip · ${trackNumber(openedProject.sequence, track.id)}`} icon={Layers}>
      <div className="text-label text-studio-200 truncate" title={asset?.path}>
        {clipName(openedProject, clip)}
        <span className="ml-1.5 text-studio-500 font-mono">
          {(clip.durationUs / 1e6).toFixed(2)}s{speed !== 1 && ` at ${formatSpeed(speed)}`}
        </span>
      </div>
      <div className="text-meta text-studio-400">
        {partners > 0
          ? `Linked with ${partners} other clip${partners === 1 ? "" : "s"}: they move and trim together (U unlinks).`
          : "Not linked: it moves and trims on its own."}
        {asset?.missing && " The media is missing."}
      </div>
      {stream && (
        <label className="block text-label text-studio-300 space-y-1">
          <span>{stream.kind === "sound" ? "This sound is" : "This picture is"}</span>
          <select
            aria-label="What the stream is"
            value={stream.role}
            disabled={busy}
            onChange={(event) => setRole(event.target.value as Role)}
            className="w-full min-w-0 truncate bg-studio-800 text-studio-100 text-label rounded-sm px-2 py-1 border border-studio-700 focus:outline-hidden focus:border-accent-hover"
          >
            {roles.map((option) => (
              <option key={option.value} value={option.value}>
                {option.label}
              </option>
            ))}
          </select>
          {track.role && track.role !== stream.role && (
            <span className="block text-meta text-studio-500">
              Its track plays it as {track.role} (set on the track's header).
            </span>
          )}
        </label>
      )}
      {track.kind === "audio" && (
        <div className="space-y-1">
          <p className="text-label text-studio-400">
            Sound<Help>On top of the track's volume (Audio page); fades start from silence at the clip's ends.</Help>
          </p>
          <Switch
            label="Mute this clip"
            checked={!!clip.mix?.muted}
            disabled={busy || track.locked}
            onChange={(muted) => void edit({ kind: "setSound", clipIds: selectedIds.length ? selectedIds : [clip.id], muted })}
          />
          <NumberField
            label="Clip gain (dB)"
            value={clip.mix?.gainDb ?? 0}
            min={-60}
            max={12}
            step={1}
            disabled={busy || track.locked}
            onCommit={(gainDb) =>
              Number.isFinite(gainDb) && gainDb !== (clip.mix?.gainDb ?? 0) && void edit({ kind: "setSound", clipIds: selectedIds.length ? selectedIds : [clip.id], gainDb })
            }
          />
          <NumberField
            label="Fade in (s)"
            value={(clip.mix?.fadeInUs ?? 0) / 1e6}
            min={0}
            max={clip.durationUs / 1e6}
            step={0.1}
            disabled={busy || track.locked}
            onCommit={(s) => Number.isFinite(s) && s >= 0 && void edit({ kind: "setSound", clipIds: [clip.id], fadeInUs: Math.round(s * 1e6) })}
          />
          <NumberField
            label="Fade out (s)"
            value={(clip.mix?.fadeOutUs ?? 0) / 1e6}
            min={0}
            max={clip.durationUs / 1e6}
            step={0.1}
            disabled={busy || track.locked}
            onCommit={(s) => Number.isFinite(s) && s >= 0 && void edit({ kind: "setSound", clipIds: [clip.id], fadeOutUs: Math.round(s * 1e6) })}
          />
        </div>
      )}
      {asset && stream?.kind === "sound" && (role === "music" || role === "effects" || asset.licence) && (
        <label className="block text-label text-studio-300 space-y-1">
          <span>Licence</span>
          <select
            aria-label="The file's licence"
            value={asset.licence?.kind ?? ""}
            disabled={busy}
            onChange={(event) => {
              const kind = event.target.value as LicenceKind | "";
              void run(() =>
                api.projectMediaLicence(
                  openedProject.projectHandle,
                  openedProject.revision,
                  asset.id,
                  kind ? { kind, source: asset.licence?.source } : null,
                ),
              );
            }}
            className="w-full min-w-0 truncate bg-studio-800 text-studio-100 text-label rounded-sm px-2 py-1 border border-studio-700 focus:outline-hidden focus:border-accent-hover"
          >
            {LICENCES.map((option) => (
              <option key={option.value} value={option.value}>
                {option.label}
              </option>
            ))}
          </select>
          {role === "music" && !["cc0", "publicDomain", "noCredit"].includes(asset.licence?.kind ?? "") && (
            <span className="block text-meta text-suggest-fg">Music in the video must need no credit: the check before export flags this.</span>
          )}
        </label>
      )}
      {cropsHere && (
        <Switch
          checked={!cropOff}
          disabled={busy}
          onChange={setClipCrop}
          label="Crop to the active window"
          title="Off shows the whole screen for this clip, whatever window is in front. The switch for the whole video is on the Video page."
        />
      )}
      {track.kind === "video" && role === "screen" && (
        <TrackLookControl
          track={track}
          recording={asset?.kind === "recording"}
          current={
            asset?.kind === "recording"
              ? {
                  cropLeft: canvas.screenCrop.left,
                  cropTop: canvas.screenCrop.top,
                  cropRight: canvas.screenCrop.right,
                  cropBottom: canvas.screenCrop.bottom,
                  scalePct: canvas.screenScalePct,
                }
              : FULL_FRAME
          }
          disabled={busy || !!track.locked}
          onSave={(look) => void edit({ kind: "setTrackLook", trackId: track.id, look })}
        />
      )}
      {track.kind === "video" && role === "overlay" && (
        <label className="block text-label text-studio-300 space-y-1">
          <span>Picture</span>
          <select
            aria-label="How the clip fills the frame"
            value={clip.fit ?? "contain"}
            disabled={busy || track.locked}
            onChange={(event) => void edit({ kind: "setClip", clipId: clip.id, fit: event.target.value as Fit })}
            className="w-full min-w-0 truncate bg-studio-800 text-studio-100 text-label rounded-sm px-2 py-1 border border-studio-700 focus:outline-hidden focus:border-accent-hover"
          >
            {FITS.map((fit) => (
              <option key={fit.value} value={fit.value}>
                {fit.label}
              </option>
            ))}
          </select>
        </label>
      )}
      {track.kind === "video" && asset && asset.kind !== "graphic" && (
        <MoreSettings>
          <ClipColour
            handle={openedProject.projectHandle}
            clipId={clip.id}
            grade={clip.grade}
            canMatch={role === "webcam" && otherCamera}
            disabled={busy || !!track.locked}
            clips={pictures.length}
            onSave={(grade) => void edit({ kind: "setColour", clipIds: pictures, grade })}
          />
        </MoreSettings>
      )}
      {asset?.kind !== "image" && asset?.kind !== "graphic" && (
        <div className="space-y-1">
          <label className="flex items-center justify-between text-label text-studio-300">
            <span>
              Speed (%)
              <Help>
                {`Plays the same media faster or slower${partners > 0 ? ", with what it is linked to" : ""}; sound keeps its pitch. ${
                  openedProject.sequence.magnetic
                    ? "What follows moves up or along."
                    : "Magnetic is off: faster leaves a gap, slower stops at the next clip."
                }`}
              </Help>
            </span>
            <input
              key={`${clip.id}-${speed}`}
              aria-label="Clip speed in percent"
              type="number"
              min={MIN_SPEED * 100}
              max={MAX_SPEED * 100}
              step={5}
              defaultValue={Number((speed * 100).toFixed(1))}
              disabled={busy || track.locked}
              onBlur={(event) => setSpeed(Number(event.target.value) / 100)}
              onKeyDown={(event) => {
                if (event.key === "Enter") setSpeed(Number((event.target as HTMLInputElement).value) / 100);
              }}
              className="w-24 bg-studio-950 px-2 py-1 rounded-sm border border-studio-700 text-right"
            />
          </label>
          <div className="flex gap-1" role="group" aria-label="Clip speed">
            {SPEEDS.map((preset) => (
              <button
                key={preset}
                aria-pressed={Math.abs(speed - preset) < 0.0005}
                disabled={busy || track.locked}
                onClick={() => setSpeed(preset)}
                className="flex-1 px-1 py-0.5 rounded-sm border border-studio-700 text-label font-mono text-studio-200 hover:bg-studio-800 aria-pressed:bg-accent/25 aria-pressed:border-accent-hover aria-pressed:text-white disabled:opacity-40"
              >
                {formatSpeed(preset)}
              </button>
            ))}
          </div>
        </div>
      )}
      <label className="flex items-center justify-between text-label text-studio-300">
        <span>
          Starts at (s)
          <Help>{`Drag the clip to move it along or between ${track.kind} tracks, its edges to trim it. ${clickHint("alone")} picks it without what it is linked to.`}</Help>
        </span>
        <input
          key={`${clip.id}-${clip.startUs}`}
          aria-label="Clip start in seconds"
          type="number"
          min={0}
          step={0.1}
          defaultValue={(clip.startUs / 1e6).toFixed(2)}
          disabled={busy || track.locked}
          onBlur={(event) => setStart(Number(event.target.value))}
          onKeyDown={(event) => {
            if (event.key === "Enter") setStart(Number((event.target as HTMLInputElement).value));
          }}
          className="w-24 bg-studio-950 px-2 py-1 rounded-sm border border-studio-700 text-right"
        />
      </label>
      <button
        disabled={busy || track.locked}
        onClick={() => {
          setSelectedIds([]);
          void edit({ kind: "delete", clipIds: selectedIds.length ? selectedIds : [clip.id] });
        }}
        className="flex items-center gap-1.5 px-2 py-1 rounded-sm border border-danger/40 text-label text-danger-fg hover:bg-danger/10 disabled:opacity-40"
      >
        <Trash2 className="w-3.5 h-3.5" />
        Remove {selectedIds.length > 1 ? `${selectedIds.length} clips` : "clip"}
      </button>
      {error && (
        <p role="alert" className="text-meta text-danger-fg">
          {error}
        </p>
      )}
    </InspectorSection>
  );
};
