import React from "react";
import { AlertCircle, Loader2, Play, Search, Volume2, VolumeX } from "lucide-react";
import { useProjectStore } from "../../stores/projectStore";
import { noiseId, useNoiseStore, type NoiseFilter } from "../../stores/noiseStore";
import { useJumpCutStore } from "../../stores/jumpCutStore";
import { api } from "../../lib/ipc";
import { seekPlayback, togglePlayback } from "../../lib/playbackControl";
import { soundSources } from "../../lib/sequence";
import type { FoundNoise, NoiseKind } from "../../lib/types";
import {
  BottomBar,
  Button,
  EmptyState,
  Help,
  IconButton,
  List,
  Panel,
  Row,
  RowTime,
  Segmented,
  SettingsPopover,
  SliderField,
  Summary,
  TopBar,
  cn,
  useListKeysFor,
} from "../ui";
import { requestPanel } from "../layout/dockLayout";
import { saveCleanupSoon, useCleanupFromProject } from "../../lib/cleanupSettings";
import { formatTime } from "../../lib/format";
import { errorMessage } from "../../lib/format";

const KIND_LABELS: Record<NoiseKind, string> = { click: "Click", knock: "Pop", mouth: "Mouth noise", breath: "Breath" };

const kindLabel = (noise: FoundNoise) => (noise.kind ? KIND_LABELS[noise.kind] : "Muted moment");

const isFound = (n: FoundNoise) => !n.muted && n.kind !== null && !n.nearSpeech;
const isNear = (n: FoundNoise) => !n.muted && n.kind !== null && n.nearSpeech;
const FILTERS: Record<NoiseFilter, (n: FoundNoise) => boolean> = {
  found: isFound,
  near: isNear,
  muted: (n) => n.muted,
  all: () => true,
};

