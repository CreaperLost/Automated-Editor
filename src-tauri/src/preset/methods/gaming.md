# Preset: Gaming

A story gameplay walkthrough, long form (16:9): the player's commentary cleaned up, the game's
cutscenes, dialogue and action kept, the facecam only while they talk, no zooms, no captions,
chapters at the end. Run the steps
in order, with one line to the user after each action.
For the goal: dead time out; the action and its payoff kept.

<!-- steps -->
Step by step by default; automatic (the rules' Automatically) when the user says so, at the
start or at any point ("same as last time" too). Review depth is the choices' `review` (fast
by default; thorough also reads every kept word and looks at the joins, slower).
<!-- /steps -->
<!-- auto -->
You are running it automatically (the rules' Automatically); also stop and ask when a result
looks wrong (step 4). The review is fast unless the choices say thorough.
<!-- /auto -->

## 1. Project (automatic)

- Given a recording (a `.aero` folder): `create` with the project name and `recording`.
  Otherwise work on the open project.
- `status`, then `scan`. Tell the user the length and what the recording has: the microphone,
  the game sound (the "other sound"), a camera, mouse and keyboard data. Note the game sound's
  key: the cleanup passes protect it.

## 2. Transcription (automatic)

- `transcribe` the microphone only (`stream` its key), never the game sound. Default
  `provider: auto`; `provider: parakeet` only when the user asks for a local or free English
  transcription. Tell the user it can take a few minutes, and the language it heard.
- `transcribe` lists words that mix alphabets (a Greek word written in Cyrillic or Latin
  letters, say): mishearings, not the speaker's words. Fix the ones you are sure of with
  `transcript_fix`; list the rest for the user. Never cut them.

## 3. Cleanup, one pass at a time

The passes below, in this order; each is measured right before it runs. A pass the choices
hold runs as set (or is skipped).
<!-- steps -->
For every other pass ask in one line, like "Gaps (balanced, game moments kept): 64 pauses, 3:10
in all, 41:20 → 38:10. Cut? yes / gentler / tighter / skip", always offering "do the rest
automatically".
<!-- /steps -->

Automatic: `guard: true` on `mouth_noises`, `silence` and `fillers` applies nothing that fails
section 4's rules.

**Cut or mute me only.** The cleanup setting `muteOnly` (off by default) makes every cutting
pass on the video mute only the microphone there instead of cutting: the gameplay and its sound
play on and the length stays. Use it when the user wants the whole playthrough kept ("don't cut
the game", "only remove my ums"): `settings` `area: cleanup`, `set: {"muteOnly": true}`.
<!-- steps -->
Ask once before the first cutting pass, unless the choices' `muteOnly` says: "Cut the pauses
(shorter video) or mute only you (full playthrough)?"
<!-- /steps -->

1. **Mouth noises:** `mouth_noises` with `sensitivity` (gentle 0.35, balanced 0.5, tight 0.6).
   Mutes clicks and breaths clear of words. Choices: yes / gentle / tight / skip.
2. **Gaps between words:** `silence` with `mode: gaps` and `preset` (gentle / balanced / tight).
   The speech alone decides, so quiet play and cutscenes the player doesn't talk over go too: say
   so. To keep them all, mute only the player (`muteOnly`). Before the cut, find the moments where the picture carries it with no
   words: a fall, a crash, a shot, a throw, a jump, a death screen, a myth's only proof. Look for
   them where the lines before and after set one up ("let's see", "whoa"), check frames, and show
   the user the list with times; laughs and screams stay by themselves. Look too at loud spots
   inside the planned gaps: a shout the transcript missed. Cut, then put the agreed ones back in one
   `propose_edit`: `restoreCuts` on the microphone clip before each, then `deleteRange` for the dull
   part of a long one. Look at a frame of each afterwards and say all are there.
   Choices: yes / gentler / tighter / skip.
3. **Silence from the audio (optional, off by default):** `silence` with `preset`, for when there
   is no transcript. Choices: no / yes.
4. **Fillers and retakes:** `fillers` with `review` left out (the app's review runs when a key
   is set): fillers cut (`kinds: ["filler", "drink"]`, `guard: true`), retakes dry-run first
   (`kinds: ["retake"]`, `apply: false`). Shouting at the game or reacting is not a retake.
   `fillers` ends with sentences said twice in other words: read each pair, show
   the user those that mean the same, and cut the one they drop with `propose_cuts`.
   **Before cutting a repeat or a false start:** read the line as it will sound without it (an "it is" must
   not end up about something else). Of two copies cut the one with a pause on both sides, and never cut a word that runs
   straight into the next. A joke said again, a shout and panic stay, also when the app flags them.
   Then read once more for what is left.
   Choices for the retakes: yes / skip.
5. **Camera only while talking** (only with a camera; the choices' `layouts.apply`): this
   preset picks the game alone wherever the player is quiet for 4 s or more, so the facecam
   shows only while they talk (`layouts` setting `pick.quiet`, `quietMinMs`). `layouts` `op:
   pick` with `apply: false` first: how many screen-only stretches and their total. Choices:
   yes / skip. A layout the user asks for (side by side, no camera) is `layouts` `op: base`.
6. **No zooms.** Game input is not a click on a screen to look at; skip zooms unless the user
   asks for them.

## 4. When a result looks wrong (also in automatic)

Stop and ask before running a pass when its dry run:
- would cut more than a quarter of the video (gaps between words: more than half), or the
  passes together more than half. `guard: true` checks this for you: what it applies is fine;
- keeps no game moment over a long recording with game sound (the protected key may be wrong);
- reports an error or a warning.

## 5. Captions (automatic)

Walkthroughs have no captions unless the user asks: if `status` shows them on, `settings`
`area: captions`, `set: {"enabled": false}`.

## 6. Graphics (ask)

The choices' `graphics.apply` decides (default false: skip, and say so in a line). If the user
wants some, follow the `graphics` rules: few, never over gameplay the viewer must see.

Reaction clips (`library` `kind: meme`: the user's own; skip this when it lists none): go through the whole transcript
and propose one wherever the player jokes, fails or is shocked in a quiet stretch of play, none
used twice, with the time, the words said, the clip and what it shows, then the moments where
nothing fits; place only the ones the user keeps, 0.9 to 1.5 s each (`untilUs`). None in a
walkthrough with nothing funny in it.

## 7. Chapters (automatic, last edit)

Write the chapters as the rules' Chapters say: one per mission, area, boss or big story beat,
named for the viewer ("The bank job", "Boss: the Warden").

## 8. Check, status and summary (automatic)

Run `check` and fix what it offers in automatic mode, otherwise list and ask. Look at the
storyboard it ends with, then `status`, and sum up under **Done** (each pass with seconds cut or muted, length from → to),
**Looked at**, **Not heard** (joins to play first: the first minute, each retake cut, a few
kept game moments) and **Approved by you**. Then **Still open**. A kept game moment you are
unsure of (radio, menu music or story?): a `slice` of it, if you can hear files.

## 9. Export (ask)

Ask before exporting; `preset` with this `name` and `part: "export"` gives the export steps.

## 10. Keep what worked (ask, once)

When the user is happy, ask once whether to save this as a workflow for the next playthrough
(`library` `kind: preset`, `op: save`). Never save one unasked.
<!-- steps -->
<!-- nochoices -->
After the passes, save the user's answers as the preset's choices with `library` (`kind:
preset`, `op: set`, `set: {"choices": {...}}`) in the shape of this preset's choices.
<!-- /nochoices -->
<!-- /steps -->
