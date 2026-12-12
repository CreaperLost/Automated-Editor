import React, { useEffect, useState } from "react";
import { Plus, RotateCcw, X } from "lucide-react";
import {
  HOTKEY_ACTIONS,
  bindingFromEvent,
  formatBinding,
  useHotkeyStore,
} from "../../stores/hotkeyStore";
import { loadFavourites, useLayoutsStore } from "../../stores/layoutsStore";
import { BUILT_IN_LAYOUTS } from "../../lib/types";

/** One shortcut line: an action, or a layout to switch to. */
interface Row {
  id: string;
  label: string;
  list: string[];
  set: (list: string[]) => void;
  /** Back to the default (actions only; Reset all puts layouts back on 1–6). */
  reset?: () => void;
}

/** Which binding is waiting for a key press: a slot of a row, or a new one. */
type Capture = { id: string; index: number | "new" };

const LAYOUTS = "Layouts";
/** The categories, in the order the actions list them, then layouts: one tab each. */
const GROUPS = [...new Set(HOTKEY_ACTIONS.map((a) => a.group)), LAYOUTS];
/** Rows in the largest category: every tab is that tall, so switching never moves the page. */
const MOST_ROWS = Math.max(...GROUPS.map((g) => HOTKEY_ACTIONS.filter((a) => a.group === g).length));

