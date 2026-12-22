import React, { useEffect, useState } from "react";
import { History, MessageSquarePlus } from "lucide-react";
import { api } from "../../lib/ipc";
import { formatTime } from "../../lib/format";
import { IconButton } from "../ui";
import type { ExportChangesView } from "../../lib/types";

/// What changed in the edit since the last video export (DLV-6), each at its time in the edit
/// now, so only those spots need a look. A time moves the playhead there.
export const ChangesSinceExport: React.FC<{
  projectHandle: string;
  revision: number;
  refreshKey?: string;
  onShow: (timeUs: number) => void;
  /** Starts a note for the agent at a change (NOTE-1); none while a short is on show. */
  onNote?: (timeUs: number) => void;
}> = ({ projectHandle, revision, refreshKey, onShow, onNote }) => {
  const [view, setView] = useState<ExportChangesView | null>(null);
  useEffect(() => {
    let live = true;
    api
      .exportChanges(projectHandle)
      .then((found) => {
        if (live) setView(found);
      })
      .catch(() => {
        if (live) setView(null);
      });
    return () => {
      live = false;
    };
  }, [projectHandle, revision, refreshKey]);
  if (!view || view.noneYet) return null;
  const when = view.finishedAt ? ` (${view.finishedAt})` : "";
  if (view.changes.length === 0) {
    return <p className="mx-6 mb-6 text-meta text-studio-500">Nothing changed since the last video export{when}.</p>;
  }
  const count = view.changes.length + view.more;
  return (
    <details open className="mx-6 mb-6 rounded-control border border-studio-800 bg-studio-850 px-4 py-2.5 text-label">
      <summary className="cursor-pointer text-studio-200">
        <History className="inline w-4 h-4 mr-1 -mt-0.5 text-studio-400" />
        Changed since the last video export{when}: {count} {count === 1 ? "change" : "changes"}
      </summary>
      <ul className="mt-2 space-y-0.5" aria-label="Changes since the last video export">
        {view.changes.map((change, i) => (
          <li key={i} className="flex items-center gap-2 text-meta">
            {change.atUs !== undefined ? (
              <button
                type="button"
                className="shrink-0 w-32 whitespace-nowrap text-left font-mono tabular-nums text-accent-fg hover:underline"
                title="Show this moment"
                onClick={() => onShow(change.atUs!)}
              >
                {formatTime(change.atUs)}
                {change.endUs !== undefined ? `–${formatTime(change.endUs)}` : ""}
              </button>
            ) : (
              <span className="shrink-0 w-32 text-studio-500">Whole video</span>
            )}
            <span className="min-w-0 flex-1 text-studio-200">{change.text}</span>
            {onNote && change.atUs !== undefined && (
              <IconButton icon={MessageSquarePlus} size="sm" label={`Add a note at ${formatTime(change.atUs)}`} onClick={() => onNote(change.atUs!)} />
            )}
          </li>
        ))}
        {view.more > 0 && <li className="text-meta text-studio-500">and {view.more} more</li>}
      </ul>
    </details>
  );
};
