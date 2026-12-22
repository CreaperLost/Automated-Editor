import { closePage, dom } from "./dom";
import test, { after } from "node:test";
import assert from "node:assert/strict";
import { HOTKEY_ACTIONS, clickHint, formatBinding, hotkeyHint, useHotkeyStore } from "../src/stores/hotkeyStore";
import { clipboardMenu, dropControlClick, onEditMenu, runEditMenu } from "../src/lib/macMenu";
import { useProjectStore } from "../src/stores/projectStore";

after(closePage);

// MAC-11
test("a binding reads as the system writes it", () => {
  for (const [binding, windows, mac] of [
    ["Mod+KeyZ", "Ctrl+Z", "⌘Z"],
    ["Mod+Shift+KeyZ", "Ctrl+Shift+Z", "⇧⌘Z"],
    ["Mod+Shift+Alt+KeyD", "Ctrl+Shift+Alt+D", "⌥⇧⌘D"],
    ["Shift+ArrowLeft", "Shift+←", "⇧←"],
    ["Shift+Backspace", "Shift+Backspace", "⇧⌫"],
    ["Delete", "Delete", "⌦"],
    ["Digit1", "1", "1"],
    ["Mod+Numpad3", "Ctrl+Num 3", "⌘Num 3"],
    ["NumpadAdd", "Num +", "Num +"],
    ["Shift+Equal", "Shift+=", "⇧="],
    ["Space", "Space", "Space"],
  ]) {
    assert.equal(formatBinding(binding, false), windows);
    assert.equal(formatBinding(binding, true), mac);
  }
});

test("no default shortcut shows Ctrl or a joining + on a Mac, nor ⌘ on Windows", () => {
  for (const binding of HOTKEY_ACTIONS.flatMap((a) => a.defaults)) {
    assert.doesNotMatch(formatBinding(binding, true), /Ctrl|Shift|Alt|\S\+/);
    assert.doesNotMatch(formatBinding(binding, false), /[⌘⇧⌥⌫⌦]/);
  }
});

test("hints follow the user's own binding", () => {
  const { bindings, setBindings, reset } = useHotkeyStore.getState();
  assert.equal(hotkeyHint(bindings, "deselectAll", false), " (Ctrl+D)");
  assert.equal(hotkeyHint(bindings, "deselectAll", true), " (⌘D)");
  setBindings("deselectAll", ["Shift+KeyX"]);
  assert.equal(hotkeyHint(useHotkeyStore.getState().bindings, "deselectAll", true), " (⇧X)");
  setBindings("deselectAll", []);
  assert.equal(hotkeyHint(useHotkeyStore.getState().bindings, "deselectAll", true), "");
  reset();
});

test("a Mac's hints never ask for Ctrl+click, its right-click", () => {
  assert.equal(clickHint("add", false), "Shift/Ctrl+click");
  assert.equal(clickHint("alone", false), "Alt+click");
  assert.equal(clickHint("add", true), "⇧ or ⌘-click");
  assert.equal(clickHint("alone", true), "⌥-click");
});

test("the Edit menu undoes typing in a text field, and the timeline elsewhere", () => {
  const globals = globalThis as Record<string, unknown>;
  globals.CustomEvent = dom.CustomEvent; // jsdom refuses Node's own.
  const { document } = dom;
  const typed: string[] = [];
  document.execCommand = (command: string) => typed.push(command) > 0;
  const edited: string[] = [];
  const off = onEditMenu((action) => edited.push(action));

  document.body.innerHTML = `<input id="text"><input id="slider" type="range"><textarea id="area"></textarea>`;
  const focus = (id: string) => (document.getElementById(id) as HTMLElement).focus();
  runEditMenu("undo");
  assert.deepEqual([typed, edited], [[], ["undo"]], "nothing focused: the timeline");
  focus("text");
  runEditMenu("redo");
  focus("area");
  runEditMenu("selectAll");
  assert.deepEqual([typed, edited], [["redo", "selectAll"], ["undo"]], "typing: the field");
  focus("slider");
  runEditMenu("undo");
  assert.deepEqual(edited, ["undo", "undo"], "a slider holds no text");
  document.getElementById("slider")!.blur();
  document.body.insertAdjacentHTML("beforeend", "<div data-modal></div>");
  runEditMenu("undo");
  assert.deepEqual(edited, ["undo", "undo"], "a dialog is open: not the timeline");
  off();
});

test("the click WebKit sends after a Ctrl+click's menu does nothing", () => {
  const { document } = dom;
  document.body.innerHTML = "<button></button>";
  let clicks = 0;
  document.querySelector("button")!.addEventListener("click", () => clicks++);
  dom.addEventListener("click", dropControlClick, true);
  const click = (init: MouseEventInit) =>
    document.querySelector("button")!.dispatchEvent(new dom.MouseEvent("click", { bubbles: true, cancelable: true, ...init }));
  click({ ctrlKey: true });
  assert.equal(clicks, 0);
  click({ metaKey: true });
  click({});
  assert.equal(clicks, 2);
  dom.removeEventListener("click", dropControlClick, true);
});

test("Copy and Paste in the menu are the timeline's only when no text is meant", () => {
  const { document } = dom;
  document.body.innerHTML = `<input id="text">`;
  const edited: string[] = [];
  const off = onEditMenu((action) => edited.push(action));
  /** Whether the page took the event from WebKit. */
  const ask = (name: string) => {
    const event = new dom.Event(name, { bubbles: true, cancelable: true });
    clipboardMenu(event as unknown as Event);
    return event.defaultPrevented;
  };
  useProjectStore.setState({ selectedClipIds: [] });
  assert.equal(ask("beforecopy"), false, "no clip selected: Copy stays grey");
  useProjectStore.setState({ selectedClipIds: ["c1"] });
  assert.ok(ask("beforecopy") && ask("beforepaste"));
  assert.deepEqual(edited, [], "asking does nothing yet");
  assert.ok(ask("copy") && ask("paste"));
  assert.deepEqual(edited, ["copy", "paste"]);
  document.getElementById("text")!.focus();
  assert.ok(!ask("beforecopy") && !ask("copy") && !ask("beforepaste") && !ask("paste"));
  assert.deepEqual(edited, ["copy", "paste"], "a text field keeps the system's own");
  off();
});
