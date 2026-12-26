import React, { useEffect, useState } from "react";
import { Check, ImagePlus, Link, Loader2, Search, Trash2, WandSparkles, X } from "lucide-react";
import { api } from "../../lib/ipc";
import { findPhotos, nameFromPath, pickLimit, priceText } from "../../lib/thumbnails";
import type { Photo, PhotoKind } from "../../lib/types";
import { useThumbnails, type PicturesFor } from "../../stores/thumbnailStore";
import { Button, DialogBackdrop, IconButton, cn } from "../ui";
import { StudioPicture, forgetPhoto } from "./StudioPicture";

/** Searching a handful is slower than looking at it. */
const SEARCH_FROM = 9;

const SAYS: Record<PhotoKind, { title: string; about: string; empty: string }> = {
  thing: { title: "Who or what is in it?", about: "They are drawn as they look. A face stays exactly as it is.", empty: "Add your face, a product or a logo. It stays here for every video." },
  look: { title: "Which style to copy?", about: "Copies the layout, lettering and colours, never the words or faces.", empty: "Add a thumbnail you like, from a file or a YouTube link." },
};

/** One line asked over the grid: a name for a file, or what to change on a picture. */
const AskLine: React.FC<{ question: string; start?: string; placeholder: string; max: number; button: string; working: boolean; icon?: typeof Check; onDone: (text: string) => void; onCancel: () => void }> = ({
  question,
  start = "",
  placeholder,
  max,
  button,
  working,
  icon,
  onDone,
  onCancel,
}) => {
  const [text, setText] = useState(start);
  return (
    <form
      className="flex flex-wrap items-end gap-2"
      onSubmit={(e) => {
        e.preventDefault();
        onDone(text.trim());
      }}
    >
      <label className="min-w-0 flex-1 basis-56 text-label text-studio-300">
        {question}
        <input autoFocus className="ui-field mt-1 w-full" value={text} maxLength={max} onChange={(e) => setText(e.target.value)} placeholder={placeholder} />
      </label>
      <Button type="submit" variant="primary" icon={working ? Loader2 : icon} disabled={working || text.trim().length < 3}>
        {button}
      </Button>
      <Button variant="ghost" onClick={onCancel}>
        Cancel
      </Button>
    </form>
  );
};

