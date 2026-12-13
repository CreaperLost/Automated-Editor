# Roadmap

Only the work left to do, in order. Built behavior is in [Architecture](architecture.md) (the
features built since 21 Nov are in [one list](architecture.md#features-built-since-21-nov));
settled scope is in [Product](product.md); measurements and acceptance runs are in
[Verification](verification.md). Keep existing IDs. Every past bug is fixed; [gap.md](gap.md)
lists them by ID. When an item is done, move what was built to Architecture and delete its row
here.

For implementation PRs, run the touched checks and `scripts/test-all.sh` where supported, and mock
paid services. George's priority questions are in [HANDOFF](HANDOFF.md#questions-for-george).
Sizes: S ≈ two days, M ≈ a week, L > a week.

<a id="style-copying"></a>
## First: copying styles from videos

George, 7 Dec: perfecting copying the style of videos he gives comes first. The tools are built
(see [Architecture](architecture.md#kit-1) for the four-part graphics design). What is left is
their runs on George's references and the leftovers below.

<a id="sty-2"></a><a id="kit-5"></a>
### STY-2 / KIT-5 — First real style: the shorts style from George's references

The first style copied (KIT-10's first run), in the four-part shape: a palette, a type and
surface, a motion pack, `design.md`, and 8–12 graphics across its kinds. Waits for George to name
or drop his shorts references (`Desktop\Youtube\Shorts` is empty). Candidates (7 Dec,
[skills for videos](skills-for-videos.md)): Lightbox, Eclipse and Motion Graphics V3
(talking-head shorts with words, shapes and clips behind the person), Graphite and Skylight
(captions with one coloured word, a card or B-roll every few seconds). George picks.

1. Break down the references into palette, typography, motion, useful graphic kinds and what to
   leave out. Keep the breakdown in the style.
2. Add portrait motion rules, kinds and linked library examples to the same style. Check fonts
   and files. The style's sound set stays opt-in; the first cues were judged weak.
3. Try one graphic on the 25 Oct take with the real face, captions and audio, through KIT-3's
   options. Over-face is settled (George, 22 Nov): captions and low panels may sit over the
   mouth to clear platform UI. Show the sample before building a full set.
4. Compare relevance, readability at phone size, timing and coherence. George must want to keep
   it. Then a full short, another topic or aspect ratio, and an EVAL-1 rerun.

Also missing: editor lists in the Style panel for the motion, kinds and examples fields (they are
reachable through the tools only). Size M.

### Leftovers of built items

| ID | Left to do | Size |
|---|---|---|
| <a id="kit-6"></a>KIT-6 | The agent builds from parts ([built](architecture.md#kit-6)). Left: the EVAL-1 runs (tutorial no worse on corrections and cost; one short in a non-App style uses the style's graphics for at least 80% of its graphics) and allowed placements as a preset part. | S-M |
| <a id="kit-8"></a>KIT-8 | Intake into parts ([built](architecture.md#kit-8)). Left: a run on a folder of HTML graphics George picks (every graphic passes or is listed with its reason), and intake from references through RES-2's measures. | S |
| <a id="kit-9"></a>KIT-9 | Look check at the start of every video ([built](architecture.md#kit-9)). Left: a short sample clip of a graphic moving for the user, and the EVAL-1 run showing the agent asks it once per run. | S |
| <a id="kit-10"></a>KIT-10 | Copying a style in seven steps ([built](architecture.md#kit-10)). Left: its acceptance run, which is STY-2 / KIT-5. | — |
| <a id="kit-12"></a>KIT-12 | Picture board of proposed graphics ([built](architecture.md#kit-12)). Left: graphics the agent writes drawn from their draft file, KIT-13's reasons on the tiles, and the EVAL-1 run showing the agent proposes with the board. | S |
| <a id="kit-11"></a>KIT-11 | **3D in the four parts.** 3D graphics take materials from the palette's roles, a 3D finish from type and surface (clay, glass, metal, flat-shaded) and camera moves from the `turn` verb, so they swap like any graphic; the matrix gate covers them. Four to six more 3D graphics: a hero object, cards orbiting, floating icons, an isometric diagram, a globe. Objects from a small CC0 model library (Poly Haven, Kenney, Quaternius; licence kept per model) or built in code. Acceptance: each passes KIT-2 on software GL; George judges one in a real video. Only when a reference needs it; wait for George's GFX-9 verdict first. | M/L |
| <a id="res-2"></a>RES-2 | Edit like a researched video ([built](architecture.md#res-2) for one video). Left: more than one video at once, graphics timing measured (the agent counts graphics on frames today), and a run on a real video George picks. | M |
| <a id="res-3"></a>RES-3 | Cut and transition finding ([built](architecture.md#res-3)). Left: the hand count on 3 real videos, within 10%. | S |
| <a id="res-7"></a>RES-7 | Music and effects under the voice ([built](architecture.md#res-7)). Left: where music changes (found only where a bed plays), and a split model if levels under speech prove too rough on real videos. | S-M |

## Next: what George liked in Scarlet (10 Dec)

George installed Scarlet, another AI video editor, and named four things he likes; all four
(UI-15 to UI-18) are built in a first form, with leftovers in their rows. Build the rest in the UI-13 look. Leave out the parts that
clash with standing decisions: no chat box on these pages (AeroEdits has no built-in chat; the
user's agent works over MCP), and no colour looks or `.cube` import (colour grading was turned
down).

| ID | Work and acceptance | Size |
|---|---|---|
| <a id="ui-15"></a>UI-15 | Settings window and Presets page ([built](architecture.md#ui-15)). Left: a Styles page (UI-17) in the side list. | — |
| <a id="ui-16"></a>UI-16 | Preset edit page ([built](architecture.md#ui-16)). Left: nothing beyond George trying it in the app. | — |
| <a id="ui-17"></a>UI-17 | Styles page in Settings ([built](architecture.md#ui-17)), with style file import and export and each style drawn. Left: a play button on each part, and a Default toggle once it is settled what "default" means beside the preset's own style. | S |
| <a id="ui-18"></a>UI-18 | Right-click menu on the timeline ([built](architecture.md#ui-18)). Left: entries that wait for a command behind them: Play range, Make a short from a range, Paste, and entries on caption, graphic and layout blocks. Add each when its command exists. | S |
| <a id="ui-13"></a>UI-13 | Every panel on the shared kit ([built](architecture.md#ui-13)). Left: `npm run screenshots` of every panel at phone and desktop width (needs Playwright, which George's computer lacks; CI runs it). | S |

## Next: FCL faceless videos

<a id="fcl"></a>
The Rust faceless foundation, research/script validators, narration import, visual checks,
package integration and Broadsheet assets are built. See [Architecture](architecture.md#faceless-productions-and-publishing)
for the data flow and [Verification](verification.md#faceless-and-publish-acceptance) for untried paths.
FCL-0, FCL-2, FCL-3, FCL-8 and FCL-13 to FCL-16 are done; their IDs stay reserved.

| ID | Left to do | Acceptance / dependencies |
|---|---|---|
| FCL-1 | Improve event grouping and calibrate fit/attention only from labelled examples or our own outcomes | Preserve manual join/separate/triage and visible score parts; low-shared-word event splits remain a tuning limitation, not a failed new test. Needs labelled groups/outcome data. |
| FCL-4 | Real-script voice acceptance | No new TTS implementation needed. Follow the voice run in Verification; George listens and approves. |
| FCL-5 | Finish the dedicated Broadsheet parts | Left to decide: artifact (a screenshot with its line marked), gates (pass/fail checks), tiles (a grid of names), anchor and flip3d have no definition here; build one when a real story needs it. STY-2 reference approval and runtime compatibility constrain visual work. |
| FCL-6 | Agent-run real-film visual acceptance | Intake is built (`library` `kind: image` `use`/`draw`). Left: verify gap fill, word/action cues, reading time and visual variety on a complete production. Requires accepted voice and source assets. |
| FCL-7 | Faceless openings and bed | Built 17 Nov (CL-11). Left: George listens to a real production's bed and opening before the defaults stay. |
| FCL-9 | Made-list and status acceptance | Recheck built 17 Nov (CL-12, mocked). Left: an approved private upload (PUB-2) showing the made-list and status outcomes, and a scheduled one. |
| FCL-10 | EVAL-1 for long and short | Preset Run follows a production's stage. Left: EVAL-1; both formats reach approved private upload with correction/time/cost evidence. Requires preceding FCL/PUB acceptance. |

<a id="pub-2"></a>
### PUB-2 — Validate the existing upload workflow

Zernio account/channel selection, private/scheduled/draft requests, journal and lost-reply
lookup exist in `publish/{mod,zernio}.rs` and `commands/publish.rs`. Left: a real private
upload approved and performed by George, with saved package, correct disclosure/channel,
real visibility, Studio link, retry and status behavior. Do not infer success from a returned
post alone. FCL-9 owns faceless release-time/source checks. No live upload was performed yet.

## Checks waiting on George

Built and tested; each needs George's eyes, ears or machine. They do not block other work.

- <a id="snd-8"></a>**SND-8** ([built](architecture.md#snd-8)): **bug** (9 Dec): adding music
  stops the app's playback for good. 10 Dec: playback now recovers: Play, Pause and Seek start
  again after an error, and a panic no longer ends the media worker. The cause on his machine was
  not reproduced (a bar-repeated bed mixes fine in a test). He adds music, presses Play, and if it
  stops, says what the preview area shows; then he listens to a repeat join.
- <a id="snd-5"></a>**SND-5** ([built](architecture.md#snd-5)): each noise model's cleaned audio
  is kept in the project (9 Dec); he checks that switching back is quick.
- <a id="pub-1"></a>**PUB-1** ([built](architecture.md#pub-1)): the thumbnail photo library and
  prompt improver (9 Dec). He adds his photos, draws real thumbnails and judges them; a style gets
  example thumbnails once he has ones he likes.
- <a id="lay-4"></a>**LAY-4** ([built](architecture.md#lay-4)): "not good enough" (9 Dec): the
  background is not removed well. The fix is [LAY-6](#lay-6).
- <a id="lay-5"></a>**LAY-5** ([built](architecture.md#lay-5)): graphics behind the person; an
  STY-2 sample on the 25 Oct take that he keeps.
- <a id="fcl-11"></a>**FCL-11** ([built](architecture.md#fcl-11)) and <a id="fcl-12"></a>**FCL-12**
  ([built](architecture.md#fcl-12)): his look at a faceless short with the depth push, and his
  listen to a full faceless short on the free draft voice (drafts only, or more).
- How to test, written out for him (9 Dec, [Verification](verification.md#georges-checks)):
  FCL-11, FCL-12, LAY-5, <a id="fx-1"></a>FX-1, <a id="gfx-9"></a>GFX-9, <a id="snd-2"></a>SND-2,
  <a id="lay-3"></a>LAY-3 and <a id="ftg-2"></a>FTG-2. They stay here until he has tried them.
- Greek: a longer real Greek recording (EL-B is 13 s), later (George, 9 Dec).

## Later: a better person cut-out (LAY-6)

| ID | Work and acceptance boundary | Size |
|---|---|---|
| <a id="lay-6"></a>LAY-6 | **Remove the background properly** (George, 9 Dec: "Background is not removed well" in the Presenter cut-out, LAY-4; the same matte drives FX-1 and LAY-5). Seen on his 8 Dec recording: the cut-out keeps his black gaming chair, half-clear smudges of the bag and bed behind him and faint pillows. Causes: MediaPipe selfie segmentation (450 KB) is a small model; the camera picture is squashed from 16:9 to 256×256; each matte is blended 35% with the last (it lags a move); its soft values are used as they come, so a 30% "maybe person" shows the room through. Work: try MODNet (Apache-2.0, 26 MB, CPU) and BiRefNet lite (MIT, 115 MB fp16, needs the GPU pack for a long recording) on his recording with the `matte_probe` sheet (frame beside its cut-out over magenta); keep the one that drops the chair and the clutter; keep the camera's shape (pad, not squash), sharpen the edge against the full-size frame, drop the lag, and store a finer matte. George's OK to download the two models for the test is still needed. Acceptance: on the 8 Dec recording at 5, 15, 30 and 45 s the chair and the clutter are gone and the hair and shoulders keep a clean edge, in a probe sheet George sees; preview and export match (`gpu_cpu_camera_backdrops_within_tolerance`). | M |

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

## Later: gaming

| ID | Work and acceptance boundary | Size |
|---|---|---|
| <a id="gam-1"></a>GAM-1 | **Gaming short formats (gaming milestone, after shorts).** From Niche Machine: per-clip framing (`focus`, `focus_y`, `zoom`) to keep burned-in game UI out of 9:16; two clips stacked and lined up on one moment; stunt attempts split at restarts, fails first, the landing with a slow replay; myth tests with a verdict card; a 5-to-1 ranking. Not its "moments" scan: George turned down a gaming highlight finder. | L |
| <a id="gam-2"></a>GAM-2 | **Keep game moments: what is left.** Steps 1 and 2 are built ([Architecture](architecture.md#gam-2-built)): `silence` `protect` with `keepGameMoments` keeps game speech and action (input bursts, game loudness spikes) and cuts only dead time. Left: (1) a switch and the action sensitivity in the Cleanup panel; (2) a check on a real fullscreen gameplay recording that AeroShoot captures keys and mouse in fullscreen, and tuning of the 4 s minimum and the spike level on it; (3) screen motion or a short-clip check ([GAM-6](#gam-6)) only for unclear stretches such as car radio vs cutscene. | S |
| <a id="gam-4"></a>GAM-4 | **Gaming captions: what is left.** Built so far ([Architecture](architecture.md#gam-4-built)): camera only while talking, the blurred-screen background, a shortest time on screen, captions kept off the camera. Left: accurate split/join counts on the caption track, and caption styles that look clearly different (outline, pop, word colour, position per layout). | S |
| <a id="gam-6"></a>GAM-6 | **Enriched storyboard and short-clip inspection for multimodal agents (Antigravity / Gemini).** Keep enriched storyboards as the default path (fast, cheap, exact word/time bounds): add **game-speech spans** (system audio) and **input/loudness activity summaries** per stretch alongside `storyboard` (`coarse`/`fine`) and `timeline_view`. Add a read-only **short-slice export tool** (rendering a 5–20 s low-res mixed MP4 or WAV/MP3 range to a scratch path for `read_file`) and update `mcp/skill/rules.md` so Antigravity/Gemini uses native audio/video only as a tie-breaker on ambiguous stretches (e.g. GTA car radio vs. mission dialogue) and to spot-check cut sound, never over full recordings. Optional later step: multimodal payloads in `ai/client.rs` if in-app passes call Gemini via OpenRouter directly. | M |

## Next: edit for watch time (RET)

George (13 Dec) guessed the agent is never told to edit like a professional editor whose goal
is high view duration. Right for the long video: `mcp/skill/rules.md` frames the agent as running
passes in order and reporting back; the Tutorial and Gaming methods never name the viewer's
watch time; the app's filler prompt says "be conservative". Only the clips/shorts prompt (hook
first, payoff last) and the faceless script reviews (`leave_points`, `hook_score`) aim at it.

| ID | Work and acceptance boundary | Size |
|---|---|---|
| <a id="ret-1"></a>RET-1 | **Say the goal once.** A "The goal" paragraph at the top of `rules.md`: work like a professional editor whose goal is that viewers watch to the end; the first 15 s show what the viewer gets; no dead air, repeats or tangents; something changes on screen every few seconds; each part ends on its payoff; never cut what the viewer needs to follow (a step, a result, the game moment); the user's rules and the preset win. One line per long-form method (Tutorial: the result first, steps never cut; Gaming: dead time out, the action and its payoff kept). Acceptance: skill tests pass, the text is said once, `the_tool_list_stays_small` holds. | S |
| <a id="ret-2"></a>RET-2 | **Retention review pass.** After cleanup and before export, one cheap AI pass over the edited transcript and pace numbers (gaps, shots and changes a minute) lists at most five places a viewer is likely to leave (slow opening, no hook in 15 s, a long stretch with nothing changing, a tangent, a repeat), each with its words and a fix the user accepts as a batch: a cut, the result moved to the front as a hook, a zoom or layout change. Uses the faceless review's `leave_points` idea. Acceptance: on a made-up take with a planted slow intro, tangent and repeat, all three are listed with their fixes; AI mocked in tests, cost listed. | M |

## Next: high-energy edits (HYP)

George (13 Dec) likes the dense gaming edits of Caylus and Foltyn: a sound, a snap zoom, a
pop-up word or a shake on every joke, fail or win. He likes doing it as passes, "how editors
work". Analysis: [High-energy edit style](https://claude.ai/artifact/8CpakX5Dcw2Sf7XHDZSBxr).
Build the general style, never their branding or assets. HYP-1 to HYP-6 need nothing from
George; HYP-7 waits for his references and picks.

| ID | Work and acceptance boundary | Size |
|---|---|---|
| <a id="hyp-1"></a>HYP-1 | **Moment finder pass.** One list of moments in edited time, each with a kind (joke, fail, win, shock, reaction) and a strength, from CLIP-2's loud lines and phrases (`lively.rs`), GAM-2's game loudness spikes and input bursts, and one cheap AI pass over the transcript for punchlines; laughter and sudden quiet where the recording has them. A tool and a status line; stored per project, cleared when the edit moves past it. Acceptance: on a made-up gameplay take with planted reactions and spikes, every planted moment is found within 0.5 s and no more than one extra a minute; AI pass mocked in tests, cost listed. | M |
| <a id="hyp-2"></a>HYP-2 | **Snap zoom, shake and flash.** New effect kinds beside FX-2's: a snap zoom (1.1-1.6x on a point or the face, reached in 0-3 frames, held, snapped or eased back), a shake (amount, length, decay; seeded so preview and export match) and a white or colour flash. Drawn on the GPU and the CPU path alike. Acceptance: GPU/CPU parity tests; a smoke render with one of each and frame snapshots described in the PR. | S-M |
| <a id="hyp-3"></a>HYP-3 | **Hype pass.** For each HYP-1 moment, by kind and strength: a sound from the library (tags per kind), a HYP-2 zoom or shake, and sometimes a HYP-4 pop word; a density per minute and spacing rules from the style (`sound.cues` caps become style numbers, today 6 a minute and 1.5 s apart); never inside graphics or cut time; ducked under speech. Proposed as one batch the user accepts, one undo step; running it again replaces its own clips. Acceptance: on the HYP-1 take at 12 a minute, the batch holds 10-14 a minute, none closer than the spacing, and the smoke export plays them where listed. | M |
| <a id="hyp-4"></a>HYP-4 | **Pop words, fast.** Short punch words ("NO WAY", "+1 STAR") that bounce in with an overshoot, drawn by the caption renderer in the style's type and accent (no HyperFrames render, so 20 a video cost nothing), placed by HYP-3 or by hand, kept off the camera and a short's platform bars. Acceptance: renderer tests at 16:9 and 9:16; a contact sheet in the PR. | S |
| <a id="hyp-5"></a>HYP-5 | **High-energy preset and style.** A built-in preset from Gaming: tight cuts, Pop captions with emphasis, faster camera punch-ins, music bed on, then the HYP-1 and HYP-3 passes as steps; a style with the density numbers. First numbers are guesses from editing guides; HYP-7 replaces them. Acceptance: a headless dogfood edit of a made-up gameplay take runs every step with `serve --autopilot` and exports. | S |
| <a id="hyp-6"></a>HYP-6 | **Extras.** Freeze frame (hold a frame for a time, with an optional spotlight or arrow), music stop on a moment and back in with a hit, voice effects on a word (pitch up, echo) and a bleep over a word. Each an edit the hype pass can propose. Acceptance: one of each in a smoke render, audio checked by levels, frames described. | M |
| <a id="hyp-7"></a>HYP-7 | **Waits on George (after 20 Dec).** His 2-3 video links per creator measured through RES-2 (cuts, zooms and sound hits a minute; needs a small sound-hit counter) to set HYP-5's numbers; the meme sound and sticker pack (free lookalikes, his own pack, or both); gaming only or tutorials too; the default density. | M |

## Deferred work

Order within the table is the suggested order. None supersedes the shorts style or George's next
real edit.

| ID | Work and acceptance boundary | Size |
|---|---|---|
| <a id="loop-1"></a>LOOP-1 | Use accepted/rejected proposals, restored cuts and redone graphics to propose improvements to methods, styles and templates. Built so far: [Architecture](architecture.md#loop-1). Left: across projects, and proposals for style and template changes (their own review step), once George has corrections to learn from. | L |
| <a id="cost-3"></a>COST-3 | Cheaper narrow reviewers, retained only if EVAL-1 quality holds. Built so far: [Architecture](architecture.md#cost-3). Left: rerun the English cases (their transcripts are on George's disk) and EVAL-1. | M |
| <a id="ver-1"></a>VER-1 | Repeat Windows bridge-to-export verification on macOS when macOS work resumes. Built so far: [Architecture](architecture.md#ver-1). Left: needs a real Mac: the windowed app (preview window, Swift playback bridges, audio out), the installed app's socket with a real agent (Claude app, Codex), and a real `.aero` from AeroShoot. | M |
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
