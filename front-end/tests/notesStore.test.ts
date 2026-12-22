import test from "node:test";
import assert from "node:assert/strict";
(globalThis as unknown as { window: unknown }).window ??= globalThis;
import { workspacePanels } from "../src/components/layout/dockLayout";
import { api } from "../src/lib/ipc";
import type { NoteView, OpenedProject } from "../src/lib/types";
import { useProjectStore } from "../src/stores/projectStore";
import { startNotesSync, useNotesStore } from "../src/stores/notesStore";

const project = (projectHandle: string, revision: number, shortView?: string) =>
  ({ projectHandle, revision, name: "T", durationUs: 8_000_000, assets: [], sequence: { tracks: [], magnetic: true }, diagnostics: [], shorts: [], shortView }) as unknown as OpenedProject;
const note = (id: string, editedUs: number | null = 1_000_000): NoteView => ({ id, text: id, media: "rec", sourceUs: 1_000_000, createdAt: "", editedUs });
const settle = () => new Promise((done) => setTimeout(done, 5));
const open = (p: OpenedProject) => useProjectStore.setState({ openedProject: p, isPlaying: false, currentTimeUs: 2_000_000 });

test("Notes is a panel of Edit and Faceless, not of Shorts or Clips", () => {
  assert.ok(workspacePanels("edit").includes("notes") && workspacePanels("faceless").includes("notes"));
  assert.ok(!workspacePanels("shorts").includes("notes") && !workspacePanels("clips").includes("notes"));
});

test("a note is held to the moment it was started at, and kept when saving fails", async () => {
  open(project("a", 1));
  const added: unknown[] = [];
  api.projectNoteAnchor = async (_, editedUs) => ({ media: "rec", sourceUs: editedUs + 500 });
  api.projectNoteAdd = async () => {
    throw new Error("disk full");
  };
  const store = useNotesStore.getState();
  await store.start();
  store.change({ text: "Too slow", mark: { shape: "circle", x: 0.1, y: 0.1, w: 0.2, h: 0.2 } });
  // An agent's edit and a moved playhead meanwhile change nothing about it.
  open(project("a", 2));
  useProjectStore.setState({ currentTimeUs: 5_000_000 });
  await store.save();
  assert.equal(useNotesStore.getState().draft?.text, "Too slow");
  assert.match(useNotesStore.getState().error ?? "", /disk full/);
  api.projectNoteAdd = async (...args) => {
    added.push(args);
    return [note("n1")];
  };
  await store.save();
  assert.deepEqual(added, [["a", { media: "rec", sourceUs: 2_000_500 }, "Too slow", { shape: "circle", x: 0.1, y: 0.1, w: 0.2, h: 0.2 }]]);
  assert.equal(useNotesStore.getState().draft, null);
  assert.equal(useNotesStore.getState().notes.length, 1);
});

test("no note starts while a short is on show", async () => {
  open(project("a", 1, "s1"));
  await useNotesStore.getState().start();
  assert.equal(useNotesStore.getState().draft, null);
});

test("notes are read again at each revision and leave with their project", async () => {
  const asked: string[] = [];
  api.projectNotes = async (handle) => {
    asked.push(handle);
    return [note(handle)];
  };
  open(project("a", 1));
  const stop = startNotesSync();
  await settle();
  open(project("a", 2));
  await settle();
  assert.deepEqual(asked, ["a", "a"]);
  // A slow answer about the old project never shows in the new one.
  let answer: (notes: NoteView[]) => void = () => undefined;
  api.projectNotes = (handle) => (handle === "a" ? new Promise((done) => (answer = done)) : Promise.resolve([note("b")]));
  open(project("a", 3));
  open(project("b", 1));
  assert.deepEqual(useNotesStore.getState().notes, []);
  await settle();
  answer([note("late")]);
  await settle();
  assert.deepEqual(useNotesStore.getState().notes.map((n) => n.id), ["b"]);
  stop();
});
