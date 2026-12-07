# Architecture: how AeroEdits is built

Implementation and recorder contracts, reconciled 8 November 2026. These describe code and
intended invariants; open exceptions are explicit in [gap.md](gap.md).
Build and setup: [root README](../README.md). Product constraints: [Product](product.md).
Measured checks and dependency policy: [Verification](verification.md).

## Stack

- **Front end:** React + Vite + TypeScript + Tailwind, zustand stores, dockview workspaces
  (Edit, Shorts, Clips, Faceless). `front-end/src/lib/ipc.ts` wraps every backend command.
- **Back end:** Tauri v2, Rust. Every Tauri command is a thin wrapper over
  `commands::*_impl(&AppState, …)`; the MCP server calls the same `_impl` functions under the same
  locks (`command_lock`, then `opened_project`), to share revision/undo behavior. This is an invariant, not universal proof of ownership:
  publish commands lack handle binding (GAP-011), and checkpoint save has GAP-029's recheck gap.
- **Media:** FFmpeg (bundled sidecar on Windows/Linux) behind `media/ffmpeg.rs`; Swift
  AVFoundation bridges on macOS (`native/macos/`). Compositing in wgpu (`render/composite.wgsl`),
  with a CPU path kept at parity by tests.
- **Models in the app:** Parakeet on ONNX Runtime (CUDA / DirectML / CPU; CUDA needs
  the downloadable GPU pack), YuNet face detection, Qwen3.5 4B through llama.cpp on Vulkan
  (`local-llm` feature).

## The project and the sequence model

A project folder holds `project.json` (the edit document), `transcripts/<asset>.<stream>.json`,
`agent/proposals.json`, `graphics/<id>/`, `history/` (undo history and checkpoints) and caches. Recordings play from their own folders,
mounted at `recordings/<asset id>/`.

- **Assets and streams.** Everything playable is an asset (`Recording`, `Video`, `Image`, `Audio`,
  `Graphic`) with streams (`screen`, `camera`, `audio:N`, `picture`). All streams of an asset share
  one clock. The project's own recording is just the first Recording asset. Stream keys are
  `<asset>.<stream>`.
- **Tracks and clips.** Video tracks V1… and audio tracks A1…, all the same kind of thing. A clip
  is `{source: StreamRef, start_us, in_us, duration_us, link}`. Video clips never carry sound;
  sound is a linked clip on an audio track. Track roles: Screen, Camera, Overlay (video); Speech,
  Background, Music, Effects (audio). Mix (volume, denoise, ducking) is per audio track; clips
  have their own gain and fades (SND-1). The mixer (`media/audio.rs`) reads each sound file
  through its polish (`media/polish.rs`): denoise, then take matching (AUTO-2, `dsp/takes.rs`:
  a gain and gentle biquads per file of speech, run from a 100 ms warm-up so any chunking gives
  the same samples), ducking, the music's level under speech, normalisation.
- **Libraries** (`sound_library.rs`, `music_library.rs`): built-in sounds are compiled in and
  written once to the app folder; built-in music is too big for that, so each track is pinned
  by size and SHA-256 and downloaded from the Free Music Archive on first use. Placing either
  imports it into the project with its licence; music that needs credit is refused for the
  library and flagged by `check`. A music bed starts, repeats and ends on the song's bars when
  `dsp/beats.rs` finds a steady beat (SND-8).
- **Magnetic** ripples every unlocked track; off, cuts leave gaps and moves overwrite. Empty time
  is black.
- **Edits** are a typed `SequenceEdit` enum (including: add/move/remove track, place asset, move,
  trim, ripple trim, split, delete, delete range, link, unlink, set clip, set magnetic, set speed,
  restore cuts…), applied to a copy and committed as one revision (`project/revision.rs`).
- **Clocks: one mapping primitive.** `sequence/clock.rs` builds, from the clips that play a stream
  or asset, a map between source time and timeline time (a moment can appear twice; the earlier
  clip owns it). Transcripts, captions, word cuts, silence suggestions, zooms, layout sections,
  chapters and shorts all live in **source time** and are mapped through a clock on read, so they follow cuts,
  reorders and undo. The first-occurrence rule loses captions on repeated footage (GAP-023),
  and automatic captions currently include muted tracks (GAP-022).
- **Revisions and undo.** Every edit bumps `revision`; edits pass `expected_revision` and a
  mismatch is refused ("Stale edit revision").
- **History on disk** (`project/history.rs`, SAFE-2). Each edit state is saved gzip-compressed
  in `history/states/<sha256>.json.gz`, named by its JSON with `revision` zeroed (so undo and
  redo write nothing new); `history/log.jsonl` is append-only (commit, undo, redo, drop,
  checkpoint lines) and is replayed, checked against `project.json` and rewritten on open. A
  crash between saving the edit and the log comes back as a "Change made outside AeroEdits"
  step. `EditHistory` holds steps, not documents; up to 2 GB of states per project, oldest steps
  first, no step limit. Steps are named from what changed (`history::describe`) and marked as
  an agent's while its MCP call runs (`history::as_agent`, a thread-local set in `tools::call`).
- **Agent runs.** An agent's steps carry a run id while the same agent keeps editing within 15
  minutes with nothing of the user's between; `preset` starts a new run. Undoing a run
  (Agent panel, MCP `undo` `run: true`) restores the state from before it as one new step and
  marks its batches undone.
- **Checkpoints** (`project/checkpoint.rs`): the edit's state, each graphic's source files
  (`history/files/<sha256>.gz`) and each transcript's caption marks with a stamp of its word ids.
  Saved by the user (top bar History), the agent (`checkpoint` behind `more`) and the app before
  every agent run (newest five kept). Going back is one step (when the edit differs), puts the
  graphic files and caption marks back (marks only onto the same words), asks for the graphics'
  renders, withdraws waiting batches, and saves what was there first as a checkpoint. Graphic
  edits are undo steps (SAFE-3): the edit records each graphic's files by content
  (`graphicFiles`, bytes in `history/files`), each step lists the files it changed so pruning
  keeps them, and undo or redo puts back only the graphics that step changed
  (`EditHistory::restore_graphic_files`). A redo can also go into a version (GFX-4).
- **Shorts** are windows anchored in source time that follow the video's edits until edited on
  their own (`ShortEdit`, an own sequence); take shorts carry a take (camera + voice) with footage
  from the video under it (`take_short.rs`), each piece at its own speed. Their own layout
  tracks, captions and graphic slots. A graphic split beside the face (`screen`) or over it
  (`overFace`) adds a layout section for its time when the short's timeline is built
  (`shorts::graphic_sections`, never stored), and its render gets `data-mode`
  (`full`/`split`/`over`) on the root.
  The short's caption words and lines per caption apply in `shorts::short_timeline`, so the
  caption track, the agent's `captions` list, subtitles and the export break lines alike.
- **Caption lines** (`captions::build_cues`) end at a sentence end, a pause of 0.7 s, the word
  limit or 5 s. A line full one word before a sentence ends hands its last word on, so no word
  flashes up alone ("you need.", not "need.").

## Transcription

- Providers behind one seam: Parakeet (local, English only; Unified by default, TDT v3 as
  **Verbatim**), ElevenLabs Scribe, Scribe via OpenRouter. The language setting is `auto`
  (default), `en` or `el`. Online is a chain: the saved route first (ElevenLabs by default), the
  other when the first has no key or fails (no credits). On `auto` no language is sent and the
  transcript keeps the one Scribe heard most (by words, over the chunks); fillers, retakes, the AI
  prompts and caption capitals follow the transcript's language. Agents transcribe with
  `provider: auto` and never change the app's saved settings.
- Uploads: ElevenLabs takes 10-minute chunks (~19 MB of 16-bit WAV), OpenRouter 5-minute chunks
  (~10 MB; its multipart limit is 25 MB and the provider gets about a minute), split at the
  quietest point near the limit.
- Word alignment (wav2vec2) was removed on 22 Oct 2026: it did not help in practice.
  `tighten_loose_words` handles Parakeet's loose words (it stretches words over pauses on its
  80 ms grid).
- Filler/retake review: rules flag candidates (`ai/candidates.rs`), then OpenRouter/OpenAI reads
  every word in 300-word chunks, or local Qwen reads only the candidate windows under a JSON
  grammar, greedy. Probe: `ai/review_probe.rs`, labelled cases in [plans/review-eval](plans/review-eval/).
- The AI passes (review, chapters, clips) use the provider chosen in the settings, or the other
  one when only it has a key (`ai::provider_in_use`): an OpenRouter key alone runs them though
  the default choice is OpenAI. `scan`, `status` and the settings say which one is in use.
- The chapter pass (`ai/chapters.rs`) keeps the model's picks that start at least 10 s after the
  previous one and 10 s before the edit ends, the first moved to 0:00, since YouTube shows no
  chapters when one is shorter.

### Cleanup and sound operations

Retained operational details from the root feature list; settings and schemas remain authoritative.
Each pass can run independently; the preset's normal order is mouth noises, silence, gaps,
fillers/retakes, then graphics and chapters. Reanalyse after edits; stale suggestions are invalidated.

- Silence (`project/silence.rs`, `dsp/silence.rs`) measures quiet audio, optionally protecting
  transcript words. Balanced defaults are −42 dB, 250 ms minimum and 40 ms margins
  (`preset/settings.rs`); adaptive thresholds are optional. Aggressive settings can cut soft
  untranscribed speech. Two-source analysis protects either selected voice.
- Gaps without words (`commands/transcript_pauses.rs`, `transcript/pauses.rs`) uses the primary
  speech transcript. With mic + PC sound, PC activity vetoes cuts and has at least 80 ms
  protection even when mic padding is smaller; PC-only quiet footage does not introduce cuts.
  The PC transcript is optional. Tagged sounds can be kept explicitly; noises inside recognized
  words remain protected. Optional quiet-edge refinement trims at most 200 ms per word edge
  without changing saved word/caption times. Review gap suggestions because ASR can omit speech.
