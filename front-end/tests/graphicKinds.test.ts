import test from "node:test";
import assert from "node:assert/strict";
import { freeKindName, kindInPlaybook, linesOf, namesOf, withKind } from "../src/lib/graphicKinds";
import type { KindsOf } from "../src/lib/graphicKinds";

test("lines and names typed in the kinds editor are kept trimmed, blanks dropped", () => {
  assert.deepEqual(linesOf(" Rise in 0.3 s \n\nHold still\n"), ["Rise in 0.3 s", "Hold still"]);
  assert.deepEqual(namesOf("key-point, , hub "), ["key-point", "hub"]);
});

test("renaming a kind carries the new name into the playbook", () => {
  const preset: KindsOf = {
    kinds: [{ name: "pin", trigger: "a number" }, { name: "quote", trigger: "a quote" }],
    playbook: { timeline: [{ kind: "pin", startS: 1 }, { kind: "quote", startS: 5 }] },
  } as KindsOf;
  assert.ok(kindInPlaybook(preset, "pin"));
  const renamed = withKind(preset, 0, { name: "number pin", trigger: "a number" });
  assert.deepEqual(renamed.kinds?.map((k) => k.name), ["number pin", "quote"]);
  assert.deepEqual(renamed.playbook?.timeline?.map((s) => s.kind), ["number pin", "quote"]);
  assert.ok(!kindInPlaybook(renamed, "pin"));
  assert.equal(freeKindName([{ name: "New kind", trigger: "" }]), "New kind 2");
});