/// Keyboard shortcuts, a page of Settings, with a tab per category: click a shortcut and press the new keys, +
/// adds another key for the same action, × removes one. A key taken from another action moves
/// here. The Layouts tab binds keys that switch the layout from the playhead (LAY-2).
export const HotkeysPage: React.FC = () => {
  const bindings = useHotkeyStore((s) => s.bindings);
  const layoutKeys = useHotkeyStore((s) => s.layoutKeys);
  const setBindings = useHotkeyStore((s) => s.setBindings);
  const setLayoutKeys = useHotkeyStore((s) => s.setLayoutKeys);
  const reset = useHotkeyStore((s) => s.reset);
  const favourites = useLayoutsStore((s) => s.favourites);
  const [capture, setCapture] = useState<Capture | null>(null);
  const [notice, setNotice] = useState<string>();
  const [group, setGroup] = useState(GROUPS[0]);

  useEffect(() => {
    void loadFavourites();
  }, []);

  const rows: (Row & { group: string })[] = [
    ...HOTKEY_ACTIONS.map(({ action, label, group }) => ({
      id: action,
      label,
      group,
      list: bindings[action],
      set: (list: string[]) => setBindings(action, list),
      reset: () => reset(action),
    })),
    ...[
      ...BUILT_IN_LAYOUTS.map((b) => ({ id: `builtin:${b.name}`, label: b.name })),
      ...favourites.map((f) => ({ id: `fav:${f.id}`, label: `${f.name} (favourite)` })),
    ].map(({ id, label }) => ({
      id,
      label,
      group: LAYOUTS,
      list: layoutKeys[id] ?? [],
      set: (list: string[]) => setLayoutKeys(id, list),
    })),
  ];

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      // Waiting for keys, they set the shortcut instead of reaching anything else. Otherwise
      // they work as in any page of Settings (Tab, the side list, the search field); the
      // editor's shortcuts stay off while Settings is open.
      if (!capture) return;
      event.preventDefault();
      event.stopImmediatePropagation();
      if (event.key === "Escape" && !event.ctrlKey && !event.metaKey && !event.shiftKey && !event.altKey) {
        setCapture(null);
        return;
      }
      const binding = bindingFromEvent(event);
      if (!binding) return; // A modifier on its own: wait for the key it goes with.
      const row = rows.find((r) => r.id === capture.id);
      if (!row) return;
      const owner = rows.find((r) => r.id !== row.id && r.list.includes(binding));
      const list = [...row.list];
      if (capture.index === "new") list.push(binding);
      else list[capture.index] = binding;
      row.set(list);
      setNotice(owner ? `${formatBinding(binding)} was moved here from “${owner.label}”.` : undefined);
      setCapture(null);
    };
    // Capture phase, so the timeline's own listener never sees these keys.
    window.addEventListener("keydown", onKeyDown, true);
    return () => window.removeEventListener("keydown", onKeyDown, true);
  });

  const chip = (active: boolean) =>
    `h-6 px-2 rounded border font-mono text-meta transition-colors ${
      active
        ? "border-accent-hover bg-accent/30 text-white animate-pulse"
        : "border-studio-700 bg-studio-850 text-studio-200 hover:border-studio-500"
    }`;

  const shown = rows.filter((r) => r.group === group);

  return (
    <div className="flex flex-col">
      <div className="flex items-start gap-2">
        <p className="flex-1 text-meta text-studio-500">
          {capture
            ? "Press the new keys now. Esc cancels."
            : group === LAYOUTS
              ? "A layout key uses that layout from the playhead to the next change. Pressed while playing, it shows at once, and the presses undo as one step."
              : "Click a shortcut to change it, + to add another key for the same action."}
          {notice && <span className="block mt-1 text-suggest-fg">{notice}</span>}
        </p>
        <button
          type="button"
          onClick={() => {
            reset();
            setNotice("All shortcuts are back to their defaults.");
          }}
          className="shrink-0 flex items-center gap-1 px-2 py-1 rounded-sm text-meta text-studio-400 hover:text-white hover:bg-studio-800"
        >
          <RotateCcw className="w-3 h-3" />
          Reset all
        </button>
      </div>

      <div role="tablist" aria-label="Shortcut categories" className="flex flex-wrap gap-1 pt-3">
        {GROUPS.map((g) => {
          const count = rows.filter((r) => r.group === g).length;
          return (
            <button
              key={g}
              type="button"
              role="tab"
              aria-selected={g === group}
              onClick={() => {
                setGroup(g);
                setCapture(null);
              }}
              className={`px-3 py-1.5 rounded-control text-label font-medium transition-colors ${
                g === group ? "bg-accent text-white" : "text-studio-400 hover:text-white hover:bg-studio-800"
              }`}
            >
              {g}
              <span className={`ml-1.5 text-meta ${g === group ? "text-white/70" : "text-studio-600"}`}>{count}</span>
            </button>
          );
        })}
      </div>

      <div role="tabpanel" aria-label={group} className="py-3">
        <section>
          <div
            className="divide-y divide-studio-800/60 overflow-y-auto"
            style={{ minHeight: `${MOST_ROWS * 2.25}rem`, maxHeight: `${MOST_ROWS * 2.25}rem` }}
          >
            {shown.map(({ id, label, list, set, reset: resetRow }) => (
              <div key={id} className="h-9 flex items-center justify-between gap-3">
                <span className="text-xs text-studio-300 truncate">{label}</span>
                <div className="flex flex-wrap items-center justify-end gap-1 shrink-0">
                  {list.length === 0 && capture?.id !== id && <span className="text-meta text-studio-600">None</span>}
                  {list.map((binding, index) => {
                    const active = capture?.id === id && capture.index === index;
                    return (
                      <span key={binding} className="group relative">
                        <button
                          type="button"
                          onClick={() => setCapture({ id, index })}
                          className={chip(active)}
                          title="Click, then press the new keys"
                        >
                          {active ? "Press keys…" : formatBinding(binding)}
                        </button>
                        {!active && (
                          <button
                            type="button"
                            aria-label={`Remove ${formatBinding(binding)} from ${label}`}
                            onClick={() => set(list.filter((b) => b !== binding))}
                            className="absolute -top-1.5 -right-1.5 hidden group-hover:flex w-3.5 h-3.5 items-center justify-center rounded-full bg-studio-700 text-studio-200 hover:bg-danger"
                          >
                            <X className="w-2.5 h-2.5" />
                          </button>
                        )}
                      </span>
                    );
                  })}
                  {capture?.id === id && capture.index === "new" ? (
                    <span className={chip(true)}>Press keys…</span>
                  ) : (
                    <button
                      type="button"
                      aria-label={`Add a shortcut for ${label}`}
                      onClick={() => setCapture({ id, index: "new" })}
                      className="h-6 w-6 flex items-center justify-center rounded-sm border border-dashed border-studio-700 text-studio-500 hover:text-white hover:border-studio-500"
                    >
                      <Plus className="w-3 h-3" />
                    </button>
                  )}
                  {resetRow ? (
                    <button
                      type="button"
                      aria-label={`Reset ${label}`}
                      title="Back to the default"
                      onClick={resetRow}
                      className="h-6 w-6 flex items-center justify-center rounded-sm text-studio-600 hover:text-white hover:bg-studio-800"
                    >
                      <RotateCcw className="w-3 h-3" />
                    </button>
                  ) : (
                    <span className="h-6 w-6" aria-hidden />
                  )}
                </div>
              </div>
            ))}
          </div>
        </section>
      </div>
    </div>
  );
};
