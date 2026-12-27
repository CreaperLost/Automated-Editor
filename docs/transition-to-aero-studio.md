# Transition to Aero Studio

Asked by George on 23 Dec 2026. AeroEdits edits videos. Aero Studio would cover the whole job:
the idea, the recording, the edit, the thumbnail and the upload, for several channels, in every
format, and live. This file owns the plan (work IDs `STU-1` to `STU-12`, and `TRK` for [Ideas](#trk)). The name "Aero
Studio" and the mockup are OK (George, 23 Dec). **George's go, 25 Dec 2026:** "it should begin making
the AeroStudio application. First the general menu structure, and then bring in the recording
(AeroShoot) in the application." So STU-2 comes first, then STU-4 and STU-5, which was under "later".
What is built is in [Architecture](architecture.md#stu-2-built). George added channels, formats and the Live section the
same night, after the first mockup.

**The look** ([all 8 screens](images/aero-studio-look.jpg)): George made these with an image tool from
the mockup and the app's colours, 23 Dec. Build to them, with these corrections: text about 15%
larger, the window fills the screen; Home has larger steps with icons and five short teal segments
in place of the grey lines; Thumbnails has a delete button on each photo and drawing, not on the
phone's videos; Publish also has each app's own caption and the list of videos with their views.

**The pictures set the look, not the features** (George's worry, 23 Dec: the screens "don't have
most of the needed functionality"). Nothing AeroEdits does today is dropped because a picture
leaves it out. Before a screen is built, list everything today's screen can do and say where each
goes in the new one: in view, in a menu, or in a panel that opens. George sees that list first.
What has no place in the picture gets one in the same style.

## What it is

One app with a channel switcher, a home screen and six sections:

| Section | Answers | Exists today | Missing |
|---|---|---|---|
| **Ideas** | What do I make next? | `video_research` for one video; the [design](#trk) | The section (TRK-1 to TRK-7) |
| **Record** | Get the footage | AeroShoot, a separate app | Starting it from here, and the recording arriving in the project |
| **Live** | Stream, then use the stream | Nothing for streaming; Clips cuts the best moments from a long video | The section: plan a stream, and turn a finished one into videos |
| **Edit** | Make the video | AeroEdits: Edit, Shorts, Clips, Faceless | Nothing |
| **Thumbnails** | Make people click | "Draw it", photo library, style rules, inside Export (PUB-1) | Its own page |
| **Publish** | Get it out, see how it does | Upload, schedule, draft to YouTube through Zernio, inside Export (PUB-2) | Its own page; TikTok and Instagram; the list of videos and their numbers |

**One video moves through Ideas, Record, Edit, Thumbnails and Publish.** This is the reason to join them. An idea becomes a project
with its record list; the recording lands in that project; the edit, thumbnail and upload belong
to it; the published numbers come back to Ideas. The home screen shows each video and its next
step.

The unit is the project folder that exists now. A video that is only an idea is a project with no
recording yet.

## Channels

George runs two YouTube channels (his answer, 23 Dec), each with its own topic:

| Channel | Topic | Language |
|---|---|---|
| The Aero | GTA 6 and myths | Greek |
| Aero | AI education | English |

So **the channel is the top level**: everything on screen belongs to the one that is picked, and "All
channels" shows them together on Home. The two names are nearly the same, so each channel also has
its own colour and shows its topic wherever its name appears, above all on the upload button.

A channel holds its name, topic, language and the formats it makes, and **points to** things that
exist already:

- its preset (how its videos are edited) and its style (how they look), so picking the channel
  sets both for a new video;
- its research profile (which channels to watch, [TRK](#concepts)), so Ideas are
  about its topic;
- its accounts: which YouTube channel, TikTok and Instagram its videos go to.

It keeps no look or editing setting of its own: those stay in the style and the preset. A video
belongs to one channel. Upload shows the channel's name on the button, because sending a video to
the wrong channel is the mistake to prevent.

One channel with two topics is one channel with two research profiles, not two channels.

## Formats

One video can go out in several formats: the long video, shorts cut from it, or a short of its own.
Each **post** is one format in one place, with its own title, caption, time and state:

| Format | Goes to | Today |
|---|---|---|
| Long, 16:9 | YouTube | Built |
| Vertical, 9:16 | YouTube Shorts | Built |
| Vertical, 9:16 | TikTok, Instagram Reels | Editing is built; sending is not (`publish/zernio.rs` takes only YouTube accounts) |
| Live | YouTube | Not built |

A short is exported once and sent to the places that are ticked. What differs per place is checked
before sending: length, caption length, tags, and the area each app covers with its buttons. Zernio's
site says it posts to TikTok and Instagram with several accounts on one key, and that TikTok
Business accounts can only post publicly, with private posts only as drafts in the TikTok inbox (read
23 Dec, not tried). So "Private, I check it first" may not exist on TikTok, and the page must say so.

## Live

Three moments, in the order they are worth building:

1. **Before (STU-11):** title, thumbnail, date and a run list for the stream, made like any video.
2. **After (STU-11):** bring in the recording of the stream, find its best moments, and cut clips,
   shorts or a highlights video with the Clips tools that exist. This is where most of the value is:
   one stream feeds the channel for days.
3. **On air (STU-12):** stream from the app itself, through the recorder, which already captures the
   game, camera and sounds. It sends to YouTube with the channel's stream key, and records clean
   separate tracks at the same time. Until then George streams with a program of his choice.

The recording comes from AeroShoot running during the stream, or from his own finished stream on
YouTube. Importing OBS files was turned down earlier and stays out unless he asks.

George enters stream keys himself; they are kept in the system's keychain and never shown to an
agent. Going live is always his click, never an agent's. Live chat and viewer numbers would probably
need the YouTube sign-in below. YouTube asks for a verified channel, and turning streaming on the
first time can take up to 24 hours.

## What does not change

- **Edit stays as it is.** No feature moves out of it, and the Export window keeps its package and
  upload steps. The new pages open the same things from another place, with the same code.
- **Nothing starts on its own.** Refreshing channels, drawing and uploading start from a click or
  an agent call. No timers, no watched folders.
- **No built-in chat.** The user's own agent works in every section over MCP.
- **Nothing is uploaded or streamed without George saying so**, for that video, that channel and
  that place.
- **Internal names stay `aeroedits`**: the MCP server, the `aeroedits do` command, the skill, the
  `%APPDATA%\AeroEdits` and `Documents\AeroEdits` folders, the keychain entry and the app
  identifier. Renaming them would disconnect agents and lose saved keys, styles and presets, and
  nobody sees them.

## What does change

[Product](product.md#out-of-scope) says "no screen recorder inside the editor". George's request
replaces that for Aero Studio: the line now rules out only recording in the editor's own process.

## The recorder

AeroShoot and AeroEdits are both Tauri 2 apps with a Rust core and a React front end, and already
share the `.aero` format. Read on 23 Dec: AeroShoot has about 23,000 lines of Rust and its own
repository. Its interface uses React 18, Vite 5 and Tailwind 3; the editor uses React 19, Vite 8
and Tailwind 4. It took no command-line options, so another app could open it but not tell it
what to record; version 0.2.0 can be [driven](architecture.md#stu-5-built).

**Rule: recording always runs in its own process.** It raises its own priority and must not drop
frames in a game. The editor uses the graphics card, holds a lot of memory, and can hang. A frozen
editor must never cost a recording.

Two steps, and the second only if the first feels clumsy:

1. **Link (STU-4).** The Record page starts the installed AeroShoot and lists recent recordings
   from `Documents\AeroShootRec`. "Use in this video" adds one to the project. The list is read
   when the page opens or on Refresh.
2. **Join (STU-5).** One installer carries both programs. The Record page has the source, camera,
   microphone and mode controls, and drives the recorder process over a private local connection.
   The recorder keeps its small on-screen controls and hotkeys. Its settings screens are rebuilt on
   the editor's kit rather than carried over, because of the version gap above.
   Done 27 Dec ([REC-1](architecture.md#rec-1-built)): AeroShoot's Rust core is the crate
   `src-tauri/recorder/`, and the program records as `aeroedits record --from-editor`, a process
   of its own. Its window was not carried over: the Record page has the preview and the meters.

## Steps

Each step ends with something George can open and judge. Times are Claude's working time with
tests; George's review, a build of the installer and GitHub's checks come on top.

| ID | Work | Done when | Time |
|---|---|---|---|
| <a id="stu-1"></a>STU-1 | **Mockup.** The home screen and the sections as pictures, in the UI-13 look, with a real video in each stage | Done: George picked the look above | 45 min |
| <a id="stu-2"></a>STU-2 | **[Built 25 Dec](architecture.md#stu-2-built); the channel switcher came with STU-9.** **Shell and home.** A side bar with the sections and the channel switcher, open with no project. Home lists videos with their stage (idea, recorded, editing, ready, published), next step and thumbnail. The stage is worked out from what the project holds, never typed in | Every project opens from Home in the right section; Edit starts no slower than before | 1.5–2 h |
| <a id="stu-9"></a>STU-9 | **[Built 27 Dec](architecture.md#stu-9-built); left: George puts his existing videos in their channels (Home, ⋮ › Put in a channel).** **Channels: The Aero and Aero.** Add, edit, switch, "All channels"; a new video takes the channel's preset, style, language, research profile and accounts; every video, idea and post stores its channel; existing projects are sorted once by George | A new video in each starts with the right look, and neither shows the other's ideas or videos | 2–3 h |
| <a id="stu-3"></a>STU-3 | **Thumbnails and Publish pages.** Publish [built 27 Dec](architecture.md#stu-3-built). Thumbnails ([built 26 Dec](architecture.md#pub-3-built)): the video's drawings side by side, photos, redraw with a note, choose one, see it at phone size. Publish: title, description, chapters, channel, private or scheduled, and past uploads with their state | Both do all that Export does, on the same saved package; no paid call without a click and its price | 3–4 h |
| <a id="stu-10"></a>STU-10 | **[Built 27 Dec](architecture.md#stu-10-built), tried on mocked replies only.** **Formats and places.** Posts per video; TikTok and Instagram through Zernio; a caption per place; the checks per place | One short goes to three places from one page with mocked replies; a real one only when George says so | 3–4 h |
| <a id="stu-4"></a>STU-4 | **[Built 25 Dec](architecture.md#stu-4-built).** **Record link**, as above | A recording made from the Record page reaches its project in two clicks | 1–2 h |
| <a id="stu-6"></a>STU-6 | **[Built 27 Dec](architecture.md#stu-6-built).** **Ideas.** [TRK-1 to TRK-6](#trk), shown as the Ideas section instead of a tab beside Edit. "Make it" creates the video with its record list, which the Record page shows as a checklist | The acceptance checks of TRK-1 to TRK-6 | 7–10 h |
| <a id="stu-7"></a>STU-7 | **[Built in Ideas 27 Dec](architecture.md#stu-7-built); left: the same numbers in Publish, on the STU-10 page (`tracking::page` `YourChannel`).** **How my videos do.** Views of George's own uploads from public data (the same source as TRK-1, no sign-in): each against the channel's usual, in Publish and in Ideas | Numbers match the public YouTube page on the day | 1–1.5 h |
| <a id="stu-11"></a>STU-11 | **[Built 27 Dec](architecture.md#stu-11-built); George judges the clips of a real stream.** **Live: before and after.** The Live section, stream plans, finished streams, "Find the best moments" | A finished stream of 2 hours gives clips George would post, without him scrubbing through it | 3–4 h |
| <a id="stu-8"></a>STU-8 | **[Built 27 Dec](architecture.md#stu-8-built) as "Aero Studio"; left: George installs the next build over AeroEdits and checks there is one app, and a new icon if he wants one.** **The name.** Window title, installer, icon, start menu and docs. Internal names stay | An update over AeroEdits keeps projects, keys, styles and agents working, and leaves one app installed, not two | 1–1.5 h |
| <a id="stu-5"></a>STU-5 | **[Built in part 25 Dec](architecture.md#stu-5-built)**; [what is left](ROADMAP.md#aero-studio). **Recorder joined**, as above; moved up by George, 25 Dec | A one-hour game recording drops no more frames than AeroShoot alone, and survives the editor being closed by force | 4–8 h, plus George's recordings to test it |
| <a id="stu-12"></a>STU-12 | **Live: on air.** Stream from the recorder with the channel's key, recording at the same time; a private test stream; a clear on-air sign; reconnect when the internet drops | A one-hour private stream with no break, a clean recording beside it, and the game no slower than when only recording | 6–10 h, plus George's test streams |

**Order:** the [Roadmap's table](ROADMAP.md#the-order-george-23-dec) decides (George, 24 Dec):
STU-4, STU-2, STU-9 and STU-8, then STU-10 (from today's Export page), STU-3, STU-6 and STU-7. STU-11 and 12 (live) are for later; STU-5 was moved up on 25 Dec. IDs are fixed. Channels come right after the shell, because
adding them later would mean reworking every page.

Sizes, in the first plan's groups:

- **First version (STU-1, 2, 9, 3, 10, 4): 11–16 hours.** Both channels, every format, and all
  sections except Live, with Ideas showing saved ideas only.
- **Then Ideas, numbers, Live before and after, and the name (STU-6, 7, 11, 8): 12–17 more.**
- **Last, the recorder inside the app and streaming from it (STU-5, 12): 10–18 more.** STU-12 needs
  STU-5's connection to the recorder.

The GTA 6 video comes first: it is the real test of Edit.

<a id="where-it-went"></a>
## Where today's functions went

George sees this list before a screen changes. Checked against the code on 25 Dec.

**The start screen became Home** (STU-2):

| Before | Now |
|---|---|
| Edit a recording, Start an empty project, Faceless video, Open a project or recording folder | Home › New video, all four. With no videos yet they are large buttons on the page |
| Recent projects: open one | Home lists every project in `Documents\AeroEdits` and its `Faceless` folder, and recent ones kept elsewhere. Click the picture or the name |
| Remove one from the list | ⋮ on its line › Take off Home. "Show … taken off Home" under the list brings it back |
| Clear list | Edit › File › Open recent › Clear this list. It clears that menu; Home reads the folders |
| A project whose folder is gone | Last in the list, greyed, with ⋮ › Take off the list |

**The top bar with no project open** is gone, since the side bar and Home hold what it had:

| Before | Now |
|---|---|
| Open, New project | Home › New video |
| File › New, Open, Open recent | The same, and in File once a video is open |
| File › Settings, Keyboard shortcuts, AI agents, Accounts | Settings at the foot of the side bar, each a page there. "No agent connected" opens AI agents |
| File › Advanced settings | Settings › General, and in File once a video is open |

**With a video open** nothing moved: File, the preset, the name, Saved, undo, redo, history, Edit, Shorts,
Clips, Faceless, the agent's pill, Export and Back to editing are where they were. The app's name went from
the top bar to the side bar. Closing a project goes to Home. The video stays open, paused, while another
section shows; the bar at the bottom still tells exports and background work.

<a id="trk"></a>
## The Ideas section in detail (TRK)

George, 12 Dec: keep a list of YouTube channels per niche, see what works, get the next video to make, and turn any
video into a script, key moments and a list of what to record. GTA 6 first. It becomes the Ideas section (STU-6).

**Limits.** Research runs on a click or an agent's call, never a timer. It looks at other people's videos, never at his
recordings for highlights. The app gathers and counts; his own agent reads and writes. Downloads stay in
`video_research`'s folder ([RES-1](architecture.md#res-1)). New operations go on an existing tool.

**Today.** `video_research` studies one video, and since 27 Dec follows channels: TRK-1, TRK-2, TRK-4 and TRK-6 are
[built](architecture.md#trk-built) for agents, and TRK-3 and TRK-5 give five ideas and the Ideas section. The GTA 6 profile (17 channels plus The Aero, 17 formats) is built in.

### Where the numbers come from (measured 12 Dec)

| Source | Gives |
|---|---|
| RSS feed per channel | Latest 15 uploads with exact views and dates; under 1 s, no key |
| yt-dlp flat listing | Every long upload with length, rounded views, about-right dates, subscribers; about 4 s for 40 |
| yt-dlp on one video | Everything exact; 2 to 3 s each. Needed for each short, whose listing has no views |
| YouTube Data API | Everything exact, about 100 of 10,000 free units a refresh; needs a Google key |

George's choice: RSS and yt-dlp now, the API key later. So build one `ChannelSource` trait with the keyless source, and an
API source that waits for a `youtubeApiKey` setting and falls back when it fails. Every number says whether it is exact or
rounded. Never fetch the plain page: from Greece it gives the consent page.

### What it keeps

- **Profile:** a niche with keywords, channels and what George makes in it, in the app data folder
  (`research/profiles/<slug>.json`). A niche is added when he wants one.
- <a id="concepts"></a>**Channel:** tagged *mine* (compared, never ranked), *peer* (his size) or *big* (sets trends).
- **Snapshot:** one refresh a day; two give growth.
- **Format:** an idea several channels repeat ("break in unseen"). The agent names it, the app counts it.
- **Idea:** title, format, source videos, why now, what to record, long or short, and a status.

### The numbers

The app computes them, long videos and shorts apart: views against the channel's median of its last 30 (needs at least 8
uploads), views a day (from the second day, or past 30 days for rounded dates), growth between snapshots, views per
subscriber, share of videos on the topic, a format's score across channels, how many made it in the last 7 days, and which
length works.

### Steps

Order: TRK-1, 2, 6, 3, 4, 5, 7.

| ID | Work, and when it is done |
|---|---|
| <a id="trk-1"></a>TRK-1 (M) | **[Built 27 Dec](architecture.md#trk-built).** **Profiles and refresh.** Four channels at a time, with progress and Stop; shorts of the last 30 days; add a channel from any link. Done when 18 channels refresh in under 3 minutes, then under 1, with tests on saved answers |
| <a id="trk-2"></a>TRK-2 (M) | **[Built 27 Dec](architecture.md#trk-built).** **Formats,** kept between refreshes. Done when the six below are found and every video over 3 times its median has one |
| <a id="trk-3"></a>TRK-3 (M) | **[Built 27 Dec](architecture.md#trk-3-built).** **Five ideas** with sources and numbers, titles in Greek in his style, skipping what The Aero made in the last 30 days. Done when an idea citing an unknown video is refused |
| <a id="trk-4"></a>TRK-4 (M) | **[Built 27 Dec](architecture.md#trk-4-built).** **Copy a video:** beats with times, the first 30 s in full, pictures per beat, an ordered list of what to do in the game, RES-2's recipe, title and thumbnail pattern. Done when the list covers every beat of one HJDoogan and one FoltynGaming video |
| <a id="trk-5"></a>TRK-5 (L) | **[Built 27 Dec](architecture.md#trk-3-built), with the Record page's checklist ([STU-6](architecture.md#stu-6-built)).** **The page,** open with no project: videos table, format cards, ideas with "Make it" (a project with its record list), channels. Done with screenshots at phone and desktop width |
| <a id="trk-6"></a>TRK-6 (S) | **[Built 27 Dec](architecture.md#trk-built).** **For agents:** `profiles`, `refresh`, `channels`, `dashboard`, `formats`, `suggest`, `idea` on `video_research`. Done when "what GTA 6 video next?" cites real videos |
| <a id="trk-7"></a>TRK-7 (S each) | **[Built 27 Dec](architecture.md#trk-7-built).** **More niches:** stickman, mini-drama, automations; a faceless one starts a faceless production |

### First read (12 Dec, 21 days)

Six formats that repeat: **break in unseen** (HJDoogan, 18 times his median), **rob every X** (Nemsk, mau), **myths with a
count** (FoltynGaming, Caylus, mau), **follow someone for 24 hours** (FoltynGaming), **hunting rare animals** (Form GTA,
Dylan Gaming), **animal chaos in public** (Fudgy GTA).

The Aero: shorts carry the reach (up to 175,000 views, long videos up to 1,600), and nothing on GTA 6 since 12 September. No
Greek channel is tracked; one or two as *peer* would help, when George names them.

## Not in the first version

- **Replying to comments, or changing videos already on YouTube.** This would probably need a
  Google sign-in, which the app does not have. Zernio's own support for it was not checked.
- **Private numbers** (watch time, click rate). Same reason. They would make Ideas much better, so
  they are the first thing to add if George wants to sign in.
- Streaming from the app (STU-12), live chat, and streaming to several places at once.
- Places other than YouTube, TikTok and Instagram, and working in teams.

## Risks

| Risk | What we do |
|---|---|
| The app becomes heavy and Edit gets slower | Sections load when opened; Edit's start and preview are measured before and after STU-2 |
| Five half-finished sections | One section at a time; an unfinished one is not shown |
| Two ways to do the same thing (Export and the pages) | One saved package and one set of commands under both |
| An AeroShoot update breaks the link | `.aero` stays the contract, with its existing tests in the editor |
| A video goes to the wrong channel or place | The channel and places are named on the upload button; a video belongs to one channel |
| A stream fails while live | George's own streaming program stays the way to go live until a private test stream has held for an hour |
| The name | See below |

## Decisions for George

1. **The name.** One web search on 23 Dec found no app called "Aero Studio", but that is not a
   trademark check. Two things to weigh: Adobe had an app called Aero, and AeroShoot's internal
   identifier is already `ai.aeroshoot.studio`. STU-8 (27 Dec) took "Aero Studio" as the default, because George
   said to pick defaults; another name is a change of the shown strings only (see Architecture).
2. **Who it is for.** Only George, or other creators too? For others it needs a first-run guide,
   and each person their own Zernio and OpenRouter keys. The plan assumes George first.
3. **YouTube sign-in**, later: yes or no. It decides whether private numbers and comments are ever
   possible.

4. **The channels:** answered 23 Dec: The Aero and Aero. Still open for Aero: the formats it
   makes, and which channels it should watch.
5. **TikTok and Instagram accounts:** he connects them in Zernio himself, when STU-10 is ready.
