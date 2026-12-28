import React from "react";
import { TrendingDown } from "lucide-react";
import { formatTime } from "../../lib/format";
import { useViewersStore } from "../../stores/viewersStore";
import type { ViewerGuess, ViewerMark } from "../../lib/types";

export function viewerMarkText(m: ViewerMark): string {
  const guess = m.guessed ? ` The AI guessed it too (${m.guessed}).` : " The AI did not guess it.";
  return `${m.leftPercent}% of viewers left at ${formatTime(m.startUs)} (${m.fromPercent}% to ${m.toPercent}% still watching)${m.words ? `, during "${m.words}"` : ""}.${guess}`;
}

export function viewerGuessText(g: ViewerGuess): string {
  const verdict = g.right === true ? " Real viewers left here too." : g.right === false ? " Real viewers stayed." : "";
  return `The AI guessed viewers would leave at ${formatTime(g.startUs)} (${g.kind})${g.why ? `: ${g.why}${/[.!?…]$/.test(g.why.trim()) ? "" : "."}` : "."}${verdict}`;
}

/**
 * On the ruler (VIEW-1): red where many real viewers left the posted video, an amber line under
 * where the retention review guessed they would. Click one to go there.
 */
export const ViewerMarks: React.FC<{ pct: (us: number) => string; onSeek: (us: number) => void }> = ({ pct, onSeek }) => {
  const view = useViewersStore((s) => s.view);
  if (!view) return null;
  // At least a sliver, so a one-point drop on a long video still shows.
  const width = (a: number, b: number) => `max(4px, ${pct(Math.max(0, b - a))})`;
  return (
    <>
      {view.guesses.map((g, i) => (
        <button
          key={`g${i}`}
          type="button"
          className="absolute bottom-0 h-1.5 z-10 border-b-2 border-dashed border-suggest hover:border-suggest-fg"
          style={{ left: pct(g.startUs), width: width(g.startUs, g.endUs) }}
          title={`${viewerGuessText(g)} Click to go there.`}
          aria-label={viewerGuessText(g)}
          onPointerDown={(event) => event.stopPropagation()}
          onClick={() => onSeek(g.startUs)}
        />
      ))}
      {view.marks.map((m, i) => (
        <button
          key={`m${i}`}
          type="button"
          className="absolute top-0 bottom-0 z-10 bg-danger/25 border-l-2 border-danger text-danger-fg hover:bg-danger/40"
          style={{ left: pct(m.startUs), width: width(m.startUs, m.endUs) }}
          title={`${viewerMarkText(m)} Click to go there.`}
          aria-label={viewerMarkText(m)}
          onPointerDown={(event) => event.stopPropagation()}
          onClick={() => onSeek(m.startUs)}
        >
          <span className="absolute bottom-0.5 left-0.5 flex items-center gap-0.5 rounded-sm bg-studio-950/80 px-1 text-meta font-mono tabular-nums whitespace-nowrap">
            <TrendingDown size={11} />
            {m.leftPercent}%
          </span>
        </button>
      ))}
    </>
  );
};
