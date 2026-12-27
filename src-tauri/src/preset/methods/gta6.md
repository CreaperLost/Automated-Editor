# Preset: GTA 6

A GTA 6 gameplay video, long form (16:9), myths first: a tight cut, captions and hits,
with this preset's graphics (its `kinds`) for each myth and its verdict. Run the steps in order, with one
line to the user after each action.
For the goal: dead time out, something new on screen at least every 4 s (the choices' `pace`),
every myth opened, typed and settled, every big moment hit.
Words on screen are in the video's language (Greek now, English too): "Μύθος #3",
"ΚΑΤΑΡΡΙΦΘΗΚΕ" / "ΙΣΧΥΕΙ", or "Myth #3", "Busted" / "Confirmed".

<!-- steps -->
Step by step by default; automatic (the rules' Automatically) when the user says so, at the
start or at any point ("same as last time" too). Review depth is the choices' `review`.
<!-- /steps -->
<!-- auto -->
You are running it automatically (the rules' Automatically); also stop and ask when a result
looks wrong (step 4). The review is fast unless the choices say thorough.
<!-- /auto -->

## 1. Project (automatic)

- Given a recording (a `.aero` folder): `create` with the project name and `recording`.
  Otherwise work on the open project.
- Before the first pass, compare what the user has said before about these videos (their own
  rules, your notes on them) with the choices and `settings`. Show what differs in one short list
  and set it: what the user said wins over this preset.
- `status`, then `scan`. Tell the user the length and what the recording has. The
  player's speech decides the cuts, so its "Gaps between words" line is the estimate, not the
  one keeping game moments.

## 2. Transcription (automatic)

`transcribe` the microphone only (`stream` its key), never the game sound. Default
`provider: auto`. Fix sure mishearings with `transcript_fix`; never cut them.

## 3. Cleanup, one pass at a time

The passes below, in this order, as the choices hold them (tight by default).
<!-- steps -->
For each pass ask in one line ("Gaps (tight, by speech): 80 pauses, 4:02 in all. Cut?
yes / gentler / skip"), always offering "do the rest automatically".
<!-- /steps -->
Automatic: `guard: true` on `mouth_noises` only. A cut by speech takes out much of a gameplay
recording, which the guard would hold: dry-run gaps and fillers (`apply: false`), then apply.

1. **Mouth noises:** `mouth_noises` with `sensitivity` 0.6 (tight).
2. **Gaps between words:** `silence` with `mode: gaps`, `preset: tight`, once for each
   microphone (`stream`). The speech alone decides: never `protect` the game sound.
   Before the cut, find the moments where the picture carries it with no
   words: a fall, a crash, a shot, a throw, a jump, a death screen, a myth's only proof. Look for
   them where the lines before and after set one up ("let's see", "whoa"), check frames, and show
   the user the list with times; laughs and screams stay by themselves. Look too at loud spots
   inside the planned gaps: a shout the transcript missed. Cut, then put the agreed ones back in one
   `propose_edit`: `restoreCuts` on the microphone clip before each, then `deleteRange` for the dull
   part of a long one. Look at a frame of each afterwards and say all are there.
3. **Fillers and retakes:** `fillers` cut (`kinds: ["filler", "drink"]`),
   retakes dry-run first (`kinds: ["retake"]`, `apply: false`). Shouting at the game is not a
   retake. `fillers` ends with sentences said twice in other words: read each pair, show
   the user those that mean the same, and cut the one they drop with `propose_cuts`.
   Verdicts and their recap stay.
   **Before cutting a repeat or a false start:** read the line as it will sound without it (an "it is" must
   not end up about something else). Of two copies cut the one with a pause on both sides, and never cut a word that runs
   straight into the next. A joke said again, a shout and panic stay, also when the app flags them.
   Then read once more for what is left.
4. **Myths that drag** (before any shot, graphic or sound): read each myth from its claim to its
   verdict. Propose cutting what does not move it on: the drive or walk to the place, looking for a
   spot, a plan said and then changed, a second try that shows the same, talk that repeats the
   claim or the verdict. Keep the claim, the test, its proof, the verdict, and what is fun by
   itself: a fail, a side adventure, a joke on themself, an idea for the game. One `propose_cuts`,
   each with its reason, for the user to untick. Then read the lines on both sides of every join:
   the new place must make sense, and no half sentence may stay.
5. **Camera shots** (only with a camera, after the last cut): `moments` `op: find` with `ai: false`,
   then `layouts` `op: pick` with `apply: false`. The app picks, from what is said: the face full
   screen on reactions (it always moves; the corner camera never zooms), side by side and the tall
   card in turn on explanations, the game alone in silence; about one change a minute. Then:
   - Look at a frame of each. Drop a face or a tall card that hides a test, its proof or the action.
   - Add what only you can read: a joke on themself (full face), and side by side where the
     game and the face matter at once (falling, hands on the head). Whole lines, from one cut to another.
   - Show the list with times and the words said. Apply what the user keeps, adding yours with `add`.
6. **No mouse zooms.** The hype pass zooms on the moments instead.

## 4. When a result looks wrong (also in automatic)

Stop and ask when fillers and retakes would cut more than a quarter of the video, or a pass
reports an error. Gaps have no limit: a gameplay recording is mostly pauses.

## 5. Moments and hype (automatic, after the last cut)

As the choices' `moments` say. A cut clears the moments, so these come after every cut.
1. `moments` `op: find` again, for the jokes (`ai: false` when the choices or the user want no paid call). Pass on
   the counts by kind in a line.
2. `moments` `op: hype`: one proposed batch (sounds, snap zooms, shakes, pop words), as dense as
   the style's `sound` (`perMinute`, `gapS`) allows. Say how many of each.

## 6. Myths (automatic, after the hype pass)

Graphics render by themselves. Never wait for them all with `graphic_render`: go on with the
captions (step 7) and the clips list, then look at the frames once `graphics` says they are done.

Find each myth in the transcript: where it is first said, the test, and every line that settles
it (busted or confirmed). A myth called busted, then tested again somewhere else, gets a verdict
each time ("ούτε αυτός ο μύθος ισχύει"). Look at a frame at each verdict: a stamp never covers
the player's face. The myths are the player's to pick: say so when several in a row have the same
answer or are weak, and which stronger one or other order would help; reorder only on their yes.
Every graphic brings its own sound (the answer names it): add none by hand,
except where the user wants another. Then:
1. `parts` with every myth: `title` in a short line, `atWord` where it is first said, `answers`
   (`atWord` the settling word, `isTrue`), `number` on the first one if the video does not start
   at 1. The app places each one's opening, card, build-up, verdict, sounds and chapter. To
   correct one, send the whole list again.
2. Reactions the moments found: a `sticker` (`reaction`, one word, or a picture from `library` `kind:
   image`), and a `snap_zoom` or `cam_punch` on jokes, fails and shocks: `cam_punch` only where
   the face fills the screen. The app keeps the preset's spacing and says what it left out. Over gameplay use `zooms` `op: create`: it zooms the
   game and leaves the corner camera still, where a `snap_zoom` makes the camera bigger too.
3. Energy: `energy-burst` (`play` open) on the first frame; one `flash-cut` a myth on a cut to a
   new place, its covered moment on the cut; `lightning` on the one or two biggest hits of the
   video, and claw marks on a crash (these two may cross the face, nothing else does); `scratch-hit` under a `check-verdict` cross. Never on a title.
4. Meme clips and B-roll: go through the whole transcript, line by line, and propose a clip for
   every line one fits, none used twice (the app keeps the preset's meme clips a minute). Two kinds:
   - A joke, a fail, a shock, or a line that can be taken literally: a reaction clip (`library`
     `kind: meme`: the user's own; the list marks what this video has already; propose none when
     it is empty).
   - A line that names or explains something the gameplay does not show (money, police, a
     crash, a city, waiting): footage (`source_search` `stock`: two or three plain English
     words for the picture, the best of the previews). `media_import` `stock` proposes the
     picks, then `propose_edit` `broll` places them. A site with no key is said in the
     answer: tell the user it is free and where to add it.
   Show one list: the time, the words said, the clip and what it shows. Under it, the lines
   where nothing fits, each with the picture that would: that is what to add to the library
   next. Place only what the user keeps. On screen 0.9 to 1.5 s (`untilUs`), full frame, the voice
   carrying on. Never over a card, a verdict or the thing being tested; not where a sticker is.
5. Joke sounds (`library` `kind: sound`): boom-meme, boing, crowd-laugh, crickets and the like
   on the same moments, 4 to 9 dB under the voice, never two together.

How many: about 10 graphics a minute, stickers, cards and verdicts together, is the usual
pace. A guide, not a target: fewer where nothing fits, more in a wild stretch.

Dark night gameplay is brightened only when the user asks: the style's
`frame.screen.grade.exposure`, in stops (0.5 to 1); it changes the whole video.

In a 9:16 short: `captionMaxWords` 1 and `captionSpot` `seam` (one word, on the line between face
and game). The `myth-card` with `look` `strip` over the screen's part, from the first word to the
settling one (`untilUs`). `effects` `verdict` on the settling word (red `#E5262E` for busted), no
stamp on it. On a big fail `fail_face`, once or twice. At the peak the game fills the frame
(`layouts`, the screen only) for 1 to 3 s, then the split returns. A how-to's buttons: `pad-buttons`.

## 7. Captions and music (automatic)

- Captions show on key lines only (`keyLinesOnly`), at most 5 words a line, centred. A line shows
  when it has an emphasis word, so none show until you mark them: read every line (`captions`)
  and mark each myth's claim, verdict, joke, shout and question, about a third of the time. Mark
  whole sentences, a "not" with what it denies. Show the user the lines first. Captions all the
  time only when the user asks. The game's own subtitles don't matter. Where a
  split hides a "not" (a verdict's "ούτε", "δεν"), put it back on the verdict's line.
- Music, as the choices' `music` says: `library` `kind: music` `op: list` with its `query`. A long video
  takes a few tracks, changing with its mood at a myth's title (about five in 17 minutes): show the
  plan with times first, then `op: use` each. The app sets its level (steady, 24 dB under the voice), the
  game's and the effects' against the voice (`voiceOnTopDb`): don't mix them by hand. It runs through verdicts; stop it dead on a death or fail
  screen and bring it back at full on the verdict: `op: use` fades and ends on a full bar, so set those fades to
  20 to 60 ms and check that the last track reaches the end.

## 8. Chapters (automatic, last edit)

`parts` made one per myth. If anything was cut since, send its list again.
A cut this late never goes through a graphic, so it leaves the words under one, and it chops a sound
effect it meets. Afterwards compare the timeline with the one before: every graphic and sound still
there, as long as it was, on its line. Fix it all in one `propose_edit`.

## 9. Check, status and summary (automatic)

`check` and fix what it offers in automatic mode. Read each "said twice" first: a word repeated for
effect stays. Fill each "Nothing changes on screen" with a
snap zoom, `cam_punch`, sticker or cut; for each "Long stretch with no talking" speed it up
(`speed`, 2 to 4 times, a whoosh on it) or cut it, unless the game shows something. Look at the storyboard the check ends with, `status`, then sum up under
**Done**, **Looked at**, **Not heard** (the first minute, a few hits) and **Approved by you**,
then **Still open**.

## 10. Export (ask)

Ask before exporting; `preset` with this `name` and `part: "export"` gives the export steps.

## 11. Keep what worked (ask, once)

When the user is happy, ask once whether to save this as a workflow (`library` `kind:
preset`, `op: save`). Never save one unasked.
<!-- steps -->
<!-- nochoices -->
After the passes, save the user's answers as the preset's choices with `library` (`kind:
preset`, `op: set`, `set: {"choices": {...}}`).
<!-- /nochoices -->
<!-- /steps -->
