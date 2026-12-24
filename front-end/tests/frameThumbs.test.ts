import test from "node:test";
import assert from "node:assert/strict";
import { settle } from "./hooks";
import { api } from "../src/lib/ipc";
import { frameThumb } from "../src/lib/frameThumbs";

test("pictures of the edit are asked for one at a time, and never once nobody wants them", async () => {
  const calls: { handle: string; atUs: number; answer: (fail?: boolean) => void }[] = [];
  api.projectFrameThumbnail = (handle, atUs) =>
    new Promise((resolve, reject) => {
      calls.push({ handle, atUs, answer: (fail) => (fail ? reject(new Error("Stale project handle")) : resolve(`url ${atUs}`)) });
    });
  const got: string[] = [];
  const want = (handle: string, atUs: number) =>
    frameThumb({ handle, atUs, done: (url) => got.push(url), failed: () => got.push(`failed ${atUs}`) });
  const drops = [1, 2, 3, 4].map((at) => want("A", at));
  await settle();
  assert.deepEqual(calls.map((c) => c.atUs), [1]);
  // The project is switched: its rows go, and what waited with them.
  drops.forEach((drop) => drop());
  want("B", 5);
  await settle();
  assert.equal(calls.length, 1);
  calls[0].answer(true);
  await settle();
  assert.deepEqual(calls.map((c) => [c.handle, c.atUs]), [["A", 1], ["B", 5]]);
  calls[1].answer();
  await settle();
  assert.deepEqual(got, ["failed 1", "url 5"]);
});
