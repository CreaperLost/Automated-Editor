# Preset: High energy

A high-energy gameplay video, long form (16:9): the Gaming preset cut tighter, with Pop
captions and emphasis words, the camera punching in while the player talks, a music bed, and a
sound, zoom or shake on each joke, fail, win, shock and reaction. Run the steps in order, with
one line to the user after each action.
For the goal: dead time out, something new on screen every few seconds, every big moment hit.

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
- `status`, then `scan`. Tell the user the length and what the recording has. Note the game
  sound's key: the cleanup passes protect it.

## 2. Transcription (automatic)

`transcribe` the microphone only (`stream` its key), never the game sound. Default
`provider: auto`. Fix sure mishearings with `transcript_fix`; never cut them.

## 3. Cleanup, one pass at a time

The passes below, in this order, as the choices hold them (tight by default).
<!-- steps -->
For each pass ask in one line ("Gaps (tight, game moments kept): 80 pauses, 4:02 in all. Cut?
yes / gentler / skip"), always offering "do the rest automatically".
<!-- /steps -->
Automatic: `guard: true` on `mouth_noises`, `silence` and `fillers`.

1. **Mouth noises:** `mouth_noises` with `sensitivity` 0.6 (tight).
2. **Gaps between words:** `silence` with `mode: gaps`, `preset: tight`, `protect` the game
   sound. Game moments stay (`keepGameMoments`); only dead time goes.
3. **Fillers and retakes:** `fillers` cut (`kinds: ["filler", "drink"]`, `guard: true`),
   retakes dry-run first (`kinds: ["retake"]`, `apply: false`). Shouting at the game is not a
   retake.
4. **Camera punch-ins** (only with a camera): `layouts` `op: pick` with `apply: false`, then
   apply. This preset shows the camera while the player talks and the hands rest 2 s, then
   punches in on the face (`pick.paced`, 6 shots a minute), and the game alone while they are
   quiet.
5. **No mouse zooms.** The hype pass zooms on the moments instead.

## 4. When a result looks wrong (also in automatic)

Stop and ask when a dry run would cut more than a quarter of the video (the passes together more
than a third), keeps no game moment over
a long recording with game sound, or reports an error or a warning.

## 5. Moments and hype (automatic, after the last cut)

As the choices' `moments` say. A cut clears the moments, so these come after every cut.
1. `moments` `op: find` (`ai: false` when the choices or the user want no paid call). Pass on
   the counts by kind in a line.
2. `moments` `op: hype`: one proposed batch (sounds, snap zooms, shakes, pop words), as dense as
   the style's `sound` (`perMinute`, `gapS`) allows. Say how many of each.

## 6. Captions and music (automatic)

- Captions are on (Pop, emphasis words, from the style). `captions` lists the lines; give
  lines with no emphasis word one in `emphasis` (`[{"line": 3, "word": "boss"}]`).
- Music bed, as the choices' `music` says: `library` `kind: music` `op: list` with its `query`,
  pick one, then `op: use` with `atUs: 0`. It ducks under the voice. Name it to the user.

## 7. Chapters (automatic, last edit)

As the rules' Chapters say: one per mission, area, boss or big story beat.

## 8. Check, status and summary (automatic)

`check` and fix what it offers in automatic mode. `storyboard`, `status`, then sum up under
**Done**, **Looked at**, **Not heard** (the first minute, a few hits) and **Approved by you**,
then **Still open**.

## 9. Export (ask)

Ask before exporting; `preset` with this `name` and `part: "export"` gives the export steps.

## 10. Keep what worked (ask, once)

When the user is happy, ask once whether to save this as a workflow (`library` `kind:
preset`, `op: save`). Never save one unasked.
<!-- steps -->
<!-- nochoices -->
After the passes, save the user's answers as the preset's choices with `library` (`kind:
preset`, `op: set`, `set: {"choices": {...}}`).
<!-- /nochoices -->
<!-- /steps -->
