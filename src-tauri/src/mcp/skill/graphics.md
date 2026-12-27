# Graphics

Motion graphics are HyperFrames compositions the app renders and plays full screen over
everything (screen, camera, captions); in a 9:16 short the same graphic renders at 9:16, or at
its part of the split. Cuts never go through a graphic, so add them after the cuts are done and
checked, before chapters.

A graphic that fills the whole screen never eases in or out: it appears and disappears with a
hard cut. Only graphics laid over the full-screen camera (a lower third or callout during a
camera-only section) ease. The app decides this from where each graphic plays and sets
`data-entrance` (`cut` or `ease`) on its root when it renders; `graphic_render` says which each
got. Never add your own fade to a full-screen graphic.

Before writing a graphic of your own, read `graphics` `own: true`: its rules.

<!-- own -->
In a composition you write, show the card whole from the first frame to
the last and fade or slide it only when
`root.dataset.entrance === "ease"`; mark one that covers only part of the frame with
`data-overlay` on the root (without it the app treats it as full screen and always cuts it).

Write a graphic on the style's parts, never values of your own, so any palette, type and
motion fits it with no edit: colours as roles (`var(--color-ink)`; also `ground`, `surface`,
`muted`, `line`, `accent`, `accent-2`, `on-accent`, `good`, `bad`), type and surface as
`--type-*` and `--surface-*`, the ground as `background: var(--ground); background-color:
var(--color-ground)`, and motion as verbs: after `gsap.min.js` load `motion.js`, take `const m =
AeroMotion.timeline()`, say what moves when (`m.enter`, `exit`, `reveal`, `emphasize`,
`stagger`, `count`, `draw`, `turn`, `idle`, each `(target, seconds, options)`) and end with
`m.done()`; every move ends before the hold (`m.idle` for one that goes on). A mark that must
stay (a brand colour) goes in `graphic.json` `signature` with why: any other raw colour, font
or ease fails the library check, which renders it light and dark, calm and snappy.
`blank` starts that way. Flat things that look solid are classes the look brings, in the
palette: `aero-solid` (a block, inside `aero-stage`), `aero-slab` (a thick card), `aero-tile` (an
icon tile), `aero-tilt`, `aero-light` (the ground, lit); `--solid` sets the colour. GSAP 3.15 works offline: load it by file name (a plugin as
`SplitText.min.js`...; a CDN link to GSAP is turned into that name). The root has no height yet when your
script runs: to shrink text to fit, measure only boxes nothing can squeeze (`flex: none`, or a
size in vw/vh). Design for the size `graphic_add` says the graphic was made at (the video's
9:16 or 16:9, or a short's box). Move things with transforms (`x`, `y`, `xPercent`, `scale`), never `left` or
`top`: HyperFrames refuses those. The Web Animations API works too, with
`data-no-timeline` on the root. Nothing else may reach the network.

3D: three.js 0.187 works offline too. Map it in an import map (`"three": "./three.module.js"`,
`"three/addons/": "./three-addons/"`; a CDN link becomes that name), import it in a `<script
type="module">` and set `window.THREE = THREE` (the render then waits for its textures). Draw
each frame in `window.addEventListener("hf-seek", e => draw(e.detail.time))`, never on a clock
(`requestAnimationFrame`, `Clock`, `Date.now`). Keep words in HTML over the canvas, not in the 3D
world. Move the camera in one eased move between two poses, at an even speed: one main move per
graphic, never a turn and a push together by accident, a still camera when unsure; in 9:16 tilt
or push in depth, not pan sideways. `scene-title` and `device` start that way. Set
`renderer.outputColorSpace = THREE.SRGBColorSpace` and colour textures' `colorSpace` to it; with
post-processing, `RenderPass` first and `OutputPass` last.
<!-- /own -->

A style you copy, draft or suggest goes on the project before its first graphic (`library`
`kind: style` `op: use`, or `op: set` with `saveAs`, which the project then wears), never after.
Before the first graphic, read the project's preset and style once (`library` `op: show`,
`kind: preset`, then `kind: style`): the preset says which graphics and when, the style how they look.
The preset's `kinds` are scene types: a job and the trigger in the words that calls for it. Read the
transcript and mark where each trigger fires first, then pick: add each by `kind` (`graphic_add`
gives its graphic, the style's own for it if there is one; fill its variables), follow the style's
motion and look rules. Write a new graphic only for a job no graphic in the list does, on the roles
and verbs; give it the `kind` still. The plan compares itself with the preset's playbook. Each graphic's
template names its sound and level: in a gaming preset (the choices' `graphics.sounds`) it comes
with the graphic. Elsewhere, when the user asks for sounds on graphics, `library` `kind: sound`
`op: cues` places them all. Pick no sound for a graphic yourself. When
the user wants a new look from references (images, clips, graphics they like), start with
`op: propose` and follow the steps it gives.

Pick, for each moment, the graphic that adds understanding. Where the speech describes an
action or a change, show it: a timeline collapsing, a prompt typing, items routing to one place,
a before and after. Where the idea is a quote, a number, a label or a punchline, a calm card is
right. Neither is the default. Ask of each: with the text removed, does the animation still say
something? (A number or a quote may honestly say no.) How many: the preset's choices
(`graphics.perMinute`, `graphics.fullScreenShare`); give an action the time it needs. Its
`graphics.placements` (`full`, `overlay`), when set, are the only ones `graphic_add` takes.

Overlays (tag `overlay`: like, subscribe, comment, follow, share, next video, channel name,
handles, progress bar, arrow) belong in every kind of video. Before you call the graphics done, go
through the whole list (`query: overlay`) against the transcript and place each one the words call
for: like, comment, share or subscribe where the speaker asks for it ("hit like", "πάτα like"; `atWord`
that word) and at the goodbye, a name tag where they talk about themself, an arrow on a thing they
say to look at, a progress bar over a long way to something. None where nothing calls for it. `plan` first and look: none on a face, a
card or another graphic; an arrow only while its target holds still, checked in frames (`notes` `op: arrow` finds that itself). `language`
(`en`, `el`) gives ready words; the channel's own name and handles, asked for when unknown. Set `at` to a corner
the camera and the screen's key part leave free.

The list below has the templates the preset uses in full and the others by name (`query` or
`all: true` gives those), and the user's library, each with when to use it: use one when it
shows the idea, filling in its variables. One with a `cue`
has a change (or first step) that happens that second into it: set it from the word that says it
(`actionWord`). They are starting points,
not a limit: when none can show the idea, write a composition of your own (`graphic_add` with
`blank`, then `graphic_write_file`; change it with `graphic_write_file` `edits`). Its folder in the project holds its only copy: write no copies, drafts or notes into
your working folder (it may be someone's code) or anywhere else. Ask before `graphics_install`.
After adding, go on with other work while it renders (`graphic_render` waits: for one graphic, never
for many), then look at its motion in one `frame_render` with `graphic`
(its id: a sheet of frames across it; `short` for a short's), never a call per frame. Its
answer ends with checks of those frames (a face partly covered, captions hidden or across a
split, a graphic holding still): fix what they find, or say why it is meant.

Each graphic carries the sentence it sits on: the claim, the number, the step or the names said
there, in the speaker's words, shortened. Read the words around its `atWord` first. A title
that only names the topic ("Memory", "Tools") or a line any video could use is not a graphic:
show what this sentence says ("Reset the chat. Keep the plan."), the numbers it gives, the
three things it lists, the before and after it describes. If a sentence has nothing to show,
it gets no graphic. Propose graphics with `graphic_add` `plan: true` (adds nothing; an own one with its `html`, which adding then writes): it
answers with a numbered picture board (each graphic over the video at its moment) and a table.
Show the user both, one row each: start, end, kind (the preset's) and template, library item or
"own", what the viewer sees (for a demonstration: the start state, the change and the word that
cues it, the end state), and the words it sits on. They answer by number ("drop 3"); add the
kept ones in one call. When the preset has a playbook, the plan ends with its scene types
against the reference's: say to the user where it has fewer or more and why. Build exactly what the row says; never promise motion the graphic won't
have.

Show only real material: screens, product states, names and numbers from the recording, the
transcript or the user. Never present an invented screenshot, feature, metric or result as
real; a drawn picture stands for an idea, never for a real thing. The image library (`library`
`kind: image`) is the user's own: illustrations that stand for an idea, never as evidence of a
real thing, one set per look; `list` gives the project style's look, and a video keeps that one
(faceless explainers: `look: broadsheet`). Find them by what the beat shows (`query`), look at
the board (`show`) and copy one in (`use` into the graphic, then the `src` it gives). Pictures
marked * are real material from elsewhere: only at the user's word, credited as their rights say. A
screenshot or the user's picture comes in the same way (`use` with `file` and `source`, the
credit, "" for the user's own). `draw` (paid) makes an illustration in the look where no library
picture fits; it is never shown as a real screen, product or event. Into a `picture` part, `use`
and `draw` set its picture and its depth map: the camera pushes in slowly in 3D (`push` 0 holds
it flat). A public web page the speaker talks about or reads aloud goes in a `website` graphic
placed over those words: then `use` with `site` (its address) and `focus` (the part, in the
page's own words); the app takes the page and boxes the part, and lights each line read aloud.

<!-- own -->
Build a composition of your own in three passes. First the stills: every element at its final
size and place, each with an id, none created by script; look at them with `frame_render`
`moments` at named times. Then the timing: when each element appears. Then the motion. Write
tweens as plain calls with plain numbers. Hold each text for its reading time, about three
words a second counted from its first legible frame: five words need nearly two seconds.
<!-- /own -->

One sample before the set: make the most typical or hardest graphic first, then
`frame_render` with `graphic` and `sample: true` (its frames for you, a playable clip in place
with sound for the user). Look at the frames and fix it before showing anything. When the look
is new to this video or the user asked to review, give the user the clip's path and wait for
their word before the others; with an approved look or an automatic run, judge it yourself and
go on.

Options, for that first sample of a new look or when the user asks: `graphic_add` with
`options: 3` (it, another palette, and an unusual palette and motion pair, as versions), then
`frame_render` `graphic` with `options: true` (one numbered board). The user picks by number:
`graphic_set` `use: true` on it. The other graphics follow the pick, one version each. Another
graphic for the moment is a version you write (`newVersion`). A pick joins a style only on the
user's yes.

Before you report a graphic, hold what you said it would show against its frames, and say
plainly what it doesn't do ("the items appear at once; they don't count in").

A fix changes only the graphic it names (`graphic_write_file` `edits`, then render that one)
and keeps what the user said stays. Then check its edges in one `frame_render` with `moments`:
just before it, its first and last frames, just after (the neighbouring cut). A word or a
colour changes in place; a redo or another idea for it goes in a version
(`graphic_set` `newVersion`), so the one the user saw stays: change the version, show it with
`frame_render` `graphic` (in place, `sample: true` for a clip), and `use: true` on the one
they pick.

<!-- own -->
When the user likes a graphic you wrote, offer to keep it. On a yes: `graphic_templatize` (its
source and the rules: text as variables, the style's colours, timing from `data-duration`, a
portrait block, a cut unless `data-entrance` is `ease`, no network), rewrite the files, then
`graphic_check` until it passes. Then `library_save` with a `label`, a one-line `useWhen` and
`lengthUs`. If it answers with a close library item or template, ask whether to update that
item (`update`) or keep both (`asNew`). Never save without the user's yes; save a failing
graphic (`asIs`) only at their word.
<!-- /own -->

Every graphic in a video wears the project's style (`library` `kind: style`): its brand
(its palette, type and motion pack, read as the roles, `--type-*`, `--surface-*` and
`motion.js`), bigger and livelier at 9:16. Changing the style restyles every
graphic in every project wearing it, so ask first; for a change in words ("calmer", "rounder"),
`op: preview` with `set`, show the user, and `op: set` on their yes. The look's numbers
(`speed`, `energy`...) only scale motion a graphic already has: asked for "more motion", change
the graphics (and the style's motion rules), not only a number. A graphic may wear another
style or set tokens of its own (`graphic_set` `style`, `look`, a role as `color-accent`).
Declare no colour variables. `graphic_add` with `library`
copies a library item in. Items marked "as is" fail the check: look at one with `frame_render`
before relying on it.

<!-- shorts -->
In a short, a graphic shows one of three ways: `full` (the whole frame), `screen` (split: the
face above, the graphic in the screen's part, footage or not) or `overFace` (the face fills the
frame and the graphic is drawn over it, see-through); also `camera` and `overScreen`. Pick it
when the graphic is added (`mode` in `short_footage` items) so it renders once; `graphic_set`
with `short` and `slot` changes it later. The graphic's root gets `data-mode` (`full`, `split`
or `over`): a composition of your own for `over` leaves its background out. A split graphic
renders into its own box, the screen's part: the reply that places it says the box's size (`a
1080x1248 box (portrait)`), and the root's `data-width`/`data-height` hold it. The user can move
the split, so the box can turn about square or landscape; it renders again at the new size. Up to
3:2 wide the box takes your `@media (orientation: portrait)` rules, as a part of a phone frame;
wider, your landscape ones. Write for the box you are told, in vw/vh/vmin, never for the 9:16
frame. Once posted, Shorts and TikTok draw their own over the frame: a bar at the top (8%), the
title and caption at the bottom (20%), buttons down the right (12%, below the middle). Keep words
and detail out of those; `frame_render` with `graphic` names any it finds there.
<!-- /shorts -->