- Audio → Reduce mouth clicks (`media/polish.rs`, FFmpeg `adeclick`) is timing-preserving repair
  on speech tracks, with strength, undo and cached preparation shared by preview/export. It is
  separate from classifying/muting detected noises. Strong repair can soften consonants; long
  recordings may need minutes of preparation. FFmpeg with `adeclick` is required on macOS too.
- New projects target −14 LUFS. Polish levels loud 100 ms blocks before normalization/limiting;
  the limiter caps at −1 dBFS. Adjacent clips with spare sound crossfade around the cut; otherwise
  edge fades apply. Room-tone noise mutes are described below. Listening remains required.
- Synthesized click/whoosh telemetry cues (`sound_effects.rs`) are opt-in in audio settings,
  ducked under speech, density-limited and omitted inside graphics or removed time. Library
  sounds/music are separately imported assets with licence checks; they are not graphic audio.
- Graphic cues (`graphic_cues.rs`, SND-2, opt-in): library sounds from the style's
  `sound.cues` placed as clips on a "Graphic cues" effects track at each graphic's entrance,
  its composition's `data-cues` marks and a long one's exit. Each is offset so its peak sample
  lands on the moment, kept 1.5 s apart and 6 a minute, cut with a 40 ms fade where the next
  starts, and the track ducks 8 dB under speech. Running it again clears that track first.

## Picture: layouts, zooms, telemetry

