import React, { useEffect, useState } from "react";
import { Bookmark, Check, Film, House, ImagePlus, Loader2, Pencil, Plus, Sparkles, Trash2, Undo2, WandSparkles, X } from "lucide-react";
import { shownItems } from "../../lib/sketch";
import { COUNTS, MOST, cannotDraw, galleryName, kindText, numbered, priceText } from "../../lib/thumbnails";
import type { PhotoKind, ThumbnailDrawing } from "../../lib/types";
import { useProjectStore } from "../../stores/projectStore";
import { useExportPage } from "../../stores/exportPageStore";
import { useSettingsWindow } from "../../stores/settingsWindowStore";
import { useThumbnails, type PicturesFor, type StudioView } from "../../stores/thumbnailStore";
import { Card, Page } from "../navigation/Page";
import { Button, IconButton, Notice, Segmented, Tabs, cn } from "../ui";
import { CharacterTab } from "./CharacterTab";
import { GalleryView } from "./GalleryView";
import { GrabView } from "./GrabView";
import { PicturePicker } from "./PicturePicker";
import { RefineView } from "./RefineView";
import { IDEA, ImproveIt, Name, TILE, type OpenPicker } from "./RequestParts";
import { SketchPad } from "./SketchPad";
import { SketchView } from "./SketchView";
import { StudioPicture } from "./StudioPicture";

/** One of the two things a thumbnail is made from: its pictures, and a place for one more. */
const Slot: React.FC<{ kind: PhotoKind; name: string; hint: string; add: string; onOpen: OpenPicker }> = ({ kind, name, hint, add, onOpen }) => {
  const { photos, draft, pick } = useThumbnails();
  const rows = draft.pictures.flatMap((id) => photos.find((p) => p.id === id && (p.kind ?? "thing") === kind) ?? []);
  const order = numbered(photos, draft.pictures);
  return (
    <section aria-label={name}>
      <h2 className="text-body font-semibold text-studio-100">{name}</h2>
      <p className="mb-2 text-label text-studio-400">{hint}</p>
      <ul className="grid grid-cols-3 gap-2">
        {rows.map((p) => (
          <li key={p.id} className="relative">
            <button type="button" title={p.label} aria-label={`${p.label}: choose others`} onClick={() => onOpen(kind, "draft")} className={cn(TILE, "block border-studio-700 bg-studio-850 hover:border-studio-500")}>
              <StudioPicture of={{ photo: p.id }} alt="" />
            </button>
            <Name n={order.indexOf(p.id) + 1} label={p.label} box="brief" className="absolute bottom-1 left-1" />
            <IconButton size="sm" variant="secondary" icon={X} label={`Leave out ${p.label}`} onClick={() => pick(p.id)} className="absolute right-1 top-1 h-6! w-6!" />
          </li>
        ))}
        {rows.length < MOST[kind] && (
          <li className={rows.length === 0 ? "col-span-3" : undefined}>
            <button
              type="button"
              aria-label={add}
              onClick={() => onOpen(kind, "draft")}
              className={cn(
                "flex w-full items-center justify-center gap-2 rounded-control border border-dashed border-studio-600 text-label text-studio-300 transition-colors hover:border-studio-400 hover:text-studio-100",
                rows.length === 0 ? "h-16" : "aspect-video",
              )}
            >
              <Plus className="h-4 w-4" aria-hidden />
              {rows.length === 0 && add}
            </button>
          </li>
        )}
      </ul>
    </section>
  );
};

/** Where things go, sketched by hand: its preview, or a place to start one. */
const Layout: React.FC<{ onSketch: () => void }> = ({ onSketch }) => {
  const { photos, draft, edit } = useThumbnails();
  const order = numbered(photos, draft.pictures);
  const items = shownItems(draft.sketch, order);
  return (
    <section aria-label="Layout">
      <h2 className="text-body font-semibold text-studio-100">Layout</h2>
      <p className="mb-2 text-label text-studio-400">{items.length > 0 ? "They all follow this sketch" : "Where things go. Empty: chosen for you"}</p>
      {items.length > 0 ? (
        <div className="relative">
          <button type="button" aria-label="Change the sketch" title="Change the sketch" onClick={onSketch} className={cn(TILE, "block border-studio-700 hover:border-studio-500")}>
            <SketchView items={items} order={order} words={draft.words} />
          </button>
          <IconButton size="sm" variant="secondary" icon={X} label="Leave out the sketch" onClick={() => edit({ sketch: [] })} className="absolute right-1 top-1 h-6! w-6!" />
        </div>
      ) : (
        <button
          type="button"
          onClick={onSketch}
          className="flex h-16 w-full items-center justify-center gap-2 rounded-control border border-dashed border-studio-600 text-label text-studio-300 transition-colors hover:border-studio-400 hover:text-studio-100"
        >
          <Pencil className="h-4 w-4" aria-hidden /> Sketch the layout
        </button>
      )}
    </section>
  );
};

