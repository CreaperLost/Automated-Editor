import type { IdeasVideo } from "./types";

/** "5.0M", "246K", "1.2K", "830"; "~" in front when YouTube rounded it. Each step starts where
 * the one below would round up to it: never "1000K" or "10.0K". */
export function viewsText(views: number | undefined, exact = true): string {
  if (views === undefined) return "views not known";
  const short =
    views >= 999_500 ? `${(views / 1e6).toFixed(1)}M` : views >= 9_950 ? `${Math.round(views / 1e3)}K` : views >= 1_000 ? `${(views / 1e3).toFixed(1)}K` : String(views);
  return `${exact ? "" : "~"}${short}`;
}

/** "27.9×", "12×"; nothing when the channel has too few uploads for a median. */
export function timesText(ratio: number | undefined): string {
  if (ratio === undefined) return "–";
  return ratio >= 10 ? `${Math.round(ratio)}×` : `${ratio.toFixed(1)}×`;
}

/** How a video does against its channel's usual: a hit at 3× and over. */
export function ratioTone(ratio: number | undefined): "hit" | "good" | "usual" {
  if (ratio === undefined || ratio < 1.5) return "usual";
  return ratio >= 3 ? "hit" : "good";
}

/** "today", "1 day ago", "about 14 days ago". */
export function ageText(days: number | undefined, exact = true): string {
  if (days === undefined) return "date not known";
  if (days < 1) return "today";
  const about = exact ? "" : "about ";
  return days < 2 ? `${about}1 day ago` : `${about}${Math.floor(days)} days ago`;
}

/** "25 min", "45 s". */
export function lengthOf(video: IdeasVideo): string {
  if (video.durationS === undefined) return video.short ? "short" : "";
  return video.short ? `${video.durationS} s` : `${Math.max(1, Math.round(video.durationS / 60))} min`;
}

export type VideoFilter = "all" | "long" | "shorts";

export function filterVideos(videos: IdeasVideo[], filter: VideoFilter, format?: string): IdeasVideo[] {
  return videos.filter((v) => (filter === "all" || (filter === "shorts") === v.short) && (!format || v.formats.includes(format)));
}

/** "Refreshed today", "Refreshed 3 days ago"; null before the first refresh. */
export function refreshedText(refreshed: { daysAgo: number } | undefined): string | null {
  if (!refreshed) return null;
  if (refreshed.daysAgo <= 0) return "Refreshed today";
  if (refreshed.daysAgo === 1) return "Refreshed yesterday";
  return `Refreshed ${refreshed.daysAgo} days ago`;
}
