# Preset: Stickman

A faceless story told by stick figures: a made-up story, one calm narrator, and every shot acted by
the app's stick figures (the `stickman` shot maker), no camera. Stickman short is 9:16 and 30 to 58
seconds; Stickman long is 16:9 and 5 to 8 minutes. The user's agent (you) finds the idea with the
user, writes and plans the shots; the app draws the figures, moves their mouths and hands on the
voice, voices, renders and uploads.

How the figures look and move (line, head, face, pace of their poses) is the genre's `stickman`
part. It is left at the app's own until the user's reference videos set it: don't change it on
your own.

## Steps

Every step starts from the user or from you; nothing in the app runs by itself. The faceless tools
are behind `more`: call them with `tool` and `args`.

1. **The idea, with the user.** A story worth retelling: a "what if", a life lesson, a funny or
   unfair turn, a moment from history told as a story. Propose two or three, each in one line with
   its turn. Then `faceless` `op: create` with the `topic`, the `format` and `preset` "Stickman
   short" or "Stickman long". There is no research stage: the story is made up.
2. **Script.** Write it with the rules below, `faceless_script` `op: check` until nothing must be
   fixed, then `op: write`. Show the user the title, the hook and the scene list.
3. **Review.** Run the reviews as separate passes and save them with `op: review`. Fix every
   blocker, `write` again, then `resolve` the fixed findings.
4. **Voice.** `faceless` `op: voice` with `draft: true` first (free) to see the timing, then the
   real voice when the user wants it. Ask the user to listen; `acceptVoice` only when they say it
   is right.
5. **Shots.** `faceless` `op: shots` places every planned shot back to back from each scene's first
   word. Look at it with `storyboard`, change a shot's figures, poses or camera with `graphic_set`
   where it reads badly, then `faceless` `op: visuals` with `fill: true`.
6. **Sound, package, export** as for any faceless video: a bed that suits the story under the
   narration, the title and description with `publish` `op: set` and `aiDisclosure: true`. Export
   when the user says go; upload only when the user says so, private first.

# Writing rules

## The story

- One idea with a turn. Finish this sentence before writing: "[Someone wants something], but
  [what goes wrong or changes]." If it needs a second "but", it is two videos.
- The first line puts a person in a situation a stranger understands on one listen. Never open with
  a greeting, the channel's name, "in this video" or a question.
- Every sentence moves the story on. Link beats with "but" and "so", not "and then".
- End on the turn or the consequence, then stop. No summary, no asking for likes.
- Plain spoken English, short sentences, read at a steady pace. A short is one idea fully landed;
  a long has a turn every minute or so.

## Shots

Plan every scene's `shots`. Each shot is one moment the figures act:

- `what`: who does what, in plain words, naming each figure and its action: "Tom walks in and
  waves", "Ana shrugs", "Tom falls". The app acts these: wave, point, point up, walk in, walk off,
  walk, run in, run away, run, jump, sit, think, shrug, cheer, sad, angry, scared, fall, laugh,
  nod, facepalm, hands on hips, crouch. A figure with none of them talks with its hands when it
  speaks.
- `characters`: the figures in it, four at most, by the names the story uses.
- `camera`: say it only when it helps: "slow push in", "pull out", "close up" (on the first
  figure), "pan", "wide", "shaky". Leave it empty for a held camera.
- `seconds`: inside the genre's pace (2 to 4 s a shot), so the picture changes about every 3 s.
- `maker`: leave it out; the genre's is `stickman`.

What the figures do shows what the narration says; it never repeats a caption.
