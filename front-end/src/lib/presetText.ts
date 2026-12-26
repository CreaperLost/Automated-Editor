import type { KindsOf } from "./graphicKinds";
import type { PresetInput, PresetView } from "./types";

/** A piece of a line of a preset's method or rules, as the Preset edit page (UI-16) reads it. */
export type Inline =
  | { kind: "text"; text: string }
  | { kind: "bold"; text: string }
  | { kind: "code"; text: string }
  /** Another preset, or an app pass (one of the agent's tools), named in the text. */
  | { kind: "preset" | "pass"; name: string };

export type Block =
  | { kind: "heading"; level: number; line: Inline[] }
  | { kind: "paragraph"; line: Inline[] }
  | { kind: "list"; ordered: boolean; items: Inline[][] }
  /** A `<!-- steps -->` or `<!-- auto -->` section starts or ends. */
  | { kind: "mode"; mode: "steps" | "auto"; end: boolean };

/** What the text's names are checked against: other presets by name, app passes by tool name. */
export interface Names {
  presets: string[];
  passes: string[];
}

const escape = (s: string) => s.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");

/** Plain words with every other preset's name (as written, whole words) made a chip. */
function words(text: string, names: Names): Inline[] {
  const presets = [...names.presets].filter((n) => n.trim()).sort((a, b) => b.length - a.length);
  if (presets.length === 0) return text ? [{ kind: "text", text }] : [];
  // No lookbehind: older WebKit (macOS) can't build one.
  const pattern = new RegExp(`(^|[^\\w-])(${presets.map(escape).join("|")})(?![\\w-])`, "g");
  const out: Inline[] = [];
  let at = 0;
  for (const match of text.matchAll(pattern)) {
    const start = (match.index ?? 0) + match[1].length;
    if (start > at) out.push({ kind: "text", text: text.slice(at, start) });
    out.push({ kind: "preset", name: match[2] });
    at = start + match[2].length;
  }
  if (at < text.length) out.push({ kind: "text", text: text.slice(at) });
  return out;
}

