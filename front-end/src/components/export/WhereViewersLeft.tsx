import React, { useState } from "react";
import { RefreshCw, TrendingDown } from "lucide-react";
import { formatTime } from "../../lib/format";
import { useViewersStore } from "../../stores/viewersStore";
import { Button, cn } from "../ui";

/**
 * Where real viewers left the posted video (VIEW-1), from YouTube through Zernio, beside the
 * places the retention review guessed. The same places show on the timeline: red where people
 * left, an amber dashed line where the AI guessed. A time moves the playhead there.
 */
export const WhereViewersLeft: React.FC<{ onShow: (timeUs: number) => void }> = ({ onShow }) => {
  const { view, fetching, error, fetch } = useViewersStore();
  const [link, setLink] = useState("");
  const read = !!view?.youtubeId;
  const wrong = view?.guesses.filter((g) => g.right === false) ?? [];
  const time = (us: number) => (
    <button type="button" className="shrink-0 w-14 text-left font-mono tabular-nums text-accent-fg hover:underline" title="Show this moment" onClick={() => onShow(us)}>
      {formatTime(us)}
    </button>
  );
  return (
    <details className="rounded-control border border-studio-800 bg-studio-850 px-4 py-2.5 text-label" open={read || undefined}>
      <summary className="cursor-pointer text-studio-200">
        <TrendingDown className="inline w-4 h-4 mr-1 -mt-0.5 text-danger-fg" />
        Where real viewers left
        {read && view!.marks.length > 0 ? `: ${view!.marks.length} ${view!.marks.length === 1 ? "place" : "places"}` : ""}
      </summary>
      <div className="mt-2 space-y-2 text-meta">
        {read ? (
          <p className="text-studio-300">
            “{view!.title || view!.youtubeId}”, read from YouTube {view!.fetchedAt}.
            {view!.againstSimilar ? ` It held viewers ${view!.againstSimilar}.` : ""}
          </p>
        ) : (
          <p className="text-studio-400">
            Once the video is posted and has some views, YouTube says where people stopped watching. It shows here and on the
            timeline in red, beside the AI's guesses (amber). Free, takes a few seconds.
          </p>
        )}
        {read && view!.marks.length > 0 && (
          <ul className="space-y-0.5" aria-label="Where real viewers left">
            {view!.marks.map((m, i) => (
              <li key={i} className="flex items-start gap-2">
                {time(m.startUs)}
                <span className="min-w-0 flex-1 text-studio-200">
                  <span className="text-danger-fg font-medium">{m.leftPercent}% left</span> ({m.fromPercent}% to {m.toPercent}% still watching)
                  {m.words ? <>, during “{m.words}”</> : null}.{" "}
                  <span className={m.guessed ? "text-success-fg" : "text-studio-500"}>{m.guessed ? `The AI guessed it (${m.guessed}).` : "The AI did not guess it."}</span>
                </span>
              </li>
            ))}
          </ul>
        )}
        {wrong.length > 0 && (
          <ul className="space-y-0.5" aria-label="Guesses where viewers stayed">
            {wrong.map((g, i) => (
              <li key={i} className="flex items-start gap-2">
                {time(g.startUs)}
                <span className="min-w-0 flex-1 text-studio-400">The AI guessed people would leave here ({g.kind}), but they stayed.</span>
              </li>
            ))}
          </ul>
        )}
        {!read && (view?.guesses.length ?? 0) > 0 && (
          <p className="text-studio-400">The AI's {view!.guesses.length} guesses are on the timeline already.</p>
        )}
        {view?.notes.map((note, i) => (
          <p key={i} className="text-studio-400">{note}.</p>
        ))}
        {error && (
          <p role="alert" className="text-danger-fg">
            {error}
          </p>
        )}
        <div className="flex items-center gap-2">
          <input
            className={cn("h-8 min-w-0 flex-1 rounded-control border border-studio-700 bg-studio-900 px-2 text-label text-studio-100 placeholder:text-studio-500")}
            placeholder="YouTube link (if posted elsewhere)"
            aria-label="The video's YouTube link"
            value={link}
            disabled={fetching}
            onChange={(e) => setLink(e.target.value)}
          />
          <Button size="sm" icon={RefreshCw} disabled={fetching} onClick={() => void fetch(link.trim() || undefined)}>
            {fetching ? "Reading from YouTube…" : read ? "Read again" : "Read from YouTube"}
          </Button>
        </div>
      </div>
    </details>
  );
};
