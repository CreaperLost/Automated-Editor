import type { PublishAccounts, PublishPackage, PublishPlace } from "./types";

/** The places a video goes (STU-10), in the order the page lists them. */
export const PLACES: { id: PublishPlace; name: string }[] = [
  { id: "youtube", name: "YouTube" },
  { id: "tiktok", name: "TikTok" },
  { id: "instagram", name: "Instagram" },
];

export const placeName = (place: PublishPlace | undefined) => PLACES.find((p) => p.id === (place ?? "youtube"))!.name;

/** TikTok's and Instagram's caption limit. */
export const MAX_CAPTION = 2200;

/** `tag` as a hashtag: letters, digits and `_` only; none when only digits are left (as `publish/places.rs`). */
export function hashtag(tag: string): string | undefined {
  const word = Array.from(tag.matchAll(/[\p{L}\p{N}_]/gu), (m) => m[0]).join("");
  return /[\p{L}_]/u.test(word) ? `#${word}` : undefined;
}

/** The caption made from the title and the first five tags, each once whatever its case (as `publish/places.rs` makes it). */
export function madeCaption(p: Pick<PublishPackage, "title" | "tags">): string {
  const seen = new Set<string>();
  const tags = p.tags
    .map(hashtag)
    .filter((t): t is string => !!t && !seen.has(t.toLowerCase()) && !!seen.add(t.toLowerCase()))
    .slice(0, 5);
  const title = p.title.trim();
  if (!tags.length) return title;
  return title ? `${title}\n\n${tags.join(" ")}` : tags.join(" ");
}

/** The account a place goes to, or none. */
export function accountOf(accounts: PublishAccounts | null, place: PublishPlace) {
  if (!accounts?.connected) return undefined;
  if (place === "youtube") return accounts.channels.find((c) => c.id === accounts.channel);
  const id = accounts.picked?.[place];
  return (accounts.others ?? []).find((c) => c.id === id);
}

/** "YouTube, TikTok and Instagram". */
export function placesText(places: PublishPlace[]): string {
  const names = places.map(placeName);
  return names.length <= 1 ? (names[0] ?? "") : `${names.slice(0, -1).join(", ")} and ${names[names.length - 1]}`;
}
