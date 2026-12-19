import { useShallow } from "zustand/react/shallow";
import React, { useRef, useState } from "react";
import { Scissors, AlertCircle, Play, Loader2, Search, SlidersHorizontal } from "lucide-react";
import { useProjectStore } from "../../stores/projectStore";
import { useJumpCutStore } from "../../stores/jumpCutStore";
import { requestPanel } from "../layout/dockLayout";
import { api } from "../../lib/ipc";
import { seekPlayback, togglePlayback } from "../../lib/playbackControl";
import { OpenedProject } from "../../lib/types";
import { SILENCE_PRESETS as PRESETS, GAP_PRESETS, JumpCutPreset as Preset, JumpCutSettings, gapSettings, presetOf } from "../../lib/jumpCutConfig";
import { soundSources } from "../../lib/sequence";
import { changeActionSensitivity, changeBlipMaxMs, changeKeepGameMoments, changeMuteOnly, saveCleanupSoon, useCleanupFromProject } from "../../lib/cleanupSettings";
import { PresetMarks } from "../presets/PresetMarks";
import { Button, IconButton, Popover, Segmented, cn } from "../ui";
import { formatTime } from "../../lib/format";
import { errorMessage } from "../../lib/format";

/** Scans every sound the timeline plays as speech at once (the backend's `ALL_SPEECH`). */
const ALL_SPEECH = "speech";

/**
 * The sounds worth scanning: those on the timeline (all of them when none is yet). With speech
 * from more than one source (a recording and an imported video), first all of it together: a
 * pause is where every speech playing is silent.
 */
function scannableSounds(project: OpenedProject | null) {
  const sounds = soundSources(project);
  const placed = sounds.filter((sound) => sound.placed);
  const list = placed.length > 0 ? placed : sounds;
  if (placed.filter((sound) => sound.speech).length < 2) return list;
  return [{ key: ALL_SPEECH, label: "All speech on the timeline", speech: true, placed: true }, ...list];
}

/** Speech on the timeline first, else any sound there. */
function preferredAudioTrackId(project: OpenedProject | null): string | undefined {
  return scannableSounds(project)[0]?.key;
}

