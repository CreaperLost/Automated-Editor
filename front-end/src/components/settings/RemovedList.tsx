import React, { useState } from "react";
import { Undo2 } from "lucide-react";
import type { Removed } from "../../lib/types";
import { Button } from "../ui";

const when = (iso: string) => {
  const at = new Date(iso);
  return Number.isNaN(at.getTime())
    ? iso
    : at.toLocaleString(undefined, { day: "numeric", month: "short", year: "numeric", hour: "numeric", minute: "2-digit" });
};

/// Presets or styles that were removed (ORG-2), closed until opened: each with when, and Bring
/// back, which puts it back under its name. The app keeps the last 50.
export const RemovedList: React.FC<{
  noun: "presets" | "styles";
  removed: Removed[];
  onBringBack: (id: string) => Promise<unknown>;
}> = ({ noun, removed, onBringBack }) => {
  const [busy, setBusy] = useState<string>();
  return (
    <details className="group rounded-control border border-studio-800">
      <summary className="flex items-center justify-between gap-2 px-3 py-1.5 cursor-pointer select-none text-studio-300">
        <span>Removed {noun}</span>
        <span className="text-meta text-studio-500">{removed.length}</span>
      </summary>
      <ul aria-label={`Removed ${noun}`} className="divide-y divide-studio-800/60 border-t border-studio-800">
        {removed.map((r) => (
          <li key={r.id} className="flex items-center gap-3 px-3 py-1.5">
            <span className="min-w-0 flex-1">
              <span className="block truncate text-studio-200">{r.name}</span>
              <span className="block text-meta text-studio-500">Removed {when(r.removedAt)}</span>
            </span>
            <Button
              type="button"
              size="sm"
              variant="ghost"
              icon={Undo2}
              disabled={!!busy}
              onClick={() => {
                setBusy(r.id);
                void onBringBack(r.id).finally(() => setBusy(undefined));
              }}
            >
              Bring back
            </Button>
          </li>
        ))}
      </ul>
    </details>
  );
};