/** What the next thumbnails are made from, top to bottom, and the button that makes them. */
const Maker: React.FC<{ title: string; style: string; priceUsd: number; canDraw: boolean; onOpen: OpenPicker; onSketch: () => void }> = ({ title, style, priceUsd, canDraw, onOpen, onSketch }) => {
  const { draft, drawing, improving, before, edit, draw } = useThumbnails();
  const why = cannotDraw(draft, title);
  const making = !!drawing && !drawing.change;
  return (
    <Card label="Make thumbnails">
      <form
        className="space-y-5"
        onSubmit={(e) => {
          e.preventDefault();
          void draw(title);
        }}
      >
        <Slot kind="thing" name="Subject" hint="Who or what is in it" add="Add a person or thing" onOpen={onOpen} />
        <Slot kind="look" name="Style" hint={`A look to copy. Empty: ${style}`} add="Add a thumbnail you like" onOpen={onOpen} />
        <Layout onSketch={onSketch} />
        <section aria-label="Idea">
          <div className="flex items-center justify-between">
            <label htmlFor={IDEA} className="text-body font-semibold text-studio-100">
              Idea
            </label>
            <ImproveIt box="brief" title={title} ready={!why} />
          </div>
          <textarea
            id={IDEA}
            className="ui-field mt-1 h-auto! w-full resize-y py-2!"
            rows={before.brief === undefined ? 3 : 7}
            value={draft.brief}
            maxLength={1000}
            readOnly={improving === "brief"}
            onChange={(e) => edit({ brief: e.target.value })}
            placeholder={draft.pictures.length > 0 ? "@1 shocked, looking at a burning car" : "What happens in it. Empty: made from the title"}
          />
          {why && draft.brief.trim() && <p className="mt-1 text-label text-suggest-fg">{why}</p>}
          <input aria-label="Words on it" className="ui-field mt-2 w-full" value={draft.words} maxLength={80} onChange={(e) => edit({ words: e.target.value })} placeholder="Words on it (optional)" />
        </section>
        <div className="flex items-center gap-2">
          <Segmented label="How many" value={draft.count} options={COUNTS.map((n) => ({ value: n as number, label: String(n), title: `Make ${n}` }))} onChange={(count) => edit({ count })} />
          <Button type="submit" variant="primary" size="lg" className="min-w-0 flex-1" icon={making ? Loader2 : Sparkles} disabled={!canDraw || !!drawing || !!improving || !!why} title={why}>
            {making ? "Making…" : `Make ${draft.count}, ${priceText(draft.count, priceUsd)}`}
          </Button>
        </div>
      </form>
    </Card>
  );
};

