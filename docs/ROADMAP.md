# Roadmap

Only work that is left. What is built is in [Architecture](architecture.md), what the app is for in
[Product](product.md), decisions in [Handoff](HANDOFF.md). When an item is done, describe it in
Architecture and delete it here. Work IDs never change.

Sizes: S is about two days, M a week, L more than a week. The longer specs this page had until
23 December: `git show 7cc6d76:docs/ROADMAP.md`.

## The order (George, 23 Dec)

Gone through item by item with George on 24 December.

Take the first block that is not done. **Talk** means: talk with George before building.

| Block | Items |
|---|---|
| 1. Two small fixes | [MAC-16](#mac-16), then [MAC-18](#mac-18) |
| 2. A graphic plays the moment it is added (needs the PC) | [GFX-13](#gfx-13) |
| 3. Reliable agent, fewer tokens | In order: [Greek text in every graphic](#gta-2-greek), [GAM-2](#gam-2), [EVAL-2](#eval-2) with [COST-6](#cost-6), [EVAL-1](#eval-1), [EVAL-4](#eval-4), then **talk**, then [AUTO-4](#auto-4) |
| 4. Styles, and copying them from videos | [KIT-14](#kit-14) part 1, [STY-2](#sty-2), KIT-14 part 2, [RES-3 and RES-2](#res) |
| 5. Agent quality | [HEAR-1](#hear-1) (**talk**: the model), [AGT-8](#agt-8), [AGT-7](#agt-7) |
| 6. Gaming | [GTA-2](#gta-2): George watches EVAL-1's GTA edit |
| 7. Editing extras | [SYNC-1](#sync-1), [GRD-1](#grd-1) |
| 8. Aero Studio: recorder link, home, the two channels, the name | [STU-4](transition-to-aero-studio.md#stu-4), [STU-2](transition-to-aero-studio.md#stu-2), [STU-9](transition-to-aero-studio.md#stu-9), [STU-8](transition-to-aero-studio.md#stu-8) |
| 9. Aero Studio: TikTok and Instagram | [STU-10](transition-to-aero-studio.md#stu-10) |
| 10. Thumbnails and Publish pages. **Talk** | [PUB-3](#pub-3), [STU-3](transition-to-aero-studio.md#stu-3) |
| 11. Ideas and research | [TRK-1 to TRK-7](transition-to-aero-studio.md#trk), [STU-6](transition-to-aero-studio.md#stu-6), [STU-7](transition-to-aero-studio.md#stu-7) |
| 12. More B-roll and George's own reactions | [MEM-3](#mem-3), [MEM-1](#mem-1) |

**Later**, not in the order (George, 24 Dec): faceless videos ([FCL](#fcl), [GEN](#gen)), live streaming and the recorder inside the
app ([STU-11](transition-to-aero-studio.md#stu-11), [STU-5](transition-to-aero-studio.md#stu-5), [STU-12](transition-to-aero-studio.md#stu-12)), and everything under [Later](#later).

Any time, outside the order: [Mac bugs](#mac), [small leftovers](#small-leftovers).
What George has to try: [Checks waiting on George](#checks-waiting-on-george).

<a id="gta6-findings"></a>
## Graphics that play at once

- <a id="gfx-13"></a>**GFX-13, a graphic plays the moment it is added (M, needs the PC).** Approach agreed with George, 24 Dec.
  Today a hidden browser captures every frame at export size: an 8 s graphic at 60 fps is 480 frames, 30 to 40 s
  on his RTX 3060, and one changed word draws it all again. The one being waited for already goes first
  ([UI-26](architecture.md#ui-26-built)). Aim: something moves within a second.
  - **The approach:** the graphic is a web page, and the preview already sits under a transparent web view. So play
    the page itself over the preview at once, draw the real video in the background as today, and swap it in when
    ready. Storyboards, `frame_render` and exports never use the live page.
  - **Step 1, measure (S):** where the time goes (browser start, frames, packing) for a small overlay, a full card
    and a 3D graphic, at 1080p60.
  - **Step 2, a trial on one graphic:** the page gets the same variables, look, motion, fonts and entrance as a
    render (`stage_render`), so both look alike. It is placed on the clip's box in the preview, takes no clicks, and
    its paused timeline is set to the preview's clock on play, pause, scrub and speed change. Go on only if it
    plays smoothly without slowing the preview.
  - **Step 3, the rest:** a changed word or colour shows at once in the live page. Only graphics near the playhead
    are loaded, and each is closed after the swap. The swap waits for a pause or the clip's end if it would show.
  - **The fallback, a quick version:** smaller and at fewer frames a second, for what the live page can't do: a
    graphic under the camera, captions or another clip, one with an effect or blend on it, and 3D that stutters.
    The app decides which one is used. Never exported.
  - **Safety:** the page runs in a sandboxed frame with no access to the app's commands or the network, since an
    agent can write any code in it.
  - **Not chosen:** ready-made videos for built-in overlays (no help once text, colour or length changes) and
    only keeping a browser open (saves the start, not the frames).
  - **Done when** a new or changed graphic moves within a second on his PC, the live page and the final video
    match in frames at three moments in 16:9 and 9:16, the preview keeps its speed, an export is unchanged, and
    George finds the movement and the swap good. Then the same on the Mac.

<a id="auto-4"></a>
## AUTO-4: the AI side, for tokens and reliability (L). Talk first

George, 23 Dec: "We need to discuss it. We need to do it right." Nothing is built before the talk.

**Decided, 24 Dec:** the app places things without asking first: everything from one call is one undo step, and
the answer is a short list of what it placed and where. Exports and uploads still wait for George's go.

**Suggested by Claude, 24 Dec:** measure together with [EVAL-1](#eval-1), so one set of paid runs serves both, plus
one GTA edit (George's PC), which has no numbers yet. Start with 1, 3 and 8 below, unless the numbers say otherwise.

**Before the talk, read and measure only:** the agent's texts, the tool calls and answers, the app's own
AI calls, how much is looked at, what agents forgot or got wrong, and each client (Claude Code,
Codex). For each part: its cost, how often it fails, and whether it should be code, a small checked AI
call, or the agent's judgement. Numbers come from recorded runs, or are marked missing.

**For the talk, one page:** the costliest and weakest parts, a proposal for each, and what George
decides: which quality is not traded, the order, and the proof.

**The line:** a rule with a number or a fixed order is code. The agent says what a moment means.
First candidates to move into the app:

1. One call with the list of myths places every swoosh, card, build-up, verdict, sound and chapter.
2. The template names its own sound and level.
3. Limits are kept by the app: a sticker every 10 s, 4 to 6 zooms and 1 to 2 memes a minute.
4. `check` offers one batch of fixes for stretches where nothing changes.
5. Key-line captions take their emphasis from the myths, and never split after a "not".
6. Music in one call with the mood: level, place, stop on a fail, bring back.
7. <a id="fx-7"></a>From a note's circle, an arrow is placed where the thing holds still (the rest of FX-7).
8. The app knows what a cut made stale, and says so or redoes it.
9. The closing summary is written by the app from its own history.
10. Freeze frames in the hype pass become a preset choice, off in GTA 6.
11. <a id="gfx-11"></a>**GFX-11, code places for graphic elements (S).** When a tool reads or checks a graphic, name the file
    and line of each element, at most eight lines, so a small model can change it in one edit. Moved here by George,
    24 Dec; dropped if EVAL-1 shows little is spent on reading graphics.

Stays with the agent: what is a myth and its verdict, what is funny, which graphic fits an idea,
George's notes, looking at the frames. After the talk: one piece per PR, each deleting the text it
replaces, each also usable by hand. Done when a rerun takes fewer calls and tokens for an edit George
likes at least as much, with a test for each rule moved.

<a id="style-copying"></a>
## Styles

- <a id="sty-2"></a><a id="kit-5"></a>**STY-2 / KIT-5, two new styles for long explainers (M).** Workbench (light) and
  Afterglow (dark), picked by George on 23 Dec: [what each holds](style-references.md#suggested-styles-our-own-blends).
  Gaming needs no new style. Steps: palette, type, motion and `design.md`; one sample on a real take
  with the face, captions and sound; George's yes; then the rest, at most four graphics of its own.
  Decided 24 Dec: Afterglow first (KIT-14 needs it), then Workbench; the sample can use any project (a copy).
  Suggested by Claude: still pictures for George's yes before the sample, and the app works out Workbench's filled
  parts and Afterglow's glow from the chapters, so a cut or a move never breaks them.
  <a id="kit-10"></a>This is also the first full run of copying a style ([KIT-10](architecture.md#kit-10)).
- <a id="kit-14"></a>**KIT-14, fewer styles and graphics to look through (M).** Decided by George, 23 Dec. No
  graphics are joined. The news graphics, `rank` and `arrow` move to the teaching group; `blank`
  leaves his list; the nine overlays stay. The Graphics page opens on what the preset uses, with the rest
  behind "All". High energy stops being a style (its captions and sounds go into the preset).
  Broadsheet goes, once both Faceless presets have moved to Afterglow, so after STY-2. Done when there
  are three groups, a faceless video renders without Broadsheet, and every preset finds its graphics.
  <a id="hyp-7"></a><a id="hyp-5"></a>**The High energy preset goes too** (George, 24 Dec; closes HYP-7 and HYP-5): GTA 6 is built on it and has the measured
  numbers, so what GTA 6 takes from it moves into GTA 6. Two gaming presets stay: Gaming (calm, any game) and GTA 6
  (fast). A test proves GTA 6 comes out exactly the same.
  George, 24 Dec: "we need to clean a lot more stuff probably", and the how is Claude's call. Claude's choices:
  **part 1, before STY-2:** the groups, the page and High energy, plus a list of everything else that nothing uses
  or that repeats another (graphics, styles, parts, presets, pictures, sounds, settings), each with keep, hide or
  remove and why. George's own files are never touched. **Part 2, after Afterglow:** the Faceless presets
  move, then Broadsheet goes. Its ink pictures stay, if a faceless video rendered in Afterglow looks right with them.

<a id="res"></a>
### What video research still misses

- <a id="res-3"></a>**RES-3 (first):** find jump cuts inside one scene and split-to-full changes, ignore flickering game
  lights, read one-word captions as one word. It found 33 of 43 cuts, plus 7 false ones; the goal is
  within 10% on the same three shorts ([the count](style-references.md#the-hand-count-res-3)) (S-M).
- <a id="res-2"></a>**RES-2 (second):** a run of "edit like this video" on a copy of one of George's projects (M). The video, agreed
  24 Dec: FoltynGaming, "Busting 33 MYTHS In GTA 6!" (`bFFST0lu-jM`, already researched on his PC).

RES-7, RES-10, RES-11 and RES-12 are in [Later](#later): done only if the RES-2 run shows they hurt an edit.

## Agent quality

- <a id="eval-1"></a>**EVAL-1, one paid run on today's app (S-M, needs the PC).** Runs just before AUTO-4 , with the
  [runner](architecture.md#agent-edit-evaluation-eval-1). The October recordings are gone from George's PC, so this is a new
  baseline, not comparable with the old runs. Chosen 24 Dec from `Documents/AeroShootRec`: `Untitled 8 Dec 2026` (the
  tutorial, English, about 2,300 words) and `Untitled 10 Dec 2026` (the GTA edit, Greek, about 1,000 words). The short's
  take: `Untitled 23 Dec 2026` if its speech suits one, else George records 1 to 2 minutes. Copy them first to a folder
  outside `AeroShootRec`, and test on copies. Stop and ask George if the total reaches $3.
  It settles what is built but not proven:
  <a id="kit-6"></a>KIT-6 (at least 80% of a short's graphics come from its style, and the tutorial is no worse),
  <a id="kit-9"></a>KIT-9 (the look is asked once), <a id="kit-12"></a>KIT-12 (graphics are proposed on the picture board),
  <a id="note-1"></a>NOTE-1 (two notes, one with a circle, solved in one run), and
  <a id="cost-3"></a>COST-3 (the cheaper reviewer on the English cases, whose transcripts are on George's PC).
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
- <a id="eval-4"></a>**EVAL-4, a list of past mistakes, tested again (S to start).** Each mistake George reports can become
  an entry with its cause and a check, if he approves it. One command runs the free ones.
  Runs after EVAL-1 and before AUTO-4 (George, 24 Dec), with made-up test media, never his recordings. The first five:
  a graphic over his face; a frozen picture; a question the preset already answers; a stray frame at a layout change;
  the same right or wrong sound each time. Where a fix already has a test, the entry points to it.
- <a id="agt-7"></a>**AGT-7, agent runs as versions (S-M).** Each run shows as V1, V2… with George's own words, the model,
  a one-line summary and what changed. Going back is itself a new version.
  The agent passes George's words on, since the app can't see the chat; without them a version still shows its time
  and changes. Playing two versions side by side is in [Later](#agt-7b) (George, 24 Dec).
- <a id="eval-2"></a>**EVAL-2, headless runs that leave the source alone (S).** Use `--fork-session` and `--permission-mode dontAsk`
  in [run.sh](plans/eval/run.sh). Just before EVAL-1, with COST-6 (24 Dec). The model becomes a setting; the runs use
  Opus 5.6 (`claude-opus-5-6`), the one George edits with, in place of the fixed Sonnet 5.5.
- <a id="cost-6"></a>**COST-6, plan usage of headless runs (S).** Read `rate_limit_event` from the stream and show the share
  of the plan used beside the tokens and dollars.

## Picture and sound

- <a id="sync-1"></a>**SYNC-1, camera and microphone in sync (S-M).** Measure mouth movement against the voice, and offer
  the fix as one undo step when it is over one frame. Done when a 120 ms shift is found within 20 ms.
- <a id="grd-1"></a>**GRD-1, colour (M).** Auto for the camera is [built](architecture.md#grd-1-built). Left: a colour per
  clip, matching one camera to another, and a gentle default look.

## Gaming

- <a id="gta-2"></a>**GTA-2, the GTA 6 preset on another edit (S-M).** Agreed 24 Dec, in two parts.
  - <a id="gta-2-greek"></a>**Greek text, before EVAL-1 (cloud):** real Greek words in every built-in graphic, 16:9 and 9:16; look at the
    pictures for missing accents, wrong letters and text that doesn't fit, and fix them.
  - **Pace and amounts, after EVAL-1:** no run of its own. EVAL-1's GTA edit (10 Dec, a story, not myths) is watched by
    George: too fast, too busy or too empty? Then the numbers are set (about 3 graphics and 12 sounds a minute).
- <a id="gam-2"></a>**GAM-2, game moments on a real recording (S).** Before EVAL-1's GTA edit, which uses these cuts
  (Claude's call, 24 Dec; needs the PC). Checked 24 Dec: keys are recorded in the GTA recordings (75 of 78, 32 of 35 and 40 of
  80 ten-second stretches). Left: tune the shortest action and the sound level on copies of them, and show George
  about ten doubtful moments. He plays in a borderless window, so true fullscreen needs no check. <a id="hyp-1"></a>The same recording tunes the moment finder (HYP-1) and
  <a id="gam-1"></a>checks the gameplay clips (GAM-1).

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

- <a id="gen-2"></a>**GEN-2:** a line's emotion reaches a character's Inworld voice only; the narrator and Eleven voices read it plainly (S).
- <a id="gen-3"></a>**GEN-3, shot makers (L).** `stickman` (drawn, free), `scene3d` (three.js, CC0 models) and `aivideo` (paid, price
  first). One at a time, as its kind comes. Done when each passes the graphics gate in both shapes.
- <a id="gen-4"></a>**GEN-4 (M):** a kind drafted from a reference video, with a pace within 20% of it.
- <a id="gen-5"></a>**GEN-5 (M/L):** the first new kind from start to end. Suggested: stickman, then documentary. A blocky look
  uses our own characters, never a game's.

## Aero Studio, thumbnails and publishing

One app for ideas, recording, live, editing, thumbnails and publishing. The plan, steps and the
[Research tab](transition-to-aero-studio.md#trk) are in [Transition to Aero Studio](transition-to-aero-studio.md).
Building waits for George's word.

- <a id="pub-3"></a>**PUB-3, the thumbnail studio (M-L). Talk first.** George: "simple and fast to use and focuses on the essence".
  In go pictures of who or what is in it, reference thumbnails whose style is copied (never their words or
  faces), and a line of words. Out comes one picture.
  - One library of his pictures and references, searched by topic and channel, filled from a link, file or channel.
  - His photos can be changed with words, saved as a new picture.
  - Subjects, references and the finished thumbnail are clearly apart; choosing a picture never makes it the
    thumbnail; every choice can be undone or removed; the price shows before each drawing.
  - Done when an empty page gives a thumbnail in under 2 minutes. It builds on [PUB-1](architecture.md#pub-1).
    A style gets example thumbnails once he has ones he likes.
  - The GTA 6 project still holds his photo as its thumbnail: replace it before an upload.
- <a id="pub-2"></a>**PUB-2, uploads.** The first private upload worked on 23 Dec. Left: a scheduled one, and a retry and
  status check on a real upload. Only on George's go.

<a id="mac"></a>
## Mac

[Built and measured](architecture.md#mac). The order here: MAC-16 first, since it makes every recording from
George's Mac look wrong.

- <a id="mac-16"></a>**MAC-16, pointer and zooms off to the side (S).** On a screen that is not 16:9, AeroShoot adds black bars but counts
  positions across the screen, and AeroEdits ignores the bars: up to 96 px off at the edges.
  `geometry.jsonl` has the screen's size (`bounds`) and the picture's (`output_width`, `output_height`).
  Fix it here, for old recordings and on Windows too. In AeroShoot: a "Same as my screen" shape (George wants 16:10).
  Done when a 16:10 test passes and, in the 23 Dec recording at 0:12.0, the pointer is on the icon.
- <a id="mac-17"></a>**MAC-17, the default frame cuts the Dock (S).** Show the whole screen, or keep a click in view. See 0:10.5
  of the same recording.
- <a id="mac-18"></a>**MAC-18, cutting by time needs a transcript (S, every platform).** `propose_cuts` with `startUs` and `endUs`
  fails with "Invalid track id for a transcript" when nothing is transcribed. Add a test.
- <a id="mac-15"></a>**MAC-15, the Mac check on GitHub (S).** Add a `parakeet` build and one real graphic.
- <a id="mac-8"></a>**MAC-8, first run of the installed app (S-M).** Not tried yet: opening the `.dmg` from GitHub ("Open Anyway"),
  a key in Settings, connecting Claude Code or Codex, quitting and opening again, keys and menus.
- <a id="mac-13"></a>**MAC-13, real recordings (S).** One made on the Mac with typing (George records it), and one made on Windows.
  <a id="ver-1"></a>With MAC-8 this closes VER-1.
- Not measured: two displays, changing headphones, 10 minutes of playback in sync, an hour-long edit, the
  models' speed (words, faces, cut-out, local review).
- George has a branch on another computer that is not on GitHub and may touch the same files.

<a id="small-leftovers"></a>
## Small leftovers

- <a id="ovl-1"></a>**OVL-1:** outside gaming presets, overlays don't move clear of the camera by themselves
  ([GFX-12](architecture.md#gfx-12-built) does it in gaming).
- <a id="snd-14"></a>**SND-14:** sounds on graphics in shorts and clips; a sound that follows its graphic when that moves.
- Not tested in the app, so not known to be wrong: unsaved changes while closing or switching projects,
  memory over a long session, thumbnails on a very dense timeline, previous/next cut after switching projects.

## Later

- <a id="eval-3"></a>**EVAL-3:** the test edit driven by a free local model on George's RTX 3060, with a list of what trips it (S-M).
- <a id="gen-6"></a>**GEN-6:** AI shots on the user's own footage: light, background, a second angle. Price and one sample first.
  Waits for George (L).
- <a id="res-9"></a>**RES-9:** read an edit made by hand (Premiere, Final Cut or OTIO file) for exact cuts, sound and music levels (S-M).
- <a id="kit-8"></a>**KIT-8:** a folder of HTML graphics turned into parts. [Built](architecture.md#kit-8), never run on
  real graphics. Moved here by George, 24 Dec: do it when he has a folder worth bringing in (S).
- What video research still misses, all built and working but for these gaps (moved here 24 Dec):
  - <a id="res-7"></a>**RES-7:** a new song made as loud as the old one, measured on a split music track (S).
  - <a id="res-10"></a>**RES-10:** whips and zooms named, once a reference uses them (S).
  - <a id="res-11"></a>**RES-11:** graphics that keep moving, and fewer false finds (M).
  - <a id="res-12"></a>**RES-12:** tell the edit's sound effects from the game's when both are loud (M).
- <a id="agt-7b"></a>**AGT-7, part 2:** two versions side by side, in step, on the same moment of the recording even when their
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
- <a id="var-1"></a>**VAR-1, versions of one short (M).** Other hooks and other colours over the same body, only when
  asked. Done when two hooks and two palettes give four shorts, and a change to the body reaches all.
- <a id="web-1"></a>**WEB-1, a website as B-roll (M).** A public page's picture that scrolls, zooms and boxes the part
  being talked about. When George reads it aloud, each line lights up as it is said. No sign-in; the address
  and date are kept. Done when it passes the graphics gate in both shapes, with each highlight within 0.25 s.
- <a id="snd-11"></a>**SND-11, sound effects you feel but don't notice (S).** Three families (moves, landings, build-ups)
  and a keep list of 10 to 15 sounds per style, picked by ear, at least 12 dB under speech. Only when asked.
- <a id="kit-11"></a>**KIT-11, more 3D graphics (M/L).** Four to six more (a hero object, orbiting cards, floating
  icons, an isometric diagram, a globe) in the style's materials, with free CC0 models. Jack Roberts'
  look is the reference. Talk it through with George, after he has judged GFX-9.
- <a id="loop-1"></a>**LOOP-1:** learn from corrections [across projects](architecture.md#loop-1), and suggest style and template
  changes. George accepts each one (L).
- <a id="dep-2"></a>**DEP-2:** the next [dependency review](architecture.md#dependency-review) is February 2027, or sooner for a security notice.
- <a id="dep-4"></a>**DEP-4:** `ort` 2.0 and parakeet-rs 0.4 when `ort` leaves release candidates (S-M).
- <a id="ftg-5"></a>**FTG-5:** import a word transcript made elsewhere, only if trivially small.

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
## MEM-3: more B-roll, from several free sources (M-L)

Moved to the end by George, 24 Dec. The way of choosing clips is [built](architecture.md#mem-3-built), and so is
Pexels ([FTG-6](architecture.md#ftg-6)), never run with a real key: George could not get one on 24 Dec.

1. **Find the sources.** Check online which video libraries have a free API key (or need none), allow use in
   monetised videos and need no credit. For each: the licence and API terms read on its own page, limits, how a
   key is got, and how good the clips are for his lines. Pixabay is the first to look at beside Pexels. George
   sees the short list before anything is built.
2. **Connect them.** Each key goes in **Settings** → **Accounts**, with the steps to get it. One source without a
   key, or down, never stops the others.
3. **One good search.** One question goes to every connected source and gives one numbered board: best fit first,
   the same clip only once, with source, length, shape and size. Nothing downloads before George accepts;
   licence and source are kept with each file.
4. **Better reaction clips.** Sharper, modern and funny at a glance, in place of the weakest of the first 25.
   Each licence checked, and shown to George on a board before they go in.
5. **Proof.** On a copy of the GTA 6 edit (George's PC): at least 10 clips that fit, none twice, and George
   likes them.

Needs George: the free keys, his picks from the board, and a look at the edit.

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

<a id="georges-checks"></a>
## Checks waiting on George

Built and tested; each needs his eyes, ears or PC, on one new installer. They block nothing. New checks go here
with their click path. "Ask your agent" means Claude Code or Codex with the app open.

Nothing waits now.
