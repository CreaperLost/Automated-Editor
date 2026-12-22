import { modalOpen } from "../components/ui";
import { isMac } from "../stores/hotkeyStore";
import { listenTo } from "./windowSync";

/**
 * The Mac's Edit menu (`mac_menu` in lib.rs; other systems have no such menu). A key press
 * reaches the page first, so these come from a click in the menu, or from a key the page left
 * alone: undo in a text field, or any of them while the page has no keyboard focus.
 */
export type EditMenuAction = "undo" | "redo" | "selectAll";

const MENU_EVENT = "aeroedits-edit-menu";
const TEXT_TYPES = /^(text|search|url|email|tel|password|number)$/;

/** Whether `element` holds text being typed, with an undo history of its own. */
export function typesText(element: Element | null): boolean {
  if (!element) return false;
  if (element.tagName === "INPUT") return TEXT_TYPES.test((element as HTMLInputElement).type);
  return element.tagName === "TEXTAREA" || element.closest("[contenteditable='true']") !== null;
}

/** Does a menu item: to the text being typed, else to the editor, unless a dialog is open. */
export function runEditMenu(action: EditMenuAction) {
  if (typesText(document.activeElement)) document.execCommand(action);
  else if (!modalOpen()) window.dispatchEvent(new CustomEvent(MENU_EVENT, { detail: action }));
}

/**
 * Ctrl+click is a Mac's right-click, but WebKit sends a click after the menu it opens, which
 * would also select, seek or press: that click goes no further.
 */
export function dropControlClick(event: MouseEvent) {
  if (event.ctrlKey && event.button === 0) event.stopImmediatePropagation();
}

/** Follows the Mac's menu bar and right-click; returns the unsubscribe. Nothing elsewhere. */
export function startMacMenu(): () => void {
  if (!isMac) return () => undefined;
  const unlisten = listenTo<EditMenuAction>(MENU_EVENT, runEditMenu);
  window.addEventListener("click", dropControlClick, true);
  return () => {
    unlisten();
    window.removeEventListener("click", dropControlClick, true);
  };
}

/** Calls `run` for menu items meant for the editor; returns the unsubscribe. */
export function onEditMenu(run: (action: EditMenuAction) => void): () => void {
  const listener = (event: Event) => run((event as CustomEvent<EditMenuAction>).detail);
  window.addEventListener(MENU_EVENT, listener);
  return () => window.removeEventListener(MENU_EVENT, listener);
}
