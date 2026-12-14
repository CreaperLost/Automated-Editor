import type { FacelessFormat, FacelessGenre, PresetView } from "../../lib/types";

/** The built-in explainer genre of each format (`preset::FACELESS_LONG`, `FACELESS_SHORT`). */
export const EXPLAINER: Record<FacelessFormat, string> = { long: "Faceless long", short: "Faceless short" };

const STORY: Record<FacelessGenre["story"], string> = {
  facts: "checked news",
  research: "researched facts",
  fiction: "fiction",
};

/** One short line for a genre, e.g. "Checked news, one narrator, graphics and still, 5-8 s a shot". */
export function genreLine(genre: FacelessGenre): string {
  const voices =
    genre.script === "lines"
      ? genre.voices === "cast"
        ? "lines by a cast"
        : "lines, one voice"
      : genre.voices === "cast"
        ? "a voice per speaker"
        : "one narrator";
  const makers = genre.shotMakers.join(", ").replace(/, ([^,]*)$/, " and $1");
  const line = `${STORY[genre.story]}, ${voices}, ${makers}, ${genre.pace[0]}-${genre.pace[1]} s a shot`;
  return line.charAt(0).toUpperCase() + line.slice(1);
}

/** The genres a new video of `format` can take: every preset with a faceless part but the
 *  other format's explainer (its frame is the other shape). The format's explainer first. */
export function genresFor(presets: PresetView[], format: FacelessFormat): PresetView[] {
  const other = EXPLAINER[format === "long" ? "short" : "long"];
  return presets
    .filter((p) => p.preset.faceless && p.name !== other)
    .sort((a, b) => Number(b.name === EXPLAINER[format]) - Number(a.name === EXPLAINER[format]));
}