/** Every thumbnail of the video as small as a phone shows it, and the chosen one large with what can be done to it. */
const Results: React.FC<{ handle: string; video: string; drawings: ThumbnailDrawing[]; shown?: ThumbnailDrawing }> = ({ handle, video, drawings, shown }) => {
  const { select, use, remove, addFile, addFrame, openRefine, saveToGallery, busy, drawing } = useThumbnails();
  const own = (
    <>
      <Button size="sm" variant="ghost" icon={ImagePlus} disabled={busy} onClick={() => void addFile()}>
        Use my own
      </Button>
      <Button size="sm" variant="ghost" icon={Film} disabled={busy} title="The video's frame where you left the playhead in Edit" onClick={() => void addFrame(Math.round(useProjectStore.getState().currentTimeUs))}>
        Use a frame
      </Button>
    </>
  );
  if (!shown && !drawing)
    return (
      <Card label="Results" className="flex min-h-80 flex-col items-center justify-center text-center">
        <p className="text-title text-studio-100">Your thumbnails show up here</p>
        <p className="mb-4 mt-1 max-w-sm text-body text-studio-400">Add a subject and a style, then make a few to choose from. Or start from a picture you have.</p>
        <div className="flex flex-wrap justify-center gap-1">{own}</div>
      </Card>
    );
  return (
    <Card label="Results">
      <div className="flex aspect-video w-full items-center justify-center overflow-hidden rounded-control border border-studio-800 bg-studio-950">
        {shown ? <StudioPicture of={{ handle, drawing: shown.id }} alt={`Thumbnail ${shown.number}`} className="object-contain" /> : <p className="text-body text-studio-400">Making them. It takes about half a minute.</p>}
      </div>
      {shown && (
        <>
          <div className="mt-3 flex flex-wrap items-center gap-2">
            <p className="min-w-0 flex-1 basis-40 truncate text-label text-studio-400" title={shown.about.asked || undefined}>
              <span className="font-semibold text-studio-100">Thumbnail {shown.number}</span> · {shown.about.asked || kindText(shown.kind)}
            </p>
            {!shown.inUse && <IconButton icon={Trash2} label={`Remove thumbnail ${shown.number}`} disabled={busy || !!drawing} onClick={() => void remove(shown.id)} />}
            <IconButton icon={Bookmark} label={`Save thumbnail ${shown.number} to the gallery`} disabled={busy} onClick={() => void saveToGallery(shown.id, galleryName(video, shown))} />
            <Button icon={WandSparkles} onClick={() => openRefine({ drawing: shown.id })}>
              Refine
            </Button>
            {shown.inUse ? (
              <Button icon={Check} disabled={busy} title="Press to stop using it" className="text-accent-fg!" onClick={() => void use(null)}>
                In use
              </Button>
            ) : (
              <Button variant="primary" icon={Check} disabled={busy} onClick={() => void use(shown.id)}>
                Use this one
              </Button>
            )}
          </div>
          {shown.about.notes.map((note) => (
            <p key={note} className="mt-1 text-label text-suggest-fg">
              {note}
            </p>
          ))}
        </>
      )}
      <div className="mb-2 mt-5 flex flex-wrap items-center gap-x-1">
        <p className="min-w-0 flex-1 text-label text-studio-400">As small as on a phone. Which one do you notice first?</p>
        {own}
      </div>
      <ul aria-label="All thumbnails" className="flex flex-wrap gap-3">
        {drawing &&
          Array.from({ length: drawing.count }, (_, i) => (
            <li key={`drawing-${i}`} className="flex aspect-video w-40 animate-pulse items-center justify-center rounded-control border border-dashed border-studio-700 bg-studio-850 text-studio-400">
              <Loader2 className="h-4 w-4 animate-spin" aria-label="Making it" />
            </li>
          ))}
        {drawings.map((d) => (
          <li key={d.id}>
            <button
              type="button"
              aria-pressed={d.id === shown?.id}
              aria-label={`Look at thumbnail ${d.number}`}
              onClick={() => select(d.id)}
              className={cn(
                "relative block aspect-video w-40 overflow-hidden rounded-control border bg-studio-850 transition-colors",
                d.id === shown?.id ? "border-accent-hover ring-2 ring-accent-hover" : "border-studio-700 hover:border-studio-500",
              )}
            >
              <StudioPicture of={{ handle, drawing: d.id, longest: 480 }} alt="" />
              {d.inUse && (
                <span className="absolute left-1.5 top-1.5 flex h-5 w-5 items-center justify-center rounded-full bg-accent text-white" title="In use">
                  <Check className="h-3.5 w-3.5" aria-hidden />
                </span>
              )}
            </button>
          </li>
        ))}
      </ul>
    </Card>
  );
};

const VIEWS: { value: StudioView; label: string; title: string }[] = [
  { value: "make", label: "Make", title: "New thumbnails for this video" },
  { value: "refine", label: "Refine", title: "Change one picture, step by step" },
  { value: "character", label: "Character", title: "One character from every side, on one picture" },
  { value: "grab", label: "Grab", title: "Get the thumbnail of any YouTube video" },
  { value: "gallery", label: "Gallery", title: "Every picture you saved, for all your videos" },
];

