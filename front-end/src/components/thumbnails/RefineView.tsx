import React from "react";
import { Bookmark, Check, ImagePlus, Images, Loader2, WandSparkles, X } from "lucide-react";
import { FIRST, FIXES, findPhotos, galleryName, numbered, priceText, withFix, wrongReference, type RefineStep } from "../../lib/thumbnails";
import type { ThumbnailDrawing } from "../../lib/types";
import { useThumbnails } from "../../stores/thumbnailStore";
import { Card } from "../navigation/Page";
import { Button, IconButton, cn } from "../ui";
import { CHANGE, ImproveIt, Name, TILE, type OpenPicker } from "./RequestParts";
import { StudioPicture, type PictureOf } from "./StudioPicture";

/** The gallery's newest, to start from; the rest are a press away. */
const FROM_GALLERY = 8;

const Choice: React.FC<{ of: PictureOf; name: string; whole?: boolean; onClick: () => void }> = ({ of, name, whole, onClick }) => (
  <li className="min-w-0">
    <button type="button" aria-label={`Refine ${name}`} title={name} onClick={onClick} className={cn(TILE, "block border-studio-700 bg-studio-850 transition-colors hover:border-studio-500")}>
      <StudioPicture of={of} alt="" className={whole ? "object-contain" : undefined} />
    </button>
  </li>
);

/** Which picture to refine: one of the video's, one of the gallery, or a file. */
const Choose: React.FC<{ handle: string; drawings: ThumbnailDrawing[] }> = ({ handle, drawings }) => {
  const { photos, busy, addFile, openRefine, setView } = useThumbnails();
  const saved = findPhotos(photos, "all", "");
  const file = async () => {
    const added = await addFile();
    if (added) openRefine({ drawing: added });
  };
  return (
    <Card
      title="Which picture?"
      actions={
        <Button icon={ImagePlus} disabled={busy} onClick={() => void file()}>
          Open a file
        </Button>
      }
    >
      {drawings.length > 0 && (
        <section aria-label="This video's" className="mb-5">
          <h3 className="mb-2 text-label text-studio-400">This video's</h3>
          <ul className="grid grid-cols-2 gap-3 md:grid-cols-3 lg:grid-cols-4">
            {drawings.map((d) => (
              <Choice key={d.id} of={{ handle, drawing: d.id, longest: 480 }} name={`thumbnail ${d.number}`} onClick={() => openRefine({ drawing: d.id })} />
            ))}
          </ul>
        </section>
      )}
      {saved.length > 0 && (
        <section aria-label="From your gallery">
          <div className="mb-2 flex items-center">
            <h3 className="flex-1 text-label text-studio-400">From your gallery</h3>
            {saved.length > FROM_GALLERY && (
              <Button size="sm" variant="ghost" onClick={() => setView("gallery")}>
                See all {saved.length}
              </Button>
            )}
          </div>
          <ul className="grid grid-cols-2 gap-3 md:grid-cols-3 lg:grid-cols-4">
            {saved.slice(0, FROM_GALLERY).map((p) => (
              <Choice key={p.id} of={{ photo: p.id }} name={p.label} whole={p.kind !== "look"} onClick={() => openRefine({ photo: p.id })} />
            ))}
          </ul>
        </section>
      )}
      {drawings.length + saved.length === 0 && <p className="text-body text-studio-400">Make or grab a thumbnail first, or open a file.</p>}
    </Card>
  );
};

