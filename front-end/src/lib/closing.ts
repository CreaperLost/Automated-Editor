import { callsAfter, callsStarted } from "./ipc";
import { useSaveStatusStore } from "../stores/saveStatusStore";

/** Longer than any save waits for the next change of a slider or of typed text. */
const SETTLE_MS = 700;
/** The app closes the window after 3 s whatever happens here (`CLOSE_WITHIN` in lib.rs). */
const AT_MOST_MS = 2_600;
const STEP_MS = 40;

let changedAt = Number.NEGATIVE_INFINITY;

/** Remembers when the user last typed, clicked or dragged; returns how to stop. */
export function watchChanges(): () => void {
  const note = () => {
    changedAt = Date.now();
  };
  const kinds = ["input", "keydown", "pointerup"] as const;
  for (const kind of kinds) document.addEventListener(kind, note, true);
  return () => kinds.forEach((kind) => document.removeEventListener(kind, note, true));
}

const isTyping = (el: Element | null): el is HTMLElement =>
  !!el && (el.matches("input, textarea, select") || (el as HTMLElement).isContentEditable === true);

/**
 * What closing the window waits for: text still being typed is taken as if the user had left
 * the field, a change made a moment ago gets its save, and every save lands. At once when the
 * user changed nothing lately.
 */
export async function finishBeforeClosing(): Promise<void> {
  const from = Date.now();
  const calls = callsStarted();
  const field = document.activeElement;
  let until = changedAt + SETTLE_MS;
  if (isTyping(field)) {
    field.blur();
    until = Math.max(until, from + STEP_MS);
  }
  while (Date.now() - from < AT_MOST_MS) {
    if (Date.now() >= until && useSaveStatusStore.getState().pending === 0 && callsAfter(calls) === 0) return;
    await new Promise((resolve) => setTimeout(resolve, STEP_MS));
  }
}
