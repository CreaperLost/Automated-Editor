import type { Short, ShortVersion } from "./types";

/** What sits between a short's id and its version's in the version's key (`clip-12~v2`). */
export const VERSION_MARK = "~";

export const versionKey = (short: Short, version: ShortVersion) => `${short.id}${VERSION_MARK}${version.id}`;

/** `shorts` and each one's versions after it, a version as a short of its own (by its key), so
 *  the export page and its list can take them as it takes shorts. */
export function withVersions(shorts: Short[]): Short[] {
  return shorts.flatMap((short) => [
    short,
    ...(short.versions ?? []).map(
      (version): Short => ({
        ...short,
        id: versionKey(short, version),
        title: `${short.title} (${version.name})`,
        versions: undefined,
        palette: version.palette ?? short.palette,
        lengthUs: version.lengthUs,
      }),
    ),
  ]);
}
