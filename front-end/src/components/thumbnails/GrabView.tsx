import React, { useState } from "react";
import { Check, Download, Loader2, X } from "lucide-react";
import { useThumbnails } from "../../stores/thumbnailStore";
import { videoFacts } from "../../lib/thumbnails";
import { Card } from "../navigation/Page";
import { Button, IconButton, cn } from "../ui";
import { PhotoActions } from "./PhotoActions";
import { StudioPicture } from "./StudioPicture";

/** A channel's latest videos, to pick which thumbnails to keep. */
const ChannelPicks: React.FC = () => {
  const { channel, keeping, pickVideo, pickAllVideos, keepPicked, closeChannel } = useThumbnails();
  if (!channel) return null;
  const open = channel.videos.filter((v) => !channel.kept.includes(v.id));
  const count = channel.picked.length;
  return (
    <Card
      title={`${channel.name || "This channel"}: latest videos`}
      label="Pick thumbnails from the channel"
      actions={<IconButton icon={X} label="Close the channel" disabled={!!keeping} onClick={closeChannel} />}
    >
      <p className="mb-3 text-label text-studio-400">
        Pick the thumbnails whose style you want to copy. They are kept in your gallery under the channel's name. Shorts are left out.
      </p>
      <ul aria-label="The channel's videos" className="grid grid-cols-2 gap-3 sm:grid-cols-3 lg:grid-cols-5">
        {channel.videos.map((video) => {
          const kept = channel.kept.includes(video.id);
          const on = channel.picked.includes(video.id);
          return (
            <li key={video.id} className="min-w-0">
              <button
                type="button"
                aria-pressed={on}
                aria-label={kept ? `${video.title}, kept` : `${on ? "Leave out" : "Pick"} ${video.title}`}
                disabled={kept || !!keeping}
                onClick={() => pickVideo(video.id)}
                className={cn(
                  "relative block aspect-video w-full overflow-hidden rounded-control border bg-studio-850 transition-colors",
                  on ? "border-accent-hover ring-1 ring-accent-hover" : "border-studio-700 hover:border-studio-500",
                  kept && "opacity-60",
                )}
              >
                <img src={video.preview} alt="" loading="lazy" className="h-full w-full object-cover" />
                {(on || kept) && (
                  <span className={cn("absolute left-1.5 top-1.5 flex h-5 items-center justify-center gap-1 rounded-full text-white", kept ? "bg-studio-700 px-2 text-label" : "w-5 bg-accent")}>
                    <Check className="h-3.5 w-3.5" aria-hidden />
                    {kept && "Kept"}
                  </span>
                )}
              </button>
              <p className="mt-1 line-clamp-2 text-label text-studio-200" title={video.title}>
                {video.title}
              </p>
              <p className="text-label text-studio-500">{videoFacts(video.views, video.published)}</p>
            </li>
          );
        })}
      </ul>
      <div className="mt-4 flex flex-wrap items-center gap-2">
        <Button variant="primary" icon={keeping ? Loader2 : Download} disabled={!!keeping || count === 0} onClick={() => void keepPicked()}>
          {keeping ? `Keeping ${Math.min(keeping.done + 1, keeping.of)} of ${keeping.of}…` : count === 0 ? "Keep the picked ones" : `Keep ${count} in the gallery`}
        </Button>
        {open.length > 0 && (
          <Button disabled={!!keeping} onClick={() => pickAllVideos(count < open.length)}>
            {count < open.length ? "Pick all" : "Pick none"}
          </Button>
        )}
        <span className="text-label text-studio-400">Free.</span>
      </div>
    </Card>
  );
};

/** The thumbnail of any YouTube video, from its link, kept in the library; a channel's link lists its videos to pick from (PUB-3). */
export const GrabView: React.FC<{ videoOpen: boolean }> = ({ videoOpen }) => {
  const { photos, grabbed, grabbing, keeping, grab } = useThumbnails();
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
          <p className="mb-2 text-label text-studio-400">
            Paste a video's link, or several at once, or a channel's link to pick from its latest videos. Free, and each thumbnail is kept in your gallery at the
            largest size YouTube has.
          </p>
          <div className="flex flex-wrap items-start gap-2">
            <textarea
              id="grab-links"
              className="ui-field h-auto! min-w-0 flex-1 basis-72 resize-y py-2!"
              rows={2}
              value={text}
              readOnly={grabbing || !!keeping}
              onChange={(e) => setText(e.target.value)}
              onKeyDown={(e) => {
                if (e.key !== "Enter" || e.shiftKey || e.nativeEvent.isComposing) return;
                e.preventDefault();
                e.currentTarget.form?.requestSubmit();
              }}
              placeholder="https://www.youtube.com/watch?v=…  or  youtube.com/@channel"
            />
            <Button type="submit" variant="primary" size="lg" icon={grabbing ? Loader2 : Download} disabled={grabbing || !!keeping || !text.trim()}>
              {grabbing ? "Grabbing…" : "Grab"}
            </Button>
          </div>
        </form>
      </Card>
      <ChannelPicks />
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