/** One line: `code` (an app pass's name is a chip), **bold**, then preset names in the words. */
export function inline(line: string, names: Names): Inline[] {
  const out: Inline[] = [];
  const passes = new Set(names.passes);
  const parts = line.split(/(`[^`]+`|\*\*[^*]+\*\*)/);
  for (const part of parts) {
    if (!part) continue;
    if (part.length > 2 && part.startsWith("`") && part.endsWith("`")) {
      const code = part.slice(1, -1);
      out.push(passes.has(code.trim()) ? { kind: "pass", name: code.trim() } : { kind: "code", text: code });
    } else if (part.length > 4 && part.startsWith("**") && part.endsWith("**")) {
      out.push({ kind: "bold", text: part.slice(2, -2) });
    } else {
      out.push(...words(part, names));
    }
  }
  return out;
}

/**
 * A preset's method or rules (Markdown) as blocks to show: headings, paragraphs, lists (an
 * indented line continues its item) and where a steps-only or automatic-only section starts
 * and ends. Other HTML comments are left out.
 */
export function blocks(markdown: string, names: Names): Block[] {
  const out: Block[] = [];
  let paragraph: string[] = [];
  let list: { ordered: boolean; items: string[] } | null = null;
  const flush = () => {
    if (paragraph.length) out.push({ kind: "paragraph", line: inline(paragraph.join(" "), names) });
    if (list) out.push({ kind: "list", ordered: list.ordered, items: list.items.map((i) => inline(i, names)) });
    paragraph = [];
    list = null;
  };
  for (const raw of markdown.replace(/\r\n/g, "\n").split("\n")) {
    const line = raw.trimEnd();
    const trimmed = line.trim();
    const mode = /^<!--\s*(\/?)(steps|auto)\s*-->$/.exec(trimmed);
    const heading = /^(#{1,6})\s+(.*)$/.exec(trimmed);
    const item = /^(?:([-*])|(\d+)[.)])\s+(.*)$/.exec(trimmed);
    if (!trimmed) {
      flush();
    } else if (mode) {
      flush();
      out.push({ kind: "mode", mode: mode[2] as "steps" | "auto", end: mode[1] === "/" });
    } else if (/^<!--.*-->$/.test(trimmed)) {
      continue;
    } else if (heading) {
      flush();
      out.push({ kind: "heading", level: heading[1].length, line: inline(heading[2], names) });
    } else if (item && line.length - line.trimStart().length < 2) {
      const ordered = item[2] !== undefined;
      if (paragraph.length || (list && list.ordered !== ordered)) flush();
      list ??= { ordered, items: [] };
      list.items.push(item[3]);
    } else if (list && /^\s/.test(line)) {
      // An indented line goes on with the list's last item.
      list.items[list.items.length - 1] += ` ${trimmed}`;
    } else {
      if (list) flush();
      paragraph.push(trimmed);
    }
  }
  flush();
  return out;
}

/** How often the agent may place a reaction: kept by the app, never by hand (AUTO-4). Left
 *  out means no limit. */
export interface Limits {
  stickerGapS?: number;
  zoomsPerMinute?: number;
  memesPerMinute?: number;
  /** `false`: no freeze frames, from the hype pass or the agent. Left out is on. */
  freezeFrames?: false;
}

export const LIMIT_KEYS = ["stickerGapS", "zoomsPerMinute", "memesPerMinute"] as const;

/** `limits` with only the numbers above 0, and `freezeFrames` only when off. */
export function cleanLimits(limits: Limits): Limits {
  const out: Limits = {};
  for (const key of LIMIT_KEYS) {
    const n = limits[key];
    if (typeof n === "number" && Number.isFinite(n) && n > 0) out[key] = n;
  }
  if (limits.freezeFrames === false) out.freezeFrames = false;
  return out;
}

export const limitsOf = (p: PresetView): Limits => cleanLimits((p.preset.choices?.limits ?? {}) as Limits);

/** What the page edits of a preset. */
export interface PresetText extends KindsOf {
  description: string;
  method: string;
  rules: string;
  limits: Limits;
}

export const textOf = (p: PresetView): PresetText => ({ description: p.preset.description, method: p.method, rules: p.rules, kinds: p.preset.kinds, playbook: p.preset.playbook, limits: limitsOf(p) });

export const changed = (p: PresetView, text: PresetText) =>
  text.description !== p.preset.description || text.method !== p.method || text.rules !== p.rules ||
  JSON.stringify([text.kinds ?? [], text.playbook]) !== JSON.stringify([p.preset.kinds ?? [], p.preset.playbook]) ||
  JSON.stringify(cleanLimits(text.limits)) !== JSON.stringify(limitsOf(p));

/** The preset's choices with `limits` in them, or without the key when there are none. */
function choicesWith(p: PresetView, limits: Limits): Record<string, unknown> {
  const { limits: _old, ...rest } = p.preset.choices ?? {};
  const kept = cleanLimits(limits);
  return Object.keys(kept).length ? { ...rest, limits: kept } : rest;
}

/** A free name for a copy of `name`: "My tutorial", then "My tutorial 2"... */
export function copyName(name: string, taken: string[]): string {
  const base = `My ${name.toLowerCase()}`;
  let next = base;
  for (let n = 2; taken.some((t) => t.toLowerCase() === next.toLowerCase()); n++) next = `${base} ${n}`;
  return next;
}

/** Why the page can't save yet, or null. A built-in is never written over: it saves as a new
 *  preset under a name no preset has. */
export function cannotSave(p: PresetView, text: PresetText, asName: string, taken: string[]): string | null {
  if (!text.description.trim()) return "Say when to use it.";
  if (!p.builtin) return changed(p, text) ? null : "Nothing changed.";
  const name = asName.trim();
  if (!name) return "Name the new preset.";
  if (taken.some((t) => t.toLowerCase() === name.toLowerCase())) return "There is already a preset of that name.";
  return null;
}

/** What Save sends: the user's preset as a new version, or a built-in as a new preset. */
export function saveInput(p: PresetView, text: PresetText, asName: string): PresetInput {
  const description = text.description.trim();
  const { kinds, playbook } = text;
  const choices = choicesWith(p, text.limits);
  if (!p.builtin) {
    return { name: p.name, previous: p.name, preset: { ...p.preset, description, kinds, playbook, choices }, method: text.method, rules: text.rules };
  }
  // The copy starts as its own first version, not approved on any edit.
  const { version: _version, savedAt: _savedAt, approved: _approved, ...preset } = p.preset;
  return { name: asName.trim(), previous: null, preset: { ...preset, description, kinds, playbook, choices }, method: text.method, rules: text.rules };
}