- **Layouts** (`layouts/`): a timeline has a base layout and sections
  `{media, source_start_us, source_end_us, layout, transition, auto, rule}`. `resolve` maps them
  through clocks once per evaluator (sliver rules: base gaps under 1 s absorbed, pieces under 1 s
  hidden but kept), `arrange` turns a layout into slot rects for a canvas, `lerp` blends two
  arrangements for moves. One drawing path for the video and shorts in
  `export::SceneEvaluator::scene_at`. `pick` rules: rest (camera while the mouse rests and you
  talk), busy (screen while clicks/typing come fast), hook (camera on a short's opening line; in a
  gathered clip only on its first piece), no-footage (take shorts). `paced` (LAY-3) bounds what they give: screen 2–8 s, camera
  2–5 s, a long rest carried on as a 1.4× punch-in 1.5–4 s, and at most `shotsPerMinute`
  shots starting in any minute (opening line, then busy, then rests, then punch-ins). A shot
  that meets the next may run up to a second past its bound. [Roadmap](ROADMAP.md#lay-3).
- **Zooms** from clicks, dwell, click clusters and typing (`zoom/`), eased in recording time.
- **Telemetry** (`telemetry/`): `events.jsonl` + `geometry.jsonl` (mouse), `keys.jsonl`
  ([contract](#keyboard-telemetry)), `windows.jsonl`
  ([contract](#window-telemetry)). Drives zooms, layout picks, window crop, bubble hide,
  shortcut badges and the click/whoosh lane (`sound_effects.rs`).
- **Screen tilt** (`render::Tilt`, FX-6): the style's turn and lean put a fitted screen, its shadow, cursor and effects in 3D perspective about its middle (`Scene::tilt_screen`, right after they are pushed). The GPU gets each corner's clip-space `w`; the CPU path maps each pixel back through the inverse homography (`layer_pixels`). The tilt scales down to flat as a zoom reaches 1.5×.
- **Screen effects** (`effects.rs`, FX-2): a box of a screen recording's own picture (0..1) over
  a stretch of its own clock, so crops, zooms, layouts and cuts never move it. `scene_at` draws
  the ones showing right after the pointer (`Scene::push_screen_effect` maps the box through the
  screen layer's rect and uv); a dim or a blur behind goes in just before its graphic
  (`Scene::push_blur_behind` blurs the screen and camera layers under the graphic's rect). Blur and the spotlight are
  shader passes (`pass_kind` 2 and 3 in `composite.wgsl`, twinned on the CPU in `blit_effect`);
  blur and magnifier layers draw the screen's texture again (`Layer::shares`) instead of
  uploading the frame twice. A blur or hide never fades.
- **Faces:** YuNet tracks per camera asset in source time; `focus_uv` frames each camera slot on
  the face, lining up every 30 s rather than following; per-clip hand framing overrides.

## The agent connection (MCP)

`src-tauri/src/mcp/`. Measurements of real agent edits are in
[Verification](verification.md#agent-edit-evaluation-eval-1).

The editing contract and approval rules live in [Product](product.md#editing-contract).

The app runs a preset's first steps itself through the same tools (`first_steps.rs`, AUTO-1:
Preset → Run), as author "AeroEdits", so its steps are undo steps like an agent's and `status`
can tell a later agent what already ran. A faceless production gets its own steps by stage (FCL-10): read the
story's unread reports (online), and once the narration is accepted, the visuals check with
`fill` (it stops on anything that must be fixed), the choices' opening sound on the first frame
and the first music bed the choices' `query` finds (online only when it still has to download),
each skipped once on the timeline. Writing, the paid narration, the graphics, the package and the
export stay with the agent and the user.

- **Transport.** Agents start `aeroedits --mcp-stdio` (`bridge.rs`). The bridge answers
  `initialize`, `ping` and `tools/list` itself (so the client sees tools while the app is closed)
  and forwards everything else over `\\.\pipe\aeroedits-mcp-<user SID>` (`ipc.rs`: DACL for this
  account only, remote clients rejected, first instance only; the bridge checks the pipe server
  runs as the same account). macOS: `agents/mcp.sock` in a 0700 folder, peer uid checked. Served
  by `rmcp`. Off by default (`mcp.json`). Debug builds: `AEROEDITS_MCP_DEV=<name>` suffixes the
  pipe so a dev copy runs beside the installed app.
- **Two doors, one set of tools.** `aeroedits do <tool>` (`cli.rs`) speaks MCP over the same pipe;
  `tools/list` drives both. Hidden tools run as `do more --tool X --args '{…}'`.
  Both need the running app, or `aeroedits serve` (`mcp/headless.rs`: the same server with no
  window, for cloud sessions and scripts). `do` prints a progress line (stderr) per new step or
  10 points, not per percent, since an agent reads every line. The third, `aeroedits render <project>` (`render_cli.rs`), exports a
  saved project with no app running.
- **Proposals** (`proposals.rs`, `mcp/propose.rs`): batches of `Cuts` (word spans or edited ranges)
  or `Edits` (`SequenceEdit`s), checked on a copy when proposed, stored in
  `<project>/agent/proposals.json` (no revision used, survives restart). Accepting is one undo
  step; word cuts are re-resolved against the current edit, ranges and edits only at their base
  revision. Autopilot accepts automatically.
- **Project binding.** Each open gets a fresh `project_handle` (a UUID), reported to agents as
  `project` by `project_info`, `status` and `proposals_list`. `tools::call` (the one entry the
  server uses) takes a `project` argument out of any call and refuses it when another project is
  open; `propose_cuts`, `propose_edit` and `undo_batch` require it, and proposals check it again
  under the command lock (`with_proposals(state, Some(handle), …)`), as the UI's commands do.
  `tools::takes_project` adds the argument to every writing tool's schema.
- **Tool hints.** `read_only` means nothing changes, files included; `tools::DESTRUCTIVE` lists
  the tools that overwrite without undo. Both become MCP `readOnlyHint` / `destructiveHint`.
  `propose_edit`'s schema is derived from `SequenceEdit`, so it always lists every edit kind.
- **Actions** apply directly like a button, one undo step each, listed in the Agent panel
  history. Detection actions take `apply: false`. Long jobs send MCP progress notifications.
  Requests on one connection run concurrently; agents that need order wait for each reply.
- **Tools on demand** (COST-2): rarely needed tools (the shorts tools, `faces`, `layouts`,
  `checkpoint`, ...) are behind `more`, which gives a tool's arguments or runs it, so every
  session's tool list stays small. Not `tools/list_changed`: Codex doesn't refresh a list
  mid-session. Long calls stop when the client cancels them or the user presses Stop in the
  Agent panel (`tools::Stop`, checked between steps).
- **The skill** (`mcp/skill/`: `SKILL.md`, `rules.md`, `export.md`, `graphics.md`) is compiled
  in; with the preset's method (`preset/methods/*.md` for the built-ins, `method.md` for the
  user's) it is served by the `preset` tool, as MCP prompts and server instructions, and installed
  into Claude Code / Codex skill folders (refreshed at launch while marked "Installed by
  AeroEdits"). The user's answers are the preset's `choices`, saved with `library`. A preset of
  the user's own also lists the settings it gives each project after its choices, and they win
  over its method (a copy of Tutorial with captions on keeps Tutorial's "no captions" method).
- **`library`** (`mcp/library.rs`, `mcp/presets.rs`): one tool for styles, presets and favourite
  layouts (`kind`, `op`), instead of a tool per kind and operation.
- **Events:** agent changes emit `aeroedits-project-updated`, `aeroedits-proposals-updated`,
  `aeroedits-agent-activity`, `aeroedits-agent-opened` so the UI refreshes.

## Graphics

`src-tauri/src/graphics/`. Decided in Graphics v1 (15 Oct; see [Product](product.md#settled-constraints)).

- **Asset:** a HyperFrames project in `graphics/<id>/` (`index.html`, `graphic.json` with
  variables, its own style if any, its own look tokens, length). Variables are declared with `data-composition-variables`.
- **Versions** (`versions.rs`, GFX-4): a version is a graphic of its own whose `graphic.json`
  names the family's first (`versionOf`); "use" swaps the clips' asset on the video's and every
  short's own timeline (clip ids stay, so a short's slots stay). Frame tools draw an unused
  version in place through `frames::trying`, which swaps a copy of the document.
- **Slots, not safe zones:** where a graphic plays decides its render box (whole canvas; a short's
  camera, screen or over-screen part). Full-screen graphics cut in and out (`data-entrance`); an
  overlay on the camera may ease.
- **Never chopped:** passes skip the time a graphic covers, a cut inside one is refused, cuts
  before it move it along.
- **Render** (`render.rs`): one background job at a time, pinned HyperFrames 0.8.228 with its own
  Node 22 and chrome-headless-shell (`runtime.rs`, hash-checked, ~200 MB download, ~500 MB on
  disk); WebM VP9 alpha decoded with `libvpx-vp9` forced; cache key over source files, canvas,
  length, fps, density, style (settings and files) and version. Every render of a graphic in an
  edit, the preview's too, is at the export settings' frame rate (60 at most), so a 1080p export
  plays the preview's renders; a larger export renders at twice the density (HyperFrames
  `--resolution landscape-4k` / `portrait-4k`, same layout). Whenever the edit changes, each
  graphic's export render is queued in the background behind the preview's
  (`render::request_export`; 2 Chrome workers, below-normal priority, fast capture), so an
  export of unchanged graphics starts writing frames at once (GFX-7). An export pins the renders
  it resolves during preparation (`render::pin`, hard links in a `.export-*` folder) and fails rather than play a
  placeholder. Renders stage in `<runtime>/work/<hash12>/` (long project paths broke Windows'
  260-char limit). An 8 s graphic at 1080p60 takes about 40 s on an RTX 3060.
- **The look** (`look.rs`): a style's graphics look (preset, five global controls, hand-set
  tokens; scaled at 9:16), injected into every render after the composition's own defaults as `--look-*`
  properties on `[data-composition-id]`, where HyperFrames puts the colour variables the roles
  mix from; part of the render hash. Find the root by `graphics::root_at` (the attribute with a
  value), never the first `data-composition-id` in the file: the look's selector comes first.
- **Styles** (`src-tauri/src/style/`): built in (Light, Dark, Broadsheet) or app-level
  `<config>/AeroEdits/styles/<name>/style.json` (+ font and logo files). The brand becomes a
  `<style id="aeroedits-brand">` with `--brand-*` variables at render time (`style/brand.rs`);
  `style::dress` puts the frame and caption look onto a document as it is drawn (the
  `#[serde(skip)]` fields of `EditLayout` and `CaptionSettings`: never stored). Projects and
  graphics store a style's **name**, so a rename is recorded in `styles/renamed.json` and every
  lookup follows it. A save builds the new folder beside the old one and swaps it in.
- **Presets** (`src-tauri/src/preset/`): built in (Tutorial, Shorts, Clips, Faceless long, Faceless short) or app-level
  `<config>/AeroEdits/presets/<name>/` (`preset.json`, `method.md`, `rules.md`). A document is
  stored with `preset::stored` (the parts a preset sets written as `presetChanges`, a JSON merge
  patch over the preset's values) and read with `preset::read`, in `project.json` and in history
  states alike.
- **Agent file writes** (`write_file`): plain relative paths only, and no symlink or junction
  anywhere in the path (the graphic's folder included), like the project's `safe_path`.
- **Library** (`library.rs`) and **gate** (`gate.rs`): saving to the library runs a no-model check
  (lint, network refs, kit colours, layout overflow and contrast at 16:9 and 9:16 with long text,
  first/last-frame coverage, variable changes visible, and at 9:16 words kept off a short's
  platform bars as `check` measures them, and what it draws in the accent at 16:9 still there
  at 9:16 and in a split part (a portrait rule can squeeze a part to nothing without any
  overflow): warnings, but every built-in template must clear both; text under a phone's
  reading size, 2.6% of the short side, from HyperFrames' craft check: a fail for the graphic's
  own text, a warning when only long text shrinks that far; a split part's scripts see the
  portrait `matchMedia` too) in parallel headless Chromes, ~26–30 s, cached
  by source hash; pass → "template", fail → only "as is" at the user's word.

### Image library

Still pictures for graphics, built into the app (`src-tauri/src/image_library.rs`).

- **Files:** `src-tauri/assets/images/<look>/...` as WebP (SVG for flags, maps, wordmarks), and
  one `catalog.json`: the looks, topics and groups (with the words a beat matches on), and per
  picture its look, what it depicts, where it goes, size and licence. `build.rs` embeds every
  file. The repo is the only copy; `LICENSES.md` says where each set came from.
- **Looks:** one set per look, because a video keeps one look (GFX-5): `broadsheet` (faceless
  explainers, 245), `light`, `dark`, `editorial`, `neon` (the same 60 subjects each), and
  `sourced` (real flags, maps, wordmarks, portraits; shown with every look, marked `*`). A style
  takes the look whose `styles` list names it, else the nearest by background and accent colour.
- **Images panel** (`ImagesPage.tsx`, beside Sounds and Music): the project's look (or another)
  by group, the sourced set after it, search, and a picture's details, licence and Copy id. The
  agent puts a picture into a graphic; the panel doesn't. Commands `image_library_list`,
  `image_library_search`, `image_library_pictures` (`commands/images.rs`).
- **Agent:** `library` `kind: image`: `list` (the project style's look unless `look`; `query`
  matches words), `show` (a board of a picture or a group), `use` (copies the picture into a
  graphic as `images/<look>-<name>`, one undo step).
- **Check:** flags a graphic carrying a picture that needs credit or a rights check
  (`ImageLicence`) or one from another look than its style's (`ImageLook`).
- **Adding a set:** made in Flova from the rules and approved tile in
  `src-tauri/assets/image-looks/README.md`, then `python scripts/add_images.py <look>=<folder>`
  (WebP quality 80, transparency 70, objects ≤ 1024 px, figures' feet at y=950).

## Faceless productions and publishing

FCL-0..6/8 and PUB-1/2 have implementation in this commit. Remaining features and acceptance
are in [Roadmap](ROADMAP.md#fcl) and [Verification](verification.md#faceless-and-publish-acceptance).
The Python Explainer repository informed the port; AeroEdits does not run it or its VPS timer.

- **Production** (`faceless/mod.rs`): an ordinary project, usually under
  `Documents/AeroEdits/Faceless`, with `faceless/production.json` outside edit undo. Seven
  stages: research, script, review, voice, visuals, package, publish. Each records input/output
  hashes and a timestamp; changed upstream input makes downstream stages stale. Current
  status does not compare the stage's own output digest (GAP-027), and voice acceptance lacks
  a script binding (GAP-008). A stage label is not content proof.
- **Stories/profile** (`faceless/{discover,ideas,profile,stories,watch,demand}.rs`): on-request
  discovery from feeds, HN, releases, viral repos/papers and lab sources, plus Treg X/Reddit.
  `<config>/AeroEdits/faceless/stories.json` keeps a week; `profile.json` replaces the built-in
  `aero-ai-news.json`. Grouping uses rare headline words/numbers, stemming and lead/half-group
  checks. Long/short ranks expose components; agent triage contributes 40%, with pin/join/
  separate controls and ranking movement. Similar events can still split; manual repair exists.
- **Research network** (`faceless/{evidence,treg}.rs`): explicit requests only. Page fetches
  cap bodies at 3 MB, check each redirect, detect paywall/consent failures and identify the app
  honestly. Public-address checks are separate from connection resolution (GAP-013), so this
  is not an enforced DNS-rebinding boundary. Treg can read PDFs, Google News links and
  script-built pages; refusing sites stay unreadable. Dossier text/quotes are stored locally.
  Quote presence and numeric digit matching are deterministic checks, not factual entailment
  or reliable unit/magnitude validation (GAP-026). Research readiness counts facts/origins.
- **Watchlist/demand:** profile-owned X groups with likes floors and YouTube channels;
  TikTok/Instagram creators for shorts. No connected Google/YouTube account in Treg.
  Batched X searches use the prior-search boundary; filters/shortlists precede agent review.
  Demand considers matching videos/views per hour, watched-channel baseline, search volume/
  trend and short-platform signals. Scores are heuristics until actual outcome calibration.
  Source editing/suggestions live in `SourcesPanel`; keyword suggestions are in PackageEditor.
  Treg requests use a per-call ceiling, discovery a $0.10 guard; exact routes/cost handling
  belong to `treg.rs` and command code, not a duplicate provider inventory.
- **Writing/review** (`faceless/script.rs`, `mcp/faceless.rs`): the user's agent writes and
  reviews through MCP; the app validates cited facts/analysis, numbers, repeats and length.
  The Faceless methods own the detailed writing/review rules. Long: 5–8 min at 16:9;
  short: 30–58 s at 9:16 with captions. Faceless projects use their respective built-in presets
  and Broadsheet style. Open blockers hold review. There is no dedicated Script panel yet.
- **Voice** (`faceless/voice.rs`, `commands/faceless.rs`): OpenRouter TTS per scene on the user's
  key; profile holds model/voice/speed (built-in Will, `elevenlabs/eleven-v4-turbo`, 1.2x).
  Fingerprints avoid repaying unchanged scenes; explicit redo forces a new request. FFmpeg
  retimes to WAV, adds a 0.25 s lead and 0.45 s scene spacing, joins, imports as speech and
  replaces prior narration in one undo step, then uses app transcription. QA lists misheard
  names/numbers and length problems. Same-text redo wrongly reuses narration identity
  (GAP-004); the normal replacement test does not cover it. Acceptance is by listening.
- **Visuals** (`faceless/visuals.rs`): graphics stay separate timeline assets. `graphic_add`
  `actionWord` resolves the action cue against narration words. Visual checks block uncovered
  time (any empty opening frame, as the narration's lead-in leaves one), note >12 s without
  change, reading load >3 words/s, repeated kinds/templates and starts between words; `fill`
  moves the first graphic to 0:00 (its `cue` later by as much, so the action stays on its
  word) and stretches graphics to meet the next in one undo step. Results
  go to `faceless/beats.json`. Pictures from outside the image library come into a graphic
  through `library` `kind: image` (`graphics/pictures.rs`): `use` with a `file` (a screenshot or
  the user's picture, scaled to 2560 px at most, its credit as `source`) or `draw` (an image model
  on the user's OpenRouter key draws the brief in the graphic's look at the video's shape, with
  two of the look's library pictures as references). Each lands in the graphic's `images/` with
  an entry in its `pictures.json` (origin, credit, brief, model, cost) in the same undo step, and
  becomes the `picture` of a picture part. `check` warns when a credit is missing from the
  description or a drawn picture is in a video whose package has AI disclosure off.
- **Broadsheet:** paper/ink/vermilion, Newsreader and IBM Plex Mono, square corners and restrained
  motion; seven dedicated parts (`headline`, `quote`, `verdict`, `bars`, `dates`, `chart`, `picture`) plus
  existing templates or agent-authored parts. Image look follows the style. The old explainer's
  twelve kinds are not twelve templates here; the rest are listed under FCL-5.

**Publishing is app-wide** (`publish/{mod,zernio}.rs`, `commands/publish.rs`,
`components/export/PackageEditor.tsx`, `PublishDialog.tsx`). Each project stores target-keyed
packages in `publish/package.json`, outside undo: main `video` or a short/clip ID. Metadata,
chapter insertion, disclosure (default on for new faceless packages), image/export-frame/edit-
playhead thumbnails, constraints and 160 px preview share one editor in Export and Publish.
Ordinary upload can omit a thumbnail; a completed faceless package requires tags, and a long
one a thumbnail too (a short needs none: Shorts show a frame of the video).
Generated thumbnails are still PUB-1. Autosave currently waits 600 ms and does not flush on
unmount or synchronize Upload (GAP-015/016); “saved as you type” is intent, not a durable-save
guarantee. Commands resolve the open root without a handle (GAP-011).

File → Accounts stores Zernio's key like other service keys and chooses the only active
YouTube channel automatically. Upload requests private, scheduled (>5 minutes ahead) or draft,
with `madeForKids: false`, category and disclosure; no immediate-public mode. A scheduled
request is a request for future public release and still needs the user's go. The journal
(`publish/uploads.json`) records before posting, uses an idempotency key and looks up a lost
reply. Identity is file digest/channel/title; changed release/metadata can be ignored (GAP-002).
Status reads YouTube ID/visibility and links to Studio; monetization remains a Studio action.

`faceless::sync_package` mirrors a package plus thumbnail digest to `faceless/package.json`,
records it after visuals when complete; `record_upload` writes `faceless/publish.json` when a
video upload has a YouTube ID. Upload/refresh call these hooks. Faceless uploads update the
app-level `faceless/made.json` (test/private/public) to warn on repeating a topic/link. Wiring
exists (GAP-014 superseded); full status/release semantics and made-list failure handling still
need acceptance. Release-time source/time-word rechecks are FCL-9, not built guarantees.

Spend (`spend.rs`): each paid call the app makes for an open project is appended to the
project's `spend.json` as it happens, outside the undo history: narration (OpenRouter), Treg
web, YouTube and page-read costs (summed per call through `WithTreg`), release checks, drawn
pictures, generated thumbnails and online transcription (OpenRouter's `usage.cost` summed over
the chunks; ElevenLabs reports none, so its runs stay unknown).
The app's AI passes (filler and retake review, chapters, clips) add one entry per pass: the
chat client asks OpenRouter for `usage.cost` and sums each answered request; OpenAI reports
no cost, so its requests go in as one unknown entry. A pass that fails or is cancelled after
an answer is still recorded. `status` adds the total; `status` `spend: true` lists it by
provider and step. Calls made with no project (story discovery) and the agent's own tokens
are not counted, and the report says so. Amounts under a tenth of a cent show their first
figure (`$0.0003`), so a cheap pass never reads as free.

## Corrections

`corrections.rs` (LOOP-1, first part) reads what the app already records: `agent/proposals.json`
(cut items accepted or rejected, timeline-edit batches rejected or undone, actions undone) and
the undo history (the user's own steps after the first agent step and still in the edit,
grouped by label: time put back, graphic file changes, zooms, layouts). `proposals_list`
`corrections: true` shows the counts. Nothing is learned from them by itself: a rule reaches a
preset only through `propose_rule` and the user's accept.

## Footage notes

`source_notes.rs` (FTG-3): what footage shows, in the agent's words, kept in the app's settings
folder (`source-notes/<fingerprint>.json`) rather than the project, so every project shares
them. The fingerprint hashes each file's size and first and last 256 KB (a recording's
segments, else the imported file), not its name or folder. `source_search` with `media` draws a
12-frame board from the timeline thumbnails' cache and shows the notes; with `query` it adds
notes lines (description and tags, or a moment with the source's tags) matching every word by
its start. `media_import` `notes` replaces a media's notes; nothing here is in the undo history.
Those notes' moments are the saved selects: `propose_edit` `broll` (FTG-2) takes `select` (a
moment's words) or `fromS`, and places the media's picture streams only at `atWord`/`atS` on
the first free video track above the bottom one (or `OnNewTrack`), in the same batch as its
`edits`, refusing anything that would lengthen the video.

## Check, storyboard, export

- **Exports** (`export/deliveries.rs`, DLV-2): one worker runs the queued exports in order; a
  busy owner refuses an export unless it is queued; every export that ends is recorded in the
  project's `exports.json` with a fingerprint of the document it was made from, so the list
  compares document content rather than revision alone. External transcript/graphic inputs are
  not fully captured: GAP-009/018; repeated hashing/history persistence have GAP-007/012.
- **Changes since the last export** (`export/changes.rs`, DLV-6): a finished video export
  keeps its edit in `exported-edit.json.gz` (newest only). The list diffs it with the edit now
  by content, not by walking history steps, so undone steps don't show and every time is in
  the edit now: kept source ranges per recording/video/sound (cuts, time put back, quoted from
  the transcript), clips of graphics and images by id, anchored items by id, then settings.
- **`check`** (`check.rs`) reads the selected video or short edit only (no decode, no model, ~3 ms): missing media, black
  frames, no sound, blips between cuts, words cut partway, flashing zooms, captions over the
  bubble, captions too fast or with text that its box or outline does not set apart from a dark
  or light picture (under WCAG's 3:1 for large text; the emphasis word is not checked), chapter
  rules, loudness not normalised, pending proposals, the same footage twice. Safe
  fixes, each its own undo step.
- **`storyboard`** (`mcp/storyboard.rs`, agents only since 22 Oct 2026): a tile per scene (split
  where camera, zoom, graphic, chapter or a long silence starts; ≤ 48 tiles, ≤ 2048 px) plus a
  JSON line per tile.
- **Zoom glides** are timed on the edited video: `zoom::kept_stretches` gives each zoom the parts
  of it the edit keeps, and `zoom/eval.rs` eases in and out over those, so a cut through a glide
  never makes it jump (the old "zoom jumps" check and its fix are gone).
- **Export** (`export/mod.rs`): decode at the export fps, composite on the GPU, convert to NV12 on
  the GPU, encode with NVENC/AMF/QSV (one-frame test) or libx264; writer thread with a two-frame
  queue; the finished file is checked (duration, first/last frame). 1080p30 export ran at 2.6×
  real time (1.8× with jump cuts) on an RTX 3060.

## Performance rules

Rules that keep it fast (break one and it shows):

- Recording video crosses the decoder pipe as **NV12**; the shader converts. Imported files stay
  BGRA (they may carry alpha).
- Pixels live in a shared copy-on-write `PixelBuffer`; stills are decoded no larger than the
  preview needs.
- Lookahead decoders start before clip **and** segment boundaries (at most 4 at once).
- Clocks are built once per recording per summary (binary search + local merge), never per zoom.
- Timeline clips are memoised components, drawn only near the view; drags use an index map and a
  selection set, one redraw per animation frame. Neighbouring clips thinner than 3 px of one
  stream draw as one `ClipRun` (one waveform canvas across them), and cut marks under a pixel
  apart as one band. A press acts on the clip under the pointer; selected and missing clips
  stay on their own. A drag must not change a run's key: it holds the pointer capture.
- Panels reload only when what they depend on changes (sequence, transcript, their own settings),
  never on every revision.
- Long reads (transcript, cues, waveforms) run on the blocking pool, not Tauri's main thread.
- The preview worker never blocks on the JPEG encoders (fallback path; two threads take turns and
  a frame finishing after a newer one isn't shown); on Windows the preview is
  drawn by wgpu under a transparent webview.
- A graphic waiting for its render shows its newest older render, found once per render
  generation, not by listing the cache folder every frame.
- Sound-effect markers, like clips, are drawn only in the timeline's drawn time.
- `transcript_fix` changes all its words in one load and one save.

## Threads and locks: the window thread must never wait on us

A Tauri command without `async` runs **on the window's own thread** (Tauri 2). So do a few Tauri
calls made from other threads: `window_handle()` (and anything that asks the window for its size or
position) sends a message to that thread and waits for the answer. Together these make a deadlock
easy, and it froze the app whenever a short played in the window preview (fixed 22 Oct): the
playback engine held the `preview` lock while drawing, drawing asked Tauri for the window's handle,
and the window thread was waiting for the `preview` lock in the synchronous `preview_layout`
command. Windows then reports the app as not responding and closes it (`AppHangB1`).

- Never hold an app lock (`preview`, `playback`, `opened_project`, `command_lock`) across a call
  that may wait on the window thread, a draw, a decode or a file write.
- `if let Some(x) = state.preview.lock().f() { … }` keeps the guard for the **whole block**; take
  the value in its own statement first (`let x = state.preview.lock().f();`). `let … else` and plain
  `let` statements drop it at the end of the line.
- The window presenter (`render/present.rs`) gets the window's Win32 handle once, when it is made,
  and measures the window with `GetClientRect` on the drawing thread.
- Heavy synchronous commands belong in `async` + `spawn_blocking`.
- To see a hang: `cdb -pv -p <pid> -c "~*k 40; qd"` (Windows SDK debuggers) prints every
  thread's stack without stopping the app; look for two threads each waiting on what the other
  holds. A hang shows as a window that stops responding while the process's CPU time stays flat.

## Working on the code: notes that saved time

- The working tree uses **CRLF**, and Git Bash mangles backslashes (pipe names lost them twice).
  Edit source with an editor tool, not `sed`/heredocs; restore CRLF with
  `sed -i 's/\r\?$/\r/' <path>` if a shell rewrite slipped in.
- Don't run `cargo test`/`cargo build` while `cargo tauri dev` is building (shared `target/debug`
  race: a false "cannot find function run"). Stop the dev app before editing Rust: a save
  rebuilds and restarts it, ending a running agent turn or export.
- Test on **copies** of recordings from `Documents\AeroShootRec\*.aero` (delete `project.json` in
  the copy), never originals. Use your own session's `mcp__aeroedits__*` tools read-only; test write
  tools on a scratch project. To try one-click connect without touching real settings, start the
  dev app with `CODEX_HOME=<scratch>`.
- Test MCP with the official TypeScript SDK client: `StdioClientTransport({ command: <exe>, args:
  ["--mcp-stdio"] })`.
- Driving the dev app: page at `http://127.0.0.1:1420/`, DevTools on port 9222 with a separate
  `WEBVIEW2_USER_DATA_FOLDER`; the project handle is
  `useProjectStore.getState().openedProject.projectHandle`; webview screenshots via CDP
  `Page.captureScreenshot`.
- The local-LLM build needs a short `CARGO_TARGET_DIR` (`C:\aeb`), the Vulkan SDK, LLVM and Ninja;
  `scripts/build-windows.ps1` sets it up.
- After docs changes, run `python scripts/check_doc_links.py --all` (`python3` on Linux)
  and check changed fragment targets; the script does not validate anchors or remote URLs.
- Shared helpers to reach for before writing one (QUAL-1): `ids::free_id` / `free_name` for a
  new id or name beside the ones in use (`base`, `base-2`...), `ids::is_plain_id` to check one;
  `shorts::video_sequence` for what a clip plays of the video now (its stretch or its pieces);
  `shorts::edited_span` for a source stretch on the edited timeline; `files::write_atomic`,
  `write_durable`, `save_json`, `load_json` for files replaced whole; `ranges::merge`,
  `merge_near`, `subtract` for stretches of time; `own_library` for a library's own files, tags,
  search and import; `proposals::load_file` / `save_file` in the agent folder;
  `telemetry::stream` for recorder streams and `read_once` for what a recording's files give;
  `commands::sounds::place_on_shown` and `on_shown` for a change on the timeline shown.
  In the window: `lib/format` (`formatTime`, `errorMessage`), `listenTo` for app events,
  `useBusyRun`, `useEscapeKey`, `DialogBackdrop` and `media/libraryParts`.
- Front-end behaviour tests are `front-end/tests/*.test.ts` (`npm run test:cleanup`, also run by
  CI): stores with a mocked `api`, no browser. A change of a store's async flow (queued saves,
  late replies) gets a test there.

## Cache and save ownership contracts

Retained from the completed AUD-001..008 audit (all fixed; tests in
`front-end/tests/auditFixes.test.ts` and `auditRecovery.test.ts`). Do not repeat the old defect
narratives as open bugs.

- `ClipThumbs.tsx` protects wanted entries even above the 2,000-entry retention target, prunes
  unused entries when demand falls, distinguishes genuine absence from transient errors,
  and retries wanted failures after 500 ms and 2 s, then stops until remount/new demand.
- `useDebouncedSave` captures both project and short identity. Pending changes flush on a
  short/view switch while the owner is still loaded; they drop when ownership is already
  different. Layout saves serialize with the latest acknowledged revision, coalesce adjacent
  compatible snapshots and ignore late responses after ownership changes. This contract
  does not automatically apply to independent audio/package save code (GAP-010/015/016).
- `SearchPanel` invalidates in-flight replies even when clearing/shortening a query. UI source
  search snapshots root/document under the lock, searches via `spawn_blocking`, caches
  normalized transcripts with explicit save/delete and file-stamp invalidation, counts all
  hits but formats only the kept results. MCP's synchronous search still holds its read lock.
- Timeline edit-point memoization follows the sequence object, including equal-revision
  project switches. The dedicated desktop navigation check remains outstanding (AUD-002).

## Recent implementation details

- **Graphic file history (SAFE-3):** content-addressed files participate in undo/redo; restore
  only the graphics changed by that step so unrelated manual edits remain untouched.
- **Room tone (SND-4):** `media/room_tone.rs` chooses the quietest eligible 0.4 s (at most
  -40 dBFS, excluding silence), plays it back and forth under muted noises, and falls back to
  silence when no candidate exists. Preview and export use the same path.
- **Plan (PLAN-1):** `plan` behind `more` reads/writes/edits the project's `plan.md`. Each edit
  match must be unique. Reads append current positions for referenced word IDs, including cut
  words, without rewriting the file. Status advertises it.
- **Style brief:** `style.json` includes motion, kinds, examples linked by library ID, rules,
  reference files/notes, breakdown, sound cues and portrait overrides. Motion uses existing
  look tokens. `library` style `propose` returns references and guidance without saving;
  save only the selected proposal. Style `check` checks references, fonts and library entries,
  but does not render examples. Website references must be fetched by the agent into files.
- **Graphic review:** `graphic_add` with `plan: true` validates and returns the table without
  adding. `frame_render` with `sample: true` writes an in-context clip with sound for the user,
  alongside the agent's sheet. Sampled frame checks flag face coverage, caption conflicts,
  portrait platform bands and long static holds; unavailable face tracks are “not checked”.
  These checks live in `mcp/graphic_checks.rs`. `findings` runs the conflicts across every
  graphic for `check`: 3 to 6 frames each, after up to 3 minutes for renders and face tracks, past
  which the report says what wasn't looked at. `check.rs` stays free of decoding, so `project_check`
  answers at once and `project_check_frames` follows in the panel; agents get both as one report.
  Wait for the current render before claiming a graphic fix is visible.
- **Retakes:** `transcript/edit.rs` cuts only what is nearly always a slip (a word said again after
  a 0.3 s pause with no comma, a word given up on before the same word whole). `ai/candidates.rs`
  flags more for a reviewer (`slips`: said twice, given up on, said wrong and corrected); a flag
  costs a look at its words, a wrong rule costs a word of the video. Words said for weight are
  `EMPHASIS_WORDS`.
- **Saved workflows (AUTO-3):** a preset with `exceptions`, `checks` and `approved`
  (`preset/workflow.rs`), not a second kind of thing. `preset/store.rs` counts a `version` on each
  save that changes something and keeps what it replaced in `versions/<n>/` (at most 50); restoring
  is a new version. The agent's guide carries the exceptions and checks. Agents ask for a guide by
  kind before they read `status`, so `preset` with a built-in's name gives the user's preset that the
  open project follows for that kind (`mcp/skill.rs` `meant`), saying so.
- **Seek-safe graphics:** all visible changes must follow deterministic timeline state. Avoid
  callback-driven text updates or measurements before HyperFrames sets the root height.
  Use transform-based movement; inspect the actual render and short-duration placements.
- **Timeouts (QUAL-7):** the agent pipe gives up after 10 s of a busy app; the AI client's test
  server bounds its waits. Do not filter libtest's notice of tests running over 60 s.

## Features built since 21 Nov

Moved from the roadmap on 7 Dec. What George still has to judge is in
[Roadmap → Checks waiting on George](ROADMAP.md#checks-waiting-on-george).

- <a id="snd-2"></a>**SND-2:** Opt-in cues at graphic events. Built 21 Nov (`graphic_cues.rs`): `library` `kind: sound` `op: cues` places the style's `sound.cues` (role to library sound) where each graphic comes on (`in`, else `whoosh`), at moments its composition marks (`data-cues="0.4:pop"`) and where one held 2 s goes off (`out`). Each sound's loudest moment lands on the moment; at least 1.5 s apart and 6 a minute (entrances first); its own "Graphic cues" track ducked 8 dB under speech; one undo step that replaces the last.
- <a id="ftg-2"></a>**FTG-2:** Saved selects and B-roll from own footage: reviewed batch, video-only streams, free overlay track, narration untouched, word anchors. Built 21 Nov: `propose_edit` `broll` items (`media`, `fromS` or `select` = the words of a FTG-3 notes moment, `lengthS` default 4, `atWord` or `atS`) become placements of the media's picture streams only, each on the first video track above the bottom one that is free there or a new one, checked to move nothing, in the one batch the user accepts.
- <a id="ftg-3"></a>**FTG-3:** Cache source descriptions/tags from sparse boards against fingerprints. Built 21 Nov (`source_notes.rs`): `source_search` `media` shows a board of 12 frames spread over it and any notes; `media_import` `notes` (description, tags, moments) keeps them app-wide by a fingerprint of the media's bytes (size, first and last 256 KB), so a copy anywhere is never described again; `source_search` `query` finds footage by its notes beside the transcripts.
- <a id="ftg-4"></a>**FTG-4:** Natural take ordering, missing/duplicate checks and script-guided assembly with alternatives in one proposal. Built 21 Nov (`assemble.rs`): `propose_edit` `assemble` puts imported takes together in one batch from `atS` (default the end). With `script`, each line comes from the take that says most of its words in order (60% at least; the later take when as good), trimmed to them with 0.15 s room; the batch lists the other takes that say it, the lines none says and the takes the script doesn't use. Without, the takes go whole in name order (2 before 10), and a take a later one says again is left out.
- <a id="ftg-6"></a>**FTG-6:** Stock providers using the user's key; record licences and download only on acceptance. Built 21 Nov (`stock.rs`), Pexels only (free, its licence needs no credit): the key goes in Settings → Accounts (`PEXELS_API_KEY` overrides it); `source_search` `stock` shows numbered previews and nothing is downloaded; `media_import` `stock` proposes ids as a batch only the user accepts (never autopilot), which downloads them into `media/stock/` and imports them with their licence and source, one undo step.
- <a id="lay-3"></a>**LAY-3:** Bounded auto layouts on top of `pick`. Built 21 Nov: the `paced` pick rule (off by default) holds screen 2–8 s and camera 2–5 s, carries a long rest on as a punch-in 1.5–4 s, and starts at most `shotsPerMinute` (default 3) shots in any minute, keeping the opening line first, then busy screen, then rests. One undoable step; the dry run lists the shots and `storyboard` shows them once applied.
- <a id="fx-1"></a>**FX-1:** Cached per-recording camera segmentation for background removal/blur/replacement; composite in wgpu. 21 Nov, first part (`face/matte.rs`): MediaPipe selfie segmentation (Apache-2.0, 450 KB ONNX, downloaded on first use and checked by hash) finds the person 10 times a second of a camera stream in the background (about 11 ms a matte on the CPU), smoothed over time, kept as `mattes/<asset>.<stream>.bin` (256² deflated, about 4 KB a matte) in the asset's own time. 21 Nov, second part: the style's camera `background` (`none`, `blur`, `remove`, `color` with `backgroundColor`; Style panel, Frame, "Behind the person") draws the person over a blurred room, nothing (what is behind the camera shows; its ring and shadow go) or one colour, from the matte at the camera's own time, in the wgpu shader and the CPU path alike (`gpu_cpu_camera_backdrops_within_tolerance`). Mattes start the first time a frame asks for them; an export waits for them.
- <a id="lay-4"></a>**LAY-4:** Presenter cut-out layout, dependent on FX-1's matte. Built 21 Nov: the `presenter` layout (built-in "Presenter"; `right`, `sizePct` 40–90 of the height, `screen`) stands the camera's person, cut out of their room by the matte, on the bottom edge in front of the screen, with no ring or shadow; a move into or out of it takes the room away gradually. Mattes start the first time it shows and an export waits for them; until they exist the camera shows whole.
- <a id="dlv-3"></a>**DLV-3:** Standalone alpha graphics, then constrained FCP7 XML/OTIO handoff. Test in the destination editor and report what was flattened. 21 Nov, first part (`export/graphics_out.rs`): `export` `file: graphics` (Export page, Graphics) writes each graphic on a shown track, as the export renders it (its slot, size and frame rate), as a QuickTime ProRes 4444 with alpha into `<name> graphics/`, named in timeline order with where it starts (`02 1m13.00s Section title.mov`). 22 Nov, second part (`export/handoff.rs`), for all three editors (George): `export` `file: editor` (Export page, For editors) writes `<name> for editors/` with the cut as `<name>.fcpxml` (FCPXML 1.9: Final Cut, Resolve) and `<name>.xml` (FCP7 XML: Premiere, Resolve), every clip on its track and time read from its own file (a recording's segment files), the graphics in `Graphics/`, and `Read me.txt` saying what is not carried over (layouts, zooms, crops, captions, sound cleanup and levels; speed changes play at normal speed). Both files read back right in OpenTimelineIO's adapters.
- <a id="dlv-5"></a>**DLV-5:** Real 16:9→9:16 reformat preserving UI targets, cursor relationships and reading time. 22 Nov, first part (`reframe.rs`): where a screen fills a part narrower than the recording (a short, a 9:16 video), the view goes where the work is, planned once from the telemetry like a camera operator: still while clicks, the typing caret and where the pointer lands stay well inside it; an eased move (0.3 to 0.7 s) that arrives 0.6 s before a click or typing; at least 1.2 s held after each move to read. Zooms take over from it as they start. On by default (`followAction` in the short's look, Shorts → "Follow the work"). 22 Nov, second part: the whole video as a 9:16 version in one step (Export page, "9:16 version"; `export` `vertical: true`; `shorts::vertical_document`): the same edit, both pictures stacked as in a short where the video shows both, its sections kept, captions on when transcribed, as `<project> (vertical).mp4`, in the list of exports like the others. 29 Nov: the agent sees and checks it before it exports it (`storyboard`, `frame_render` and `check` with `short: "vertical"`; its findings are fixed on the video).
- <a id="dlv-6"></a>**DLV-6:** What changed since the last video export, each change at its time in the edit now, so George checks only those spots (idea 1 of the agentnativeinc/v2 review, picked 28 Nov). Built 28 Nov (`export/changes.rs`): a finished video export keeps the edit it was made from (`exported-edit.json.gz`, the newest only; shorts, files and the 9:16 version don't replace it); the list compares it with the edit now: cuts at the moment they closed up with the words they took out, time put back, graphics and images added, removed, moved, resized or changed, layout sections, zooms, screen effects, chapters, muted noises, caption words corrected since (1 Dec: the export keeps the words its captions showed; more than 10 in one sound are one line), then whole-video settings (layout, sound, captions, style, zoom settings, preset, track levels). Export page: "Changed since the last video export", each time moves the playhead there; agent: `export_status` `changes: true`.
- <a id="snd-5"></a>**SND-5:** Neural noise removal. Built 22 Nov (`media/declick.rs`): Audio → Noise reduction → Neural (`noiseModel: neural`) runs RNNoise (`nnnoiseless`, BSD-3, model built in, about 100× real time on one core) once over each speech file where noise reduction is on, at 48 kHz and back, keeping every frame; mixed back so noise falls by the track's dB at most. Loudness and the other analyses measure the cleaned copy.
- <a id="snd-6"></a>**SND-6:** Speech guard for silence cuts. Built 22 Nov (`dsp/speech.rs`): with `speechGuard: true` on the silence pass, RNNoise's voice probability (every 10 ms, the noise model already built in; Silero would need a download) marks speech, held 150 ms either side, and no silence cut overlaps it, so quiet words under the level threshold stay. It never cuts by itself. Off by default: it also hears steady tones as voice, and it changed eight tests built on tone fixtures. Test: quiet flite speech under -38 dBFS is cut without it and kept with it.
- <a id="ftg-7"></a>**FTG-7:** Shot changes in imported footage. Built 22 Nov (`media/shots.rs`): FFmpeg's `scdet` (score 10, on a 256 px copy; cached per file) finds hard cuts in a video file; `source_search` `media` then says where each shot starts and its board shows one frame per shot (the longest 12 when there are more) instead of 12 evenly spread. TransNet V2 only if `scdet` misses on real footage.
- <a id="snd-7"></a>**SND-7:** Voice chain. Built 22 Nov (same cleaned copy as SND-5 and the mouth-click repair): Audio → Voice chain (`voiceChain`) puts speech through FFmpeg's high-pass at 80 Hz, a 3:1 compressor over -20 dBFS and a de-esser; the leveller and normalization still set the level. Off by default.
- <a id="ftg-8"></a>**FTG-8:** Videos from a link. Built 22 Nov (`web_video.rs`): `media_import` `url` (`fromS`/`toS` for part) and the Media panel's link button download with yt-dlp (fetched on first use from its GitHub release and checked against its sums; updated once when a download fails) into `media/downloads/`, H.264 up to 1080p first, then import it with the licence the site states (Creative Commons links; else `unknown` with the link). YouTube needs a JS runtime: the graphics runtime's Node is passed when installed. The panel shows the download's progress and a Stop.
- <a id="res-1"></a>**RES-1:** Research a video from a link, so an agent asked to "research this" understands what it says and how it is made. Built 7 Dec (`video_research.rs`, `mcp/video_research.rs`; `video_research` behind `more`): `get` with `url` downloads it with yt-dlp (720p, into the app data folder's `research/<id>/`, never a project; the same link again reuses it) and answers with title, channel, views, date, chapters, description, shots and cuts a minute (FTG-7's `scdet`, found in `get` up to 20 minutes) and the transcript when short. The transcript is the site's own subtitles (the uploader's in the spoken language, English or Greek first, else YouTube's automatic ones in the spoken language), else Parakeet here, else Scribe through OpenRouter with `online: true` after the user agrees. `transcript` pages `[m:ss]` lines; `frames` gives a board of frames at exact times (spread, or one per shot with `shots: true`) with what is said at each; `notes` keeps the agent's findings beside it for RES-2; `list`. Checked on George's PC with a 2-minute YouTube video: 23 s for everything, captions from YouTube.
- <a id="clip-2"></a>**CLIP-2:** Excitement as a clip hint, Clipper's idea without chat. Built 22 Nov (`lively.rs`): `clips` `op: lively` lists the edit's lines whose speech runs 4 dB or more over the median of the lines within 5 minutes (from the speech file's measured loudness), and lines with reaction phrases ("no way", "let's go", "look at this"…), loudest first, with their word ids; the clips method reads it first. `create` with `hook: true` opens the clip on its loudest 3 s of speech (inside one line), widened to the whole line when that is 6 s or less (29 Nov: a 3 s window left half a sentence at the front and the other half later), moved to the front; its piece plays what is before and after it, since a moment plays once in a clip.
- <a id="ui-2"></a>**UI-2:** Timeline upgrades seen in OpenCut. Built 22 Nov: Duplicate (toolbar, Ctrl+Shift+D; `duplicate` edit) copies the selected clips with their partners, sound, look and speed to right after them; a gain line drawn on each sound clip, with its fades as ramps, dragged up or down for gain (double-click: 0 dB; the selection moves together). Box-select was already there. Markers: M drops one at the playhead (or removes the one there), [ and ] jump between them, a click on one goes there; anchored in source time like chapters, so they follow cuts; one undo step each; never exported. Zoom glide curve in the zoom settings (Smooth, Snappy, Gentle, Even; `curve` in a preset's zoom settings). Graphics already ease per look (app, calm, bold). Notes on markers in the Chapters tab (each marker with its time, a note to edit and remove).
- <a id="enc-1"></a>**ENC-1:** Software export at x264 `medium`, as HandBrake's quality presets. Done 22 Nov: 7% smaller than `fast` at the same SSIM on an upscaled screen recording, about as fast; CRF values and the GPU encoders unchanged.
- <a id="gfx-9"></a>**GFX-9:** 3D graphics with three.js, raea's 3D without a second renderer. Built 22 Nov (`graphics/three.rs`): a graphic maps `three` and `three/addons/` in an import map and draws on HyperFrames' `hf-seek` event; the render stages three.js 0.187 (MIT, fetched once from npm, 4.8 MB, checked by hash) and each addon it imports, and a CDN link becomes the local name. Templates `scene-title` (flat title over turning blocks in the look's colours) and `device` (a picture on a 3D laptop, or a phone when it is tall, turning to face the viewer by `cue`). `graphic_check`'s "3D drawn from the seek" fails a clock of its own and warns on type set in 3D. Both pass the real gate on software GL.
- <a id="fx-6"></a>**FX-6:** 3D tilt of the screen recording, George's pick after GFX-9. Built 22 Nov: the style's `frame.screen` `turnDeg` and `leanDeg` (-25 to 25; Style panel, Frame, "Screen 3D turn/lean") turn a fitted screen in 3D about its middle, seen in perspective, with its shadow, cursor and effects; it flattens as a zoom comes in (flat by 1.5×) and tilts back as it leaves. A layer's `Tilt` goes to the GPU as clip-space `w` (perspective-correct) and to the CPU path as the inverse homography (`gpu_cpu_tilted_screen_within_tolerance`). A filled screen never tilts.
- <a id="chk-1"></a>**CHK-1:** The exported file checked by itself, from raea (George picked it 23 Nov). Built 23 Nov (`export/output_check.rs`): after every export one FFmpeg pass over the file (about 0.07 s per second of video on the cloud VM) measures true peak (over -1 dBTP), loudness against the target (or quiet under -20 LUFS with none), no sound for 3 s or more (and whether the picture holds still then), black picture of 0.5 s or more away from the ends, and flashing faster than the three-flash rule. Findings go in the export's log, its line on the Export page and the agent's export reply. The edit check gained captions on screen under 0.3 s or over 6 words a second. 28 Nov: the edit check warns when caption text stands out under 3:1 (WCAG, large text) from what is right behind it (its box mixed over the picture, or its outline) over a dark or a light picture; every built-in style passes. Not built: music beds that stop dead (too many false alarms on speech).
- <a id="snd-8"></a>**SND-8:** Music beds on the bar, from Editroom (George picked it 25 Nov). Built 25 Nov (`dsp/beats.rs`): placing a library track reads it once (about 0.2 s for a 3-minute song) and finds its tempo (autocorrelation of a pitch-band onset envelope), its beats (dynamic programming) and its bars (four beats, the first where the bass hits hardest). The bed then starts on a bar, repeats from bar to bar with 60 ms join fades instead of 400 ms ones, and ends on a bar up to 4 s early. A song with no steady beat is placed as before. On six library songs the tempo matched librosa on all six (one at half speed) and the beats on five.
- <a id="chk-2"></a>**CHK-2:** Repeated footage, from Editroom (George picked it 25 Nov). Built 25 Nov: `check` warns when the same part of one recording or video (1 s or more, on a shown video track) plays twice at different moments, with both times. Stills, graphics and copies shown at the same moment are left alone.
- <a id="dep-3"></a>**DEP-3:** Tailwind 3 to 4. Done 28 Nov: the upgrade tool's class renames were kept, and every prose or data change it made was put back (the saved `EffectKind` and camera backdrop value `"blur"`, labels and hints). Tailwind 3's defaults kept in `index.css` (border colour, placeholder colour, button pointer, table cell padding) and `postcss.config.js` (the old `space-x/y` rule: margin before each child but the first). Every dock tab, the start screen and the Export page at phone and desktop width match the old build element by element (computed style and box), except native `<option>` padding and a range input's unpainted background. macOS needs 13.3 now (Safari 16.4).
- <a id="fx-5"></a>**FX-5:** LUT import/simple grade with preview/export parity. Built 28 Nov (`render/grade.rs`): the style's `frame.camera.grade` (Style panel, Frame, "Camera colour"): exposure (stops), contrast, saturation and warmth, then a 3D `.cube` LUT (imported into the project's `luts/` from the panel or by `media_import`) at an amount. The whole grade is baked once into a 33³ table that the wgpu shader samples as a 3D texture and the CPU path samples the same way (`gpu_cpu_graded_camera_within_tolerance`, with and without a blurred or removed backdrop). Only the camera picture is graded: not the screen, a backdrop colour or the shadow. A missing LUT is left out and the rest still applies.
- <a id="loop-1"></a>**LOOP-1:** Use accepted/rejected proposals, restored cuts and redone graphics to propose improvements to methods, styles and templates. User accepts each change; no hidden learning. 21 Nov, first part (`corrections.rs`): `proposals_list` `corrections: true` counts what the user did with the agent's work on a project (cut items accepted and rejected by kind with examples, timeline edits turned down, actions undone, their own steps since: time put back, graphic files, zooms, layouts), and the skill sends a repeated correction to `propose_rule` for the user to accept.
- <a id="cost-3"></a>**COST-3:** Cheaper narrow reviewers, retained only if EVAL-1 quality holds. 28 Nov: the default AI model is now `gpt-6-luna`, a quarter of `gpt-4.1-mini`'s price. On the portable Greek case it missed 1–2 of 19 cuts with no wrong ones, against 8–12 misses for the old default ([Verification](verification.md#cheaper-review-model-cost-3-28-nov)). It is also the model the English cases were measured with.
- <a id="ver-1"></a>**VER-1:** Repeat Windows bridge-to-export verification on macOS when macOS work resumes. 28 Nov, the part CI can do: `scripts/bridge-export-check.sh` runs in the macOS CI job (and the same on Linux). An agent's calls go through `aeroedits --mcp-stdio` to `aeroedits serve` over the macOS socket: handshake, tool list, `create` from the smoke recording, `status`, `export` and `export_status`. ffprobe then checks the MP4 (6 s, picture and sound); the file and logs are kept as the `macos-bridge-check` artifact.
- <a id="pub-1"></a>**PUB-1:** Generated thumbnails. Built 20 Nov (`publish/generate.rs`): Export page "Draw it" and `publish op: thumbnail` with `brief` draw one in the project's style (colours, `thumbnail` rules, references marked `thumbnail`) with an OpenRouter image model (about 7 cents), cut to 16:9 at 1280×720 JPEG, flagged when flat at 160 px. A style's thumbnail look is `Style.thumbnail` (rules) and its references marked `thumbnail`; Broadsheet has rules, no style has example thumbnails yet.

## Recorder contracts

These specifications are retained in full because a different application writes the files.
They are not subject to the editor's no-project-migration rule.

<a id="keyboard-telemetry"></a>
## Keyboard telemetry (`telemetry/keys.jsonl`), version 1

The contract between the AeroShoot recorder (writer) and AeroEdits (reader) for keyboard
activity in an `.aero` recording. It sits next to the mouse stream (`telemetry/events.jsonl`)
and uses the same clock.

**What the editor does with it:** typing and shortcuts count as screen activity, so the
webcam no longer fills the frame while you type with a resting mouse, and short scenes keep
the screen. Typing stretches become zoom targets. Shortcuts can show as a small badge
("Ctrl + Shift + P").

**Privacy rule:** the file never holds typed text. Typing is stored as stretches with a key
count only. Only shortcuts name a key, and only keys pressed with Ctrl, Alt or Win/Cmd held,
or F-keys.

### File

- Path: `<project>.aero/telemetry/keys.jsonl`. UTF-8, one JSON object per line, `\n` endings.
- Written incrementally and flushed on the same cadence as `events.jsonl`, so a crash loses at
  most the last flush. The editor ignores a truncated final line.
- No file means "keyboard not recorded": the editor falls back to mouse-only behaviour.
  The recorder writes no file when keyboard recording is switched off.
- Typical size: a few KB per hour.

### Common fields

Every record has:

| Field | Type | Meaning |
|---|---|---|
| `version` | `1` | Format version. The editor ignores the whole file for any other value. |
| `seq` | u64 | 0 for the first record, then +1 per record. Its own counter, separate from `events.jsonl`. |
| `t_us` | u64 | Microseconds on the recording clock: the same clock as `events.jsonl` `t_us` (0 = recording start after the countdown; paused time is included and written as a `gap`). |
| `kind` | string | One of the kinds below. The editor skips kinds it does not know. |

### Kinds

#### `capture` (exactly one, the first record)

What this recorder captures. Written at recording start (`t_us` 0, `seq` 0).

```json
{"version":1,"seq":0,"t_us":0,"kind":"capture","platform":"windows","shortcuts":true,"typing":true,"caret":true}
```

| Field | Type | Meaning |
|---|---|---|
| `platform` | `"windows"` \| `"macos"` | Lets the editor draw Win vs ⌘ and Alt vs ⌥. |
| `shortcuts` | bool | `shortcut` records are written. |
| `typing` | bool | `typing` records are written. |
| `caret` | bool | The recorder tries to report caret positions. Some apps never expose one, so `true` still allows records without them. |

#### `shortcut`

One shortcut press, at its key-down time.

```json
{"version":1,"seq":12,"t_us":8412000,"kind":"shortcut","modifiers":["ctrl","shift"],"code":"KeyP","label":"P","focus_inside_source":true}
```

| Field | Type | Meaning |
|---|---|---|
| `modifiers` | string[] | Held modifiers, in the order `ctrl`, `alt`, `shift`, `meta` (Win on Windows, Cmd on macOS). Left/right not distinguished. |
| `code` | string \| null | The physical key as a W3C `KeyboardEvent.code` (`KeyP`, `Digit1`, `Slash`, `Enter`, `F5`, `ArrowUp`, `Escape`, …). `null` for a modifier tapped alone. |
| `label` | string | What the key shows in the active layout, ready to draw: letters in upper case (`P`), symbols as typed without Shift (`/`), named keys in English (`Enter`, `Esc`, `Tab`, `Space`, `Backspace`, `Delete`, `Up`, `Down`, `Left`, `Right`, `Home`, `End`, `PgUp`, `PgDn`, `F5`). Empty for a modifier tapped alone. |
| `focus_inside_source` | bool, optional | The window receiving the key is in the recorded source: on the recorded display, or the recorded window itself. Omit if unknown. The editor ignores shortcuts with `false`. |

A key-down is written as a `shortcut` when, and only when:

1. a non-modifier key goes down while `ctrl`, `alt` or `meta` is held (Shift may be held too), or
2. F1–F24 go down (alone or with modifiers), or
3. `meta` is pressed and released with no other key in between, within 1 s (opening the
   Start menu or Spotlight). It is written at the release with `modifiers: ["meta"]`,
   `code: null`, `label: ""`.

Never a `shortcut`:

- **AltGr.** Windows reports AltGr as LeftCtrl plus RightAlt; keys typed with it are typing.
  This matters on Greek, German and other layouts.
- Shift plus a character (typing).
- Auto-repeat: a held key writes one `shortcut` at its first down only.
- The recorder's own hotkeys (start, stop, pause): nothing is written for them.
- Anything during the countdown or while paused.

#### `typing`

A run of typing, written once the run ends.

```json
{"version":1,"seq":13,"t_us":15230000,"kind":"typing","start_us":12010000,"end_us":15230000,"keys":38,"caret_start":{"geometry_id":"g1","norm_x":0.412,"norm_y":0.633},"caret_end":{"geometry_id":"g1","norm_x":0.598,"norm_y":0.633},"focus_inside_source":true}
```

| Field | Type | Meaning |
|---|---|---|
| `start_us` | u64 | Key-down time of the run's first key. |
| `end_us` | u64 | Key-down time of the run's last key (not the idle timeout after it). Equals `t_us`. |
| `keys` | u32 | Key-downs in the run, auto-repeat excluded. Never the keys themselves. |
| `caret_start`, `caret_end` | object, optional | The text caret at the first and the last key, when the OS reports one. `geometry_id`, `norm_x` and `norm_y` mean exactly what they mean in `events.jsonl` (normalized to the recorded source under that geometry). Omit when the caret is unknown or outside the source. |
| `focus_inside_source` | bool, optional | As for `shortcut`, taken at the first key. |

Typing keys: characters (with or without Shift or AltGr), `Space`, `Enter`, `Tab`,
`Backspace`, `Delete`, arrows, `Home`, `End`, `PageUp`, `PageDown` and `Insert`, pressed
without Ctrl, Alt or Win/Cmd.

- A run ends when no typing key goes down for **500 ms**, or at pause, stop, or a `gap`.
  The editor joins runs itself where it wants longer ones, so keep this short.
- A `shortcut` in the middle of a run does not end the run.
- A run with a single key is still written (`keys: 1`).
- Records stay in `seq` order. A `typing` record's `t_us` is its `end_us`, so a `shortcut`
  pressed during the run can have a later `seq` but an earlier `t_us` than the run. The
  editor sorts by time.

#### `gap`

A stretch where the keyboard state is unknown. The editor treats it as "might be typing",
never as "no typing". The exception is `hook_unavailable`: there the editor uses the mouse
alone, as if the keyboard had not been recorded, so a missing permission never blocks the
webcam for a whole recording.

```json
{"version":1,"seq":20,"t_us":61000000,"kind":"gap","reason":"recording_paused","start_us":42000000,"end_us":61000000,"dropped_events":0}
```

| `reason` | When |
|---|---|
| `recording_paused` | The recording was paused (written on resume or at stop). |
| `hook_unavailable` | The keyboard hook or event tap could not be installed or was removed. Written from that time to the end (or to when it came back). On macOS this includes missing Input Monitoring permission. |
| `queue_overflow` | Events were dropped between the hook and the writer. `dropped_events` is how many. |
| `secure_input` | macOS secure event input was on (password fields), so keys were not seen. |

### Platform notes for the writer

- **Windows:** `WH_KEYBOARD_LL` on the same kind of hook thread as the mouse hook
  (`capture/windows/record/mouse.rs`), with the same `RecordingClock`, pause flag and
  dropped-event counter pattern. `LLKHF_INJECTED` keys are recorded like any other key.
  Caret: `GetGUIThreadInfo` on the foreground thread (`rcCaret`, converted to screen
  coordinates, then normalized like the mouse). Many apps (Chromium, Electron) report no
  caret; then omit it.
- **macOS:** a listen-only `CGEventTap` for `keyDown` and `flagsChanged`, beside the mouse tap
  in `MouseHookMac.swift`. Caret: the focused element's `AXSelectedTextRange` bounds through
  Accessibility, when permitted; otherwise omit it.
- Labels come from the active layout at the time of the press (`ToUnicodeEx` with modifiers
  cleared on Windows, `UCKeyTranslate` on macOS).

### Versioning

New optional fields may be added to version 1; readers ignore fields they do not know.
A change to the meaning of an existing field, or to a rule above, needs `version: 2`.


<a id="window-telemetry"></a>
## Window telemetry (`telemetry/windows.jsonl`), version 1

The contract between the AeroShoot recorder (writer) and AeroEdits (reader) for the window in
front during an `.aero` recording. It sits next to the mouse stream (`telemetry/events.jsonl`)
and uses the same clock. `telemetry/geometry.jsonl` only describes the recorded display, so
the editor needs this file to know where the window you work in is.

**What the editor does with it:** when the front window is clearly smaller than the recorded
display (a big or second monitor), the screen is cropped to that window with a little room
around it, and the crop glides to the next window when you switch. Quick app switches,
popups, menus and tiny windows never move it. The user can switch it off for the whole video
or for any stretch.

**Privacy rule:** the file never holds window titles or window contents. Only an opaque id,
the executable name, the window's kind and its box.

### File

- Path: `<project>.aero/telemetry/windows.jsonl`. UTF-8, one JSON object per line, `\n`
  endings.
- Written incrementally and flushed on the same cadence as `events.jsonl`. The editor ignores
  a truncated final line.
- No file means "windows not recorded": the editor never crops. The recorder writes no file
  when it records a single window or an area (the crop only makes sense for a display).
- Typical size: a few KB per hour.

### Common fields

| Field | Type | Meaning |
|---|---|---|
| `version` | `1` | Format version. The editor ignores the whole file for any other value. |
| `seq` | u64 | 0 for the first record, then +1 per record. Its own counter. |
| `t_us` | u64 | Microseconds on the recording clock, the same clock as `events.jsonl` `t_us`. |
| `kind` | string | One of the kinds below. The editor skips kinds it does not know. |

### Kinds

#### `capture` (exactly one, the first record)

```json
{"version":1,"seq":0,"t_us":0,"kind":"capture","platform":"windows"}
```

#### `front`

From `t_us` on, this window is in front. Written at recording start, whenever the foreground
window changes, and when the front window's box changes (after a move or resize settles; at
most 4 per second while it is being dragged).

```json
{"version":1,"seq":7,"t_us":8412000,"kind":"front","window":"0x000A12F4","app":"Code.exe","role":"window","bounds":{"norm_x":0.052,"norm_y":0.041,"norm_w":0.611,"norm_h":0.808},"maximized":false}
```

| Field | Type | Meaning |
|---|---|---|
| `window` | string \| null | An opaque id, stable while the window lives (the HWND in hex on Windows, the CGWindowID on macOS). `null`: no app window in front on the recorded display (the desktop, or the front window is on another display). |
| `app` | string, optional | The executable or bundle id. Informational; the editor does not use it yet. |
| `role` | string | `window` (an ordinary top-level window), `dialog` (an owned window such as Save As), `fullscreen`, or a short-lived one: `popup`, `menu`, `tooltip`. The editor never crops to short-lived ones. |
| `bounds` | object | The window's visible frame (no invisible resize borders or drop shadow) normalized to the recorded source exactly like `norm_x`/`norm_y` in `events.jsonl`: `norm_x`, `norm_y` its top-left, `norm_w`, `norm_h` its size. It may reach past 0..1 where the window is partly off the display; the editor cuts it to the display. |
| `maximized` | bool, optional | The window is maximized (shown whole, never cropped to). |

#### `gap`

A stretch where the front window was not seen (the recording was paused, or the hook failed).
The editor keeps the crop it had.

```json
{"version":1,"seq":20,"t_us":61000000,"kind":"gap","reason":"recording_paused","start_us":42000000,"end_us":61000000}
```

### Platform notes for the writer

- **Windows:** `SetWinEventHook(EVENT_SYSTEM_FOREGROUND)` plus `EVENT_OBJECT_LOCATIONCHANGE`
  filtered to the foreground window, on the hook thread beside the mouse hook. Bounds from
  `DwmGetWindowAttribute(DWMWA_EXTENDED_FRAME_BOUNDS)`, converted to the recorded display and
  normalized like the mouse. Role: `menu` for `#32768`, `tooltip` for `tooltips_class32`,
  `popup` for `WS_POPUP` windows without a caption, `dialog` for owned windows,
  `fullscreen` when the box covers the display.
- **macOS:** `NSWorkspace.didActivateApplicationNotification` plus the front window's
  `kAXPositionAttribute`/`kAXSizeAttribute` (or `CGWindowListCopyWindowInfo` layer 0), in the
  display's points converted like the mouse.

### Versioning

New optional fields may be added to version 1; readers ignore fields they do not know.
A change to the meaning of an existing field, or to a rule above, needs `version: 2`.
