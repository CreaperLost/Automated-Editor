import React, { useEffect, useState } from "react";
import { Check, Film, House, ImagePlus, Loader2, Plus, Sparkles, Trash2, Undo2, Wand, WandSparkles, X } from "lucide-react";
import { COUNTS, FIRST, MOST, cannotDraw, kindText, numbered, priceText, withReference, wrongReference } from "../../lib/thumbnails";
import type { PhotoKind, ThumbnailDrawing } from "../../lib/types";
import { useProjectStore } from "../../stores/projectStore";
import { useExportPage } from "../../stores/exportPageStore";
import { useSettingsWindow } from "../../stores/settingsWindowStore";
import { useThumbnails, type PicturesFor, type RequestBox } from "../../stores/thumbnailStore";
import { Card, Page } from "../navigation/Page";
import { Button, IconButton, Notice, Segmented, cn } from "../ui";
import { PicturePicker } from "./PicturePicker";
import { StudioPicture } from "./StudioPicture";

type OpenPicker = (kind: PhotoKind, into: PicturesFor) => void;

const IDEA = "thumbnail-idea";
const CHANGE = "thumbnail-change";

/** Puts a picture's number where the cursor was in the box. */
function mention(box: RequestBox, n: number) {
  const { draft, change, edit, setChange } = useThumbnails.getState();
  const area = document.getElementById(box === "brief" ? IDEA : CHANGE) as HTMLTextAreaElement | null;
  const next = withReference(box === "brief" ? draft.brief : change, n, area?.selectionStart);
  if (box === "brief") edit({ brief: next.text });
  else setChange(next.text);
  requestAnimationFrame(() => {
    area?.focus();
    area?.setSelectionRange(next.at, next.at);
  });
}

/** The number a picture goes by in the box; pressed, it is written there. */
const Name: React.FC<{ n: number; label: string; box: RequestBox; className?: string }> = ({ n, label, box, className }) => (
  <button
    type="button"
    title={`Write @${n} in the box: ${label}`}
    aria-label={`Write @${n}, ${label}, in the box`}
    onClick={() => mention(box, n)}
    className={cn("rounded-sm bg-black/80 px-1.5 text-label font-semibold tabular-nums text-white hover:bg-accent", className)}
  >
    @{n}
  </button>
);

const TILE = "aspect-video w-full overflow-hidden rounded-control border";

/** Rewrites the request in its box, to read before it is sent; pressed again after that, it is undone. */
const ImproveIt: React.FC<{ box: RequestBox; title: string; ready: boolean }> = ({ box, title, ready }) => {
  const { improving, before, drawing, improve, unimprove } = useThumbnails();
  const improved = before[box] !== undefined;
  if (improved && improving !== box)
    return (
      <Button size="sm" variant="ghost" icon={Undo2} disabled={!!improving || !!drawing} title="Your own words again" onClick={() => unimprove(box)}>
        Put mine back
      </Button>
    );
  return (
    <Button
      size="sm"
      variant="ghost"
      icon={improving === box ? Loader2 : Wand}
      disabled={!ready || !!improving || !!drawing}
      title="Writes a better prompt here for you to read and edit. Nothing is drawn yet."
      onClick={() => void improve(box, title)}
    >
      {improving === box ? "Improving…" : "Improve"}
    </Button>
  );
};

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