/** One picture changed step by step; every step is kept, and any of them can be gone on from (PUB-3). */
export const RefineView: React.FC<{ handle: string; video: string; title: string; drawings: ThumbnailDrawing[]; priceUsd: number; canDraw: boolean; onOpen: OpenPicker }> = ({
  handle,
  video,
  title,
  drawings,
  priceUsd,
  canDraw,
  onOpen,
}) => {
  const { photos, refine, change, editPictures, drawing, changingPhoto, improving, before, busy, setChange, pick, draw, stepAt, closeRefine, use, saveToGallery } = useThumbnails();
  const step = refine?.steps[refine.at];
  if (!refine || !step) return <Choose handle={handle} drawings={drawings} />;

  const thumbnail = "drawing" in step ? drawings.find((d) => d.id === step.drawing) : undefined;
  const photo = "photo" in step ? photos.find((p) => p.id === step.photo) : undefined;
  /** A person or thing: changed alone, in its own shape. */
  const alone = !!photo && photo.kind !== "look";
  const name = thumbnail ? `Thumbnail ${thumbnail.number}` : (photo?.label ?? "");
  const pictureOf = (s: RefineStep, longest: number): PictureOf => ("drawing" in s ? { handle, drawing: s.drawing, longest } : { photo: s.photo, longest });
  const making = !!drawing?.change || !!changingPhoto;
  const working = !!drawing || !!changingPhoto || !!improving;
  const rows = numbered(photos, editPictures).flatMap((id) => photos.find((p) => p.id === id) ?? []);
  const wrong = alone ? undefined : wrongReference(change, 1 + rows.length);

  return (
    <div className="grid grid-cols-1 items-start gap-4 lg:grid-cols-[21rem_minmax(0,1fr)]">
      <Card label="Refine a picture">
        <form
          aria-label={`Refine ${name}`}
          className="space-y-4"
          onSubmit={(e) => {
            e.preventDefault();
            void draw(title, true);
          }}
        >
          <section>
            <div className="flex min-h-7 items-center justify-between">
              <label htmlFor={CHANGE} className="text-body font-semibold text-studio-100">
                What should be different?
              </label>
              {!alone && <ImproveIt box="change" title={title} ready={!!change.trim() && !wrong} />}
            </div>
            <textarea
              id={CHANGE}
              className="ui-field mt-1 h-auto! w-full resize-y py-2!"
              rows={before.change === undefined ? 3 : 6}
              value={change}
              maxLength={alone ? 300 : 1000}
              readOnly={improving === "change"}
              onChange={(e) => setChange(e.target.value)}
              placeholder={alone ? "Shocked, mouth open" : "Bigger car, the sky darker"}
            />
            {wrong && <p className="mt-1 text-label text-suggest-fg">{wrong}</p>}
            <div className="mt-2 flex flex-wrap gap-1.5" role="group" aria-label="Common changes">
              {FIXES[alone ? "thing" : "look"].map((fix) => (
                <button
                  key={fix}
                  type="button"
                  disabled={!!improving}
                  onClick={() => setChange(withFix(change, fix))}
                  className="rounded-full border border-studio-700 px-2.5 py-1 text-label text-studio-300 transition-colors hover:border-studio-500 hover:text-studio-100 disabled:opacity-45"
                >
                  {fix}
                </button>
              ))}
            </div>
          </section>
          {!alone && (
            <section aria-label="Put something in">
              <h2 className="text-body font-semibold text-studio-100">Put something in</h2>
              <ul className="mt-2 grid grid-cols-3 gap-2">
                {rows.map((p, i) => (
                  <li key={p.id} className="relative" title={p.label}>
                    <span className={cn(TILE, "block border-studio-700 bg-studio-850")}>
                      <StudioPicture of={{ photo: p.id }} alt={p.label} />
                    </span>
                    <Name n={FIRST.edit + i} label={p.label} box="change" className="absolute bottom-1 left-1" />
                    <IconButton size="sm" variant="secondary" icon={X} label={`Leave out ${p.label}`} onClick={() => pick(p.id, "edit")} className="absolute right-1 top-1 h-6! w-6!" />
                  </li>
                ))}
                <li className={rows.length === 0 ? "col-span-3" : undefined}>
                  <button
                    type="button"
                    aria-label="Add a person or thing"
                    onClick={() => onOpen("thing", "edit")}
                    className={cn(
                      "flex w-full items-center justify-center gap-2 rounded-control border border-dashed border-studio-600 text-label text-studio-300 transition-colors hover:border-studio-400 hover:text-studio-100",
                      rows.length === 0 ? "h-12" : "aspect-video",
                    )}
                  >
                    <ImagePlus className="h-4 w-4" aria-hidden />
                    {rows.length === 0 && "Add a person or thing"}
                  </button>
                </li>
              </ul>
            </section>
          )}
          <div>
            <Button type="submit" variant="primary" size="lg" className="w-full" icon={making ? Loader2 : WandSparkles} disabled={!canDraw || working || change.trim().length < 3 || !!wrong}>
              {making ? "Refining…" : `Refine, ${priceText(1, priceUsd)}`}
            </Button>
            <p className="mt-2 text-label text-studio-400">{alone ? "Makes a new one in your gallery. This one is kept." : "Makes a new thumbnail for this video. This one is kept."}</p>
          </div>
        </form>
      </Card>
      <Card label="The picture">
        <div className="relative flex aspect-video w-full items-center justify-center overflow-hidden rounded-control border border-studio-800 bg-studio-950">
          <StudioPicture of={pictureOf(step, 1600)} alt={name} className="object-contain" />
          {making && (
            <p className="absolute bottom-3 left-3 flex items-center gap-2 rounded-control bg-black/80 px-3 py-1.5 text-label text-white">
              <Loader2 className="h-4 w-4 animate-spin" aria-hidden /> Refining. It takes about half a minute.
            </p>
          )}
        </div>
        <div className="mt-3 flex flex-wrap items-center gap-2">
          <p className="min-w-0 flex-1 basis-40 truncate text-label text-studio-400" title={thumbnail?.about.asked || name}>
            <span className="font-semibold text-studio-100">{name}</span>
            {thumbnail?.about.asked && ` · ${thumbnail.about.asked}`}
          </p>
          <Button variant="ghost" icon={Images} disabled={making} onClick={closeRefine}>
            Another picture
          </Button>
          {thumbnail && (
            <>
              <IconButton icon={Bookmark} label={`Save thumbnail ${thumbnail.number} to the gallery`} disabled={busy} onClick={() => void saveToGallery(thumbnail.id, galleryName(video, thumbnail))} />
              <Button icon={Check} disabled={busy || thumbnail.inUse} className={thumbnail.inUse ? "text-accent-fg!" : undefined} onClick={() => void use(thumbnail.id)}>
                {thumbnail.inUse ? "In use" : "Use this one"}
              </Button>
            </>
          )}
        </div>
        {thumbnail?.about.notes.map((note) => (
          <p key={note} className="mt-1 text-label text-suggest-fg">
            {note}
          </p>
        ))}
        {refine.steps.length > 1 && (
          <>
            <p className="mb-2 mt-5 text-label text-studio-400">Press a step to compare, or to go on from it.</p>
            <ol aria-label="Steps" className="flex flex-wrap gap-3">
              {refine.steps.map((s, i) => (
                <li key={"drawing" in s ? s.drawing : `photo ${s.photo}`}>
                  <button
                    type="button"
                    aria-pressed={i === refine.at}
                    aria-label={i === 0 ? "Look at the first one" : `Look at change ${i}`}
                    onClick={() => stepAt(i)}
                    className={cn("block w-32 rounded-control text-label", i === refine.at ? "text-studio-100" : "text-studio-400 hover:text-studio-100")}
                  >
                    <span className={cn(TILE, "block bg-studio-850", i === refine.at ? "border-accent-hover ring-2 ring-accent-hover" : "border-studio-700")}>
                      <StudioPicture of={pictureOf(s, 480)} alt="" className={"photo" in s && alone ? "object-contain" : undefined} />
                    </span>
                    <span className="mt-1 block">{i === 0 ? "Before" : `Change ${i}`}</span>
                  </button>
                </li>
              ))}
            </ol>
          </>
        )}
      </Card>
    </div>
  );
};
