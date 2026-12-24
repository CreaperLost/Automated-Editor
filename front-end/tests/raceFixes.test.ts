import test from "node:test";
import assert from "node:assert/strict";
import { settle } from "./hooks";
import { api } from "../src/lib/ipc";
import { useFacelessStore } from "../src/stores/facelessStore";
import { useProjectStore } from "../src/stores/projectStore";
import { seekPlayback } from "../src/lib/playbackControl";
import { updateAudio } from "../src/lib/audioQueue";
import type { AudioSettings, FacelessProduction, OpenedProject } from "../src/lib/types";

/** Answers handed out by hand, in the order the test chooses. */
function deferred<T>() {
  const pending: { resolve: (value: T) => void; reject: (err: Error) => void }[] = [];
  const call = () => new Promise<T>((resolve, reject) => pending.push({ resolve, reject }));
  return { call, pending };
}

// GAP-003
test("a late faceless status never replaces a newer project's or a cleared state", async () => {
  const answers = deferred<FacelessProduction | null>();
  api.facelessStatus = answers.call;
  const production = (topic: string) => ({ topic }) as unknown as FacelessProduction;
  const store = useFacelessStore.getState();

  const a = store.refresh("A");
  const b = store.refresh("B");
  answers.pending[1].resolve(production("B"));
  answers.pending[0].resolve(production("A"));
  await Promise.all([a, b]);
  assert.equal(useFacelessStore.getState().path, "B");
  assert.equal(useFacelessStore.getState().production?.topic, "B");

  const c = store.refresh("C");
  const cleared = store.refresh(null);
  answers.pending[2].resolve(production("C"));
  await Promise.all([c, cleared]);
  assert.deepEqual([useFacelessStore.getState().path, useFacelessStore.getState().production], [null, null]);

  // An older read of the same project loses to a newer one.
  const old = store.refresh("D");
  const fresh = store.refresh("D");
  answers.pending[4].resolve(production("D new"));
  answers.pending[3].resolve(production("D old"));
  await Promise.all([old, fresh]);
  assert.equal(useFacelessStore.getState().production?.topic, "D new");
});

// GAP-010
test("quick audio changes go one at a time on the latest revision and both land", async () => {
  const project = (revision: number, audio: Partial<AudioSettings>) =>
    ({ projectHandle: "p", revision, audio }) as unknown as OpenedProject;
  useProjectStore.setState({ openedProject: project(1, {}) });
  useProjectStore.setState({
    applyOpenedProject: async (p: OpenedProject) => {
      useProjectStore.setState({ openedProject: p });
    },
  });
  const sent: { revision: number; audio: AudioSettings }[] = [];
  const answers = deferred<OpenedProject>();
  api.projectAudioUpdate = (_handle, revision, audio) => {
    sent.push({ revision, audio });
    return answers.call();
  };
  const volume = updateAudio((a) => ({ ...a, tracks: { t1: { volumeDb: -6 } } }) as AudioSettings);
  const clicks = updateAudio((a) => ({ ...a, mouthClicks: true }));
  await settle();
  assert.equal(sent.length, 1, "the second waits for the first");
  answers.pending[0].resolve(project(2, sent[0].audio));
  await settle();
  await settle();
  assert.equal(sent.length, 2);
  assert.equal(sent[1].revision, 2, "sent on the revision the first save left");
  assert.equal(sent[1].audio.mouthClicks, true);
  assert.deepEqual(sent[1].audio.tracks, { t1: { volumeDb: -6 } }, "keeps the first change");
  answers.pending[1].resolve(project(3, sent[1].audio));
  await Promise.all([volume, clicks]);
  assert.equal(useProjectStore.getState().openedProject?.revision, 3);

  // A change queued for one project is dropped once another is open.
  const late = updateAudio((a) => ({ ...a, mouthClicks: false }));
  useProjectStore.setState({ openedProject: { ...project(1, {}), projectHandle: "other" } });
  await late;
  assert.equal(sent.length, 2);
});

// The first jump after opening a big project moved the playhead 2 to 3 s late (24 Dec).
test("the playhead jumps at once and an answer from before the jump doesn't pull it back", async () => {
  type Status = Parameters<ReturnType<typeof useProjectStore.getState>["applyPlaybackStatus"]>[0];
  const status = (positionUs: number, generation: number) =>
    ({ projectHandle: "p", state: "paused", positionUs, generation, previewAvailable: true }) as unknown as Status;
  useProjectStore.setState({
    openedProject: { projectHandle: "p" } as unknown as OpenedProject,
    durationUs: 100,
    currentTimeUs: 0,
    playbackGeneration: 1,
    viewShort: undefined,
    playbackShortId: undefined,
  });
  const answers = deferred<Status>();
  const asked: number[] = [];
  api.playbackSeek = (_handle, us) => {
    asked.push(us);
    return answers.call();
  };
  const at = () => useProjectStore.getState().currentTimeUs;

  seekPlayback(40);
  assert.equal(at(), 40);
  useProjectStore.getState().applyPlaybackStatus(status(0, 1));
  assert.equal(at(), 40);
  seekPlayback(60);
  answers.pending[0].resolve(status(40, 2));
  await settle();
  assert.equal(at(), 60, "the first jump's answer leaves the second alone");
  answers.pending[1].resolve(status(59, 3));
  await settle();
  assert.equal(at(), 59, "then the engine's clock counts again");

  // A jump the engine refuses gives the playhead back to its clock.
  seekPlayback(80);
  answers.pending[2].reject(new Error("closed"));
  await settle();
  useProjectStore.getState().applyPlaybackStatus(status(59, 3));
  assert.equal(at(), 59);
  assert.deepEqual(asked, [40, 60, 80]);
});