/** What the next thumbnails are made from, top to bottom, and the button that makes them. */
const Maker: React.FC<{ title: string; style: string; priceUsd: number; canDraw: boolean; onOpen: OpenPicker }> = ({ title, style, priceUsd, canDraw, onOpen }) => {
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

/** Changes the picture above it with words, and pictures to put in when they are needed. */
const EditBar: React.FC<{ shown: ThumbnailDrawing; title: string; priceUsd: number; canDraw: boolean; onOpen: OpenPicker }> = ({ shown, title, priceUsd, canDraw, onOpen }) => {
  const { photos, change, editPictures, drawing, improving, before, setChange, pick, draw } = useThumbnails();
  const making = !!drawing?.change;
  const rows = numbered(photos, editPictures).flatMap((id) => photos.find((p) => p.id === id) ?? []);
  const wrong = wrongReference(change, 1 + rows.length);
  return (
    <form
      aria-label={`Edit thumbnail ${shown.number}`}
      className="mt-4 rounded-control border border-studio-700 bg-studio-850 p-2 focus-within:border-studio-500"
      onSubmit={(e) => {
        e.preventDefault();
        void draw(title, true);
      }}
    >
      <textarea
        id={CHANGE}
        aria-label="What should be different?"
        className="block w-full resize-none bg-transparent px-2 py-1 text-body text-studio-100 outline-hidden placeholder:text-studio-500"
        rows={before.change === undefined ? 1 : 3}
        value={change}
        maxLength={1000}
        readOnly={improving === "change"}
        onChange={(e) => setChange(e.target.value)}
        onKeyDown={(e) => {
          if (e.key !== "Enter" || e.shiftKey || e.nativeEvent.isComposing) return;
          e.preventDefault();
          e.currentTarget.form?.requestSubmit();
        }}
        placeholder="Edit this one: bigger car, my face on the left"
      />
      <div className="mt-1 flex flex-wrap items-center gap-1">
        <Button size="sm" variant="ghost" icon={ImagePlus} title="A person or thing to put in it" onClick={() => onOpen("thing", "edit")}>
          Add a picture
        </Button>
        {rows.map((p, i) => (
          <span key={p.id} className="flex h-7 items-center gap-1 rounded-sm border border-studio-700 pr-0.5" title={p.label}>
            <span className="block h-full w-10 overflow-hidden rounded-l-sm">
              <StudioPicture of={{ photo: p.id }} alt="" />
            </span>
            <Name n={FIRST.edit + i} label={p.label} box="change" />
            <IconButton size="sm" icon={X} label={`Leave out ${p.label}`} onClick={() => pick(p.id, "edit")} className="h-6! w-6!" />
          </span>
        ))}
        <ImproveIt box="change" title={title} ready={!!change.trim() && !wrong} />
        <Button type="submit" size="sm" className="ml-auto" icon={making ? Loader2 : WandSparkles} title="The thumbnail above is kept: this makes a new one" disabled={!canDraw || !!drawing || !!improving || !change.trim() || !!wrong}>
          {making ? "Editing…" : `Edit, ${priceText(1, priceUsd)}`}
        </Button>
      </div>
      {wrong && <p className="px-2 pt-1 text-label text-suggest-fg">{wrong}</p>}
    </form>
  );
};

/** Every thumbnail of the video as small as a phone shows it, and the chosen one large with what can be done to it. */
const Results: React.FC<{ handle: string; drawings: ThumbnailDrawing[]; shown?: ThumbnailDrawing; children?: React.ReactNode }> = ({ handle, drawings, shown, children }) => {
  const { select, use, remove, addFile, addFrame, busy, drawing } = useThumbnails();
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
          <div className="mt-3 flex items-center gap-2">
            <p className="min-w-0 flex-1 truncate text-label text-studio-400" title={shown.about.asked || undefined}>
              <span className="font-semibold text-studio-100">Thumbnail {shown.number}</span> · {shown.about.asked || kindText(shown.kind)}
            </p>
            {!shown.inUse && <IconButton icon={Trash2} label={`Remove thumbnail ${shown.number}`} disabled={busy || !!drawing} onClick={() => void remove(shown.id)} />}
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
          {children}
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

/** The Thumbnails section (PUB-3): make, compare, edit and choose the video's thumbnail. */
export const ThumbnailsPage: React.FC<{ onChangeVideo: () => void }> = ({ onChangeVideo }) => {
  const project = useProjectStore((s) => s.openedProject);
  const handle = project?.projectHandle;
  const changes = useExportPage((s) => s.changes);
  const store = useThumbnails();
  const { studio, selected, busy, error, undo, load, readPhotos, takeBack, dismiss } = store;
  const [picker, setPicker] = useState<{ kind: PhotoKind; into: PicturesFor } | null>(null);

  // Read again when an agent sets a thumbnail.
  useEffect(() => {
    if (handle) void load(handle);
  }, [handle, load, changes]);
  useEffect(() => void readPhotos(), [readPhotos, changes]);

  if (!project || !handle)
    return (
      <Page
        title="Thumbnails"
        detail="No video is open. Pick the one to make a thumbnail for."
        actions={
          <Button variant="primary" icon={House} onClick={onChangeVideo}>
            Pick a video
          </Button>
        }
      />
    );

  const ready = store.handle === handle ? studio : null;
  const drawings = ready?.drawings ?? [];
  const shown = drawings.find((d) => d.id === selected);
  const title = ready?.title.trim() || project.name;
  const price = ready?.priceUsd ?? 0;
  const open: OpenPicker = (kind, into) => setPicker({ kind, into });

  return (
    <Page
      title="Thumbnails"
      detail={<>For: {project.name}</>}
      actions={
        <Button icon={House} onClick={onChangeVideo}>
          Change video
        </Button>
      }
    >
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
                <Button size="sm" icon={Undo2} disabled={busy} onClick={() => void takeBack()}>
                  Undo
                </Button>
              }
            >
              {undo.text}
            </Notice>
          )}
        </div>
      )}
      {ready && !ready.canDraw && (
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

      {!ready ? (
        !error && (
          <p className="mt-6 flex items-center gap-2 text-body text-studio-400">
            <Loader2 className="h-4 w-4 animate-spin" aria-hidden /> Reading the pictures…
          </p>
        )
      ) : (
        <div className="mt-6 grid grid-cols-1 items-start gap-4 lg:grid-cols-[21rem_minmax(0,1fr)]">
          <Maker title={title} style={ready.style ? `your ${ready.style} style` : "your video's style"} priceUsd={price} canDraw={ready.canDraw} onOpen={open} />
          <Results handle={handle} drawings={drawings} shown={shown}>
            {shown && <EditBar shown={shown} title={title} priceUsd={price} canDraw={ready.canDraw} onOpen={open} />}
          </Results>
        </div>
      )}
      {picker && <PicturePicker {...picker} priceUsd={price} canDraw={!!ready?.canDraw} onClose={() => setPicker(null)} />}
    </Page>
  );
};
