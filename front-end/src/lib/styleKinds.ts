import type { Style, StyleGraphicKind } from "./types";

/** Text typed one item a line, as the style keeps it: trimmed, blank lines dropped. */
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

/** The style's playbook (KIT-13), which the front end otherwise leaves alone. */
type WithPlaybook = Style & { playbook?: { timeline?: { kind: string }[] } };

/** Whether the style's playbook names the scene type `name` (it can't be removed then). */
export function kindInPlaybook(style: Style, name: string): boolean {
  return ((style as WithPlaybook).playbook?.timeline ?? []).some((s) => s.kind === name);
}

/**
 * `style` with kind `index` changed to `next`; a new name is carried into the playbook's
 * stretches, which must each name one of the style's kinds.
 */
export function withKind(style: Style, index: number, next: StyleGraphicKind): Style {
  const kinds = [...(style.kinds ?? [])];
  const old = kinds[index]?.name;
  kinds[index] = next;
  const out: WithPlaybook = { ...style, kinds };
  const playbook = (style as WithPlaybook).playbook;
  if (old && old !== next.name && playbook?.timeline) {
    out.playbook = { ...playbook, timeline: playbook.timeline.map((s) => (s.kind === old ? { ...s, kind: next.name } : s)) };
  }
  return out;
}

/** A name not yet taken by one of `kinds`: "New kind", "New kind 2", ... */
export function freeKindName(kinds: StyleGraphicKind[]): string {
  const taken = new Set(kinds.map((k) => k.name.toLowerCase()));
  for (let n = 1; ; n++) {
    const name = n === 1 ? "New kind" : `New kind ${n}`;
    if (!taken.has(name.toLowerCase())) return name;
  }
}
