import React, { useEffect, useState } from "react";
import { createPortal } from "react-dom";
import { Search, X } from "lucide-react";
import { findPhotos } from "../../lib/thumbnails";
import type { Photo, PhotoKind } from "../../lib/types";
import { useThumbnails } from "../../stores/thumbnailStore";
import { Button, DialogBackdrop, IconButton, Segmented, cn } from "../ui";
import { DeletePhoto, PhotoActions } from "./PhotoActions";
import { TILE } from "./RequestParts";
import { StudioPicture } from "./StudioPicture";

const SHOWS: { value: PhotoKind | "all"; label: string }[] = [
  { value: "all", label: "All" },
  { value: "look", label: "Thumbnails" },
  { value: "thing", label: "People and things" },
];

/** One picture large, with what can be done with it. */
const Large: React.FC<{ photo: Photo; videoOpen: boolean; onClose: () => void }> = ({ photo, videoOpen, onClose }) => {
  const error = useThumbnails((s) => s.error);
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== "Escape") return;
      e.stopPropagation();
      onClose();
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, [onClose]);
  return createPortal(
    <DialogBackdrop onClose={onClose} label={photo.label}>
      <div className="flex max-h-[90vh] w-full max-w-4xl flex-col rounded-panel border border-studio-700 bg-studio-900 p-5 shadow-2xl">
        <header className="mb-3 flex items-center gap-3">
          <h2 className="min-w-0 flex-1 truncate text-title text-studio-100" title={photo.label}>
            {photo.label}
          </h2>
          <IconButton icon={X} label="Close" onClick={onClose} />
        </header>
        <div className="mb-4 aspect-video min-h-0 w-full overflow-hidden rounded-control border border-studio-800 bg-studio-950">
          <StudioPicture of={{ photo: photo.id, longest: 1280 }} alt={photo.label} className="object-contain" />
        </div>
        {error && (
          <p role="alert" className="mb-3 text-label text-danger-fg">
            {error}
          </p>
        )}
        <PhotoActions photo={photo} videoOpen={videoOpen} onDone={onClose} />
      </div>
    </DialogBackdrop>,
    document.body,
  );
};

/** Every picture the user saved, for all their videos: look at one, use it, or delete it (PUB-3). */
export const GalleryView: React.FC<{ videoOpen: boolean }> = ({ videoOpen }) => {
  const { photos, setView } = useThumbnails();
  const [kind, setKind] = useState<PhotoKind | "all">("all");
  const [search, setSearch] = useState("");
  const [large, setLarge] = useState<string | null>(null);
  const shown = findPhotos(photos, kind, search);
  const open = photos.find((p) => p.id === large);
  if (photos.length === 0)
    return (
      <div className="flex min-h-72 flex-col items-center justify-center rounded-panel border border-studio-800 bg-studio-900 p-5 text-center">
        <p className="text-title text-studio-100">Nothing saved yet</p>
        <p className="mb-4 mt-1 max-w-sm text-body text-studio-400">Thumbnails you grab or save are kept here for every video, with the people and things you add.</p>
        <Button onClick={() => setView("grab")}>Grab a thumbnail</Button>
      </div>
    );
  return (
    <>
      <div className="mb-4 flex flex-wrap items-center gap-3">
        <Segmented label="What to show" value={kind} options={SHOWS} onChange={setKind} />
        <label className="relative min-w-0 flex-1 basis-48 sm:max-w-xs">
          <Search className="pointer-events-none absolute left-2.5 top-1/2 h-4 w-4 -translate-y-1/2 text-studio-500" aria-hidden />
          <input aria-label="Search the gallery" className="ui-field w-full pl-8!" value={search} onChange={(e) => setSearch(e.target.value)} placeholder="Search" />
        </label>
        <p className="ml-auto text-label tabular-nums text-studio-400">
          {shown.length} {shown.length === 1 ? "picture" : "pictures"}
        </p>
      </div>
      <ul aria-label="Gallery" className="grid grid-cols-2 gap-4 md:grid-cols-3 lg:grid-cols-4">
        {shown.map((photo) => (
          <li key={photo.id} className="min-w-0">
            <button type="button" aria-label={`Look at ${photo.label}`} onClick={() => setLarge(photo.id)} className={cn(TILE, "block border-studio-700 bg-studio-850 transition-colors hover:border-studio-500")}>
              <StudioPicture of={{ photo: photo.id }} alt="" className={photo.kind === "look" ? undefined : "object-contain"} />
            </button>
            <div className="mt-1 flex h-7 items-center">
              <p className="min-w-0 flex-1 truncate text-label text-studio-300" title={photo.label}>
                {photo.label}
              </p>
              <DeletePhoto photo={photo} />
            </div>
          </li>
        ))}
      </ul>
      {shown.length === 0 && <p className="text-body text-studio-400">{search.trim() ? "Nothing matches." : "Nothing of this kind is saved yet."}</p>}
      {open && <Large photo={open} videoOpen={videoOpen} onClose={() => setLarge(null)} />}
    </>
  );
};
