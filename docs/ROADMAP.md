# Roadmap

The work left to do, in order. Built behavior is in [Architecture](architecture.md) (the features
built since 21 Nov are in [one list](architecture.md#features-built-since-21-nov)); settled scope is
in [Product](product.md); measurements and acceptance runs are in [Verification](verification.md).
Keep existing IDs. Every past bug is fixed; [gap.md](gap.md) lists them by ID.

For implementation PRs, run the touched checks and `scripts/test-all.sh` where supported, and mock
paid services. George's priority questions are in [HANDOFF](HANDOFF.md#questions-for-george).

<a id="style-copying"></a>
## First: copying styles from videos

George, 7 Dec: perfecting copying the style of videos he gives comes first. Build these in this
order; each needs the ones above it. KIT-1, KIT-2 and KIT-4 (built) are the shapes the copy is
saved in.

| # | Item | Why here |
|---|---|---|
| 1 | [RES-5](#res-5) Research notes in layers | Built 8 Dec. Every later step reads research through it. |
| 2 | [RES-3](#res-3) Cut and transition finding | Built 8 Dec. Shot timing and transitions. |
| 3 | [RES-4](#res-4) Zoom and pan measuring | Built 8 Dec. Motion measured, not judged by eye. |
| 4 | [KIT-3](#kit-3) Options | Built 8 Dec. Step 6 of copying: variants that make it George's own. |
| 5 | [KIT-10](#kit-10) Copying a style, in seven steps | Tools built 8 Dec. The core: measure, rebuild, side-by-side board. Its first run is KIT-5 on George's shorts references. |
| 6 | [KIT-7](#kit-7) Caption looks built into the app | Built 8 Dec. The app must be able to draw the caption looks it copies. |
| 7 | [KIT-6](#kit-6) The agent builds from parts | Built 8 Dec but for its EVAL-1 acceptance runs. Edits use the copied style's graphics. |
| 8 | [RES-6](#res-6) Captions read from frames | Built 8 Dec (measured, not OCR). A measure RES-2 needs. |
| 9 | [RES-7](#res-7) Music and effects under the voice | Built 8 Dec (measured, no split model). A measure RES-2 needs. |
| 10 | [RES-2](#res-2) Edit like a researched video | Built 8 Dec as a drafted preset (one video). Copies the editing (pace, zooms, captions, graphics timing) as a preset part. |
| 11 | [GFX-10](#gfx-10) Camera-move rules | Built 8 Dec (method and graphics skill text). Copied zooms keep one clean move each. |
| 12 | [KIT-12](#kit-12) A picture board of the proposed graphics | Built 9 Dec. He sees each graphic before it is added, not only a table. KIT-13's reasons show on its tiles. |
| 13 | [KIT-13](#kit-13) Scene playbook: graphics copied by their reason | George, 8 Dec, decided: reasons first (the job a graphic does and what in the words calls for it), saved graphics as examples under each reason. Copies the creative judgement, not only the look. |

Only when a reference needs them: [KIT-11](#kit-11) (3D). [LAY-5](#lay-5) (graphics behind
the person) is built 8 Dec. Not part of copying: KIT-9 (look check at the start of a video) and
KIT-8 (intake from HTML folders and skill templates), both built 8 Dec.

## Next: STY-2 shorts style

<a id="sty-2"></a>
**STY-2 — Finish the portrait variant from George's references.** The style fields, My library
long-form style, reference proposals and sound set are built. GFX-8 is complete. Step 4 is the
remaining work, waiting for shorts references; it is not a request to rebuild the style system.

1. Break down the references into palette, typography, motion, useful graphic kinds and what
   to leave out. Keep the breakdown in the style.
2. Add portrait motion rules, kinds and linked library examples to the same style. Check fonts
   and files. The current style sound set remains opt-in; the first cues were judged weak.
3. Try one representative graphic on the 25 Oct take with the real face, captions and audio.
   The over-face placement tradeoff is settled (George, 22 Nov): captions and low panels may
   sit over the mouth to clear platform UI. Show the sample before building a full set.
4. Compare relevance, readability at phone size, timing and coherence. George must want to keep
   it. Then test another topic/aspect ratio and rerun EVAL-1 for workflow or quality changes.

The existing Style panel can start reference intake. The richer motion/kinds/examples fields
are available through the tools; dedicated editor lists for all these fields are still absent.

Candidate references (7 Dec, [skills for videos](skills-for-videos.md)): Lightbox, Eclipse and
Motion Graphics V3 (talking-head shorts with words, shapes and clips behind the person), Graphite
and Skylight (captions with one coloured word, a card or B-roll every few seconds). George picks.

7 Dec: STY-2 is now built as the first style in the four-part shape (KIT-5 below), so its
sample tests the new design too.

## Next: graphics in four parts (KIT)

<a id="kit"></a>
**Why (George, 7 Dec: "our app lags behind creativity and nice looking graphics").** Six
Claude-editing courses were compared with AeroEdits (Cooperson, Saraev, Ben AI, Jack Cole,
Koussay Alabed, Joseph on Kallaway). Their split matches ours (preset = what to do, style =
design system), and their render path, checks and undo are weaker. Their graphics are better
because the agent adapts many graphics in a chosen look and the user picks between options. Ours
fills 23 templates that each mix structure with one neutral look, and a style can change their
colours and speed but not how they move.

**The design (George, 7 Dec).** Graphics are built from four independent parts that join like
Lego. A part touches another only through a published contract: a graphic never names a colour,
a font or an ease, only a role or a verb.

| Part | Decides | The contract a graphic uses |
|---|---|---|
| **Colours** | The palette | Roles, not hex: `ground`, `surface`, `ink`, `muted`, `line`, `accent`, `accent-2`, `on-accent`, `good`, `bad`, each in a light and a dark set; a video uses one set throughout (George, 7 Dec) |
| **Type and surface** | Fonts, type scale, weights, tracking; corners, borders, shadows; textures and grounds (grain, halftone, dot grid, spotlight, vignette) | `--type-*`, `--surface-*`, `--ground` |
| **Motion** | The feel: eases, durations, distances, blur, overshoot, stagger | Verbs from one helper script: `enter`, `exit`, `reveal` (text), `emphasize`, `stagger`, `count`, `draw` (lines), `turn` (3D, a phone spin), `idle` (a slight float). A motion pack implements every verb ("calm", "snappy", "kinetic") |
| **Graphics** | Structure and choreography: a card, three cards, a chat, a phone spin, an orbit, a count-up… | Its layout, what moves and in what order (in verbs), its content variables, and how it lays out at 16:9, 9:16 and in a split part |

The graphic owns choreography; the motion pack owns feel (a phone spin decides that the phone
turns and when; "snappy" or "calm" decides how). A **style** stays the saved combination: one
palette, one type and surface, one motion pack, and the graphics it prefers for each kind. Any
one part can be swapped ("Kallaway graphics, my colours, calm motion"). One video still wears
one style (GFX-5). A graphic may keep a signature colour or move, marked as such, so the agent
and the gate know it won't follow a swap.

**Formats are a context, not a part.** Long-form, shorts and clips change how much, where and
how big, never what a graphic is.

| | Long-form | Shorts | Clips |
|---|---|---|---|
| Source | The recording | A fresh take | Cut from the long-form |
| Shape | 16:9 | 9:16 | 9:16 |
| How many, where (preset part) | About one a minute, full or overlay, the screen stays visible | Dense, mostly full, split or over-face, a hook graphic first | The long-form's graphics in that stretch, re-laid at 9:16; a hook if asked |
| Scale (style's portrait settings) | 1× | Bigger type, more energy | As shorts |

Every graphic declares its 16:9, 9:16 and split-part layouts, so a clip reuses a long-form
graphic without remaking it. Slots, split boxes and `portrait` multiples already exist.

| ID | Work and acceptance | Size |
|---|---|---|
| <a id="kit-1"></a>KIT-1 | **The contracts.** Built 7 Dec; see [Architecture](architecture.md#kit-1). | M |
| <a id="kit-2"></a>KIT-2 | **The matrix gate.** Built 7 Dec; see [Architecture](architecture.md#kit-2). | M |
| <a id="kit-3"></a>KIT-3 | **Options for the first sample, or when asked** (George, 7 Dec). `graphic_add` `options: 3` makes three stills (one of them unusual): other graphics for the moment, or the same graphic in another palette or motion pack (cheap, nothing rebuilt). `frame_render` `options: true` shows them numbered in one board; George picks by number (`graphic_set` `use: true`); the rest follow the pick with one version each. A pick joins a style only on his yes (`library_save`). Acceptance: board readable at phone width, under a minute to render; unpicked versions kept (GAP-032). Built 8 Dec; see Architecture. | S-M |
| <a id="kit-4"></a>KIT-4 | **The 23 templates on roles and verbs.** Built 7 Dec; see [Architecture](architecture.md#kit-4). | L |
| <a id="kit-5"></a>KIT-5 | **First real style: STY-2 shorts.** From George's shorts references: a palette, a type and surface, a motion pack, `design.md`, and 8–12 graphics across its kinds; one sample on the 25 Oct take through KIT-3's options. Acceptance: George keeps the sample, then a full short. Needs his references (STY-2). | M |
| <a id="kit-6"></a>KIT-6 | **The agent builds from parts.** Graphics skill and methods: per moment pick the kind's graphic, fill it, set its format layout; a new graphic only on roles and verbs. `graphic_add` items take `kind`. The holding-back lines leave the shared skill; how many graphics and where is a preset part per format (`graphics.perMinute`, `graphics.fullScreenShare`, allowed placements), Tutorial staying at about one a minute. Clips reuse the long-form's graphics at 9:16. Acceptance: EVAL-1 tutorial no worse on corrections and cost; one short in a non-App style uses the style's graphics for at least 80% of its graphics. Built 8 Dec (`kind` on `graphic_add`, the counts as preset choices, the skill lines); the EVAL-1 runs and allowed placements are left; see Architecture. | M |
| <a id="kit-7"></a>KIT-7 | **Caption looks built into the app** (George, 7 Dec). Captions stay app-drawn, live in the preview, no renders. Add to `CaptionStyle`/`CaptionsLook`: slide up with blur and fade, one or two words at a time, one bold or larger emphasis word, stacked lines of different sizes, a pill behind the emphasis word. Captions take their colours from the palette's roles and their timing from the motion pack's numbers, so they swap with the style. Acceptance: each matches between preview and export (`gpu_cpu_*` test) and passes the caption checks (contrast, words a second). Built 8 Dec, stacked lines of different sizes included; see [Architecture](architecture.md#kit-7). | M |
| <a id="kit-8"></a>KIT-8 | **Intake into parts.** `library` `kind: style` `op: kit` from (a) references, measured when RES-2..5 exist and by eye until then; (b) a folder of HTML graphics George likes; (c) a skill's templates (Lightbox, Graphite, Skylight). The agent converts each (hex → roles, fonts → type tokens, tweens → verbs; what can't convert becomes a signature mark) and proposes the palette, type and motion pack it found. Each graphic goes through KIT-2; failures come back as a list. Imported graphics stay George's own and are never bundled (their licences are unknown; bundled things must allow commercial use). Acceptance: a folder of 10 HTML graphics converts with every one passing or listed with its reason. Built 8 Dec as `library` style `op: kit` (see architecture): the measuring and the per-graphic list; the converting is the agent's, with the graphic tools. Left: a run on a folder George picks, and references (a) through RES-2's measures. | M |
| <a id="kit-9"></a>KIT-9 | **Look check at the start of every video** (George, 7 Dec: "every video"). Before the first pass, one message with one board and three picks, the saved ones selected so "go" answers it: the **preset** (with its saved choices in a line), the **style** (up to 3 candidates) and the **colour set** (light or dark). The board shows, per candidate, one numbered frame of this video: its frame dressed in the style, a caption line from its transcript, 2–3 of the style's graphics filled with its own words, and a 9:16 thumbnail, light and dark side by side. Motion: one short sample clip of a graphic for the user (the agent does not watch it). Also in the app's Style panel. Every method starts with it (tutorial, shorts, clips, faceless); in automatic mode too, since nothing else is asked. Acceptance: the board for 3 styles renders in under a minute and reads at phone width; EVAL-1 shows the agent asks it once and never again in the run. Built 8 Dec as `library` style `op: look` and the rules' "The look check" (see architecture): 13 s for 2 styles on the smoke recording. The Style panel has it too (the grid button by the style's name). Left: the sample clip of a graphic moving, and the EVAL-1 run. | M |
| <a id="kit-10"></a>KIT-10 | **Copying a style, in seven steps.** A method (`preset` part or graphics skill page) that turns references into the four parts: (1) collect (`video_research`, files); (2) find the graphics: dense frames every 0.5–1 s, each graphic stretch named with a kind; (3) measure: colour roles sampled from frames, fonts matched by rendering candidates to the measured text width, corners, shadows and grounds, motion numbers fitted from tracked elements (RES-3/4), music level under the voice; (4) a scene-type table (kind, design, motion, when, why); (5) rebuild 3 signature graphics and show reference and copy side by side at the same moments in one board; (6) variants to make it George's own (palettes, font pairings, motion packs) through KIT-3; (7) grow 8–12 graphics through KIT-2 and save with references, `design.md` and breakdown. Every number it writes says where it was measured; a guess is marked a guess. After each video, picks and fixes become proposed rules for `design.md` that George accepts (LOOP-1), never silent. Acceptance: one reference video copied; George judges the side-by-side board and keeps the style. Takes in KIT-8a and RES-2. Tools built 8 Dec (the steps in `library` `op: propose`, `video_research` `colours` and `compare`); see Architecture. The acceptance run is KIT-5. | L |
| <a id="kit-11"></a>KIT-11 | **3D in the four parts.** 3D graphics take materials from the palette's roles, a 3D finish from type and surface (clay, glass, metal, flat-shaded) and camera moves from the `turn` verb, so they swap like any graphic; the matrix gate covers them. Four to six more 3D graphics: a hero object at the centre, cards orbiting, floating icons, an isometric diagram, a globe. Objects come from a small CC0 model library (Poly Haven, Kenney, Quaternius; licence kept per model, like the image library) or are built in code. The graphics skill gains the three.js mistakes list (colour space, post-processing order) with GFX-10. Acceptance: each passes KIT-2 on software GL; George judges one in a real video. Wait for George's GFX-9 verdict on the two existing 3D graphics first. | M/L |
| <a id="kit-12"></a>KIT-12 | **A picture board of the proposed graphics** (George, 8 Dec: others show the graphic proposed, not only when and how). Today the agent proposes graphics as a text table (start, end, kind, what the viewer sees, the words) and George first sees a graphic once it is on the timeline. Instead, `graphic_add` `plan: true` also draws each planned item as one still at its fullest moment, over the video's own frame at that time, in the project's style and the video's shape, and returns one numbered board: per tile the still, its time, the sentence it goes with, its kind and (with KIT-13) its reason. Nothing is added. George answers by number ("yes", "drop 3", "5 as a chart"); the agent then adds the kept ones in one `graphic_add`, the stills reused, not rendered again. A new graphic the agent writes is drawn from its draft file; a library or template one is filled with its variables. The method's graphics step and the graphics skill show the board instead of the table. Each tile also says how long that graphic takes to render, and the board's total (from the 3D documentary guide's render budget, 8 Dec). Acceptance: a board of 8 graphics renders in under a minute and reads at phone width; adding after the board renders nothing twice; EVAL-1 shows the agent proposes with the board. Built 9 Dec (see [Architecture](architecture.md#kit-12)): 8 in 17 s; left: "own" graphics drawn from a draft, KIT-13's reasons, the EVAL-1 run. | M |
| <a id="kit-13"></a>KIT-13 | **Scene playbook: graphics copied by their reason** (George, 8 Dec; he chose reasons first over graphics first). Copying today (KIT-10) takes the look and rebuilds a few graphics; why each graphic is there is one column (step 4) that nothing later reads. Make the reason the centre of a copied style. (1) In KIT-10's step 4, read every graphic stretch of the reference as an editor would: its **job** for the viewer (show the thing named, make an idea concrete, compare, count, pin a number, signpost a part, recap, prove with a quote or screenshot, a joke, bridge two sections), its **trigger** in the words (a number, a list starting, "imagine", a claim, a new topic), its **timing** against speech (on the word, before it, the whole sentence; how long), and what the video **never** does. Plus the video's **rhythm** (graphics a minute, share full screen, where they cluster) and its **running devices** (a diagram that grows, a recurring character, a colour that always means one thing). (2) Save these in the style as its playbook: a short list of scene types, each a job and trigger first, then look and motion, with 2–3 timestamped examples from the reference; the style's saved graphics hang under the scene types as examples (`kinds` become scene types). The playbook is the style's, never a preset's (per-preset references were turned down). (3) When editing, the agent reads the transcript and marks where each scene type's trigger fires before picking any graphic; it fills a saved example when one fits and writes a new one from it when the moment needs something else. (4) A comparison of plans, not pixels: the reference's graphics timeline beside ours by job, rhythm and triggers missed or forced. Acceptance: one reference copied with its playbook; on a new video of George's, the plan's jobs and rhythm match the reference's, and George keeps the KIT-12 board. Changes KIT-10's steps 4 and 7 and KIT-6's picking. The rhythm takes the shot-type mix and shot length from [RES-8](#res-8). Tools built 9 Dec (see [Architecture](architecture.md#kit-13)); accepted 9 Dec: Ben AI guide against his airdrops video, George kept all 26 graphics on the board. | L |

Order: KIT-1, KIT-2 and KIT-4 are built; the rest follow [copying styles](#style-copying)
(KIT-3, KIT-10 with KIT-5 as its first run, KIT-7, KIT-6), then KIT-9, KIT-11 and KIT-8. Related and separate: RES-3..5 (measuring tools KIT-10 uses),
LAY-5 (graphics behind the person), GFX-10 (camera-move rules, which fit the `turn` verb).

**Decided by George (7 Dec).** Four independent parts that join through contracts. Captions
are built into the app (KIT-7). Three options for the first sample, or when asked (KIT-3). The
preset, style and colour set are asked at the start of every video, even when saved (KIT-9);
the preset's other saved choices still run without asking.

**Choices I made (Claude, 7 Dec).** Type and surface is a part of its own (fonts, corners and
textures are neither colour nor motion). Choreography belongs to the graphic, feel to the motion
pack. Parts live in the existing styles store; graphics stay in the library. How many graphics
and where is a preset part per format; scale at 9:16 stays in the style. We ship parts (3
palettes, 3 motion packs, 4 grounds) rather than whole extra styles, so the "second kit"
question is gone. Options are stills.

**How it builds on earlier work.** It finishes what GFX-5, STY-2 and GFX-8 started: GFX-5's
note that good creators give the agent a reference board, a brand kit and a prompt per graphic
(deferred 23 Oct until researched: this is that research); the look tokens and `--brand-*`
variables (the first contracts, now complete); STY-2 step 1's kinds, examples, references and
breakdown; `op: propose` (KIT-8a's start); "My library" (George's 4 graphics), converted in
KIT-4; GFX-8's sample clip, frame checks and gate (KIT-2 extends it); `graphic_templatize` and
`library_save`; GFX-4 versions (KIT-3's options); `restyle`; RES-1 (reference intake).

**One colour set per video (George, 7 Dec).** A palette has a light and a dark set, but a video
uses one of them throughout (GFX-5's one look), unlike Kallaway and Cooperson, who alternate.
Variety inside a video comes from the graphics and the motion, not from flipping the background.

## Next: from the 7 Dec skills research

Ideas taken from [skills for videos](skills-for-videos.md); sizes as below.

| ID | Work and acceptance | Size |
|---|---|---|
| <a id="lay-5"></a>LAY-5 | **Graphics behind the person.** A graphic slot drawn above the camera's room and under the person, from FX-1's matte, so words, shapes and the user's clips stand behind the head (Lightbox, Eclipse, Motion Graphics V3). Works with the `presenter` layout (LAY-4) and the camera filling a short. Preview and export the same in wgpu and the CPU path; the graphic check knows the person covers part of it. Acceptance: one STY-2 sample on the 25 Oct take that George keeps. Built 8 Dec as a graphic's `behindPerson` effect (see [Architecture](architecture.md#lay-5)); left: that sample. | M |
| <a id="res-3"></a>RES-3 | **Better cut and transition finding for research.** Built 8 Dec; see [Architecture](architecture.md#res-3). Left: the hand count on 3 real videos within 10% (checked so far against `scdet` and frame sheets). | S-M |
| <a id="res-4"></a>RES-4 | **Zoom and pan measuring for research.** Built 8 Dec; see [Architecture](architecture.md#res-4). | M |
| <a id="res-5"></a>RES-5 | **Research notes in layers.** Built 8 Dec; see [Architecture](architecture.md#res-5). | S |
| <a id="res-6"></a>RES-6 | **Captions read from frames, for research** (George, 7 Dec, for copying styles). Find the caption text on research frames (OCR) and report per caption line: position and size as a share of the frame, words on screen at once, line count, fill and outline colours, the emphasis word's colour or box, and when words appear against the transcript's word times (word by word, by phrase, or all at once). Kept in the research notes so KIT-10 and RES-2 map it onto `CaptionStyle`. Acceptance: on one of our own exports with known captions, position, words at once and emphasis colour come back right. Built 8 Dec without OCR (the agent reads the words from sharp frames); see Architecture. | M |
| <a id="res-7"></a>RES-7 | **Music and effects under the voice, for research** (George, 7 Dec, for copying styles). Split the research audio into voice and the rest, then report the music level under speech and in the gaps (how much it ducks), where music starts, stops or changes, and short non-voice hits (sound effects) with their times next to the cuts and graphics found by RES-3. The split model must allow commercial use and downloads on first use like the other models. Acceptance: on one of our own exports with a known music level and placed sounds, the level is within 3 dB and the sounds are found. Built 8 Dec without a split model (see architecture); left: where music changes (only where a bed plays), and a split model if levels under speech prove too rough on real videos. | M |
| <a id="fcl-11"></a>FCL-11 | **Depth camera on stills.** A still (drawn by FCL-6, a screenshot or the user's picture) gets a depth map and a slow 3D camera push in HyperFrames, instead of a flat pan and zoom (cinematic-skills `still-to-film`, Clay Atlas). Depth Anything V2 **Small** only: Base and Large are non-commercial. Downloaded on first use like the other models. Acceptance: passes the graphics gate; George judges one faceless short. Built 8 Dec (see [Architecture](architecture.md#fcl-11)): the `picture` part passes the gate; left: George's look at a faceless short. | M |
| <a id="fcl-12"></a>FCL-12 | **Free local draft voice.** Kokoro (Apache-2.0, about 120 MB) as a second narration voice for faceless videos, so timing and visuals can be checked before a paid take. Text to speech only; this is not the paused re-voicing of George's voice. Acceptance: a faceless short runs end to end on it with no key; George says whether it is good enough for drafts only or more. Built 8 Dec as `voice` `draft` (see [Architecture](architecture.md#fcl-12)); left: the end-to-end short and George's listen. | M |
| <a id="fcl-13"></a>FCL-13 | **Hook and payoff check.** The faceless script review says whether the ending answers the opening question, and flags it when not. Built 8 Dec: the attention review's `payoff` and a script-check note (see [Architecture](architecture.md#fcl-13)). | S |
| <a id="gfx-10"></a>GFX-10 | **Camera-move rules in the methods.** From cinematic-skills `shot-director`: one main move per zoom or 3D graphic with a start, end and speed; never zoom and move together by accident; hold still when unsure; in 9:16 prefer tilts and depth to sideways pans. Plus a few three.js mistakes for GFX-9 graphics (post-processing pass order, colour space). Short text in `preset/methods` and the graphics skill; agent text stays small. Built 8 Dec: the tutorial method's zoom step (in once, a calm follow, out once; close zooms merge; still when unsure) and the graphics skill's 3D paragraph (one main move, no turn and push together, tilt or push in depth in 9:16, sRGB output, RenderPass first and OutputPass last). | S |
| <a id="qual-8"></a>QUAL-8 | **First-run self-test.** One call (MCP and `aeroedits do`) renders 4 s of the built-in fixture with a caption and a graphic and returns the contact sheet, so an agent on a new machine knows FFmpeg, the GPU path and the graphics runtime work before a real edit. Every Drive skill ends its setup this way. Built 8 Dec as `status` `selfTest: true` (see [Architecture](architecture.md#qual-8)); the installed skill asks it once on a new computer. | S |
| <a id="gam-1"></a>GAM-1 | **Gaming short formats (gaming milestone, after shorts).** From Niche Machine: per-clip framing (`focus`, `focus_y`, `zoom`) to keep burned-in game UI out of 9:16; two clips stacked and lined up on one moment; stunt attempts split at restarts, fails first, the landing with a slow replay; myth tests with a verdict card; a 5-to-1 ranking. Not its "moments" scan: George turned down a gaming highlight finder. | L |

## Next: from a 3D documentary workflow (8 Dec)

Ideas taken from a Kreelux guide to making 3D documentaries with Claude and Blender (George, 8 Dec: "could help with faceless videos and more"). Its Blender scenes, paid voices and overnight renders are not for us; its planning and checks are. The facts table, word timings, loudness, captions and the AI label already exist (FCL-2, FCL-3, PUB). Its style gate is KIT-12; naming a shot type per shot is KIT-13.

| ID | Work and acceptance | Size |
|---|---|---|
| <a id="res-8"></a>RES-8 | **Shot types counted, for research.** From RES-3's shots, sort the reference's shots into a few types (talking head, screen, full-screen card, number or word card, map, picture, diagram, b-roll) and report per type its count, share of the running time and average length, plus the video's average shot length. Kept in the research notes; KIT-13's playbook takes the mix and FCL-14 the pace. The agent names the types from the frame sheets; the app does the counting and timing. Acceptance: on one of our own exports with known graphics, the counts and lengths come back within 10%. Built 9 Dec as `video_research` `op: shots` (see [Architecture](architecture.md#res-8)); checked on a made video of known cuts. | S-M |
| <a id="fcl-14"></a>FCL-14 | **Pace from the copied style.** `faceless/visuals.rs` flags more than 12 s with no visual change, a fixed number. When the project's style has a measured shot length (RES-8), the check uses it instead (flag a stretch longer than about twice the reference's average); with none it keeps 12 s. The guide aims at a new picture every 6–8 s. Acceptance: a test where a style with a 4 s average flags a 10 s still and the App style does not. Built 9 Dec: the shot length comes from the style's KIT-13 playbook (`from`, its research); at least 2 s. | S |
| <a id="fcl-15"></a>FCL-15 | **Story shape checks.** In the faceless method and the script check (beside FCL-13): each chapter opens a question in its first 10 s and the next chapter answers it or opens the next; a re-hook near 2:00 and at the middle of a long video; a word budget per chapter at the voice's words a minute (about 140) so the length is known before the voice. Code checks what it can (a question in the opening lines, a re-hook line near those times, words against the target length); whether a line works is the agent's. Notes only, never a refusal. Acceptance: a test script with a chapter that opens no question and runs 40% over its budget gets both notes. Built 9 Dec ([Architecture](architecture.md#fcl-15)). | S |
| <a id="snd-10"></a>SND-10 | **A sound's peak on the moment.** When sounds are asked for (they stay opt-in), a graphic's or cut's sound effect is placed so its loudest point lands on the action word or the cut, not its start. Each sound file gets its peak time measured once (stored with the library sound); built-in whooshes already start early by a fixed amount, which this replaces. Acceptance: a test where a sound whose peak is 180 ms in is placed 180 ms before its word, and the mixed peak falls within one frame of the word. Built 9 Dec ([Architecture](architecture.md#snd-10)). | S |
| <a id="fcl-16"></a>FCL-16 | **Picture licences and recreation labels.** Images found on the web for a faceless video (FCL-6 intake) keep the licence read from that file's own page (public domain, CC0, CC BY with its credit), never from a search result; anything else is refused. Credits for CC BY go into the description at release (PUB). A generated or rebuilt picture standing in for a real one (a person, a place, a document) carries a small on-screen label ("Recreation" or "Illustration") through a graphic slot. Acceptance: a test that refuses an image with no licence on its page, a release whose description lists a CC BY credit, and a labelled recreation in a frame. Built 9 Dec ([Architecture](architecture.md#fcl-16)). | M |

## Next: faster, stronger noise removal

From the 7 Dec comparison with ClearerVoice-Studio (MossFormer2) and its rivals. George's rule:
fast first; CPU is fine when it is light.

| ID | Work and acceptance | Size |
|---|---|---|
| <a id="snd-9"></a>SND-9 | **DeepFilterNet3 as the noise model.** A third `noiseModel` value beside RNNoise (SND-5), the default when noise reduction is on; RNNoise stays as the cheapest. DeepFilterNet3 (MIT or Apache-2.0, code and weights; 48 kHz; about 2M parameters) runs on its own Rust runtime (`libDF` on `tract`), so no ONNX Runtime, no download and no GPU; not on crates.io, so pin the v0.5.6 git tag or vendor it. Same pipeline as SND-5: once per speech file, split across cores with overlap, every frame kept, mixed back so noise falls by the track's dB at most, cached for preview, export and the analyses. Plus an `#[ignore]` probe on a real recording that times DeepFilterNet3, RNNoise and MossFormer2_SE_48K (ONNX, CUDA/DirectML) and writes A/B files. Acceptance: a 10-minute recording cleans in under 30 s on George's PC; George prefers it to RNNoise by ear; MossFormer2 is added only if he hears it is clearly better. Not now: Sidon and UniPASE (slow, for bad rooms), NVIDIA RE-USE (non-commercial). Built 8 Dec (see [Architecture](architecture.md#snd-9)): 7 minutes of stereo in 10.5 s here; vendored, no MossFormer2 probe (ONNX download). George's A/B by ear: approved 8 Dec, done. | M |

## Next: panel tidy

<a id="ui-13"></a>
**UI-13 — Revamp the look of every panel** (George, 7 Dec). The October revamp restyled the window,
header, timeline and dialogs; the dock panels grew one by one since and each looks and behaves
differently (long single columns, help paragraphs, inline Advanced sections, one item per line).
UI-9..12 below are the first panels done this way; this item is the rest and the shared parts.

1. **Look: the `output/ui-review/` mockups** (George, 7 Dec: they look "a lot better than the
   actual application"). Style only, not specs: features stay as built. What to take from them:
   14 px labels, 16 px transcript text, 12 px at the smallest; 36–40 px click targets; tabs with a
   teal underline; big segmented presets (Gentle, Balanced, Tight); media as thumbnail cards with
   the length on the picture; numeric fields beside sliders; folded sections with a chevron; a
   summary line in amber ("12 pauses selected · 18.4s shorter") above the list; list rows of
   checkbox, time, length, play and Keep; Before/After with a waveform for a cut; the Apply bar
   with Cancel and "Undo available"; one colour per meaning (teal action and selection, indigo
   video, emerald audio, amber suggestion, rose removal, violet captions); key hints in the
   status bar. The mockups are on George's disk only (git-ignored): a cloud session asks for them
   or works from this list. One board of three panels in this look goes to George before code.
   Board made 8 Dec (`output/ui-review/ui-13-board.png`: Inspector, Mouth noises, Chapters);
   George said go the same day.
2. **Shared panel kit** in `front-end/src/components/ui/`: a panel top bar (the main action and the
   one or two settings used every time), a settings popover (the rest, with help as tooltips),
   a dense list row (time, label, value, actions on hover) with the same keys everywhere (up and
   down move and seek, Space selects, Enter plays, Delete removes), a card grid with previews,
   an empty state of one line and one button, and a sticky bottom bar for Apply.
3. **Every panel on the kit:** Transcript, Inspector (and Style), Media and its pages, Zoom,
   Chapters, Agent, Jump cuts, Mouth noises, Joins, Search, Shorts, Look, Production, Export page.
   Behaviour stays; only layout, density and look change.

Acceptance: every panel's main job takes no scrolling at the default dock size; no panel opens
with a help paragraph; `npm run screenshots` shows every panel at phone and desktop width, and
the board of before and after goes in the PR. Size L, done panel by panel in several PRs.
Steps 2 and 3 built 8 Dec (see [Architecture](architecture.md#ui-13)); checked in the browser
preview at 1440×900. Left: `npm run screenshots` needs Playwright, which this computer lacks.

| ID | Work and acceptance | Size |
|---|---|---|
| <a id="ui-9"></a>UI-9 | **Sounds, Music and Images under the Media tab** (George, 7 Dec). The Media panel's page switch (`MediaPanel.tsx`, now Media and Graphics) gains Sounds, Music and Images; their own dock panels go (`dockLayout.ts`: the panel list, the default and shorts layouts, and the code that adds missing panels to a saved layout). The pages keep what they do now (search, preview, licence, add to the timeline). Acceptance: the dock shows no Sounds, Music or Images tab; each is a page of Media; an old saved layout opens without them; `npm run screenshots` shows each page at phone and desktop width. Built 8 Dec (see [Architecture](architecture.md#ui-9)); checked in the browser preview with an old saved layout. | S |
| <a id="ui-10"></a>UI-10 | **Jump cuts panel with less clicking and scrolling** (George, 7 Dec). Today (`JumpCutsPanel.tsx`) two signpost rows, help paragraphs, the amount, sources and an inline Advanced section all sit above Find, and the list of cuts sits below them, so every run scrolls past the settings. Redesign: one top bar holding the pass (silence or gaps), the amount and Find; sources as one compact row only when there are two or more; Advanced and help text in a popover and tooltips; the mouth-noises and Transcript signposts as one small line. After Find, the settings fold into a one-line summary and the list fills the panel. Changing the amount finds again by itself. Denser rows; keys: up and down move and seek, Space selects, Enter plays, Shift-click selects a range. The Apply bar stays at the bottom with the time saved. Acceptance: with the defaults, open the panel → Find → Apply is two clicks and no scrolling at the default dock size; `npm run screenshots` shows it before and after Find at phone and desktop width. Built 8 Dec (see [Architecture](architecture.md#ui-10)); checked in the browser preview: before and after Find with no scrolling, the keys. | M |
| <a id="ui-11"></a>UI-11 | **Zoom panel with less clicking and scrolling** (George, 7 Dec), same aim as UI-10. Today (`ZoomPanel.tsx`) the Add button, the Auto-zoom section (help paragraph, Reload, amount, More settings, Follow), Suggestions and the Zooms list stack in one column, and a selected zoom grows extra rows inside the list. Redesign: one top bar with Add, Reload and the zoom amount; the other auto-zoom settings and the help in a popover; one list of zooms in time order where suggestions show as unaccepted rows with accept and dismiss, plus Accept all and Dismiss all in the list header; the selected zoom's amount and follow shown in one fixed row under the list, not inside it. Keys: up and down move and seek, A accepts, D dismisses, Delete removes, 1–6 pick the amount (1.25× to 3×). Acceptance: reload, accept all and change one zoom's amount with no scrolling at the default dock size; `npm run screenshots` shows it with suggestions and with accepted zooms at phone and desktop width. Built 8 Dec (see [Architecture](architecture.md#ui-11)); checked in the browser preview with the mock's zooms and suggestions, and the keys. | M |
| <a id="ui-14"></a>UI-14 | **Menus that show their names, and a clearer Preset menu** (George, 7 Dec). Bug: the shared `Menu` (`components/ui/index.tsx`) puts an entry's hint on the right with `whitespace-nowrap` and truncates the label, so a long hint hides the name and runs past the menu's edge. In the Preset menu (`PresetMenu.tsx`, 320 px) the five preset names, "Run Tutorial…" and "Save this edit as a workflow…" vanish and "What Tutorial does…" shows as "W…". Fix in `Menu`: the label always whole; a hint longer than a shortcut goes on its own smaller line under the label, wrapped inside the menu; keyboard shortcuts stay on the right. Redesign the Preset menu in the UI-13 look: the current preset as a header with its one-line description; the five presets as a short list (name and a few words each); shorts and clips presets as two compact rows; Save, Save as new, Save as workflow and Take back grouped; What it does, Method and rules, and the folder last. Acceptance: no entry in any menu is cut or overflows at 100%, 125% and 150% scaling; `npm run screenshots` shows the Preset menu open at phone and desktop width. Built 8 Dec (see [Architecture](architecture.md#ui-14)); the screenshot script opens the Preset menu. | S |
| <a id="ui-12"></a>UI-12 | **Graphics page as a grid of cards with previews** (George, 7 Dec). Today (`GraphicsPanel.tsx`) templates and library graphics are one per line with a sparkle icon and no picture; only a library graphic's check sheet can be opened. Make every template and library graphic a card: a still of it at its fullest moment, in the project's style and the video's shape, with its name and length under it; as many cards per line as the panel's width allows. Hover (or focus) plays a short loop of it; click selects, + adds at the playhead. Stills come from one render per template per style and shape, cached by the style's and template's source hash, made in the background once the graphics runtime is ready (a placeholder until then). The templates and the library share one grid with Built-in and Mine filters; a library card keeps its Template or As is badge, its version and its check sheet. The project's graphics below keep their thumbnails, as cards too. Acceptance: at the default dock width at least three cards a line; a style change redraws the stills; `npm run screenshots` shows the grid at phone and desktop width. Pairs with KIT-4 (the templates on roles and verbs): build after it so the stills are made once. Built 8 Dec (see [Architecture](architecture.md#ui-12)); the hover loop is four stills, not a video. | M |

## Next: FCL faceless videos

<a id="fcl"></a>
The Rust faceless foundation, research/script validators, narration import, visual checks,
package integration and Broadsheet assets are built. See [Architecture](architecture.md#faceless-productions-and-publishing)
for the data flow and [Verification](verification.md#faceless-and-publish-acceptance) for untried paths.

| ID | Remaining work only | Acceptance / dependencies |
|---|---|---|
| FCL-1 | Improve event grouping and calibrate fit/attention only from labelled examples or our own outcomes | Preserve manual join/separate/triage and visible score parts; low-shared-word event splits remain a tuning limitation, not a failed new test. Needs labelled groups/outcome data. |
| FCL-4 | Real-script voice acceptance after CL-3 and stage-integrity fixes | No new TTS implementation needed. Follow the voice run in Verification; George listens and approves. GAP-004/008/027 are fixed. 1 Dec: a new take moves the graphics placed on the old one with their words (start, end and action), lined up on the words both takes say, one undo step; the voice reply says how many moved. |
| FCL-5 | Finish the dedicated Broadsheet parts | Image-library browser built 21 Nov (Images panel). 21 Nov: `dates` (timeline) and `chart` (a line over time) built, gated at 16:9, 9:16 and the split part, rendered in Broadsheet at both shapes. Covered by existing templates: source `quote`, claim `verdict`, comparison `bars`, flow `steps-link`, objects a picture in a graphic of the agent's own. Left to decide: artifact (a screenshot with its line marked), gates (pass/fail checks), tiles (a grid of names), anchor and flip3d have no definition here; build one when a real story needs it. STY-2 reference approval and runtime compatibility constrain visual work. |
| FCL-6 | Agent-run real-film visual acceptance; generated-image and screenshot intake workflow | `faceless/visuals.rs` and action-word cues already exist. Intake built 21 Nov: `library` `kind: image` `use` takes a screenshot or the user's picture (`file`, credit `source`) and `draw` makes an illustration in the graphic's look at the video's shape (OpenRouter image model, about 7 cents); each is recorded in the graphic's `pictures.json`, listed per beat in `beats.json`, and `check` asks for the credit in the description and the AI disclosure. The `picture` part places one on a beat (empty, it blocks the visuals stage). Left: verify gap fill, word/action cues, reading time and visual variety on a complete production. Requires accepted voice and source assets. |
| FCL-7 | Faceless openings/bed in library, enabled by these presets and ducked | Built 17 Nov (CL-11); measured in the smoke test. Left: George listens to a real production's bed and opening before the defaults stay. Library licences are CC0 (`assets/music`, `assets/sounds` LICENSES). |
| FCL-9 | Release-time wording/source recheck, made-list/status acceptance | Recheck built 17 Nov (CL-12, mocked). Left: an approved private upload (PUB-2) showing the made-list and status outcomes, and a scheduled one. |
| FCL-10 | Complete Preset Run integration for app-owned steps, then EVAL-1 for long and short | Faceless MCP operations/methods already exist behind `more`. 21 Nov: Preset Run follows a production's stage (reports read, visuals check with fill, opening sound, music bed; paid narration and agent steps listed, never run). Left: EVAL-1. Both formats reach approved private upload with correction/time/cost evidence. Requires preceding FCL/PUB acceptance. |

FCL-0, FCL-2, FCL-3 and FCL-8 are done; their IDs stay reserved.

<a id="pub-2"></a>
### PUB-2 — Validate the existing upload workflow

Zernio account/channel selection, private/scheduled/draft requests, journal and lost-reply
lookup exist in `publish/{mod,zernio}.rs` and `commands/publish.rs`. Remaining: a real private
upload approved and performed by George, with saved package, correct disclosure/channel,
real visibility, Studio link, retry and status behavior. Do not infer success from a returned
post alone. FCL-9 owns faceless release-time/source checks. No live upload was performed yet.

## Checks waiting on George

Built and tested; each needs George's eyes, ears or machine. They do not block other work.
His review of 9 Dec approved UI-13, FX-5, FX-6, DEP-3, SND-6, SND-7, the music and take
matching, FTG-4, FTG-6, FTG-8, CLIP-2, DLV-3, DLV-5, DLV-6, CHK-1, FIX-9 and COST-2: those are
done. What it sent back:

- <a id="snd-8"></a>**SND-8** ([built](architecture.md#snd-8)): **bug** (9 Dec): adding music
  stops the app's playback for good. Fix first; then he listens to a repeat join.
- <a id="snd-5"></a>**SND-5** ([built](architecture.md#snd-5)): keep each noise model's cleaned
  audio (9 Dec), so switching between models, or back, never runs the processing again. Built
  9 Dec: each model's output is kept in the project; he checks that switching back is quick.
- <a id="pub-1"></a>**PUB-1** ([built](architecture.md#pub-1)): rework the Export tab's thumbnails (9 Dec): generation takes input
  pictures from a second library of their own (faces, products, screenshots he collects), and
  every prompt the app sends for a picture is improved by a model first. Built 9 Dec: the photo
  library and the prompt improver. Next he adds his photos, draws real thumbnails and judges
  them; a style gets example thumbnails once he has ones he likes.
- <a id="lay-4"></a>**LAY-4** ([built](architecture.md#lay-4)): "not good enough" (9 Dec): the
  background is not removed well. The fix is [LAY-6](#lay-6).
- How to test, written out for him (9 Dec, [Verification](verification.md#georges-checks)):
  FCL-11, FCL-12, LAY-5, <a id="fx-1"></a>FX-1,
  <a id="gfx-9"></a>GFX-9, <a id="snd-2"></a>SND-2, <a id="lay-3"></a>LAY-3 and
  <a id="ftg-2"></a>FTG-2. They stay here until he has tried them.
- Greek: a longer real Greek recording (EL-B is 13 s), later (George, 9 Dec).

## Deferred work

Order within the table is the suggested order. S ≈ two days, M ≈ a week, L > a week.
None supersedes the shorts style or George's next real edit.

| ID | Work and acceptance boundary | Size |
|---|---|---|
| <a id="loop-1"></a>LOOP-1 | Use accepted/rejected proposals, restored cuts and redone graphics to propose improvements to methods, styles and templates. Built so far: [Architecture](architecture.md#loop-1). Left: across projects, and proposals for style and template changes (their own review step), once George has corrections to learn from. | L |
| <a id="cost-3"></a>COST-3 | Cheaper narrow reviewers, retained only if EVAL-1 quality holds. Built so far: [Architecture](architecture.md#cost-3). Left: rerun the English cases (their transcripts are on George's disk) and EVAL-1. | M |
| <a id="ver-1"></a>VER-1 | Repeat Windows bridge-to-export verification on macOS when macOS work resumes. Built so far: [Architecture](architecture.md#ver-1). Left: needs a real Mac: the windowed app (preview window, Swift playback bridges, audio out), the installed app's socket with a real agent (Claude app, Codex), and a real `.aero` from AeroShoot. | M |
| <a id="res-2"></a>RES-2 | Edit like a researched video. From RES-1 research (one or more videos: pace, transcript, boards, notes), the agent reverse-engineers how it is made (shot lengths, words a minute, zooms and how they move, caption look and position, graphics and when they come in, layouts, music and sound effects under speech) and proposes a style and a preset part to match, which the user accepts; then "edit this like that video" uses them. Needs measures RES-1 lacks: zoom and pan detection, captions on screen, music and effects under the voice. Measures come from RES-3 to RES-7. Now step 10 of [copying styles](#style-copying). Built 8 Dec: `video_research` `recipe` drafts the preset and caption look (see architecture); the agent saves them on the user's yes. Left: more than one video at once, graphics timing measured (the agent counts graphics on frames), and a run on a real video George picks. | M/L |
| <a id="ftg-5"></a>FTG-5 | Import external word transcripts only if trivially small; not currently needed. | S |
| <a id="dep-2"></a>DEP-2 | Quarterly dependency review, next February 2027 (early round done 28 Nov for open advisories: see [Verification](verification.md#dependency-review)), or sooner for an advisory or measured gain; follow Verification. | S |
| <a id="dep-4"></a>DEP-4 | `ort` 2.0 and parakeet-rs 0.4, when `ort` leaves release candidates (28 Nov: still none; rc.15 is the newest, parakeet-rs is at 0.4.4): one ONNX Runtime environment handed to every model (seven call sites), a CUDA pack matching the newer ONNX Runtime, then the Parakeet, face detection and pack probes. | S-M |

<a id="unscheduled-capabilities"></a>
### Unscheduled capabilities

Promote only when a real job needs them.

| Capability / affected paths | Acceptance and dependency |
|---|---|
| Resume stopped long analysis (`mcp/tools.rs`, job-owning command) | First identify a job expensive to restart; persist inputs/progress safely and prove resume equals a fresh run. Cancellation already exists. |
| Spend report: time and tokens (`spend.rs`) | Paid calls the app makes are already counted per project (`spend.json`, Export page). Left: time spent, the agent's tokens and story discovery. |

Also unscheduled: alternate review timelines, narration fixes, relinking/media bins,
cross-project copying, arbitrary reference-range export, reduced motion, versioned delivery safe
zones, music-beat boards, cuts or graphics on the beat. Do not resurrect dropped scope listed in
[Product](product.md#out-of-scope).

AeroShoot work belongs in the recorder repo: exact segment boundaries (O03, overlap up to one
frame) and removal of the 10 ms system-audio gap at boundaries (O04). The editor tolerates both.

<a id="gen"></a>
## Later: faceless genres (GEN)

George, 9 Dec: styles for kinds of faceless video (documentary, mini-drama, stickman, 3D, AI
video, 3D in a blocky game look), improved over time as the baseline for faceless videos. The
architecture first; the topic of a video is not part of it. Not started: he gives one reference
video of the first genre when this begins.

Today faceless is one genre, the checked news explainer: its stages ([`faceless/mod.rs`](../src-tauri/src/faceless/mod.rs)),
writing rules and visuals check are fixed. The plan splits the genre from the pipeline:

- **A genre is a preset** (method, rules, choices, default style), with a new `faceless` part.
  Format (long, short) stays on the production, so genres and formats don't multiply.
- **The `faceless` part decides**: story source (checked facts, research, fiction), script kind
  (narrated, or lines by character), voices (one narrator or a cast), shot makers, pace (seconds
  a shot), and which stages run (fiction skips research, a cast adds a cast stage; stage IDs stay).

| Genre | Story | Script | Voices | Shot makers | Pace |
|---|---|---|---|---|---|
| Explainer (today) | news, checked facts | narrated | narrator | graphics, pictures | 5–8 s |
| Documentary | research, facts | narrated | narrator | pictures + depth push, maps, dates | 6–10 s |
| Mini-drama | fiction | lines | cast | AI stills → AI video | 2–4 s |
| Stickman | either | lines or narrated | cast or narrator | stickman rig | 2–4 s |
| 3D / blocky game | either | lines or narrated | cast | three.js scenes | 3–5 s |

| ID | Work and acceptance boundary | Size |
|---|---|---|
| <a id="gen-1"></a>GEN-1 | **Genre part and one script model.** The preset's `faceless` part as above. A scene gets `lines` (speaker, text, emotion) and `shots` (what is seen, characters, camera move, length); narration is one speaker, "narrator". Fact-id checks run only when the story source needs research; the stage list comes from the genre. Acceptance: the explainer becomes the first genre and its long and short productions behave exactly as before (existing tests pass); a test genre with fiction and a cast skips research and needs a cast. | M |
| <a id="gen-2"></a>GEN-2 | **Characters.** `library` `kind: character`: name, look references, voice, and one block per shot maker (stickman pose and line settings, a 3D model, reference stills for AI video). Kept in the library so a series reuses its cast. A cast reads each character's lines in its own voice. Acceptance: two characters voice a two-line scene with two voices; a second production reuses them. | M |
| <a id="gen-3"></a>GEN-3 | **Shot makers behind one contract**: a shot spec in, a timeline clip out. `graphics` (today's templates), `still` (library or drawn picture with the FCL-11 depth push), `stickman` (an SVG rig in HyperFrames: poses, walk and talk cycles, props; local, free, deterministic), `scene3d` (three.js with CC0 models, KIT-11 with characters), `aivideo` (paid image-to-video from a character's still, price shown first). The visuals check takes the genre's pace and shot makers instead of the fixed 12 s (with FCL-14). Acceptance: each maker passes the graphics gate at 16:9 and 9:16; one shot of each in a contact sheet. One maker per genre, as the genres come. | L |
| <a id="gen-4"></a>GEN-4 | **Genres from reference videos.** `video_research` `recipe` drafts a genre (shot types and shares from RES-8, pace, how many voices, music, style) the user accepts, like RES-2 drafts a preset. Acceptance: a recipe from George's reference gives a genre whose test production matches its pace within 20%. | M |
| <a id="gen-5"></a>GEN-5 | **First new genre end to end**, from George's reference. Suggested: stickman (tests cast, lines, shots and a new maker with no paid video). Then documentary (closest to today), then mini-drama and 3D once AI video and 3D scenes are judged good enough for their cost. A blocky game look uses our own low-poly characters and worlds, never a game's own avatars or art. Acceptance: a short in the genre renders; George judges it. | M/L |

## Later: a better person cut-out (LAY-6)

| ID | Work and acceptance boundary | Size |
|---|---|---|
| <a id="lay-6"></a>LAY-6 | **Remove the background properly** (George, 9 Dec: "Background is not removed well" in the Presenter cut-out, LAY-4; the same matte drives FX-1 and LAY-5). Seen on his 8 Dec recording: the cut-out keeps his black gaming chair, half-clear smudges of the bag and bed behind him and faint pillows. Causes: MediaPipe selfie segmentation (450 KB) is a small model; the camera picture is squashed from 16:9 to 256×256; each matte is blended 35% with the last (it lags a move); its soft values are used as they come, so a 30% "maybe person" shows the room through. Work: try MODNet (Apache-2.0, 26 MB, CPU) and BiRefNet lite (MIT, 115 MB fp16, needs the GPU pack for a long recording) on his recording with the `matte_probe` sheet (frame beside its cut-out over magenta); keep the one that drops the chair and the clutter; keep the camera's shape (pad, not squash), sharpen the edge against the full-size frame, drop the lag, and store a finer matte. George's OK to download the two models for the test is still needed. Acceptance: on the 8 Dec recording at 5, 15, 30 and 45 s the chair and the clutter are gone and the hair and shoulders keep a clean edge, in a probe sheet George sees; preview and export match (`gpu_cpu_camera_backdrops_within_tolerance`). | M |
