import React, { useEffect, useState } from "react";
import { ImageIcon } from "lucide-react";
import { api } from "../../lib/ipc";
import { cn } from "../ui";

/** A drawing of the open video, or a picture of the library. */
export type PictureOf = { drawing: string; handle: string; longest?: number } | { photo: string; longest?: number };

/** Pictures read before: a drawing's id names its bytes, so it never goes stale. */
const known = new Map<string, string>();
const MOST_KNOWN = 120;

const keyOf = (of: PictureOf) => ("photo" in of ? `photo ${of.photo} ${of.longest ?? "small"}` : `${of.handle} ${of.drawing} ${of.longest ?? "whole"}`);

function keep(key: string, url: string) {
  known.set(key, url);
  const oldest = known.keys().next().value;
  if (known.size > MOST_KNOWN && oldest !== undefined) known.delete(oldest);
}

/** A library id can be given again to another picture once it is removed. */
export const forgetPhoto = (id: string) => {
  for (const key of [...known.keys()]) if (key.startsWith(`photo ${id} `)) known.delete(key);
};

export const StudioPicture: React.FC<{ of: PictureOf; alt: string; className?: string }> = ({ of, alt, className }) => {
  const key = keyOf(of);
  const [read, setRead] = useState<{ key: string; url?: string }>({ key, url: known.get(key) });
  useEffect(() => {
    let current = true;
    const ready = known.get(key);
    setRead({ key, url: ready });
    if (!ready) {
      void ("photo" in of ? api.photoPicture(of.photo, of.longest) : api.thumbnailPicture(of.handle, of.drawing, of.longest))
        .then((url) => {
          keep(key, url);
          if (current) setRead({ key, url });
        })
        // A picture whose file is gone stays an empty frame.
        .catch(() => undefined);
    }
    return () => {
      current = false;
    };
    // `key` says all of `of`.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [key]);
  const url = read.key === key ? read.url : known.get(key);
  return url ? (
    <img src={url} alt={alt} className={cn("h-full w-full object-cover", className)} draggable={false} />
  ) : (
    <span role="img" aria-label={alt} className="flex h-full w-full items-center justify-center text-studio-600">
      <ImageIcon className="h-6 w-6" aria-hidden />
    </span>
  );
};
