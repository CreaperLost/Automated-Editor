import React from "react";
import { Loader2, Undo2, Wand } from "lucide-react";
import { withReference } from "../../lib/thumbnails";
import type { PhotoKind } from "../../lib/types";
import { useThumbnails, type PicturesFor, type RequestBox } from "../../stores/thumbnailStore";
import { Button, cn } from "../ui";

export type OpenPicker = (kind: PhotoKind, into: PicturesFor) => void;

export const IDEA = "thumbnail-idea";
export const CHANGE = "thumbnail-change";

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
export const Name: React.FC<{ n: number; label: string; box: RequestBox; className?: string }> = ({ n, label, box, className }) => (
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

export const TILE = "aspect-video w-full overflow-hidden rounded-control border";

/** Rewrites the request in its box, to read before it is sent; pressed again after that, it is undone. */
export const ImproveIt: React.FC<{ box: RequestBox; title: string; ready: boolean }> = ({ box, title, ready }) => {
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