/// Mouth noises: clicks, lip smacks, pops and breaths found in a sound's own audio (word timings
/// miss them), reviewed and muted in place. Muted, they are silence to the jump cuts after. A
/// dock panel, so the preview and the timeline stay usable while reviewing; the last scan is kept
/// with the project, so what an agent found and muted shows here too.
export const NoisesPanel: React.FC = () => {
  const openedProject = useProjectStore((s) => s.openedProject);
  const applyOpenedProject = useProjectStore((s) => s.applyOpenedProject);
  const { sensitivity, paddingMs, key, scan, selected, filter, busy, error, notice } = useNoiseStore();
  // The sensitivity starts from the project's (its preset's unless changed there).
  useCleanupFromProject(openedProject);
  const [applying, setApplying] = React.useState(false);

  const sounds = soundSources(openedProject).filter((sound) => sound.placed);
  const soundKey = key && sounds.some((sound) => sound.key === key) ? key : (sounds.find((s) => s.speech) ?? sounds[0])?.key;
  const handle = openedProject?.projectHandle;
  const revision = openedProject?.revision;

  // The kept scan, where the timeline plays it now: read again whenever the project changes.
  React.useEffect(() => {
    if (!handle || !soundKey) return;
    let stale = false;
    api
      .noiseReview(handle, soundKey)
      .then((next) => {
        if (!stale) useNoiseStore.getState().reviewed(next);
      })
      .catch((err) => {
        if (!stale) useNoiseStore.setState({ error: errorMessage(err, "Finding noises failed.") });
      });
    return () => {
      stale = true;
    };
  }, [handle, soundKey, revision]);

  const noises = scan && scan.key === soundKey ? scan.noises : [];
  const shown = noises.filter(FILTERS[filter]);
  const counts = {
    found: noises.filter(isFound).length,
    near: noises.filter(isNear).length,
    muted: noises.filter((n) => n.muted).length,
  };
  const chosen = noises.filter((noise) => selected[noiseId(noise)] && !noise.muted && noise.kind !== null);
  const choosable = shown.filter((n) => !n.muted && n.kind !== null);
  const allShownChosen = choosable.length > 0 && choosable.every((n) => selected[noiseId(n)]);
  const mutedMs = noises
    .filter((n) => n.muted)
    .reduce((sum, n) => sum + n.parts.reduce((s, p) => s + (p.endUs - p.startUs), 0), 0) / 1000;

  // Only the place under the playhead re-renders the list as it plays.
  const playingId = useProjectStore((s) => {
    const at = s.currentTimeUs;
    const hit = noises.find((n) => n.startUs <= at && at < n.endUs);
    return hit ? noiseId(hit) : null;
  });

  const find = async () => {
    if (!openedProject || !soundKey) return;
    const store = useNoiseStore.getState();
    const generation = store.begin();
    try {
      store.finish(generation, await api.detectMouthNoises(openedProject.projectHandle, soundKey, sensitivity, paddingMs));
    } catch (err) {
      store.fail(generation, errorMessage(err, "Finding noises failed."));
    }
  };

  const setMuted = async (list: FoundNoise[], muted: boolean) => {
    const project = useProjectStore.getState().openedProject;
    if (!project || !soundKey || list.length === 0 || applying) return;
    setApplying(true);
    try {
      const next = await api.projectNoiseMutes(
        project.projectHandle,
        project.revision,
        soundKey,
        list.flatMap((noise) => noise.parts),
        !muted,
      );
      applyOpenedProject(next);
      const count = `${list.length} place${list.length === 1 ? "" : "s"}`;
      useNoiseStore.getState().say(muted ? `Muted ${count}. Remove silence next: muted noises count as silence.` : `Unmuted ${count}.`);
    } catch (err) {
      useNoiseStore.setState({ error: errorMessage(err, "Finding noises failed.") });
    } finally {
      setApplying(false);
    }
  };

  /** Plays from a moment before the noise, so you hear it in its place. */
  const audition = (noise: FoundNoise) => {
    seekPlayback(Math.max(0, noise.startUs - 700_000));
    if (!useProjectStore.getState().isPlaying) window.setTimeout(() => togglePlayback(), 60);
  };

  const kinds: Record<NoiseKind, string> = { click: "text-danger-fg", knock: "text-danger-fg", mouth: "text-danger-fg", breath: "text-caption" };
  const keys = useListKeysFor(shown, {
    onMove: (noise) => seekPlayback(noise.startUs),
    onSelect: (noise) => !noise.muted && noise.kind !== null && useNoiseStore.getState().toggle(noiseId(noise)),
    onPlay: audition,
    onRemove: (noise) => void setMuted([noise], !noise.muted),
  });
  const lastScan = scan?.config
    ? `Last scan at ${Math.round(scan.config.sensitivity * 100)}% sensitivity, ${scan.config.paddingMs} ms room${
        scan.guarded ? "; the transcript's words are never muted" : ""
      }. Noises close together are one place.`
    : undefined;

  if (!openedProject) return <EmptyState>Open a project to find mouth noises.</EmptyState>;

  return (
    <Panel
      className="select-none"
      top={
        <TopBar
          title="Mouth noises"
          lead={
            sounds.length > 1 && (
              <select
                aria-label="Sound to find noises in"
                value={soundKey ?? ""}
                onChange={(e) => useNoiseStore.getState().chooseSound(e.target.value)}
                className="ui-field h-8 min-w-0 max-w-40 truncate"
              >
                {sounds.map((sound) => (
                  <option key={sound.key} value={sound.key}>
                    {sound.label}
                  </option>
                ))}
              </select>
            )
          }
          actions={
            <>
              <SettingsPopover label="Settings: sensitivity and room">
                <SliderField
                  label="Sensitivity"
                  value={Math.round(sensitivity * 100)}
                  min={0}
                  max={100}
                  step={5}
                  unit="%"
                  help="Higher also finds fainter noises; listen before muting them."
                  onChange={(value) => {
                    useNoiseStore.getState().configure({ sensitivity: value / 100 });
                    saveCleanupSoon();
                  }}
                />
                <SliderField
                  label="Room"
                  value={paddingMs}
                  min={0}
                  max={100}
                  step={5}
                  unit="ms"
                  help="Each noise is muted from where it rises out of the room to where it fades, plus this. Never into a word."
                  onChange={(value) => useNoiseStore.getState().configure({ paddingMs: value })}
                />
                <p className="text-meta text-studio-500">Settings apply to the next Find.</p>
              </SettingsPopover>
              <Button
                variant={noises.length > 0 ? "secondary" : "primary"}
                size="sm"
                icon={busy ? Loader2 : Search}
                className={cn(busy && "[&>svg]:animate-spin")}
                onClick={() => void find()}
                disabled={busy || applying || !soundKey}
                title="Listen to the whole sound for clicks, lip smacks, pops and breaths"
              >
                {busy ? "Listening…" : scan?.config ? "Again" : "Find"}
              </Button>
            </>
          }
        >
          {noises.length > 0 && (
            <Segmented<NoiseFilter>
              label="Places shown"
              size="sm"
              className="w-full [&>button]:flex-1"
              value={filter}
              onChange={(next) => useNoiseStore.getState().setFilter(next)}
              options={[
                { value: "found", label: `Clear ${counts.found}`, title: "Clear of words: chosen to mute" },
                { value: "near", label: `Near words ${counts.near}`, title: "Right next to speech: may be part of a word, listen first" },
                { value: "muted", label: `Muted ${counts.muted}`, title: `Muted now (${(mutedMs / 1000).toFixed(1)} s in all)` },
                { value: "all", label: "All" },
              ]}
            />
          )}
          {scan?.config && !scan.guarded && (
            <p className="text-meta text-suggest-fg">This sound had no transcript then, so nothing guarded the words. Transcribe it and find again.</p>
          )}
        </TopBar>
      }
      bottom={
        noises.length > 0 && (
          <BottomBar>
            {filter === "muted" ? (
              <Button variant="ghost" size="sm" disabled={applying || shown.length === 0} onClick={() => void setMuted(shown, false)}>
                Unmute all {shown.length}
              </Button>
            ) : (
              <input
                type="checkbox"
                checked={allShownChosen}
                disabled={choosable.length === 0}
                onChange={() => useNoiseStore.getState().selectAll(choosable.map(noiseId), !allShownChosen)}
                aria-label={allShownChosen ? "Choose none" : "Choose all"}
                title={allShownChosen ? "Choose none" : "Choose all"}
                className="w-4 h-4 cursor-pointer"
              />
            )}
            <Summary className="flex-1" title={lastScan}>
              {chosen.length} chosen · {(mutedMs / 1000).toFixed(1)} s muted
            </Summary>
            <Button variant="primary" size="sm" icon={VolumeX} disabled={busy || applying || chosen.length === 0} onClick={() => void setMuted(chosen, true)}>
              Mute {chosen.length}
            </Button>
          </BottomBar>
        )
      }
    >
      {notice && (
        <div role="status" className="m-2 flex items-center justify-between gap-2 rounded-control bg-studio-850 px-3 py-2">
          <span className="text-meta text-studio-300">{notice}</span>
          <Button
            size="sm"
            variant="ghost"
            onClick={() => {
              useJumpCutStore.getState().setActivePass("silence");
              requestPanel("jumpCuts");
            }}
          >
            Jump cuts
          </Button>
        </div>
      )}
      {error && (
        <div role="alert" className="m-2 px-3 py-2 rounded-control bg-danger/10 border border-danger/30 flex items-start gap-2 text-label text-danger-fg">
          <AlertCircle className="w-4 h-4 shrink-0 mt-0.5" />
          <span className="flex-1">{error}</span>
          <button type="button" className="text-meta underline" onClick={() => useNoiseStore.setState({ error: null })}>
            Dismiss
          </button>
        </div>
      )}
      {scan && scan.diagnostics.length > 0 && !error && (
        <div className="m-2 px-3 py-2 rounded-control bg-suggest/10 border border-suggest/30 text-meta text-suggest-fg space-y-1">
          {scan.diagnostics.map((item) => (
            <p key={item}>{item}</p>
          ))}
        </div>
      )}
      {!scan?.config && noises.length === 0 && !busy && (
        <EmptyState>
          Clicks, smacks and breaths, muted in place.
          <Help>
            Found in the sound itself, even where a word's timing covers them, and muted in place: timing and every other track stay. Transcribe first: the transcript's words are never muted.
          </Help>
        </EmptyState>
      )}
      {scan?.config && noises.length === 0 && !busy && <EmptyState>No noises found at this sensitivity.</EmptyState>}
      {noises.length > 0 && shown.length === 0 && (
        <EmptyState>{filter === "muted" ? "Nothing is muted." : filter === "near" ? "None right next to words." : "Nothing left here."}</EmptyState>
      )}
      {shown.length > 0 && (
        <List label="Mouth noises" keys={keys} multiselect hint="Up and down move, Space chooses, Enter listens, Delete mutes or unmutes">
          {shown.map((noise, index) => {
            const id = noiseId(noise);
            const on = !!selected[id] && !noise.muted;
            const ms = Math.round((noise.sourceEndUs - noise.sourceStartUs) / 1000);
            return (
              <Row
                key={id}
                {...keys.rowProps(index)}
                chosen={on}
                selected={playingId === id}
                dim={noise.muted}
                onClick={() => seekPlayback(noise.startUs)}
                title={noise.nearSpeech && !noise.muted ? "Right next to speech: it may be part of a word. Listen first." : undefined}
                lead={
                  <>
                    <input
                      type="checkbox"
                      tabIndex={-1}
                      checked={on}
                      disabled={noise.muted || noise.kind === null}
                      onClick={(e) => e.stopPropagation()}
                      onChange={() => useNoiseStore.getState().toggle(id)}
                      aria-label={`Choose the ${kindLabel(noise).toLowerCase()} at ${formatTime(noise.startUs, 2)}`}
                      className="w-4 h-4 cursor-pointer shrink-0"
                    />
                    <RowTime>{formatTime(noise.startUs, 2)}</RowTime>
                  </>
                }
                value={`${ms} ms`}
                actions={
                  <span className="flex" onClick={(e) => e.stopPropagation()}>
                    <IconButton icon={Play} size="sm" tabIndex={-1} label="Listen: play from just before it" onClick={() => audition(noise)} />
                    {noise.muted ? (
                      <IconButton icon={Volume2} size="sm" tabIndex={-1} label="Unmute it" disabled={applying} onClick={() => void setMuted([noise], false)} />
                    ) : (
                      <IconButton icon={VolumeX} size="sm" tabIndex={-1} label="Mute it" disabled={applying} onClick={() => void setMuted([noise], true)} />
                    )}
                  </span>
                }
              >
                <span className={cn(noise.muted ? "text-studio-500" : noise.kind ? kinds[noise.kind] : "text-studio-300")}>{kindLabel(noise)}</span>
                {noise.count > 1 && <span className="text-studio-500"> ×{noise.count}</span>}
                {noise.nearSpeech && !noise.muted && <span className="text-suggest-fg"> · near words</span>}
              </Row>
            );
          })}
        </List>
      )}
    </Panel>
  );
};
