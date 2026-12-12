import type { PresetView } from "./types";

/** The kinds the Presets page (UI-15) groups presets by, in its order. */
export const PRESET_KINDS = ["Whole videos", "Shorts and clips", "Your presets"] as const;
export type PresetKind = (typeof PRESET_KINDS)[number];

/** The built-ins made for shorts and clips; every other built-in edits a whole video. */
const SHORT_FORMS = ["shorts", "clips"];

export const presetKind = (p: PresetView): PresetKind =>
  !p.builtin ? "Your presets" : SHORT_FORMS.includes(p.name.toLowerCase()) ? "Shorts and clips" : "Whole videos";

/** The presets a search finds (by name or description, any case), by kind, empty kinds left out. */
export function presetGroups(presets: PresetView[], query: string): { kind: PresetKind; presets: PresetView[] }[] {
  const words = query.trim().toLowerCase();
  const found = presets.filter(
    (p) => !words || p.name.toLowerCase().includes(words) || p.preset.description.toLowerCase().includes(words),
  );
  return PRESET_KINDS.map((kind) => ({ kind, presets: found.filter((p) => presetKind(p) === kind) })).filter(
    (g) => g.presets.length > 0,
  );
}
