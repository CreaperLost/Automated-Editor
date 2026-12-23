import type { DockviewApi } from "dockview-react";

/// The preview panel takes the shape of what it shows (UI-19), so the picture has no bars
/// beside it: the panels around it take the room it doesn't need.

/** Bars this thin (pixels, both sides together) are left alone. */
const CLOSE_ENOUGH_PX = 4;
/** The most the dock's gaps take from a panel's size. */
const DOCK_GAPS_PX = 12;

export interface Size {
  width: number;
  height: number;
}

/** The side of the preview that stays; the other follows it. */
export type Lead = "width" | "height";

/** How much wider (positive) or narrower the picture's box is than `aspect` at its height. */
export function extraWidth(box: Size, aspect: number): number {
  return box.width - box.height * aspect;
}

/** Whether a picture of `aspect` fills `box` but for [`CLOSE_ENOUGH_PX`]. */
export function fills(box: Size, aspect: number): boolean {
  const extra = extraWidth(box, aspect);
  // Too tall: the bars are above and below.
  return extra > 0 ? extra <= CLOSE_ENOUGH_PX : -extra / aspect <= CLOSE_ENOUGH_PX;
}

/** The panel's size that gives its picture box `aspect`, keeping the `lead` side. */
export function fittedPanel(panel: Size, box: Size, aspect: number, lead: Lead): Size {
  return lead === "height"
    ? { width: Math.round(panel.width - box.width + box.height * aspect), height: panel.height }
    : { width: panel.width, height: Math.round(panel.height - box.height + box.width / aspect) };
}

const sizeOf = (element: Element): Size => {
  const { width, height } = element.getBoundingClientRect();
  return { width, height };
};

/** Which divider is being dragged: the side of the preview it changes. */
function dragLead(target: EventTarget | null): Lead | null {
  const sash = target instanceof Element ? target.closest(".dv-sash") : null;
  if (!sash) return null;
  const { width, height } = sizeOf(sash);
  // An upright divider is between panels side by side.
  return height > width ? "width" : "height";
}

/**
 * Keeps the preview panel at the shape of its picture box `box` until the returned function is
 * called: when a divider is dragged, the window or a panel beside it changes, or `aspect` does.
 */
export function keepPreviewShape(dock: () => DockviewApi | null, box: HTMLElement, aspect: () => number): () => void {
  let frame = 0;
  let drag: Lead | null = null;
  // The size nothing more could be done about: the panels around are at their smallest.
  let settled = "";
  const key = () => {
    const { width, height } = sizeOf(box);
    return `${Math.round(width)}x${Math.round(height)}:${aspect()}`;
  };
  const resize = (lead: Lead) => {
    const group = dock()?.getPanel("preview")?.group;
    const picture = sizeOf(box);
    if (!group || picture.width <= 0 || picture.height <= 0 || fills(picture, aspect())) return;
    const panel = sizeOf(group.element);
    const next = fittedPanel(panel, picture, aspect(), lead);
    const side = lead === "height" ? "width" : "height";
    group.api.setSize({ [side]: next[side] });
    // The dock takes its gaps out of the size asked for: ask for those few pixels too, or the
    // panel gets smaller with every fit.
    const short = next[side] - sizeOf(group.element)[side];
    if (short !== 0 && Math.abs(short) <= DOCK_GAPS_PX) group.api.setSize({ [side]: next[side] + short });
  };
  /** Dragged wider than the panel under it gives way for: the timeline makes the room. */
  const takeFromTimeline = () => {
    const group = dock()?.getPanel("preview")?.group;
    const timeline = dock()?.getPanel("timeline")?.group;
    if (!group || !timeline) return;
    const panel = sizeOf(group.element);
    const missing = fittedPanel(panel, sizeOf(box), aspect(), "width").height - panel.height;
    const below = timeline.element.getBoundingClientRect();
    if (missing <= CLOSE_ENOUGH_PX || below.top < group.element.getBoundingClientRect().bottom) return;
    timeline.api.setSize({ height: Math.round(below.height - missing) });
    resize("width");
  };
  const fit = () => {
    frame = 0;
    // A panel fills the window (UI-30): the sizes under it stay as they were.
    if (!box.isConnected || dock()?.hasMaximizedGroup() || key() === settled) return;
    if (drag) {
      // The dragged divider belongs to the pointer: only the other side follows.
      resize(drag);
      if (drag === "width") takeFromTimeline();
      return;
    }
    // Its height, and the width that goes with it; where the panels beside it can't give or
    // take that much, its width and the height that goes with that.
    resize("height");
    resize("width");
    settled = key();
  };
  const schedule = () => {
    if (!frame) frame = requestAnimationFrame(fit);
  };
  const onDown = (event: PointerEvent) => {
    drag = dragLead(event.target);
  };
  const onUp = () => {
    if (!drag) return;
    drag = null;
    settled = "";
    schedule();
  };
  const resized = new ResizeObserver(schedule);
  resized.observe(box);
  window.addEventListener("pointerdown", onDown, true);
  window.addEventListener("pointerup", onUp, true);
  window.addEventListener("pointercancel", onUp, true);
  schedule();
  return () => {
    cancelAnimationFrame(frame);
    resized.disconnect();
    window.removeEventListener("pointerdown", onDown, true);
    window.removeEventListener("pointerup", onUp, true);
    window.removeEventListener("pointercancel", onUp, true);
  };
}
