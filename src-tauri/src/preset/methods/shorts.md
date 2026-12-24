# Preset: Shorts (from a take)

A vertical short (9:16) told again for shorts: the user recorded a new take, a camera video
(often with its own microphone), maybe a separate microphone file, or an AeroEdits recording,
retelling one part of the long video (one myth, one tip, one step). The take is the short's
camera, voice and captions. It goes through the same process as any recording (transcribe,
clean), then you pick the footage from the long video that shows what each sentence talks
about, so the action comes from the video while the take does the talking. Then graphics.

Step by step by default; automatic when the user says so ("auto", "no questions"): then use
the defaults below, report in one message and go on. Export still waits for the user's go.

The shorts' own tools (`media_import`, `short_from_take`, `short_footage`, `shorts`, `faces`,
`captions`) are behind `more`: call them with `tool` and `args` as shown below, straight away
(`tool` alone only repeats their arguments). This is the Shorts tab: clips cut from the video (`clips`, the Clips tab) are another
kind; never touch them here.

## 1. Project (automatic)

- `status`. The long video needs a transcript (that is how you find its footage): if it has
  none, `transcribe` it (online, the language detected; as in the Tutorial preset). The
  long video should be edited first: footage only comes from what its edit keeps.
- `status` says how many shorts are already made (`shorts`, `op: list` the default, lists
  them).

## 2. The take (ask only if unclear)

