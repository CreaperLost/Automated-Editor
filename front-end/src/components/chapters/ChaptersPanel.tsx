import React, { useEffect, useState } from "react";
import { Check, ClipboardCopy, Loader2, Plus, Sparkles, Trash2 } from "lucide-react";
import { useProjectStore } from "../../stores/projectStore";
import { api } from "../../lib/ipc";
import { clipAt, clipSourceAt, soundSources } from "../../lib/sequence";
import type { Chapter, Marker, OpenedProject } from "../../lib/types";
import { errorMessage } from "../../lib/format";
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
  Summary,
  Tabs,
  TopBar,
  cn,
  useListKeysFor,
} from "../ui";
import { requestPanel } from "../layout/dockLayout";
import { PartsList } from "./PartsList";

/** YouTube's rules for description chapters. */
const YOUTUBE_MIN_CHAPTERS = 3;
const YOUTUBE_MIN_LENGTH_US = 10_000_000;

export function formatChapterTime(us: number): string {
  const total = Math.floor(us / 1_000_000);
  const h = Math.floor(total / 3600);
  const m = Math.floor(total / 60) % 60;
  const s = total % 60;
  return h > 0 ? `${h}:${String(m).padStart(2, "0")}:${String(s).padStart(2, "0")}` : `${m}:${String(s).padStart(2, "0")}`;
}

/** Kept chapters in playback order, the first moved to 0:00 like the exported file. */
export function placedChapters(chapters: Chapter[]): { chapter: Chapter; atUs: number }[] {
  const placed = chapters
    .filter((c): c is Chapter & { editedUs: number } => c.editedUs !== null && c.editedUs !== undefined)
    .sort((a, b) => a.editedUs - b.editedUs)
    .filter((c, i, all) => i === 0 || c.editedUs !== all[i - 1].editedUs)
    .map((chapter) => ({ chapter, atUs: chapter.editedUs }));
  if (placed.length > 0) placed[0].atUs = 0;
  return placed;
}

function youtubeProblems(placed: { atUs: number }[], durationUs: number): string[] {
  const problems: string[] = [];
  if (placed.length < YOUTUBE_MIN_CHAPTERS) problems.push(`YouTube needs at least ${YOUTUBE_MIN_CHAPTERS} chapters.`);
  const short = placed.filter((c, i) => (placed[i + 1]?.atUs ?? durationUs) - c.atUs < YOUTUBE_MIN_LENGTH_US).length;
  if (short > 0) problems.push(`${short} chapter${short === 1 ? " is" : "s are"} shorter than 10 seconds.`);
  return problems;
}

