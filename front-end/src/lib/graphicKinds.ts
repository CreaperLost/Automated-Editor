import type { GraphicKind, GraphicPlaybook } from "./types";

/** What a preset says about its graphics (KIT-15): its scene types and the playbook they came with. */
export interface KindsOf {
  kinds?: GraphicKind[];
  playbook?: GraphicPlaybook;
}

/** Text typed one item a line, as it is kept: trimmed, blank lines dropped. */
export function linesOf(text: string): string[] {
  return text
    .split("\n")
    .map((line) => line.trim())
    .filter(Boolean);
}

/** Comma-separated names ("key-point, hub") as a list. */
export function namesOf(text: string): string[] {
  return text
    .split(",")
    .map((name) => name.trim())
    .filter(Boolean);
}

/** Whether the playbook names the scene type `name` (it can't be removed then). */
export function kindInPlaybook(of: KindsOf, name: string): boolean {
  return (of.playbook?.timeline ?? []).some((s) => s.kind === name);
}

/**
 * `of` with kind `index` changed to `next`; a new name is carried into the playbook's
 * stretches, which must each name one of the kinds.
 */
export function withKind<T extends KindsOf>(of: T, index: number, next: GraphicKind): T {
  const kinds = [...(of.kinds ?? [])];
  const old = kinds[index]?.name;
  kinds[index] = next;
  const out: T = { ...of, kinds };
  const playbook = of.playbook;
  if (old && old !== next.name && playbook?.timeline) {
    out.playbook = { ...playbook, timeline: playbook.timeline.map((s) => (s.kind === old ? { ...s, kind: next.name } : s)) };
  }
  return out;
}

/** A name not yet taken by one of `kinds`: "New kind", "New kind 2", ... */
export function freeKindName(kinds: GraphicKind[]): string {
  const taken = new Set(kinds.map((k) => k.name.toLowerCase()));
  for (let n = 1; ; n++) {
    const name = n === 1 ? "New kind" : `New kind ${n}`;
    if (!taken.has(name.toLowerCase())) return name;
  }
}