/** The user's pictures of one kind, over the page: pick some, add one, or change one with words (PUB-3). */
export const PicturePicker: React.FC<{ kind: PhotoKind; into: PicturesFor; priceUsd: number; canDraw: boolean; onClose: () => void }> = ({ kind, into, priceUsd, canDraw, onClose }) => {
  const { photos, draft, editPictures, pick, addPhoto, changePhoto, changingPhoto, removePhoto, busy, error } = useThumbnails();
  const [search, setSearch] = useState("");
  const [link, setLink] = useState("");
  const [naming, setNaming] = useState<string | null>(null);
  const [changing, setChanging] = useState<Photo | null>(null);
  /** Deleting takes a second press: the file goes for good. */
  const [deleting, setDeleting] = useState<string | null>(null);
  const picked = into === "edit" ? editPictures : draft.pictures;
  const all = findPhotos(photos, kind, "");
  const shown = findPhotos(photos, kind, search);
  const limit = pickLimit(photos, picked, kind);
  const says = SAYS[kind];

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== "Escape") return;
      e.stopPropagation();
      onClose();
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, [onClose]);

  const addFile = async () => {
    const path = await api.pickWallpaperSource().catch(() => null);
    if (!path) return;
    // The image model reads a subject's name; a style's is only for the user.
    if (kind === "thing") setNaming(path);
    else await addPhoto(() => api.photoAdd(path, nameFromPath(path).padEnd(3, "."), kind, ""), into);
  };

  return (
    <DialogBackdrop onClose={onClose} label={says.title}>
      <div className="flex max-h-[85vh] w-full max-w-3xl flex-col rounded-panel border border-studio-700 bg-studio-900 shadow-2xl">
        <header className="flex items-start gap-3 p-5 pb-4">
          <div className="min-w-0 flex-1">
            <h2 className="text-title text-studio-100">{says.title}</h2>
            <p className="mt-0.5 text-label text-studio-400">{limit ? `${limit}.` : says.about}</p>
          </div>
          <IconButton icon={X} label="Close" onClick={onClose} />
        </header>
        <div className="space-y-3 px-5 pb-4">
          {naming ? (
            <AskLine
              key={naming}
              question="Who or what is it?"
              start={nameFromPath(naming)}
              placeholder="My face, smiling"
              max={120}
              button="Add it"
              working={busy}
              onDone={(label) => void addPhoto(() => api.photoAdd(naming, label, kind, ""), into).then((added) => added && setNaming(null))}
              onCancel={() => setNaming(null)}
            />
          ) : changing ? (
            <AskLine
              key={changing.id}
              question={`What should be different on “${changing.label}”? The first one is kept.`}
              placeholder="Shocked, mouth open"
              max={300}
              icon={WandSparkles}
              button={changingPhoto ? "Making it…" : `Make it, ${priceText(1, priceUsd)}`}
              working={!!changingPhoto}
              onDone={(words) => void changePhoto(changing.id, words).then((made) => made && setChanging(null))}
              onCancel={() => setChanging(null)}
            />
          ) : (
            (kind === "look" || all.length >= SEARCH_FROM) && (
              <div className="flex flex-wrap gap-2">
                {all.length >= SEARCH_FROM && (
                  <label className="relative min-w-0 flex-1 basis-48">
                    <Search className="pointer-events-none absolute left-2.5 top-1/2 h-4 w-4 -translate-y-1/2 text-studio-500" aria-hidden />
                    <input aria-label="Search your pictures" className="ui-field w-full pl-8!" value={search} onChange={(e) => setSearch(e.target.value)} placeholder="Search" />
                  </label>
                )}
                {kind === "look" && (
                  <form
                    className="flex min-w-0 flex-1 basis-72 gap-2"
                    onSubmit={(e) => {
                      e.preventDefault();
                      void addPhoto(() => api.photoAddLink(link.trim(), ""), into).then((added) => added && setLink(""));
                    }}
                  >
                    <input aria-label="YouTube link" className="ui-field min-w-0 flex-1" value={link} onChange={(e) => setLink(e.target.value)} placeholder="Paste a YouTube link to add its thumbnail" />
                    <Button type="submit" icon={busy ? Loader2 : Link} disabled={busy || !link.trim()}>
                      Add
                    </Button>
                  </form>
                )}
              </div>
            )
          )}
          {error && (
            <p role="alert" className="text-label text-danger-fg">
              {error}
            </p>
          )}
        </div>
        <ul aria-label="Your pictures" className="grid min-h-0 flex-1 grid-cols-2 content-start gap-3 overflow-y-auto px-5 pb-5 pt-0.5 sm:grid-cols-4">
          <li>
            <button
              type="button"
              disabled={busy}
              onClick={() => void addFile()}
              className="flex aspect-video w-full flex-col items-center justify-center gap-1 rounded-control border border-dashed border-studio-600 text-label text-studio-300 transition-colors hover:border-studio-400 hover:text-studio-100 disabled:opacity-45"
            >
              <ImagePlus className="h-5 w-5" aria-hidden /> Add a picture
            </button>
          </li>
          {shown.map((photo) => {
            const on = picked.includes(photo.id);
            return (
              <li key={photo.id} className="group min-w-0">
                <button
                  type="button"
                  aria-pressed={on}
                  aria-label={`${on ? "Leave out" : "Use"} ${photo.label}`}
                  disabled={!on && !!limit}
                  onClick={() => pick(photo.id, into)}
                  className={cn(
                    "relative block aspect-video w-full overflow-hidden rounded-control border bg-studio-850 transition-colors disabled:opacity-45",
                    on ? "border-accent-hover ring-1 ring-accent-hover" : "border-studio-700 hover:border-studio-500",
                  )}
                >
                  <StudioPicture of={{ photo: photo.id }} alt="" className={kind === "look" ? undefined : "object-contain"} />
                  {on && (
                    <span className="absolute left-1.5 top-1.5 flex h-5 w-5 items-center justify-center rounded-full bg-accent text-white">
                      <Check className="h-3.5 w-3.5" aria-hidden />
                    </span>
                  )}
                </button>
                <div className="mt-1 flex h-7 items-center">
                  <p className="min-w-0 flex-1 truncate text-label text-studio-300" title={photo.label}>
                    {photo.label}
                  </p>
                  {deleting === photo.id ? (
                    <Button
                      size="sm"
                      variant="danger"
                      autoFocus
                      disabled={busy}
                      onBlur={() => setDeleting(null)}
                      onClick={() => {
                        setDeleting(null);
                        forgetPhoto(photo.id);
                        void removePhoto(photo.id);
                      }}
                    >
                      Delete?
                    </Button>
                  ) : (
                    <>
                      {kind === "thing" && <IconButton size="sm" icon={WandSparkles} label={`Change ${photo.label} with words`} disabled={!canDraw} onClick={() => setChanging(photo)} />}
                      <IconButton size="sm" icon={Trash2} label={`Delete ${photo.label} from your pictures`} disabled={busy} onClick={() => setDeleting(photo.id)} />
                    </>
                  )}
                </div>
              </li>
            );
          })}
          {shown.length === 0 && <li className="col-span-1 self-center text-label text-studio-400 sm:col-span-3">{search.trim() ? "Nothing matches." : says.empty}</li>}
        </ul>
        <footer className="flex justify-end border-t border-studio-800 px-5 py-3">
          <Button variant="primary" onClick={onClose}>
            Done
          </Button>
        </footer>
      </div>
    </DialogBackdrop>
  );
};