/// Chapter markers: find them with AI from the transcript, add, rename, delete, and copy a
/// YouTube description list. Export writes them into the MP4.
export const ChaptersPanel: React.FC = () => {
  const openedProject = useProjectStore((s) => s.openedProject);
  const applyOpenedProject = useProjectStore((s) => s.applyOpenedProject);
  const applyPlaybackStatus = useProjectStore((s) => s.applyPlaybackStatus);
  const durationUs = useProjectStore((s) => s.durationUs);
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState<string>();
  const [copied, setCopied] = useState(false);
  const [titles, setTitles] = useState<Record<string, string>>({});
  const [chosenPage, setPage] = useState<"chapters" | "parts" | "markers">("chapters");

  const chapters = openedProject?.chapters ?? [];
  // Unfinished titles survive unrelated revisions (GAP-036): a draft goes when another project
  // opens, when its chapter goes, or once the saved title is the draft.
  useEffect(() => setTitles({}), [openedProject?.projectHandle]);
  useEffect(() => {
    setTitles((drafts) => {
      const kept = Object.fromEntries(
        Object.entries(drafts).filter(([id, title]) => {
          const chapter = chapters.find((c) => c.id === id);
          return chapter !== undefined && chapter.title !== title.trim();
        }),
      );
      return Object.keys(kept).length === Object.keys(drafts).length ? drafts : kept;
    });
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [JSON.stringify(chapters)]);

  // The speech on the timeline the AI reads.
  const speechKey = soundSources(openedProject).find((sound) => sound.placed)?.key;

  const run = async (label: string, work: (project: OpenedProject) => Promise<OpenedProject>) => {
    const project = useProjectStore.getState().openedProject;
    if (!project || busy) return;
    setBusy(label);
    setError(undefined);
    try {
      applyOpenedProject(await work(project));
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setBusy(null);
    }
  };

  const save = (next: Chapter[]) =>
    run("Saving", (project) => api.projectChaptersSet(project.projectHandle, project.revision, next));

  const seek = (us: number) => {
    if (!openedProject) return;
    void api.playbackSeek(openedProject.projectHandle, us).then(applyPlaybackStatus).catch(() => undefined);
  };

  const addAtPlayhead = () => {
    if (!openedProject) return;
    const currentTimeUs = useProjectStore.getState().currentTimeUs;
    // Anchored to what plays there: the top picture, else any clip.
    const tracks = [...openedProject.sequence.tracks.filter((t) => t.kind === "video")].reverse().concat(
      openedProject.sequence.tracks.filter((t) => t.kind === "audio"),
    );
    const clip = tracks.map((t) => clipAt(t, currentTimeUs)).find((c) => c !== undefined);
    if (!clip) {
      setError("Move the playhead onto a clip to add a chapter there.");
      return;
    }
    const sourceUs = Math.round(clipSourceAt(clip, currentTimeUs));
    const id = `ch-${sourceUs}-${Date.now().toString(36)}`;
    void save([...chapters, { id, sourceUs, title: "New chapter", media: clip.asset }]);
  };

  const commitTitle = (chapter: Chapter) => {
    const title = (titles[chapter.id] ?? chapter.title).trim();
    if (!title || title === chapter.title) {
      setTitles(({ [chapter.id]: _, ...rest }) => rest);
      return;
    }
    void save(chapters.map((c) => (c.id === chapter.id ? { ...c, title } : c)));
  };

  const placed = placedChapters(chapters);
  const cut = chapters.filter((c) => c.editedUs === null || c.editedUs === undefined);
  const list = placed.map((p) => p.chapter.id);
  const youtube = placed.map((p) => `${formatChapterTime(p.atUs)} ${p.chapter.title}`).join("\n");
  const problems = youtubeProblems(placed, durationUs);

  const copy = async () => {
    try {
      await navigator.clipboard.writeText(youtube);
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1500);
    } catch {
      setError("Could not copy to the clipboard.");
    }
  };

  const rows = [...list.map((id) => placed.find((p) => p.chapter.id === id)!), ...cut.map((chapter) => ({ chapter, atUs: null as number | null }))];
  const keys = useListKeysFor(rows, {
    onMove: ({ chapter }) => chapter.editedUs != null && seek(chapter.editedUs),
    onPlay: ({ chapter }) => chapter.editedUs != null && seek(chapter.editedUs),
    onRemove: ({ chapter }) => !busy && void save(chapters.filter((c) => c.id !== chapter.id)),
  });
  const markers = openedProject?.markers ?? [];
  const parts = openedProject?.parts ?? [];
  // Parts show for a preset that places something for them (GTA 6: its myths).
  const hasParts = parts.length > 0 || (openedProject?.partKinds ?? []).length > 0;
  const page = (chosenPage === "markers" && markers.length > 0) || (chosenPage === "parts" && hasParts) ? chosenPage : "chapters";

  if (!openedProject) return null;

  const findWithAi = () =>
    speechKey && void run("Finding chapters", (project) => api.projectChaptersGenerate(project.projectHandle, speechKey));
  const total = Math.max(durationUs, 1);

  return (
    <Panel
      className="select-none"
      top={
        <TopBar
          title="Chapters"
          actions={
            <>
              <Button size="sm" variant="secondary" icon={Plus} disabled={!!busy} onClick={addAtPlayhead} title="Add a chapter where the playhead is">
                Add
              </Button>
              {chapters.length > 0 && (
                <IconButton
                  icon={busy === "Finding chapters" ? Loader2 : Sparkles}
                  size="sm"
                  label="Find again with AI: the AI provider from Transcription and AI settings splits the transcript into chapters. Replaces these (undoable)."
                  disabled={!!busy || !speechKey}
                  className={cn(busy === "Finding chapters" && "[&>svg]:animate-spin")}
                  onClick={findWithAi}
                />
              )}
            </>
          }
        >
          {(markers.length > 0 || hasParts) && (
            <Tabs<"chapters" | "parts" | "markers">
              label="Chapters, parts or markers"
              size="sm"
              value={page}
              onChange={setPage}
              items={[
                { value: "chapters", label: `Chapters ${placed.length}` },
                ...(hasParts ? [{ value: "parts" as const, label: `Parts ${parts.length}` }] : []),
                ...(markers.length > 0 ? [{ value: "markers" as const, label: `Markers ${markers.length}` }] : []),
              ]}
            />
          )}
          {page === "chapters" && placed.length > 1 && (
            <div className="flex h-1.5 gap-0.5 overflow-hidden rounded-full" aria-hidden>
              {placed.map((p, i) => (
                <i key={p.chapter.id} className="bg-video/80" style={{ flex: Math.max(1, (placed[i + 1]?.atUs ?? total) - p.atUs) }} />
              ))}
            </div>
          )}
        </TopBar>
      }
      bottom={
        page === "chapters" &&
        placed.length > 0 && (
          <BottomBar>
            <Summary className="flex-1" title={problems.join(" ")}>
              {problems.length > 0 ? problems[0] : `${placed.length} chapters, written into the MP4`}
            </Summary>
            <Button
              size="sm"
              variant="primary"
              icon={copied ? Check : ClipboardCopy}
              onClick={() => void copy()}
              title="Copy the chapters as a YouTube description list (0:00 Title, one per line)"
            >
              {copied ? "Copied" : "Copy for YouTube"}
            </Button>
          </BottomBar>
        )
      }
    >
      {error && (
        <p role="alert" className="m-2 text-meta text-danger-fg bg-danger/10 border border-danger/30 rounded-control p-2">
          {error}
        </p>
      )}
      {page === "parts" ? (
        <PartsList seek={seek} />
      ) : page === "markers" ? (
        <MarkerNotes markers={markers} busy={!!busy} run={run} seek={seek} />
      ) : chapters.length === 0 ? (
        speechKey ? (
          <EmptyState
            action={{ label: busy === "Finding chapters" ? "Finding…" : "Find with AI", icon: Sparkles, disabled: !!busy, onClick: findWithAi }}
          >
            No chapters yet.
            <Help>Chapters are written into exported MP4 files, and you can copy them as a YouTube description list.</Help>
          </EmptyState>
        ) : (
          <EmptyState action={{ label: "Transcript", onClick: () => requestPanel("transcript") }}>
            Finding chapters needs speech on the timeline, transcribed.
          </EmptyState>
        )
      ) : (
        <List label="Chapters" keys={keys} hint="Up and down move and seek, Enter jumps, Delete removes; click a title to rename">
          {rows.map(({ chapter, atUs }, index) => (
            <Row
              key={chapter.id}
              {...keys.rowProps(index)}
              dim={atUs === null}
              title={atUs === null ? "This moment was cut; the chapter is left out" : undefined}
              onClick={() => chapter.editedUs != null && seek(chapter.editedUs)}
              lead={
                <RowTime className={atUs === null ? "text-studio-600 line-through" : "text-accent-fg"}>
                  {atUs === null ? "cut" : formatChapterTime(atUs)}
                </RowTime>
              }
              value={atUs === null ? undefined : formatChapterTime((placed[index + 1]?.atUs ?? durationUs) - atUs)}
              actions={
                <IconButton
                  icon={Trash2}
                  size="sm"
                  tabIndex={-1}
                  label={`Delete chapter ${chapter.title}`}
                  disabled={!!busy}
                  onClick={(e) => {
                    e.stopPropagation();
                    void save(chapters.filter((c) => c.id !== chapter.id));
                  }}
                />
              }
            >
              <input
                aria-label="Chapter title"
                value={titles[chapter.id] ?? chapter.title}
                maxLength={100}
                disabled={!!busy}
                onClick={(e) => e.stopPropagation()}
                onChange={(e) => setTitles({ ...titles, [chapter.id]: e.target.value })}
                onBlur={() => commitTitle(chapter)}
                onKeyDown={(e) => {
                  e.stopPropagation();
                  if (e.key === "Enter") e.currentTarget.blur();
                  if (e.key === "Escape") setTitles(({ [chapter.id]: _, ...rest }) => rest);
                }}
                className={cn(
                  "w-full min-w-0 bg-transparent border border-transparent hover:border-studio-700 focus:border-accent-hover rounded-sm px-1 py-0.5 text-studio-100 outline-hidden",
                  atUs === null && "line-through text-studio-500",
                )}
              />
            </Row>
          ))}
        </List>
      )}
    </Panel>
  );
};

