# Research tab (TRK): track channels, pick the next video, replicate it

Asked by George on 12 Dec 2026. A tab that keeps a list of YouTube channels per niche, refreshes
what they upload when asked, shows what is working, suggests the next video to make, and turns
any video into a script, key moments and a list of things to record. GTA 6 is the first niche.
This file owns the feature: design, channels, data findings, steps and open questions. The
[Roadmap](ROADMAP.md#trk) lists the steps by ID; the data lives in
[gaming-research/](gaming-research/).

## What George asked for

- Track a list of YouTube channels that make GTA 6 videos, and get suggestions about which video
  to make next.
- A dedicated, high-quality dashboard: a tab beside Edit, Shorts and Clips, called Research.
- Profiles for other niches with their own channels: stickman documentaries, mini-drama
  stories, automations.
- Research on request, not on its own.
- Copy a video's style, get its script, key points and key moments, so he can replicate it. For a
  game video that means knowing what to do in the game to record it.

## Ideas already settled elsewhere that bound this

- **Nothing automatic.** Watch folders and batch runs were turned down
  ([Handoff](HANDOFF.md#ideas-george-turned-down-never-re-pitch)); FCL says nothing runs on its
  own. Refresh is a button or an agent call, never a timer.
- **Not a gaming highlight finder.** That was turned down for his own recordings. This tab looks
  at other people's videos; it never scans his footage for moments.
- **No built-in chat.** Suggestions and replication plans are written by the user's own agent
  over MCP; the app gathers and counts, the agent reads and writes.
- **One research folder.** Downloaded videos stay in `video_research`'s folder
  ([RES-1](architecture.md#res-1)), never in a project.
- **Small tool list.** New operations go on an existing tool, not new tools
  (`the_tool_list_stays_small`).

## What exists today

| Piece | Where | Does |
|---|---|---|
| GTA 6 channel list | [gaming-research/channels.json](gaming-research/channels.json) | 17 channels, ids, a line on what each makes |
| Ranking script | [scripts/gaming_research.py](../scripts/gaming_research.py) | Latest 15 uploads per channel from the RSS feed, snapshot, ranking by views ÷ channel median |
| First snapshot | [gaming-research/snapshots/](gaming-research/snapshots/) | 12 Dec, 17 channels × 15 uploads |
| One-video research | `video_research` (RES-1..8) | Download, transcript, shots, cuts, zooms, captions, sound, notes, recipe → preset draft |
| Yt-dlp | `web_video.rs` | The app's own copy in `%APPDATA%\AeroEdits\tools\`, updated by the app |

## Where the data comes from (measured 12 Dec)

| Source | Gives | Misses | Cost |
|---|---|---|---|
| RSS feed `feeds/videos.xml?channel_id=` | Latest 15 uploads (long and shorts mixed), exact views, exact publish time, description, thumbnail | Subscribers, length, older uploads, likes | Free, no key, under 1 s a channel |
| yt-dlp `--flat-playlist` on `/@handle/videos` | Every long upload (paged, `--playlist-end N`), length, views rounded to 2–3 figures, thumbnails, **subscribers** (`channel_follower_count`, missing for some channels, The Aero's included); with `--extractor-args youtubetab:approximate_date` a timestamp per video, only as close as YouTube's "N days/weeks/months ago" (a 28 Aug video came back as 12 Sep) | Exact views, exact dates for anything older than a week or two, likes, comments | Free, no key, ~4 s for 40 videos |
| yt-dlp `--flat-playlist` on `/@handle/shorts` | Titles and ids of shorts | Views and length (none in flat mode) | Free |
| yt-dlp full info on one video | Exact views, likes, comments, chapters, tags, description, upload date | — | ~2–3 s a video |
| YouTube Data API v3 | All of the above, exact | — | Needs a Google key; 10,000 units a day free |
| `video_research get` | The video itself, transcript, measures | — | Download (720p) and analysis, seconds to a minute |

Choice (George, 12 Dec): **RSS + yt-dlp now, a YouTube Data API key later.** RSS gives exact
views and dates for what is new; yt-dlp gives subscribers, length and history. Dates older than
RSS reaches are approximate, so "views a day" uses them only past 30 days, where a week's error
matters little.

### The API key placeholder

The key is not there yet. Build for it now so adding it later is one setting:

- **Setting:** `youtubeApiKey` in the app's key store beside the OpenRouter key (keychain on
  Windows), with a field in Settings → Research: "YouTube Data API key (optional). Without it,
  numbers come from YouTube's public pages: views are rounded and older dates approximate."
  Empty by default.
- **One source trait:** `ChannelSource` with `KeylessSource` (RSS + yt-dlp) built now and
  `ApiSource` left as a stub that answers "needs a YouTube API key". Refresh picks `ApiSource`
  when the key is set and falls back to keyless on any API error.
- **Marked numbers:** every number carries where it came from (`exact` or `rounded`,
  `exact` or `approximate` date), so the tab can show "≈" and the agent can say so.
- **What the key will add:** exact views and dates for every video, likes and comments, shorts
  views in one call per 50 videos, video tags and category. Cost at 18 channels: about 100
  units a refresh, far under the 10,000 a day.
- **Tests:** `ApiSource` gets a parser test on a saved API answer (from Google's docs sample)
  so it works the day the key arrives; a live check waits for the key.

## Concepts

- **Profile:** a niche with a name, keywords that say a video is on topic (`gta 6`, `gta6`,
  `gta vi`), its channels, and what George makes in it (`makes`: GTA 6 is long and shorts).
  Saved in the app data folder: `research/profiles/<slug>.json`, the same shape as
  `channels.json`. Not in a preset: a preset says how to edit, a profile says what to watch.
  New niches start empty: George adds a profile and its channels when he wants one.
- **Channel:** handle, id, name, a line on what it makes, the date added, the language. Optional
  tag: *mine* (George's own channel: compared, never ranked with the others, and ideas skip what
  it already made), *peer* (a channel George's size, the best guide to what he can repeat) or
  *big* (sets trends, hard to copy). Removing a channel keeps its old snapshots.
- **Snapshot:** one refresh: every channel's uploads with views and the time read. Kept per day in
  `research/profiles/<slug>/snapshots/<date>.json`. Two snapshots give growth.
- **Video row:** id, channel, title, published, length, views, shorts or long, on-topic, and the
  numbers below.
- **Format:** a repeatable video idea that several channels make, such as "break in unseen" or
  "myth busting with a count". Named by the agent from titles (and frames when asked); the app
  keeps the names and counts them.
- **Idea:** a video George could make: title, the format it uses, the videos it is based on,
  why now, what to record, status (idea, planned, recorded, published, dropped).

## The numbers

The app computes these; the agent never does arithmetic on raw lists.

| Number | How | Why |
|---|---|---|
| × median (outlier) | views ÷ median views of that channel's last 30 long uploads | A small channel's hit counts as much as a big channel's |
| Views a day | views ÷ days since published (from the second day on) | Ranks new videos fairly against old ones |
| Growth | views between two snapshots ÷ days between them | Shows what is still rising, the strongest "do it now" signal |
| Views per subscriber | views ÷ subscribers | Reach beyond the channel's own audience |
| On-topic share | on-topic uploads ÷ all uploads in the last 30 days | Whether a channel still makes this niche (MrRoflWaffles: 1 of 15) |
| Format score | median × median of a format's videos across channels, how many channels made it in 30 days | A format several channels win with is a safer bet than one hit |
| Saturation | how many tracked channels made the same format in the last 7 days | Late to a trend vs early |
| Length bucket | under 10, 10–20, 20–40, over 40 minutes, each bucket's median × median | Which length works in the niche |

Outliers need care: a channel with few recent uploads has a noisy median, so a channel needs 8
long uploads before its outliers count, and the first day's views are left out of views a day.

## Steps

Each step ends with something George can use or check. Sizes as in the Roadmap.

### TRK-1 Profiles and refresh (back end) — M

- `research/profiles/<slug>.json` with the fields above; GTA 6 seeded from
  `gaming-research/channels.json` on first run.
- `refresh(profile)`: per channel, RSS for exact new views and dates, yt-dlp flat listing for
  subscribers, length and the last 30 long uploads (approximate dates). Channels run 4 at a time
  with progress and Stop. A channel that fails is listed with its reason; the rest go on.
- **Shorts too** (George, 12 Dec): the shorts listing gives ids; views and length come from one
  yt-dlp info call per short, only for shorts from the last 30 days, and a short older than 14
  days is not read again (its views have mostly settled). About 2–3 s a short, 4 at a time:
  roughly 2 minutes for 18 channels on the first refresh, well under a minute after. With the
  API key this becomes one call per 50 shorts.
- Shorts and long videos are ranked apart (their views are not comparable): each gets its own
  × median against the channel's own shorts or long videos.
- Through the `ChannelSource` trait, so the API key slots in later (see the placeholder above).
- Add a channel from a link in any form (`/@handle`, `/channel/UC…`, a video link), resolving
  the id with yt-dlp. The 12 Dec `@Caylus` miss showed that a plain page fetch from Greece hits
  the consent page: use yt-dlp or RSS only.
- Snapshots per day; numbers above computed on read.
- Acceptance: unit tests on a saved RSS file, a saved yt-dlp listing and a saved API answer
  (no network); a live refresh of the 18 GTA channels finishes under 3 minutes the first time
  and under a minute the second, and every channel has lengths, on-topic share and shorts
  views (subscribers where YouTube shows them).

### TRK-2 Formats (agent names, app counts) — M

- `formats` op: the app hands the agent the on-topic videos of the last 30 days, short (title,
  channel, × median, length), ranked; the agent answers with a format name per video from a
  list it keeps per profile (adding names when needed); the app saves them on the profile and
  answers with each format's score, channels, saturation and best examples.
- Formats carry over between refreshes: a new video only needs a name if it is new.
- Acceptance: the first GTA run names at least the six formats in the first read below, and
  every video with × median over 3 has a format.

### TRK-3 Suggestions: what to make next — M

- `suggest` op: the agent reads the profile's dashboard in layers (top formats, rising videos,
  gaps: formats doing well that George has not made, or that no peer has made this week) and
  writes 5 ideas, each with a title, the format, 2–3 source videos, why now (numbers), what to
  record, a thumbnail line. The app saves them as ideas with status.
- George's own channel, [The Aero](https://www.youtube.com/@TheAero), is on the profile tagged
  *mine*, so ideas skip what he already made and the app can show how his videos compare.
- Ideas come in both kinds (George makes long videos and shorts in GTA 6): each idea says long
  or short; a long idea may list 2–3 shorts cut from it (a Clips job once recorded).
- The Aero is in Greek and every tracked channel is in English. Ideas carry an English format
  to a Greek audience: the title is written in Greek in his own title style (caps, "!"), and
  the agent notes when a format leans on English wordplay that will not carry over.
- Acceptance: every idea cites videos that exist in the snapshot and numbers that match it; the
  test checks an idea citing an unknown video id is refused; no idea repeats a format The Aero
  made in the last 30 days unless it says why.

### TRK-4 Replicate a video — M

From a video row or an idea, one action runs `video_research get` and then:

- **Script and key points:** the transcript split into beats (hook, setup, each attempt or
  segment, payoff, outro) with times. The hook's first 30 seconds quoted in full: it is what
  holds viewers.
- **Key moments:** shots and cuts (RES-3) with a frame board per beat, so the agent sees what is
  on screen at each beat.
- **Record list (game videos):** what to do in the game to get the footage, in order: places,
  vehicles, missions, wanted level, time of day, the attempts and the payoff shot, with roughly
  how long each beat runs in the source. The agent writes it from the beats and frames; the
  app saves it in the research notes (`notes`, section `record`) and shows it as a checklist.
- **Edit style:** RES-2's `recipe` drafts a preset and caption look from the video, as today.
- **Title and thumbnail:** the title's pattern (caps words, numbers, "…", "I …") and the
  thumbnail frame saved beside it.
- Acceptance: on one HJDoogan and one FoltynGaming video, the record list covers every beat of
  the source, and the recipe drafts without errors.

### TRK-5 The Research tab (front end) — L

- A fourth workspace beside Edit, Shorts and Clips, open even with no project (research is not
  tied to one), and a Research entry on the start screen.
- Layout: profile picker and Refresh at the top with the last refresh time; four numbers along
  the top (videos this week, the best outlier, the rising format, George's last video's × median
  when *mine* is set); then three areas:
  - **Videos:** a table of on-topic uploads with thumbnail, title, channel, age, length, views,
    × median, views a day, growth; sort on any column; filter by channel, format, length,
    long or shorts; a row opens the video's research (TRK-4).
  - **Formats:** cards per format with score, channel count, saturation, the three best
    thumbnails, a small views-over-time line.
  - **Ideas:** the suggestion list with status, sources and the record checklist; "Make it"
    starts a new project named after the idea with its record list in `plan.md` (PLAN-1).
- Channels page per profile: add by link, tag peer/big/mine, remove; each with subscribers,
  upload rate, on-topic share and median views.
- Built on the shared UI kit (UI-13). `npm run screenshots` with a canned 17-channel profile.
- Acceptance: screenshots at phone and desktop width of all three areas; a sort, a filter and
  opening a research row work against the canned backend.

### TRK-6 MCP access — S

- Ops on `video_research` behind `more` (no new tool): `profiles`, `refresh`, `channels`
  (add/remove/tag), `dashboard` (layered: top 10 first, more on request), `formats`, `suggest`,
  `idea` (save, set status).
- Skill text: one short section: "for what to make next, `video_research` `dashboard` then
  `suggest`; for 'replicate this', `get` then the record list".
- Acceptance: `the_tool_list_stays_small` passes; a headless `claude -p` run (EVAL-1 style)
  asked "what GTA 6 video should I make next?" calls refresh, dashboard and suggest only, and its
  answer cites real videos. Cost listed.

### TRK-7 More profiles — S each

- Stickman documentaries, mini-drama stories, automations, each its own profile and keywords.
  Faceless niches link to the faceless genres ([GEN](ROADMAP.md#gen)): an idea from a faceless
  profile starts a faceless production instead of a recorded project, and its record list
  becomes a scene outline.
- None for now (George, 12 Dec). A niche is added when George wants it, with its channels at
  the same time; nothing is seeded ahead of that.

## Order

TRK-1 → TRK-2 → TRK-6 (so an agent can use it before the tab exists) → TRK-3 → TRK-4 → TRK-5 →
TRK-7. The script in `scripts/` stays useful until TRK-1 lands, then goes.

## The GTA 6 channels (12 Dec)

17 channels George picked, plus his own. Subscribers are filled in by TRK-1; the first read used
RSS only.

| Channel | What they make | GTA 6 in last 15 uploads |
|---|---|---|
| [The Aero](https://www.youtube.com/@TheAero) (*mine*, Greek) | GTA 6 first reaction and news shorts; Steal a Brainrot (Roblox) myth busting and events | 6 |
| [TmarTn2](https://www.youtube.com/@TmarTn2) | Story walkthrough parts, update and DLC news, collectibles | 15 |
| [HJDoogan](https://www.youtube.com/@HJDoogan) | "I ... UNDETECTED in GTA 6" stealth challenges, role-play | 15 |
| [Typical Gamer](https://www.youtube.com/@TypicalGamer) | Walkthroughs, free-roam robberies; Fortnite lives | 10 |
| [Form GTA](https://www.youtube.com/@FormGTA) | Hunting, car restoring, "is absolutely INSANE" tests | 15 |
| [Jelly](https://www.youtube.com/@Jelly) | Supercars, wanted-level chaos | 14 |
| [Hazardous](https://www.youtube.com/@Hazardous) | Stunts, driving, map challenges | 15 |
| [Swagg](https://www.youtube.com/@Swagg) | "Meet the #1 ... in GTA 6" player interviews | 14 |
| [Fudgy GTA](https://www.youtube.com/@FudgyGTA) | Animal chaos, glitches, many shorts | 15 |
| [Caylus Games](https://www.youtube.com/@CaylusPlaysGames) | Secrets and exploration; GTA 5 mods | 12 of 13 |
| [Caylus](https://www.youtube.com/channel/UCVAYy7_zddIx6USjXscV9Vg) | Daily myth busting, supercar steals, "GTA 6 but ..." | 13 |
| [MrBeast Gaming](https://www.youtube.com/@MrBeastGaming) | "100 hours in", "whatever you steal you keep"; Minecraft | 8 |
| [mau](https://www.youtube.com/@mau69) | Myth busting, 24-hour challenges; Fortnite | 10 |
| [MrRoflWaffles](https://www.youtube.com/@MrRoflWaffles) | Gaming news and reactions | 1 |
| [Nemsk](https://www.youtube.com/@Nemsk) | Heists, "robbing EVERY ...", long free roam | 15 |
| [LazarBeam](https://www.youtube.com/@LazarBeam) | Rare uploads; GTA 6 now and then | 3 |
| [Dylan Gaming](https://www.youtube.com/@JMDgameplay) | Hunting and fishing | 12 |
| [FoltynGaming](https://www.youtube.com/@FoltynGaming3) | Myth busting, "followed X for 24 hours" | 15 |

## First read (12 Dec, last 21 days, RSS)

What beat its channel's usual views most:

| × median | Views | Channel | Video |
|---|---|---|---|
| 18.2 | 4.38M | HJDoogan | I Breached The Prison UNDETECTED in GTA 6 |
| 16.8 | 1.10M | mau | I Became IRREDEEMABLE in GTA 6 (What Happens?) |
| 15.4 | 77K | Fudgy GTA | I Released a TIGER Into a Police Station in GTA 6 |
| 10.5 | 688K | mau | I Spent 24 Hours Robbing Mansions in GTA 6 |
| 9.9 | 2.77M | Nemsk | My BIGGEST HEIST in GTA 6 |
| 9.0 | 2.51M | Nemsk | Robbing EVERY BANK in GTA 6 Without Stopping |
| 6.1 | 1.54M | Form GTA | Hunting GTA 6's DEADLIEST Animals Made Me RICH |
| 5.7 | 373K | mau | I Busted 48 Extreme Myths in GTA 6 |

Formats that repeat across channels:

- **Break in unseen:** prison, plane, military base, power plant (HJDoogan, 4 of his top 5).
- **Rob every X / biggest heist:** banks, malls, mansions (Nemsk, mau, Typical Gamer).
- **Myth busting with a count:** "Busting 33/46/48/57 myths" (FoltynGaming 3.7M, Caylus, mau).
- **Follow someone for 24 hours:** a cop, an NPC (FoltynGaming 3.5M and 1.5M).
- **Hunting and rare animals:** deadliest, exotic, unique alligator (Form GTA, Dylan Gaming,
  HJDoogan).
- **Animal chaos in a public place:** tiger in a police station, polar bear in a nightclub
  (Fudgy GTA).

Limits of this read: one snapshot (no growth yet), RSS only (15 uploads, so slow channels such as
LazarBeam reach back to April 2025 and fast ones only a week), medians mix long videos of
different ages.

## Your channel next to the others (12 Dec, RSS)

The Aero's latest 15 uploads, read from the feed:

- **Shorts carry the reach.** Steal a Brainrot shorts reached 175K, 80K and 76K views in May;
  long videos reach 665–1.6K.
- **GTA 6 so far:** one long first reaction (28 Aug, 758 views) and five news shorts
  (30 Aug–12 Sep, 912–6.6K views, best: the first-details short at 6.6K).
- **Nothing since 12 Sep.** The tracked channels have posted GTA 6 daily since release (late
  November); none of the formats in the first read is on The Aero yet.
- **No Greek channel is tracked**, so no peer to compare views with. Adding one or two Greek GTA
  creators as *peer* would make "what can I repeat" much sharper, whenever George names them.

## Answered by George (12 Dec)

1. **Own channel:** [The Aero](https://www.youtube.com/@TheAero), tagged *mine*.
2. **Shorts:** tracked, with views (TRK-1).
3. **What he makes in GTA 6:** long videos and shorts.
4. **API key:** added later; placeholders now
   ([the API key placeholder](#the-api-key-placeholder)).
5. **Other niches:** none for now; added with their channels when wanted.
