# Roadmap

The work left to do, in order. Built behavior is in [Architecture](architecture.md) (the features
built since 21 Nov are in [one list](architecture.md#features-built-since-21-nov)); settled scope is
in [Product](product.md); measurements and acceptance runs are in [Verification](verification.md).
Keep existing IDs. Every past bug is fixed; [gap.md](gap.md) lists them by ID.

For implementation PRs, run the touched checks and `scripts/test-all.sh` where supported, and mock
paid services. George's priority questions are in [HANDOFF](HANDOFF.md#questions-for-george).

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

## Next: from the 7 Dec skills research

Ideas taken from [skills for videos](skills-for-videos.md). None is started; sizes as below.

| ID | Work and acceptance | Size |
|---|---|---|
| <a id="lay-5"></a>LAY-5 | **Graphics behind the person.** A graphic slot drawn above the camera's room and under the person, from FX-1's matte, so words, shapes and the user's clips stand behind the head (Lightbox, Eclipse, Motion Graphics V3). Works with the `presenter` layout (LAY-4) and the camera filling a short. Preview and export the same in wgpu and the CPU path; the graphic check knows the person covers part of it. Acceptance: one STY-2 sample on the 25 Oct take that George keeps. | M |
| <a id="res-3"></a>RES-3 | **Better cut and transition finding for research.** RES-1's `scdet` misses animated transitions. Add rea-video's two tests: cuts from HSV histogram plus pixel difference against a local adaptive threshold (a popping element is not a cut), and dissolves where the middle frames are a blend of the two ends. Report cuts, dissolves and their times. Acceptance: on 3 real videos, counts match a hand count within 10%. | S-M |
| <a id="res-4"></a>RES-4 | **Zoom and pan measuring for research.** LK optical flow between frames fitted to a similarity transform with RANSAC: scale gives zooms, shift gives pans, per shot with start, end and speed. Needed by RES-2. Acceptance: finds the zooms of one of our own exports where the zooms are known. | M |
| <a id="res-5"></a>RES-5 | **Research notes in layers.** RES-1 `notes` keeps a short card (what it is, how it is made, confidence), a map of what else is saved with its rough token size, one line per shot (time, what is seen, camera, overlay), then the rest on request; plus a rhythm line (cuts a minute, shot length spread, a change curve every 0.5 s). An agent reads 2–6k tokens before deciding what more to open. The research method tells agents to ask for frames at moments the transcript points to (cue frames) and for 1024 px frames when text is on screen. | S |
| <a id="fcl-11"></a>FCL-11 | **Depth camera on stills.** A still (drawn by FCL-6, a screenshot or the user's picture) gets a depth map and a slow 3D camera push in HyperFrames, instead of a flat pan and zoom (cinematic-skills `still-to-film`, Clay Atlas). Depth Anything V2 **Small** only: Base and Large are non-commercial. Downloaded on first use like the other models. Acceptance: passes the graphics gate; George judges one faceless short. | M |
| <a id="fcl-12"></a>FCL-12 | **Free local draft voice.** Kokoro (Apache-2.0, about 120 MB) as a second narration voice for faceless videos, so timing and visuals can be checked before a paid take. Text to speech only; this is not the paused re-voicing of George's voice. Acceptance: a faceless short runs end to end on it with no key; George says whether it is good enough for drafts only or more. | M |
| <a id="fcl-13"></a>FCL-13 | **Hook and payoff check.** The faceless script review says whether the ending answers the opening question, and flags it when not. | S |
| <a id="gfx-10"></a>GFX-10 | **Camera-move rules in the methods.** From cinematic-skills `shot-director`: one main move per zoom or 3D graphic with a start, end and speed; never zoom and move together by accident; hold still when unsure; in 9:16 prefer tilts and depth to sideways pans. Plus a few three.js mistakes for GFX-9 graphics (post-processing pass order, colour space). Short text in `preset/methods` and the graphics skill; agent text stays small. | S |
| <a id="qual-8"></a>QUAL-8 | **First-run self-test.** One call (MCP and `aeroedits do`) renders 4 s of the built-in fixture with a caption and a graphic and returns the contact sheet, so an agent on a new machine knows FFmpeg, the GPU path and the graphics runtime work before a real edit. Every Drive skill ends its setup this way. | S |
| <a id="gam-1"></a>GAM-1 | **Gaming short formats (gaming milestone, after shorts).** From Niche Machine: per-clip framing (`focus`, `focus_y`, `zoom`) to keep burned-in game UI out of 9:16; two clips stacked and lined up on one moment; stunt attempts split at restarts, fails first, the landing with a slow replay; myth tests with a verdict card; a 5-to-1 ranking. Not its "moments" scan: George turned down a gaming highlight finder. | L |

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

- **FIX-9:** enable Transcription settings → AI agents → Allow, then verify a real Codex
  transcription session. Verify recorded authorization, not just response wording.
- <a id="cost-2"></a>**COST-2:** determine whether the Claude desktop app sends every tool
  upfront. Claude Code and Codex measurements already support on-demand schemas. Change tool
  exposure only if this client needs it; do not assume Codex refreshes lists mid-session.
- Listen to built-in music and real take matching. EQ strength (60% of the measured difference,
  capped at 4 dB) is still a tuning choice, and mood tags need ears.
- Renew the rejected ElevenLabs key in settings, or continue using OpenRouter fallback.
- Supply a longer real Greek recording: EL-B is only 13 seconds, so EL-A's synthetic case
  still carries most of the Greek evaluation.
- <a id="pub-1"></a>**PUB-1:** judge real generated thumbnails; a style gets example thumbnails
  once he has ones he likes.
- <a id="snd-2"></a>**SND-2** ([built](architecture.md#snd-2)): no style has cues yet and the first ones were judged weak, so George listens and picks the sounds before a style or preset uses them.
- <a id="ftg-2"></a>**FTG-2** ([built](architecture.md#ftg-2)): B-roll's own sound (off by design), and a real edit to judge it.
- <a id="ftg-4"></a>**FTG-4** ([built](architecture.md#ftg-4)): a real multi-take shoot to judge the matching.
- <a id="ftg-6"></a>**FTG-6** ([built](architecture.md#ftg-6)): a live check once George has a key, and other providers only if Pexels runs short.
- <a id="lay-3"></a>**LAY-3** ([built](architecture.md#lay-3)): George judges the pacing on a real edit before any preset turns it on.
- <a id="fx-1"></a>**FX-1** ([built](architecture.md#fx-1)): the blur takes a little of the person's edge into the room (a dark halo round hair); George judges it on his own camera.
- <a id="lay-4"></a>**LAY-4** ([built](architecture.md#lay-4)): George judges it on his own camera.
- <a id="dlv-3"></a>**DLV-3** ([built](architecture.md#dlv-3)): George opening one in each editor.
- <a id="dlv-5"></a>**DLV-5** ([built](architecture.md#dlv-5)): George judging it on a real recording.
- <a id="dlv-6"></a>**DLV-6** ([built](architecture.md#dlv-6)): George using it on a real re-export.
- <a id="snd-5"></a>**SND-5** ([built](architecture.md#snd-5)): George compares it with Steady on a real recording.
- <a id="snd-6"></a>**SND-6** ([built](architecture.md#snd-6)): George tries it on a real recording before a preset turns it on.
- <a id="snd-7"></a>**SND-7** ([built](architecture.md#snd-7)): George listens.
- <a id="ftg-8"></a>**FTG-8** ([built](architecture.md#ftg-8)): a live `media_import` `url` check from George's PC (the yt-dlp runner itself worked there on 7 Dec).
- <a id="clip-2"></a>**CLIP-2** ([built](architecture.md#clip-2)): judging both on a real video.
- <a id="gfx-9"></a>**GFX-9** ([built](architecture.md#gfx-9)): George judges the look on a real video.
- <a id="fx-6"></a>**FX-6** ([built](architecture.md#fx-6)): George picks the angles on a real video.
- <a id="chk-1"></a>**CHK-1** ([built](architecture.md#chk-1)): George reads what it says on a real export.
- <a id="snd-8"></a>**SND-8** ([built](architecture.md#snd-8)): George listens to a repeat join.
- <a id="dep-3"></a>**DEP-3** ([built](architecture.md#dep-3)): George glancing over hover and focus states and the dialogs the canned screenshots do not open.
- <a id="fx-5"></a>**FX-5** ([built](architecture.md#fx-5)): George tries a LUT on his own camera.

## Deferred work

Order within the table is the suggested order. S ≈ two days, M ≈ a week, L > a week.
None supersedes the shorts style or George's next real edit.

| ID | Work and acceptance boundary | Size |
|---|---|---|
| <a id="loop-1"></a>LOOP-1 | Use accepted/rejected proposals, restored cuts and redone graphics to propose improvements to methods, styles and templates. Built so far: [Architecture](architecture.md#loop-1). Left: across projects, and proposals for style and template changes (their own review step), once George has corrections to learn from. | L |
| <a id="cost-3"></a>COST-3 | Cheaper narrow reviewers, retained only if EVAL-1 quality holds. Built so far: [Architecture](architecture.md#cost-3). Left: rerun the English cases (their transcripts are on George's disk) and EVAL-1. | M |
| <a id="ver-1"></a>VER-1 | Repeat Windows bridge-to-export verification on macOS when macOS work resumes. Built so far: [Architecture](architecture.md#ver-1). Left: needs a real Mac: the windowed app (preview window, Swift playback bridges, audio out), the installed app's socket with a real agent (Claude app, Codex), and a real `.aero` from AeroShoot. | M |
| <a id="res-2"></a>RES-2 | Edit like a researched video. From RES-1 research (one or more videos: pace, transcript, boards, notes), the agent reverse-engineers how it is made (shot lengths, words a minute, zooms and how they move, caption look and position, graphics and when they come in, layouts, music and sound effects under speech) and proposes a style and a preset part to match, which the user accepts; then "edit this like that video" uses them. Needs measures RES-1 lacks: zoom and pan detection, captions on screen, music and effects under the voice. Not started (George, 7 Dec: "in the future"). Measures come from RES-3, RES-4 and RES-5. | M/L |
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
