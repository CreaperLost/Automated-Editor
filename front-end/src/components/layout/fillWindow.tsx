import React, { useEffect, useState } from "react";
import { Maximize2, Minimize2 } from "lucide-react";
import type { DockviewApi, IDockviewHeaderActionsProps } from "dockview-react";
import { formatBinding, useHotkeyStore } from "../../stores/hotkeyStore";
import { IconButton, modalOpen } from "../ui";
import { activeDock, type DockPanelId } from "./dockLayout";

/// One key fills the window with a panel (UI-30). The dock hides the others and keeps their
/// sizes, so the panels stay mounted: the playhead, the timeline's zoom and the selection stay,
/// and the preview plays on. It is never saved as the user's layout (`saveLayout`).

/** Fills the window with `id`'s group, or puts everything back. */
export function toggleFill(dock: DockviewApi | null, id: string | undefined) {
  if (!dock) return;
  if (dock.hasMaximizedGroup()) return dock.exitMaximizedGroup();
  const panel = id ? dock.getPanel(id) : undefined;
  if (panel) dock.maximizeGroup(panel);
}

/** The front panel of the group under `target`. */
export function panelUnder(dock: DockviewApi, target: Element | null): string | undefined {
  return dock.groups.find((g) => !!target && g.element.contains(target))?.activePanel?.id;
}

/** Listens for the key, and for Esc while a panel fills the window. */
export function useFillKey(dock: () => DockviewApi | null) {
  useEffect(() => {
    let under: Element | null = null;
    const onMove = (event: PointerEvent) => {
      under = event.target instanceof Element ? event.target : null;
    };
    const onKeyDown = (event: KeyboardEvent) => {
      const api = dock();
      if (!api || event.defaultPrevented || event.repeat || modalOpen()) return;
      if ((event.target as HTMLElement | null)?.closest?.("input, textarea, select, [contenteditable='true'], [role='menu'], [role='dialog']")) return;
      const back = event.key === "Escape" && api.hasMaximizedGroup();
      if (!back && useHotkeyStore.getState().actionFor(event) !== "fillWindow") return;
      // An open menu or popover takes Esc first.
      if (back && document.querySelector("[role='menu'], [role='dialog']")) return;
      event.preventDefault();
      toggleFill(api, panelUnder(api, under) ?? api.activePanel?.id);
    };
    window.addEventListener("pointermove", onMove, { passive: true, capture: true });
    // Before the editor's own keys, where Esc clears the selection.
    window.addEventListener("keydown", onKeyDown, true);
    return () => {
      window.removeEventListener("pointermove", onMove, true);
      window.removeEventListener("keydown", onKeyDown, true);
    };
  }, []);
}

const FillToggle: React.FC<{ dock: DockviewApi; onToggle: () => void }> = ({ dock, onToggle }) => {
  const [filled, setFilled] = useState(dock.hasMaximizedGroup());
  useEffect(() => {
    const changed = dock.onDidMaximizedGroupChange(() => setFilled(dock.hasMaximizedGroup()));
    return () => changed.dispose();
  }, [dock]);
  const key = useHotkeyStore((s) => s.bindings.fillWindow[0]);
  const hint = key ? ` (${formatBinding(key)})` : "";
  return (
    <IconButton
      icon={filled ? Minimize2 : Maximize2}
      size="sm"
      label={filled ? `Put the panels back${key ? ` (${formatBinding(key)} or Esc)` : " (Esc)"}` : `Fill the window with this panel${hint}`}
      onClick={onToggle}
    />
  );
};

/** The button in a panel's own bar (the preview and the timeline have no title bar). */
export const FillButton: React.FC<{ panel: DockPanelId }> = ({ panel }) => {
  const dock = activeDock();
  return dock ? <FillToggle dock={dock} onToggle={() => toggleFill(activeDock(), panel)} /> : null;
};

/** The button at the end of a tab group's title bar. */
export const FillAction: React.FC<IDockviewHeaderActionsProps> = ({ containerApi, activePanel, panels }) =>
  panels.length === 1 && (activePanel?.id === "preview" || activePanel?.id === "timeline") ? null : (
    <div className="h-full flex items-center pr-1">
      <FillToggle dock={containerApi} onToggle={() => toggleFill(containerApi, activePanel?.id)} />
    </div>
  );
