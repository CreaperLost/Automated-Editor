import React, { useState } from "react";
import { Download, Loader2 } from "lucide-react";
import { useThumbnails } from "../../stores/thumbnailStore";
import { Card } from "../navigation/Page";
import { Button } from "../ui";
import { PhotoActions } from "./PhotoActions";
import { StudioPicture } from "./StudioPicture";

/** The thumbnail of any YouTube video, from its link, kept in the library (PUB-3). */
export const GrabView: React.FC<{ videoOpen: boolean }> = ({ videoOpen }) => {
  const { photos, grabbed, grabbing, grab } = useThumbnails();
  const [text, setText] = useState("");
  const rows = grabbed.flatMap((id) => photos.find((p) => p.id === id) ?? []);
  return (
    <div className="space-y-4">
      <Card label="Grab a thumbnail">
        <form
          onSubmit={(e) => {
            e.preventDefault();
            // A link that failed stays, to correct or try again.
            void grab(text).then((failed) => setText(failed.join("\n")));
          }}
        >
          <label htmlFor="grab-links" className="text-body font-semibold text-studio-100">
            YouTube links
          </label>
          <p className="mb-2 text-label text-studio-400">Paste one, or several at once. Free, and each thumbnail is kept in your gallery at the largest size YouTube has.</p>
          <div className="flex flex-wrap items-start gap-2">
            <textarea
              id="grab-links"
              className="ui-field h-auto! min-w-0 flex-1 basis-72 resize-y py-2!"
              rows={2}
              value={text}
              readOnly={grabbing}
              onChange={(e) => setText(e.target.value)}
              onKeyDown={(e) => {
                if (e.key !== "Enter" || e.shiftKey || e.nativeEvent.isComposing) return;
                e.preventDefault();
                e.currentTarget.form?.requestSubmit();
              }}
              placeholder="https://www.youtube.com/watch?v=…"
            />
            <Button type="submit" variant="primary" size="lg" icon={grabbing ? Loader2 : Download} disabled={grabbing || !text.trim()}>
              {grabbing ? "Grabbing…" : "Grab"}
            </Button>
          </div>
        </form>
      </Card>
      {rows.length > 0 && (
        <ul aria-label="Grabbed thumbnails" className={rows.length === 1 ? "max-w-3xl" : "grid grid-cols-1 gap-4 lg:grid-cols-2"}>
          {rows.map((photo) => (
            <li key={photo.id} className="rounded-panel border border-studio-800 bg-studio-900 p-4">
              <div className="aspect-video w-full overflow-hidden rounded-control border border-studio-800 bg-studio-950">
                <StudioPicture of={{ photo: photo.id, longest: 1280 }} alt={photo.label} className="object-contain" />
              </div>
              <p className="my-3 truncate text-body text-studio-100" title={photo.label}>
                {photo.label}
              </p>
              <PhotoActions photo={photo} videoOpen={videoOpen} />
            </li>
          ))}
        </ul>
      )}
    </div>
  );
};