/// Jump cuts: find the pauses in a sound, review them, and cut the chosen ones from every
/// track at once (one undoable edit). A dock panel, so the preview and the timeline stay
/// usable while reviewing.
export const JumpCutsPanel: React.FC = () => {
  const { openedProject, applyOpenedProject } = useProjectStore(
    useShallow((s) => ({
      openedProject: s.openedProject,
      applyOpenedProject: s.applyOpenedProject,
    })),
  );

  const { activePass, review, silenceConfig, gapConfig, configureSilence, configureGaps, chooseSources, setActivePass } = useJumpCutStore(useShallow(s => ({
    activePass: s.activePass, review: s.reviews[s.activePass], silenceConfig: s.silenceConfig, gapConfig: s.gapConfig,
    configureSilence: s.configureSilence, configureGaps: s.configureGaps, chooseSources: s.chooseSources, setActivePass: s.setActivePass,
  })));
  // The levels start from the project's (its preset's unless changed there).
  useCleanupFromProject(openedProject);
  const transcriptAssisted = activePass === "nonSpeech";
  const config: JumpCutSettings = transcriptAssisted ? { ...silenceConfig, ...gapConfig } : silenceConfig;
  // The project's blip length, shown at once while it saves.
  const savedBlipMs = openedProject?.cleanup?.blipMaxMs ?? 300;
  const [blipMs, setBlipMs] = useState(savedBlipMs);
  React.useEffect(() => setBlipMs(savedBlipMs), [savedBlipMs]);
  // "Mute me instead of cut" (GAM-3), shown at once while it saves.
  const savedMuteOnly = openedProject?.cleanup?.muteOnly ?? false;
  const [muteOnly, setMuteOnly] = useState(savedMuteOnly);
  React.useEffect(() => setMuteOnly(savedMuteOnly), [savedMuteOnly]);
  // "Keep game moments" and its action sensitivity (GAM-2), shown at once while they save.
  const savedKeepGame = openedProject?.cleanup?.secondaryGuard === "keepGameMoments";
  const [keepGame, setKeepGame] = useState(savedKeepGame);
  React.useEffect(() => setKeepGame(savedKeepGame), [savedKeepGame]);
  const savedAction = openedProject?.cleanup?.actionSensitivity ?? 0.5;
  const [actionLevel, setActionLevel] = useState(savedAction);
  React.useEffect(() => setActionLevel(savedAction), [savedAction]);
  const presets = transcriptAssisted ? GAP_PRESETS : PRESETS;
  const { blocks: activeSilenceBlocks, snapshot: silenceAnalysis, busy: isDetecting, error, diagnostics, thresholds, sourceMode, chosenTrack, secondTrack, notice } = review;
  const [sourcesOpen, setSourcesOpen] = useState(false);
  const [cursor, setCursor] = useState(0);
  const [anchor, setAnchor] = useState<number | null>(null);
  const listRef = useRef<HTMLUListElement>(null);
  const [isApplying, setIsApplying] = useState(false);
  // Only the pause under the playhead re-renders the list as it plays.
  const playingId = useProjectStore((s) => {
    const at = s.currentTimeUs;
    return activeSilenceBlocks.find((block) => block.startUs <= at && at < block.endUs)?.id ?? null;
  });

  if (!openedProject) return <p className="p-3 text-label text-studio-500">Open a project to find pauses.</p>;

  const sounds = scannableSounds(openedProject);
  const individualSounds = sounds.filter((sound) => sound.key !== ALL_SPEECH);
  const twoSources = sourceMode === "two" && individualSounds.length >= 2;
  const firstSounds = twoSources ? (transcriptAssisted ? [...individualSounds].sort((a, b) => Number(b.speech) - Number(a.speech)) : individualSounds) : sounds;
  const audioTrackId =
    chosenTrack && firstSounds.some((sound) => sound.key === chosenTrack) ? chosenTrack :
      twoSources ? firstSounds[0]?.key : preferredAudioTrackId(openedProject);
  const secondSounds = individualSounds.filter((sound) => sound.key !== audioTrackId);
  const secondAudioTrackId = secondSounds.some((sound) => sound.key === secondTrack) ? secondTrack : secondSounds[0]?.key;

  const changeConfig = (settings: JumpCutSettings) => {
    if (transcriptAssisted) configureGaps(gapSettings(settings));
    else configureSilence(settings);
    saveCleanupSoon();
  };

  const handleRunDetection = async (settings: JumpCutSettings = config) => {
    if (!openedProject || !audioTrackId) return;
    const analyzedHandle = openedProject.projectHandle;
    const analyzedRevision = openedProject.revision;
    const analyzedCaptionsVersion = useProjectStore.getState().captionsVersion;
    const store = useJumpCutStore.getState();
    const generation = store.beginScan(activePass);
    try {
      const ids = twoSources && secondAudioTrackId ? [audioTrackId, secondAudioTrackId] : undefined;
      // With a second source, "Keep game moments" keeps its speech and action, not any sound.
      const guard = ids && keepGame ? { secondaryGuard: "keepGameMoments" as const, actionSensitivity: actionLevel } : {};
      const result = transcriptAssisted
        ? await api.detectNonSpeechGaps(analyzedHandle, audioTrackId, { ...gapSettings(settings), ...guard }, ids)
        : await api.detectSilence(analyzedHandle, audioTrackId, { ...settings, ...guard }, ids);
      store.finishScan(activePass, generation, result, {
        projectHandle: analyzedHandle,
        revision: analyzedRevision,
        captionsVersion: analyzedCaptionsVersion,
        transcriptDependencies: result.transcriptDependencies,
      });
    } catch (err) {
      store.failScan(activePass, generation, errorMessage(err, "Silence detection failed."));
    }
  };

  const preset = presetOf(config, transcriptAssisted);
  const choosePreset = (next: Preset) => {
    const settings = { ...config, ...presets[next].config, autoLevel: undefined };
    changeConfig(settings);
    // The amount finds again by itself (UI-10): what this preset finds, straight away.
    void handleRunDetection(settings);
  };

  const selectedCount = activeSilenceBlocks.filter((b) => b.selected).length;
  const totalTrimDurationMs = activeSilenceBlocks
    .filter((b) => b.selected)
    .reduce((acc, b) => acc + b.durationMs, 0);
  const allSelected = selectedCount === activeSilenceBlocks.length;
  const selectAll = (selected: boolean) =>
    useJumpCutStore.getState().select(activePass, null, selected);

  /** Plays from a moment before the pause, so you hear what the cut joins. */
  const audition = (startUs: number) => {
    seekPlayback(Math.max(0, startUs - 1_000_000));
    if (!useProjectStore.getState().isPlaying) window.setTimeout(() => togglePlayback(), 60);
  };

  const apply = () => {
    if (!openedProject || !silenceAnalysis || isDetecting || isApplying) return;
    if (
      silenceAnalysis.projectHandle !== openedProject.projectHandle ||
      silenceAnalysis.revision !== openedProject.revision || silenceAnalysis.captionsVersion !== useProjectStore.getState().captionsVersion
    ) {
      useJumpCutStore.getState().invalidate("These suggestions were found before a later change. Find again.");
      return;
    }
    const cuts = activeSilenceBlocks
      .filter((block) => block.selected)
      .map((block) => ({ startUs: block.startUs, endUs: block.endUs }));
    // Every track loses the same time and closes up, so pictures and other sound stay in step.
    if (!cuts.length) return;
    setIsApplying(true);
    void api
      .applyJumpCuts(silenceAnalysis.projectHandle, silenceAnalysis.revision, cuts, silenceAnalysis.transcriptDependencies)
      .then((next) => {
        applyOpenedProject(next);
        // The change cleared the list; say what it did instead.
        const shorter = (totalTrimDurationMs / 1000).toFixed(1);
        useJumpCutStore.setState((state) => ({
          reviews: {
            ...state.reviews,
            [activePass]: { ...state.reviews[activePass], notice: `Cut ${cuts.length} pause${cuts.length === 1 ? "" : "s"}: ${shorter} s shorter. Undo brings them back.` },
          },
        }));
      })
      .catch((err) => {
        const store = useJumpCutStore.getState();
        store.invalidate("Find suggestions again after the latest change.");
        store.failScan(activePass, store.reviews[activePass].generation, errorMessage(err, "Silence detection failed."));
      }).finally(() => setIsApplying(false));
  };

  const slider = (
    label: string,
    value: number,
    shown: string,
    min: number,
    max: number,
    step: number,
    onChange: (value: number) => void,
    hint?: string,
  ) => (
    <label className="block space-y-1" title={hint}>
      <div className="flex justify-between text-label">
        <span className="text-studio-300">{label}</span>
        <span className="font-mono text-meta tabular-nums text-studio-200">{shown}</span>
      </div>
      <input
        type="range"
        min={min}
        max={max}
        step={step}
        value={value}
        onChange={(e) => onChange(Number(e.target.value))}
        className="w-full h-1.5 cursor-pointer"
      />
    </label>
  );

  const passHelp = transcriptAssisted
    ? `Gaps between the transcript's words, breaths and clicks included, whatever their loudness. ${twoSources ? "Transcribe the primary source first; the protected source is checked for any sound." : "Transcribe the chosen source first."}`
    : "Very quiet parts of the sound. Saved word timings protect words when there are some; transcribing is optional.";

  const sourcesRow = individualSounds.length > 1 || sounds.length > 1 ? (
    <div className="flex flex-wrap items-center gap-1.5">
      {individualSounds.length > 1 && (
        <Segmented<"one" | "two">
          label="Sources to listen to"
          size="sm"
          value={sourceMode}
          onChange={(sourceMode) => chooseSources(activePass, { sourceMode })}
          options={[
            { value: "one", label: "One", title: "Listen to one sound" },
            {
              value: "two",
              label: "Two",
              title: transcriptAssisted
                ? "Find gaps in the primary transcript; keep any sound on the protected source"
                : "Cut only where both sources are quiet",
            },
          ]}
        />
      )}
      <select
        aria-label="Sound to scan"
        title={twoSources ? (transcriptAssisted ? "Primary source (its transcript)" : "First source") : "Sound to listen to"}
        value={audioTrackId ?? ""}
        onChange={(e) => chooseSources(activePass, { chosenTrack: e.target.value })}
        className="ui-field min-w-0 flex-1 truncate"
      >
        {firstSounds.map((sound) => (
          <option key={sound.key} value={sound.key}>
            {sound.label}
          </option>
        ))}
      </select>
      {twoSources && (
        <select
          aria-label="Second sound to scan"
          title={transcriptAssisted ? "Protected source (its sound)" : "Second source"}
          value={secondAudioTrackId ?? ""}
          onChange={(e) => chooseSources(activePass, { secondTrack: e.target.value })}
          className="ui-field min-w-0 flex-1 truncate"
        >
          {secondSounds.map((sound) => (
            <option key={sound.key} value={sound.key}>
              {sound.label}
            </option>
          ))}
        </select>
      )}
    </div>
  ) : null;

  const settings = (
    <div className="space-y-3">
      <p className="text-meta text-studio-400">{passHelp}</p>
      {!transcriptAssisted && (
        <label className="flex items-center gap-2 text-label text-studio-300">
          <input
            type="checkbox"
            checked={config.autoLevel !== undefined}
            onChange={(e) => changeConfig({ ...config, autoLevel: e.target.checked ? 0.8 : undefined })}
          />
          Adapt to each source’s volume
        </label>
      )}
      {!transcriptAssisted &&
        (config.autoLevel !== undefined
          ? slider(
              "Pause sensitivity",
              config.autoLevel,
              `${Math.round(config.autoLevel * 100)}%`,
              0,
              1,
              0.05,
              (autoLevel) => changeConfig({ ...config, autoLevel }),
              "Higher removes louder pauses and may cut soft speech. Saved words add protection when available.",
            )
          : slider(
              "Quieter than",
              config.thresholdDb,
              `${config.thresholdDb} dB`,
              -60,
              -20,
              1,
              (thresholdDb) => changeConfig({ ...config, thresholdDb }),
              "Lower finds only near-silence; higher also counts quiet background as a pause.",
            ))}
      {transcriptAssisted && (
        <label className="flex items-center gap-2 text-label text-studio-300">
          <input
            type="checkbox"
            checked={config.refineWordEdges ?? false}
            onChange={(e) => changeConfig({ ...config, refineWordEdges: e.target.checked })}
          />
          Refine quiet word edges
        </label>
      )}
      {transcriptAssisted && (
        <label
          className="flex items-center gap-2 text-label text-studio-300"
          title="Sounds the transcriber tagged between words, like [keyboard clacking] or [laughs]. Off: a gap without words is cut, typing and all."
        >
          <input
            type="checkbox"
            checked={config.keepSoundEvents ?? false}
            onChange={(e) => changeConfig({ ...config, keepSoundEvents: e.target.checked })}
          />
          Keep tagged sounds (typing, laughs)
        </label>
      )}
      {transcriptAssisted &&
        config.refineWordEdges &&
        slider(
          "Word edge threshold",
          config.edgeThresholdDb ?? -42,
          `${config.edgeThresholdDb ?? -42} dB`,
          -70,
          -20,
          1,
          (edgeThresholdDb) => changeConfig({ ...config, edgeThresholdDb }),
          "Trims measured quiet tails at word boundaries for this pass. Higher may trim soft consonants. Saved transcript timings stay unchanged.",
        )}
      {slider(
        transcriptAssisted ? "Gaps longer than" : "Quiet parts longer than",
        config.minDurationMs,
        `${(config.minDurationMs / 1000).toFixed(2)} s`,
        20,
        1500,
        10,
        (minDurationMs) => changeConfig({ ...config, minDurationMs }),
      )}
      {slider(
        "Room kept around words",
        config.paddingMs,
        `${config.paddingMs} ms`,
        0,
        300,
        5,
        (paddingMs) => changeConfig({ ...config, paddingMs }),
        "Less room makes tighter cuts. Review word endings, especially at zero.",
      )}
      {slider(
        "Remove blips shorter than",
        blipMs,
        blipMs === 0 ? "Off" : `${(blipMs / 1000).toFixed(2)} s`,
        0,
        1000,
        10,
        (ms) => {
          setBlipMs(ms);
          changeBlipMaxMs(ms);
        },
        "A cut also takes what it leaves between two cuts when shorter than this and without a word in it: it plays as a click or half a breath. 0 turns it off.",
      )}
      <label
        className="flex items-center gap-2 text-label text-studio-300"
        title="Cutting passes on the video mute only your microphone there. The gameplay and its sound play on and the length stays. A short's take is still cut."
      >
        <input type="checkbox" checked={muteOnly} onChange={(e) => {
          setMuteOnly(e.target.checked);
          changeMuteOnly(e.target.checked);
        }} />
        Mute me instead of cut
      </label>
      {individualSounds.length > 1 && (
        <label
          className="flex items-center gap-2 text-label text-studio-300"
          title="For gameplay: with Two sources, the second (the game sound) keeps a pause only where the game speaks or action happens (key and mouse bursts, loud game moments). Dead time is cut when 4 s or longer. Off: any game sound keeps the pause."
        >
          <input type="checkbox" checked={keepGame} onChange={(e) => {
            setKeepGame(e.target.checked);
            changeKeepGameMoments(e.target.checked);
          }} />
          Keep game moments
        </label>
      )}
      {individualSounds.length > 1 && keepGame && !twoSources && (
        <p className="text-meta text-studio-400">Choose Two sources, with the game sound second, to use it.</p>
      )}
      {individualSounds.length > 1 && keepGame && slider(
        "Action sensitivity",
        actionLevel,
        `${Math.round(actionLevel * 100)}%`,
        0,
        1,
        0.05,
        (level) => {
          setActionLevel(level);
          changeActionSensitivity(level);
        },
        "Higher keeps more: smaller input bursts and softer game spikes count as action. Lower cuts more of the quiet play.",
      )}
      {!transcriptAssisted && thresholds.length > 0 && (
        <div className="text-meta text-studio-400 space-y-0.5">
          {thresholds.map((level) => (
            <p key={level.trackId}>
              {sounds.find((sound) => sound.key === level.trackId)?.label ?? level.trackId}: measured cutoff{" "}
              {level.thresholdDb.toFixed(1)} dB
            </p>
          ))}
        </div>
      )}
      <PresetMarks part="cleanup" />
    </div>
  );

  const found = silenceAnalysis !== null;
  const showSources = !!sourcesRow && (!found || sourcesOpen);
  const soundLabel = sounds.find((sound) => sound.key === audioTrackId)?.label ?? "No sound";
  const summary = [
    twoSources ? `${soundLabel} + ${sounds.find((sound) => sound.key === secondAudioTrackId)?.label ?? "?"}` : soundLabel,
    preset === "custom" ? "Custom" : presets[preset].label,
    `${(config.minDurationMs / 1000).toFixed(2)} s or longer`,
  ].join(" · ");

  /** Selects (or clears) every row from the anchor to `index`, as the anchor now is. */
  const selectRange = (index: number) => {
    const from = Math.min(anchor ?? index, index);
    const to = Math.max(anchor ?? index, index);
    const value = activeSilenceBlocks[anchor ?? index]?.selected ?? true;
    const store = useJumpCutStore.getState();
    for (const block of activeSilenceBlocks.slice(from, to + 1)) store.select(activePass, block.id, value);
  };
  const moveTo = (index: number) => {
    const block = activeSilenceBlocks[index];
    if (!block) return;
    setCursor(index);
    seekPlayback(block.startUs);
    listRef.current?.querySelectorAll<HTMLElement>("[role=option]")[index]?.scrollIntoView({ block: "nearest" });
  };
  const onListKey = (event: React.KeyboardEvent) => {
    const at = Math.min(cursor, activeSilenceBlocks.length - 1);
    const block = activeSilenceBlocks[at];
    if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      moveTo(Math.max(0, Math.min(activeSilenceBlocks.length - 1, at + (event.key === "ArrowDown" ? 1 : -1))));
    } else if (event.key === " " && block) {
      useJumpCutStore.getState().select(activePass, block.id);
      setAnchor(at);
    } else if (event.key === "Enter" && block) {
      audition(block.startUs);
    } else return;
    event.preventDefault();
    event.stopPropagation();
  };

  return (
    <div className="h-full flex flex-col min-h-0 bg-studio-900/95 select-none">
      <div className="shrink-0 p-2 space-y-2 border-b border-studio-800">
        <div className="flex items-center gap-1.5">
          <Segmented<"silence" | "nonSpeech">
            label="Cleanup pass"
            size="sm"
            className="flex-1 [&>button]:flex-1"
            value={activePass}
            onChange={setActivePass}
            options={[
              { value: "silence", label: "Silence", title: "Remove silence: very quiet parts of the sound" },
              { value: "nonSpeech", label: "Gaps", title: "Gaps without words, from the transcript" },
            ]}
          />
          <Popover
            label="Jump cut settings"
            trigger={({ open, toggle, ref }) => (
              <IconButton
                ref={ref}
                icon={SlidersHorizontal}
                size="sm"
                label="More settings and help"
                aria-expanded={open}
                className={cn(open && "bg-studio-800")}
                onClick={toggle}
              />
            )}
          >
            {settings}
          </Popover>
          <Button
            variant={found ? "secondary" : "primary"}
            size="sm"
            icon={isDetecting ? Loader2 : Search}
            className={cn(isDetecting && "[&>svg]:animate-spin")}
            onClick={() => void handleRunDetection()}
            disabled={isDetecting || isApplying || !openedProject || !audioTrackId}
            title={passHelp}
          >
            {isDetecting ? "Finding…" : found ? "Again" : "Find"}
          </Button>
        </div>
        <div className="flex items-center gap-1.5">
          <Segmented<Preset | "custom">
            label="How much to cut"
            size="sm"
            className="w-full [&>button]:flex-1"
            value={preset}
            onChange={(next) => next !== "custom" && choosePreset(next)}
            options={(Object.keys(presets) as Preset[]).map((key) => ({
              value: key,
              label: presets[key].label,
              title: presets[key].hint,
            }))}
          />
        </div>
        {showSources && sourcesRow}
        {found && sourcesRow && !sourcesOpen ? (
          <button
            type="button"
            onClick={() => setSourcesOpen(true)}
            className="block w-full truncate text-left text-meta text-studio-400 hover:text-studio-100"
            title="Change the sound to listen to"
          >
            {summary}
          </button>
        ) : (
          <p className="text-meta text-studio-500">
            Mute{" "}
            <button type="button" className="text-studio-300 underline-offset-2 hover:underline" onClick={() => requestPanel("noises")}>
              mouth noises
            </button>{" "}
            first; fillers and retakes are in{" "}
            <button type="button" className="text-studio-300 underline-offset-2 hover:underline" onClick={() => requestPanel("transcript")}>
              Transcript
            </button>
            .
          </p>
        )}
      </div>

      <div className="flex-1 min-h-0 overflow-y-auto p-2 space-y-2">
        {notice && <p role="status" className="text-label text-studio-400">{notice}</p>}
        {error && (
          <div role="alert" className="px-3 py-2 rounded-control bg-danger/10 border border-danger/30 flex items-start gap-2 text-label text-danger-fg">
            <AlertCircle className="w-4 h-4 shrink-0 mt-0.5" />
            <span>{error}</span>
          </div>
        )}
        {diagnostics.length > 0 && !error && (
          <div className="px-3 py-2 rounded-control bg-suggest/10 border border-suggest/30 text-label text-suggest-fg space-y-1">
            {diagnostics.map((item) => (
              <p key={item}>{item}</p>
            ))}
          </div>
        )}
        {activeSilenceBlocks.length > 0 && (
          <ul
            ref={listRef}
            role="listbox"
            aria-multiselectable
            aria-label={transcriptAssisted ? "Gaps found" : "Quiet parts found"}
            tabIndex={0}
            onKeyDown={onListKey}
            className="outline-none"
          >
            {activeSilenceBlocks.map((block, index) => (
              <li
                key={block.id}
                role="option"
                aria-selected={block.selected}
                onClick={(event) => {
                  if (event.shiftKey) selectRange(index);
                  else setAnchor(index);
                  setCursor(index);
                  seekPlayback(block.startUs);
                  // The dock takes focus on a click; the list keeps it for its keys.
                  window.setTimeout(() => listRef.current?.focus({ preventScroll: true }));
                }}
                className={cn(
                  "group flex items-center gap-2 rounded-control px-2 h-8 cursor-pointer transition-colors",
                  index === cursor && "ring-1 ring-inset ring-accent/50",
                  playingId === block.id ? "bg-accent/10" : block.selected ? "hover:bg-studio-850" : "text-studio-500 hover:bg-studio-850",
                )}
              >
                <input
                  type="checkbox"
                  tabIndex={-1}
                  checked={block.selected}
                  onClick={(e) => {
                    e.stopPropagation();
                    if (e.shiftKey) {
                      e.preventDefault();
                      selectRange(index);
                    } else setAnchor(index);
                    setCursor(index);
                  }}
                  onChange={() => useJumpCutStore.getState().select(activePass, block.id)}
                  aria-label={`Cut the pause at ${formatTime(block.startUs)}`}
                  className="w-4 h-4 cursor-pointer"
                />
                <span className="flex-1 font-mono text-label tabular-nums text-studio-200">{formatTime(block.startUs)}</span>
                <span className="font-mono text-meta tabular-nums text-studio-400">{(block.durationMs / 1000).toFixed(1)}s</span>
                <IconButton
                  icon={Play}
                  size="sm"
                  tabIndex={-1}
                  label="Listen: play from just before the pause"
                  className="opacity-60 group-hover:opacity-100"
                  onClick={(e) => {
                    e.stopPropagation();
                    audition(block.startUs);
                  }}
                />
              </li>
            ))}
          </ul>
        )}
        {activeSilenceBlocks.length === 0 && !isDetecting && !error && (
          <p className="text-label text-studio-500">
            {found ? "Nothing found with these settings." : "Find shows the pauses to cut. Nothing is cut until you apply."}
          </p>
        )}
      </div>

      <div className="shrink-0 px-2 py-1.5 border-t border-studio-800 flex items-center gap-2">
        {activeSilenceBlocks.length > 0 ? (
          <>
            <input
              type="checkbox"
              checked={allSelected}
              ref={(box) => {
                if (box) box.indeterminate = selectedCount > 0 && !allSelected;
              }}
              onChange={() => selectAll(!allSelected)}
              aria-label={allSelected ? "Select none" : "Select all"}
              title={allSelected ? "Select none" : "Select all"}
              className="w-4 h-4 cursor-pointer"
            />
            <span className="flex-1 min-w-0 truncate text-meta text-suggest-fg" title="Up and down move, Space selects, Enter plays, Shift-click selects a range">
              {selectedCount} of {activeSilenceBlocks.length} · {(totalTrimDurationMs / 1000).toFixed(1)} s shorter
            </span>
          </>
        ) : (
          <span className="flex-1 text-meta text-studio-500">Undo brings everything back.</span>
        )}
        <Button
          variant="primary"
          size="sm"
          icon={Scissors}
          disabled={isDetecting || isApplying || selectedCount === 0 || !openedProject || !silenceAnalysis}
          onClick={apply}
        >
          Apply {selectedCount} cut{selectedCount === 1 ? "" : "s"}
        </Button>
      </div>
    </div>
  );
};
