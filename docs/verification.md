# Verification and maintenance

Measured results, procedures and the acceptance runs still missing.
[Roadmap](ROADMAP.md) owns the work left to do.

## George's checks

How to try each check his 9 Dec review asked about. Each needs a project with a screen and camera
recording unless it says otherwise; "ask your agent" means Claude Code or Codex with the app open.

<a id="new-in-batch-b"></a>
### New in the layout build

- **UI-29, one layout.** Edit one real video from start to end. Move a panel, close the app, open it.
  Judge: is anything harder to reach than before, and did your change stay?
- **UI-30, fill the window.** Point at the timeline and press **F**, then **F** again; the same over the
  preview while it plays. Judge: does the picture play on, and is everything back as it was?
- **UI-31, rows that fit.** Open a video with many tracks. Judge: can you read every row without scrolling?
- **UI-32, Export.** Press **Export** in Edit, then in Clips with three ticked. Open **Upload to YouTube**.
  Judge: does the page show all you want to see? (Nothing goes up until you press the upload button.)

### New in batch B (23 December)

- **UI-26, background work.** Open the GTA 6 project and click the line at the bottom left
  ("Drawing graphic 3 of 40"). Pause one job, go on, cancel it, try it again. Judge: can you say
  from that list what the app is doing?
- **SND-16, audio switches.** **Inspector** → **Audio**: switch "Polish my voice" on and off, or pick
  another noise method. Judge: does it light at once, and does the bottom bar show the clean-up?
- **SND-17, voice help.** In the same place, once the clean-up is done, play **Before** and **After**.
  Judge: do you know what each of the three does, and do you hear the difference?
- **PUB-4, before an upload.** In **Clips**, open Clip 1 → **Export** → **Upload to YouTube**. Change its title and
  export it. Judge: does the page show all you want to see? (Close it: nothing goes up
  until you press Upload.)
- **UI-27, Shorts layouts.** In **Shorts**: **File** → **Layout for tall videos**, and try each. Judge: which one do you keep, and does the divider go small enough?
- **UI-28, Agent tab.** After an agent run, look at the **Agent** tab. Judge: one scroll bar, and
  does each line say what was added?
- **FIX-12, updating.** Install this build over the old one while the app is open or just closed. Judge:
  does the FFmpeg message stay away?
- **MEM-3, B-roll.** Add your free Pexels key (pexels.com/api) in **File** → **Settings** →
  **Accounts**, then ask your agent to go through the whole GTA 6 video for B-roll. Judge: at least 10
  that fit, and none twice?

### New in batch A (23 December)

- **GFX-12, your face stays free.** Open the GTA 6 project, make a 9:16 clip of the first 21 s in
  **Shorts**, and play it. Judge: do the myth cards and the verdict sit over the gameplay, at a good
  size, and does anything touch your face?
- **SND-18, louder clips.** Export that clip and play it beside another short on your phone. Judge:
  is it as loud, and are the sound effects still strong enough?
- **MEM-2, B-roll.** Ask your agent to put a moment of the other GTA recording over a line as
  B-roll. Judge: only the game shows there, and your live camera stays.
- **LAY-7, layouts.** Ask your agent to pick layouts for a video with no layouts made by hand.
  Judge: does any shot flash by?

### New on 23 December

