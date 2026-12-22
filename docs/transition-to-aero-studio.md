# Transition to Aero Studio

Asked by George on 23 Dec 2026. AeroEdits edits videos. Aero Studio would cover the whole job:
the idea, the recording, the edit, the thumbnail and the upload. This file owns the plan (work
IDs `STU-1` to `STU-8`). Nothing here is built yet. "Aero Studio" is the working name.

## What it is

One app with a home screen and five sections:

| Section | Answers | Exists today | Missing |
|---|---|---|---|
| **Ideas** | What do I make next? | `video_research` for one video; the [Research tab](research-tab.md) design | The tab (TRK-1 to TRK-7) |
| **Record** | Get the footage | AeroShoot, a separate app | Starting it from here, and the recording arriving in the project |
| **Edit** | Make the video | AeroEdits: Edit, Shorts, Clips, Faceless | Nothing |
| **Thumbnails** | Make people click | "Draw it", photo library, style rules, inside Export (PUB-1) | Its own page |
| **Publish** | Get it out, see how it does | Upload, schedule, draft through Zernio, inside Export (PUB-2) | Its own page; the list of videos and their numbers |

**One video moves through all five.** This is the reason to join them. An idea becomes a project
with its record list; the recording lands in that project; the edit, thumbnail and upload belong
to it; the published numbers come back to Ideas. The home screen shows each video and its next
step.

The unit is the project folder that exists now. A video that is only an idea is a project with no
recording yet.

## What does not change

- **Edit stays as it is.** No feature moves out of it, and the Export window keeps its package and
  upload steps. The new pages open the same things from another place, with the same code.
- **Nothing starts on its own.** Refreshing channels, drawing and uploading start from a click or
  an agent call. No timers, no watched folders.
- **No built-in chat.** The user's own agent works in every section over MCP.
- **Nothing is uploaded without George saying so**, for that video.
- **Internal names stay `aeroedits`**: the MCP server, the `aeroedits do` command, the skill, the
  `%APPDATA%\AeroEdits` and `Documents\AeroEdits` folders, the keychain entry and the app
  identifier. Renaming them would disconnect agents and lose saved keys, styles and presets, and
  nobody sees them.

## What does change

[Product](product.md#out-of-scope) says "no screen recorder inside the editor". George's request
replaces that for Aero Studio. The line changes when STU-5 is built.

## The recorder

AeroShoot and AeroEdits are both Tauri 2 apps with a Rust core and a React front end, and already
share the `.aero` format. Read on 23 Dec: AeroShoot has about 23,000 lines of Rust and its own
repository. Its interface uses React 18, Vite 5 and Tailwind 3; the editor uses React 19, Vite 8
and Tailwind 4. It takes no command-line options, so another app can open it but cannot tell it
what to record.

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

## Steps

Each step ends with something George can open and judge. Times are Claude's working time with
tests; George's review, a build of the installer and GitHub's checks come on top.

| ID | Work | Done when | Time |
|---|---|---|---|
| <a id="stu-1"></a>STU-1 | **Mockup.** The home screen and the five sections as pictures, in the UI-13 look, with a real video in each stage | George picks or corrects it | 45 min |
| <a id="stu-2"></a>STU-2 | **Shell and home.** A side bar with the five sections, open with no project. Home lists videos with their stage (idea, recorded, editing, ready, published), next step and thumbnail. The stage is worked out from what the project holds, never typed in | Every project opens from Home in the right section; Edit starts no slower than before | 1.5–2 h |
| <a id="stu-3"></a>STU-3 | **Thumbnails and Publish pages.** Thumbnails: the video's drawings side by side, photos, redraw with a note, choose one, see it at phone size. Publish: title, description, chapters, channel, private or scheduled, and past uploads with their state | Both do all that Export does, on the same saved package; no paid call without a click and its price | 3–4 h |
| <a id="stu-4"></a>STU-4 | **Record link**, as above | A recording made from the Record page reaches its project in two clicks | 1–2 h |
| <a id="stu-6"></a>STU-6 | **Ideas.** TRK-1 to TRK-6 from [Research tab](research-tab.md), shown as the Ideas section instead of a tab beside Edit. "Make it" creates the video with its record list, which the Record page shows as a checklist | The acceptance checks of TRK-1 to TRK-6 | 7–10 h |
| <a id="stu-7"></a>STU-7 | **How my videos do.** Views of George's own uploads from public data (the same source as TRK-1, no sign-in): each against the channel's usual, in Publish and in Ideas | Numbers match the public YouTube page on the day | 1–1.5 h |
| <a id="stu-8"></a>STU-8 | **The name.** Window title, installer, icon, start menu, docs and website text. Internal names stay | An update over AeroEdits keeps projects, keys, styles and agents working, and leaves one app installed, not two | 1–1.5 h |
| <a id="stu-5"></a>STU-5 | **Recorder joined**, as above, only if the link is not enough | A one-hour game recording drops no more frames than AeroShoot alone, and survives the editor being closed by force | 4–8 h, plus George's recordings to test it |

**Order:** STU-1, 2, 3, 4, then STU-6, 7, 8, and STU-5 last. IDs are fixed; the table is in working
order.

- **First version (STU-1 to STU-4): 6–9 hours.** All five sections exist, with Ideas showing
  saved ideas only.
- **Everything except STU-5: 15–22 hours.** With it, 19–30.

The GTA 6 video comes first: it is the real test of Edit.

## Not in the first version

- **Replying to comments, or changing videos already on YouTube.** This would probably need a
  Google sign-in, which the app does not have. Zernio's own support for it was not checked.
- **Private numbers** (watch time, click rate). Same reason. They would make Ideas much better, so
  they are the first thing to add if George wants to sign in.
- Other platforms beyond what upload supports today, and working in teams.

## Risks

| Risk | What we do |
|---|---|
| The app becomes heavy and Edit gets slower | Sections load when opened; Edit's start and preview are measured before and after STU-2 |
| Five half-finished sections | One section at a time; an unfinished one is not shown |
| Two ways to do the same thing (Export and the pages) | One saved package and one set of commands under both |
| An AeroShoot update breaks the link | `.aero` stays the contract, with its existing tests in the editor |
| The name | See below |

## Decisions for George

1. **The name.** One web search on 23 Dec found no app called "Aero Studio", but that is not a
   trademark check. Two things to weigh: Adobe had an app called Aero, and AeroShoot's internal
   identifier is already `ai.aeroshoot.studio`. Needed by STU-8, not before.
2. **Who it is for.** Only George, or other creators too? For others it needs a first-run guide,
   and each person their own Zernio and OpenRouter keys. The plan assumes George first.
3. **YouTube sign-in**, later: yes or no. It decides whether private numbers and comments are ever
   possible.

Not blocking: STU-1 can start without any of them.