- If the user gave file paths, `media_import` them (all the take's files at once) into the
  project that is open: `{"tool": "media_import", "args": {"paths": ["<full path>"]}}`. A .aero recording folder is a take too (its camera and microphone come
  in together): import it, never `open` it or `create` a project from it.
  Otherwise the take is already in Media: `project_info` lists the media; the take is what
  the user names, else the newest imported files.
- `short_from_take` with a `title` (under 60 characters, also the file name), `media` (the
  take's file ids: the app tells the camera from the microphone; a separate microphone wins
  over the camera's own) and `idea` (one line: what the user said the take is about):
  `{"tool": "short_from_take", "args": {"title": "...", "media": ["<id>"], "idea": "..."}}`. With no
  title given, make one from that; when the user said nothing about it, name it after the
  transcript (`shorts` with `op: rename`), never after the video. Pass on what it says about lining the camera
  up with the voice; if the match was weak, tell the user to check the lip sync.
- `faces`, so the camera is framed on the face (it waits until it is found).

## 3. Transcribe and clean the take (automatic)

The same passes as the long video's cleanup, on the take short's own timeline:

- `transcribe` with the take's voice as `stream`.
- `mouth_noises` with that `stream`.
- `silence` with `short` (the short's id), `mode: gaps` and `preset: tight`: the pauses
  between the take's words. A short is cut tighter than a long video: Balanced leaves a
  pause you hear at every cut.
- `fillers` with that `stream` (after `fillers_review` if the user wants a careful pass).

Report one line per pass. The user can review each in the Shorts tab (Transcript, Jump cuts,
Mouth noises) and undo.

## 4. Read (automatic)

- `transcript_get` with the take's voice as `stream`: the take's words with ids, at their
  times on the short.
- `transcript_get` for the long video, and `chapters` if it has them, to find where it
  talks about the same thing. Its times are the video's timeline (what `videoS` means).

## 5. Pick the footage (ask)

**Only when something in the long video is related.** Often nothing is (the take tells
something the video never showed): then skip this step and the long video's graphics in step
6, say so in one line ("nothing in the video matches; the take plays on its own"), and go on.
Never force footage that doesn't show what the take says.

Split the take into beats: the hook, each claim or step, the verdict or payoff. For each beat
find the stretch of the long video that **shows** it (a beat with nothing goes without):

- Search the video's transcript for the same names and things (a place, a mission, a menu, a
  setting). Where the video talked about it is usually where it was on screen.
- Look before you pick: `frame_render` at a few seconds of the candidate (or `storyboard`) to
  check the screen shows the thing, and favour action over menus, loading screens and still
  desktop.
- Each beat gets footage as long as its words; 3 to 8 s pieces read well, and a new piece every
  sentence or two keeps a short moving. Don't reuse the same seconds twice in one short.
- Fit the footage to its words your way, per piece: `speed` (1.25-2 when the action runs longer
  than the words, 0.75 when it runs a little short), a shorter stretch (trim), or several pieces
  in a row (a jump cut through a long action). Where the footage ends before the words, the
  camera comes back by itself: don't stretch a piece to fill a gap. Footage sound is only the
  video's game or desktop sound, never its microphone.
- The hook may stay on the camera alone (the user's face sells the claim): leave it without
  footage unless the user wants otherwise.
- Not only the video: the user may give outside clips (a trailer, a news clip, B-roll). They
  go into the project with `media_import`; place them with `media` (and `mediaS`) instead of
  `sourceWord`.

Show the plan as a list: the take's words (a few), the video time picked and what it shows.
Ask for an OK or changes (automatic: go).

## 6. Dress (ask)

Graphics go on the take only once it is cut (step 3): on uncut words they play long, and the
app warns when they would. Pick graphics for the take's words too. First the **long video's
own graphics** (`graphics` lists them with where they play; `rules: false` when this conversation
has its rules already), only if one is related (none is
when step 5 found nothing): where a beat retells a part of the video that had a graphic, reuse
it (`graphic`, its id: a copy made for 9:16, its text changeable without touching the
video's). Then new ones (`template` or `library`), or one of your own: a title card on the
hook, a label per beat ("MYTH #1", "TRUE"/"FALSE" stamp, a name), news or a new feature the
video lacks.

Pick how each one shows, with its kind, before it is made (it renders once, for that):
`full` when the graphic is the point (a title card, a list to read, an end card); `screen`
(split: the face above, the graphic below) when it explains while the face keeps talking;
`overFace` (the face fills the frame, the graphic drawn over it) for a label, a stamp, a
callout or arrows, 6 words at most (the app sends more to `screen`): then write it as an overlay (no full background; the templates do this for
you as a panel at the bottom). Don't cover the face with full-frame graphics for long: keep
them short, or split. Each shows what its words say (the claim, the number, the name), not
just the topic: a demonstration where they describe an action, a card for a quote or number
(the graphics rules). Add them to the plan as a table (start, end, kind and template or own,
mode, what the viewer sees, the words it sits on); ask for an OK (automatic: go).

## 6b. Captions (automatic)

Once the take is cut, `more` with `tool: captions` and `args: {"short": <id>}` lists the
short's caption lines, numbered. Pick per line the one word that makes a viewer keep watching (a
number, a name, the twist, the verdict, the thing being warned about), never a small word
("the", "is", "and"); a flat line gets none. Shape the lines in the same call: `split` a line
that reads as two thoughts (`{"line": 3, "word": "but"}`, the word the new line starts at),
`join` a line too short to read alone (its number: it goes on the line before), `hide` a stray
word or a false start. One call: `args: {"short": <id>, "emphasis": [{"line": 0, "word":
"never"}, ...], "split": [...], "join": [...], "hide": [...]}`; line numbers are as listed
before the call. These are the short's own (undo steps); the take's text stays shared.

Camera push-ins at jump cuts are off. Only when the user asks for them: `library` (`kind:
preset`, `op: set`, `set: {"short": {"pushIns": true}}`) turns them on for new shorts; the
Inspector's Video page in the Shorts tab ("Push in at jump cuts") for one short.
Emphasis is drawn in the style's accent.
How the words come on (pop by default at 9:16) is the project's style (`library` `kind: style`).

## 7. Put it under the take (automatic)

One `short_footage` call with `op: add`, a `reason`, and every item at once: it goes in as one
undo step, listed in the Agent panel with Undo (no Accept card). Footage: `fromWord`/`toWord`
from the take, and `sourceWord` (a word id from the video's transcript where the footage
starts; it must be one the video keeps) or `videoS`; its game or desktop sound plays ducked
under the voice, `sound: false` where it distracts; `speed` as planned. Graphics: `fromWord`
(and `toWord`, else its own length) with `template`, `library` or `graphic`, `mode`, plus
`name` and `variables`: `{"tool": "short_footage", "args": {"short": "<id>", "op": "add",
"reason": "...", "items": [{"fromWord": "w-3", "toWord": "w-9", "sourceWord": "w-120"},
{"fromWord": "w-12", "template": "key-point", "mode": "full", "variables": {...}}]}}`. Report
the summary it answers in a line. Graphics play one at a time: the app refuses a call whose
graphics would overlap, and says where (nothing is added). Then: `storyboard` with `short` to look at the frames, and fix what reads badly (a mode changed
later with `graphic_set` `short` and `slot` renders that graphic again):
`graphic_set` with `short` moves (`moveToWord`, a word of the take) or lengthens (`lengthUs`) a
graphic on the short's timeline, `op: remove` with `fromS`/`toS` takes footage off. Footage and
B-roll sound share one track: if the user finds it too loud or too quiet, `op: sound` with
`volumeDb` (and `duckDb`, how far it drops under the voice).

Before you call the short done: `check` with `short`. It looks at each graphic's frames (the
face, the captions, Shorts' and TikTok's bars). Fix what it finds, or tell the user why it stays.

## 8. Export (ask)

Ask "Export the short now?". On the go: `export` with `short` (its id; `"shorts"` for every
short made from a take, never `"all"`, which exports the clips too). It is written next to
the project as "<project> - <title>.mp4", 1080x1920. Answer with the path.
