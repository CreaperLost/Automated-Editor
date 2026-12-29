import type { PartsView, StyleExported, StyleImported, StyleView } from "./types";

/** A style's line of description: the first sentence of its design, else its palette's. */
export function styleDescription(view: StyleView, parts?: PartsView): string {
  // Its first line of prose: headings are skipped, list and quote marks taken off.
  const line = view.design
    .split("\n")
    .filter((l) => !l.trim().startsWith("#"))
    .map((l) => l.replace(/^[>*\-\s]+/, "").trim())
    .find((l) => l.length > 0);
  if (line) {
    const stop = line.search(/[.!?](\s|$)/);
    return stop >= 0 ? line.slice(0, stop + 1) : line;
  }
  return parts?.colours.find((p) => p.name === view.style.parts.colours)?.part.description ?? "";
}

const count = (n: number, one: string, many = `${one}s`) => `${n} ${n === 1 ? one : many}`;

/** What a style holds, in a few words: "2 own graphics · 2 sounds · captions karaoke". */
export function styleCounts(view: StyleView): string {
  const s = view.style;
  const own = s.ownGraphics?.length ?? 0;
  const sounds = s.sound?.cues?.length ?? 0;
  return [
    own ? count(own, "own graphic") : "",
    sounds ? count(sounds, "sound") : "",
    `captions ${s.captions.style}`,
  ]
    .filter(Boolean)
    .join(" · ");
}

/** Styles a search finds (name or description, any case): the user's own, then the built-ins. */
export function styleGroups(
  styles: StyleView[],
  query: string,
  parts?: PartsView,
): { own: StyleView[]; builtin: StyleView[] } {
  const words = query.trim().toLowerCase();
  const found = styles.filter(
    (s) => !words || s.name.toLowerCase().includes(words) || styleDescription(s, parts).toLowerCase().includes(words),
  );
  return { own: found.filter((s) => !s.builtin), builtin: found.filter((s) => s.builtin) };
}

/** A name not taken by any style: `base`, else `base 2`, `base 3`... (40 characters at most). */
export function freeStyleName(styles: StyleView[], base: string): string {
  const taken = new Set(styles.map((s) => s.name.toLowerCase()));
  const stem = base.slice(0, 36).trim();
  if (!taken.has(stem.toLowerCase())) return stem;
  for (let n = 2; ; n++) {
    const name = `${stem} ${n}`;
    if (!taken.has(name.toLowerCase())) return name;
  }
}

/** What an import did, in a line or two. */
export function importedNotice(imported: StyleImported): string {
  const name = imported.name === imported.was ? `Added “${imported.name}”.` : `Added “${imported.was}” as “${imported.name}”: that name was taken.`;
  const parts = imported.parts.length ? ` With it: ${imported.parts.join(", ")}.` : "";
  const missing = imported.missing.length ? ` Not on this computer: ${imported.missing.join(", ")}.` : "";
  return name + parts + missing;
}

/** What an export wrote, in a line or two. */
export function exportedNotice(exported: StyleExported): string {
  const parts = exported.parts.length ? ` It carries ${exported.parts.join(", ")}.` : "";
  const left = exported.leftOut.length ? ` Left out: ${exported.leftOut.join("; ")}.` : "";
  return `Saved ${exported.path}.${parts}${left}`;
}

/** A copy of a built-in being made from the Style panel's first change, while the project
 * still wears the built-in: later changes go into it, not another numbered copy (ORG-2). */
export type CopyInFlight = { project: string; from: string; name: string };

/** The copy still in flight once project `project` wears style `wearing`: none once it wears
 * the copy (or anything but the built-in), or for another project. Without this, a project
 * that wore the built-in again kept showing, and saving into, the copy it no longer wore. */
export function copyStillInFlight(
  copy: CopyInFlight | undefined,
  project: string | undefined,
  wearing: string,
): CopyInFlight | undefined {
  return copy && copy.project === project && wearing === copy.from ? copy : undefined;
}
