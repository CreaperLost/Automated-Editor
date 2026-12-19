"""Track the YouTube channels of a research profile (TRK-1, first step).

Reads docs/gaming-research/<profile>.json (default channels.json), pulls each channel's
public RSS feed (latest 15 uploads with view counts, no API key), saves a dated snapshot and
prints a digest: the uploads that beat their channel's usual views the most.

    python scripts/gaming_research.py              # snapshot + digest
    python scripts/gaming_research.py --days 7     # digest window
"""

import argparse
import datetime as dt
import json
import pathlib
import statistics
import sys
import urllib.request
import xml.etree.ElementTree as ET

ROOT = pathlib.Path(__file__).resolve().parent.parent / "docs" / "gaming-research"
FEED = "https://www.youtube.com/feeds/videos.xml?channel_id="
NS = {
    "a": "http://www.w3.org/2005/Atom",
    "m": "http://search.yahoo.com/mrss/",
    "yt": "http://www.youtube.com/xml/schemas/2015",
}


def fetch(channel_id):
    req = urllib.request.Request(FEED + channel_id, headers={"User-Agent": "Mozilla/5.0"})
    root = ET.fromstring(urllib.request.urlopen(req, timeout=20).read())
    videos = []
    for e in root.findall("a:entry", NS):
        stats = e.find("m:group/m:community/m:statistics", NS)
        url = e.find("a:link", NS).get("href")
        videos.append(
            {
                "id": e.find("yt:videoId", NS).text,
                "title": e.find("a:title", NS).text,
                "published": e.find("a:published", NS).text,
                "views": int(stats.get("views")) if stats is not None else 0,
                "short": "/shorts/" in url,
                "url": url,
            }
        )
    return videos


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--profile", default="channels.json")
    ap.add_argument("--days", type=int, default=14)
    ap.add_argument("--top", type=int, default=15)
    args = ap.parse_args()

    profile = json.loads((ROOT / args.profile).read_text(encoding="utf-8"))
    keywords = [k.lower() for k in profile.get("keywords", [])]
    today = dt.date.today().isoformat()
    snapshot = {"profile": profile["profile"], "date": today, "channels": {}}
    rows = []
    mine = []  # the channel tagged "mine" is compared, not ranked with the others
    for ch in profile["channels"]:
        if not ch.get("id"):
            continue
        try:
            videos = fetch(ch["id"])
        except Exception as err:  # one bad feed must not stop the rest
            print(f"skip {ch['handle']}: {err}", file=sys.stderr)
            continue
        snapshot["channels"][ch["handle"]] = videos
        longs = [v["views"] for v in videos if not v["short"]] or [1]
        median = max(statistics.median(longs), 1)
        cutoff = (dt.datetime.now(dt.timezone.utc) - dt.timedelta(days=args.days)).isoformat()
        for v in videos:
            on_topic = not keywords or any(k in v["title"].lower() for k in keywords)
            if v["published"] >= cutoff and on_topic and not v["short"]:
                if ch.get("tag") == "mine":
                    mine.append((v["views"] / median, ch["name"], v))
                else:
                    rows.append((v["views"] / median, ch["name"], v))

    out = ROOT / "snapshots" / f"{profile['profile']}-{today}.json"
    out.parent.mkdir(exist_ok=True)
    out.write_text(json.dumps(snapshot, ensure_ascii=False, indent=1), encoding="utf-8")

    rows.sort(key=lambda r: -r[0])
    lines = [
        f"Top {args.top} {profile['title']} uploads, last {args.days} days, by views ÷ channel median",
        "",
        "| × median | Views | Channel | Title |",
        "|---|---|---|---|",
    ]
    for ratio, name, v in rows[: args.top]:
        title = v["title"].replace("|", "/")
        lines.append(f"| {ratio:.1f} | {v['views']:,} | {name} | [{title}]({v['url']}) |")
    if mine:
        lines += ["", "Yours in the same window:", ""]
        for ratio, name, v in sorted(mine, key=lambda r: -r[0]):
            lines.append(f"- {ratio:.1f}× median, {v['views']:,} views: [{v['title']}]({v['url']})")
    sys.stdout.reconfigure(encoding="utf-8")
    print("\n".join(lines))
    print(f"\nSaved {out}", file=sys.stderr)


if __name__ == "__main__":
    main()
