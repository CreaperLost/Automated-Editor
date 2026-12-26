import React, { useState } from "react";
import { Download, Sparkles, Trash2, WandSparkles } from "lucide-react";
import type { Photo } from "../../lib/types";
import { useThumbnails } from "../../stores/thumbnailStore";
import { Button, IconButton } from "../ui";

/** Deleting takes a second press: the file goes for good. */
export const DeletePhoto: React.FC<{ photo: Photo; size?: "sm" | "md"; onDeleted?: () => void }> = ({ photo, size = "sm", onDeleted }) => {
  const { busy, removePhoto } = useThumbnails();
  const [sure, setSure] = useState(false);
  if (!sure) return <IconButton size={size} icon={Trash2} label={`Delete ${photo.label}`} disabled={busy} onClick={() => setSure(true)} />;
  return (
    <Button
      size={size}
      variant="danger"
      autoFocus
      disabled={busy}
      onBlur={() => setSure(false)}
      onClick={() => {
        setSure(false);
        void removePhoto(photo.id).then(onDeleted);
      }}
    >
      Delete?
    </Button>
  );
};

/** What can be done with one of the library's pictures. */
export const PhotoActions: React.FC<{ photo: Photo; videoOpen: boolean; onDone?: () => void }> = ({ photo, videoOpen, onDone }) => {
  const { makeWith, openRefine, saveAs } = useThumbnails();
  const first = videoOpen ? undefined : "Pick a video first";
  return (
    <div className="flex flex-wrap items-center gap-2">
      <Button
        icon={Sparkles}
        disabled={!videoOpen}
        title={first ?? "For the next thumbnails you make"}
        onClick={() => {
          onDone?.();
          makeWith(photo.id);
        }}
      >
        {photo.kind === "look" ? "Copy its style" : "Put it in a thumbnail"}
      </Button>
      <Button
        icon={WandSparkles}
        disabled={!videoOpen}
        title={first ?? "Change it with words. This one is kept."}
        onClick={() => {
          onDone?.();
          openRefine({ photo: photo.id });
        }}
      >
        Refine
      </Button>
      <Button variant="ghost" icon={Download} onClick={() => void saveAs(photo.id)}>
        Save as a file
      </Button>
      <span className="ml-auto">
        <DeletePhoto photo={photo} size="md" onDeleted={onDone} />
      </span>
    </div>
  );
};
