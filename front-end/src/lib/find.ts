import type { FindHit, FindResults } from "./types";

/** `1:05`, `1:02:03`. */
export function clockText(us: number): string {
  const total = Math.floor(Math.max(0, us) / 1_000_000);
  const [h, m, s] = [Math.floor(total / 3600), Math.floor(total / 60) % 60, total % 60];
  const two = (n: number) => String(n).padStart(2, "0");
  return h > 0 ? `${h}:${two(m)}:${two(s)}` : `${m}:${two(s)}`;
}

/** A hit's words: before the match, the match (between `[ ]`), and after it. */
export function hitParts(text: string): [string, string, string] {
  const open = text.indexOf("[");
  const close = text.indexOf("]", open + 1);
  if (open < 0 || close < 0) return [text, "", ""];
  return [text.slice(0, open), text.slice(open + 1, close), text.slice(close + 1)];
}

/** Where a hit opens, in plain words. */
export function hitWhere(hit: FindHit): string {
  if (hit.atUs === undefined) return `Not in the edit (at ${clockText(hit.sourceUs)} of its media)`;
  const at = clockText(hit.atUs);
  if (hit.status === "cut") return `Cut from the edit, near ${at}`;
  return hit.project ? `At ${at}` : `At ${at} of the recording`;
}

/** What was searched, and what wasn't. */
export function searchedText(results: FindResults): string {
  const count = (n: number, one: string) => `${n} ${one}${n === 1 ? "" : "s"}`;
  const searched = `Searched ${count(results.projects, "video")} and ${count(results.recordings, "recording")} not in a video.`;
  const names = results.notTranscribed;
  if (names.length === 0) return searched;
  const listed = names.length > 3 ? `${names.slice(0, 3).join(", ")} and ${names.length - 3} more` : names.join(", ");
  return `${searched} What you said in ${listed} wasn't searched: ${names.length === 1 ? "it has" : "they have"} no transcript yet.`;
}
