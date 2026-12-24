import test from "node:test";
import assert from "node:assert/strict";
import { closePage, dom } from "./dom";
import { finishBeforeClosing, watchChanges } from "../src/lib/closing";
import { useSaveStatusStore } from "../src/stores/saveStatusStore";

const stop = watchChanges();
test.after(() => {
  stop();
  closePage();
});

const timed = async () => {
  const from = Date.now();
  await finishBeforeClosing();
  return Date.now() - from;
};

test("closing with nothing changed is at once", async () => {
  assert.ok((await timed()) < 200);
});

test("closing takes typed text as if the field was left, and waits for its save", async () => {
  const field = dom.document.createElement("input");
  dom.document.body.append(field);
  let landed = false;
  field.addEventListener("blur", () => {
    useSaveStatusStore.getState().begin();
    setTimeout(() => {
      landed = true;
      useSaveStatusStore.getState().succeed();
    }, 1_000);
  });
  field.focus();
  await finishBeforeClosing();
  assert.ok(landed);
});

test("a change a moment ago gets the time its save waits", async () => {
  dom.document.body.dispatchEvent(new dom.Event("input", { bubbles: true }));
  assert.ok((await timed()) >= 600);
});

test("a save that never lands does not keep the window open", async () => {
  useSaveStatusStore.getState().begin();
  assert.ok((await timed()) < 3_000);
  useSaveStatusStore.getState().succeed();
});
