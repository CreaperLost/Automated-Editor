# Preset: Clips

Vertical clips (9:16) cut from the edited video, the app's Clips tab: you read the transcript
and pick the moments yourself (no AI key needed), the app builds each clip with the look of the
others (a split-screen base layout by default) and picks its layout sections (camera only for
the opening line and while the speaker talks without the mouse, screen only while the clicking
is busy, the base otherwise). Run it after the video's own edit, so the clips come from the
cleaned-up talk. Clips are not shorts: a short is made from a new take the user recorded
(`preset` `shorts`, the Shorts tab); never touch those here.

Step by step by default; automatic when the user says so ("auto", "no questions"): then use
the defaults below, show the picks in one message and go on. Export still waits for the user's
go.

`clips`, `faces`, `captions` and `layouts` are behind `more`: `more` with `tool` alone gives
one's arguments, with `args` it runs it (`more` `tool: clips` `args: {"op": "create", ...}`).

## 1. Project (automatic)

- `status`. Clips need a transcript: if nothing is transcribed, `transcribe` (online, the
  language detected; as in the Tutorial preset).
- `status` says how many clips are already made. If there are some, `clips` (`op: list`, the
  default) lists them; ask whether to keep them (default) or start over (`clips` `op: remove`
  with `clip`, one per clip). Shorts made from a take are never removed here.
- With a camera, `faces` (it waits until the face is found in every camera; clips centre
  each camera clip on it). Pass on a camera with little or no face found.

## 2. Read (automatic)

`transcript_get` for the speech. It is the edited video's words with their ids and times.

## 3. Pick (ask)

Ask how many (default 3, at most 5). `clips` `op: lively` lists the lines where the speaker gets
loud or reacts: good places to look first. Start from **ideas**, not stretches: one premise a viewer
gets in a sentence (a claim, a how-to, a result), then gather the words that serve it from
anywhere in the video, in the order that tells it best, hook first. One stretch is fine when
the idea sits in one place. Each clip:
- makes sense on its own, with no "as I said", "like before", "this one" pointing elsewhere;
- opens with a hook in the first sentence: a question, a bold claim, a result, "here's how to"
  (`create` with `hook: true` moves its loudest sentence (or 3 s of a long one) to the front when it has none);
- runs 20 to 60 seconds; every piece starts and ends on whole sentences, the last on the payoff;
- shows something on screen while they talk, when there is a choice;
- uses each word once, and doesn't repeat the clips already made;
- when it gathers myths or claims, mixes the answers (one true between two false, or the other
  way round), so the viewer can't guess the next, and has at least one that is really surprising
  or fun: when two are weak, add a stronger one.

Show them as a numbered list: the idea, its pieces (time in the video, first words), length,
a catchy title (under 60 characters, it is also the file name) and one line on why it works.
Ask for an OK or changes (automatic: go).

## 4. Make (automatic)

For each pick, `clips` with `op: create`, `title`, `idea`, `reason` and `pieces`
(`[{fromWord, toWord}]` in play order; one stretch can be `fromWord`/`toWord`). A gathered clip
gets its own timeline, the pieces as the video has them now. It copies the look of the clips
already made (else the project's clips preset) and picks its layout sections. Report one line per clip with its sections (`layouts` with `short`: the clip's id).
To fix a pick: `op: add` with `clip` and `pieces` plays more after it (its own cuts stay);
`op: arrange` with `clip` and `order` (piece numbers, as `list` shows them) reorders or drops
pieces;
`op: resync` with `clip` takes the video's cuts again after the video changed (each piece's; the
clip's own cuts go);
`op: range` with `clip`, `fromWord`, `toWord` makes it one stretch again; `op: rename` with `clip` and
`title`. The other tools take a clip's id as `short`. To change a clip's sections: `layouts` with `short` and `op: add`
(`sections` [{fromS, toS, layout}], seconds on the clip's own timeline; layouts like "Camera
only", "Screen only", "Side by side"), `update`, `remove` or `clear`; `op: base` changes the
split itself (e.g. {"kind": "sideBySide", "cameraFirst": false, "cameraPct": 40}). Graphics in a clip's stretch play over its whole frame; a title or
step card often reads better in the screen's part (`graphic_set` with `short` and `slot:
screen`), or `overScreen` for one meant to sit on the screen picture. Then look at each clip
once with `storyboard` and `short` (its id): a tile per scene of its 9:16 frame. Fix a section
that shows the wrong part. If the clip shows captions, shape them (`more` `tool: captions` with
`short`: the clip's id, which lists its lines): `emphasis`, per line the one word that makes a
viewer keep watching, never a small word, none on a flat line; `split` a line that reads as
two thoughts, `join` a line too short to read alone, `hide` a stray word. These stay the
clip's own: the video's captions don't change; an emphasis brought from the video that says the
opposite of the clip comes off. Then take out every graphic that is not about the clip's idea
(`graphic_set` with `short` and `remove`: from the clip only; `variables` changes one there
only). The app numbers a clip's myths 1, 2, 3 in its own order and hides captions while a graphic
shows. Last, `check` with `short`, and `fix` what it can. Then report.

## Gameplay clips (GAM-1)

When the video is gameplay (the Gaming preset, or game sound beside the voice), a moment often
has no words: give pieces by time (`fromUs`/`toUs`, edited microseconds) from `storyboard`
`board: fine` (its inputs and game sound show where the action is). Formats, each one idea:
- **Stunt attempts:** a piece per attempt, split where the game restarts; fails first, the
  landing last.
- **Two at once:** `stack` with `title` and two `pieces`, `alignUs` a moment in each (the jump,
  the shot): top and bottom play in step, the top one heard. For a race, before and after, two
  routes.
- **Myth test:** the claim, the try (pieces), then the `verdict` template (`graphic_add`) with
  the result (Confirmed, Busted), on the clip: `graphic_add` with `short` (its id) and `atUs`
  on its own timeline.
- **Ranking:** five moments counted down #5 to #1, each after the `rank` template on the
  clip (`variables`: `rank`, `total` 5, `title`), #1 the best.
Keep a game's HUD (map, health, ammo) out of the narrow frame: `frame` with `clip` (and
`piece`), `focusX`/`focusY` on the action (0-1 across and down) and `zoom` 1.2-1.8; check
with `storyboard` and `short`. Never offer to scan a video for highlights: pick from what you
see and read.

## 5. Export (ask)

Ask "Export the clips now?" (all, or which). On the go: `export` with `short: "clips"` (every
clip; never "all", which also exports the shorts made from a take) or a clip's id. They are
written next to the project as "<project> - <title>.mp4", 1080x1920. Answer with the paths.
