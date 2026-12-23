# Roadmap

Only work that is left. What is built is in [Architecture](architecture.md), what the app is for in
[Product](product.md), decisions in [Handoff](HANDOFF.md). When an item is done, describe it in
Architecture and delete it here. Work IDs never change.

Sizes: S is about two days, M a week, L more than a week. The longer specs this page had until
23 December: `git show 7cc6d76:docs/ROADMAP.md`.

## The order (George, 23 Dec)

Take the first block that is not done. **Talk** means: talk with George before building.

| Block | Items |
|---|---|
| 1. B-roll in the GTA videos | [MEM-3](#mem-3) |
| 2. A graphic plays the moment it is added. **Talk** | [GFX-13](#gfx-13) |
| 3. Reliable agent, fewer tokens. **Talk** | [AUTO-4](#auto-4) |
| 4. Copy styles from videos | [STY-2](#sty-2), [KIT-14](#kit-14), [KIT-8](#kit-8), [RES](#res) |
| 5. Agent quality | [EVAL-1](#eval-1), [HEAR-1](#hear-1), [AGT-8](#agt-8), [EVAL-4](#eval-4), [AGT-7](#agt-7), [EVAL-2](#eval-2), [COST-6](#cost-6), [GFX-11](#gfx-11) |
| 6. Better background removal (needs the PC) | [LAY-6](#lay-6) |
| 7. More for gaming | [GTA-2](#gta-2), [HYP-7](#hyp-7), [GAM-2](#gam-2) |
| 8. Editing extras | [SYNC-1](#sync-1), [VAR-1](#var-1), [WEB-1](#web-1), [GRD-1](#grd-1), [SND-11](#snd-11), [KIT-11](#kit-11) |
| 9. Aero Studio: recorder link | [STU-4](transition-to-aero-studio.md#stu-4) |
| 10. Faceless: new kinds and characters | [FCL](#fcl), [GEN](#gen) |
| 11. Later | [EVAL-3](#eval-3), [GEN-6](#gen-6), [RES-9](#res-9), [LOOP-1](#loop-1) |
| 12. Aero Studio: home and the two channels | [STU-2](transition-to-aero-studio.md#stu-2), [STU-9](transition-to-aero-studio.md#stu-9), [STU-8](transition-to-aero-studio.md#stu-8) |
| 13. Aero Studio: TikTok, Instagram, live | [STU-10](transition-to-aero-studio.md#stu-10), [STU-11](transition-to-aero-studio.md#stu-11), [STU-5](transition-to-aero-studio.md#stu-5), [STU-12](transition-to-aero-studio.md#stu-12) |
| 14. Thumbnails and Publish pages. **Talk** | [PUB-3](#pub-3), [STU-3](transition-to-aero-studio.md#stu-3) |
| 15. Ideas and research | [TRK-1 to TRK-7](transition-to-aero-studio.md#trk), [STU-6](transition-to-aero-studio.md#stu-6), [STU-7](transition-to-aero-studio.md#stu-7) |

Any time, outside the order: [Mac bugs](#mac), [small leftovers](#small-leftovers).
What George has to try: [Checks waiting on George](#checks-waiting-on-george).

<a id="gta6-findings"></a>
## B-roll and graphics (blocks 1 and 2)

- <a id="mem-3"></a>**MEM-3, more B-roll (S).** The way of choosing is [built](architecture.md#mem-3-built).
  Left: George adds his free Pexels key; then a run on the GTA 6 edit with at least 10 fitting clips
  and none twice; then sharper, funnier reaction clips than the first 25, shown to him on a board
  before they go in.
- <a id="mem-1"></a>**MEM-1, clips people know (S-M).** George picks which, and nothing is added before its
  rights are clear. Film and TV clips (Travolta, Pikachu, the chipmunk) carry a high risk of a claim,
  and viral home videos usually belong to a licensing company. Safest: his own game moments, and 10 to
  20 short reactions of his own face, filmed once.
- <a id="gfx-13"></a>**GFX-13, a graphic plays the moment it is added (M). Talk first.** Today a hidden browser
  photographs every frame at export size, about 40 s for each graphic, so nothing plays before that.
  The one being waited for already goes first ([UI-26](architecture.md#ui-26-built)). First measure
  where the time goes (browser start, frames, packing). Then choose with George: play the page itself
  over the preview; a small fast version first; ready-made videos for the built-in overlays; or one
  browser kept open. Aim: something moves within a second.

<a id="auto-4"></a>
## AUTO-4: the AI side, for tokens and reliability (block 3, L). Talk first

George, 23 Dec: "We need to discuss it. We need to do it right." Nothing is built before the talk.

**Before the talk, read and measure only:** the agent's texts, the tool calls and answers, the app's own
AI calls, how much is looked at, what agents forgot or got wrong, and each client (Claude Code,
Codex). For each part: its cost, how often it fails, and whether it should be code, a small checked AI
call, or the agent's judgement. Numbers come from recorded runs, or are marked missing.

**For the talk, one page:** the costliest and weakest parts, a proposal for each, and what George
decides: how much the app does without asking, which quality is not traded, the order, and the proof.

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

Stays with the agent: what is a myth and its verdict, what is funny, which graphic fits an idea,
George's notes, looking at the frames. After the talk: one piece per PR, each deleting the text it
replaces, each also usable by hand. Done when a rerun takes fewer calls and tokens for an edit George
likes at least as much, with a test for each rule moved.

<a id="style-copying"></a>
## Styles (block 4)

- <a id="sty-2"></a><a id="kit-5"></a>**STY-2 / KIT-5, two new styles for long explainers (M).** Workbench (light) and
  Afterglow (dark), picked by George on 23 Dec: [what each holds](style-references.md#suggested-styles-our-own-blends).
  Gaming needs no new style. Steps: palette, type, motion and `design.md`; one sample on a real take
  with the face, captions and sound; George's yes; then the rest, at most four graphics of its own.
  <a id="kit-10"></a>This is also the first full run of copying a style ([KIT-10](architecture.md#kit-10)).
- <a id="kit-14"></a>**KIT-14, fewer styles and graphics to look through (M).** Decided by George, 23 Dec. No
  graphics are joined. The news graphics, `rank` and `arrow` move to the teaching group; `blank`
  leaves his list; the nine overlays stay. The Graphics page opens on what the preset uses, with the rest
  behind "All". High energy stops being a style (its captions and sounds go into the preset).
  Broadsheet goes, once both Faceless presets have moved to Afterglow, so after STY-2. Done when there
  are three groups, a faceless video renders without Broadsheet, and every preset finds its graphics.
- <a id="kit-8"></a>**KIT-8, a folder of graphics turned into parts (S).** [Built](architecture.md#kit-8). Left: a run on
  HTML graphics George picks.
- <a id="kit-11"></a>**KIT-11, more 3D graphics (M/L).** Four to six more (a hero object, orbiting cards, floating
  icons, an isometric diagram, a globe) in the style's materials, with free CC0 models. Jack Roberts'
  look is the reference. Talk it through with George, after he has judged GFX-9.

<a id="res"></a>
### What video research still misses

- <a id="res-2"></a>**RES-2:** a run of "edit like this video" on real videos George picks (M).
- <a id="res-3"></a>**RES-3:** find jump cuts inside one scene and split-to-full changes, ignore flickering game
  lights, read one-word captions as one word. It found 33 of 43 cuts, plus 7 false ones; the goal is
  within 10% on the same three shorts ([the count](style-references.md#the-hand-count-res-3)) (S-M).
- <a id="res-7"></a>**RES-7:** a new song made as loud as the old one, measured on a split music track (S).
- <a id="res-10"></a>**RES-10:** whips and zooms named, once a reference uses them (S).
- <a id="res-11"></a>**RES-11:** graphics that keep moving, and fewer false finds (M).
- <a id="res-12"></a>**RES-12:** tell the edit's sound effects from the game's when both are loud (M).

## Agent quality (block 5)

- <a id="eval-1"></a>**EVAL-1, one paid run on today's app (S-M).** A tutorial and a short, with the
  [runner](architecture.md#agent-edit-evaluation-eval-1). It settles what is built but not proven:
  <a id="kit-6"></a>KIT-6 (at least 80% of a short's graphics come from its style, and the tutorial is no worse),
  <a id="kit-9"></a>KIT-9 (the look is asked once), <a id="kit-12"></a>KIT-12 (graphics are proposed on the picture board),
  <a id="note-1"></a>NOTE-1 (two notes, one with a circle, solved in one run), and
  <a id="cost-3"></a>COST-3 (the cheaper reviewer on the English cases, whose transcripts are on George's PC).
- <a id="hear-1"></a>**HEAR-1, listen to the edit without the transcript (S-M).** A model that hears writes down every word
  of the finished speech, and the app compares it with the kept words. Broken-off words and repeats the
  transcript hides become findings. The model is never told what to look for; the price is shown first.
  Done when a planted false start is found and a clean edit gives nothing, in English and Greek.
- <a id="agt-8"></a>**AGT-8, a second pair of eyes (S).** When the agent app has subagents, one that did not build the
  graphics checks the boards. All reviews run on one version and are fixed in one pass, leaving alone what
  the user changed. Done when fewer planted faults are missed for at most 15% more cost.
- <a id="eval-4"></a>**EVAL-4, a list of past mistakes, tested again (S to start).** Each mistake George reports can become
  an entry with its cause and a check, if he approves it. One command runs the free ones. Start with five.
- <a id="agt-7"></a>**AGT-7, agent runs as versions (M).** Each run shows as V1, V2… with George's own words, the model,
  a one-line summary and what changed. Going back is itself a new version. Two versions can play side by side.
- <a id="eval-2"></a>**EVAL-2, headless runs that leave the source alone (S).** Use `--fork-session` and `--permission-mode dontAsk`
  in [run.sh](plans/eval/run.sh).
- <a id="cost-6"></a>**COST-6, plan usage of headless runs (S).** Read `rate_limit_event` from the stream and show the share
  of the plan used beside the tokens and dollars.
- <a id="gfx-11"></a>**GFX-11, code places for graphic elements (S).** When a tool reads or checks a graphic, name the
  file and line of each element, at most eight lines, so a small model can change it in one edit.

## Picture and sound (blocks 6 and 8)

- <a id="lay-6"></a>**LAY-6, remove the background properly (M, needs the PC).** Today's cut-out keeps the chair, smudges the
  room and leaves a bright line round the hair. Until this is done, blur, remove and Presenter stay out of
  George's videos.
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
- <a id="sync-1"></a>**SYNC-1, camera and microphone in sync (S-M).** Measure mouth movement against the voice, and offer
  the fix as one undo step when it is over one frame. Done when a 120 ms shift is found within 20 ms.
- <a id="var-1"></a>**VAR-1, versions of one short (M).** Other hooks and other colours over the same body, only when
  asked. Done when two hooks and two palettes give four shorts, and a change to the body reaches all.
- <a id="web-1"></a>**WEB-1, a website as B-roll (M).** A public page's picture that scrolls, zooms and boxes the part
  being talked about. When George reads it aloud, each line lights up as it is said. No sign-in; the address
  and date are kept. Done when it passes the graphics gate in both shapes, with each highlight within 0.25 s.
- <a id="grd-1"></a>**GRD-1, colour (M).** Auto for the camera is [built](architecture.md#grd-1-built). Left: a colour per
  clip, matching one camera to another, and a gentle default look.
- <a id="snd-11"></a>**SND-11, sound effects you feel but don't notice (S).** Three families (moves, landings, build-ups)
  and a keep list of 10 to 15 sounds per style, picked by ear, at least 12 dB under speech. Only when asked.

## Gaming (block 7)

- <a id="gta-2"></a>**GTA-2, the GTA 6 preset on another edit (M).** Check its pace, graphics and sounds a minute, and Greek
  text in every template. Not built: a pixelate reveal, a soft-edged split with the face left, confetti.
- <a id="hyp-7"></a>**HYP-7, high-energy numbers (M). Waits for George:** 2 or 3 videos per creator to measure, meme sounds and
  stickers (free, his own, or both), gaming only or tutorials too, and how dense.
  <a id="hyp-5"></a>The High energy preset (HYP-5) gets its numbers from this.
- <a id="gam-2"></a>**GAM-2, game moments on a real recording (S).** Check that AeroShoot catches keys and mouse in a
  fullscreen game, then tune the levels. <a id="hyp-1"></a>The same recording tunes the moment finder (HYP-1) and
  <a id="gam-1"></a>checks the gameplay clips (GAM-1).

<a id="fcl"></a>
## Faceless videos (block 10)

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

- <a id="gen-2"></a>**GEN-2:** a line's emotion reaches only voices that take instructions; Eleven v4 Turbo reads it plainly (S).
- <a id="gen-3"></a>**GEN-3, shot makers (L).** `stickman` (drawn, free), `scene3d` (three.js, CC0 models) and `aivideo` (paid, price
  first). One at a time, as its kind comes. Done when each passes the graphics gate in both shapes.
- <a id="gen-4"></a>**GEN-4 (M):** a kind drafted from a reference video, with a pace within 20% of it.
- <a id="gen-5"></a>**GEN-5 (M/L):** the first new kind from start to end. Suggested: stickman, then documentary. A blocky look
  uses our own characters, never a game's.

## Aero Studio, thumbnails and publishing (blocks 9 and 12 to 15)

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
- <a id="gen-7"></a>**GEN-7:** the 11 OpenAI voices for characters use `openai/gpt-4o-mini-tts`, which OpenRouter no longer lists
  (checked 23 Dec), so a character with one can't be voiced. Pick another speech model that takes
  instructions, or remove them. George is comparing models now (S).
- <a id="snd-14"></a>**SND-14:** sounds on graphics in shorts and clips; a sound that follows its graphic when that moves.
- <a id="ui-17"></a>**UI-17:** a "default style" switch, once it is settled what default means beside the preset's own.
- <a id="dir-1"></a>**DIR-1:** a place in the preset's page to change the spoken word "editor", only if wanted.
- <a id="gam-6"></a>**GAM-6:** sound or video sent to an in-app AI pass, only if one needs it.
- <a id="dep-2"></a>**DEP-2:** the next [dependency review](architecture.md#dependency-review) is February 2027, or sooner for a security notice.
- <a id="dep-4"></a>**DEP-4:** `ort` 2.0 and parakeet-rs 0.4 when `ort` leaves release candidates (S-M).
- Not tested in the app, so not known to be wrong: unsaved changes while closing or switching projects,
  memory over a long session, thumbnails on a very dense timeline, previous/next cut after switching projects.
- In AeroShoot's own repository: exact segment ends (O03) and a 10 ms gap in system audio at them (O04).

## Later

- <a id="eval-3"></a>**EVAL-3:** the test edit driven by a free local model on George's RTX 3060, with a list of what trips it (S-M).
- <a id="gen-6"></a>**GEN-6:** AI shots on the user's own footage: light, background, a second angle. Price and one sample first.
  Waits for George (L).
- <a id="res-9"></a>**RES-9:** read an edit made by hand (Premiere, Final Cut or OTIO file) for exact cuts, sound and music levels (S-M).
- <a id="loop-1"></a>**LOOP-1:** learn from corrections [across projects](architecture.md#loop-1), and suggest style and template
  changes. George accepts each one (L).
- <a id="ftg-5"></a>**FTG-5:** import a word transcript made elsewhere, only if trivially small.

<a id="unscheduled-capabilities"></a>
**Only when a real job needs it:** resuming a stopped analysis; time and the agent's tokens in the spend
report; other review timelines; narration fixes; relinking media and bins; copying between projects;
exporting a chosen range as a reference; reduced motion; versioned safe zones; music-beat boards and cuts
on the beat. What stays out is in [Product](product.md#out-of-scope).

<a id="georges-checks"></a>
## Checks waiting on George

Built and tested; each needs his eyes, ears or PC, on one new installer. They block nothing. New checks go here
with their click path. "Ask your agent" means Claude Code or Codex with the app open.

### Edit one real video from start to end

- **UI-29 to UI-31, the new layout.** <a id="ui-29"></a><a id="ui-19"></a>Edit in it, and look at a short too. Move a panel, close the app,
  open it. Point at the timeline and press **F** twice; the same over the preview while it plays. Open a video with many
  tracks. Is anything harder to reach, are there black bars round the picture, can you read every row?
- **UI-32, Export.** Press **Export** in **Edit**, then in **Clips** with three ticked. Open **Upload to YouTube**. Does it show all
  you want to see? Nothing goes up until you press upload.
- **UI-26, background work.** Open the GTA 6 project and click the line at the bottom left. Pause, go on, cancel, try again.
  Can you say what the app is doing?
- **UI-28 and AGT-6, the agent.** <a id="agt-6"></a>**Agent** tab: ask your agent for something long. Does each line say what was
  done? Try **Stop** in the card.
- **SAY-1 and CHK-3, the check.** <a id="chk-3"></a>**Export**, then "Check of the edit". Which notes are wrong?
- **Playing during an export.** On a test project start an export, then press Play. Does anything stutter?
- **FIX-12, updating.** Install over the old version just after closing it. Does the FFmpeg message stay away?

### Sound

- **SND-16 and SND-17, voice.** **Inspector** → **Audio**: switch "Polish my voice" on and off, pick another noise method,
  then play **Before** and **After**. Does it answer at once, and do you hear the difference?
- <a id="snd-5"></a>**SND-5:** in the same place, is going back to an earlier noise method quick?
- **SND-14, sounds on graphics.** In a GTA 6 project ask for a sticker, a verdict and a red arrow. Is each sound
  fitting, at a good level?
- <a id="snd-15"></a>**SND-15, fewer effects tracks.** Add or move one effect in the GTA 6 edit. Does everything sound as before?
- **SND-18, louder clips.** Export a clip and play it beside another short on your phone. As loud, with strong effects?
- <a id="snd-8"></a>**SND-8:** music shorter than the video. Do you hear where it starts again?
- <a id="snd-2"></a>**SND-2, sounds on a tutorial's graphics.** **Media** → **Sounds**: tell your agent which sound for coming on,
  inside and going off, then "add sound cues to the graphics". Do they help or distract?

### GTA and gaming

- **GFX-12, your face stays free.** Make a 9:16 clip of the first 21 s of the GTA 6 edit in **Shorts**. Do the cards sit
  over the game at a good size, off your face?
- **MEM-2, B-roll from another recording.** Ask your agent to put a moment of the other GTA recording over a line. Does only
  the game show there?
- **MEM-3.** Add your free Pexels key (pexels.com/api) in **File** → **Settings** → **Accounts**, then ask for B-roll through the
  whole video. At least 10 that fit, none twice?
- **LAY-7, layouts.** Ask your agent to pick layouts for a video with none made by hand. Does any shot flash by?
- <a id="kit-15"></a>**KIT-15.** Use the GTA 6 preset with another style. Does it still look right?
- <a id="gam-4"></a>**GAM-4.** Pick which [caption looks](architecture.md#gam-4-built) the gaming presets should wear.

### Graphics, picture and notes

- <a id="sty-3"></a>**STY-3, the graphics from your reference videos.** **Media** → **Graphics**: add and play each
  [on this list](style-references.md#what-to-take-from-them). Try the layouts "Tall card" and "Tall card, corner" too. Which move badly?
- <a id="gfx-9"></a>**GFX-9, 3D.** **Media** → **Graphics**: "Scene title" and "Device". Would you use them?
- **GRD-1, camera colour.** **Inspector** → **Style** → Camera colour: **Auto**. Does your face look natural? **As filmed** takes it
  off. Other projects with that style change too.
- <a id="scr-1"></a>**SCR-1, your script.** Record a short lesson, say one line twice and leave one out. **Notes** → **Script**: paste it,
  transcribe, then "cut this against my script". Right take kept, missing line named, names spelled right?
- **NOTE-1, notes.** Press **Note** under the preview, drag on the picture, type, Enter. Click it in **Notes**. Then ask your agent
  to go through them. Does each move to Done?
- <a id="lay-3"></a>**LAY-3, short camera and screen shots.** **Inspector** → **Video** → Layouts → Rules: "Short shots", then "Pick from the
  recording". Paced or restless? "Clear picks" takes it away.
- <a id="ftg-2"></a>**FTG-2, your own footage.** Import a video, then "put B-roll from that file over the part where I talk about…".
  Are the moments right?

### Faceless

- <a id="fcl-11"></a>**FCL-11, a slow 3D push.** Ask for a Picture graphic with a depth push. **Inspector** → **Clip** → "Camera push" sets it. A
  camera move, or a warp? Any tearing at edges?
- <a id="fcl-12"></a>**FCL-12, the free draft voice.** A production with a reviewed script → **Voice** → "Free draft". Good only for timing,
  or good enough to publish?
