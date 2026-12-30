# Roadmap

Only work that is left. What is built is in [Architecture](architecture.md), what the app is for in
[Product](product.md), decisions in [Handoff](HANDOFF.md). When an item is done, describe it in
Architecture and delete it here. Work IDs never change.

Sizes: S is about two days, M a week, L more than a week. The longer specs this page had until
23 December: `git show 7cc6d76:docs/ROADMAP.md`.

## The order (George, 23 Dec)

Gone through item by item with George on 24 December.

Take the first block that is not done. **Talk** means: talk with George before building.
**First run `python scripts/roadmap_status.py`:** it lists the work on other branches that this page can't show yet.

| Block | Items |
|---|---|
| 1. A graphic plays the moment it is added (needs the PC) | [GFX-13](#gfx-13) |
| 2. Reliable agent, fewer tokens | In order: [EVAL-1](#eval-1), then what is left of [AUTO-4](#auto-4) (**talk**: George picks the next piece) |
| 3. Styles, and copying them from videos | [ORG-2](#org-2), [RES-2](#res) |
| 4. Agent quality | [HEAR-1](#hear-1) (**talk**: the model), [AGT-8](#agt-8) |
| 5. Gaming | [HYP-1](#hyp-1): George looks at a few sounds |
| 6. Aero Studio: the rest of recording in the app, the two channels, the name | [What is left of STU-5](#aero-studio) (STU-9 and STU-8 [built 27 Dec](architecture.md#stu-8-built); George sorts his existing videos into channels and installs the next build over AeroEdits once to check one app is left) |
| 7. Aero Studio: TikTok and Instagram | [STU-10](transition-to-aero-studio.md#stu-10) ([built 27 Dec](architecture.md#stu-10-built); left: George connects TikTok and Instagram in Zernio and says when a real post may go) |
| 8. Thumbnails (built, a few leftovers) and Publish pages | [PUB-3](#pub-3), [STU-3](transition-to-aero-studio.md#stu-3) (Publish [built 27 Dec](architecture.md#stu-3-built) with defaults George can change; left: his look at it) |
| 9. Ideas and research | TRK-1 to 7 [built 27 Dec](architecture.md#trk-built) (TRK-4 [too](architecture.md#trk-4-built), TRK-7 [too](architecture.md#trk-7-built), STU-6 [too](architecture.md#stu-6-built)), [STU-7](transition-to-aero-studio.md#stu-7) ([built 27 Dec](architecture.md#stu-7-built), in Ideas and Publish) |
| 10. More B-roll and George's own reactions | [MEM-3](#mem-3), [MEM-1](#mem-1) |

**Later**, not in the order (George, 24 Dec): faceless videos ([FCL](#fcl), [GEN](#gen)), live streaming
([STU-12](transition-to-aero-studio.md#stu-12); STU-11 [built 27 Dec](architecture.md#stu-11-built)), and everything under [Later](#later).

Any time, outside the order: [small ideas George picked](#picked-29-dec) (first), [Mac bugs](#mac), [small leftovers](#small-leftovers).
What George has to try: [Checks waiting on George](#checks-waiting-on-george).

<a id="picked-29-dec"></a>
## Small ideas George picked (29 Dec)

George, 29 Dec: "Cool add to roadmap". Free to build, no talk needed: take them in this order. Make the sensible
choices and list them in the PR. Each needs no paid call. FIND-1 comes after the first five.

- <a id="try-1"></a>~~**TRY-1, a 10-second check before a long take (S).**~~ [Built 29 Dec](architecture.md#try-1-built); left: George tries it once on his PC
  ([check](#checks-waiting-on-george)). The Record page records 10 s and says what is wrong
  before a 20-minute take is lost: "mic too quiet", "fan noise", "your head is cut off at the top". Plain words, a fix for
  each. The numbers (level, noise floor, where the face sits) are in the app's code. Done when each warning is shown by a test
  on made-up media, and the page is screenshotted.
- <a id="cap-1"></a>~~**CAP-1, captions that read as whole phrases (S).**~~ [Built 29 Dec](architecture.md#cap-1-built). A caption line never ends on a short describing word
  ("the green") with its word ("button") on the next line. English and Greek.
- <a id="guide-1"></a>~~**GUIDE-1, a written guide from each tutorial (S-M).**~~ [Built 29 Dec](architecture.md#guide-1-built); left: George
  makes one from a real tutorial ([check](#checks-waiting-on-george)). The video's steps as text, with a screenshot at each click and its time, as a page and as a pinned comment.
- <a id="drift-1"></a>~~**DRIFT-1, shorts that match the final video (S).**~~ [Built 30 Dec](architecture.md#drift-1-built). When words cut from the main video still play in a
  short or clip, that short says so ("3 words you cut from the video still play here"), with one button to cut them there too.
- <a id="pace-1"></a>~~**PACE-1, a voice speed check for faceless videos (S).**~~ [Built 30 Dec](architecture.md#pace-1-built). After voicing, words a second for each line; lines
  much faster or slower than the rest (a rushed hook, a dragging end) are flagged with their time, in `check`. Free, no AI call.
- <a id="find-1"></a>~~**FIND-1, search every recording (S-M).**~~ [Built 30 Dec](architecture.md#find-1-built); left: George searches
  his own recordings once on his PC ([check](#checks-waiting-on-george)). Window titles are never recorded (privacy rule of the
  window telemetry), so a program is found by its name: "Settings" finds the Settings app.

<a id="gta6-findings"></a>
## Graphics that play at once

- <a id="gfx-13"></a>**GFX-13, a graphic plays the moment it is added (M, needs the PC).** Approach agreed with George, 24 Dec.
  Today a hidden browser captures every frame at export size: an 8 s graphic at 60 fps is 480 frames, 30 to 40 s
  on his RTX 3060, and one changed word draws it all again. The one being waited for already goes first
  ([UI-26](architecture.md#ui-26-built)). Aim: something moves within a second.
  - **The approach:** the graphic is a web page, and the preview already sits under a transparent web view. So play
    the page itself over the preview at once, draw the real video in the background as today, and swap it in when
    ready. Storyboards, `frame_render` and exports never use the live page.
  - **Built 24 Dec:** faster renders ([measured](architecture.md#gfx-13-built)) and [the live page](architecture.md#gfx-13-live), for
    graphics on the whole canvas of the main video with nothing above them. **Left: George judges** the movement and
    the swap to the finished video, on his PC. It is in the app since 24 Dec.
  - **The fallback, a quick version:** smaller and at fewer frames a second, for what the live page can't do: a
    graphic under the camera, captions or another clip, one with an effect or blend on it, and 3D that stutters.
    The app decides which one is used. Never exported.
  - **Not chosen:** ready-made videos for built-in overlays (no help once text, colour or length changes) and
    only keeping a browser open (saves the start, not the frames).
  - **Done when** George finds the movement and the swap good, on the Mac too. There the page shows at once,
    follows the playhead and gives way to the finished video in the same place (24 Dec, M1).

<a id="auto-4"></a>
## AUTO-4: the AI side, for tokens and reliability (L). Four pieces built, talk before more

George, 23 Dec: "We need to discuss it. We need to do it right." After the talk on 24 Dec he had four pieces built:
[the short graphics guide, retakes listed once, chapters on cut words and the list of parts](architecture.md#auto-4-built). Nothing else here is
built before he picks it.

**Decided, 24 Dec:** the app places things without asking first: everything from one call is one undo step, and
the answer is a short list of what it placed and where. Exports and uploads still wait for George's go.

**Measured 24 Dec, for the talk:** [one page](auto-4-talk.md) with the costliest and weakest parts, a proposal for each and what George
decides. Codex has no numbers yet.

**The line:** a rule with a number or a fixed order is code. The agent says what a moment means.
First candidates to move into the app:

1. <a id="auto-4-parts"></a>**The list of the video's parts, for missions and steps.** The call is [built](architecture.md#auto-4-built), with GTA 6
   myths as the only kind that gets anything. **Talk:** what a mission in story gameplay and a step in a tutorial get (a step: perhaps only a
   chapter and a small title). Until then the app says that the preset gives them nothing.
2. ~~The template names its own sound and level~~ [built 26 Dec](architecture.md#auto-4-sounds).
3. ~~Limits are kept by the app~~ [built 26 Dec](architecture.md#auto-4-limits), George's pick.
4. ~~`check` offers one batch of fixes for stretches where nothing changes~~ [built 27 Dec](architecture.md#auto-4-still).
5. ~~Key-line captions take their emphasis from the myths, and never split after a "not"~~ [built 27 Dec](architecture.md#auto-4-key-lines).
6. ~~Music in one call with the mood: level, place, stop on a fail, bring back~~ [built 27 Dec](architecture.md#auto-4-score).
7. ~~From a note's circle, an arrow is placed where the thing holds still~~ [built 27 Dec](architecture.md#auto-4-arrow) (<a id="fx-7"></a>the rest of FX-7).
8. ~~The app knows what a cut made stale, and says so or redoes it~~ [built 27 Dec](architecture.md#auto-4-stale).
9. ~~The closing summary is written by the app from its own history~~ [built 27 Dec](architecture.md#auto-4-summary).
10. ~~Freeze frames in the hype pass become a preset choice, off in GTA 6~~ [built 26 Dec](architecture.md#auto-4-limits).
11. ~~The last pass shows the edit~~ [built 26 Dec](architecture.md#auto-4-storyboard): `check` ends with the storyboard.

Stays with the agent: what is a myth and its verdict, what is funny, which graphic fits an idea,
George's notes, looking at the frames. After the talk: one piece per PR, each deleting the text it
replaces, each also usable by hand. Done when a rerun takes fewer calls and tokens for an edit George
likes at least as much, with a test for each rule moved.

<a id="style-copying"></a>
## Styles

- <a id="org-2"></a>**ORG-2, clear up presets and styles (S, needs the PC).** Asked by George, 24 Dec: too many, with duplicates.
  - **His saved presets are older copies of built-in ones** (compared 24 Dec). `My gta 6` is GTA 6 with 3 graphics a minute
    instead of 10, no `sounds` and an older method. `My tutorial` is Tutorial with an older method. `Story Gameplay` stands in
    for Gaming but follows Tutorial's method; it alone has captions on, at 6.5%. Back them up, then remove them, once George
    says yes to each. His GTA 6 project uses `My gta 6`: move it, and any other project on a removed preset, to the built-in one,
    with the edit unchanged.
  - **Faceless long and Faceless short** leave the normal preset lists (the preset menu, Settings, what the agent is offered) and
    show only on the Faceless screen; they move into the faceless tab when that is made.
  - **His saved styles:** `My gta 6 3` has the same settings as `My gta 6 2`, which the GTA 6 project uses; `My gta 6` and
    `My app` / `My app 2` differ. Go through all of them with George, with pictures: keep, rename or remove.
  - **Done 26 Dec (branch `claude/project-thread-68bufb`), the parts that need no answer from George:** numbered copies
    came from the Style panel: the first change to a built-in made "My gta 6 2", the panel snapped back to the built-in
    while that saved, and the next change made "My gta 6 3" with the same settings. Later changes now go into the first
    copy, and an agent's copy of a built-in that matches one of the user's styles is that style. A copy of a built-in
    keeps the built-in as it was (`builtin.json`); the preset's page says what the built-in changed since and takes it
    as a new version (parts the user also changed only one by one). Removed presets and styles are set aside
    (`.removed/`, last 50) and come back from "Removed presets" / "Removed styles" with their versions and old names.
    George's existing copies predate `builtin.json`, so they show nothing newer.
  - **Left, on the PC with George:** back up and remove his old copies and move the GTA 6 project; go through his
    styles with pictures; the faceless presets' place.
  - Done when the lists show Tutorial, Gaming, GTA 6, Shorts, Clips and only the presets and styles George chose to keep.

<a id="res"></a>
### What video research still misses

- <a id="res-2"></a>**RES-2, what the "edit like this video" run left (S).** [Run 24 Dec](architecture.md#res-2-run); the test edit itself is
  closed, George needs no more of these. Snap zooms for game videos and saying each step are [built](architecture.md#res-2-left-built)
  (26 Dec). Left: a new look can't be tried on one project without saving a style. Worth having?

RES-11 is in [Later](#later). RES-12, the one that hurt in that run, is [built](architecture.md#res-12) (27 Dec).

## Agent quality

- <a id="eval-1"></a>**EVAL-1, what is left of the test edits (S).** Run 24 Dec on copies, Opus 5.6 on George's Claude plan (about 20% of a
  5-hour window; Claude Code's estimate $0.39 to $0.86 a run, not money), then stopped by him. The tutorial (8 Dec, 17:32 to 11:08) was finished in the
  chat, the GTA edit (10 Dec, 13:12 to 3:50) and the short (83 s of the 8 Dec recording, 43 s) by the headless runner. The test projects were
  deleted on 25 Dec with the other copies (George). **From now on test edits are done in the chat**; the runner only when he asks, and never on
  paid API calls without his go.
  - Found: drawing a 5 s graphic took about 2 minutes with tests running beside it.
  - Still to see: <a id="kit-9"></a>KIT-9 (the look is asked once), <a id="kit-12"></a>KIT-12 (an agent shows the picture board
    before adding: neither the GTA edit nor the short did, both were automatic), <a id="note-1"></a>NOTE-1 (two notes, one with a circle, solved in one run) and
    <a id="cost-3"></a>COST-3 (the cheaper reviewer on the English cases).
- <a id="hear-1"></a>**HEAR-1, listen to the edit without the transcript (S-M). Talk first: the model.** A model that hears writes down every word
  of the finished speech, and the app compares it with the kept words. Broken-off words and repeats the
  transcript hides become findings. The model is never told what to look for; the price is shown first.
  Done when a planted false start is found and a clean edit gives nothing, in English and Greek. Both languages are
  required (George, 24 Dec), and the model is chosen with him: a small test first (planted false starts, repeats and
  cut-off words, plus clean speech, both languages), then a table of hits, false alarms and cost. George picked what to
  test: `openai/gpt-6.3-astra`, `google/gemini-4-neon`, `google/gemini-4-carbon` and `google/gemini-4-hydrogen`, on 10-second
  clips, at most $0.50 in total. Not run yet: he said "not now". Material on his PC: the 8 Dec (English) and 10 Dec
  (Greek) recordings.
- <a id="agt-8"></a>**AGT-8, a second pair of eyes (S). After AUTO-4** (George, 24 Dec), and only for what the app can't prevent itself. When the agent app has subagents, one that did not build the
  graphics checks the boards. All reviews run on one version and are fixed in one pass, leaving alone what
  the user changed. Done when fewer planted faults are missed for at most 15% more cost.

## Gaming

- <a id="exp-2"></a>**EXP-2, export in pieces (M).** [Built](architecture.md#exp-2-built) 27 Dec. Left: George times one minute of the GTA 6
  myths edit on his PC against EXP-1's 70 to 74 s, and says if the join is clean. The cloud has no GPU or hardware encoder, so it can't show the gain. On an 80 s dummy clip
  (27 Dec) it made two halves and the join doubled or skipped no frame.
- <a id="exp-3"></a>**EXP-3, the same edit gives the same frames (S).** [Built](architecture.md#exp-3-built) 26 Dec. Left: two exports of the
  GTA 6 edit on George's PC, compared frame by frame. Two exports of an 80 s dummy clip matched in every frame and the sound (27 Dec).
- <a id="mat-1"></a>**MAT-1, find the person only where it is needed (S).** [Built](architecture.md#mat-1-built) 26 Dec. Left: George
  exports the GTA 6 edit with its 1.5 s green background again and says whether "Finding the person in the camera" now takes seconds.
- <a id="hyp-1"></a>**HYP-1, the moment finder's key press rule (S).** [Built](architecture.md#hyp-1-built), and tried on a second gameplay
  video on 25 Dec, which settled how much louder a line has to be. Left: on that video 27 loud game sounds were set aside
  because no key press or reaction goes with them. Whether that is right needs George to look at a few of them.

<a id="fcl"></a>
## Faceless videos

The [pipeline](architecture.md#faceless-productions-and-publishing) is built. One full short was made in the
cloud on 9 Nov. Left:

- **FCL-4, FCL-6, FCL-7, one complete production.** Voice a real script, fill it with graphics and
  pictures, then George listens to the voice, bed and opening and looks at the whole.
- **FCL-9 and FCL-10, to a private upload.** With his go: a long and a short from idea to private upload,
  with corrections, time and cost, and the made-list's answer.
- **FCL-1, grouping stories.** Better grouping and scores, once there are labelled stories or results.
- **FCL-5, more explainer graphics.** A marked screenshot, pass/fail gates, a grid of names; each when a real story
  needs it.

<a id="gen"></a>
### New kinds of faceless video (GEN)

Kinds: documentary, mini-drama, stickman, 3D or blocky game. The base, [genres](architecture.md#gen-1-built),
[characters](architecture.md#gen-2-built) and [shot makers](architecture.md#gen-3-built), is built.
**Waits for George:** one reference video of the first kind.

- <a id="gen-3"></a>**GEN-3, shot makers (L).** `stickman` (drawn, free), `scene3d` (three.js, CC0 models) and `aivideo` (paid, price
  first). One at a time, as its kind comes. Done when each passes the graphics gate in both shapes. `stickman` is
  [built](architecture.md#gen-3-stickman) and passes the gate; its look and pace wait for George's stickman references.
- <a id="gen-4"></a>**GEN-4 (M):** a kind drafted from a reference video, with a pace within 20% of it.
- <a id="gen-5"></a>**GEN-5 (M/L):** the first new kind from start to end. Suggested: stickman, then documentary. A blocky look
  uses our own characters, never a game's. The built-in presets Stickman short and Stickman long are
  [made](architecture.md#gen-5-stickman-presets); a stickman video from start to end waits for George's references.
  Tried in the cloud on 28 Dec with the draft voice: it runs from script to `check`. Noted for the look: a `close up` at 9:16 puts
  the legs under the platform's bars, so `check` warns there (`graphic_under_platform_ui`).

## Aero Studio, thumbnails and publishing

One app for ideas, recording, live, editing, thumbnails and publishing. The plan, steps and the
[Research tab](transition-to-aero-studio.md#trk) are in [Transition to Aero Studio](transition-to-aero-studio.md).
George's go came on 25 December: first the menu, then recording in the app.

- <a id="aero-studio"></a>**STU-5, the rest of recording in the app (S-M).** The side bar, Home, the Record page and recording from it
  on Windows are [built](architecture.md#stu-5-built). Since 27 Dec the recorder is part of AeroEdits ([REC-1](architecture.md#rec-1-built),
  George: "aero recorder natively integrated"): one program and one installer, recording still in a process of its own, a live preview
  and sound meters on the page, and AeroShoot's NVIDIA gameplay recording as a Gaming switch. AeroShoot 0.2.0 is no longer needed. Left:
  - George's real recordings, below. Nothing was recorded for real yet, so frames, sound, the preview and the game's speed are unproven,
    and the recorder has never run on Windows (it compiles for Windows; its tests pass on Linux).
  - The NVIDIA gameplay recording with a real NVIDIA app, from start to finish.
  - Which program is in front (`windows.jsonl`, for the window crop and Home's search) is [written on Windows](architecture.md#window-telemetry-writer)
    since 30 Dec, never yet on a real recording; not on the Mac.
  - The Mac: the page opens AeroShoot there, and can't drive it. The recorder's Swift capture bridge is in `src-tauri/recorder/native/macos/`.
  - AeroShoot's own repository and the old `claude/aeroshoot-in-repo` branch (26 Dec, the same code copied whole) are no longer needed once
    George has tried a recording.

- <a id="pub-3"></a>**PUB-3, the thumbnail studio.** [Built](architecture.md#pub-3-built) 26 Dec and tried on the real key: one
  "Improve" and one picture with two subjects and a style, 4.5 cents, each `@` number on its own picture. Left:
  - Refine, Grab, Gallery, the layout sketch and character sheets (26 Dec, his ask): built, tested and screenshotted (27 Dec). Not done, on the real
    key and with his go (16 cents): refine one gallery thumbnail and draw one from a sketch, one character sheet and one thumbnail with that sheet as
    its subject: look at whether the five views match.
  - A channel's link in Grab (26 Dec, built): try it on a channel he copies from, and say whether its latest 15 videos are enough or the most watched are wanted.
  - Done when an empty page gives a thumbnail in under 2 minutes. A style gets example thumbnails once he has ones he likes.
  - The GTA 6 project still holds his photo as its thumbnail: replace it before an upload.
- <a id="pub-2"></a>**PUB-2, uploads.** The first private upload worked on 23 Dec. Left: a scheduled one, and a retry and
  status check on a real upload. Only on George's go.

<a id="mac"></a>
## Mac

[Built and measured](architecture.md#mac).

- <a id="mac-20"></a>**MAC-20, AeroShoot leaves its temporary files (S, in AeroShoot).** The 24 Dec recording keeps a second copy of the
  screen and the camera (`000001.mp4.tmp.sb-…`) and two empty ones, so it takes twice the room. The recorder in the app
  [removes them](architecture.md#mac-20-built) since 27 Dec, but on the Mac the Record page still opens the installed AeroShoot,
  so this is left until the recorder runs on the Mac (or AeroShoot gets the same fix).
- Not measured: two displays, changing headphones, 10 minutes of playback in sync, an hour-long edit, the
  models' speed (words, faces, cut-out, local review).
- George has a branch on another computer that is not on GitHub and may touch the same files.

<a id="small-leftovers"></a>
## Small leftovers

- Memory: no big leak in two hours of heavy use (24 Dec), but the app's average rose about 27 MB an hour, give or take 30. A longer
  run would tell whether that slow creep is real.
- White captions over a white page look hollow in the App style: only their thin outline shows (looked at in every built-in
  style, 25 Dec; Afterglow has a soft shadow there now, Workbench a white box, GTA 6 its thick outline). Giving App the same shadow is
  one setting (`softShade`), but it changes the look of George's own style, so he says.

- Posting still uses Zernio's API v1 (the media upload, the post, and the retention read of VIEW-1). v1 is supported until 7 March 2027
  and Zernio says it keeps working after, without fixes. Accounts, reading a post, finding a lost post and the English title are on
  v2 since 29 Dec ([architecture](architecture.md#zernio-v2)). Left: the post (`POST /v2/posts` answers 202 with a job, and wants
  `platformOptions` for `platformSpecificData`) and the upload (`/v2/media/uploads` and `complete`). Do them with George's next real
  upload, since only a real one shows they work. VIEW-1's retention in v2 (`GET /v2/metrics/insights?groupBy=retention`) gives no title
  or length, and none of his videos has a curve yet to compare. Zernio's [route map](https://docs.zernio.com/resources/migrations/v1-to-v2).

## Later

- Matching a second camera's colour ([built](architecture.md#grd-1-built)) was never tried on a real one: look when George has one.
- <a id="cut-1"></a>**CUT-1, the AI makes the cuts knowing everything (size open). Talk first.** Moved here by George, 24 Dec: "We need a way for
  the AI to do the cuts given the video/audio/transcript/topic. So it's aware of everything." So a cut is decided from the
  picture, the sound, the words and what the video is about together, not from one rule about silences.
  - **Why:** "Sound can denote that something will be shown later" (George, 24 Dec): the microphone is quiet while something is
    shown. GAM-2 guessed from the mouse and the game's volume ("trash", removed). Claude's smaller idea, keeping a gap when the
    line before it announces something, is not built on its own.
  - **Counted 24 Dec** (by Claude, reading the line before each gap of 4 s or more): the GTA recording has 41 such gaps, 8 of them
    announced ("Δείτε εδώ", "για να δούμε", "σας άφησα να το δείτε"), 75 s in all. The tight cut removed all 8 whole. The tutorial
    has 8 long gaps, none announced. A good test for whatever is built.
  - **For the talk:** which model sees and hears, whether the user's agent or the app asks it, and the price for each video.
    An in-app AI pass with sound and video (GAM-6) was dropped on 24 Dec, so George says if this brings it back.
- <a id="mac-16"></a>**MAC-16, the rest (S, in AeroShoot).** A "Same as my screen" shape (George wants 16:10). The pointer itself is
  [checked](architecture.md#mac-16-built).
- <a id="eval-3"></a>**EVAL-3:** the test edit driven by a free local model on George's RTX 3060, with a list of what trips it (S-M).
- <a id="gen-6"></a>**GEN-6:** AI shots on the user's own footage: light, background, a second angle. Price and one sample first.
  Waits for George (L).
- <a id="kit-8"></a>**KIT-8:** a folder of HTML graphics turned into parts. [Built](architecture.md#kit-8), never run on
  real graphics. Moved here by George, 24 Dec: do it when he has a folder worth bringing in (S).
- What video research still misses, all built and working but for these gaps (moved here 24 Dec):
  - <a id="res-11"></a>**RES-11:** graphics that keep moving (a wobbling sticker, a clip in a box). Fewer false finds was
    [started](architecture.md#res-11) 27 Dec (flat sky over a cut no longer counts); walls and lit strips still pass, and the
    rules tried for them lost real caption words. Two readers for moving graphics were [tried](architecture.md#res-11) the
    same day and not kept: both found far more shelves and walls than graphics. Needs a new signal, such as tracking a
    part's own motion (M).
- <a id="agt-7b"></a>**AGT-7, part 2:** two [versions](architecture.md#agt-7) side by side, in step, on the same moment of the recording even when their
  lengths differ, without slowing the preview (needs the PC) (M).
- <a id="lay-6"></a>**LAY-6, remove the background properly (M, needs the PC). Research speed first.** Today's cut-out keeps the chair, smudges the
  room and leaves a bright line round the hair. Until this is done, blur, remove and Presenter stay out of
  George's videos.
  - George, 24 Dec, on the comparison clips: "it's ok, but it's very slow". Moved here with everything that depends on
    it. First find something much faster at this quality: models made for video, smaller pictures or fewer frames with
    the matte carried between them, other runtimes on his card. Then show him clips and times before building.
  - Tested 23 Dec on his recording: **BiRefNet lite** (MIT) is best, at about 0.4 s a picture on his RTX
    3060, so about 1.5 h for 20 minutes of camera. Without an NVIDIA card today's model stays, with a better
    edge and blur. MODNet is out.
  - Only **SAM 2.1 tiny** (Apache-2.0) took the chair off, from a few clicks on the first picture. In
    the app: "Click what should go", once per recording.
  - Settings that worked: 1024×1024 stretched, ImageNet normalisation, sigmoid; no blending with the last
    matte; keep every large piece and fill small holes; take the room's colour out of the edge; blur the
    room with him left out. Do the kept parts of the video only; an export must wait longer than 20 min.
  - Still to do: SAM as ONNX and its speed on the card; a long recording; leaving the picture and
    coming back. Comparison clips: `output/background-removal/` on George's PC.
  - Done when the chair and clutter are gone with a clean edge on the 8 Dec recording at 5, 15, 30 and 45 s and
    the GTA 6 edit at 0:13.6, preview and export alike.
  - Waiting for it: <a id="lay-4"></a>LAY-4 (Presenter), <a id="lay-5"></a>LAY-5 (graphics behind him), <a id="fx-1"></a>FX-1 (changed room).
- <a id="snd-11"></a>**SND-11, sound effects you feel but don't notice (S).** Three families (moves, landings, build-ups)
  and a keep list of 10 to 15 sounds per style, picked by ear, at least 12 dB under speech. Only when asked.
- <a id="kit-11"></a>**KIT-11, more 3D graphics (M/L).** Four to six more (a hero object, orbiting cards, floating
  icons, an isometric diagram, a globe) in the style's materials, with free CC0 models. Jack Roberts'
  look is the reference. Talk it through with George, after he has judged GFX-9.
- <a id="loop-1"></a>**LOOP-1:** learn from corrections across projects, and suggest preset and style changes.
  [Built](architecture.md#loop-1) 27 Dec: Settings › Suggestions, accept or skip each. Left: George tries it on his
  own videos (do the suggestions make sense?).
- <a id="dep-2"></a>**DEP-2:** the next [dependency review](architecture.md#dependency-review) is February 2027, or sooner for a security notice.
- <a id="dep-4"></a>**DEP-4:** `ort` 2.0 and parakeet-rs 0.4 when `ort` leaves release candidates (S-M).

George's checks on faceless videos wait too ("leave faceless for the future", 24 Dec):

- <a id="fcl-11"></a>**FCL-11, a slow 3D push.** Ask for a Picture graphic with a depth push. **Inspector** → **Clip** → "Camera push" sets it. A
  camera move, or a warp? Any tearing at edges?
- <a id="fcl-12"></a>**FCL-12, the free draft voice.** A production with a reviewed script → **Voice** → "Free draft". Good only for timing,
  or good enough to publish?

<a id="unscheduled-capabilities"></a>
**Only when a real job needs it:** resuming a stopped analysis; time and the agent's tokens in the spend
report; other review timelines; narration fixes; relinking media and bins; copying between projects;
exporting a chosen range as a reference; reduced motion; versioned safe zones; music-beat boards and cuts
on the beat. What stays out is in [Product](product.md#out-of-scope).

<a id="mem-3"></a>
## MEM-3: more B-roll, from several free sources (M-L). Steps 1 to 3 built

Moved to the end by George, 24 Dec. The way of choosing clips is [built](architecture.md#mem-3-built), and so is
Pexels ([FTG-6](architecture.md#ftg-6)), never run with a real key: George could not get one on 24 Dec.

1. **The sources.** Built 27 Dec ([how](architecture.md#mem-3-sources)): **Pixabay** (free key with an account, no credit,
   Greek too, answers kept 24 hours) and **NASA** (no key; space only; credit NASA; files others own are left out) beside
   Pexels. Not taken: Wikimedia Commons (a licence per file, search "too busy"), Coverr (its free key needs a visible
   link in the app), Mixkit (no way in for apps).
2. **Connect them.** Built 27 Dec: Pixabay's key in **Settings** → **Accounts** under Pexels, with the link to get it;
   NASA needs none. A site with no key, or down, is named in the answer; the others still answer.
3. **One good search.** Built 27 Dec: one question goes to every connected site and gives one numbered board: best fit
   first, the same clip only once, with site, length, shape and size. Nothing downloads before George accepts; licence
   and source are kept with each file. Checked live on NASA only: no Pexels or Pixabay key in the cloud.
4. **Better reaction clips.** Sharper, modern and funny at a glance, in place of the weakest of the first 25.
   Each licence checked, and shown to George on a board before they go in.
5. **Proof.** On a copy of the GTA 6 edit (George's PC): at least 10 clips that fit, none twice, and George
   likes them.

Needs George: a free Pixabay key (pixabay.com/api/docs, after making an account) in Settings → Accounts, his picks
from the board, and a look at the edit.

<a id="mem-1"></a>
## MEM-1: George's own reactions (S)

Moved to the end by George, 24 Dec. It was "clips people know". Famous film and TV clips are out: the owner can
take the video's ad money or have it removed, and viral home videos often belong to a licensing company. The app
never includes them. His own face is free, has no claim, and becomes something his viewers know the channel by.

1. **A list to film**, written by the agent: 10 to 20 reactions of 1 to 2 seconds (shock, laugh, facepalm, "no
   way", disappointed, slow nod), each with when it is used.
2. **George films them once**, in one recording, with a short pause between them.
3. **The agent cuts and tags them** and adds them in **Media** → **Memes & B-roll**, where his own clips already come
   first ([built](architecture.md#mem-1-built)). His own game moments go in the same way.
4. **George checks** them on a board, then in one edit.

No new app code is expected.

The 25 built-in clips are out (George, 26 Dec: "trash"). Until a new set is made the library
holds only his own, and the agent proposes no reaction clips while it is empty.

<a id="georges-checks"></a>
## Checks waiting on George

Built and tested; each needs his eyes, ears or PC, on one new installer. They block nothing. New checks go here
with their click path. "Ask your agent" means Claude Code or Codex with the app open.

What he still judges is with its item: [GFX-13](#gfx-13).

- **Where real viewers left (VIEW-1).** Needs a posted video with a few hundred views (YouTube gives no curve before;
  on 28 Dec every video on the Zernio channel still had none) and, in the Zernio dashboard, YouTube allowed to read analytics
  (it already is for the channel connected now). Open its project › **Export** › **Where real viewers left** › **Read from
  YouTube** (or paste the link if it went up by hand). Are the red marks on the timeline where you'd expect people to leave,
  and do the AI's amber guesses from `check` `retention` line up? Left: shorts read the same way on the Shorts timeline.
- **The written guide (GUIDE-1).** Open a tutorial › **Export** › Also save › **Written guide**, then open
  `index.html` in the new "guide" folder beside the project. Is each step at a real click, do the words read as an
  instruction, and does the yellow ring sit on what you clicked? Paste `pinned comment.txt` under the video to try its links.
- **Search every recording (FIND-1).** Side bar › **Home**, type something you remember saying, then a program you used
  ("settings", "chrome"). Does each line open the right video at the right moment, and are the program names the ones you know?
  Programs are only in recordings made in the app from 30 Dec on: record a minute on your big screen switching between two
  programs, then search for one. Does the edit also crop to the window you work in, and glide when you switch?
- **The 10-second check (TRY-1).** Side bar › **Record** › **10-second check**, and talk for the 10 seconds. Does it say
  your voice is at a good level and the room is quiet, and that your face is in the picture? Then try it wrong once: mic level
  down to -20 dB in More settings, a fan on, or the camera tilted up. Does it name each, and does the fix make sense?
- **Recording from the app (STU-5, REC-1).** Needs the next installer, nothing else. Side bar › **Record**: do you see your screen with
  the camera in its corner, and do the two meters move when you talk and when the computer plays something? **Hide** turns the
  camera's light off. Then **Tutorial**, pick the screen, camera and
  microphone › **Start recording**, talk for a minute › **End recording** › **Make a video**. Are picture, camera and sound
  there and in step? Then with **Gaming** and a video open: leave the page open, go to the game, **Page Up**, play for ten
  minutes, **Page Down**. Is it as smooth as with AeroShoot alone? Last: start one, close AeroEdits, and end it with
  **Page Down**. Is the whole recording under **Your recordings**? With the NVIDIA app: Gaming › More settings › **The NVIDIA app
  records the game**, record a minute of a game. Does the game's video come in after **Page Down**, in step with the camera?
- **A names list per channel (NAM-1).** Needs the next installer. Settings › **Channels** › **The Aero** › **Names, spelled your
  way**: add Jason, Lucia, Vice City, Λος Σάντος › **Save**. Transcribe a GTA 6 video: are the names spelled your way in the
  captions? Fix a misheard name in a caption: does the channel page ask "Add it?" Is a name it asks about ever not a name?
  ([what it does](architecture.md#nam-1-built))
- **English for the Greek videos (SUB-1).** Needs the next installer. Open a Greek video › **Publish** › **English version** ›
  **Make English subtitles**. Do the English lines read like you would say it, and are names spelled your way? Then upload it
  **private**. In YouTube Studio › Subtitles, are there a Greek and an English track, and in step? After a minute press Refresh
  on the upload: with YouTube set to English, does the video show the English title? ([what it does](architecture.md#sub-1-built))
- **Clips from a stream (STU-11).** Side bar › **Live** › **Plan a stream**, give it a title and a time, change the run list ›
  **Save the plan**. After a real stream of an hour or two: **Use this recording** (or paste its YouTube link › **Download it**)
  › **Find the best moments** › **See the clips**. Would you post most of them? Is any good moment missing?
- <a id="lay-8"></a>**Shots that move and pick themselves (LAY-8).** Needs the next installer. Open the GTA 6 myths edit ›
  **Layouts** › turn on **Full-face shots move**. Is the slow zoom right, or too much? The top of the hair goes out of the
  frame at its closest (5:16, 20:32). Then, on a copy or a new video with the GTA 6 preset, ask your agent to pick the camera shots:
  are they the ones you would choose? Built on `claude/sound-tags` ([what it does](architecture.md#lay-8-built)).
- **Captions on key lines only, from the start (26 Dec).** Needs the next installer. Start a video with the GTA 6 preset:
  your agent shows you the lines it would keep before any caption appears. On `claude/sound-tags`.
- **The timeline's caption track (26 Dec).** Needs the next installer. With **Key lines only** on, are the captions the
  video leaves out faint, and does the track's name say how many show? On `claude/sound-tags`. Fixed 27 Dec: the lines where a
  myth is said or answered showed in the video but the track counted them as not shown.
- **The video is made as it was recorded (26 Dec, [FPS-1](architecture.md#fps-1-built)).** Needs the next installer. Make a new
  project from a recording: does a bar at the top say what you recorded at, and does Confirm make it go away? A 24 fps
  dummy recording made a 720p, 24 fps video (27 Dec).
- **Music at one level (26 Dec).** Needs the next installer. In a new GTA 6 video, does the music stay at the same low level when
  you stop talking? 24 dB under the voice. On `claude/sound-tags`. Measured on a dummy clip (27 Dec): the music's level held
  within 1.4 dB between its fades, with no rise between sentences. Changing mood leaves about 2 s with no music (the first
  song ends on a bar and fades).
- **Graphics for the export leave the list when done (26 Dec).** Needs the next installer. The list of background work
  could keep "Drawing graphic 1 of 1 for the export, 0%" after every graphic was drawn. Does the line go away by itself
  now? On `claude/sound-tags`.
- **A reference video's sound, split (27 Dec, [RES-7](architecture.md#res-7), [RES-12](architecture.md#res-12)).** Needs the
  next installer. Ask your agent to read the sound of a gaming video you studied, with `split` (a one-time download of
  447 MB, read again even if you have the old effects model). Are the new songs where you hear one start, and are the
  sounds it calls the edit's the ones the editor added?
- **Home (STU-2).** Start the app. Is each video at the right stage, and does its button lead where you expect? Open one,
  click the house in the side bar, then the scissors: is the edit exactly as you left it?
  [Where each old button went](transition-to-aero-studio.md#where-it-went).
- <a id="gam-1"></a>**Clips from gameplay (GAM-1).** Everything found on the two clips of three myths is
  [built](architecture.md#gam-1-built). Ask your agent for a new clip of three myths from the GTA 6 edit. Are they numbered 1, 2, 3,
  is what he talks about in the picture, and is there no black moment?