George went through the installed build of PR 213 on 23 December. Good: graphics thumbnails, the time
ruler, the player bar, export pausing playback, the Agent tab, torn paper speed, all nine overlays, the
sounds by job (keep all) and the arrow. The preview's shape is good in Edit; Shorts is
[UI-27](architecture.md#ui-27-built). Still to look at:

- **UI-19, the preview's shape.** Switch between **Edit** and **Shorts**, drag the dividers beside
  the preview, and open and close a side panel. Judge: are there black bars, and does the picture
  lag or flash black while you drag? (If you moved panels yourself, that layout is kept.)
- **TAKE-1, said twice.** Ask your agent to look for retakes in the GTA 6 project. It lists pairs
  that say the same thing. Judge: are your four there (0:21, 0:59, 3:30, 4:44), and is any pair
  one that should stay?
- **MEM-1, memes and B-roll.** Ask your agent to propose reaction clips for the GTA 6 project.
  It should offer 3 to 5 with the time and the words, and place only what you keep. Your own
  clips come first in **Media** → **Memes & B-roll**. Judge: are they on real jokes?
- **SND-14, sounds on graphics.** In a GTA 6 project ask your agent to add a sticker, a verdict and
  a red arrow. Judge: does each come with a fitting sound, at a good level under your voice?
- **SND-15, fewer effects tracks.** Add or move one sound effect in the GTA 6 edit. Judge: the
  effects sit on fewer tracks and everything sounds as before.
- **DIR-1, spoken directions.** Record a few seconds and say "Editor, zoom in here" (or
  "Μοντέρ, κάνε ζουμ εδώ") as its own sentence. Open it, transcribe, then the **Notes** tab on the
  right, beside Joins. Judge: is the direction there, and is anything there that isn't one?
- **GRD-1, camera colour.** Edit tab, Inspector, **Style**, down to Camera colour
  (in Frame): press **Auto**. Judge: on a dull or
  yellow camera, does your face look natural? On your usual setup it should change little or
  nothing. **As filmed** takes it off. It changes the style, so other projects with it follow.
- **SCR-1, your script.** Record a short lesson from a script, saying one line twice and leaving
  one out. Edit tab: **Notes** on the right, then **Script**: paste it there, then transcribe and
  tell your agent "cut this against my script". Judge: did it keep the right take, name the
  missing line, and are the names from your script spelled right in the captions?
- **NOTE-1, timed notes.** Edit tab: play, then **Note** under the preview. Drag on the picture,
  type a line, Enter. Click it in the **Notes** tab: the preview goes there and shows the circle.
  Then ask your agent to go through your notes: each moves to Done with what it did.
- **AGT-6, agent activity.** **Agent** tab, and ask your agent for something long, like
  transcribing. The card there and the pill at the top right say the same thing, with a clock.
  Try **Stop** in the card.
- **SAY-1 and CHK-3, new notes in the check.** **Export** at the top right → "Check of the edit":
  graphics that don't match what you say, the picture flashing between two graphics, zooms out
  and straight back in. Judge: which notes are wrong?
- **Export while the preview plays.** On a test project, start an export and press Play. Judge:
  does anything freeze or stutter?
- **Camera frame.** Inspector → Style → Frame: camera border off and on, "Torn paper", thickness
  and colour. Judge: does the torn edge move at a good speed?
- **MAC, the installed app.** On a Mac, open the `.dmg` from Finder, edit and export a real
  recording ([MAC-8](mac-roadmap.md#mac-8), [MAC-13](mac-roadmap.md#mac-13)).

### From 9 December

- **FCL-11, a slow 3D push on a picture.** Ask your agent: "add a Picture graphic with <a picture
  or a frame of the recording> and give it a depth push". The app makes a depth map of the
  picture on this computer (a 27 MB download the first time), then the graphic plays with the
  camera slowly moving in: near things grow and drift more than far ones. Select it: Inspector →
  Clip → "Camera push" (0 flat, 1 default, 2 strong). Judge: does it look like a camera move
  or like a warp; any tearing at edges (hair, thin objects)?
- **FCL-12, free draft voice.** Open a faceless production with a reviewed script → Voice →
  "Free draft". It reads the script on this computer with a free voice (Kokoro, about 98 MB the
  first time, 30 s to load), then places it and times its words with Parakeet on this computer (its model downloads once if it isn't there). Play it. A draft can't be accepted or uploaded. Judge: good
  enough only to check timing and pictures before paying for the real voice, or good enough to
  publish? Voicing again without "Free draft" replaces it with the channel's paid voice.
- **LAY-5, a graphic behind the person.** Have the camera on screen (the bubble, side by side,
  Presenter or the camera full screen) with a graphic playing over it. Select the graphic on the
  timeline → Inspector → Clip → switch "Behind the person". The first time it waits a moment
  for the person's outline. Judge: the person stands in front of the graphic; are the edges
  (hair, shoulders, hands) clean?
- **FX-1, the room behind you.** Inspector → Style → Frame → "Behind the person": None, Blur,
  Remove or Colour. Play a part with the camera showing. Judge: Blur leaves a dark halo round the
  hair: is it acceptable? With Remove and Colour, are the edges clean?
- **GFX-9, the two 3D graphics.** Media → Graphics: "Scene title" (a title over turning 3D
  blocks in the style's colours) and "Device" (a picture or a frame of the recording on a 3D
  laptop, or a phone in a short). Add each with + and play it. Judge: would you use them in a
  real video? Say what looks off.
- **SND-2, sounds on graphics.** No sounds are chosen yet, so first: Media → Sounds, listen, and
  tell your agent which sound to play when a graphic comes on, which for a pop inside it and
  which when it goes off. Then ask: "add sound cues to the graphics". They go on their own
  "Graphic cues" track, quieter under speech, one undo step. Judge: do they help or distract,
  and which sounds to keep.
- **LAY-3, short camera and screen shots.** Inspector → Video → Layouts → Rules → switch "Short
  shots: screen 2-8 s, camera 2-5 s, then a punch-in" (and "Shots a minute", 3 by default) →
  "Pick from the recording". Play it. Judge: does the switching feel paced or restless? "Clear
  picks" takes it away.
- **FTG-2, B-roll from your own footage.** B-roll is other footage laid over your voice: while
  you say "I opened the dashboard", a clip of the dashboard; a product close-up; a shot of you
  at the desk. Import such a video into Media, then ask your agent: "put B-roll from <that file>
  over the part where I talk about <topic>". It proposes the placements; accept them. Its
  picture plays above the recording with its own sound off; your voice and the cuts don't move.
  Judge: are the moments it picks right?

## Faceless and publish acceptance

Implementation present is not production acceptance. No live calls were made in this pass.

| Work | Evidence already recorded | Still required |
|---|---|---|
| FCL-0/1/2 | Prior dev-app production creation at 9:16; 7 Nov discovery 712 stories/25 s, 8/8 funnels; one real quote accepted and a planted number refused | Rebuild a complete research dossier on a new story; labelled grouping calibration. GAP-013/026 limit address/quantity assurances. |
| FCL-3 | Script/review validation and MCP exist; Script panel (CL-13, 20 Nov) with a backend test and a mounted test | Full new-story script/review by an agent, and the panel on a real production in the app. |
| FCL-4 | One historical speech call checked model/voice, plus unit/fixture tests | After GAP-004/008/027, voice a real script, regenerate a changed take, check new asset/transcript/cues and have George listen. No current paid pricing guarantee. |
| FCL-5 | Earlier notes report four Broadsheet templates passing 16:9, 9:16 and split gate; 509-image catalogue built in | Finish dedicated parts/browser and inspect a phone-size contact sheet. Full current Linux gate remains CL-9. Assets and licences remain in their catalogue/LICENSES notes. |
| FCL-6 | Word/action cues and visuals gap-fill tests; picture intake (file, drawn with a fake image model, record, undo, check findings) and the `picture` part gated empty, with a library picture and with a screenshot | One complete agent-built film: verify coverage, pacing, word starts, reading holds, variety and render frames. Phone clearance limits are GAP-030. |
| FCL-7 | 17 Nov: faceless presets set music 18 dB under speech and choose a calm bed and `hit-soft` opening; `smoke_faceless_bed_sits_under_the_narration` measured −14.1 LUFS, bed 18.3 dB under speech (tones on the fixture, lavapipe) | Listening to a real production's bed and opening. |
| FCL-8/PUB-1 | Shared package editor, thumbnail constraints, package-stage test; 20 Nov: generation tests on mocked replies (1376×768 and square in, 1280×720 JPEG under 2 MB out, flat picture flagged at 160 px, style rules and references in the request) and one live draw (1376×768 PNG, $0.067) | George judges real generated thumbnails. |
| PUB-2/FCL-9 | 17 Nov: release recheck tests (`faceless::release`, `the_check_before_sending_stops_a_new_post_but_not_a_retry`) pass on mocked pages. Mocked lost-reply upload test passes; package/upload stage hooks exist; old handoff recorded Zernio channel connection | First private upload done 23 Dec (a 21 s vertical clip, approved by George: up in 19 s, YouTube reported private); made-list behavior, including failed/uncertain replies. GAP-002/011/016/027 remain. |
| FCL-10 | MCP methods/operations exist; `first_steps` faceless plan by stage (no paid step, sound steps not repeated) and an opened production's plan | Long and short idea→approved private upload EVAL-1 with corrections, app/provider/agent costs and elapsed time. Do not report the old Python pipeline as required runtime. |

**First full short in a cloud session (9 Nov).** `aeroedits serve` ran the app with no window and
an agent drove it with `aeroedits do`: discover (Treg $0.019), a new story (Apple's HALO robot
paper), research (13 facts from the arXiv paper, Humanoids Daily and AppleInsider, `ready`),
script, three independent reviews (one fairness blocker fixed), voice (OpenRouter, 7 scenes,
54.4 s, about $0.04; the heard check passed once GAP-042 was fixed), 9 Broadsheet graphics,
`op: visuals` clean, then `aeroedits render` at 1080×1920: 54.43 s, −14.2 LUFS, 3.3 MB. The
saved production (`test/productions/apple-halo-robot`) restored into a fresh folder rendered
frame-identical (SSIM 1.000). Nobody listened to it; George has the MP4 in the project files.
Found: GAP-039..043. Not done: package, thumbnail, upload.

Historical Treg measurements from 8 Nov (not rerun): discovery with X/Reddit $0.0099 in one
run; later filtered search $0.015, demand for ten stories including first channel refresh
$0.040, X suggestions $0.0036. These are example invoices, not a price promise or a total-video
budget. Current per-call/search guards live in source. No own-channel outcome calibration exists.

## Working safely

Build commands and prerequisites live in the [root README](../README.md). Test on copies of
recordings, never the originals. Use a separate dev profile/pipe and scratch project. Stop
Rust hot reload during agent runs and exports; do not race `cargo test` or `cargo build`
against `cargo tauri dev` in the same target directory.

For a code change, run the relevant behavior/regression tests. Front-end store tests live in
`front-end/tests/` (`npm run test:cleanup`); backend tests run from `src-tauri`. For changes to
media or rendering, include the appropriate real-recording probe and preview/export parity.
For docs, run `python scripts/check_doc_links.py --all` (or `python3` on Linux).
That checker validates local file targets, not fragments or remote URLs; inspect changed
anchors too. On this Windows sandbox, redirect TEMP/TMP to a writable workspace folder
for persistence tests; the default sandbox temp path denied an atomic folder operation.

## Agent edit evaluation (EVAL-1)

Rerun after cost or quality changes. Keep the build, model, exact prompts, settings, reference
assets, tool trace and outputs with the run. Compare output quality and human corrections,
not just call count. Agent charges below exclude transcription/review provider spend and
human work; the simulated user judged frames and levels, not sound by ear.

### Setup and procedure

- Long-form input: a copy of `Documents/AeroShootRec/Untitled 22 Oct 2026 2.aero`, 7:10,
  screen + camera + mic + system audio + telemetry, a TX Flow/PaperTrade tutorial.
- Take input: a copy of `Untitled 22 Oct 2026 3.aero`, 1:40, camera + mic in two segments,
  about Hermes Agent. It is intentionally a different topic; unrelated tutorial footage
  should not be forced beneath it.
- App: dev build with `AEROEDITS_MCP_DEV=dev`, fresh project from the copied recording.
  Do not edit Rust while the run is in progress.
- Runner: [run.sh](plans/eval/run.sh), one headless Claude Code turn at a time, with an empty
  agent working directory and only AeroEdits MCP. The script pins the historical model
  `claude-sonnet-5-5`; record any model substitution as a changed condition.
- Set `EVAL_DIR` to an absolute scratch run folder containing `mcp.json` pointing to the
  dev executable with `--mcp-stdio`. Pass absolute prompt-file paths because the script changes
  directory. From Bash: `bash <repo>/docs/plans/eval/run.sh T1 <prompt-file>`, then pass the
  returned session ID as the third argument for subsequent turns.
- Sequence: T1 edit the tutorial automatically and stop before export; T2 add graphics;
  S1 make a short from the take, clean it, add helpful footage/graphics and stop before export.
  Preserve the exact historical prompts from run logs for strict comparisons; these descriptions
  are summaries, not verbatim prompts. Record answers to any questions and any accepted proposals.
- [tokens.py](plans/eval/tokens.py) reports context and tool-answer size, including images.
  Resumed sessions report cumulative cost: calculate each turn by subtraction.

Assess cleanup accuracy, protected word tails, correct short targeting, style coherence,
readability, meaningful graphics and revisions needed. Count redundant questions for saved
choices, unsolicited layout/webcam questions, and repeated single-frame reads where one sheet
would suffice. A missing online-upload authorization is a legitimate question. Check the
selected short before its export, even when the test itself stops earlier.

### Useful measured baselines

| Run | Tutorial T1 | Graphics T2 | Take short S1 | Combined |
|---|---|---|---|---|
| 4, 24 Oct | 13 calls, $0.191 | 5 calls, $0.080 | 13 calls, $0.122 | 31 calls, $0.393 |
| 5, 1 Nov | 18 calls, $0.237 | 13 calls, $0.161 | 26 calls, $0.293 | 57 calls, $0.691 |

Run 4 ended at 36.8k tokens after T1, 44.6k after T2 and 53.6k after S1. The tutorial was
5:46, with 114 mouth noises muted, 70.3 s of pauses removed, 12 zooms and five chapters.
Graphics were six text cards; the short stopped at an acceptance batch.

Run 5 ended at 39.8k, 56.9k and 88.4k tokens. Tutorial cleanup was similar (5:48.65), but four
of six graphics illustrated the content rather than merely naming it; three were lengthened
for reading. The short was 31.5 s, renamed from its own words, face framed, with emphasis
captions and three graphics. This is more work than run 4, not a like-for-like cost regression.
It asked about online transcription because the dev profile had not allowed it.

Run 5 found four issues fixed under QUAL-5: `check` did not address a short, the graphics guide
was read twice, a fix was reported while its render was pending, and count-up currency styling
was weak. ElevenLabs key rejection remains a local setup issue.

**S1 rerun, 1 Nov, after COST-5/QUAL-6:** 22 calls instead of 26; zero preliminary `more`
argument lookups instead of three. It made the same kind of short (100 s → 32 s, 42 noises
muted, one false start cut, three graphics, no unrelated footage). Cost was $0.307 versus
$0.293 with another online-authorization turn. Context was 49.1k versus 88.4k because this
was a fresh session; do not attribute that difference to schema compression. It stopped
before export and did not run `check`. It flagged a stray opening “Hermes” for the user.

## Speech review evaluation

Probe: `src-tauri/src/ai/review_probe.rs`. Labels and the synthetic Greek generator remain in
[plans/review-eval](plans/review-eval/). English case files refer to recordings in George's
Documents folder; they are not portable fixtures until those transcripts are supplied.
Greek EL-A and EL-B transcripts are included. The probe resolves relative transcript paths
beside the case file.

From a configured PowerShell build environment, in `src-tauri`:

```powershell
$env:AEROEDITS_REVIEW_CASE = (Resolve-Path ../docs/plans/review-eval/en-b.json).Path
$env:AEROEDITS_REVIEW_ENGINES = 'rules,local,cloud'
cargo test --release --lib --features local-llm review_probe -- --ignored --nocapture
```

Use the Vulkan/LLVM/Ninja environment from `scripts/build-windows.ps1` and a short target
path for the local-LLM build. Cloud runs use the configured provider and spend credits;
`rules` can run alone. `AEROEDITS_REVIEW_DUMP=1` dumps numbered words for blind labelling;
`AEROEDITS_REVIEW_OUT` redirects reports, which otherwise go to a temporary folder.
`AEROEDITS_REVIEW_CLOUD_MODEL` overrides the saved model.

Labels distinguish must-cut spans from optional judgement calls. A must span is missed unless
most words are cut; a cut is wrong when fewer than half its words are labelled must/optional.
Measure merged rules + model results, exactly as the app applies them.

Recorded on 21 Oct, RTX 3060 12 GB / Ryzen 5 3600, Qwen3.5 4B Q4_K_M locally versus the
configured OpenRouter `openai/gpt-6-luna`:

| Case group | Rules misses / wrong spans | Local misses / wrong spans | Cloud misses / wrong spans |
|---|---|---|---|
| EN-A/B/C, 18 must spans | 11 / 2 | 9 / 12 | 5 / 2 |
| EL-A synthetic, 19 must spans | 15 / 0 | 10 / 1 | 1 / 0 |

The cloud's two English wrong spans came from the rules; the local model added ten wrong
spans. Local review took roughly 3–12 s plus loading; cloud 12–38 s. This is a small sample,
not a general model ranking. Local candidates missed some reworded restarts and encouraged
blind acceptance of repeated phrases or meaningful “so”.

EN-D (25 Oct, fourth real English recording): cloud cut all six must fillers without a wrong
filler cut but made one wrong 12-word retake. Across four recordings, 17 must fillers supported
the decision to auto-apply cloud fillers, while retakes remain reviewable. Two-word stutter
rules improved; the defining-repeat error was fixed 26 Oct. EL-B (26 Oct) is a real 13-second
Greek sample with one retake: cloud found it, and rules found it after drawn-out-word matching.
It is too short to replace EL-A. Gemma testing was explicitly skipped, not pending implementation.

### Cheaper review model (COST-3, 28 Nov)

The app's default model was `gpt-4.1-mini`, not the `gpt-6-luna` measured above. On OpenRouter,
`openai/gpt-6-luna` costs $0.10/$0.50 per million tokens against $0.40/$1.60. The cloud VM ran
the probe on the portable cases (EL-A synthetic, 19 must spans; EL-B, 1), merged with the
rules as the app applies them. "Fast" is `cloud-fast` (only the flagged windows). Misses /
wrong spans:

| Model | EL-A thorough | EL-A fast | EL-B thorough / fast |
|---|---|---|---|
| `openai/gpt-4.1-mini` (3 runs; 2 for fast) | 11, 12, 8 / 1, 0, 1 | 4, 4 / 2, 2 | 0 / 0 both |
| `openai/gpt-6-luna` (2 runs) | 2, 1 / 0, 0 | 3, 2 / 0, 0 | 0 / 0 and 0 / 1 |
| `anthropic/claude-haiku-5.5` | 4 / 0 | 2 / 0 | 0 / 0 both |
| `openai/gpt-5-nano` | 6 / 1 | 4 / 3 | 0 / 0 both (5–7 times slower) |

The default is now `gpt-6-luna` (OpenAI) / `openai/gpt-6-luna` (OpenRouter), for every pass.
It is the model George had set when the English cases above were measured. The English
transcripts are not in the repo, so EN-A to EN-D were not rerun; rerun them (EVAL-1) when they
are. All the runs above together cost under $0.05.

### Retakes on the labelled recordings (2 Nov)

`rules` and `flags` engines, no model. Must-cut spans across EN-A to EN-D: 33, of them 16 retakes.
A label was corrected first: EN-D's "what is, what is" named the words across the comma, so the
rule that cuts "what is," scored as a miss; it now has that span as an `alt`.

| Rules | Missed | Missed retakes | Wrong spans |
|---|---|---|---|
| Before (with the label as it was) | 12 | 7 | 0 |
| After | 9 | 4 | 0 |

The rules now cut "volume volume" and "comp... um... Complementary". Across all 19 transcripts on
this computer (34,207 words), a prototype of the two new rules fires 3 times: those two, and "high high leverage".
Of the 4 retakes they still miss, 3 are flagged for a reviewer ("they there", "see set", "to the
lower pairs to the lower perpetuals"); on "we j-" the rules cut "j-" and leave "we". All the
remaining filler misses are flagged. The new flags add 5 across 4,444 words. These were tuned on
these same recordings, so a recording they haven't seen is the real test.

<a id="fast-against-thorough"></a>
### Fast against thorough (2 Nov)

The same OpenRouter model from settings, once each on EN-A to EN-D, merged with the rules, after
the changes above. `cloud` reads every word, as a thorough review does; `cloud-fast` reads the
candidate windows, as a fast review does. An agent reviewing in-house was not measured.

| Review | Words read | Time | Missed (of 33) | Wrong spans |
|---|---|---|---|---|
| Thorough | 4,444 | 139 s | 5 | 4 |
| Fast | 2,484 | 129 s | 2 | 3 |

One run each on a small sample, so this does not show fast is better; it does show that reading
every word did not catch more here. Both still make wrong cuts, thorough on "pretty" said for weight
and "kind of", fast on two restarts it misread ("you can select purple", "So the capabilities,"),
which is why retakes stay reviewable. The 25 Oct wrong 12-word retake did not recur.

## Verified behavior and remaining limits

On 2 Nov, with a dev build on copies of real projects: `check` of the 25 Oct short took about 4 s
with renders in place and found words under the bottom band on all 4 graphics and captions hidden
on 2; a frame at 22 s bore out what it said of "Proof". A 9-minute video with 13 graphics took 18 to
26 s and was clean. With no renderer installed, it says the frames weren't checked. The export
dialog and Shorts tab show the same findings. The face finding has only unit tests on these
projects: no graphic there covered a face.

A saved workflow was proved on a second tutorial (AUTO-3): saved on a copy of `Agent test` with one
exception (no chapters) and one check (no zoom in the first 5 s), then followed from a copy of
`Untitled 29 Oct 2026` by a headless agent given only "edit the open tutorial automatically with
its preset", $0.16. It left chapters alone, reported them as open and verified the zoom rule. The
first attempt ignored both, as the agent asked for `tutorial` by name and got the built-in, which
is what `meant` fixes. That project was already part-edited, so no full edit from a raw recording
has followed a workflow yet.

Recorded Windows checks cover MCP/CLI create-to-export, proposals/accept/undo, history across
restarts and agent-run undo, checkpoints, layouts, graphic install/render/library lifecycle,
style fonts/logos in exports and cancellation. Three real Codex sessions on 25 Oct exercised
writes, the library lifecycle and a logo-bearing render/export.

On 31 Oct, the real graphics gate passed the bundled templates; a Greek `prompt-reply` was
rendered in the dev app with clean frame checks. This supersedes the old blanket claim that
Greek graphics had never been tried; it does not establish all-font/all-template glyph coverage.

On 1 Nov, dev-app checks exercised Preset Run on a real take copy, graphic versions through
Inspector/CLI and undo, export waiting for face detection, and graphic-file undo restoring
text on disk, in the Inspector and in a rendered frame (SAFE-3). SND-4's sampled take had a
quiet floor around -87 dBFS. These checks do not replace listening to real joins.

Still unverified or narrow:

- Pending-save flush/ownership while closing projects, switching workspaces or undoing;
  thumbnail queue cancellation/cold dense-timeline loading and notification redraw cost;
  relinked/repeated-import preview/export cache invalidation and long-session memory. These
  are retained investigation targets, not confirmed new bugs. Reproduce on a scratch project,
  measure work/retained bytes, and add a gap.md finding only when evidence identifies a fault.

- Preset Run with online steps; FIX-9 transcription consent in a real Codex session.
- Most MCP/graphics paths on macOS; local transcription is not in that build.
- Layout performance with a real `.aero` under the perf probe; matched fast/thorough review.
- Longer real Greek speech; comprehensive graphic glyph coverage and phone-size placement.
- The 30 Oct audit fixed all five recorded defects (thumbnail churn, stale edit points,
  wrong-short delayed layout saves, stale search replies and locked transcript reads).
  Equal-revision project switching still needs the desktop previous/next-edit check; no
  dedicated automated regression covered that finding. Synthetic timings are not desktop benchmarks.

Historical Codex CLI 0.163 checks required per-tool write approval; read-only tools worked.
Tool schemas loaded on demand (about 0.9k extra input tokens/turn on 26 Oct), not the whole
list. Treat those as version-specific measurements, not guarantees about every client today.

## Performance reference

The 4–5 Oct release measurements on an 11-minute recording were: project open 52 ms;
first mic/system waveform 155/220 ms (8 ms cached); find 179 pauses 106 ms and cut them 8 ms;
edit/undo 12 ms; preview rebuild about 7 ms; audio mixer 122 ms first / 13 ms cached; seek
65 ms typical / 170 ms p95. A recorded RTX 3060 export ran at 2.6× realtime (1.8× with jump cuts).
Use `src-tauri/src/perf.rs` with `AERO_PROBE=<real recording directory>` for comparisons;
these old figures are context, not performance promises for the current build.

### The packaged Mac app (MAC-14, 22 Dec)

An M1 on battery, the release `.dmg` build, 30 s of 1080p60 from a 13:46 YouTube video in five
parts (four jump cuts). Not the same footage as the Windows numbers above.

| | Measured |
|---|---|
| Export, 1080p60, VideoToolbox | 18.5 and 16.5 s: 1.6 and 1.8× realtime |
| Memory while exporting, highest | App 335 MB, its FFmpeg processes 1.0-1.2 GB (shared memory counted more than once) |
| Preview while playing | 60 fps presented (median of 58 readings); 14 readings were under 55, most seen where playback started or the window changed |
| Drawing a frame | 11 ms typical, 15 ms p95 |
| Jumping to another place (new decoder) | 0.7 s typical, 1.4 s worst, of 9 |

Jumping was slow because the Mac started a VideoToolbox decoder for each jump. Since then the
preview decodes sources up to 1600p on the processor, as on Windows (`hwaccel_for_stream`). On the
same video, 20 jumps with `perf_preview_jumps`, two runs each:

| | VideoToolbox (before) | Processor (now) |
|---|---|---|
| A jump, typical / p95 | 570 / 1,310 ms | 140 / 314 ms |
| Playing on, unpaced | 250 frames/s | 700 frames/s |

### Dense timelines and the webview fallback (PERF-3, 2 Nov)

Synthetic project in the Vite dev build, measured from the store change through layout (not
paint), in the Browser pane while it was hidden: 8,000 clips on two tracks of 30 minutes, one
sound's waveform loaded, zoomed out, every clip moved by each edit.

| | Each clip its own block | Runs |
|---|---|---|
| Edit, median of 5 (two runs) | 829 and 843 ms | 70 and 71 ms |
| Selecting two clips | 237 and 223 ms | 40 ms |
| Elements in the page / canvases | 24,590 / 4,000 | 606 / 3 |

Clicking a run selected the clip under the pointer with its partner, and a drag on one reached
its commit. Real pointer use in the desktop app and a real dense project are not checked.

Encoders on real frames, median of 40, q82 4:2:0, one thread except where noted. libjpeg-turbo
was timed through Pillow, without its FFI or BGRA path; its files were the same size or smaller.

| Frame | `jpeg-encoder` 0.7 SIMD (app) | libjpeg-turbo 8.0 | `image` 0.25 | `jpeg-encoder`, 4 threads, 4 bands |
|---|---|---|---|---|
| Screen, 720p | 7.6 ms, 114 KB | 2.9 ms, 114 KB | 23.5 ms, 132 KB | 2.9 ms |
| Screen, 1080p | 16.8 ms, 224 KB | 6.2 ms, 224 KB | 58.6 ms, 271 KB | 6.6 ms |
| Noisy test pattern, 1080p | 26.7 ms, 646 KB | 9.4 ms, 629 KB | 93.2 ms, 963 KB | 10.1 ms |

Decision: keep `jpeg-encoder`. The fallback starts at 720p/30 fps, where it uses 7.6 of 33 ms,
and its worker never blocks the preview; wgpu is the normal path. libjpeg-turbo would save about
2.7× at the cost of a C library and NASM in every build, so revisit only if a machine that
needs the fallback measures encoding as its limit. Bands are not one JPEG file: the webview would
need restart markers or several images, so that column is only an upper bound.

Two alternating encoder threads, built after that. One thread makes the worker wait for draw +
encode per frame, and two let frames overlap. `perf_webview_encoders` (ignored test): the playback
loop on a copy of a real recording, 15 s a run, two runs each, frames shown per second:

| Setting | Release, 1 thread | Release, 2 threads | Dev build, 1 thread | Dev build, 2 threads |
|---|---|---|---|---|
| 720p, 30 fps (default) | 29.6 | 29.6 | 29.5 | 29.5 |
| 720p, 60 fps | 59.0 | 59.0 | 33.6-36.2 | 56.4-58.7 |
| 1080p, 30 fps | 29.5 | 29.5 | 18.6-19.0 | 29.3-29.4 |
| 1080p, 60 fps | 32.6-36.7 | 57.4-58.4 | 18.4-18.6 | 35.7-36.0 |

Encoding takes 7 ms (720p) and 16-22 ms (1080p) in release, 19 and 41-44 ms in the dev build, which
stands in for a slower machine. Time from drawn to shown doesn't change. At most 2 frames in a
run finished after a newer one and were dropped.

In the dev app (`AEROEDITS_PREVIEW=webview`, copy of a recording): 30 fps at 720p/30, 45-58 at
720p/60, 23-29 at 1080p/30 and 25-28 at 1080p/60, no errors. After a burst of 13 quick seeks,
the frame stored was byte for byte the one a lone seek gave, at 8 of 8 times. A real slower
machine and the Shorts Studio path, which uses the same encoders, are not checked.

### What the checks cost (QUAL-9)

23 Dec, on GitHub's computers. Before is PR 213's last run.

| Check | Before | After |
|---|---|---|
| Rust tests (Windows) | 16 min for the tests | 3 min; the whole job 4 |
| Linux tests | twice: 6 min and inside the cloud check | once, in the cloud check |
| Every graphic template | 35 min plus set-up | 17 to 21 min, by hand only, each computer starting with no cache |
| Cloud check (everything) | 13 min with no cache, 6 to 9 with one | 4.5 min with the shared cache, 15 with none |

- **Most of it was compiling.** `cargo test` built the crate twice, the second time for a binary and
  doc tests that hold no test: `--lib` builds it once. AeroEdits' own code is built unoptimised for
  the tests (its dependencies stay optimised): 90 s against 206 from scratch on George's PC, and the
  tests took as long (240 s against 255).
- **Each thing runs once a pull request.** `cloud-check.yml` has formatting, the Linux tests, the
  GPU set, the smoke exports, clippy and the front-end; `ci.yml` has Windows, macOS, the Tauri
  shell, Parakeet and the UI's screenshots. A documents-only pull request checks its links and stops.
- **Graphics:** the templates a pull request changes, plus five at random when it changes what they
  share (George, 23 Dec). All 42 by hand: Actions → Graphics gate → Run workflow. Do that before a
  release and after a new HyperFrames version.
- **Faceless renders** run when the faceless code changes, or by hand; the smoke tests export a
  faceless bed with captions on every pull request that touches Rust.
- **Dropped:** the smoke exports on Windows (the same pictures and sound as on Linux; the other
  Windows tests still export through Windows' FFmpeg), the empty binary and doc-test runs, and the
  second Linux run. One undo test makes 70 steps instead of 100 (the old limit it guards was 64).

### Builds and the test suite (QUAL-2, QUAL-4, 2 Nov)

One-string change in one file, `cargo build --features tauri-app`, 12-thread Ryzen 5 3600:

| File | Before | `lto = "off"` |
|---|---|---|
| `chapters.rs` | 97 and 128 s | 29 and 49 s |
| `render/mod.rs` | 101 and 102 s | 25 and 22 s |
| `commands/mod.rs` | 129 and 128 s | 49 and 50 s |

`-Z time-passes` showed `LLVM_thinlto` taking 80 of 98 s, 2 s for link and about 21 s before code
generation; the binary links in about 8 s. The test binary went from 50-56 s to 28 s. A full
dev build with the new setting took 7 min 9 s. Alternating the same source on a real recording in the dev
profile, `perf_steps_back`, `perf_look_swap` and `perf_decode_throughput` stayed within noise.
Crate splitting and sccache were not needed, and `target/debug/incremental` had reached 33 GB of
mostly old sessions, which only `cargo clean` reclaims. Release builds keep their own profile.

The installed app of 26 Oct has no MSVC Rich header, so `rust-lld` linked it, and it came from
the NSIS installer of that build. On 2 Nov `scripts/build-windows.ps1` built the final tree with
CUDA and the local model in 12 minutes: an installer of 137.79 MiB, its binary again without a
Rich header, and the binary answered MCP `initialize` and listed 32 tools. That installer was
not installed or run.

On 23 Dec the same script took about 18 minutes on George's PC: it compiled the app twice (5.5 and
6 minutes) and packed for 5.5. It now compiles once and packs with zlib: 7 min 58 s, of which 5 min
13 s compiling and 1 min 42 s packing, for an installer of 248 MiB instead of 191. `-Small` keeps
the LZMA packing for releases; that option was not run.

Suite: 708 tests and 53 probes before, in 26.6 s on its first run; 710 and 49 after removing
obsolete ones and adding shared-helper tests, 20.7 s first run, then 17.6 and 17.8 s. No warm
baseline was taken, so most of that gap may be the first run's scan. The removals were not
for speed: FFmpeg-backed tests dominate and take about 4 s each alone. Front-end: 43 to 52
tests in about 2 s. The `gpu_*` tests were not rerun.

## Dependency review

Review quarterly (next January 2027), or sooner for a security advisory, needed feature or
measured improvement. Exact versions live in source and lockfiles, not a second inventory here.

| Component | Authoritative location / coupling |
|---|---|
| Rust and build Node | `rust-toolchain.toml`, `.nvmrc`, CI workflows; keep them consistent |
| Front end | `front-end/package.json` and `package-lock.json` |
| Rust libraries | `src-tauri/Cargo.toml` and committed `Cargo.lock` |
| Graphics | `src-tauri/graphics/runtime/package.json` + lock and `src-tauri/src/graphics/runtime.rs`; HyperFrames remains pinned at 0.8.228; update its Node, Chrome and GSAP together as required |
| FFmpeg | `src-tauri/scripts/fetch-ffmpeg.mjs`; checksum-pinned month-end BtbN release, not moving latest |
| Models / GPU pack | Model download code and `src-tauri/src/cuda.rs`; hashes, model licences and ONNX Runtime/CUDA compatibility |

Read changelogs, update one component or coupled group on a branch, run Rust tests and
TypeScript checks, then relevant GPU and perf probes and preview/export parity on real footage. For HyperFrames,
run the gate on every bundled template and compare rerenders; for review models, run labelled
cases. A major migration is explicit work, never a side effect. Keep changes only with evidence
of compatibility and worthwhile benefit. Recheck licences, including GSAP redistribution
terms before bundling it differently. Candidate reviews include the Tailwind major
([DEP-3](architecture.md#dep-3)), ONNX Runtime leaving release candidates ([DEP-4](ROADMAP.md#dep-4))
and newer HyperFrames; their existence is not a reason to upgrade during unrelated work.

**28 Nov 2026 round** (early, for advisories; `cargo audit`, `npm audit`):

- Rust: rmcp 3.5 to 3.12 (three advisories, in HTTP transports the app does not use), rustls
  0.23.46, rustls-webpki 0.103.17, webpki roots 1.0.12, url 2.5.9, cookie 0.18.3, tokio 1.54.1,
  rustix 1.1.6. rmcp no longer turns on schemars' `chrono04`, so `Cargo.toml` asks for it.
  Left, no fix released: unmaintained chrono, paste, proc-macro-error, ttf-parser and the zbus
  crates; glib 0.18 (unsound, through the Tauri Linux shell's GTK 3).
- Front end: in-range updates only (Vite 8.4, dockview 8.10, lucide 1.83, Tauri api 2.13);
  `npm audit` was already clean. Every panel's computed styles match the old build.
- Graphics runtime: hono 4.13.23 and @hono/node-server 2.1.11 in the lock; undici 7.30.2 by an
  npm override (HyperFrames 0.8.228 pins 7.25). A runtime already installed keeps its old copy
  until HyperFrames, Node or Chrome changes.
- `ort` is still a release candidate (rc.15), so DEP-4 waits.

**1 Nov 2026 round:**

- Vite 5.4 to 8.3 with plugin-react 6: `minify` is a boolean now, and the test runner bundles
  with esbuild, a dev dependency of its own.
- React 18.3 to 19.3, with dockview-react 8.8 and lucide-react 1.66: `useRef<T>()` needs its
  first value, the test harness reads React 19's dispatcher, and the workspace registers the
  dock api again after StrictMode's second run.
- HyperFrames 0.8.162 to 0.8.228: same Chrome, Node and GSAP. The gate passes every template,
  renders are identical (4K within SSIM 0.9995) and the gate is about 10% faster.
- Tailwind 4 was tried and not kept (DEP-3). `ort` stays at rc.13, since it is still a release
  candidate (DEP-4).