/// The timeline's markers (M on the timeline drops one), each with a note to say what to come
/// back for. Cut ones are listed last; they show again if the cut is undone.
const MarkerNotes: React.FC<{
  markers: Marker[];
  busy: boolean;
  run: (label: string, work: (project: OpenedProject) => Promise<OpenedProject>) => Promise<void>;
  seek: (us: number) => void;
}> = ({ markers, busy, run, seek }) => {
  const [notes, setNotes] = useState<Record<string, string>>({});
  if (markers.length === 0) return null;
  const save = (next: Marker[]) =>
    run("Saving markers", (project) => api.projectMarkersSet(project.projectHandle, project.revision, next));
  const commit = (marker: Marker) => {
    const note = (notes[marker.id] ?? marker.note ?? "").trim();
    setNotes(({ [marker.id]: _, ...rest }) => rest);
    if (note !== (marker.note ?? "")) void save(markers.map((m) => (m.id === marker.id ? { ...m, note } : m)));
  };
  const shown = [...markers].sort((a, b) => (a.editedUs ?? Infinity) - (b.editedUs ?? Infinity));
  return (
    <section className="p-2" aria-label="Markers">
      <ul className="space-y-0.5">
        {shown.map((marker) => {
          const at = marker.editedUs ?? null;
          return (
            <li key={marker.id} className="group flex items-center gap-1.5 rounded-control px-2 min-h-[32px] hover:bg-studio-850">
              <button
                type="button"
                disabled={at === null}
                onClick={() => at !== null && seek(at)}
                className={`w-12 shrink-0 text-left font-mono ${at === null ? "text-studio-600 line-through" : "text-studio-400 hover:text-accent-fg"}`}
                title={at === null ? "This moment was cut" : "Jump here"}
              >
                {at === null ? "cut" : formatChapterTime(at)}
              </button>
              <input
                aria-label="Marker note"
                placeholder="Note"
                value={notes[marker.id] ?? marker.note ?? ""}
                maxLength={100}
                disabled={busy}
                onChange={(e) => setNotes({ ...notes, [marker.id]: e.target.value })}
                onBlur={() => commit(marker)}
                onKeyDown={(e) => {
                  if (e.key === "Enter") e.currentTarget.blur();
                  if (e.key === "Escape") setNotes(({ [marker.id]: _, ...rest }) => rest);
                }}
                className="flex-1 min-w-0 bg-transparent border border-transparent hover:border-studio-700 focus:border-accent-hover rounded-sm px-1 py-0.5 text-studio-100 outline-hidden"
              />
              <button
                type="button"
                aria-label="Remove marker"
                disabled={busy}
                onClick={() => void save(markers.filter((m) => m.id !== marker.id))}
                className="p-1 rounded-sm text-studio-500 hover:text-danger-fg hover:bg-studio-700 disabled:opacity-40"
              >
                <Trash2 className="w-3.5 h-3.5" />
              </button>
            </li>
          );
        })}
      </ul>
    </section>
  );
};
