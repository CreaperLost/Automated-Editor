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
   microphone (`stream`). The speech alone decides: never `protect` the game sound. If a myth's
   only proof is in a stretch with no words, say where in the line.
3. **Fillers and retakes:** `fillers` cut (`kinds: ["filler", "drink"]`),
   retakes dry-run first (`kinds: ["retake"]`, `apply: false`). Shouting at the game is not a
   retake. `fillers` ends with sentences said twice in other words: read each pair, show
   the user those that mean the same, and cut the one they drop with `propose_cuts`.
   Verdicts and their recap stay.
4. **Camera punch-ins** (only with a camera): `layouts` `op: pick` with `apply: false`, then
   apply. This preset shows the camera while the player talks and the hands rest 2 s, then
   punches in on the face (`pick.paced`, 6 shots a minute), and the game alone while they are
   quiet.
5. **No mouse zooms.** The hype pass zooms on the moments instead.

## 4. When a result looks wrong (also in automatic)

Stop and ask when fillers and retakes would cut more than a quarter of the video, or a pass
reports an error. Gaps have no limit: a gameplay recording is mostly pauses.

## 5. Moments and hype (automatic, after the last cut)

As the choices' `moments` say. A cut clears the moments, so these come after every cut.
1. `moments` `op: find` (`ai: false` when the choices or the user want no paid call). Pass on
   the counts by kind in a line.
2. `moments` `op: hype`: one proposed batch (sounds, snap zooms, shakes, pop words), as dense as
   the style's `sound` (`perMinute`, `gapS`) allows. Say how many of each.

## 6. Myths (automatic, after the hype pass)

Find each myth in the transcript: where it is first said, the test, and every line that settles
it (busted or confirmed). A myth called busted, then tested again somewhere else, gets a verdict
each time ("ούτε αυτός ο μύθος ισχύει"). Look at a frame at each verdict: a stamp never covers
the player's face. The myths are the player's to pick: say so when several in a row have the same
answer or are weak, and which stronger one or other order would help; reorder only on their yes.
Every graphic brings its own sound (the answer names it): add none by hand,
except where the user wants another. Then `graphic_add` one batch (`plan: true` first, show the
board):
1. On the cut into each myth: `swoosh-title` with `title` its number (its bands hide the cut):
   it starts 0.6 s before the cut.
2. Where the myth is first said: `myth-card` with `label` its number and `title` the myth in
   a short line; `atWord` its first word (its `spoken` words fill themselves).
3. About 2 s before the settling word: `effects` `tint` until that word (`color` the good
   colour for confirmed), with `riser-short`.
4. On the settling word: `myth-verdict` (`verdict`, `result`, `label` the myth's
   number) over gameplay, or over the camera
   `check-verdict` with an `effects` `backdrop_flash` (green for confirmed, red for busted).
   Each verdict gets another `busted` or `confirmed` sound (`library` lists them by job).
5. Reactions the moments found: a `sticker` (`reaction`, one word, or a picture from `library` `kind:
   image`) at most one every 10 s, and a `snap_zoom` or `cam_punch` on jokes, fails and shocks,
   4 to 6 a minute: `cam_punch` where the camera is large, `snap_zoom` over
   gameplay, its small `box` in the corner the camera sits in, so the camera stays whole.
6. Energy: `energy-burst` (`play` open) on the first frame; one `flash-cut` a myth on a cut to a
   new place, its covered moment on the cut; `lightning` on the one or two biggest hits of the
   video; `scratch-hit` under a `check-verdict` cross. Never on a title.
7. Meme clips and B-roll: go through the whole transcript, line by line, and propose a clip for
   every line one fits, none used twice; about one a minute is normal. Two kinds:
   - A joke, a fail, a shock, or a line that can be taken literally: a reaction clip (`library`
     `kind: meme`, the user's own first; the list marks what this video has already).
   - A line that names or explains something the gameplay does not show (money, police, a
     crash, a city, waiting): footage (`source_search` `stock`: two or three plain English
     words for the picture, the best of the previews). `media_import` `stock` proposes the
     picks, then `propose_edit` `broll` places them. No Pexels key: say it is free and where
     to add it, and go on with the reaction clips.
   Show one list: the time, the words said, the clip and what it shows. Under it, the lines
   where nothing fits, each with the picture that would: that is what to add to the library
   next. Place only what the user keeps. On screen 0.9 to 1.5 s (`untilUs`), full frame, the voice
   carrying on. Never over a card, a verdict or the thing being tested; not where a sticker is.
8. Joke sounds (`library` `kind: sound`): boom-meme, boing, crowd-laugh, crickets and the like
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

- Captions are on, at most 5 words a line, centred, the word being said in gold: nothing to
  mark, unless the user wants key lines only (`settings` `area: captions` `keyLinesOnly`): then
  give an emphasis word to each myth's claim, verdict, joke, shout and question, about a third
  of the time. The game's own subtitles don't matter. Where a
  split hides a "not" (a verdict's "ούτε", "δεν"), put it back on the verdict's line.
- Music bed, as the choices' `music` says: `library` `kind: music` `op: list` with its `query`,
  pick one, then `op: use` with `atUs: 0`. It ducks under the voice (set audio
  `musicUnderSpeechDb` 12 first). It runs through verdicts; stop it dead on a death or fail
  screen and bring it back on the verdict. Name it to the user.

## 8. Chapters (automatic, last edit)

One per myth, named by its number and the myth.

## 9. Check, status and summary (automatic)

`check` and fix what it offers in automatic mode. Fill each "Nothing changes on screen" with a
snap zoom, `cam_punch`, sticker or cut; for each "Long stretch with no talking" speed it up
(`speed`, 2 to 4 times, a whoosh on it) or cut it, unless the game shows something. `storyboard`, `status`, then sum up under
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