/** The Thumbnails section (PUB-3): make, refine, grab and keep thumbnails, and choose the video's. */
export const ThumbnailsPage: React.FC<{ onChangeVideo: () => void }> = ({ onChangeVideo }) => {
  const project = useProjectStore((s) => s.openedProject);
  const handle = project?.projectHandle;
  const changes = useExportPage((s) => s.changes);
  const store = useThumbnails();
  const { studio, selected, view, busy, error, undo, setView, load, readPhotos, takeBack, dismiss } = store;
  const [picker, setPicker] = useState<{ kind: PhotoKind; into: PicturesFor } | null>(null);

  const [sketching, setSketching] = useState(false);

  // Read again when an agent sets a thumbnail.
  useEffect(() => {
    if (handle) void load(handle);
  }, [handle, load, changes]);
  useEffect(() => void readPhotos(), [readPhotos, changes]);

  const ready = handle && store.handle === handle ? studio : null;
  const drawings = ready?.drawings ?? [];
  const shown = drawings.find((d) => d.id === selected);
  const video = project?.name ?? "";
  const title = ready?.title.trim() || video;
  const price = ready?.priceUsd ?? 0;
  const open: OpenPicker = (kind, into) => setPicker({ kind, into });
  const forVideo = view === "make" || view === "refine" || view === "character";

  return (
    <Page
      title="Thumbnails"
      detail={project ? <>For: {video}</> : "No video is open. Grab and Gallery work without one."}
      actions={
        <Button variant={project ? "secondary" : "primary"} icon={House} onClick={onChangeVideo}>
          {project ? "Change video" : "Pick a video"}
        </Button>
      }
    >
      <Tabs label="Parts of the thumbnail studio" className="mt-4" items={VIEWS} value={view} onChange={setView} />
      {((error && !picker) || undo) && (
        <div className="mt-4 space-y-2">
          {error && !picker && (
            <Notice tone="danger" className="rounded-control border" onDismiss={() => useThumbnails.setState({ error: undefined })}>
              {error}
            </Notice>
          )}
          {undo && (
            <Notice
              tone="accent"
              className="rounded-control border"
              onDismiss={dismiss}
              action={
                (undo.kind !== "saved" || undo.id) && (
                  <Button size="sm" icon={Undo2} disabled={busy} onClick={() => void takeBack()}>
                    Undo
                  </Button>
                )
              }
            >
              {undo.text}
            </Notice>
          )}
        </div>
      )}
      {forVideo && ready && !ready.canDraw && (
        <Notice
          tone="suggest"
          className="mt-4 rounded-control border"
          action={
            <Button size="sm" onClick={() => useSettingsWindow.getState().openSettings("accounts")}>
              Open Accounts
            </Button>
          }
        >
          Drawing needs an OpenRouter key. Your own pictures and frames work without one.
        </Notice>
      )}

      <div className="mt-5">
        {view === "grab" ? (
          <GrabView videoOpen={!!ready} />
        ) : view === "gallery" ? (
          <GalleryView videoOpen={!!ready} />
        ) : !project || !handle ? (
          <p className="text-body text-studio-400">Pick the video to make a thumbnail for.</p>
        ) : !ready ? (
          !error && (
            <p className="flex items-center gap-2 text-body text-studio-400">
              <Loader2 className="h-4 w-4 animate-spin" aria-hidden /> Reading the pictures…
            </p>
          )
        ) : view === "character" ? (
          <CharacterTab priceUsd={price} canDraw={ready.canDraw} onOpen={open} />
        ) : view === "refine" ? (
          <RefineView handle={handle} video={video} title={title} drawings={drawings} priceUsd={price} canDraw={ready.canDraw} onOpen={open} />
        ) : (
          <div className="grid grid-cols-1 items-start gap-4 lg:grid-cols-[21rem_minmax(0,1fr)]">
            <Maker title={title} style={ready.style ? `your ${ready.style} style` : "your video's style"} priceUsd={price} canDraw={ready.canDraw} onOpen={open} onSketch={() => setSketching(true)} />
            <Results handle={handle} video={video} drawings={drawings} shown={shown} />
          </div>
        )}
      </div>
      {/* Outside the form of Make: Enter in it must not start a paid drawing. */}
      {sketching && ready && <SketchPad onClose={() => setSketching(false)} />}
      {picker && <PicturePicker {...picker} priceUsd={price} canDraw={!!ready?.canDraw} onClose={() => setPicker(null)} />}
    </Page>
  );
};
