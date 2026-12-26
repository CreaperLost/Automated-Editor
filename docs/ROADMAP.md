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
| 6. Aero Studio: the rest of recording in the app, the two channels, the name | [What is left of STU-5](#aero-studio), then [STU-9](transition-to-aero-studio.md#stu-9), [STU-8](transition-to-aero-studio.md#stu-8) |
| 7. Aero Studio: TikTok and Instagram | [STU-10](transition-to-aero-studio.md#stu-10) |
| 8. Thumbnails (built, a few leftovers) and Publish pages (**talk**) | [PUB-3](#pub-3), [STU-3](transition-to-aero-studio.md#stu-3) |
| 9. Ideas and research | [TRK-1 to TRK-7](transition-to-aero-studio.md#trk), [STU-6](transition-to-aero-studio.md#stu-6), [STU-7](transition-to-aero-studio.md#stu-7) |
| 10. More B-roll and George's own reactions | [MEM-3](#mem-3), [MEM-1](#mem-1) |

**Later**, not in the order (George, 24 Dec): faceless videos ([FCL](#fcl), [GEN](#gen)), live streaming
([STU-11](transition-to-aero-studio.md#stu-11), [STU-12](transition-to-aero-studio.md#stu-12)), and everything under [Later](#later).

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
2. The template names its own sound and level.
3. Limits are kept by the app: a sticker every 10 s, 4 to 6 zooms and 1 to 2 memes a minute.
4. `check` offers one batch of fixes for stretches where nothing changes.
5. Key-line captions take their emphasis from the myths, and never split after a "not".
6. Music in one call with the mood: level, place, stop on a fail, bring back.
7. <a id="fx-7"></a>From a note's circle, an arrow is placed where the thing holds still (the rest of FX-7).
8. The app knows what a cut made stale, and says so or redoes it. (A chapter or part set on a cut word already moves.)
9. The closing summary is written by the app from its own history.
10. Freeze frames in the hype pass become a preset choice, off in GTA 6.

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
  - **Find why copies pile up** (numbered names), so they don't come back. `My gta 6 3` appeared 24 Dec at 21:36, the same as
    `My gta 6 2`; what made it is not known (`style/transfer.rs` `free_name` gives such names).
  - **A saved preset goes out of date without a word:** `preset/store.rs` saves the whole method, so later improvements to the
    built-in one never reach it. Save only what differs, or say that the built-in one is newer and offer to take it.
  - **Removing a saved preset can't be undone** (`remove_in` deletes the folder). Keep it so it can be brought back.
  - Done when the lists show Tutorial, Gaming, GTA 6, Shorts, Clips and only the presets and styles George chose to keep.

<a id="res"></a>
### What video research still misses

- <a id="res-2"></a>**RES-2, what the "edit like this video" run left (S).** [Run 24 Dec](architecture.md#res-2-run); the test edit itself is
  closed, George needs no more of these. Left:
  - The recipe drafts mouse zooms for a game video; it should draft snap zooms there.
  - The recipe says little while it works for minutes. Show what it is measuring.
  - A new look can't be tried on one project without saving a style. Worth having?

RES-7, RES-10, RES-11 and RES-12 are in [Later](#later). Only RES-12 hurt in that run.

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

- <a id="cut-2"></a>**CUT-2, cuts made after the graphics and sounds clean up after themselves (S).** Found 26 Dec on the GTA 6 myths edit: 37 late
  cuts (23:05 to 17:30) kept every graphic whole, but left 1 s of speech under two of them (a cut never goes through a
  graphic) and chopped a 1.1 s sound effect to 0.2 s; `check` told of neither the chopped sound nor the half sentence. The agent found
  them by comparing the timelines. Wanted: a cut lets a short effect that began before it play out, as
  graphics do, and the proposal says which words stay under a graphic. Done when the same cuts leave
  no short sound and the words left behind are named before the user accepts.
- <a id="chk-6"></a>**CHK-6, fewer false "said twice" warnings (S).** On the finished GTA 6 myths edit (26 Dec) `check` gave 18 and all 18
  were how people talk ("πάρα, πάρα πολύ", "σόρι, σόρι", "μη φύγεις, μη φύγεις"). Nearly all have a comma between the two in the
  transcript. Done when those 18 are quiet and the real restarts CHK-4 was built on are still named.
- <a id="chk-7"></a>**CHK-7, `check` names a spoken ask with no overlay (S).** The GTA 6 myths edit was called finished with no like, comment
  or subscribe on screen, though all but subscribe were asked for out loud, four times (26 Dec). The rule is in the graphics text now, for every kind of video; a
  check would not depend on the agent reading it. Done when "πάτα like", "γράψτε στα σχόλια" and their English twins with no
  overlay near them give one line each.
- <a id="exp-2"></a>**EXP-2, export in pieces (M). Later (George, 26 Dec).** Reading, drawing, sound and encoding overlap now
  ([EXP-1](architecture.md#exp-1-built)), but the video is still read one frame after another: the GTA 6 myths video ran at 40 to 50 frames a second on an RTX 3060 with the card about a
  quarter busy. Wanted: two or three stretches of the video made at the same time, each cut at a keyframe, joined without encoding
  again; the sound made once for the whole. Watch the joins, the number of decoders open and the memory. Done when the file has the
  same frames as today's and takes clearly less time.
- <a id="exp-3"></a>**EXP-3, the same edit gives the same frames (S).** Two exports of one edit can show a few shots one recorded frame
  earlier or later (1/30 s): 3 stretches in one minute of the GTA 6 edit, 26 Dec, in the app as installed too. It seems to depend on whether
  a cut found its decoder ready or read on in the old one. Not visible, but it hides real differences when two exports are compared. Done when two
  exports have the same frames.
- <a id="mat-1"></a>**MAT-1, find the person only where it is needed (S).** The same export cut the person out of the camera for minutes,
  on the processor, for one 1.5 s green background (11:57). Wanted: only the stretches an effect or a style shows. Done when
  that export does seconds of it.
- <a id="mus-1"></a>**MUS-1, music that stops and changes with the story (S).** The same edit has five tracks by part of the video, with dead
  stops on a fall and a crash. The app faded the last 2.5 s before each stop and ended a track up to a bar early, so the
  agent set the ends by hand. Wanted: `library` `op: use` takes a hard stop, and the music comes back at full where told.
- <a id="mus-2"></a>**MUS-2, the game's sound and a beat in a short, by tool (S).** Found 26 Dec on George's first short take, made in a
  copy of the GTA 6 myths project. He wants one of the long video's last beats under every short, at one steady level. Two gaps:
  - `short_footage` takes any track with the role `background` as the footage's sound (`take_short.rs`). That project's Music track has
    this role, so the short got chopped music and no game sound, and `check` gave 10 out of sync warnings. The agent placed the raw
    recording's own sound instead (`media` with `mediaS`). Wanted: footage brings its recording's sound, never a music bed.
  - `library` `kind: music` `op: use` has no `short`, so the beat was added in the app's window (Media, Music, with the short selected).
    Wanted: `short` places it on that short's own timeline.

  Done when an agent makes such a short with both by tool alone, and `check` gives no out of sync warning.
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

- <a id="gen-2"></a>**GEN-2:** a line's emotion reaches a character's Inworld voice only; the narrator and Eleven voices read it plainly (S).
- <a id="gen-3"></a>**GEN-3, shot makers (L).** `stickman` (drawn, free), `scene3d` (three.js, CC0 models) and `aivideo` (paid, price
  first). One at a time, as its kind comes. Done when each passes the graphics gate in both shapes.
- <a id="gen-4"></a>**GEN-4 (M):** a kind drafted from a reference video, with a pace within 20% of it.
- <a id="gen-5"></a>**GEN-5 (M/L):** the first new kind from start to end. Suggested: stickman, then documentary. A blocky look
  uses our own characters, never a game's.

## Aero Studio, thumbnails and publishing

One app for ideas, recording, live, editing, thumbnails and publishing. The plan, steps and the
[Research tab](transition-to-aero-studio.md#trk) are in [Transition to Aero Studio](transition-to-aero-studio.md).
George's go came on 25 December: first the menu, then recording in the app.

- <a id="aero-studio"></a>**STU-5, the rest of recording in the app (S-M).** The side bar, Home, the Record page and recording from it
  on Windows are [built](architecture.md#stu-5-built). It needs AeroShoot 0.2.0: the branch `claude/studio-control` in its
  repository, not merged and not installed. Left:
  - George's real recordings, below. Nothing was recorded for real yet, so frames, sound and the game's speed are unproven.
  - AeroShoot inside this app (George, 26 Dec: soon, from cloud sessions). Its code is in `aeroshoot/` on the branch
    `claude/aeroshoot-in-repo`, with its history: `claude/studio-control` (`b89140f`) and `feat/nvidia-gameplay` (`405e13c`) merged.
    Next: compile the two together and run the Rust tests, which has not been done, then plan the join. Recording itself can
    only be tried on George's PC, and the NVIDIA gameplay recording has not been tried with a real one from start to finish.
  - One installer for both programs. The editor already finds an `aeroshoot.exe` beside its own.
  - A live preview and sound meters on the page, before recording. Today AeroShoot's window has them.
  - The Mac: the page opens AeroShoot there, and can't drive it.

- <a id="pub-3"></a>**PUB-3, the thumbnail studio.** [Built](architecture.md#pub-3-built) 26 Dec and tried on the real key: one
  "Improve" and one picture with two subjects and a style, 4.5 cents, each `@` number on its own picture. Left:
  - Refine, Grab, Gallery, the layout sketch and character sheets (26 Dec, his ask): written, the front end is type-checked and tested. Not done: compile the
    Rust and run its tests, `npm run screenshots`, grab one real link, refine one gallery thumbnail and draw one from a sketch, one character sheet and one
    thumbnail with that sheet as its subject on the real key (16 cents): look at whether the five views match.
  - Fill the styles to copy from a whole channel (one video's link and files work).
  - Done when an empty page gives a thumbnail in under 2 minutes. A style gets example thumbnails once he has ones he likes.
  - The GTA 6 project still holds his photo as its thumbnail: replace it before an upload.
- <a id="pub-2"></a>**PUB-2, uploads.** The first private upload worked on 23 Dec. Left: a scheduled one, and a retry and
  status check on a real upload. Only on George's go.

<a id="mac"></a>
## Mac

[Built and measured](architecture.md#mac).

- <a id="mac-20"></a>**MAC-20, AeroShoot leaves its temporary files (S, in AeroShoot).** The 24 Dec recording keeps a second copy of the
  screen and the camera (`000001.mp4.tmp.sb-…`) and two empty ones, so it takes twice the room.
- Not measured: two displays, changing headphones, 10 minutes of playback in sync, an hour-long edit, the
  models' speed (words, faces, cut-out, local review).
- George has a branch on another computer that is not on GitHub and may touch the same files.

<a id="small-leftovers"></a>
## Small leftovers

- **Cleaned voice files stay in the Temp folder** (found 25 Dec: 861 files, 3.8 GB in a week). `media/declick.rs` deletes them only
  when the app's window closes the normal way (`declick::shutdown`); `serve`, `render`, the tests and a forced close leave theirs. Clear
  the old ones at start, leaving alone those another running copy uses.
- Memory: no big leak in two hours of heavy use (24 Dec), but the app's average rose about 27 MB an hour, give or take 30. A longer
  run would tell whether that slow creep is real.
- White captions over a white page look hollow in the App style: only their thin outline shows (looked at in every built-in
  style, 25 Dec; Afterglow has a soft shadow there now, Workbench a white box, GTA 6 its thick outline). Giving App the same shadow is
  one setting (`softShade`), but it changes the look of George's own style, so he says.
- Eleven graphics draw a flat background instead of the style's (`--ground`): crossed-out, in-and-out, labelled-picture, levels, picture,
  profile-card, proof-around, share-grid, table, this-or-that and video-map. In Afterglow they have no glow beside graphics that do
  (seen 25 Dec). One line each, but it changes them in every style, App too, so each goes through the full check again.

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
- <a id="res-9"></a>**RES-9:** read an edit made by hand (Premiere, Final Cut or OTIO file) for exact cuts, sound and music levels (S-M).
- <a id="kit-8"></a>**KIT-8:** a folder of HTML graphics turned into parts. [Built](architecture.md#kit-8), never run on
  real graphics. Moved here by George, 24 Dec: do it when he has a folder worth bringing in (S).
- What video research still misses, all built and working but for these gaps (moved here 24 Dec):
  - <a id="res-7"></a>**RES-7:** a new song made as loud as the old one, measured on a split music track (S).
  - <a id="res-10"></a>**RES-10:** whips and zooms named, once a reference uses them (S).
  - <a id="res-11"></a>**RES-11:** graphics that keep moving, and fewer false finds (M).
  - <a id="res-12"></a>**RES-12:** tell the edit's sound effects from the game's when both are loud (M).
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

1. **The sources, looked up 24 Dec** on their own pages. When George takes this up, start with **Pixabay**: a free key with an
   account, commercial use with no credit in the video, 100 searches a minute, Greek too. The app must say "Pixabay" beside the
   results and keep them for 24 hours.
   - **NASA:** for space only. No key, but it asks to be named as the source.
   - **Wikimedia Commons:** not now. Each file has its own licence, and its search was always "too busy".
   - **Coverr** (its free key needs a visible link in the app) and **Mixkit** (no way in for apps): no.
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

The 25 built-in clips are out (George, 26 Dec: "trash"). Until a new set is made the library
holds only his own, and the agent proposes no reaction clips while it is empty.

<a id="georges-checks"></a>
## Checks waiting on George

Built and tested; each needs his eyes, ears or PC, on one new installer. They block nothing. New checks go here
with their click path. "Ask your agent" means Claude Code or Codex with the app open.

What he still judges is with its item: [GFX-13](#gfx-13).

- **Recording from the app (STU-5).** Needs AeroShoot 0.2.0. Side bar › **Record** › **Tutorial**, pick the screen, camera and
  microphone › **Start recording**, talk for a minute › **End recording** › **Make a video**. Are picture, camera and sound
  there and in step? Then with **Gaming** and a video open: leave the page open, go to the game, **Page Up**, play for ten
  minutes, **Page Down**. Is it as smooth as with AeroShoot alone? Last: start one, close AeroEdits, and end it with
  **Page Down**. Is the whole recording under **Your recordings**?
- <a id="lay-8"></a>**Shots that move and pick themselves (LAY-8).** Needs the next installer. Open the GTA 6 myths edit ›
  **Layouts** › turn on **Full-face shots move**. Is the slow zoom right, or too much? The top of the hair goes out of the
  frame at its closest (5:16, 20:32). Then, on a copy or a new video with the GTA 6 preset, ask your agent to pick the camera shots:
  are they the ones you would choose? Built on `claude/sound-tags` ([what it does](architecture.md#lay-8-built)).
- **Captions on key lines only, from the start (26 Dec).** Needs the next installer. Start a video with the GTA 6 preset:
  your agent shows you the lines it would keep before any caption appears. On `claude/sound-tags`.
- **The timeline's caption track (26 Dec).** Needs the next installer. With **Key lines only** on, are the captions the
  video leaves out faint, and does the track's name say how many show? On `claude/sound-tags`.
- **The video is made as it was recorded (26 Dec, [FPS-1](architecture.md#fps-1-built)).** Needs the next installer. Make a new
  project from a recording: does a bar at the top say what you recorded at, and does Confirm make it go away?
- **Music at one level (26 Dec).** Needs the next installer. In a new GTA 6 video, does the music stay at the same low level when
  you stop talking? 24 dB under the voice. On `claude/sound-tags`.
- **Graphics for the export leave the list when done (26 Dec).** Needs the next installer. The list of background work
  could keep "Drawing graphic 1 of 1 for the export, 0%" after every graphic was drawn. Does the line go away by itself
  now? On `claude/sound-tags`.
- **Home (STU-2).** Start the app. Is each video at the right stage, and does its button lead where you expect? Open one,
  click the house in the side bar, then the scissors: is the edit exactly as you left it?
  [Where each old button went](transition-to-aero-studio.md#where-it-went).
- <a id="gam-1"></a>**Clips from gameplay (GAM-1).** Everything found on the two clips of three myths is
  [built](architecture.md#gam-1-built). Ask your agent for a new clip of three myths from the GTA 6 edit. Are they numbered 1, 2, 3,
  is what he talks about in the picture, and is there no black moment?
