import React, { useEffect, useRef, useState } from "react";
import { Search } from "lucide-react";
import { useProjectStore } from "../../stores/projectStore";
import { api } from "../../lib/ipc";
import { seekPlayback } from "../../lib/playbackControl";
import { SearchHit, SearchResults } from "../../lib/types";
import { Badge, EmptyState, List, Panel, RowTime, Summary, TopBar, cn, useListKeysFor } from "../ui";
import { formatTime } from "../../lib/format";

/** The excerpt with the hit (between `[` and `]`) in bold. */
function Excerpt({ text }: { text: string }) {
  const match = /^(.*?)\[(.*)\](.*)$/s.exec(text);
  if (!match) return <>{text}</>;
  return (
    <>
      {match[1]}
      <strong className="text-studio-100 font-semibold">{match[2]}</strong>
      {match[3]}
    </>
  );
}

function where(hit: SearchHit): React.ReactNode {
  if (hit.status === "plays") return <Badge tone="success">plays</Badge>;
  if (hit.status === "cut") return <Badge tone="danger">cut</Badge>;
  return <Badge>{hit.short ? "short" : "not placed"}</Badge>;
}

/// Search: a word or phrase in every transcript (the recording, imported takes and videos),
/// including what the edit cut out. Click a hit to go to it (a cut one: to the join over it).
export const SearchPanel: React.FC = () => {
  const handle = useProjectStore((s) => s.openedProject?.projectHandle);
  const revision = useProjectStore((s) => s.openedProject?.revision);
  const captionsVersion = useProjectStore((s) => s.captionsVersion);
  const [query, setQuery] = useState("");
  const [results, setResults] = useState<SearchResults | null>(null);
  const [error, setError] = useState<string | null>(null);
  const asked = useRef(0);

  // Searches as you type (after a short pause), and again when the edit or a transcript changes.
  // Every run starts a new ask, so an answer to a query since cleared or changed is dropped.
  useEffect(() => {
    const id = ++asked.current;
    if (!handle || query.trim().length < 2) {
      setResults(null);
      setError(null);
      return;
    }
    const timer = window.setTimeout(() => {
      void api
        .sourceSearch(handle, query)
        .then((next) => {
          if (id !== asked.current) return;
          setResults(next);
          setError(null);
        })
        .catch((err) => id === asked.current && setError(String(err)));
    }, 200);
    return () => window.clearTimeout(timer);
  }, [handle, query, revision, captionsVersion]);

  const hits = results?.hits ?? [];
  const go = (hit: SearchHit) => {
    if (hit.editedUs === undefined) return;
    seekPlayback(hit.editedUs);
    useProjectStore.getState().revealPlayhead();
  };
  const keys = useListKeysFor(hits, { onMove: go, onPlay: go });

  if (!handle) return <EmptyState>Open a project to search what was said.</EmptyState>;

  return (
    <Panel
      top={
        <TopBar
          lead={
            <label className="flex flex-1 items-center gap-2 h-8 px-2 rounded-control bg-studio-850 border border-studio-700 focus-within:border-accent/60">
              <Search className="w-4 h-4 text-studio-400 shrink-0" aria-hidden />
              <input
                value={query}
                onChange={(e) => setQuery(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === "ArrowDown" && hits.length > 0) {
                    e.preventDefault();
                    keys.listRef.current?.focus();
                  }
                }}
                placeholder="Search what was said, cut parts too"
                aria-label="Search every transcript"
                className="flex-1 min-w-0 bg-transparent text-label text-studio-100 placeholder:text-studio-500 outline-hidden"
              />
            </label>
          }
        >
          {results && (
            <Summary className="text-studio-400">
              {results.total} hit{results.total === 1 ? "" : "s"} in {results.streams} transcript{results.streams === 1 ? "" : "s"}
              {results.total > results.hits.length ? ` (first ${results.hits.length})` : ""}
            </Summary>
          )}
        </TopBar>
      }
    >
      {error && <p role="alert" className="px-3 py-2 text-label text-danger-fg">{error}</p>}
      {results && hits.length === 0 && <EmptyState>Not said in any transcript.</EmptyState>}
      {hits.length > 0 && (
        <List label="Search hits" keys={keys} hint="Up and down move and go there, Enter goes there">
          {hits.map((hit, index) => (
            <li
              key={`${hit.stream}:${hit.firstWord}`}
              role="option"
              aria-selected={index === keys.cursor}
              onPointerDown={keys.rowProps(index).onPointerDown}
              onClick={() => go(hit)}
              title={hit.editedUs === undefined ? `In ${hit.media}, not on the timeline` : undefined}
              className={cn(
                "mx-1 rounded-control px-2 py-1.5 space-y-0.5 transition-colors",
                index === keys.cursor && "ring-1 ring-inset ring-accent/50",
                hit.editedUs !== undefined ? "cursor-pointer hover:bg-studio-850" : "opacity-70",
              )}
            >
              <div className="flex items-center gap-2 text-meta text-studio-500">
                <RowTime>{hit.editedUs !== undefined ? formatTime(hit.editedUs) : formatTime(hit.sourceStartUs)}</RowTime>
                <span className="flex-1 min-w-0 truncate">{hit.short ?? hit.media}</span>
                {!hit.exact && <span>close</span>}
                {where(hit)}
              </div>
              <p className="text-label text-studio-400">
                <Excerpt text={hit.excerpt} />
              </p>
            </li>
          ))}
        </List>
      )}
    </Panel>
  );
};
