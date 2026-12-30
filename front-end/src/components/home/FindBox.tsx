import React, { useEffect, useState } from "react";
import { AppWindow, MessageSquareText, MousePointerClick, Search } from "lucide-react";
import { api } from "../../lib/ipc";
import { hitParts, hitWhere, searchedText } from "../../lib/find";
import type { FindHit, FindResults } from "../../lib/types";
import { useProjectStore } from "../../stores/projectStore";
import { Badge, Button, Notice, cn } from "../ui";

/** How long typing pauses before the search runs. */
const WAIT_MS = 300;
/** Hits shown before "Show all". */
const FIRST = 8;

const KIND = {
  said: { icon: MessageSquareText, label: "Said" },
  window: { icon: AppWindow, label: "Program" },
  click: { icon: MousePointerClick, label: "Clicks" },
} as const;

const HitWords: React.FC<{ text: string }> = ({ text }) => {
  const [before, match, after] = hitParts(text);
  return (
    <span className="block truncate text-label text-studio-300" title={text}>
      {before}
      {match && <mark className="rounded-sm bg-accent/30 px-0.5 text-studio-100">{match}</mark>}
      {after}
    </span>
  );
};

/**
 * One search over every video and recording (FIND-1): what was said, the program in front and
 * the clicks in it. Read from the files on disk; a pick opens the video at that moment.
 */
export const FindBox: React.FC<{ busy: boolean; onOpen: (hit: FindHit) => void }> = ({ busy, onOpen }) => {
  const [query, setQuery] = useState("");
  const [results, setResults] = useState<FindResults | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [searching, setSearching] = useState(false);
  const [all, setAll] = useState(false);

  useEffect(() => {
    const wanted = query.trim();
    setAll(false);
    if (!wanted) {
      setResults(null);
      setError(null);
      setSearching(false);
      return;
    }
    let live = true;
    setSearching(true);
    const timer = window.setTimeout(() => {
      api
        .findEverywhere(wanted, useProjectStore.getState().recentProjects)
        .then((found) => {
          if (!live) return;
          setResults(found);
          setError(null);
        })
        .catch((err) => {
          // A newer search took over; its own answer comes.
          if (live && !String(err).includes("newer search")) setError(String(err));
        })
        .finally(() => live && setSearching(false));
    }, WAIT_MS);
    return () => {
      live = false;
      window.clearTimeout(timer);
    };
  }, [query]);

  const hits = results?.hits ?? [];
  const shown = all ? hits : hits.slice(0, FIRST);
  return (
    <section aria-label="Search every video" className="mt-6">
      <div className="relative">
        <Search className="pointer-events-none absolute left-3 top-1/2 h-4 w-4 -translate-y-1/2 text-studio-500" aria-hidden />
        <input
          type="search"
          aria-label="Search every video and recording"
          placeholder="Search every video: something you said, a program, a click…"
          value={query}
          onChange={(e) => setQuery(e.target.value)}
          className="ui-field w-full py-2 pl-9"
        />
      </div>
      {query.trim() && (
        <div className="mt-2 rounded-panel border border-studio-800 bg-studio-900">
          {searching && !results && <p className="px-4 py-3 text-label text-studio-400">Looking through every video…</p>}
          {error && (
            <Notice tone="danger" className="rounded-panel">
              The search did not work: {error}
            </Notice>
          )}
          {results && hits.length === 0 && (
            <p className="px-4 py-3 text-body text-studio-300">&ldquo;{query.trim()}&rdquo; is not in any video or recording.</p>
          )}
          {shown.length > 0 && (
            <ul aria-label="Found" className={cn("divide-y divide-studio-800", searching && "opacity-70")}>
              {shown.map((hit, i) => {
                const kind = KIND[hit.kind];
                const Icon = kind.icon;
                const opens = hit.atUs !== undefined;
                return (
                  <li key={`${hit.path}-${hit.kind}-${hit.sourceUs}-${i}`}>
                    <button
                      type="button"
                      disabled={busy || !opens}
                      onClick={() => onOpen(hit)}
                      title={opens ? `Open ${hit.name} here` : "Its media is not in the edit"}
                      className="flex w-full items-center gap-3 px-4 py-2.5 text-left hover:bg-studio-850 disabled:cursor-default disabled:hover:bg-transparent"
                    >
                      <span className="inline-flex h-8 w-8 shrink-0 items-center justify-center rounded-control bg-studio-800 text-studio-300" title={kind.label}>
                        <Icon className="h-4 w-4" aria-label={kind.label} />
                      </span>
                      <span className="min-w-0 flex-1 space-y-0.5">
                        <span className="flex min-w-0 items-center gap-2">
                          <span className="truncate text-body font-semibold text-studio-100">{hit.name}</span>
                          {!hit.project && <Badge>Recording</Badge>}
                          {!hit.exact && <Badge>Close match</Badge>}
                        </span>
                        <HitWords text={hit.text} />
                        <span className="block text-meta text-studio-400 sm:hidden">{hitWhere(hit)}</span>
                      </span>
                      <span className="hidden shrink-0 text-meta text-studio-400 sm:block">{hitWhere(hit)}</span>
                    </button>
                  </li>
                );
              })}
            </ul>
          )}
          {results && (
            <div className="flex flex-wrap items-center gap-2 border-t border-studio-800 px-4 py-2.5">
              <p className="min-w-0 flex-1 text-meta text-studio-400">
                {hits.length > 0 && `${results.total} found. `}
                {searchedText(results)}
              </p>
              {hits.length > FIRST && (
                <Button variant="ghost" size="sm" onClick={() => setAll((on) => !on)}>
                  {all ? "Show fewer" : `Show all ${hits.length}`}
                </Button>
              )}
            </div>
          )}
        </div>
      )}
    </section>
  );
};
