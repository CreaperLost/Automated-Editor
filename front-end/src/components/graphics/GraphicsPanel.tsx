import React, { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { Download, Image as ImageIcon, Loader2, Play, Plus, RotateCw, Sparkles, Tag, Trash2, X } from "lucide-react";
import { Badge, Button, IconButton, Notice, Segmented, cn } from "../ui";
import { useProjectStore } from "../../stores/projectStore";
import { api, isTauriEnvironment } from "../../lib/ipc";
import { frameThumb } from "../../lib/frameThumbs";
import { seekPlayback, togglePlayback } from "../../lib/playbackControl";
import type {
  GraphicCard,
  GraphicCreated,
  GraphicLibraryItem,
  GraphicListed,
  GraphicTemplate,
  GraphicsInstallProgress,
  GraphicsRuntimeStatus,
} from "../../lib/types";
import { formatSeconds, libraryChanged, splitTags, useGraphicsLibrary, useGraphicsUpdates, useStyles } from "./graphicsEvents";
import { formatTime } from "../../lib/format";
import { listenTo } from "../../lib/windowSync";
import { usePresets } from "../presets/usePresets";

const MB = 1024 * 1024;

/** Which graphics the page shows: what the project's preset uses, all of them, or the saved ones. */
type Showing = "preset" | "all" | "mine";

/// Motion graphics: the templates and library graphics as a grid of cards drawn in the project's
/// look (UI-12), the graphics in the project with how their renders are going, and the renderer
/// itself (downloaded on first use).
export const GraphicsPanel: React.FC<{ overlays?: boolean }> = ({ overlays = false }) => {
  const openedProject = useProjectStore((s) => s.openedProject);
  const applyOpenedProject = useProjectStore((s) => s.applyOpenedProject);
  const setSelectedClipIds = useProjectStore((s) => s.setSelectedClipIds);
  const [runtime, setRuntime] = useState<GraphicsRuntimeStatus>();
  const [install, setInstall] = useState<GraphicsInstallProgress | null>(null);
  const [templates, setTemplates] = useState<GraphicTemplate[]>([]);
  const [graphics, setGraphics] = useState<GraphicListed[]>([]);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string>();
  const [chosen, setChosen] = useState<Showing>();
  const [picked, setPicked] = useState<string>();
  const [search, setSearch] = useState("");
  const [tag, setTag] = useState<string>();
  const [allTags, setAllTags] = useState(false);
  const handle = openedProject?.projectHandle;
  const revision = openedProject?.revision;

  useEffect(() => {
    if (!isTauriEnvironment()) return;
    void api.graphicsRuntimeStatus().then(setRuntime).catch((e) => setError(String(e)));
    void api.graphicsTemplates().then(setTemplates).catch((e) => setError(String(e)));
  }, []);

  const refreshGraphics = useCallback(() => {
    if (!handle) {
      setGraphics([]);
      return;
    }
    void api
      .projectGraphicsList(handle)
      .then(setGraphics)
      .catch(() => undefined);
  }, [handle]);
  // The list follows the project (graphics added, renamed, removed) and the renders.
  useEffect(refreshGraphics, [refreshGraphics, revision]);
  useGraphicsUpdates(refreshGraphics);

  useEffect(() => {
    return listenTo<GraphicsInstallProgress>("graphics-runtime-progress", setInstall);
  }, []);

  const installRuntime = async () => {
    setError(undefined);
    setInstall({ step: "Starting", bytesDone: 0, bytesTotal: null });
    try {
      setRuntime(await api.graphicsRuntimeInstall());
    } catch (err) {
      setError(String(err));
    } finally {
      setInstall(null);
    }
  };
  const removeRuntime = async () => {
    setError(undefined);
    try {
      setRuntime(await api.graphicsRuntimeRemove());
    } catch (err) {
      setError(String(err));
    }
  };

  const library = useGraphicsLibrary();

  /** Adds a graphic at the playhead and opens its form in the Inspector. */
  const addWith = async (make: (handle: string, revision: number, atUs: number) => Promise<GraphicCreated>) => {
    const project = useProjectStore.getState().openedProject;
    if (!project || busy) return;
    setBusy(true);
    setError(undefined);
    try {
      const created = await make(project.projectHandle, project.revision, useProjectStore.getState().currentTimeUs);
      applyOpenedProject(created.project);
      setSelectedClipIds([created.clipId]);
    } catch (err) {
      setError(String(err));
    } finally {
      setBusy(false);
    }
  };
  const add = (template: GraphicTemplate) =>
    addWith((handle, revision, atUs) => api.projectGraphicCreate(handle, revision, template.name, atUs));
  const use = (item: GraphicLibraryItem) =>
    addWith((handle, revision, atUs) => api.projectGraphicFromLibrary(handle, revision, item.id, atUs));
  const removeFromLibrary = async (item: GraphicLibraryItem) => {
    if (!window.confirm(`Remove "${item.label}" from the library? Projects that use it keep their own copy.`)) return;
    try {
      await api.graphicsLibraryRemove(item.id);
      libraryChanged();
    } catch (err) {
      setError(String(err));
    }
  };

  const select = (graphic: GraphicListed) => {
    const first = graphic.clips[0];
    if (!first || !handle) return;
    setSelectedClipIds([first[0]]);
    void api
      .playbackSeek(handle, first[1])
      .then(useProjectStore.getState().applyPlaybackStatus)
      .catch(() => undefined);
  };

  /** Plays it from just before it starts, in the preview. */
  const play = (graphic: GraphicListed) => {
    const first = graphic.clips[0];
    if (!first) return;
    setSelectedClipIds([first[0]]);
    seekPlayback(Math.max(0, first[1] - 500_000));
    if (!useProjectStore.getState().isPlaying) window.setTimeout(() => togglePlayback(), 60);
  };

  const ready = runtime?.installed ?? false;
  // What the cards are drawn in; other edits leave them as they are.
  const styles = useStyles(handle, revision);
  const style = styles?.styles.find((s) => s.name === styles.projectStyle)?.style;
  const look = JSON.stringify([style, styles?.colorSet, openedProject?.layout?.aspectRatio]);
  const drawn = useDrawnCards(handle, look, library);
  const wanted = (texts: string[], tags: string[]) => {
    const text = [...texts, ...tags].join(" ").toLowerCase();
    return (!tag || tags.includes(tag)) && search.toLowerCase().split(/\s+/).every((word) => text.includes(word));
  };
  // What the project's preset uses (its kinds of graphic) opens the page; the rest is behind All
  // (KIT-14). A preset that names none, and the overlays, show everything.
  const presets = usePresets(handle, revision);
  const preset = presets?.presets.find((p) => p.name === presets.projectPreset);
  const used = new Set((preset?.preset.kinds ?? []).flatMap((k) => k.graphics ?? []));
  const byPreset = !overlays && used.size > 0;
  const filter: Showing = chosen ?? (byPreset ? "preset" : "all");
  const inPreset = (...names: string[]) => filter !== "preset" || names.some((n) => used.has(n));
  // Overlays (like, subscribe, handles…) have a page of their own (OVL-1).
  const everyTemplate = templates.filter(
    (t) => t.name !== "blank" && (t.group === "overlay") === overlays && inPreset(t.name),
  );
  const mine = library.filter((i) => i.tags.includes("overlay") === overlays && inPreset(i.id, i.name));
  const shown = everyTemplate.filter((t) => wanted([t.name, t.label, t.job, t.description], t.tags));
  const shownLibrary = mine.filter((i) => wanted([i.name, i.label, i.useWhen], i.tags));
  const groups = [
    { name: "teaching", label: "Teaching" },
    { name: "gaming", label: "Gaming" },
    { name: "overlay", label: "Overlays" },
  ].map((g) => ({ ...g, templates: filter === "mine" ? [] : shown.filter((t) => t.group === g.name) }));
  const headings = groups.filter((g) => g.templates.length > 0).length + (shownLibrary.length > 0 ? 1 : 0) > 1;
  // The tags of what the choice shows, the most used first.
  const counts = new Map<string, number>();
  for (const t of [...(filter !== "mine" ? everyTemplate : []), ...mine])
    for (const name of t.tags) if (name !== "overlay") counts.set(name, (counts.get(name) ?? 0) + 1);
  const tags = [...counts.keys()].sort((a, b) => counts.get(b)! - counts.get(a)! || a.localeCompare(b));
  const shownTags = allTags ? tags : tags.filter((t, i) => i < 8 || t === tag);
  const portrait = openedProject?.layout?.aspectRatio === "9:16";

  return (
    <div className="flex-1 min-h-0 overflow-y-auto p-2 space-y-3">
      {error && (
        <Notice tone="danger" className="rounded-control border" onDismiss={() => setError(undefined)}>
          {error}
        </Notice>
      )}
      {runtime && !ready && (
        <div className="m-1 rounded-panel border border-studio-700 bg-studio-850 p-3 space-y-2">
          <div className="flex items-center gap-2 text-label font-medium text-studio-100">
            <Sparkles className="w-4 h-4 text-accent-fg" />
            {runtime.outdated ? "Update the graphics renderer" : "Install the graphics renderer"}
          </div>
          <p className="text-meta text-studio-400 leading-relaxed">
            Graphics are HyperFrames compositions the app renders with its own copy of Node and Chrome: a{" "}
            {runtime.downloadMb} MB download (about 500 MB installed) into the app's data folder. Nothing else on
            your computer changes. You can add graphics now; they render once it is installed.
          </p>
          {install ? (
            <div className="space-y-1">
              <div className="flex items-center gap-2 text-meta text-studio-300">
                <Loader2 className="w-3.5 h-3.5 animate-spin" />
                <span className="flex-1 truncate">
                  {install.step}
                  {install.bytesTotal
                    ? ` · ${Math.round(install.bytesDone / MB)} of ${Math.round(install.bytesTotal / MB)} MB`
                    : ""}
                </span>
                <IconButton icon={X} size="sm" label="Cancel the install" onClick={() => void api.graphicsRuntimeCancel()} />
              </div>
              <div className="h-1 rounded-full bg-studio-800 overflow-hidden">
                <div
                  className="h-full bg-accent-hover transition-[width]"
                  style={{
                    width: install.bytesTotal ? `${(100 * install.bytesDone) / install.bytesTotal}%` : "100%",
                    opacity: install.bytesTotal ? 1 : 0.4,
                  }}
                />
              </div>
            </div>
          ) : (
            <Button variant="primary" size="sm" icon={Download} onClick={() => void installRuntime()}>
              {runtime.outdated ? "Update" : "Install"} ({runtime.downloadMb} MB)
            </Button>
          )}
        </div>
      )}

      <section className="space-y-1.5">
        <div className="flex items-center gap-2 px-1">
          <h3 className="flex-1 text-meta font-semibold uppercase tracking-wide text-studio-500">{overlays ? "Overlays" : "Graphics"}</h3>
          <Segmented<Showing>
            label="Which graphics"
            size="sm"
            value={filter}
            onChange={setChosen}
            options={[
              ...(byPreset
                ? [{ value: "preset" as const, label: "Preset", title: `What the ${preset?.name} preset uses` }]
                : []),
              { value: "all", label: "All" },
              { value: "mine", label: "Mine", title: "Graphics you saved to your library" },
            ]}
          />
        </div>
        <input
          type="search"
          aria-label="Search graphics"
          placeholder="Search by name, tag or use"
          value={search}
          onChange={(e) => setSearch(e.target.value)}
          className="w-full bg-studio-950 text-studio-100 text-label rounded-sm px-2 py-1 border border-studio-700 focus:outline-hidden focus:border-accent-hover"
        />
        <div className="flex flex-wrap gap-1" role="group" aria-label="Filter by tag">
          {shownTags.map((name) => (
            <button
              key={name}
              type="button"
              aria-pressed={tag === name}
              onClick={() => setTag(tag === name ? undefined : name)}
              className={cn(
                "px-1.5 py-0.5 rounded-full border text-meta",
                tag === name
                  ? "bg-accent/30 border-accent-hover text-white"
                  : "bg-studio-850 border-studio-800 text-studio-400 hover:text-white",
              )}
            >
              {name}
            </button>
          ))}
          {tags.length > 8 && (
            <button type="button" onClick={() => setAllTags(!allTags)} className="px-1.5 py-0.5 text-meta text-studio-500 hover:text-white">
              {allTags ? "Fewer" : "More"}
            </button>
          )}
        </div>
        <div className="grid grid-cols-[repeat(auto-fill,minmax(88px,1fr))] gap-1.5" role="list" aria-label="Graphics to add">
          {groups.map((group) => (
            <React.Fragment key={group.name}>
              {headings && group.templates.length > 0 && <GroupHeading>{group.label}</GroupHeading>}
              {group.templates.map((template) => (
              <GraphicCardTile
                key={`t-${template.name}`}
                id={template.name}
                libraryItem={false}
                title={template.label}
                hint={`${template.job}. ${template.description} · ${formatSeconds(template.lengthUs)}`}
                length={formatSeconds(template.lengthUs)}
                handle={handle}
                look={look}
                drawn={drawn}
                ready={ready}
                portrait={portrait}
                selected={picked === `t-${template.name}`}
                onSelect={() => setPicked(`t-${template.name}`)}
                canAdd={!!openedProject && !busy}
                onAdd={() => void add(template)}
              />
              ))}
            </React.Fragment>
          ))}
          {headings && shownLibrary.length > 0 && <GroupHeading>Mine</GroupHeading>}
          {shownLibrary.map((item) => (
              <LibraryCard
                key={`${item.id}-${item.updatedAt}`}
                item={item}
                handle={handle}
                look={look}
                drawn={drawn}
                ready={ready}
                portrait={portrait}
                selected={picked === `l-${item.id}`}
                onSelect={() => setPicked(`l-${item.id}`)}
                canAdd={!!openedProject && !busy}
                onUse={() => void use(item)}
                onRemove={() => void removeFromLibrary(item)}
              />
            ))}
        </div>
        {(search.trim() || tag) &&
          (filter === "mine" ? 0 : shown.length) + shownLibrary.length === 0 && (
            <p className="px-1 text-meta text-studio-500">
              {filter === "preset"
                ? `Nothing the ${preset?.name} preset uses matches. `
                : "No graphic matches. Clear the search or the tag."}
              {filter === "preset" && (
                <button type="button" className="text-accent-fg hover:underline" onClick={() => setChosen("all")}>
                  Look in all
                </button>
              )}
            </p>
          )}
        {filter === "mine" && mine.length === 0 && (
          <p className="px-1 text-meta text-studio-500 leading-relaxed">
            Graphics you save from a project (Inspector, Save to library) show here, to use in any project.
          </p>
        )}
        <p className="px-1 text-meta text-studio-500">
          + adds one at the playhead on a Graphics track; edit its words in the Inspector.
        </p>
      </section>

      {graphics.length > 0 && (
        <section className="space-y-1.5">
          <h3 className="px-1 text-meta font-semibold uppercase tracking-wide text-studio-500">In this project</h3>
          <div className="grid grid-cols-[repeat(auto-fill,minmax(88px,1fr))] gap-1.5">
            {graphics.map((graphic) => (
              <ProjectGraphicRow
                key={graphic.assetId}
                graphic={graphic}
                handle={handle}
                ready={ready}
                portrait={portrait}
                templateLabel={
                  graphic.template
                    ? templates.find((t) => t.name === graphic.template)?.label ?? graphic.template
                    : "Custom"
                }
                onSelect={() => select(graphic)}
                onPlay={() => play(graphic)}
              />
            ))}
          </div>
        </section>
      )}

      <p className="px-1 text-meta text-studio-500 leading-relaxed">
        How every graphic looks (colours, fonts, sizes, corners, motion) is the project&apos;s style: the
        Inspector&apos;s Style page.
      </p>

      {ready && runtime && (
        <div className="flex items-center gap-2 px-1 pt-2 text-meta text-studio-500 border-t border-studio-800">
          <span className="flex-1 truncate" title={runtime.dir}>
            Renderer: HyperFrames {runtime.hyperframes}
          </span>
          <IconButton
            icon={RotateCw}
            size="sm"
            label="Look at the graphics' files again and retry failed renders"
            onClick={() => void api.graphicsRenderAgain()}
          />
          <IconButton
            icon={Trash2}
            size="sm"
            label="Remove the renderer (graphics already rendered keep playing)"
            onClick={() => void removeRuntime()}
          />
        </div>
      )}
    </div>
  );
};

const GroupHeading: React.FC<{ children: React.ReactNode }> = ({ children }) => (
  <h4 className="col-span-full px-1 pt-1 text-meta font-medium text-studio-300">{children}</h4>
);

/// One library graphic as a card: its still, whether it is a general template (it passed the
/// gate) or was saved as is, its version, and the gate's contact sheet on demand (under the grid).
const LibraryCard: React.FC<{
  item: GraphicLibraryItem;
  handle?: string;
  look: string;
  drawn?: DrawnCards;
  ready: boolean;
  portrait: boolean;
  selected: boolean;
  onSelect: () => void;
  canAdd: boolean;
  onUse: () => void;
  onRemove: () => void;
}> = ({ item, handle, look, drawn, ready, portrait, selected, onSelect, canAdd, onUse, onRemove }) => {
  const [sheet, setSheet] = useState<string | null>();
  const [open, setOpen] = useState(false);
  const [tagging, setTagging] = useState<string>();
  const toggle = () => {
    setOpen((was) => !was);
    if (sheet === undefined)
      void api
        .graphicsLibrarySheet(item.id)
        .then(setSheet)
        .catch(() => setSheet(null));
  };
  const from = item.project ? ` · from ${item.project}` : "";
  return (
    <>
      <GraphicCardTile
        id={item.id}
        libraryItem
        title={item.label}
        hint={`${item.useWhen || item.name}${from}`}
        length={formatSeconds(item.lengthUs)}
        handle={handle}
        look={look}
        drawn={drawn}
        ready={ready}
        portrait={portrait}
        selected={selected}
        onSelect={onSelect}
        canAdd={canAdd}
        onAdd={onUse}
        badges={
          <>
            {item.general ? (
              <Badge tone="success" title="Passed the gate: takes any text, fits 16:9 and 9:16, follows its length">
                Template
              </Badge>
            ) : (
              <Badge tone="suggest" title={`Saved as is, not general${item.failed?.length ? `: ${item.failed.join(", ")}` : ""}`}>
                As is
              </Badge>
            )}
            {item.version > 1 && <span className="shrink-0">v{item.version}</span>}
          </>
        }
        actions={
          <>
            {item.sheet && (
              <IconButton
                icon={ImageIcon}
                size="sm"
                className="bg-studio-900/90"
                active={open}
                label={open ? "Hide its check" : "Show its check: 16:9 and 9:16, with long text"}
                onClick={(e) => {
                  e.stopPropagation();
                  toggle();
                }}
              />
            )}
            <IconButton
              icon={Tag}
              size="sm"
              className="bg-studio-900/90"
              label={item.tags.length ? `Tags: ${item.tags.join(", ")}` : "Add tags"}
              onClick={(e) => {
                e.stopPropagation();
                setTagging(tagging === undefined ? item.tags.join(", ") : undefined);
              }}
            />
            <IconButton
              icon={Trash2}
              size="sm"
              className="bg-studio-900/90"
              label={`Remove "${item.label}" from the library`}
              onClick={(e) => {
                e.stopPropagation();
                onRemove();
              }}
            />
          </>
        }
      />
      {tagging !== undefined && (
        <form
          className="col-span-full flex gap-1.5"
          onSubmit={(e) => {
            e.preventDefault();
            void api
              .graphicsLibraryTag(item.id, splitTags(tagging))
              .then(libraryChanged)
              .finally(() => setTagging(undefined));
          }}
        >
          <input
            autoFocus
            aria-label={`Tags of "${item.label}", split by commas`}
            placeholder="gta, myth, opener"
            value={tagging}
            onChange={(e) => setTagging(e.target.value)}
            className="flex-1 min-w-0 bg-studio-950 text-studio-100 text-label rounded-sm px-2 py-1 border border-studio-700 focus:outline-hidden focus:border-accent-hover"
          />
          <Button size="sm" variant="primary" type="submit">
            Save tags
          </Button>
        </form>
      )}
      {open && sheet && (
        <img
          src={sheet}
          alt={`The check of "${item.label}": 16:9 with its text and with long text, then 9:16`}
          className="col-span-full w-full rounded-sm border border-studio-800"
        />
      )}
    </>
  );
};

/** Cards already drawn, by project, look and graphic. */
const cards = new Map<string, GraphicCard>();
/** Cards that failed to draw in a look: not asked for again. */
const failedCards = new Set<string>();
/** Each draw runs the renderer for a few seconds; this many at a time. */
const DRAWS_AT_ONCE = 3;
let drawing = 0;
const waiting: (() => void)[] = [];
async function inTurn<T>(draw: () => Promise<T>): Promise<T> {
  if (drawing >= DRAWS_AT_ONCE) await new Promise<void>((go) => waiting.push(go));
  drawing += 1;
  try {
    return await draw();
  } finally {
    drawing -= 1;
    waiting.shift()?.();
  }
}

type DrawnCards = { look: string; cards: Record<string, GraphicCard> };

/** The cards drawn before, all in one call: asked for again when the project's look changes,
 * not on every edit. */
function useDrawnCards(handle: string | undefined, look: string, library: GraphicLibraryItem[]) {
  const [drawn, setDrawn] = useState<DrawnCards>();
  const saved = library.map((i) => `${i.id}${i.updatedAt}`).join();
  useEffect(() => {
    if (!handle || !isTauriEnvironment()) return;
    let stale = false;
    void api
      .graphicCardsDrawn(handle)
      .catch(() => ({}))
      .then((cards) => !stale && setDrawn({ look, cards }));
    return () => {
      stale = true;
    };
  }, [handle, look, saved]);
  return drawn;
}

/** A template's or library graphic's card in the project's look (UI-12): what was drawn before
 * at once, then, once the card is on screen, drawn in the current look when that is missing. */
function useCard(
  handle: string | undefined,
  look: string,
  drawn: DrawnCards | undefined,
  id: string,
  libraryItem: boolean,
  ready: boolean,
  onScreen: boolean,
) {
  const key = `${handle}:${look}:${libraryItem ? "l" : "t"}:${id}`;
  const known = drawn?.cards[id];
  const current = drawn?.look === look;
  const [, redraw] = useState(0);
  useEffect(() => {
    if (!handle || !ready || !onScreen || !current || !isTauriEnvironment()) return;
    if ((known && !known.stale) || cards.has(key) || failedCards.has(key)) return;
    let gone = false;
    void inTurn(async () => {
      if (gone || cards.has(key)) return;
      try {
        cards.set(key, await api.graphicCard(handle, id, libraryItem));
      } catch {
        failedCards.add(key);
      }
      if (!gone) redraw((n) => n + 1);
    });
    return () => {
      gone = true;
    };
  }, [key, handle, id, libraryItem, ready, onScreen, current, known]);
  return cards.get(key) ?? known;
}

/** A template's pictures shipped with the app (`public/graphic-cards`), in its own look: shown
 * at once until the card is drawn in the project's look, which takes seconds. */
const shippedFrames = (template: string, portrait: boolean) =>
  [0, 1, 2, 3].map((n) => `/graphic-cards/${template}-${portrait ? "tall" : "wide"}-${n}.jpg`);

/** Whether `ref`'s element has been on screen yet. */
function useSeen(ref: React.RefObject<HTMLElement | null>) {
  const [seen, setSeen] = useState(false);
  useEffect(() => {
    if (seen || !ref.current) return;
    const watch = new IntersectionObserver((entries) => entries.some((e) => e.isIntersecting) && setSeen(true), {
      rootMargin: "120px",
    });
    watch.observe(ref.current);
    return () => watch.disconnect();
  }, [ref, seen]);
  return seen;
}

/** The picture of a card: its fullest moment, its entrance playing while hovered or focused. */
const CardPicture: React.FC<{ frames?: string[]; portrait: boolean; label: string }> = ({ frames, portrait, label }) => {
  const [playing, setPlaying] = useState(false);
  const [at, setAt] = useState(0);
  useEffect(() => {
    if (!playing || !frames || frames.length < 2) {
      setAt(0);
      return;
    }
    // The entrance (frames 1..), then the fullest moment, round again.
    const order = [...frames.keys()].slice(1).concat(0);
    let step = 0;
    setAt(order[0]);
    const timer = window.setInterval(() => {
      step = (step + 1) % order.length;
      setAt(order[step]);
    }, 350);
    return () => window.clearInterval(timer);
  }, [playing, frames]);
  return (
    <div
      className={cn(
        "relative w-full overflow-hidden rounded-sm bg-studio-950 border border-studio-800",
        portrait ? "aspect-[9/16]" : "aspect-video",
      )}
      onMouseEnter={() => setPlaying(true)}
      onMouseLeave={() => setPlaying(false)}
    >
      {frames ? (
        <img src={frames[at] ?? frames[0]} alt={label} className="w-full h-full object-cover" draggable={false} />
      ) : (
        <span className="absolute inset-0 inline-flex items-center justify-center text-studio-600">
          <Sparkles className="w-4 h-4" />
        </span>
      )}
    </div>
  );
};

/// A template's card: its still in the project's look and shape, its name and length; hover
/// plays its entrance, click selects, + adds it at the playhead.
const GraphicCardTile: React.FC<{
  id: string;
  libraryItem: boolean;
  title: string;
  hint: string;
  length: string;
  handle?: string;
  look: string;
  drawn?: DrawnCards;
  ready: boolean;
  portrait: boolean;
  selected: boolean;
  onSelect: () => void;
  canAdd: boolean;
  onAdd: () => void;
  badges?: React.ReactNode;
  actions?: React.ReactNode;
}> = ({ id, libraryItem, title, hint, length, handle, look, drawn, ready, portrait, selected, onSelect, canAdd, onAdd, badges, actions }) => {
  const tile = useRef<HTMLDivElement>(null);
  const card = useCard(handle, look, drawn, id, libraryItem, ready, useSeen(tile));
  const shipped = useMemo(() => (libraryItem ? undefined : shippedFrames(id, portrait)), [id, libraryItem, portrait]);
  return (
    <div
      ref={tile}
      role="listitem"
      tabIndex={0}
      title={hint}
      onClick={onSelect}
      onKeyDown={(e) => {
        if (e.key === "Enter" && canAdd) onAdd();
      }}
      className={cn(
        "group relative flex flex-col gap-1 rounded-control p-1 cursor-pointer",
        selected ? "bg-accent/15 ring-1 ring-inset ring-accent/60" : "hover:bg-studio-850",
      )}
    >
      <CardPicture frames={card?.frames ?? shipped} portrait={portrait} label={title} />
      <div className="min-w-0">
        <div className="truncate text-meta font-medium text-studio-100">{title}</div>
        <div className="flex items-center gap-1 min-w-0 text-meta text-studio-500">
          <span className="truncate">{length}</span>
          {badges}
        </div>
      </div>
      <div className="absolute top-1.5 right-1.5 flex gap-0.5 opacity-0 group-hover:opacity-100 group-focus-within:opacity-100 focus-within:opacity-100">
        {actions}
        <IconButton
          icon={Plus}
          size="sm"
          className="bg-studio-900/90"
          label={`Add "${title}" at the playhead`}
          disabled={!canAdd}
          onClick={(e) => {
            e.stopPropagation();
            onAdd();
          }}
        />
      </div>
    </div>
  );
};

/** Thumbnails already made, by what they show (a graphic's place, its values, its render). */
const thumbnails = new Map<string, string>();
/** Each edit makes a new one (a PNG of some tens of kB): only the latest are kept. */
const KEPT_THUMBNAILS = 64;
function keepThumbnail(key: string, url: string) {
  thumbnails.delete(key);
  thumbnails.set(key, url);
  for (const oldest of thumbnails.keys()) {
    if (thumbnails.size <= KEPT_THUMBNAILS) break;
    thumbnails.delete(oldest);
  }
}

/** The words a graphic shows: its text values, colours and switches left out. */
function graphicText(graphic: GraphicListed): string {
  const values = graphic.declarations
    .filter((d) => d.type === "string")
    .map((d) => graphic.variables[d.id] ?? d.default)
    .filter((v): v is string => typeof v === "string" && v.trim() !== "" && !/^#[0-9a-f]{3,8}$/i.test(v));
  return values.join(" · ");
}

/// A graphic in the project: what it looks like where it plays, its template, when and how long
/// it plays, the words on it, and its render. Click to select it and go there; play to watch it.
const ProjectGraphicRow: React.FC<{
  graphic: GraphicListed;
  handle?: string;
  ready: boolean;
  portrait: boolean;
  templateLabel: string;
  onSelect: () => void;
  onPlay: () => void;
}> = ({ graphic, handle, ready, portrait, templateLabel, onSelect, onPlay }) => {
  const first = graphic.clips[0];
  const settled = graphic.render.state !== "rendering" && graphic.render.state !== "queued";
  const key = first
    ? `${handle}:${graphic.assetId}:${first[1]}:${first[2]}:${JSON.stringify(graphic.variables)}:${graphic.style}:${graphic.render.state}`
    : "";
  const [thumbnail, setThumbnail] = useState<string | undefined>(() => thumbnails.get(key));
  useEffect(() => {
    if (!first || !handle || !settled || !ready) return;
    const known = thumbnails.get(key);
    if (known) {
      setThumbnail(known);
      return;
    }
    let stale = false;
    // Halfway in: past the fade in, before the fade out.
    const drop = frameThumb({
      handle,
      atUs: first[1] + Math.floor(first[2] / 2),
      done: (url) => {
        keepThumbnail(key, url);
        if (!stale) setThumbnail(url);
      },
    });
    return () => {
      stale = true;
      drop();
    };
    // `first` is part of `key`.
  }, [key, handle, settled, ready]);
  const words = graphicText(graphic);
  const more = graphic.clips.length - 1;
  return (
    <div
      role="button"
      tabIndex={0}
      onClick={onSelect}
      onKeyDown={(e) => (e.key === "Enter" || e.key === " ") && onSelect()}
      className={cn(
        "group relative flex flex-col gap-1 rounded-control p-1 hover:bg-studio-850 cursor-pointer",
        !first && "opacity-60",
      )}
      title={`${graphic.name}${words ? `: ${words}` : ""}${first ? "" : " (not on the timeline)"}`}
    >
      <div
        className={cn(
          "relative w-full overflow-hidden rounded-sm bg-studio-950 border border-studio-800",
          portrait ? "aspect-[9/16]" : "aspect-video",
        )}
      >
        {thumbnail ? (
          <img src={thumbnail} alt="" className="w-full h-full object-cover" />
        ) : (
          <span className="absolute inset-0 inline-flex items-center justify-center text-studio-600">
            <Sparkles className="w-4 h-4" />
          </span>
        )}
      </div>
      <div className="min-w-0">
        <div className="truncate text-meta font-medium text-studio-100">{graphic.name}</div>
        <div className="flex items-center gap-1 min-w-0 text-meta text-studio-500">
          <span className="truncate font-mono tabular-nums">
            {first ? `${formatTime(first[1])}${more > 0 ? ` +${more}` : ""}` : templateLabel}
          </span>
          <RenderBadge graphic={graphic} ready={ready} />
        </div>
      </div>
      {first && (
        <span
          className="absolute top-1.5 right-1.5 opacity-0 group-hover:opacity-100 focus-within:opacity-100"
          onClick={(e) => e.stopPropagation()}
        >
          <IconButton icon={Play} size="sm" className="bg-studio-900/90" label="Play it in the preview" onClick={onPlay} />
        </span>
      )}
    </div>
  );
};

export const RenderBadge: React.FC<{ graphic: { render: GraphicListed["render"] }; ready: boolean }> = ({
  graphic,
  ready,
}) => {
  const { state, progress, error } = graphic.render;
  if (state === "rendering") return <Badge tone="accent">Rendering {Math.round(progress * 100)}%</Badge>;
  if (state === "queued") return <Badge tone="neutral">Waiting</Badge>;
  if (state === "failed")
    return (
      <Badge tone="danger" title={error}>
        Failed
      </Badge>
    );
  if (!ready) return <Badge tone="suggest">Needs renderer</Badge>;
  return null;
};
