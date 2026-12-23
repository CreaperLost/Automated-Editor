# Handoff

Updated 23 December 2026. This document owns standing decisions, ideas never to pitch again,
machine-only context and questions for George. Setup commands: [AGENTS.md](../AGENTS.md) and
[README](../README.md#development). Implementation: [Architecture](architecture.md). Work:
[Roadmap](ROADMAP.md).

## Where things stand

- George edits real videos in the installed app on a Windows PC, tests there, and sends
  screenshots. The first full edit (GTA 6 myths, 5:26, two recordings) was a test: "overall the
  video feels good". The notes from it are the first section of the [Roadmap](ROADMAP.md#gta6-findings).
- George went through everything built so far on 23 December. What is still unproven is under
  [Checks waiting on George](ROADMAP.md#checks-waiting-on-george).
- Two YouTube channels: **The Aero** (GTA, in Greek, long videos and shorts) and **Aero** (AI
  education, in English, mainly long videos). Zernio is connected to Aero only; The Aero has to be
  connected before a GTA video can go up. The first private upload worked on 23 December.
- The Mac version is in `main` ([Mac roadmap](mac-roadmap.md)). George builds the Mac installer
  on a Mac and puts it in the GitHub release.
- Direction after the current notes: [Aero Studio](transition-to-aero-studio.md), one app for
  ideas, recording, live, editing, thumbnails and publishing.

## Standing decisions

Treat as settled; don't ask again.

**How George works**
- An AI engineer: go technical on agents, protocols, tool design and cost.
- Short answers, no scrolling, plain words. In the app too: the people using it are not
  programmers.
- "Your call" means decide and record it as Claude's call. After "do all of them", do them and
  list the choices made without George.
- Nothing starts on its own: no timers, folder watches or unattended modes. Every step starts from
  a click or an agent's call.
- Notes given while testing go into the Roadmap; they are not fixed on the spot unless asked.
- Several items per build and per PR, and a PR opens only after its function and quality were
  checked locally (23 Dec). A check for George comes with the click path to it.
- Never export or upload a video without George's go.

**Product direction**
- Milestones: long-form tutorials, tutorial shorts, then gaming; faceless explainers (FCL) and
  publishing (PUB) were added on 7 Nov. Copying styles from videos has top priority among the
  larger plans (7 Dec).
- App first: improve the app, exposing each feature as an MCP tool or action as it is built.
- Rules with a fixed number or order go into the app's code, not into prompts (23 Dec). The review
  of the whole agent side ([AUTO-4](ROADMAP.md#auto-4)) is discussed with George before anything of
  it is built.
- **No chat inside the app.** A chat on the user's ChatGPT plan was planned and dropped the same
  day (23 Dec). The user's own agent over MCP is the way, through `aeroedits --mcp-stdio` and a
  per-user pipe or socket; no HTTP mode.
- OpenRouter for everything in AI (9 Dec). Never mention the ElevenLabs key: no reminders, no
  questions.
- HyperFrames only for graphics; GSAP vendored locally.
- Free and open source; licences must allow commercial use by its users (no non-commercial models
  or assets). Music must never need credit (CC0 or public domain only).
- Never migrate or stay compatible with old project files. Old graphic versions and folders are
  kept, even when nothing uses them (GAP-032).
- Four saved things, one rule: Style (looks), Preset (what the app and agent do for a kind of
  video, with method and rules), Layout (where things sit), Project (only this video's changes).
- A choice the preset holds runs as set; the agent never asks about it, and raises layouts and
  webcam only when the user does. Exception (7 Dec): preset, style and colour set are asked at the
  start of every video, with a look board ([KIT-9](ROADMAP.md#kit-9)).
- Agent correctness (right tool, right arguments, right workflow) beats token savings; cost still
  matters ("99% of the quality for 10% of the price").
- agentnativeinc/v2 review: signed self-update and a credential check before upload are not
  picked; don't build them unasked.

**Picture and sound**
- **The face is never hidden** (23 Dec). Graphics go over the gameplay or the screen, in 16:9 and
  9:16 ([GFX-12](ROADMAP.md#gfx-12)).
- One look for every graphic in a video (GFX-5, "very important"); the default is the light
  "app-like" library style. Graphics are never chopped by cuts. Text cards and demonstration
  graphics are equals. No Accept card for graphics: apply as one undo step. References belong to
  the style, not the preset.
- Copying graphics (8 Dec): reasons first. A copied style keeps why each graphic shows as a
  playbook; saved graphics are examples under each reason ([KIT-13](architecture.md#kit-13)).
  Proposed graphics are shown as a picture board first ([KIT-12](ROADMAP.md#kit-12)). A style
  copied for a video goes on the project before its first graphic.
- Graphic text is at least 2.8% of the screen's short side (GAP-030).
- Sounds on graphics: in tutorials only when asked; in GTA and gaming videos add fitting ones
  unasked (23 Dec). New sounds are added beside old ones, for variety. As few effect tracks as
  possible. Effects "you feel but don't notice".
- GTA and gaming: no frozen pictures, no captions of what the game says, B-roll and memes that
  people know. Captions of 4 or 5 words, big and centred.
- Captions: off in long-form, on in shorts; never under a full-frame graphic.
- Blur, remove and Presenter are not used in George's videos until [LAY-6](ROADMAP.md#lay-6).
- Zooms glide on the edited timeline. History up to 2 GB per project, no step cap; a checkpoint
  before every agent run.

**Shorts, language, faceless**
- `shorts` = made from a fresh take, `clips` = cut from the long video; never one word for both.
  Finding clips only adds.
- Language: Auto (default), English, Greek; Greek is online only. Agents transcribe
  `provider: auto` and don't change app settings.
- Faceless (7-8 Nov): writing, reviews and storyboard run in the user's agent; the app calls only
  paid media models with the user's keys. Separate graphics on the timeline. Zernio for upload, in
  the Export dialog for every video. Voice through OpenRouter: "Will",
  `elevenlabs/eleven-v4-turbo`, 1.2x atempo. X + Reddit (not Bluesky/Threads), TikTok + Instagram
  for shorts, no connected Google/YouTube accounts in Treg, searches only on click, $0.10 guard per
  search.

## Ideas George turned down: never re-pitch

- A chat inside the app, with any provider.
- Word/forced alignment ("alignment is trash"); a notes lane / "Ask AI about this" (timed notes
  with a circle came back as [NOTE-1](ROADMAP.md#note-1)); a motion preview or MP4 with sound for
  the agent (exception: 5-20 s tie-breaker slices, [GAM-6](ROADMAP.md#gam-6)).
- Learning from corrections (unless strictly data-driven and user-approved: LOOP-1), watch
  folders and batch runs, automatic on-screen secret hiding.
- OBS/MKV import or facecam detection for gaming (the recordings come from AeroShoot).
- Bad-take hotkey via keys.jsonl, logging UI Automation element names, speed ramps instead of
  cuts, gaming highlight finder, recording pickup lines in-app, previewing cuts with handles,
  pacing heat strip. Multi-angle editing: "multi-camera" means layout keys.
- Cursor/bubble micro-polish: pointer auto-hide, click ring, motion blur on camera moves,
  notification blur, hiding the bubble during silences.
- Turning down mouth noises that touch words (never mention again).
- Screen OCR (too heavy); selling features on caption accuracy.
- A demonstration-only graphics default; per-preset references.
- Re-voicing/dubbing: paused 18 Oct, open models not good enough (accent, lip sync).
- Local Greek ASR (until a good model exists). An Apple Developer account, signing or notarizing.

## Cloud sessions

Run `bash scripts/cloud-setup.sh`, then `bash scripts/check-env.sh`, then the touched checks or
`bash scripts/test-all.sh`. There is no GUI: use the smoke export and frame snapshots, or
`aeroedits serve` with `aeroedits do`, and `aeroedits render <project> --out x.mp4 --frames 6`
(with `NO_PROXY=localhost,127.0.0.1`, see AGENTS.md). Finished renders for George go to the
project files folder, not to GitHub: the repository is public.

Unit tests need no key. `OPENROUTER_API_KEY` (the main one), `TREG_API_KEY` and `ZERNIO_API_KEY`
are set in the cloud environment for small live checks: few, cheap, and named in the PR with their
cost. Names and scratch overrides are in [.env.example](../.env.example).

Setup downloads from the Ubuntu mirrors, Rust, crates, npm and GitHub release hosts. Optional
runtimes use `huggingface.co` and its hosts, `nodejs.org`, `storage.googleapis.com`,
`files.freemusicarchive.org` and NVIDIA (the Windows CUDA pack). NVENC/CUDA/DirectML, native window
and audio paths, installers and real recordings need their target computer.

## Only on George's computer

| What | Where |
|---|---|
| Real recordings (private, large) | `C:\Users\George\Documents\AeroShootRec\*.aero` |
| Projects and review renders | `Documents\AeroEdits\`, `Documents\AeroEdits reviews\` |
| App data: saved styles, presets, looks, research, faceless stories, history | `%APPDATA%\AeroEdits\` |
| API keys: OpenRouter, Zernio, Treg | Windows Credential Manager, service "AeroEdits" |
| Claude Code memory notes (their durable parts are here) | `~/.claude/projects/C--Users-George-Desktop-Automated-Editor/memory/` |
| Aero Studio screens and image prompts; UI mockups (style, not specs) | `output/aero-studio-mockup/`, `output/ui-review/` |
| Latest Windows installer | `output/installer/` |
| Old Python explainer pipeline (ported into FCL) | `Desktop\Explainer-Video-Automation` |
| Re-voice lab clips (paused) | `Documents\AeroVoiceLab\review_clips` |

## Engineering gotchas learned the hard way

- `cargo fmt`, `sed -i` and Python rewrites turn CRLF files into LF on the Windows checkout.
  Heredocs in Git Bash eat backslashes and Rust escapes: use an edit tool for those.
- Parakeet words swallow pauses: run `transcript::pauses::tighten_loose_words` before trusting
  word timings as guards or boundaries.
- HyperFrames: a measured box needs `flex: none` (the root has no height when scripts run);
  don't tween `left`/`top`; variables apply after the script; the gate renders at 1.5 s and
  2.25 s of a 3 s placement, so everything must show by then; no `'` in single-quoted variable
  defaults; test with the style's real fonts. Graphics in a project are copies: template fixes
  don't reach old ones.
- Unit tests alone missed agent behaviour (agents call `preset tutorial` before `status`): when
  a change depends on what an agent reads, run a headless agent (`claude -p`) against a dev
  build. Recipe: [verification.md](verification.md#agent-edit-evaluation-eval-1).
- `aeroedits do <tool>` can't reach tools behind `more`: use `do more --tool X --args '{…}'`.
- A project gets a new `project` id each time it is opened: read `status` before a change.
- The dev and the installed app share `%APPDATA%\AeroEdits`. Beside a running installed app, start
  the dev app with `AEROEDITS_MCP_DEV=dev`, its own `WEBVIEW2_USER_DATA_FOLDER` and
  `AEROEDITS_GRAPHICS_RUNTIME=<scratch folder>`. Test on a copy of a recording, never the original.
- Changing a style setting redraws every graphic that uses it, and an export waits for them
  ([UI-26](ROADMAP.md#ui-26)).
- Dev build speed: `lto = "off"` and line-table debug info in `[profile.dev]` (22–50 s one-file
  rebuilds); don't bring ThinLTO back. Linking with ONNX ran a 16 GB box out of memory: use
  `CARGO_BUILD_JOBS=1` for `--features parakeet` builds on small VMs.
- archive.org licence fields are often wrong; check the artist's own page before shipping music.

## Questions for George

None of these blocks other work.

1. **[AUTO-4](ROADMAP.md#auto-4):** the talk about the agent side, once the measurements are on one
   page.
2. **[PUB-3](ROADMAP.md#pub-3):** how the new way of making thumbnails should work.
3. **[LAY-6](ROADMAP.md#lay-6):** whether the cut-out in the comparison clips is good enough to build.
4. **A `.aero` recording made on a Mac** for [MAC-13](mac-roadmap.md#mac-13).
5. **[GAM-2](ROADMAP.md#gam-2):** whether car radio and in-game songs are cut as dead time unless
   George talks over them.
