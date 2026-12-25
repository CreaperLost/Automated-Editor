import React, { useEffect, useState } from "react";
import { Film } from "lucide-react";
import { api } from "../../lib/ipc";
import { cn } from "../ui";

/** Pictures shown before, so a page that comes back draws them at once. */
const known = new Map<string, string | null>();
/** Few at a time: a new picture is a frame decoded from a long video. */
const AT_ONCE = 2;
let running = 0;
const waiting: (() => void)[] = [];

async function load(path: string): Promise<string | null> {
  if (running >= AT_ONCE) await new Promise<void>((go) => waiting.push(go));
  running += 1;
  try {
    return await api.homePicture(path);
  } finally {
    running -= 1;
    waiting.shift()?.();
  }
}

/** A project's or a recording's picture: its thumbnail, else a frame of it. */
export const FolderPicture: React.FC<{ path: string; className?: string; children?: React.ReactNode }> = ({ path, className, children }) => {
  const [url, setUrl] = useState(() => known.get(path) ?? null);
  useEffect(() => {
    let current = true;
    setUrl(known.get(path) ?? null);
    // Asked again each time the page shows: the thumbnail may be a new one.
    void load(path)
      .then((next) => {
        known.set(path, next);
        if (current) setUrl(next);
      })
      .catch(() => undefined);
    return () => {
      current = false;
    };
  }, [path]);
  return (
    <span className={cn("relative block aspect-video shrink-0 overflow-hidden rounded-control border border-studio-800 bg-studio-850", className)}>
      {url ? (
        <img src={url} alt="" className="h-full w-full object-cover" draggable={false} />
      ) : (
        <span className="absolute inset-0 inline-flex items-center justify-center text-studio-600">
          <Film className="h-6 w-6" aria-hidden />
        </span>
      )}
      {children}
    </span>
  );
};
