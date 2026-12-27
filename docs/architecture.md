# Architecture: how AeroEdits is built

Implementation and recorder contracts, reconciled 8 November 2026. These describe code and
intended invariants. What `GAP-…` numbers mean: [Fixed bugs](#fixed-bugs).
Build and setup: [root README](../README.md). Product constraints: [Product](product.md).
How to measure, and the dependency policy: [Measuring and maintenance](#measuring-and-maintenance).

## Stack

- **Front end:** React + Vite + TypeScript + Tailwind, zustand stores, dockview workspaces
  (Edit, Shorts, Clips, Faceless). `front-end/src/lib/ipc.ts` wraps every backend command.
- **Back end:** Tauri v2, Rust. Every Tauri command is a thin wrapper over
  `commands::*_impl(&AppState, …)`; the MCP server calls the same `_impl` functions under the same
  locks (`command_lock`, then `opened_project`), to share revision/undo behavior.
  Publish commands and checkpoint saves check that the project is still the open one (GAP-011, GAP-029).
- **Media:** FFmpeg (bundled sidecar; Homebrew's in a macOS build made without it) behind
  `media/ffmpeg.rs`. Compositing in wgpu (`render/composite.wgsl`),
  with a CPU path kept at parity by tests. One wgpu instance, adapter and device per process,
  shared by every compositor: opening a second one while threads start and end deadlocked
  inside the NVIDIA driver (instances 8 Dec, devices 23 Dec). Validation only with `WGPU_VALIDATION=1`.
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
  `voice_on_top_db` replaces the fixed drops with measured ones: the game and music that far under
  the voice while it talks, up to its level when it rests, effects never over it, music 3 dB over
  it around hype hits (GTA 6 and Gaming presets: 15 dB). A track's own drop stays, capped.
- **Libraries** (`sound_library.rs`, `music_library.rs`, `meme_library.rs`): built-in sounds
  are compiled in and written once to the app folder; meme clips (short silent clips laid over
  the whole frame on their own video track) are only the user's own since 26 Dec, when George
  had the 25 built-in public domain ones taken out; built-in music is too big for that, so each track is pinned
  by size and SHA-256 and downloaded from the Free Music Archive on first use. Placing either
  imports it into the project with its licence; music that needs credit is refused for the
  library and flagged by `check`. A music bed starts, repeats and ends on the song's bars when
  `dsp/beats.rs` finds a steady beat (SND-8).
- **Magnetic** ripples every unlocked track; off, cuts leave gaps and moves overwrite. Empty time
  is black. `closeGaps` closes the time where nothing plays on any unlocked track, the start
  included: one gap (right-click it) or all of them (the timeline's Close gaps button, there only
  when there are any). A gap that music or a graphic plays over stays.
- **Edits** are a typed `SequenceEdit` enum (including: add/move/remove track, place asset, move,
  trim, ripple trim, split, delete, delete range, link, unlink, set clip, set magnetic, set speed,
  restore cuts, close gaps…), applied to a copy and committed as one revision (`project/revision.rs`).
- **Clocks: one mapping primitive.** `sequence/clock.rs` builds, from the clips that play a stream
  or asset, a map between source time and timeline time (a moment can appear twice; the earlier
  clip owns it). Transcripts, captions, word cuts, silence suggestions, zooms, layout sections,
  chapters and shorts all live in **source time** and are mapped through a clock on read, so they follow cuts,
  reorders and undo. Repeated footage keeps its captions (GAP-023), and automatic
  captions leave out muted speech (GAP-022).
- **Revisions and undo.** Every edit bumps `revision`; edits pass `expected_revision` and a
  mismatch is refused ("Stale edit revision").
- **History on disk** (`project/history.rs`, SAFE-2). Each edit state is saved gzip-compressed
  in `history/states/<sha256>.json.gz`, named by its JSON with `revision` zeroed (so undo and
  redo write nothing new); `history/log.jsonl` is append-only (commit, undo, redo, drop,
  checkpoint lines) and is replayed, checked against `project.json` and rewritten on open. A
  crash between saving the edit and the log comes back as a "Change made outside AeroEdits"
  step. `EditHistory` holds steps, not documents; up to 2 GB of states per project, oldest steps
  first, no step limit. Steps are named from what changed (`history::describe`; clips cut from
  the video are "Clips", shorts made from a take "Shorts") and marked as
  an agent's while its MCP call runs (`history::as_agent`, a thread-local set in `tools::call`).
- **Agent runs.** An agent's steps carry a run id while the same agent keeps editing within 15
  minutes with nothing of the user's between; `preset` starts a new run. Undoing a run
  (Agent panel, MCP `undo` `run: true`) restores the state from before it as one new step and
  marks its batches undone.
- <a id="agt-7"></a>**Versions (AGT-7).** Each agent run is a version, V1, V2…, listed at the top of History with what
  changed, its time and agent. The app can't see the chat, so the agent says the rest after a run
  (`checkpoint` `op: describe`: the user's words, its model, a one-line summary); a version
  without it shows its changes. Going back (History, or `op: back`) puts the edit and the graphics' files as that
  version left them, in one step that is a version of its own, and withdraws waiting batches. Caption marks
  stay: only checkpoints keep those. A number is never used twice; a version goes when its steps do.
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
- **Caption lines** (`captions::build_cues`) always end at a sentence end, a pause of 0.7 s, a
  hand break or a jump back in the source, and hold at most the word limit and 5 s. Between those,
  `captions::chunked` picks the breaks that cost least: after a comma, colon or semicolon first,
  then before a conjunction or preposition, then at a pause; not after "I", "the" or "a" or
  before a particle ("set up") when another break fits; lines of even length (8 words at 6 are
  4 + 4), no last line of one word and rarely one of two.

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
  The PC transcript is optional. Of the sounds the transcriber tags, reactions (laughs, screams, cheers;
  English and Greek, `transcript/sounds.rs`) stay and the others go with their gap unless
  `keepSoundEvents`. A tag kept, in this pass or the silence pass, protects only where the
  microphone hears it: Scribe stretches tags over the quiet up to the next word (a 2:46 throat
  clearing, 25 Dec). Noises inside recognized words remain protected. Optional quiet-edge refinement trims at most 200 ms per word edge
  without changing saved word/caption times. Review gap suggestions because ASR can omit speech.
- Audio → Reduce mouth clicks (`media/polish.rs`, FFmpeg `adeclick`) is timing-preserving repair
  on speech tracks, with strength, undo and cached preparation shared by preview/export. It is
  separate from classifying/muting detected noises. Strong repair can soften consonants; long
  recordings may need minutes of preparation. FFmpeg with `adeclick` is required on macOS too.
  The cleaned copies live in the system's temporary folder (`aeroedits-voice-*.wav`). The window deletes its own when it
  closes; at the first use in any copy of the app (window, `serve`, `render`, tests), ones older than two days are
  deleted too, and a copy still running makes again any it finds gone (26 Dec; 3.8 GB had gathered in a week).
- New projects target −14 LUFS. Polish levels loud 100 ms blocks before normalization/limiting;
  the limiter caps at −1 dBFS. Adjacent clips with spare sound crossfade around the cut; otherwise
  edge fades apply. Room-tone noise mutes are described below. Listening remains required.
- Synthesized click/whoosh telemetry cues (`sound_effects.rs`) are opt-in in audio settings,
  ducked under speech, density-limited and omitted inside graphics or removed time. Library
  sounds/music are separately imported assets with licence checks; they are not graphic audio.
- Graphic sounds (`graphic_sounds.rs`): each template names its sound, where its loudest moment
  lands and its level ([AUTO-4](#auto-4-sounds)); placed with the graphic in gaming presets, or on
  every graphic at once by `library` `kind: sound` `op: cues`. SND-2's role marks (`data-cues`)
  and its "Graphic cues" track are gone.

## Picture: layouts, zooms, telemetry

- **Layouts** (`layouts/`): a timeline has a base layout and sections
  `{media, source_start_us, source_end_us, layout, transition, auto, rule}`. `resolve` maps them
  through clocks once per evaluator (sliver rules: base gaps under 1 s absorbed, pieces under 1 s
  hidden but kept), `arrange` turns a layout into slot rects for a canvas, `lerp` blends two
  arrangements for moves (the Tutorial preset's `transitionMs` is 0, so its scenes change with a
  hard cut; George, 9 Dec). One drawing path for the video and shorts in
  `export::SceneEvaluator::scene_at`. `pick` rules: rest (camera while the mouse rests and you
  talk), busy (screen while clicks/typing come fast), hook (camera on a short's opening line; in a
  gathered clip only on its first piece), no-footage (take shorts). `paced` (LAY-3) bounds what they give: screen 2–8 s, camera
  2–5 s, a long rest carried on as a 1.4× punch-in 1.5–4 s, and at most `shotsPerMinute`
  shots starting in any minute (opening line, then busy, then rests, then punch-ins). A shot
  that meets the next may run up to a second past its bound. Waits for [George's look](#lay-3).
  With `reactions` or `rotate` the video is picked from what is said instead (`layouts/spoken.rs`,
  [LAY-8](#lay-8-built)). A camera filling the frame can move (`cameraOnly.motion`, `Resolved::face_scale`); a bubble never does.
  A bubble at one of the nine spots keeps `edge_gap_pct` (3 % of the short side) from the canvas
  edges, measured outside its border, torn paper included; "Anywhere" may touch them.
  A `tall` bubble is a 9:16 card, up to 92 % of the height. Over 60 % at a left or right spot on a
  wide canvas, a fitted screen moves beside it (`beside_card`), and it doesn't hide for the mouse.
  Torn paper follows the camera's shape and moves like stop motion: four tears, 0.16 s each, by the timeline's clock (`tear_at`).
- **Zooms** from clicks, dwell, click clusters and typing (`zoom/`), eased in recording time.
- **Telemetry** (`telemetry/`): `events.jsonl` + `geometry.jsonl` (mouse), `keys.jsonl`
  ([contract](#keyboard-telemetry)), `windows.jsonl`
  ([contract](#window-telemetry)). Drives zooms, layout picks, window crop, bubble hide,
  shortcut badges and the click/whoosh lane (`sound_effects.rs`).
  <a id="mac-16-built"></a>**A screen of another shape** (MAC-16, 24 Dec): AeroShoot fits it into the picture with black bars but counts
  positions across the screen alone, 96 px off at the sides of a 16:10 screen. `telemetry/fit.rs` works the bars
  out from `geometry.jsonl` (`bounds` against `output_width` and `output_height`), and every reader (mouse, caret,
  windows, the drawn pointer) turns its positions into the picture's. Nothing past the readers knows of bars.
  Checked 24 Dec on two Mac recordings: at the clicks on the Dock (0:10.5 and 0:17.9) the pointer is on the icon.
  <a id="mac-17-built"></a>**The Dock stays whole** (MAC-17, 24 Dec): a new project crops 5.5% off the bottom to hide the Windows
  taskbar, which cut the Dock in half. When the first recording is a Mac's (`quartz_global` in `geometry.jsonl`,
  `fit::on_a_mac`) that crop is 0 (`preset::show_the_dock`), also after a reset, and it does not count as a change the user
  made. A preset with a bottom crop of its own decides instead.
- **Screen tilt** (`render::Tilt`, FX-6): the style's turn and lean put a fitted screen, its shadow, cursor and effects in 3D perspective about its middle (`Scene::tilt_screen`, right after they are pushed). The GPU gets each corner's clip-space `w`; the CPU path maps each pixel back through the inverse homography (`layer_pixels`). The tilt scales down to flat as a zoom reaches 1.5×.
- **Screen effects** (`effects.rs`, FX-2): a box of a screen recording's own picture (0..1) over
  a stretch of its own clock, so crops, zooms, layouts and cuts never move it. `scene_at` draws
  the ones showing right after the pointer (`Scene::push_screen_effect` maps the box through the
  screen layer's rect and uv); a dim or a blur behind goes in just before its graphic
  (`Scene::push_blur_behind` blurs the screen and camera layers under the graphic's rect). Blur and the spotlight are
  shader passes (`pass_kind` 2 and 3 in `composite.wgsl`, twinned on the CPU in `blit_effect`);
  blur and magnifier layers draw the screen's texture again (`Layer::shares`) instead of
  uploading the frame twice. A blur or hide never fades. Snap zooms, shakes and flashes move or cover the
  whole frame instead ([HYP-2](#hyp-2-built)). Four more came with [STY-3](#sty-3-built): a marker,
  a verdict's colour, the face in black and white, and a blurred opening.
- **Faces:** YuNet tracks per camera asset in source time; `focus_uv` frames each camera slot on
  the face, lining up every 30 s rather than following; per-clip hand framing overrides.

## The agent connection (MCP)

`src-tauri/src/mcp/`. Measurements of real agent edits are in
[Agent edit evaluation](#agent-edit-evaluation-eval-1).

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
  revision. Autopilot accepts automatically; edits that only place media at or after the end
  (`only_appends`: the next part of a recording) are applied at once without it.
- **Project binding.** Each open gets a fresh `project_handle` (a UUID), reported to agents as
  `project` by `project_info`, `status` and `proposals_list`. `tools::call` (the one entry the
  server uses) takes a `project` argument out of any call and refuses it when another project is
  open; `propose_cuts`, `propose_edit` and `undo_batch` require it, and proposals check it again
  under the command lock (`with_proposals(state, Some(handle), …)`), as the UI's commands do.
  `tools::takes_project` adds the argument to every writing tool's schema.
- **Unknown arguments.** `tools::call` refuses a top-level argument a tool's schema does not
  list, naming the ones it takes (14 Dec: `speed` dropped a guessed `fromWord` without a word
  and asked for `fromUs`). `graphic_add` also takes one graphic's fields at the top level.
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
  `aeroedits-agent-activity`, `aeroedits-agent-graphic`, `aeroedits-agent-opened` so the UI
  refreshes.

## Graphics

`src-tauri/src/graphics/`. Decided in Graphics v1 (15 Oct; see [Product](product.md#settled-constraints)).

- **Asset:** a HyperFrames project in `graphics/<id>/` (`index.html`, `graphic.json` with
  variables, its own style if any, its own look tokens, length). Variables are declared with `data-composition-variables`.
  A new graphic starts at the size it plays at (`design_for`, 9 Dec): its root's
  `data-width`/`data-height` and viewport are the video's render size (1080x1920 in a 9:16
  video) or a take short's box, and the asset's size reads them; renders still size it to theirs.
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
- **The look** (`look.rs`): a style's graphics look (its parts' values, five global controls,
  hand-set tokens; scaled at 9:16; a graphic's own tokens may set a role as `color-<role>`,
  #RRGGBB, shown in the Inspector for a graphic on the parts), injected into every render after the composition's own
  defaults on `[data-composition-id]`: the KIT-1 contract (`--color-<role>`, `--type-*`,
  `--surface-*`, `--ground`, `--motion-*`) and nothing else (KIT-4 removed the `--look-*` tokens
  and the `background`/`text`/`accent` colour variables); part of the render hash. Find the root by `graphics::root_at` (the attribute with a
  value), never the first `data-composition-id` in the file: the look's selector comes first.
- **Styles** (`src-tauri/src/style/`): built in (App, GTA 6, Afterglow, Afterglow Orange, Workbench) or app-level
  `<config>/AeroEdits/styles/<name>/` (`style.json`, `design.md`, logo). A style names one of
  each part (`style/parts.rs`, KIT-1): a palette (`parts/colours/<n>.json`: ten roles, a light
  and a dark set; the project stores which set it wears in `colorSet`, its shorts and clips
  follow), a type and surface (`parts/type/<n>/type.json` and its font files), a motion pack
  (`parts/motion/<n>.json` numbers + optional `<n>.js` verbs) and, through the type part, a
  ground (`parts/grounds/<n>.css`). Built-in parts are files in `src-tauri/graphics/parts/`; a
  missing part falls back to the built-in. The parts become a `<style id="aeroedits-brand">` at
  render time (`style/brand.rs`), the pack's numbers `window.__aeroMotion` in a script before the
  first, and `graphics/motion.js` (`AeroMotion.timeline()`: enter, exit, reveal, emphasize,
  stagger, count, draw, turn, idle on one paused, seek-safe GSAP timeline) is staged beside any
  graphic that loads it. A graphic's `graphic.json` lists its `layouts`, `verbs` (read from its
  HTML) and `signature` marks;
  `style::dress` puts the frame and caption look onto a document as it is drawn (the
  `#[serde(skip)]` fields of `EditLayout` and `CaptionSettings`: never stored). Projects and
  graphics store a style's **name**, so a rename is recorded in `styles/renamed.json` and every
  lookup follows it. A save builds the new folder beside the old one and swaps it in.
  The Style panel's "Motion and its own graphics" section (`style/StyleMotionEditor.tsx`) edits
  `motion` and `ownGraphics`, at most four, each a graphic used in place of the preset's for one
  of its kinds. Which graphics a video uses, and when, is the preset's ([KIT-15](#kit-15-built)).
- **Presets** (`src-tauri/src/preset/`): built in (Tutorial, Gaming, Shorts, Clips, Faceless long, Faceless short) or app-level
  `<config>/AeroEdits/presets/<name>/` (`preset.json`, `method.md`, `rules.md`). A document is
  stored with `preset::stored` (the parts a preset sets written as `presetChanges`, a JSON merge
  patch over the preset's values) and read with `preset::read`, in `project.json` and in history
  states alike.
- **Agent file writes** (`write_file`): plain relative paths only, and no symlink or junction
  anywhere in the path (the graphic's folder included), like the project's `safe_path`.
- **Lint** (`render::lint`): `graphic_write_file` (an `.html`) and `graphic_render` answer with
  `hyperframes lint` of the graphic. The app puts `motion.js` beside a graphic only when it
  stages a render, and HyperFrames' `missing_timeline_registry` looks for the
  `window.__timelines` registration in the page and the scripts beside it, so a graphic that
  loads `motion.js` without its own copy is linted as a copy with it beside, as it renders.
  Test: `templates_lint_clean_real` (every built-in template, 0 errors).
- **Library** (`library.rs`) and **gate** (`gate.rs`): saving to the library runs a no-model check
  (lint, network refs, kit colours, layout overflow and contrast at 16:9 and 9:16 with long text,
  first/last-frame coverage, variable changes visible, and at 9:16 words kept off a short's
  platform bars as `check` measures them, and what it draws in the accent at 16:9 still there
  at 9:16 and in a split part (a portrait rule can squeeze a part to nothing without any
  overflow): warnings, but every built-in template must clear both; text under a phone's
  reading size, 2.6% of the short side, from HyperFrames' craft check: a fail for the graphic's
  own text, a warning when only long text shrinks that far; a split part's scripts see the
  portrait `matchMedia` too) in parallel headless Chromes, ~26–30 s, cached
  by source hash; pass → "template", fail → only "as is" at the user's word. A graphic written
  on the parts (it loads `motion.js` or uses `var(--color-*)`) also goes through the matrix
  (KIT-2): every copy is staged in a cell (palette set × motion pack, App parts), and its 16:9
  and 9:16 copies render again in dark/calm, light/snappy and dark/snappy with Workbench's
  type (typewriter labels, tight corners; and its split part in that last cell when
  `graphic.json` lists `split`), checked for contrast, overflow and
  runtime errors and the 8 s copies for timing; its 8 s copies may change at most 0.2% of the
  frame between 4 s and 6 s (`hold`; skipped when it calls `idle`); a raw colour (hex,
  `rgb()`/`hsl()`, SVG colour attributes, a script's `.color = "..."`-style assignment, common
  colour names), font family (also in a `font:` shorthand) or ease (`ease:` strings,
  `cubic-bezier`, timing functions) outside `var()` and the `signature` marks fails
  `contract` with file and line (shipped `*.min.js`, `motion.js` and three.js skipped); off the
  parts that check warns. `readingTime` warns when its words (3 a second, plus the calm pack's
  in, stagger and out) need more than 3 s. About 55 s for `blank`.

### Image library

Still pictures for graphics, built into the app (`src-tauri/src/image_library.rs`).

- **Files:** `src-tauri/assets/images/<look>/...` as WebP (SVG for flags, maps, wordmarks), and
  one `catalog.json`: the looks, topics and groups (with the words a beat matches on), and per
  picture its look, what it depicts, where it goes, size and licence. `build.rs` embeds every
  file. The repo is the only copy; `LICENSES.md` says where each set came from.
- **Looks:** one set per look, because a video keeps one look (GFX-5): `broadsheet` (faceless
  explainers in any style, 245; `look_of`), `light`, `dark`, `editorial`, `neon` (the same 60 subjects each), and
  `sourced` (real flags, maps, wordmarks, portraits; shown with every look, marked `*`). A style
  takes the look whose `styles` list names it, else the nearest by background and accent colour.
  The ink pictures are dark lines on nothing, so on a dark ground `AeroMotion.print` puts them on a pale card.
- **Images page** (`ImagesPage.tsx`, a page of the Media panel after Media and Graphics): the project's look (or another)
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
are in [Roadmap](ROADMAP.md#fcl).
The Python Explainer repository informed the port; AeroEdits does not run it or its VPS timer.

- **Production** (`faceless/mod.rs`): an ordinary project, usually under
  `Documents/AeroEdits/Faceless`, with `faceless/production.json` outside edit undo. Stages:
  research, script, review, cast, voice, visuals, package, publish; its genre picks which run
  ([GEN-1](#gen-1-built)). Each records input/output
  hashes and a timestamp; changed upstream input makes downstream stages stale. A stage's
  own file changed after it finished is no longer certified (GAP-027), and a voice is accepted only
  for the script it reads (GAP-008). A stage label is not content proof.
- **Stories/profile** (`faceless/{discover,ideas,profile,stories,watch,demand}.rs`): on-request
  discovery from feeds, HN, releases, viral repos/papers and lab sources, plus Treg X/Reddit.
  `<config>/AeroEdits/faceless/stories.json` keeps a week; `profile.json` replaces the built-in
  `aero-ai-news.json`. Grouping uses rare headline words/numbers, stemming and lead/half-group
  checks. Long/short ranks expose components; agent triage contributes 40%, with pin/join/
  separate controls and ranking movement. Similar events can still split; manual repair exists.
- **Research network** (`faceless/{evidence,treg}.rs`): explicit requests only. Page fetches
  cap bodies at 3 MB, check each redirect, detect paywall/consent failures and identify the app
  honestly. Each hop connects only to the addresses its public check resolved (GAP-013); behind a
  proxy, the proxy looks hosts up itself. Treg can read PDFs, Google News links and
  script-built pages; refusing sites stay unreadable. Dossier text/quotes are stored locally.
  Quotes must be present, and numbers match with their sign, unit and magnitude (GAP-026); neither
  proves that a fact is true. Research readiness counts facts/origins.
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
  and Broadsheet style. Open blockers hold review. The Script view (`ScriptView.tsx`) shows it.
- **Voice** (`faceless/voice.rs`, `commands/faceless.rs`): OpenRouter TTS per scene on the user's
  key; profile holds model/voice/speed (built-in Mark, `inworld/inworld-tts-2-flash`, 1.2x).
  Fingerprints avoid repaying unchanged scenes; explicit redo forces a new request. FFmpeg
  retimes to WAV, adds a 0.25 s lead and 0.45 s scene spacing, joins, imports as speech and
  replaces prior narration in one undo step, then uses app transcription. QA lists misheard
  names/numbers and length problems. A new take moves the graphics placed on the old one with
  their words (start, end and action), lined up on the words both takes say, in one undo step
  (1 Dec); the voice reply says how many moved. Narration is named by its takes' audio, so a
  redo of the same words that sounds different is a new narration to accept (GAP-004). Acceptance is by listening.
- **Visuals** (`faceless/visuals.rs`): graphics stay separate timeline assets. `graphic_add`
  `actionWord` resolves the action cue against narration words. Visual checks block uncovered
  time (any empty opening frame, as the narration's lead-in leaves one), note too long without
  change (1.5 times the genre's longest shot, 12 s for the explainer, [GEN-3](#gen-3-built);
  FCL-14, 9 Dec: twice the average shot of the video the preset's graphics were read from, when
  its playbook names one; the note says which), reading load >3 words/s, repeated kinds/templates and starts between words; `fill`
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
- **Look:** both Faceless presets wear [Afterglow](#sty-2-built); the pictures stay the ink engravings, on a
  pale card. Seven dedicated parts (`headline`, `quote`, `verdict`, `bars`, `dates`, `chart`, `picture`) plus
  existing templates or agent-authored parts. Image look follows the style. The old explainer's
  twelve kinds are not twelve templates here; the rest are listed under FCL-5.

**Publishing is app-wide** (`publish/{mod,zernio}.rs`, `commands/publish.rs`,
`components/export/PackageEditor.tsx`, `UploadStep.tsx`). Each project stores target-keyed
packages in `publish/package.json`, outside undo: main `video` or a short/clip ID. Metadata,
chapter insertion, disclosure (default on for new faceless packages), image/export-frame/edit-
playhead thumbnails, constraints and 160 px preview share one editor in Export and Publish.
Ordinary upload can omit a thumbnail; a completed faceless package requires tags, and a long
one a thumbnail too (a short needs none: Shorts show a frame of the video).
Generated thumbnails: [PUB-1](#pub-1). `lib/packageSaver.ts` saves
as you type, keeps the last change on closing, and Upload waits for every save (GAP-015/016).
Commands take the handle of the project they were opened for (GAP-011).

File → Accounts stores Zernio's key like other service keys and chooses the only active
YouTube channel automatically. Upload requests private, scheduled (>5 minutes ahead) or draft,
with `madeForKids: false`, category and disclosure; no immediate-public mode. A scheduled
request is a request for future public release and still needs the user's go. The journal
(`publish/uploads.json`) records before posting, uses an idempotency key and looks up a lost
reply. Identity is file digest/channel/title; changed release or details are
reported, not dropped (GAP-002).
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
  compares document content rather than revision alone. The fingerprint includes the transcript
  words shown and the graphic files (GAP-009), and is kept between polls while they stay the same
  (GAP-007). An export reads the transcripts as they were when Export was clicked and fails if a
  graphic's files change before it ends (GAP-018). The history is written under one lock (GAP-012).
- **Changes since the last export** (`export/changes.rs`, DLV-6): a finished video export
  keeps its edit in `exported-edit.json.gz` (newest only). The list diffs it with the edit now
  by content, not by walking history steps, so undone steps don't show and every time is in
  the edit now: kept source ranges per recording/video/sound (cuts, time put back, quoted from
  the transcript), clips of graphics and images by id, anchored items by id, then settings.
- **Blips** (`check::blips_after`, `commands::cut_pass_locked`): the cutting passes (`silence`
  in both modes, `fillers`, the Jump cuts panel's Apply) also cut, in the same undo step, what
  they leave between two cuts when shorter than the cleanup setting `blipMaxMs` (300 ms; 0 is
  off) with no part of any microphone's word in it; tagged reactions keep their piece, and
  every tagged sound with the gap setting `keepSoundEvents`. Dry runs count them. Manual edits leave them to `check`.
- **`check`** (`check.rs`) reads the selected video or short edit only (no decode, no model, ~3 ms): missing media, black
  frames, no sound, blips between cuts, words cut partway, the same words on both sides of a cut, flashing zooms, captions over the
  bubble, captions too fast or with text that its box or outline does not set apart from a dark
  or light picture (under WCAG's 3:1 for large text; the emphasis word is not checked), chapter
  rules, loudness not normalised, pending proposals, the same footage twice, a graphic that does
  not match the words said over it ([SAY-1](#say-1)), flashes and zoom twitches
  ([CHK-3](#chk-3-built)). Safe
  fixes, each its own undo step.
- **`storyboard`** (`mcp/storyboard.rs`, agents only since 22 Oct 2026): a tile per scene (split
  where camera, zoom, graphic, chapter or a long silence starts; ≤ 48 tiles, ≤ 2048 px) plus a
  JSON line per tile.
- **Zoom glides** are timed on the edited video: `zoom::kept_stretches` gives each zoom the parts
  of it the edit keeps, and `zoom/eval.rs` eases in and out over those, so a cut through a glide
  never makes it jump (the old "zoom jumps" check and its fix are gone).
- **Export** (`export/mod.rs`): decode at the export fps, composite on the GPU, convert to NV12 on
  the GPU, encode with NVENC/AMF/QSV, VideoToolbox on macOS (one-frame test) or libx264; writer thread with a two-frame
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
  a frame finishing after a newer one isn't shown); on Windows and macOS the
  preview is drawn by wgpu under a transparent webview (`AEROEDITS_PREVIEW=webview` turns it off).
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
- On a Mac it draws into a Metal layer of our own view, placed below the webview in the window
  (`render/underlay_macos.rs`). AppKit may only be asked on the main thread, so the view notes its
  size in pixels and whether the window can be seen as they change, and the presenter reads the
  notes. A window that cannot be seen is not drawn: it gets no drawables, and wgpu would wait for
  one for ever.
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
  `useBusyRun`, `DialogBackdrop` and `media/libraryParts`.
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
  compatible snapshots and ignore late responses after ownership changes. Audio changes have
  their own queue (`lib/audioQueue.ts`, GAP-010), packages `lib/packageSaver.ts` (GAP-015/016).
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
- **Copies and removals (ORG-2):** a preset copied from a built-in (or from such a copy) keeps the
  built-in as it was in `builtin.json`; `store::newer` compares that, the built-in now and the copy
  part by part (each field, each `values.<part>`, method, rules) and `take_builtin` takes the parts
  only the built-in changed, as a new version, then compares with the built-in as it is now.
  Removing a preset or style moves its folder to `.removed/<id>/` with `removed.json` (name, when,
  the old names that led to it); `style/removed.rs` keeps the newest 50 and brings one back.
- **Seek-safe graphics:** all visible changes must follow deterministic timeline state. Avoid
  callback-driven text updates or measurements before HyperFrames sets the root height.
  Use transform-based movement; inspect the actual render and short-duration placements.
- **Timeouts (QUAL-7):** the agent pipe gives up after 10 s of a busy app; the AI client's test
  server bounds its waits. Do not filter libtest's notice of tests running over 60 s.

<a id="mac"></a>
## Mac: the same code

- **One media path.** The Mac uses the shared FFmpeg, wgpu and cpal code, as Windows does (22 Dec). Its own
  Swift decoder, exporter, preview and sound were removed: they could not open WebM, which every graphic is,
  and new features went only into the shared path. FFmpeg uses VideoToolbox for encoding. Sources up to
  1600p are decoded on the processor (`hwaccel_for_stream`), because starting a VideoToolbox decoder made a
  jump take 570 ms instead of 140. A preview that can't be drawn in the window falls back to JPEGs.
- **The bundle.** FFmpeg is Martin Riedl's 9.1 for Apple Silicon. Build with `scripts/build-macos.sh`, check with
  `.github/workflows/mac-dmg-check.sh`. The `.dmg` is signed ad hoc, with no Apple account by decision, and joins the draft release.
- **Models** (words, faces, cut-out, depth, draft voice, sound split) run on the CPU through ONNX Runtime; the
  local review model runs on Metal and is refused with under about 3.5 GB free.
- **Measured** on an M1 with 8 GB, 1080p60: export at 1.6 to 1.8 times real time, the app at 335 MB (its FFmpeg
  1.0 to 1.2 GB), the preview at 60 fps. In an exported 10 minute sync test sound and picture did not drift.
- <a id="mac-13-built"></a>**Real recordings** (MAC-13, closed by George 24 Dec): one made on the Mac, with typing and 17 clicks, opens,
  zooms and draws right. One made on Windows was not opened on the Mac.
- <a id="mac-8-built"></a>**First run of the installed app** (MAC-8, 24 Dec): a `.dmg` built with `scripts/build-macos.sh` opens on
  George's Mac. Menus, Settings, a key in the Keychain, the Codex connection, Space, split, Undo from the menu
  bar, and quitting and opening again work. The first release on GitHub with a `.dmg` is v1.1.0 (24 Dec).

What is left: [Roadmap](ROADMAP.md#mac).

## Measuring and maintenance

Moved here from `verification.md`, closed on 23 Dec 2026. Its older results:
`git show 7cc6d76:docs/verification.md`. Test on copies of recordings, in a scratch project, and don't touch Rust
while an agent run or an export is going.

<a id="agent-edit-evaluation-eval-1"></a>
### Agent edit evaluation (EVAL-1)

Rerun after changes to cost or quality, with the same inputs. Record the build, model, exact prompts, tool
trace, corrections and cost.

- **Inputs:** copies of the recordings [the roadmap names](ROADMAP.md#eval-1), from `Documents/AeroShootRec`. The October
  ones the first runs used are gone, so new results are not comparable with those.
- **App:** a dev build with `AEROEDITS_MCP_DEV=dev` and a fresh project for each run.
- **Runner:** [run.sh](plans/eval/run.sh), one headless Claude Code turn at a time with only the AeroEdits tools.
  Set `EVAL_DIR` to a scratch folder holding an `mcp.json` that starts the dev program with `--mcp-stdio`, then
  `bash <repo>/docs/plans/eval/run.sh T1 <absolute prompt file> [session id]`.
  <a id="eval-2"></a>With a session id the turn runs on a copy of that session (`--fork-session`), so follow-ups of one edit don't see
  each other; the copy's id is printed for the next turn. A tool that isn't allowed is refused (`dontAsk`), never asked
  about. `EVAL_MODEL` picks the model, Opus 5.6 by default, the one George edits with (runs 4 and 5 were on Sonnet 5.5).
  <a id="cost-6"></a>The summary shows how full the plan's five-hour and seven-day windows are, from the stream's `rate_limit_event`;
  the dollar figure is what the turn would cost at API prices.
- **Turns:** T1 edits the tutorial, T2 adds graphics, S1 makes a short from the take; each stops before export.
- [tokens.py](plans/eval/tokens.py) shows what was read. A resumed session reports its total cost: subtract.
- **Judge** cleanup, word endings, the right short, one style, readability, graphics that mean something, and
  corrections. Count questions the preset already answers and pictures read one at a time.

| Run | Calls and cost: T1, T2, S1 |
|---|---|
| 4, 24 Oct | 13 $0.191, 5 $0.080, 13 $0.122: together $0.393 |
| 5, 1 Nov, more work done | 18 $0.237, 13 $0.161, 26 $0.293: together $0.691 |
| S1 again, 1 Nov | 22 calls, $0.307 |

<a id="speech-review-evaluation"></a>
### Speech review evaluation

The probe is `ai/review_probe.rs`; the labelled cases are in [plans/review-eval](plans/review-eval/). The English
cases need the recordings on George's PC; the Greek ones run anywhere. In PowerShell, in `src-tauri`, with the build
environment of `scripts/build-windows.ps1`:

```powershell
$env:AEROEDITS_REVIEW_CASE = (Resolve-Path ../docs/plans/review-eval/el-a.json).Path
$env:AEROEDITS_REVIEW_ENGINES = 'rules,local,cloud'
cargo test --release --lib --features local-llm review_probe -- --ignored --nocapture
```

`rules` runs alone; cloud engines cost credits. `AEROEDITS_REVIEW_DUMP=1` prints numbered words for labelling,
`AEROEDITS_REVIEW_OUT` sets the report folder, `AEROEDITS_REVIEW_CLOUD_MODEL` another model.

| Measured | Missed cuts and wrong cuts |
|---|---|
| English A to C, 18 cuts (21 Oct) | rules 11 and 2, local 9 and 12, cloud 5 and 2 |
| Greek A, 19 cuts (21 Oct) | rules 15 and 0, local 10 and 1, cloud 1 and 0 |
| Greek A by model, thorough (28 Nov) | `gpt-6-luna` 1 to 2 and 0, `gpt-4.1-mini` 8 to 12 and 0 to 1 |
| English A to D, 33 cuts (2 Nov) | thorough 5 and 4, fast 2 and 3 |

So the default model is `gpt-6-luna`, cloud fillers are cut directly, and retakes and local suggestions wait for
a review. The samples are small, and the rules were tuned on these same recordings.

23 Dec 2026, models tried through OpenRouter on real recordings:

- **Text:** `deepseek/deepseek-v4.1-flash-1214` is level with Luna on the two Greek cases (2 runs each). On two
  English recordings (1,200 words each, 4 runs) it missed an abandoned start ("their Lido,") in all 4 runs where
  Luna cut it in all 4, and one of its 8 runs came back empty. Luna stays the default.
- **Transcription:** `elevenlabs/scribe-v3` against v2 on two minutes of Greek and two of English: word times the
  same (median 0 ms apart, 95% within 60 ms), more Greek words right, $0.20 an hour against $0.22. It writes
  English names in Greek letters (Λουσία). It is the default through OpenRouter.
- **Pictures:** `google/gemini-nano-banana-3`, 4 cents against 6.7 on one brief with a photo. It is the default.
- **Character voices:** `inworld/inworld-tts-2` replaces OpenAI's, which OpenRouter dropped. It takes a line's
  emotion as instructions. George picked
  `inworld/inworld-tts-2-flash` ($0.015 per 1,000 characters against $0.04) for the narrator on 24 Dec.

### Speed to compare with

- 11 minute recording, release build (Oct): open 52 ms, find 179 pauses 106 ms, edit 12 ms, seek 65 ms typical;
  export 2.6 times real time on an RTX 3060, 1.8 with jump cuts. Compare with `src-tauri/src/perf.rs` and
  `AERO_PROBE=<recording folder>`.
- 8,000 clips on the timeline: an edit takes about 70 ms, since thin clips draw as one run (PERF-3).
- The fallback preview keeps `jpeg-encoder` on two threads. libjpeg-turbo is about 2.7 times faster but adds a C
  library to every build; look again only if a slow machine needs it.

<a id="checks-qual-9"></a>
### What runs where (QUAL-9)

- `cloud-check.yml`: formatting, Linux tests, GPU set, smoke exports, clippy, front end. `ci.yml`: Windows, macOS, the
  desktop shell, Parakeet, screenshots. A documents-only pull request checks its links and stops.
- The graphics gate draws the templates a pull request changes, plus five at random when shared parts change. Run all
  by hand (Actions → Graphics gate) before a release and after a new HyperFrames version.
- Faceless renders run when faceless code changes, or by hand. Tests build with `--lib` and unoptimised.

<a id="dependency-review"></a>
### Dependency review

Every quarter (next February 2027), or sooner for a security notice, a needed feature or a measured gain. Versions live in
the lockfiles.

| Part | Where, and what goes with it |
|---|---|
| Rust, Node | `rust-toolchain.toml`, `.nvmrc`, the workflows: keep them the same |
| Front end | `front-end/package.json` and its lock |
| Rust libraries | `src-tauri/Cargo.toml` and its lock |
| Graphics | `src-tauri/graphics/runtime/package.json`, its lock and `graphics/runtime.rs`; HyperFrames is pinned at 0.8.228, with its Node, Chrome and GSAP |
| FFmpeg | `src-tauri/scripts/fetch-ffmpeg.mjs`: a pinned month-end BtbN release, never "latest" |
| Models, GPU pack | the download code and `cuda.rs`: hashes, licences, ONNX Runtime with CUDA |

Read the changelog, update one coupled group on a branch, run the tests, then the GPU, speed and preview-against-export
checks on real footage. For HyperFrames run the gate on every template; for review models the labelled cases. Check
licences again, GSAP's too.

Last round, 28 Nov: `Cargo.toml` asks for schemars' `chrono04` itself, since rmcp stopped; undici is held by an npm
override. Left with no fix released: chrono, paste, proc-macro-error, ttf-parser and zbus are unmaintained, glib 0.18 is
unsound (Linux shell only). `ort` is still a release candidate ([DEP-4](ROADMAP.md#dep-4)).

<a id="fixed-bugs"></a>
### Bug numbers (GAP)

Code comments and tests cite `GAP-001` to `GAP-051`. All are fixed, closed or replaced; GAP-032 is a decision: old
graphic folders are kept. The records: `git show 937cf4f:docs/gap.md`; the one-line list:
`git show 7cc6d76:docs/gap.md`. A new bug takes the next number, 052, and its work goes in the [Roadmap](ROADMAP.md).

## Features built since 21 Nov

Moved from the roadmap on 7 Dec. What George still has to judge is in
[Roadmap → Checks waiting on George](ROADMAP.md#checks-waiting-on-george).

**Graphics in four parts (KIT design).** Moved from the roadmap on 10 Dec; the KIT entries below
are what was built of it.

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

- <a id="kit-1"></a>**KIT-1:** The contracts of the four-part graphics design. Built 7 Dec
  (`style/parts.rs`, `graphics/motion.js`, `graphics/parts/`): colour roles in light and dark
  sets (`library` `op: use` `colorSet`, Style panel Parts → Colour set), type and surface tokens,
  grounds as files, motion packs (calm, snappy, firm) read by `motion.js`'s verbs; parts saved
  with `library` `op: part` or `style_part_save`; `design.md` up to 12k characters; 24 kinds, each
  listing up to 8 graphics; graphic manifests (layouts, verbs, signature). Built-in styles are
  App (parts app/app/calm) and Broadsheet (gone since [KIT-14](#kit-14-built)); Light and Dark are gone
  (a dark video picks the dark set). `blank` is written on the contract; the acceptance test
  `a_graphic_on_the_contract_swaps_palette_and_motion_with_no_edit` stages it under four kits.
- <a id="kit-2"></a>**KIT-2:** The matrix gate. Built 7 Dec (`graphics/gate.rs`): a graphic
  on the parts renders under light and dark × calm and snappy at 16:9 and 9:16 (and its split
  part), with checks `matrix`, `hold`, `contract` and `readingTime`; see
  [Graphics](#graphics). Its first real run found two KIT-1 bugs, fixed with it: the App type
  part's system stack named "SF Pro Display" and "Segoe UI Variable Display", which HyperFrames'
  check refuses (now `-apple-system, BlinkMacSystemFont, "Segoe UI", system-ui`), and
  `motion.js` exits ended on the clip's last frame (now one 30 fps frame before). Verbs in a
  manifest skip comments. Acceptance test: `the_matrix_passes_blank_and_names_a_raw_colour_real`.
- <a id="kit-4"></a>**KIT-4:** The templates on roles and verbs. Built 7 Dec: all 23 templates
  take colours as roles, type and surface as `--type-*`/`--surface-*` and move with
  `motion.js` (the six Web Animations templates now use GSAP through it). Shipped parts: motion
  packs calm, snappy, firm and kinetic; palettes App, Broadsheet and Slate (the last two gone since [KIT-14](#kit-14-built)); grounds plain, wash,
  dot-grid and glow. The legacy `--look-*` tokens, the `--brand-*` colours and fonts, and the
  `background`/`text`/`accent` colour variables the brand filled are gone; the gate fails a
  graphic not on the parts and `restyle` rewrites onto the roles. George's four white library
  graphics were converted (stories finish by 45% of the clip so they hold). App stills match the
  old ones within the compositor tolerance (`template_stills_real`, `KIT4_STILLS`); one graphic
  folder is gated with `a_folder_passes_the_gate_real` (`GATE_DIR`).
- <a id="snd-10"></a>**SND-10:** A sound's peak on the moment. Built 9 Dec. Each library sound's loudest point (`Sound.peak_us`) is measured once with FFmpeg (any format; the built-in set is FLAC) and kept in the sound library's `peaks.json` by id and file size, so a changed file is measured again. Placing a library sound (`library kind: sound op: use` at `atUs`/`atWord`, and the Sounds panel at the playhead) starts it that far early so the peak lands on the moment; graphic cues (SND-2) read the same value instead of decoding each time, which also fixes their peaks: the old reader took only WAV, so the FLAC built-ins were placed by their start. The synthesized whoosh on zooms and layout changes starts by its own measured peak instead of a fixed 60 ms. Music still starts where it is put.
- <a id="snd-2"></a>**SND-2:** Opt-in cues at graphic events. Built 21 Nov (`graphic_cues.rs`): `library` `kind: sound` `op: cues` places the style's `sound.cues` (role to library sound) where each graphic comes on (`in`, else `whoosh`), at moments its composition marks (`data-cues="0.4:pop"`) and where one held 2 s goes off (`out`). Each sound's loudest moment lands on the moment; at least 1.5 s apart and 6 a minute (entrances first; since HYP-3 the style's `sound.gapS` and `sound.perMinute`); its own "Graphic cues" track ducked 8 dB under speech; one undo step that replaces the last. Replaced 26 Dec by [the template's own sound](#auto-4-sounds): the roles stay as the style's swaps, the marks and the track are gone.
- <a id="ftg-2"></a>**FTG-2:** Saved selects and B-roll from own footage: reviewed batch, video-only streams, free overlay track, narration untouched, word anchors. Built 21 Nov: `propose_edit` `broll` items (`media`, `fromS` or `select` = the words of a FTG-3 notes moment, `lengthS` default 4, `atWord` or `atS`) become placements of the media's picture streams only, each on the first video track above the bottom one that is free there or a new one, checked to move nothing, in the one batch the user accepts.
- <a id="ftg-3"></a>**FTG-3:** Cache source descriptions/tags from sparse boards against fingerprints. Built 21 Nov (`source_notes.rs`): `source_search` `media` shows a board of 12 frames spread over it and any notes; `media_import` `notes` (description, tags, moments) keeps them app-wide by a fingerprint of the media's bytes (size, first and last 256 KB), so a copy anywhere is never described again; `source_search` `query` finds footage by its notes beside the transcripts.
- <a id="ftg-4"></a>**FTG-4:** Natural take ordering, missing/duplicate checks and script-guided assembly with alternatives in one proposal. Built 21 Nov (`assemble.rs`): `propose_edit` `assemble` puts imported takes together in one batch from `atS` (default the end). With `script`, each line comes from the take that says most of its words in order (60% at least; the later take when as good), trimmed to them with 0.15 s room; the batch lists the other takes that say it, the lines none says and the takes the script doesn't use. Without, the takes go whole in name order (2 before 10), and a take a later one says again is left out.
- <a id="ftg-6"></a>**FTG-6:** Stock providers using the user's key; record licences and download only on acceptance. Built 21 Nov (`stock.rs`), Pexels only (free, its licence needs no credit): the key goes in Settings → Accounts (`PEXELS_API_KEY` overrides it); `source_search` `stock` shows numbered previews and nothing is downloaded; `media_import` `stock` proposes ids as a batch only the user accepts (never autopilot), which downloads them into `media/stock/` and imports them with their licence and source, one undo step.
- <a id="lay-3"></a>**LAY-3:** Bounded auto layouts on top of `pick`. Built 21 Nov: the `paced` pick rule (off by default) holds screen 2–8 s and camera 2–5 s, carries a long rest on as a punch-in 1.5–4 s, and starts at most `shotsPerMinute` (default 3) shots in any minute, keeping the opening line first, then busy screen, then rests. One undoable step; the dry run lists the shots and `storyboard` shows them once applied.
- <a id="fx-1"></a>**FX-1:** Cached per-recording camera segmentation for background removal/blur/replacement; composite in wgpu. 21 Nov, first part (`face/matte.rs`): MediaPipe selfie segmentation (Apache-2.0, 450 KB ONNX, downloaded on first use and checked by hash) finds the person 10 times a second of a camera stream in the background (about 11 ms a matte on the CPU), smoothed over time, kept as `mattes/<asset>.<stream>.bin` (256² deflated, about 4 KB a matte) in the asset's own time. 21 Nov, second part: the style's camera `background` (`none`, `blur`, `remove`, `color` with `backgroundColor`; Style panel, Frame, "Behind the person") draws the person over a blurred room, nothing (what is behind the camera shows; its ring and shadow go) or one colour, from the matte at the camera's own time, in the wgpu shader and the CPU path alike (`gpu_cpu_camera_backdrops_within_tolerance`). Mattes start the first time a frame asks for them; an export waits for them.
- 22 Dec: a layout change within 200 ms of a cut in the video lands on it (`resolve`, `CUT_SNAP_US`), so no frame of the shot next to it flashes in the wrong layout. <a id="lay-5"></a>**LAY-5:** Graphics behind the person. Built 8 Dec: a graphic clip's effect `behindPerson` (Inspector → graphic → "Behind the person"; `effects` `behind_person`) draws it above the camera's room and under its person. The graphic goes in the pass under the captions, then `Scene::person_over` draws the camera layer again over it, sharing its texture, crop, shape, tilt and grade, cut out by the camera's FX-1 matte (backdrop mode 2), with no ring or shadow; preview and export draw it alike (`gpu_cpu_graphic_behind_the_person_within_tolerance`). Mattes start the first time it shows and an export waits for them; until they exist the graphic is drawn over the camera. Works with any layout that shows the camera, `presenter` and a short's full camera included. The graphic check skips the face check for it and flags words where the person stands (`graphic_words_behind_person`). Left: George keeping an STY-2 sample with it on the 25 Oct take.
- <a id="lay-4"></a>**LAY-4:** Presenter cut-out layout, dependent on FX-1's matte. Built 21 Nov: the `presenter` layout (built-in "Presenter"; `right`, `sizePct` 40–90 of the height, `screen`) stands the camera's person, cut out of their room by the matte, on the bottom edge in front of the screen, with no ring or shadow; a move into or out of it takes the room away gradually. Mattes start the first time it shows and an export waits for them; until they exist the camera shows whole.
- <a id="dlv-3"></a>**DLV-3:** Standalone alpha graphics, then constrained FCP7 XML/OTIO handoff. Test in the destination editor and report what was flattened. 21 Nov, first part (`export/graphics_out.rs`): `export` `file: graphics` (Export page, Graphics) writes each graphic on a shown track, as the export renders it (its slot, size and frame rate), as a QuickTime ProRes 4444 with alpha into `<name> graphics/`, named in timeline order with where it starts (`02 1m13.00s Section title.mov`). 22 Nov, second part (`export/handoff.rs`), for all three editors (George): `export` `file: editor` (Export page, For editors) writes `<name> for editors/` with the cut as `<name>.fcpxml` (FCPXML 1.9: Final Cut, Resolve) and `<name>.xml` (FCP7 XML: Premiere, Resolve), every clip on its track and time read from its own file (a recording's segment files), the graphics in `Graphics/`, and `Read me.txt` saying what is not carried over (layouts, zooms, crops, captions, sound cleanup and levels). Both files read back right in OpenTimelineIO's adapters. 14 Dec dogfood: a muted clip (not only a muted track) comes in turned off (GAP-045); each file's sound is described with its own channels and sample rate, so a mono microphone is not called stereo (GAP-046). Chapters come in as markers: FCPXML `chapter-marker`s on the storyline's gap, FCP7 XML sequence `marker`s (each where its moment plays in the edit, as in the MP4). In FCP7 XML each file states its own frame rate (29.97 as 30 with NTSC on), while clip times stay in the timeline's. In FCPXML each clip's in point (`start`) sits on its own file's frames, and places and lengths on the timeline's, so Final Cut has nothing to snap when the rates differ. Speed changes are carried, on pictures and their sound alike: FCPXML a two-point linear `timeMap` over the whole file, with the clip's `start` in its retimed time; FCP7 XML a constant Time Remap effect (`speed` in percent, a `graphdict` from the clip's in and out to the file's), with `in`, `out` and `duration` in retimed frames, as Final Cut 7, Premiere and Resolve write them. 14 Dec, a clip's hand-off: on a 9:16 short or clip each picture of another shape fills the frame, centred, as the app's export does (FCPXML `adjust-conform type="fill"`, FCP7 XML a Basic Motion `scale`); on the video a picture of another size is fitted (the editors' own default, and a Basic Motion `scale` for Premiere, which places it at 100%). The read-me says a short's own framing (which part of the screen, the stacked camera) is not carried.
- <a id="dlv-5"></a>**DLV-5:** Real 16:9→9:16 reformat preserving UI targets, cursor relationships and reading time. 22 Nov, first part (`reframe.rs`): where a screen fills a part narrower than the recording (a short, a 9:16 video), the view goes where the work is, planned once from the telemetry like a camera operator: still while clicks, the typing caret and where the pointer lands stay well inside it; an eased move (0.3 to 0.7 s) that arrives 0.6 s before a click or typing; at least 1.2 s held after each move to read. Zooms take over from it as they start. On by default (`followAction` in the short's look, Shorts → "Follow the work"). 22 Nov, second part: the whole video as a 9:16 version in one step (Export page, "9:16 version"; `export` `vertical: true`; `shorts::vertical_document`): the same edit, both pictures stacked as in a short where the video shows both, its sections kept, captions on when transcribed, as `<project> (vertical).mp4`, in the list of exports like the others. 29 Nov: the agent sees and checks it before it exports it (`storyboard`, `frame_render` and `check` with `short: "vertical"`; its findings are fixed on the video). 22 Dec: only a 9:16 or square canvas follows the work; side by side on a 16:9 video shows the middle of the screen, both sides cut equally (zooms still aim it).
- <a id="dlv-6"></a>**DLV-6:** What changed since the last video export, each change at its time in the edit now, so George checks only those spots (idea 1 of the agentnativeinc/v2 review, picked 28 Nov). Built 28 Nov (`export/changes.rs`): a finished video export keeps the edit it was made from (`exported-edit.json.gz`, the newest only; shorts, files and the 9:16 version don't replace it); the list compares it with the edit now: cuts at the moment they closed up with the words they took out, time put back, graphics and images added, removed, moved, resized or changed, layout sections, zooms, screen effects, chapters, muted noises, caption words corrected since (1 Dec: the export keeps the words its captions showed; more than 10 in one sound are one line), then whole-video settings (layout, sound, captions, style, zoom settings, preset, track levels). Export page: "Changed since the last video export", each time moves the playhead there; agent: `export_status` `changes: true`.
- <a id="snd-5"></a>**SND-5:** Neural noise removal. Built 22 Nov (`media/declick.rs`): Audio → Noise reduction → Neural (`noiseModel: neural`) runs RNNoise (`nnnoiseless`, BSD-3, model built in, about 100× real time on one core) once over each speech file where noise reduction is on, at 48 kHz and back, keeping every frame; mixed back so noise falls by the track's dB at most. Loudness and the other analyses measure the cleaned copy. Kept per model since 9 Dec (George's review): each model's own output, at 48 kHz before it is mixed back, is saved in the project's `cache/noise` (one file per recording, size and time, mouth-click and voice-chain settings, and model; not the amount). Switching models, going back to one, changing the amount or opening the project again reads it and only mixes it back. A changed recording gets a new file; nothing removes old ones but deleting the folder. About 190 kB a second a channel (a 17 min mono microphone: about 200 MB per model).
- <a id="snd-9"></a>**SND-9:** DeepFilterNet3 as the noise model. Built 8 Dec (`media/declick.rs`): `noiseModel: deepFilter` is the default (Audio → Noise reduction → Deep); `neural` (RNNoise, Light) and `spectral` (Steady) stay. libDF v0.5.6 is vendored in `src-tauri/vendor/deep_filter` (lib, transforms and tract only; MIT or Apache-2.0; the 8 MB model compiled in), since crates.io stops at 0.2.5 and a git dependency clones the whole repository; it runs on tract 0.19, so no ONNX Runtime, download or GPU (`kstring` is held at 2.0.2 for Rust 1.92). Same pipeline as SND-5: each speech file once, at 48 kHz and back, every frame kept, mixed back so noise falls by the track's dB at most. The file is cut into one piece per core (20 s at least), each started 2 s early so the joins are not heard, with a new model per piece and the STFT and look-ahead delay (1440 samples) taken back. A stereo file whose channels differ by under -30 dB (a mono mic saved as stereo) is cleaned once from its mid. On this PC (12 threads, release) a real 7-minute stereo track took 10.5 s, RNNoise 16.4 s; speech loudness stayed at -17.3 LUFS. On flite speech under white noise the output lines up with the clean speech (likeness over 0.9) a few dB quieter. Tests: `deep_filter_takes_hiss_out_keeps_speech_and_joins_its_pieces`, `a_mono_mic_saved_as_stereo_is_cleaned_once`; probe `noise_models_on_a_real_recording` (`NOISE_PROBE`, `NOISE_PROBE_OUT`) writes both for listening. MossFormer2 is not added (only if George hears DeepFilterNet3 fall short).
- <a id="snd-6"></a>**SND-6:** Speech guard for silence cuts. Built 22 Nov (`dsp/speech.rs`): with `speechGuard: true` on the silence pass, RNNoise's voice probability (every 10 ms, the noise model already built in; Silero would need a download) marks speech, held 150 ms either side, and no silence cut overlaps it, so quiet words under the level threshold stay. It never cuts by itself. Off by default: it also hears steady tones as voice, and it changed eight tests built on tone fixtures. Test: quiet flite speech under -38 dBFS is cut without it and kept with it.
- <a id="ftg-7"></a>**FTG-7:** Shot changes in imported footage. Built 22 Nov (`media/shots.rs`): FFmpeg's `scdet` (score 10, on a 256 px copy; cached per file) finds hard cuts in a video file; `source_search` `media` then says where each shot starts and its board shows one frame per shot (the longest 12 when there are more) instead of 12 evenly spread. TransNet V2 only if `scdet` misses on real footage.
- <a id="snd-7"></a>**SND-7:** Voice chain. Built 22 Nov (same cleaned copy as SND-5 and the mouth-click repair): Audio → Polish my voice (`voiceChain`) puts speech through FFmpeg's high-pass at 80 Hz, a 3:1 compressor over -20 dBFS and a de-esser; the leveller and normalization still set the level. Off by default.
- <a id="ftg-8"></a>**FTG-8:** Videos from a link. Built 22 Nov (`web_video.rs`): `media_import` `url` (`fromS`/`toS` for part) and the Media panel's link button download with yt-dlp (fetched on first use from its GitHub release and checked against its sums; updated once when a download fails) into `media/downloads/`, H.264 up to 1080p first, then import it with the licence the site states (Creative Commons links; else `unknown` with the link). YouTube needs a JS runtime: the graphics runtime's Node is passed when installed. The panel shows the download's progress and a Stop.
- <a id="res-1"></a>**RES-1:** Research a video from a link, so an agent asked to "research this" understands what it says and how it is made. Built 7 Dec (`video_research.rs`, `mcp/video_research.rs`; `video_research` behind `more`): `get` with `url` downloads it with yt-dlp (720p, into the app data folder's `research/<id>/`, never a project; the same link again reuses it) and answers with title, channel, views, date, chapters, description, shots and cuts a minute (FTG-7's `scdet`, found in `get` up to 20 minutes) and the transcript when short. The transcript is the site's own subtitles (the uploader's in the spoken language, English or Greek first, else YouTube's automatic ones in the spoken language), else Parakeet here, else Scribe through OpenRouter with `online: true` after the user agrees. `transcript` pages `[m:ss]` lines; `frames` gives a board of frames at exact times (spread, or one per shot with `shots: true`) with what is said at each; `notes` keeps the agent's findings beside it for RES-2; `list`. Checked on George's PC with a 2-minute YouTube video: 23 s for everything, captions from YouTube. Subtitle fixes (20 Dec): a video YouTube dubbed lists an `-orig` track per dub, so the spoken language's `-orig` is taken; styled json3 subtitles (word by word, an outline layer) send each event twice and pad words with zero-width spaces, both dropped (`styled_json3_says_each_word_once_without_zero_width_spaces`). `atS` takes one number or a list.
- <a id="res-4"></a>**RES-4:** Zooms and pans for research. Built 8 Dec (`media/motion.rs`, moves in `media/transitions.rs`): RES-3's pass now reads a 128×72 copy (the 64×36 one for cuts is its 2×2 mean) and measures every frame pair: up to 90 Shi–Tomasi corners on a 6 px grid, pyramidal Lucas–Kanade (3 levels, 7×7 window) forward and back (a point must come back within 0.5 px), fitted to a similarity (scale, turn, shift) with RANSAC (0.35 px; at least 12 points and half of them agreeing, so a person walking or a graphic sliding is not the camera). Tracking starts from the step before; when that fails, from the best whole-picture match on the quarter-size level (0.67–1.5× and ±20 px), with each window compared at that scale, so a fast zoom that grows the picture a third between frames is still followed. Plain cuts skip it. Steps join into moves inside a shot: a zoom step changes scale by 2.5% a second or more, a pan step moves 3% of the frame a second; same-way runs (one quiet step allowed) of 5% or more become a move with start, end, scale, shift, eased (both thirds under 0.6 of the middle's speed) and, for zooms, `toward`: where the end's view is centred in the start's picture. `research.json` keeps `moves`; `get` gives a camera line (zooms in and out with their range of size and length, pans, how many eased), `rhythm` one line per move ("Zoom in 1.80× at 0:01.4–0:01.9 (0.5 s, eased), toward 33%, 40% of the frame"). Acceptance (`smoke::research_finds_the_zoom_in_our_own_export`, in the smoke set): a 1.8× manual zoom at 30%, 35% of a textured screen, 1.5–4.5 s, exported by the app, comes back as a zoom in of 1.80× at 1.4–1.9 s, eased, toward 33%, 40% (the style draws the screen inset), and a zoom out of 1/1.80 at 4.0–4.5 s. The app's default zoom has no glide, so it reads as a cut (a punch-in). The fixtures' test pattern is flat bars, with nothing to track once zoomed. On the 3-minute travel video: 6 zooms in (drone pushes, one through an arch) and 11 pans, spot-checked in frames. About 6–9 s for 1.5–3 minutes of 720p (decoding plus tracking), so about 45 s for 20 minutes.
- <a id="res-6"></a>**RES-6:** Captions read from frames. Built 8 Dec (`media/caption_read.rs`, `video_research` `captions` with `region`, `fromS`/`toS`, up to 2 minutes). It reads no letters: the region is decoded at 10 fps (up to 960 px wide), the background is each pixel's median over the quietest 15% of frames (fewest edges), and a caption pixel differs from it by more than 90 (R+G+B). From those: the share of time a caption shows, its centre, top and bottom, line height and lines (row bands), the changes (a run of frames where 0.3% of the region turns on or off), words at once (the transcript's words said while each caption was on, its lines' words spread evenly; without a transcript, runs of letters a space apart), and colours from the fullest frames (just before a caption goes): a box when one colour takes half and the pixels fill 85% of their box, letters the biggest colour, an outline the darkest grey 40 L* below, emphasis the most colourful of 2–50%. Word by word, a few words, or a phrase at a time comes from words said per change. It reads best over a screen or a still shot. Acceptance (`smoke::research_reads_the_captions_of_our_own_export`): a three-word caption exported by the app reads as 1 line, 3 words, centred at 49%, 87%, white letters, a dark outline and the emphasis #036CD9 (the style's #0071E3 after H.264). Over gameplay (20 Dec): when most frames differ from the quiet background, or the background reading has a caption on 80% of the time with no outline or box, caption pixels are light letters (luma 190+) with a dark pixel (60 or less) within 3 px, and that dark ring; a dark outline thicker than its letters no longer reads as the letters. Test: `outlined_words_over_moving_footage_are_read_as_light_letters`. **One-word captions, 24 Dec:** each word said counts for one caption only (the one on screen, or coming on within 0.2 s), and captions that follow each other without a pause each count as a change (twice the calmest frame since the last). On the FoltynGaming short, one word at a time, it reads 1 word and 86 changes in 53 s; it found 8 changes before.
- <a id="res-7"></a>**RES-7:** Music and effects under the voice. Built 8 Dec (`media/sound_read.rs`, `video_research` `sound` with `fromS`/`toS`, up to 10 minutes). Without the split model ([RES-12](#res-12)): the sound is decoded mono at 16 kHz into 20 ms levels and read against the transcript lines (speech). The voice is the median level in speech; pauses are frames 0.4 s or more from speech; the dips between words are speech's 10th percentile, used when 8 dB or more under the voice. A bed (music or a steady sound) plays where a 1 s window's quietest frames stay above -50 dBFS; it sits under the voice by voice minus the dips (else the pauses), and ducks by the pauses minus the dips. A hit is a frame 8 dB over the median of the 0.3 s before it, above -50 dBFS, not within 0.1 s of speech starting, and over speech only when 3 dB louder than the voice; it lasts while it stays 3 dB over that median. A pure tone (no dips) gives no ducking figure. Acceptance (`smoke::research_reads_the_bed_and_a_hit_under_our_own_export`): a faceless export with a 330 Hz bed under the 440 Hz voice and a punch placed at 2.8 s in the pause reads the bed 18.3 dB under the voice (the tones' gap is 18.3 dB), playing through the pause, and one hit at 2.82 s. 14 Dec: where the music changes. Inside a stretch of bed, each half second's quiet floor (10th percentile of its frames 0.4 s or more from speech) is compared, the 3 s after against the 3 s before (each side needs a second measured); a move of 6 dB or more is a change (a new song, a drop, a build), the biggest of each run kept, changes 4 s apart at least. Read away from speech only, so a duck is no change. **With the split (27 Dec):** the split model also gives the music alone, and the bed is measured on it: its median level under speech against the voice gives how far under the voice it sits, its pauses against that the ducking, and level changes are read on it (away from speech, as before). A new song is found even when it is as loud as the old one: on each side of every half second, 6 s of the music's onsets (positive change of 24 band levels, 60 Hz to 16 kHz, every 10 ms) give the beat's length (the autocorrelation peak between 0.3 and 1 s, at 0.25 of its energy or more), and 3 s of half-second spectrum shapes give its sound; a new song has a beat 5% or more apart (not as a half, third, two thirds or double) or a shape 13 dB apart on average, for 1.5 s in a row with the music at -50 dBFS or more on both sides, and the run's clearest moment is kept. `sound` marks each change `a new song`, `as loud` under 3 dB. Tried on Kevin MacLeod and NCS songs: 12 of 20 joins of two songs at the same loudness found, none inside three whole songs; split by the real model from under a talk, a join at 40 s was found at 41 s (`a_new_song_as_loud_as_the_old_one_is_found_by_its_beat`, `the_split_music_gives_the_bed_and_its_new_songs`). `sound` lists them (`The music changes at 1:02 (-10 dB), ...`). Test: `the_music_changing_is_found_and_a_duck_is_not`. Hits against the picture (20 Dec): a hit within 150 ms of a cut, a zoom or pan starting or a graphic coming on is taken as the edit's sound effect; `sound` marks each and counts them, and `recipe` sets `choices.sounds.perMinute` from those only (a game's shots and bounces were counted before).
- <a id="res-2"></a>**RES-2:** Edit like a researched video. Built 8 Dec (`video_research` `recipe` with `id`, `region` for captions). It gathers one video's measures and drafts a preset patch and a caption look, each line naming the measure it came from; nothing is saved. Pace: words a minute over the transcript's span picks silence cuts (190 or more `tight`, 155 or more `balanced`, else `gentle`; a guess). Shots: cuts a minute and the median shot (no setting holds them; a rule line says to switch layouts or cut to b-roll that often). Zooms: zoom-ins a minute and their median scale give `choices.zooms` (`clickScale` 1.1 to 2.5, a hold of half the gap between zooms, 1.5 to 5 s). Captions (RES-6 over the first 2 minutes with speech): position and offset from where they sit, font size as line height / 1.25, words at once and lines; the look (`pop` at 1.6 words a change or fewer, else `static`; `karaoke` with no words to time against), letters, outline, emphasis and box colours. Sound (RES-7 over the whole video): a bed half the time or more turns `choices.music` on with `musicUnderSpeechDb` its measured gap (6 to 30 dB); `choices.sounds.perMinute` the hits. Portrait video sets 9:16. Graphics (14 Dec, `media/graphics_read.rs`): frames at 4 a second, 96 px wide and grey; within a shot, a graphic is 0.4% to 50% of the frame off the shot's median frame and still, for 0.75 to 30 s (gaps up to 0.5 s joined); it gives graphics a minute and their median time on screen, a rule line and `choices.graphics.perMinute` (`apply` at 0.3 a minute or more). An estimate, and the line says so: a graphic on screen most of its shot becomes the median, and a speaker who moves and holds still can count. Several videos (14 Dec): `ids` takes the median of each measure (cuts, zooms, bed and hits a minute over every video; shot length, zoom scale and caption numbers over those that have them; caption colours from the first); each line ends with how many videos it came from and each one's value, "they differ a lot" when the largest is over 1.5 times the smallest, and where a choice (pace preset, shape, caption way) splits. One video reads as before. The draft's `rules` start "Edited like <title>". Test: `a_recipe_drafts_a_preset_and_caption_look_that_save` merges both drafts over the tutorial preset and the default style and they parse and validate; `a_recipe_of_several_videos_takes_medians_and_says_where_they_differ`; `boxes_over_shots_are_counted_and_timed` (two lavfi shots, three boxes for 3, 1.5 and 3 s and a moving testsrc2 inset: three found, each edge within 0.5 s).
- <a id="kit-9"></a>**KIT-9:** The look check. Built 8 Dec (`mcp/look_check.rs`, `library` `kind: style` `op: look`, `references` for named styles; the rules' "The look check" section asks it before every video's first pass, automatic runs included, once a run). Styles: the project's first, then the user's own newest, then built-ins, three at most. A row a style on one `labelled_board`, 400 px tiles four across: the frame at a moment with no graphic (a third in if free) drawn in that style with captions on (`frames::trying_look` swaps the style and colour set in the frames document, as `trying` swaps a graphic version), its 9:16 version for a wide video, and one graphic light and dark. The graphic is the first template the style's kinds name, else `key-point`, made in a temporary folder with the longest text slot filled by the video's first sentence (up to 12 words), dressed per colour set and rendered as stills in parallel; with no renderer the tiles stay grey and the text says why. The frames don't differ by colour set (it only changes graphics), so light and dark are shown on the graphic. The text names the preset (its summary's first line), the styles by number with the saved one marked, and the colour set. Test: `smoke::smoke_look_check_board` on the smoke recording: 13 s for App and Broadsheet, the graphic's light tile at 250 mean brightness against 26 for dark, the project's revision unchanged. The Style panel's grid button by the style's name calls `style_look_check` (`commands::style::style_look_check_impl`) and shows the board, its text as the tooltip. Beside it (14 Dec) a play button plays the style's chapter title and card coming in (UI-17's `style_play`, in the project's colour set) above the sketch, for the user to see the motion; `MovingPicture` is shared with the Styles page. The agent still gets stills only.
- <a id="kit-8"></a>**KIT-8:** Intake into parts. Built 8 Dec (`style/intake.rs`, `library` `kind: style` `op: kit` with one folder in `references`). Graphics are each sub-folder with an `index.html` (its html, css and js read) and each loose `.html`, 40 at most. Colours are the gate's `hard_coded` values (hex and rgb, alpha dropped) counted by how many graphics use each, made into swatches weighted that way, with `measure::guess_roles` naming the likely roles. Fonts are the first family of each `font-family`, by graphics using it. Motion is every `duration:` (seconds; `ms` or a number above 20 is milliseconds) and quoted `ease:`, with the median duration's nearest motion pack (by duration ratio). Each graphic gets the gate's static checks: brand colours, the contract, fixed text and the portrait block are what converting does; any other failure (the network, a 3D fault) is listed as a blocker with its reason. The answer ends with the steps: show the parts and save them with `op: part` on the user's yes, convert each graphic with `graphic_write_file` (what can't convert becomes a `signature` mark), `graphic_check`, `library_save`; never bundled. Test: `a_folder_of_ten_graphics_comes_in_as_parts_each_passing_or_listed_with_its_reason` (ten cards, one loading a web font: #FEE715 read as the accent, Space Grotesk, 0.35 s and back.out, nine convert and g3 is listed with the network reason). From references (14 Dec, `mcp/video_research.rs` `kit_intake`): `references` that are all `video_research` ids take RES-2's measures instead. Colours are `measure::swatches` over frames at the middle of the graphics `graphics_read` finds (12 frames over all videos, at least 2 each; spread over the shots in a video with none), with `guess_roles`. Motion is the median length of the measured zooms, pans (RES-4) and dissolves, with how many ease, and its nearest motion pack; graphics' own entrances are not measured and the line says so, as it says how many graphics were found and their median time on screen. Fonts are not measured: the answer says to read them on `frames` or ask. No moves names no pack. The answer ends like the folder's: show the parts, save them with `op: part` on the user's yes. Test: `a_researched_video_comes_in_as_parts_from_its_measures` (a cream FFmpeg video with a red card for 2.5 s and two saved 0.4 s eased zooms: cream read as the ground, red as the accent, one graphic, 0.40 s and its pack; with no moves, no pack).
- <a id="qual-8"></a>**QUAL-8:** First-run self-test. Built 8 Dec (`self_test.rs`, `status` `selfTest: true`; the installed skill asks it once on a computer that has not edited). FFmpeg makes a 4 s `.aero` (a 640×360 `testsrc2` screen and a 220 Hz mic) in `<temp>/aeroedits-self-test` (cleared each run, kept to look at); it opens as a project in an `AppState` of its own (the user's open project is untouched), gets a five-word transcript with captions on and, when the renderer is installed, a `key-point` graphic from 0:02, and exports through `render_cli` at 640×360 with 4 stills and a contact sheet. The answer is the sheet and lines: FFmpeg's path, the GPU adapter (or that the CPU path draws), the renderer, the export's length (refused when off by more than 0.5 s). Test `self_test::tests::the_self_test_exports_four_seconds_and_a_sheet` (25 s on George's PC: caption in frames 1–2, the graphic in 3–4).
- <a id="fcl-12"></a>**FCL-12:** Free local draft voice. Built 8 Dec (`faceless/kokoro.rs`): faceless `voice` with `draft` (MCP; the Voice view's "Free draft") reads the reviewed script with Kokoro 82M (Apache-2.0, the quantized ONNX, 92 MB) in the `am_michael` voice (a cast's other speakers in eight more, [GEN-2](#gen-2-built)) through ONNX Runtime on the CPU (`parakeet` feature), then paces, joins and places it like the paid take and transcribes it with Parakeet on this computer in English, whatever the saved transcription settings (its model downloads once if missing; a model folder downloads one call at a time (`models::hold_dir`), so a retry while the first call still downloads waits and finds the files: `transcript::parakeet::tests::a_second_download_of_the_same_folder_waits_for_the_first`, from the 14 Dec cast dogfood); no key, $0, no spend record. A draft is for timing and visuals (14 Dec): `acceptVoice` refuses it, heard names and numbers don't hold its stage (only its length does), and the upload's release check refuses a video it narrates. The length is measured before the transcription, so a take outside the format is said even when that fails. Tests: `commands::faceless::tests::a_draft_is_timed_locally_and_a_long_take_is_reported`, `a_draft_is_not_accepted_and_its_issues_hold_nothing`, `faceless::release::tests::a_draft_narration_does_not_go_out`. Files download on first use into `models/kokoro-82m` (model, nine voices of 0.5 MB, misaki's US gold and silver pronunciation lists, Apache-2.0; about 98 MB), each checked by SHA-256 at a pinned revision. Text to phonemes: numbers, money, percentages, years and ordinals in words; misaki's lists (gold over silver, the default reading where a word has several); -'s, -s, -es, -ies, -ed and -ing built from the stem; unlisted acronyms spelled; joined words ("OpenRouter") by part; other unknown words pieced from the fewest known words; "the" and "a" as said. Runs of at most 510 phonemes, cut at sentence ends first. The narration records `kokoro-82m` as its model, so voicing again without `draft` re-voices every scene with the channel's voice. Measured here (release, Ryzen CPU): 13.6 s of speech in 15.6 s (a little slower than real time), loading 30 s on first use with the download; Parakeet heard the probe text word for word. Probe: `kokoro_probe`. 14 Dec dogfood (apple-halo-robot fixture, draft voice to MP4): voice refused "the review is not of this script" while status said review done, because the review's script hash came from re-saving the script, which changes when the app adds a field; it is now the hash of the saved file (`script::script_hash`), and the two causes have their own messages. Left: George says whether it is good enough for drafts only or more.
- <a id="fcl-11"></a>**FCL-11:** Depth camera on stills. Built 8 Dec (`graphics/depth.rs`). A picture brought into a graphic that declares `depth` (the `picture` template) gets `<name>.depth.png` beside it from Depth Anything V2 Small (Apache-2.0, quantized ONNX, 27 MB, downloaded on first use through `models.rs`, which Kokoro shares; short side 518 on a 14 px grid; near white, stretched between the 1st and 99th percentile), made before the command takes its locks; no model in the build (`parakeet` feature) or a failure leaves `depth` "" and the picture flat. The template draws the picture with WebGL on `hf-seek`: each pixel looks up where an even push over the clip sees it, near pixels scaled more than far ones and drifting a little against them (six fixed-point steps on the depth); `push` 0–2 (0 flat); no WebGL keeps the plain picture. The gate leaves `depth` out of its text check. `depth_probe` and `depth_camera_real` (ignored) check the model and the moving render.
- <a id="fcl-16"></a>**FCL-16:** Picture licences and recreation labels. Built 9 Dec (`graphics/pictures.rs`, `commands::graphics::project_graphic_picture_web_impl`). `library kind: image op: use` with a web `file` and its `page` fetches the page and reads the licence there: a Commons file page's machine-readable licence (`licensetpl_short`, the author from `licensetpl_attr` or the Author cell), else a `rel="license"` link to creativecommons.org (author from `cc:attributionName`). The picture's file name must be on the page, so a search result is refused. Only public domain, CC0 and CC BY come in; share-alike, non-commercial, no-derivatives, other links and no licence are refused, and so is CC BY with nobody named. The picture is recorded as `origin: web` with its licence, page and credit ("Picture: <author>, CC BY 4.0, <page>"). A `file` with `source: ""` (the user's own, or one the agent made) has no web origin and asks for no credit; `use` says so (14 Dec dogfood: it was told `check` would ask, `mcp::library::tests::a_picture_with_no_web_origin_asks_no_credit`). The check asks for each credit in the description, and an upload adds the missing ones at the end of the description it sends (every graphic folder's credits, once each). `draw` takes `mark` (recreation or illustration): the prompt allows the real subject but says it is labelled and never passed off as a photograph, and the picture part shows the label in the picture's top left corner (`mark` variable; any other picture clears it). Verified: unit tests for the licence reading, the credits and the upload's description; a real render (`a_recreation_is_labelled_in_its_frame_real`, ignored, needs the runtime) where only the label differs; the graphics gate passes the picture template.
- <a id="fcl-15"></a>**FCL-15:** Story shape checks. Built 9 Dec (`faceless::script::shape_notes`, notes only). A scene's `chapter` (title) starts a chapter, with `chapterSeconds` its planned length; the first chapter runs from the first scene. Each chapter after the first needs a sentence ending in "?" within its first 10 s; each chapter over its word budget by more than 25% is noted (budget: `chapterSeconds` at the script's pace, 2.43 words a second times the voice speed, about 175 a minute at 1.2x rather than the roadmap's 140, so it matches the length check; else the target length split evenly). A long video needs a re-hook within 20 s of 2:00 and of its middle (when that is 40 s past 2:00): a question or a sentence opening with a turn word (but, yet, however, except, instead, until, still, unless). Whether the next chapter answers the question is the agent's, in the long method.
- <a id="fcl-13"></a>**FCL-13:** Hook and payoff check. Built 8 Dec. The attention review (both faceless methods) reports `payoff`: the question the opening sets up and the line answering it; none, or another question answered, is a blocker whose claim is the ending's last sentence (so fixing the ending clears it). The script check adds a note when the ending's last two sentences share no meaning word (4+ letters, not common, cut to 5-letter stems) with the opening question: the spine, else the first scene's first question (`faceless::script::payoff_note`).
- <a id="ui-13"></a>**UI-13:** The shared panel kit, `components/ui/panel.tsx`: `Panel` (top bar, a body that scrolls, bottom bar), `TopBar`, `SettingsPopover` (the settings not used every time), `Help` (an (i) whose tooltip holds what was a paragraph), `Summary` (the amber line), `BottomBar`, `EmptyState` (one line, at most one button), `Fold`, `SliderField` (a slider with its number in a field), `List`/`Row`/`RowTime`, `CardGrid`/`Card`. Lists share `useListKeys` (`useListKeysFor` over items): up and down move and seek, Home and End, Space selects, Enter plays, Delete removes, `extra` for a panel's own keys. On it: Mouth noises (sound and Find on top, sensitivity and room in the popover, Delete mutes or unmutes, Mute N in the bottom bar), Chapters (Chapters and Markers as tabs, inline titles, Copy for YouTube at the bottom), Joins (K keeps, F fixes), Search (down arrow from the field into the hits), Agent, Shorts and Clips (Space chooses for export, F2 renames, Export in the bottom bar). Inspector, Audio, Captions, Look, the take and faceless pages moved their help paragraphs into `Help` (`InspectorSection` takes `help`). The export dialogs keep their lines: they are status, not help. The preview mock answers `detect_mouth_noises`. Since 14 Dec `npm run screenshots` also shows Settings' General, Accounts, AI agents and Shortcuts pages, the Inspector's Audio and Captions pages and the Shorts workspace, at phone and desktop width (78 shots). Found and fixed there: the status bar counted clips as shorts (it now says "1 short · 2 clips"); in a narrow panel a `Segmented` row (Canvas 16:9/9:16/4:3/1:1) and the Inspector's page tabs ran past the panel's edge (a `Segmented` row now wraps onto a second row with its words whole; the page tabs shrink); the caption positions take two rows when four don't fit. The mock project also has a Key point graphic on a Graphics track and a "Camera big" layout section, so the timeline's right-click menus on a clip, a range, a graphic, a caption and a layout section are all shot (a menu that does not open fails the run).
- <a id="ui-14"></a>**UI-14:** Menus show their names. Built 8 Dec. `Menu` never cuts a label (it wraps); a hint longer than 12 characters (`isShortcut`) goes on its own smaller line under it, shortcuts stay on the right; a heading can carry a `detail` line. The Preset menu: the current preset as a header with its description, Run, the presets with a few words each (`fewWords`: up to the first stop or comma, six words), New shorts and New clips as two rows, the save group, then What it does, Method and rules, rename and remove, the folder last.
- <a id="agt-6"></a>**AGT-6:** Agent activity. Built 23 Dec. `mcp/activity.rs` is the one map from a tool (and its `op`, graphic, moment) to a plain sentence; `every_tool_has_a_sentence` fails for a tool without one, and an unknown one reads "Using <tool>". `call_tool` puts it on the running call (`Working`: `label`, `startedAtMs`, `newsAtMs`, `mayBeQuiet`) and on the finished one (`Activity`: `label`, `endedAtMs`, `stopped`), which is listed before the windows are told. `lib/agentActivity.ts` turns that into the one sentence and clock of the card at the top of the Agent panel and the pill in the top bar (`components/agent/AgentActivity.tsx`). A call with no progress for 5 minutes shows as maybe stuck, with Stop beside it; `export`, `export_status` and `graphic_render` never do. Under a minute between calls reads "Thinking about the next step", then "Waiting for you"; a failed last step nothing follows for 30 s reads "The agent stopped: <error>" (a call the user stopped does not); after 10 minutes nothing is said. The plan's `- [ ]` and `- [x]` lines (`project_plan_steps`) are a checklist with "n of m done", read again after each call. After `graphic_write_file` or `graphic_set` the app sends `aeroedits-agent-graphic`; `GraphicUpdated` waits for the new render, then shows "Updated: <name>" over the preview for 2 s if the playhead is inside one of its clips. The playhead does not move.
- <a id="ui-15"></a>**UI-15:** Settings window with a Presets page. Built 12 Dec. `SettingsWindow` (`components/settings`) has a side list (General, Accounts, AI agents, Presets, Shortcuts; a row of tabs at phone width); the old Accounts, AI agents and Keyboard shortcuts dialogs are its pages, and File's entries, the Agent panel, the Export list's Accounts link and the Preset menu's "All presets…" open it on their page (`settingsWindowStore`). General holds Advanced settings. Presets lists every preset by kind (whole videos, shorts and clips, the user's own; `lib/presetList.ts`) with its description, "Built in" or its version, and when it was last saved; search by name or description; New preset (a name and a preset to copy, then its method and rules open). A row opens the preset's edit page (UI-16). Under the list, "What the agent can do": every tool in plain-word groups from the `agent_tools` command (`mcp/tool_groups.rs`, each tool once, the first sentence of its description, online ones marked), with "Show tool names". Styles join the window with UI-17.
- <a id="ui-16"></a>**UI-16:** Preset edit page. Built 12 Dec. `PresetEditPage` (`components/settings`) replaces the Method and rules dialog: a row of the Presets page, New preset and the Preset menu's "Method and rules…" open it (`settingsWindowStore.openPreset`). It shows the name, "This video" when the project follows it, its version and last save (a built-in: the AeroEdits version it ships with), "When to use it" (the description the agent picks by), then the method and the user's rules, read or edited. Read draws the Markdown (`lib/presetText.ts`: headings, lists, paragraphs, the steps-only and automatic-only parts) with other presets' names (whole words, as written) and app passes (an inline-code tool name from `agent_tools`) as chips. A user's preset saves as its next version and can be deleted (projects following it follow Tutorial). A built-in is never written over (`preset::store::save_in` refuses it): Save makes a new preset, which the video follows when it followed the built-in. Take back returns to the shipped (or last saved) text. Escape or All presets with unsaved changes asks first. What it saves is what `preset` gives the agent next (`mcp::skill` test `a_saved_method_is_the_agents_next_guide`).
- <a id="ui-17"></a>**UI-17:** Styles page in Settings. Built 13 Dec. `StylesPage` (`components/settings`): every style as a card with the Style panel's sketch of its look (`StyleSample`: frame, screen, camera, a graphic card and a caption in the style's palette and fonts), its name, a line of description (the first prose sentence of its `design.md`, else its palette's; `lib/styleList.ts`) and what it holds ("2 graphic kinds · 2 sounds · captions pop"); the user's own first, the built-ins below "to start from"; search by name or description; "Copy from a video" opens the style-from-references request (STY-3). A card opens the style's page (`settingsWindowStore.style`): a big sketch, its description and design, and its parts on the right (colours and type, captions, graphic kinds, motion, sounds), with Use for this video, Make a copy (a new style with its files and `design.md`, never a rename) and Remove (asks once more). The Style panel's gallery button opens the page. Import and Export (13 Dec, `style/transfer.rs`): a user's style goes out as one `<name>.aerostyle` file (gzipped JSON, files in base64) holding its `style.json`, `design.md`, logo, references under 20 MB (a bigger clip is left out and said so) and the user's parts it joins (palette, type and surface with its font files, motion pack with its verbs, ground). Import adds the style under its name or `<name> 2`; a carried part already here and the same is used, a different one of the same name is added as `<name> 2` and the style joins that. Graphics of its kinds and sounds of its cues are named, not carried: the import lists those this computer lacks. A built-in is not exported (every AeroEdits has it). Checked by `an_exported_style_imports_as_the_same_style` (the same `style.json` but its name, so the same card) and `a_missing_part_is_added_with_its_files_and_verbs`. Each style drawn (13 Dec, `style_stills`, `commands::graphics::style_stills_impl`): its caption as the export draws it (all words said, the second in its emphasis), on a 1280×720 grey frame standing in for footage and cut to the 640×360 around it so the words read; and, with the renderer, the `title` template as a chapter title and the `key-point` card (no template is a lower third), rendered at 16:9 in the style and the open project's colour set (Light with none) at 60% in, 640 px JPEGs kept in `<renderer>/cards/<hash>-style.jpg` by render hash, so a changed style or colour set draws again. A card shows its chapter title in place of the sketch, the style's page its chapter title, card and caption; styles are drawn one at a time, and the sketch stays until then or without the renderer (whose absence the page says). Checked by `a_style_is_shown_by_its_caption_and_graphics_drawn_once` (about 6 s for two styles on the cloud VM, cached again under 0.1 s). A play button on each part (13 Dec, `style_play`, `commands::graphics::style_play_impl`): Captions plays the sample caption said word by word as the export draws it (`word_states`, a word each 0.4 s, frames 0.1 s apart, drawn on demand in well under a second); Graphics and Motion play the chapter title and card coming in (their first second, 11 frames 0.1 s apart, rendered once and kept as `<hash>-play-<n>.jpg`; hidden without the renderer); the frames play in place of the stills, then the stills come back. Sounds plays each cue's library sound in turn (`sound_library_preview`). Colours and type has none: nothing in it moves. Checked by `a_style_plays_its_caption_word_by_word`.
- <a id="ui-18"></a>**UI-18:** Right-click menu on the timeline. Built 10 Dec. `ContextMenu` (`components/ui`) opens at a point, kept inside the window (it flips up or shifts left), and closes on Escape, an outside click, a scroll or leaving the window; its keys never reach the editor's shortcuts. The timeline opens it on right-click, and on Shift+F10 or the menu key for the focused zoom or clip, else the selected clip, the range or the playhead. On a range: Clear range, Cut out (and close the gap when Magnetic), Keep only this. On a clip (selected with its partners first): Split at playhead, Duplicate after it, Delete, Ripple delete, Speed (0.5× to 4×), and Mute or Unmute (12 Dec: the sound clips among them, `setSound` `muted`; a muted clip keeps its gain, is silent in preview and export, shows a struck speaker and a faded waveform, is not captioned unless its sound is the chosen caption track, and the Inspector's Sound part has the same switch). On a zoom: Delete, or Accept and Dismiss on a suggestion. On empty track: Add or remove a marker there. Each entry shows its shortcut and calls the command its key or button calls. 13 Dec: on a range, Play range (`playback_play_range`: the engine seeks, plays and pauses itself at the end; a pause or seek forgets the stop; in a short's view the short takes the engine first) and Make a short from it (the video only: a short on the clock of the recording or file playing at the range's start, up to where it last plays before the end, saved with `project_shorts_set` as New short does). On a caption (selected first): Edit the text, Split at playhead, Join to the one before, Emphasis on the word at playhead, Hide, as the caption track's buttons. On a layout section (selected first): Edit in the inspector, Play it, Go to its start, Remove (`project_layouts_change` `remove`). On a graphic clip, above the clip entries: New version of the graphic (`project_graphic_version_new`, used at once). 14 Dec: Copy and Paste. Copy (a clip's menu, Ctrl+C with clips selected and no text selected) remembers the clips with their partners; Paste (Ctrl+V at the playhead, or Paste here on an empty track) is `duplicate` with `atUs`: a copy of them, speed, sound and look included, from that time, as one undo step; on a magnetic timeline a clip under that time is split and the rest moves along, else the copy covers what is there. Copied clips no longer on the timeline are left out.
- <a id="ui-9"></a>**UI-9:** Sounds, Music and Images are pages of Media (Media, Graphics, Sounds, Music, Images); their dock panels are gone. A saved layout is read without them (`withoutGone` strips them from dockview's JSON; a group left empty falls back to the default). In a panel under 420 px the page switch shows icons for the pages not selected (`Tabs` `iconsWhenNarrow` in an `@container`).
- <a id="ui-10"></a>**UI-10:** Jump cuts with less clicking. A top bar: the pass (Silence, Gaps), the settings popover (the help and every Advanced setting, measured cutoffs, preset marks; `Popover` in the UI kit) and Find; the amount under it; sources as one compact row only with two or more sounds, folded after Find into a one-line summary that opens them again; the noises and Transcript signposts as one line. Changing the amount finds again. Rows are 32 px (time, length, play); the list is a listbox: up and down move and seek, Space selects, Enter plays, Shift-click selects a range; a row click gives the list focus back from the dock. The bottom bar: select all, "n of m · s shorter", Apply. The preview mock answers `detect_silence` with four pauses.
- <a id="ui-11"></a>**UI-11:** Zoom with less clicking. A top bar: Add (on the selection when there is one), Reload, the automatic zoom amount (a list of the six amounts plus a custom one) and the settings popover (help, the other sliders, follow and camera, reset, preset marks, auto-zoom notes). One list in time order: zooms and suggestions (amber, italic, accept and dismiss on the row), Accept all and Dismiss all in its header. The selected zoom's amount (1.25× to 3×) and follow sit in a fixed row under the list. Keys: up and down move and seek, A accepts, D dismisses, Delete removes, 1–6 pick the amount. The preview mock has two zooms and two suggestions.
- <a id="ui-12"></a>**UI-12:** The Graphics page as cards. Templates and library graphics share one grid (All, Built-in, Mine), as many a line as fit (88 px at least: three at the default dock width); the project's graphics below are cards too, with their thumbnails. A card is `graphic_card` (`commands::graphics::graphic_card_impl`): the template or library graphic made in a temporary folder, dressed in the project's style, colour set and shape, and named by its render hash; four stills from one renderer run (`render::stills`): its fullest moment (60% in) and its entrance at 0.1, 0.25 and 0.45 s, 360 px JPEGs cached in `<renderer>/cards/<hash>-<n>.jpg`. The page first takes every card already drawn in one call (`graphic_cards_drawn`; where the look changed, the last one drawn, marked `stale`), then draws only the missing ones on screen, three at a time. Cards follow the style, colour set and shape, not the project's revision, so an edit redraws nothing; with no renderer the cards stay placeholders. A search box and tag chips filter both kinds: built-in templates carry tags in code (`Template::tags`), the user's in the library (`library_tag`, `library_save` `tags`, or on the card), and agents search the same words with `graphics` `query`. Hover plays the entrance (350 ms a frame); click selects; + adds at the playhead; a library card keeps its Template or As is badge, version and check sheet (shown under the grid). Test: `a_template_card_is_drawn_once_then_cached`. The preview mock has five templates, two with real cards.
- <a id="kit-3"></a>**KIT-3:** Options for a graphic. Built 8 Dec. A graphic can take a palette and a motion pack of its own over its style's (`graphic.json` `colours`, `motion`; `graphic_set` `colours`/`motion`, "" takes one back); a render swaps that part of the kit, so nothing is rebuilt. `graphic_add` `options: 2..4` (one graphic) adds it and makes the rest as versions (GFX-4) in the same undo step: option 2 the palette most like the style's, option 3 (the unusual one) the palette least like it (ground, ink and both accents compared in the video's colour set) with the motion pack least like the style's (speed, travel, entry), option 4 the style's palette with another pack. `frame_render` `graphic` `options: true` draws every graphic of the family at 60% into where it plays, numbered on one board (two 640 px tiles across for 16:9, three 360 px for 9:16). The pick is `graphic_set` `use: true`; the rest stay as versions. Another graphic for the moment is a version the agent writes. Checked by `options_are_versions_with_their_own_parts_shown_on_one_board`: a 1316 px board, readable; three options rendered and drawn in about 75 s on this PC, most of it the three HyperFrames renders.
- <a id="sty-3-built"></a>**STY-3:** What George liked in the reference videos, drawn our own way. Built 23 Dec. The list and what became of each is in [Style references](style-references.md#what-to-take-from-them). 24 Dec: the big Tall card and the screen beside it end at the same height (`arrange::level`: the screen loses at most a tenth of its width), and it no longer hides for the pointer.
  - **Graphics:** `levels`, `labelled-picture`, `video-map`, `this-or-that`, `pad-buttons`, `proof-around`, `profile-card`, `table`, `crossed-out`, `share-grid`, `in-and-out`, `video-page`; `myth-card` has a `look` `strip` that stays on top of the game. The tutorial preset now has kinds of its own (`scenes::explains`); the story and gaming presets take the ones that fit.
  - **Solid look** (`graphics/depth.css`): blocks, thick cards, lit tiles and a lit ground in ordinary CSS, in the palette's colours. `brand::stage` puts it before the graphic's own styles when it uses an `aero-` depth class.
  - **A window for the video** (`graphics/window.rs`): a graphic whose root has `data-window="x y size"` (`data-window-tall` for portrait) gets the whole picture, captions too, shrunk into it. The page and the picture move by the same numbers (`progress`).
  - **Effects:** `marker` sweeps over words on the screen and follows zooms; `verdict` turns the picture and the caption's words green or red; `fail_face` shows the face alone in black and white, closing in to 1.15 times; `clear_in` opens blurred, refused in a gaming video or a portrait one.
  - **Key lines** (a style's `captions.softShade`): where the camera fills the frame, the picture behind the words is softly blurred and darkened, and words and shade stay off the face (`captions::off_the_face`), one place per caption.
- <a id="kit-15-built"></a>**KIT-15:** Look and genre apart. Built 23 Dec. The scene types (`kinds`) and the `playbook` ([KIT-13](#kit-13)) are the preset's (`preset/scenes.rs`): GTA 6 lists seven kinds for its myths, both faceless presets the twelve for a told story. A style is only the look, plus at most four `ownGraphics` (`{kind, graphic}`), each used in place of the preset's graphic for that kind. `graphic_add` `kind` reads the project's preset, takes the style's own graphic first, then the kind's first in an allowed placement. `library` `kind: preset` `op: show` lists the kinds and the playbook's rhythm; copying a style (KIT-10, step 7) saves the look to a style and the jobs to a preset. Shorts-only kinds in a style are gone: a kind's `shorts` says where it shows. A preset's page in Settings shows its graphics and what calls for each, and edits them (`GraphicKindsEditor`). Every built-in graphic names one job no other does (`Template::job`), found by search; saving a graphic to the library whose "use when" is another's job stops and names it, to update that one or keep both. The gate also draws each graphic in every built-in style that has its own palette, light at 16:9 and dark at 9:16, read from `style::builtin()`, so a new built-in style is covered with no list to keep. Tests: `a_genre_keeps_its_graphics_in_any_style` (GTA 6 in all four built-in styles and a new one), `every_template_does_a_job_no_other_does`.
- <a id="kit-13"></a>**KIT-13:** (Since [KIT-15](#kit-15-built) all of this is the preset's, not the style's.) Scene playbook: graphics copied by their reason. Tools built 9 Dec. A style's `kinds` are scene types: `name`, `job` (what it does for the viewer), `trigger` (what in the words calls for it; it replaced `when`), `timing` (against the speech, how long), `look` (a line), up to 3 timestamped `examples` from the reference, and the saved `graphics` under it. A style also has a `playbook`: `from` (the `video_research` id), `lengthS`, `timeline` (every graphic stretch of the reference: `startS`, `endS`, `kind`, `full`), `rhythm` (where they cluster, in words), `devices` (running devices) and `never`. Each stretch must name one of the style's kinds. `library` style `op: show` lists the scene types reason first, then the playbook: graphics a minute, full-screen share, the longest stretch with none and each type a minute, all computed from the timeline, plus the RES-8 shot-type mix read from the research. KIT-10's step 4 now reads every stretch for job, trigger, timing, rhythm, devices and what it never does; step 7 saves `kinds` and `playbook`. When editing (skill and tutorial method), the agent marks where each trigger fires in the transcript before picking, and gives every planned graphic its `kind`, also beside a `template` or `library` item (it then only names the scene type; it used to be refused). `graphic_add` `plan: true` ends with the comparison of plans: graphics a minute and the longest gap, the reference's against this plan, and per scene type the count expected at the reference's rate over this video's length against the count planned ("none planned: a trigger missed?", "more than the reference: forced?", "fewer...", "as the reference"), plus the graphics with no scene type. The full-screen share is the reference's only (a planned graphic does not say whether it fills the frame). First run 9 Dec: the Ben AI guide (research `tHhlKXpJEHE`, 15:52) read from frames every 8 s into 8 scene types and 65 graphic stretches (4.1 a minute, 43% full screen, at most 32 s with none; shots 65% screen, 25% diagram), saved as the style "Ben AI guide KIT-13 test"; then George's 8 Dec airdrops video (11:15) planned against it: 26 graphics, 2.3 a minute; the comparison flagged fewer screen highlights, diagrams and source pills and more number pins than the reference. Its transcript is YouTube's Bengali dub (no English subtitles, no Parakeet in the dev build). George kept all 26 (9 Dec): accepted. Seen: the bundled templates fill the frame, so the reference's camera card on the right is lost; a count-up given a range ("3-4") or a date draws broken digits.
- <a id="ui-22-built"></a>**UI-22:** Graphics thumbnails at once. Built 23 Dec. The app ships four pictures of every built-in graphic in both shapes (`front-end/public/graphic-cards`, about 11 KB each): the gaming ones in the GTA 6 style, the rest in App. A card shows them until it is drawn in the project's look, also with no renderer installed. After changing or adding a template, delete its pictures and run `AEROEDITS_GRAPHICS_RUNTIME=<dir> cargo test --lib draw_shipped_card_pictures -- --ignored`; `every_template_ships_its_card_pictures` fails while one is missing. In the canned UI, with drawing that never answers, the pictures are up 0.1 s after opening the page. Measured on George's computer: one card takes 5 to 7 s alone, of which starting the browser itself is about 0.5 s, so one browser for many cards saves little; about 2 s was the renderer testing the graphics card on every run. Stills of flat graphics now skip that test and draw in software (`gate::still_env`), 5.0 to 3.5 s; 3D ones still use the card.
- <a id="ui-21-built"></a>**UI-21:** The time ruler stays in view. Built 23 Dec (`TimelineStudio`). The "Tracks" header and the ruler are a row of their own above the tracks; only the tracks scroll up and down, and the ruler and the tracks keep the same sideways position whichever is scrolled. The wheel, Ctrl+wheel, scrubbing and Shift+drag work on both. Dragging a clip past the top or bottom of the tracks scrolls them, so a new-track row out of view can be reached. A sound effects track the app added ("Sound effects", "Graphic cues", "Hype": `sound_library::is_app_track`) goes when an edit empties it (`drop_emptied_effects_tracks`); one the user named, locked or that was already empty stays. Test: `a_sound_effects_track_the_app_added_goes_once_empty`.
- <a id="ui-19-built"></a>**UI-19:** The preview keeps the picture's shape. Built 23 Dec (`previewFit.ts`, used by `StagePanel`). When the canvas shape, the window or a divider changes, the preview's dock group is resized so the picture fills it: narrower or lower where there would be bars, and the panels beside it take the room. In a window under 960 px high, the default Shorts and Clips layout puts the preview at full height on the right. A layout the user saved is kept, and a panel's smallest size wins over the shape. Test: `previewFit.test.ts`.
- <a id="snd-13-built"></a>**SND-13:** An improved library sound reaches old projects. Built 23 Dec (`own_library::asset_for`). Placing a library file compares it with the project's newest copy when the file was written later: a different sound comes in as its own media, the same sound uses the copy that is there. Clips already placed keep theirs. Test: `an_improved_library_sound_comes_in_as_its_own_media`.
- <a id="snd-12-built"></a>**SND-12:** Sounds by job. Built 23 Dec. Tags group the library by what a sound is for (`sound_library::JOBS`: busted, confirmed, build-up, transition, fail, win, shock, joke). `library` `kind: sound` `op: list` ends with the ids for each job, the user's own first, and tells the agent to take another one the next time; the Sounds page has the jobs as filters. The first buzzer and chime are back as `buzzer-falling` and `chime-rising`. 18 CC0 sounds from Freesound, which George allowed, came the same day (quiz buzzers and chimes, a fail jingle, wins, an orchestra hit; sources in `assets/sounds/LICENSES.md`). Test: `sounds_are_grouped_by_job`.
- <a id="take-1-built"></a>**TAKE-1:** The same thing said again in other words. Built 23 Dec (`said_twice.rs`). At the end of `fillers` (with retakes on, not on a short), neighbouring sentences on the edited timeline, across recordings, are compared by how their words begin, so Greek endings don't matter. Up to 25 pairs are listed with their times and both texts; the agent judges the meaning, asks the user, and cuts with `propose_cuts`. Nothing is cut by the finding itself. On the first GTA 6 edit it lists 15 pairs in 166 sentences: George's four, and none of the verdicts. Tests in `said_twice.rs`.
- <a id="ovl-1-built"></a>**OVL-1:** Overlay library. Built 23 Dec. Nine built-in graphics tagged `overlay`: `like`, `subscribe` (button and bell), `comment`, `follow`, `share`, `next-video`, `channel-name`, `socials`, `progress-bar`. They are on the four parts, so they take the project's style. `language` (`en`, `el`) gives ready words where none are written; `at` puts them in a corner that keeps off the captions, the player's bar and a short's buttons. They have their own page, **Media** → **Overlays** (`GraphicsPanel` with `overlays`); user graphics tagged `overlay` show there too. The graphics rules say to use them only when the user or the preset asks, on the word that says it.
- <a id="mem-1-built"></a>**MEM-1:** Memes and B-roll that get used, first part. Built 23 Dec. The GTA 6 and Gaming methods say when a clip fits and have the agent propose 3 to 5 with the time, the words and what the clip shows; only the kept ones are placed. The user's own clips come first in the library and in the agent's list (marked `mine`), and the page is called Memes & B-roll. What famous clips would need: [Roadmap](ROADMAP.md#mem-1). No clip was added.
- <a id="ui-20-built"></a>**UI-20:** The player bar. Built 23 Dec (`PreviewBar.tsx`, `scrub.ts`; George picked version C). One line under the preview with a scrub line above it: play, time, Note and speed in view; blur, hide, spotlight and the rest behind one effects button (`EffectsOverlay`), resolution and frame rate with the recorder notes behind one quality button. Every shortcut stays. Nothing is cut off at 360 px. Checked by `previewBar.test.ts` and the `2-bar-*` screenshots.
- <a id="ui-23-built"></a>**UI-23:** One list in the Agent tab. Built 23 Dec (`lib/agentChange.ts`, `AgentPanel.tsx`). What waits for approval is on top, then what happened, newest first, each with an icon: waiting, accepted, not accepted, taken back. A row is one plain sentence with its time; details open on a click, with no tool names. Checked by `agentChange.test.ts` and the `2-agent-changes` screenshots.
- <a id="ui-24-built"></a>**UI-24:** An export pauses the preview. Built 23 Dec (`PlaybackEngine::pause_if_playing`, called by the three ways an export starts in `commands/mod.rs`). The playhead stays; playing again during an export stays possible. Checked by `an_export_pauses_the_preview`.
- <a id="ui-25-built"></a>**UI-25:** Speed of the torn paper. Built 23 Dec: `CameraLook.border_speed` (`borderSpeed`, 0 still to 4 times, 1 as before), read by `render::tear_at` in the preview and the export alike; a slider under the border thickness, only for torn paper. Checked by `a_torn_border_is_paper_with_a_ragged_edge_round_the_camera`.
- <a id="scr-2-built"></a>**SCR-2:** The script check follows the script's order. Built 23 Dec (`script::compare`). Takes of a line sit next to each other, before the next line is said; a "not" (δεν, μη, not, n't) on one side only makes another line; a line of four words or fewer needs a neighbour to match too. The first GTA 6 edit read against its own words (166 sentences) offers no cut and misses no line, and "Ο μύθος δεν ισχύει." alone offers none (22 Dec: 15 and 8, and nine). Checked by the tests in `script.rs`, in Greek and English, and `probe_a_real_edit`.
- <a id="lay-7-built"></a>**LAY-7:** No slivers beside shots made by hand. Built 23 Dec (`layouts::pick::beside_manual`). A paced pick keeps the longest part left beside the sections made by hand, goes when that is under 1.5 s or when a minute would hold more than the wanted shots counting those made by hand, and a punch-in goes with its camera shot. Lengths are those of the edited timeline (`PickInput.clock`), so a silence the cuts take out makes no section. On the GTA 6 edit with the hand-made sections cleared: 7 camera shots of 2.1 to 3.9 s and nothing shorter (before: 18 of 0.0 to 0.1 s). The dry run lists each pick with its time and length. Checked by `paced_picks_leave_no_slivers_beside_sections_made_by_hand`.
- <a id="gfx-13-built"></a>**GFX-13 (step 1):** where a graphic's render goes. Measured 24 Dec on George's PC, 4 s at 1080p60, for an overlay (`like`), a card (`recap`) and a 3D page (`device`): 41, 45 and 49 s in all, of which the start is about 4 s, trying out how many workers to use 7 to 9 s, the frames 19 to 25 s and packing 7 to 12 s. The app now always asks for three workers (two for a render made ahead for an export), so there is nothing to try out: 28, 35 and 42 s, with the same frames. Five workers were slower than three. `staged_graphics_real` keeps the staged folders for measuring again.
- <a id="gfx-13-live"></a>**GFX-13 (live page):** a graphic whose video isn't drawn yet plays at once as its own page over the preview (`graphics/live.rs`, `live.js`, `LiveGraphic.tsx`, `liveClock.ts`), and the video takes its place when it is ready. The page is staged like a render (`stage_render`: same values, look, motion, fonts, entrance) and served from its own folder under `aerolive`. It follows the preview's clock on every screen refresh and takes no clicks; the preview leaves the graphic out while its page shows (`with_live_graphics`; stills, storyboards and exports never do). One page is open at a time, from 4 s before its graphic. Not live: shorts and clips, a graphic with any picture above it (the camera must never be covered), one with a dim or blur of its own, one at another speed, and one whose render failed; those show the "rendering" card as before. **Fonts:** the renderer's own code finds them in 2 to 8 s, so they are found once per look for every Latin and Greek letter and kept in the runtime's cache; opening a project does it ahead. **Safety,** since an agent can write any code in a graphic: a sandboxed frame of no origin, a policy with no network, files of its own folder only, and the app's page lets frames go nowhere else. Tried from inside the page in the real app on 24 Dec: app commands, the internet, the dev server, the parent page, storage, pop-ups and leaving were all refused, and the app's key is not visible there. **Measured** on George's PC (dev build, 1080p60 gameplay, while the render ran): it showed 0.7 to 1.2 s after the graphic was added with the fonts ready, the preview stayed at 60 pictures a second, and an overlay matched its finished video (36 dB); a full card sits within a pixel of its video. On the Mac (M1, 24 Dec) it works the same; like the preview, it waits while the window is fully covered.
- <a id="ui-26-built"></a>**UI-26:** One list for background work. Built 23 Dec (`jobs.rs`). Every slow task registers a `Task` (title, why, what it can do) and reports through its `Job`: voice clean-up, cut-outs, face finding, transcription, waveforms, model and graphics-renderer downloads; the graphics queue adds its two lines (preview, export). A task without progress shows after 0.7 s. The bottom bar shows the first line and opens the list (`BackgroundJobs.tsx`), with exports from their own store; `status` lists the same for agents. Pause holds a cut-out or clean-up where it is; a paused graphic starts over, since Chrome can't be held half way. The graphics the preview waits for go first, and stop one being drawn ahead for an export. A graphic's key holds only what it shows, so a caption or frame setting draws none again. Not in the list yet: video research, the draft voice's and the depth model's downloads; a pause does not outlive a restart.
- <a id="snd-16-built"></a>**SND-16:** Audio switches answer at once. Built 23 Dec (`media/declick.rs`). `project_audio_update` only saves; the live mixer (`AudioMixer::new_live`) plays the voice as recorded until `ready()` finds the cleaned copy, which one worker makes in the background, the newest wish replacing a waiting one, on three quarters of the cores. A failure is kept until the user tries again. An export waits in `prepare()` and says so. Measured on the GTA 6 copy in the real window: a switch saves in about 0.2 s, five quick ones clean once. It cleans the whole voice, not the part under the playhead first.
- <a id="snd-17-built"></a>**SND-17:** Voice settings in plain words. Built 23 Dec (`AudioSection.tsx`): "Remove background noise" (Deep, Light, Steady each explained), "Polish my voice" (the voice chain, [SND-7](#snd-7)) and "Remove mouth clicks", with Before and After playing 6 s from the playhead (`playback_compare`, `AudioSettings::as_recorded`).
- <a id="ui-29-built"></a>**UI-29:** One layout for every editing screen. Built 23 Dec ([drawing](images/editing-layout.jpg), `components/layout/dockLayout.ts`). Edit, Shorts, Clips and Faceless have the same four places: what the video is made of on the left (Transcript, Chapters, Search; the list of shorts or the Faceless steps first), the tools in the middle (Inspector, Media, Agent, Notes, Clean up), the preview on the right, the timeline below at about half the height. Clean up holds Jump cuts, Mouth noises, Joins and Zoom as pages (`cleanup/CleanupPanel.tsx`); a short's look is the Inspector's Video page; notes work on shorts and clips. The shape of the video decides the one difference (`videoShape`): with a tall one the preview takes the full height. One arrangement is saved for wide videos and one for tall ones (`aeroedits.dockLayout.<shape>.v3`); a restart, an update with new panels and another window size keep it. File has the ready layouts and "Reset the layout".
- <a id="ui-30-built"></a>**UI-30:** One key fills the window. Built 23 Dec (`layout/fillWindow.tsx`). `F` (Settings → Shortcuts) or the button on a panel fills the window with the panel under the pointer; the key again or Esc puts everything back. Panels stay mounted, so playback, timeline zoom and selection go on, and a filled layout is never saved.
- <a id="ui-31-built"></a>**UI-31:** Timeline rows fit the height by themselves. Built 23 Dec (`lib/laneFit.ts`). `fitRows` shares the room: picture and voice most, effects and music less, empty rows least, down to 28 px and then it scrolls. A row sized by hand keeps its size until "Fit rows". Heights follow the panel in 8 px steps, never the playhead.
- <a id="ui-32-built"></a>**UI-32:** Export is a page in two steps. Built 23 Dec ([drawing](images/export-layout.jpg), `export/ExportPage.tsx`). It covers the editor, which stays mounted under it. Step 1 (`ExportStep.tsx`) makes the file; past exports and money spent fold under it. Step 2 (`UploadStep.tsx`) holds the package, the finished file, the channel and who sees it; it opens at any time and only its button waits for the file. `lib/exportTargets.ts` decides what the page is about: the full video, the open short, or the ticked ones, which alone bring the list with each one's state. An agent's upload opens step 2 and waits for the button.
- <a id="pub-4-built"></a>**PUB-4:** See everything before an upload. Built 23 Dec. The Export page is about the video or one short or clip, and shows and edits its package at any time; `Package.agent_set` marks what an agent wrote until the user changes it. Every upload goes through one page (step 2 of [UI-32](#ui-32-built), `UploadStep.tsx`): the finished file playing (the `asset` protocol, opened only for this project's exports by `export_playable`), the thumbnail in a YouTube list, text, channel and release. With a window open an agent's `publish` upload only opens that page; without one it uploads as before. `release` takes "private" and "draft" as plain words.
- <a id="ui-27-built"></a>**UI-27:** Two Shorts layouts, "Tall preview" and "Preview over the timeline", in the File menu. Built 23 Dec, since then part of the one layout ([UI-29](#ui-29-built)).
- <a id="ui-28-built"></a>**UI-28:** The Agent tab scrolls in one place; each change names its sound, clip or graphic, and a run of the same kind folds into one line. Built 23 Dec (`agentChange.ts`).
- <a id="chk-5-built"></a>**CHK-5:** Like, Comment and Share overlays are not "example text" (`Template::says_what_it_should`), and the Export page's check looks again by itself while graphics are still being drawn. Built 23 Dec.
- <a id="agt-9-built"></a>**AGT-9:** `transcript_get` without `short` reads the video's timeline whenever the recording is on it, also when a take short uses it. Built 23 Dec.
- <a id="fix-12-built"></a>**FIX-12:** Nothing outlives the app. Built 23 Dec (`tied.rs`): on Windows every FFmpeg goes into a job object that ends with the app, and one whose reader is dropped is ended. The installer ends leftovers from its own folder (`windows/hooks.nsh`). Checked by force-closing the real app while it drew graphics: no FFmpeg or Chrome stayed.
- <a id="mem-3-built"></a>**MEM-3 (part):** The GTA and gaming methods go through the whole transcript for reaction clips and Pexels footage and list the lines where nothing fits; `library` `kind: meme` marks clips already in the video and warns when one is placed twice. Built 23 Dec.
- <a id="gfx-12-built"></a>**GFX-12:** A graphic never hides the face. Built 23 Dec (`graphics/clear.rs`, `SceneEvaluator::graphic_move`). In every video, short and clip, overlays too (24 Dec; the choices' `graphics.clearFace: false` turns it off), what a graphic draws is measured from its render on a 64×64 grid; when it would cover more than 4% of the face at any moment it plays, the whole graphic is slid, and shrunk down to 35% if it must be, to where the frame is free: off the face first, then off the camera's part and the captions, then near its own size and place. One place for as long as it plays. The glow a verdict puts round the frame stays out of the move. Left alone: full cards, templates that aim or wipe (`AIMED`), anything under a second that reaches across the frame (a scratch, a burst), graphics given to one part of a short, and ones on for over 30 s. Nothing is rendered again, so the video, a clip in another shape and the export agree; the live preview measures in the background and draws the frame again. The face comes from the cached face track, else the middle of the camera. `check` warns there from 8% of the face (35% elsewhere). Talking-head shorts were left out until 24 Dec, when a card covered George's mouth in a test short. There a graphic with more than 6 words to read goes to the split instead of over the face (`short_footage`, `OVER_FACE_WORDS`): shrunk under the chin it could not be read. Checked by the tests in `clear.rs`; `face_probe` draws a real project's moments.
- <a id="snd-18-built"></a>**SND-18:** Clips reach their loudness. Built 23 Dec (`media/polish.rs`, `EditLoudness`). One loud effect used to hold the whole clip's level down. The voice's own peaks now set how far the level may go up, an effect louder than that is turned down by itself while it plays, and the level is measured again until it is right (at most 6 rounds). Six stretches of the GTA 6 edit went from -15.2 to -18.4 LUFS to -14.0 to -14.2, peaks -1.1 dB or lower, 0.03% of samples in the limiter. Checked by `one_loud_effect_does_not_hold_a_clip_back` and `loudness_probe`.
- <a id="exp-1-built"></a>**EXP-1:** The steps of an export overlap. Built 26 Dec (`export_to_temp`). The export's own thread reads the recordings, a second draws on the GPU (`Painter`), a third mixes the sound a few chunks ahead, a fourth feeds the encoder; short queues between them hold memory down, and the sound goes through the drawing thread so the encoder gets both in order. Measured with the installer's build on one minute of the GTA 6 myths edit (1080p60, RTX 3060): 74.1 and 69.7 s against 82.5 and 84.0 s for the build before, about 1.1 to 1.2 times as fast, with the first run of each left out as a warm-up (87.4 and 86.7 s). The sound is the same byte for byte. Reading the recordings is what is left to wait for: [EXP-2](ROADMAP.md#exp-2).
- <a id="exp-2-built"></a>**EXP-2:** An export in pieces. Built 27 Dec (`export_to_temp`, `write_piece`, `ffmpeg::join_export`). An export of a minute or more is made as two halves at the same time, each with its own decoders, drawing thread and encoder, so neither waits for the other to read the recordings. Each half starts on a keyframe; FFmpeg's concat joins them without encoding again, and the sound, mixed once for the whole on its own thread, is encoded beside them. Two, not three: each half holds an encoder, and older NVIDIA drivers allow three at once on a GeForce card. The export's log says how many decoders were open at most. A test exports a cut edit with a camera whole and in three pieces: the same length, the same number of frames, each frame within 2 levels on average (`gpu_an_export_in_pieces_has_the_frames_of_one_made_whole`). In the cloud (4 CPUs, software GPU, libx264) one minute of 720p took 35 to 41 s whole and 35 to 38 s in pieces: every core was busy either way (2 min 26 s of processor time in 50 s). The gain is for a PC whose graphics card waits on the reading. `pieces_probe` times it.
- <a id="fps-1-built"></a>**FPS-1:** The video is made as it was recorded. Built 26 Dec (`project/format.rs`). Every new project exported at 60 fps, and the GTA 6 myths recordings were 30: exporting at 30 meant drawing all 89 graphics again. Now a new recording sets the export's resolution and frame rate: the highest among the recordings' screens and cameras, on the nearest setting (video files count only when there is no recording). A bar over the editor (`FormatNotice.tsx`) asks the user to confirm or change them, and an agent's first `graphic_add` is refused until they are (`settings` `area: export` with `fps` or `resolution` is the answer). The answer is kept as `confirmedFormat`, what the recordings were at the time; it is asked again only when a recording with a larger picture or more frames comes in. An edit that already had graphics is not asked. The export page's Medium, High and Ultra keep the video's frame rate, and changing it there says how many graphics are drawn again.
- <a id="snd-19-built"></a>**SND-19:** The voice on top. Built 25 Dec (`media/polish.rs`, `voice_on_top`; audio setting `voiceOnTopDb`, "Voice on top" in the Audio panel). On the first GTA 6 myths edit the loud parts of the game came within 5 dB of the voice; on a copy they now stay 12 dB or more under it. Music keeps one level under the voice throughout (`musicUnderSpeechDb`, 24 dB in GTA 6): it used to come up in the rests and around hits, at 12 dB, and George found it very loud (26 Dec).
- <a id="lay-8-built"></a>**LAY-8:** Shots picked from what is said, and full-face shots that always move. Built 26 Dec, for gameplay, where no mouse or keys are recorded. George approved 24 hand-picked shots on the GTA 6 myths edit; they are the measure.
  - **Movement** (`layouts` `moveFaces`, on in GTA 6 and Gaming): each full-face shot goes 12% closer or back, in turn, over its whole length. `motion: push`, for a shout, goes 10% closer in 0.25 s and then drifts. The corner camera never zooms.
  - **Picking** (`pick.reactions`, `pick.rotate`; on in GTA 6): the face full screen on shouts, reaction words, laughter, the opening, a like asked for and the goodbye, 2 to 6 s; after a shout the game stays a second for what happened. Side by side and the tall card take turns on calm explanations, one in 2 minutes at most, never on a line that points at the game or opens or settles a myth. The game alone in silences of 3.5 s. Changes land on the cut beside them. No AI.
  - **Measured** (`spoken_shots_probe`): 12 of the 24 approved shots, 8 of the 11 full-face ones, nearly all to the frame. The three missed are jokes George makes on themself, which the method leaves to the agent. George has not seen the movement in the app yet.
- <a id="mem-2-built"></a>**MEM-2:** B-roll from a recording shows its screen only. Built 23 Dec (`propose_edit` `broll`): the camera comes along only with `camera: true`, and a refusal names the media that have a picture. Checked by `a_recording_as_broll_shows_its_screen_and_not_its_camera`.
- <a id="qual-9-built"></a>**QUAL-9:** Lighter tests. Built 23 Dec. [What runs where](#checks-qual-9).
- <a id="chk-4-built"></a>**CHK-4:** "Said twice" leaves words meant twice alone. Built 23 Dec (`check::ends_sentence`): the same words after a finished sentence (`.`, `!`, `?` or the Greek `;`) are no longer a warning; a start given up on ("I was... I was") still is. Checked by `words_said_again_after_a_finished_sentence_are_meant`.
- <a id="fx-7-built"></a>**FX-7:** A freeze arrow in any colour, and an arrow graphic. Built 23 Dec. The `arrow` template puts its tip at `x`, `y` along `angle`, in a palette colour (red by default), over the moving picture. A freeze's arrow takes `color` and `amount` 0 leaves the rest as bright. The `effects` tool refuses an argument the kind does not use instead of dropping it (`EffectsArgs::fits`). Checked by `a_freeze_keeps_its_arrow_only_with_a_box`, `an_argument_a_kind_does_not_use_is_refused` and the graphics gate.
- <a id="snd-14-built"></a>**SND-14:** A sound on every graphic in gaming videos. Built 23 Dec (`graphic_sounds.rs`). When the preset wants it (the choices' `graphics.sounds`, else any preset that finds moments), placing a graphic on the video places a fitting sound in the same step, 8 dB down (4 for verdicts and thunder), unless an effect already starts near; each verdict takes the busted or confirmed sound used least so far. A progress bar has none. `check` notes a graphic that comes in silent (`graphic_silent`). Tutorials are unchanged. 24 Dec: shorts and clips get them too (`under_take.rs`), by the video's preset, and the sound is tied to its graphic (`Clip::follows`): moving the graphic takes it along at the same distance, onto another effects track when its own is taken (with no free one it stays), and deleting the graphic deletes it. Moving the sound alone sets the new distance. Trims, splits and copies leave it. Checked by `a_graphic_in_a_gaming_video_brings_its_sound` and `a_graphics_sound_follows_it`.
- <a id="snd-15-built"></a>**SND-15:** As few effects tracks as possible. Built 23 Dec (`sound_library::repack`, run by `commit_next` once an edit changed an effects track, in the same undo step). Only the app's own unlocked, unmuted effects tracks with the same name and mix share; each sound keeps its start, length and level, and two sounds never newly meet end to end, so the mix is the same. Nothing moves unless a track is saved. The video's timeline only, not shorts. Checked by `effects_are_packed_on_the_fewest_tracks_unchanged`.
- <a id="note-1"></a>**NOTE-1:** Timed notes for the agent. Built 23 Dec (`notes.rs`, `commands/notes.rs`). The user pauses and writes what is wrong at that moment, with an optional circle or box on the frame: the Note button under the preview, "Add a note here" in the timeline's right-click menu (UI-18: a clip, a range, an empty track), or the button on a timed change in the Export dialog (DLV-6). Not while a short or clip is on show. Notes are in the project's `notes.json`, outside the undo history. Each is held to an asset and a time in it (the recording there, else the longest media), taken when the user starts writing (`project_note_anchor`), so a cut before it, even one made meanwhile, moves it with the words; when its own moment is cut it stays listed as "cut". The mark is kept in shares of the frame as it looked then (0 to 1), so a later zoom or layout change does not move it. `NotesPanel` (`components/review`, a tab beside Joins; saved layouts gain it) lists open and done ones: a click seeks, Space ticks off. `NotesOverlay` draws the mark being made and, while paused within 0.25 s of an open note, its mark and words. The agent: `status` says how many are open, `notes` behind `more` lists them (time, words, the mark in per cent of the frame) and `op: resolve` with `did` closes one with a line the user sees; it looks through `frame_render`. The skill (`rules.md`) says to read them all first, make all the changes, check once and close each with its line. Tests: `commands::notes::tests`, `mcp::notes::tests`, `tests/notesStore.test.ts`.
- <a id="kit-12"></a>**KIT-12:** A picture board of the proposed graphics. Built 9 Dec. `graphic_add` `plan: true` still adds nothing; besides the table it answers with a numbered board (`mcp/graphic_board.rs`): each item is made as `graphic_add` would make it, in a scratch folder, and drawn at 60% of its length over the video's own frame at that moment, in the project's style, colour set and shape (two 640 px tiles across for 16:9, three 360 px for 9:16). Under each tile: its number, time, kind (or template), about how long it takes to render, and the words it sits on; the text gives the total. The renderer's stills have no transparency, so the frame goes in as the page's own background (`render::stills_over`) and shows wherever the graphic is see-through. Up to 4 stills draw at once; each is kept in `cache/graphic-plan/` by its render hash, moment and the edit's revision, so planning again ("drop 3") draws only what changed. Render times come from `render::speed`: every finished render notes its seconds per second of graphic at 1080p 30 fps in the renderer's `render-speed.json` (a running average); before any, a guess of 6 (two templates on George's PC took 5.6 and 7.5). Measured 9 Dec on the lesson fixture: 8 graphics in 17 s, again in 0.3 s. Without the renderer the table comes alone with a note. An item on `blank` may carry its `html` (the agent's own composition): the board draws it instead of the blank start, the table says "own", and adding the item writes it as the graphic's index.html (no separate `graphic_write_file`). A tile whose item names a `kind` the style knows shows that scene type's job on a third line ("for: pin a number"). Built 14 Dec. Left: the EVAL-1 run showing the agent proposes with the board.
- <a id="kit-10"></a>**KIT-10:** Copying a style. Tools built 8 Dec. `library` `op: propose` now answers with the seven steps (collect, find the graphics, measure, a scene-type table, rebuild 3 with a side-by-side board, options through KIT-3, grow and save on the pick), each naming its tool; a `video_research` id is a reference too. `video_research` `colours` (`style/measure.rs`): the frames at `atS` (480 px, optionally one `region`) binned at 4 bits a channel and joined into colours within 24 RGB steps, noise under 0.2% dropped unless colourful; roles guessed from area, lightness (CIE L*) and colourfulness: ground the biggest, surface a big one near it, ink the furthest in lightness, muted a grey between, accent the most colourful (weighed by area to the 1/4), accent-2 another hue 40° away; every role line says where it was measured and that it is a guess until checked. `video_research` `compare`: the reference at each `atS` beside the open project at each `atUs` (or a short), a pair a row on one board (640 px tiles, 360 for 9:16). Fonts are still matched by eye (rendering candidates to the measured width is left to the agent); music under the voice waits for RES-7. Checked by `colours_are_measured_with_their_likely_roles` (a made reference: ground and accent within 12 steps after H.264) and `compare_puts_each_reference_frame_beside_ours`.
- <a id="kit-7"></a>**KIT-7:** Caption looks. Built 8 Dec in `captions/mod.rs`, still drawn by the app on the CPU into the one caption overlay both compositors take, so preview and export match as before. New: style `rise` (each word rises into place as it is said, from 45% of its line below and blurred along its way by 8% of its line, fading in; its length is the style's motion pack `duration` at the look's speed, its drop scaled by the look's energy, eased out); `emphasisSize` (the emphasis word 1 to 1.6 times the caption, on the same baseline; the line takes its height); `emphasisPill` (a pill in the emphasis colour behind the emphasis word, its letters in the palette's on-accent, no outline). One or two words at a time was already `maxWords`. Colours come from the palette: emphasis the accent, pill letters on-accent. Stacked lines of different sizes (8 Dec, later): `stackSize` (1 to 2.2, 1 off; Style → Captions, "Own line, bigger") puts a caption's emphasis words on a line of their own at that multiple of the caption's size, the words around them on lines of their own at 1, each line as tall as its own words; a caption with no emphasis word is drawn as usual. Checked by `a_rising_word_comes_up_into_place_as_the_motion_pack_times_it`, `the_emphasis_word_can_be_bigger_and_sit_on_a_pill` and `stacked_the_emphasis_word_takes_a_bigger_line_of_its_own`.
- <a id="kit-6"></a>**KIT-6:** The agent builds from parts. Built 8 Dec. `graphic_add` items (and `plan: true`) take `kind`: a kind of the project's style, turned into its first graphic (a bundled template, else a library item); an unknown kind answers with the kinds the style has. The graphics skill says to add by kind and write a new graphic only when no kind shows the idea, on the roles and verbs; how many is now the preset's choices (`graphics.perMinute`, `graphics.fullScreenShare`; Tutorial 1 and 0.25), and the holding-back line moved from the shared skill to the tutorial method. Allowed placements are a preset choice (`graphics.placements`, 14 Dec): a graphic is `full` (fills the frame) or `overlay` (a lower third or callout, `data-overlay` on its root; `graphic.json` `layouts` are canvas shapes, not placements). Missing allows both (Tutorial). `graphic_add` refuses a template, library item or own `html` in another placement with the allowed ones, a kind takes its first graphic in an allowed placement, `plan: true` names them, and the preset is refused with an unknown name. A `blank` with no `html` yet and a clip's graphics are not checked. Left: the EVAL-1 runs its acceptance asks for. Clips already carry the video's graphics at 9:16. Seen in EVAL-1's short, 24 Dec: all four of its graphics were the app's templates in the project's style.
- <a id="res-8"></a>**RES-8:** Shot types counted, for research. Built 9 Dec (`video_research` `op: shots`). The agent names each shot from a `frames` `shots: true` board of a part (`fromS`, `toS`; one frame a shot up to 24): `shots` without `types` lists that part's shots (number, start, length, the type named so far); with `types`, one per shot in order, it keeps them in `research.json` `shotTypes` and answers with the mix. Types are a fixed few so videos compare: talking head, screen, card, word card (a number or word), map, picture, diagram, b-roll, other. The app does the counting: per type its shots, share of the running time and average length, and the average shot over every shot; `get` shows the mix beside the rhythm. Finding the shots again drops the names (they may not line up). Checked on a made video of six known hard cuts: counts exact, shares and lengths within 10%. Testing it found a RES-3 miss, fixed 9 Dec (see RES-3). KIT-13 (the playbook's rhythm) and FCL-14 (pace from a style) are the readers still to build.
- <a id="res-3"></a>**RES-3:** Cuts, dissolves and fast transitions for research, in place of `scdet` (which misses animated transitions and takes a popping graphic or a person walking past for a cut). Built 8 Dec (`media/transitions.rs`): one FFmpeg pass at 10 frames a second on a 64×36 RGB copy gives the transitions and RES-5's change curve, in `get` up to 20 minutes and by `rhythm` or `frames` `shots: true` otherwise (about 2–3 s for a 3-minute 720p video). A **cut** is a frame whose HSV histogram distance (16×4×4 bins) from the one before stands above its ±1 s neighbourhood (3× median + 6× its spread, at least 0.15), or is 0.45 or more on its own, with at least 30% of the picture changed (50% for the strong case); a one-frame flash is not a cut. When the change goes on over the next frames (up to 1 s) it is one **fast** transition with its span: a whip, a flash, a zoom through, or shots too short to tell apart at 10 fps. A **dissolve** (or fade) is 0.3–2 s between two held pictures where every middle frame is a least-squares blend of the two ends (misfit under 25% of their difference), the first picture's share falling, each step moving but none jumping; ends whose edges correlate over 0.7 are one shot changing its light (a time-lapse sky), not a dissolve. `research.json` keeps `transitions` (kind, start, end); a shot starts at a cut or the middle of a dissolve or fast transition. `get` counts each kind with its lengths; `rhythm` lists them with tenths of a second. FTG-7 footage boards keep `scdet`. Checked against `scdet` and frame sheets on three YouTube videos: a 3-minute travel video gave 30 transitions against `scdet`'s 31 (each of the 29 shared ones matched; ours found the fade to the end card that `scdet` missed; `scdet`'s extra was a person walking past the camera); a handheld 19 s video with no cuts gave none; an 81 s whip-and-flash montage (Madrid) gave 60 (cuts, fast transitions, and its three fades), where `scdet` fired 87 times, many of them several times inside one whip. Fixed 9 Dec: a cut also needs 30% of the picture changed, and that counted grey steps only, so a cut between plain pictures as bright as each other (red #D62828 to blue #1E6FD9, grey 92 and 99) was missed. A pixel now also counts as changed when it is coloured at both ends and its hue turned 2 of the 16 hue bins or more. On the one real research video (15.9 min) the cuts found are the same 56 as before. **Jump cuts, 24 Dec** (`media/lost.rs`): colours miss a cut inside one scene. So each step also looks for every 8×8 block of the 128×72 grey copy within 12 px of its place in the next frame, by how well its pattern matches (0.75), so a moving camera or a change of light loses nothing. The share of blocks with texture that is lost jumps for one step at a cut: at least 0.25 lost, over a fifth of the picture, 0.18 above the second around it. That adds jump cuts and cuts of half the screen. A colour cut where under 0.1 was lost is a change of light and goes, and so does a flash: the picture from before is back within 4 frames, or within 8 when it never left. About 0.6 ms a frame more. `cutFinder` in `research.json` says which finder was used; a video researched before gets its cuts found again on the next `rhythm` or `graphics`, unless its shots are named. Two cuts under 0.3 s apart still come as one fast transition. [The count](style-references.md#the-hand-count-res-3): 93 of 108 found, 10 extra; on the three shorts 42 of 51, 5 extra.
- <a id="res-10"></a>**RES-10:** Fast transitions by name. Built 21 Dec (`media/transition_looks.rs`). RES-3 finds them at 10 frames a second, too few to tell a flash from a wipe, so each one is read again at 30 (64×36 RGB, from 0.2 s before to 0.45 s after, four at a time) and named by what the frames between the shots do: a **flash** (white or a colour) lifts even the darkest quarter of the picture and fades over several frames; a **dip to black** drops even the brightest quarter; a **graphic wipe** covers or uncovers the picture with flat vivid shapes with hard edges; a **wipe or slide** left, right, up or down is one straight edge that explains the frames between (misfit at most 15%). Everything else (whips, zooms, a light in the scene, cuts too close together) stays unnamed. `research.json` keeps the name on the transition, videos researched before get theirs on the next `rhythm` or `graphics`; `get` counts the names, `rhythm` lists them. Checked on two gaming videos: 32 transitions labelled by hand from frame sheets, the ones the rules were tuned on, all agree. W1ndz (17.8 min): 75 fast, of them 28 white flashes, 21 graphic wipes, 3 dips to black, 21 unnamed. Foltyn: 91, of them 32 white, 19 red and 12 green flashes, 6 graphic wipes, 4 dips, 18 unnamed. No wipe or slide was seen in them; those are tested on made clips only. 7–9 s a video. The idea of naming transitions with their direction comes from [rea-video](https://github.com/JuneYaooo/rea-video) (Apache-2.0); no code was taken.
- <a id="res-11"></a>**RES-11:** Graphics timeline. Built 21 Dec (`media/graphics_read.rs`, `video_research` `op: graphics`), in place of RES-2's reader, which compared a shot with its median and failed over moving gameplay. A graphic holds still, all of it from one moment to another, while the picture goes on: the video is read in grey, 320 px wide, 10 frames a second, each pixel's still stretches are found (at least 0.5 s), and neighbours that start and stop together are one part. A part counts when it has an edge that was not there before or after and what is under it changed, or it stays through a cut, or it lasts from cut to cut while what surrounds it moves. Parts close together that leave together are one graphic. What sits in one place for a quarter of the stretch, over cuts, is the layout (a camera frame, a game's display) and is said apart. The half second before each graphic is read at 30 frames a second for its entrance: cuts in, grows, lands from larger, fades, slides from a side, or part by part; when it is not clear, none is given. `graphics` takes 5 minutes a call; the recipe and the kit draft use the same reader over the whole video. It reads no words. Checked on stretches of four gaming videos (6 min) against frames: of 28 passing graphics about 25 are real; the false ones are plain patches of sky or window. It misses more than it invents: graphics that keep moving, faint ones, some caption words. About 3 s a minute of video.
- <a id="res-12"></a>**RES-12:** Sound effects from a split track. Built 21 Dec (`media/sound_split.rs`), because RES-7's hits proved no better than chance once a voice, music and a game play together. BandIt v2 splits a finished video's sound into voice, music and effects; only its effects output is used, and only for videos that are studied (own recordings keep the voice and the game apart). It reads 8 s of 48 kHz mono sound at a time, each stretch half over the one before, faded into each other. An effect starts where the effects' level (10 ms frames) jumps 12 dB over the median of the 0.3 s before it and reaches -50 dBFS, 0.3 s apart at least. `sound` and `recipe` take their hits from it and keep them in the research folder's `effects.json`; the bed and ducking still come from RES-7. **Counting the edit's own effects:** a hit within 0.15 s of a cut, zoom, pan or graphic counts as the edit's, less what chance would put there (the share of the time that is near one); under 1.5 times chance the answer says the count is uncertain. **The model** is a one-time download the user agrees to (`split: true`). The authors' file (447 MB, Zenodo record 12701995, CC BY-SA 4.0) is read once, checked by its hash, and only the 79 MB of weights the effects output uses are kept in `models/bandit-v2-effects`; the network is in the app (`assets/models`, with the credit) and holds no trained weights. Once here it runs by itself when the NVIDIA pack is ready; on the processor only when asked, as it takes longer than the sound itself. It runs in full precision there: ONNX Runtime's default (TF32) lost 5 of the 38 quiet test sounds. Checked by placing 63 sounds in two-minute parts of three gaming videos: at full level 53 are found, at a lower one 38, and 6 of those moments are hit with nothing placed; RES-7's hits found no more than that chance level. On six real minutes, W1ndz has 102 effects, 43 on the picture (22 by chance, so about 27 the edit's); Foltyn 60, 13 on it (7 by chance, so about 7). Two minutes of sound take 14 s on an RTX 3060; a video's first 10 minutes are read. Effects the edit puts away from cuts, zooms and graphics are not counted. **When the game is loud too (27 Dec):** chance is measured around each event instead of over the whole video: the sounds in the 2 s on each side of a stretch near an event (not near another) give how many would land in it anyway, so a cut in the middle of a fight no longer counts as the edit's sound. On 3 minutes of GTA with 30 stock sounds placed and cuts put in the game's loudest moments, the count was off by 2.6 this way against 8.1 the old way. `sound` marks each hit on the picture `likely the edit's` (0.3 or less would be there anyway) or `maybe the game's`. Telling them apart by the sound itself failed on that test: the game repeats its own sounds as exactly as an edit repeats a stock one, an AudioSet tagger (PANNs) named the placed ding a bird and the pop a horse, and the upload was near mono. The graph (`bandit-v2-split.onnx`, made by `scripts/bandit_split_graph.py`) now gives the music too, from the same download: 114 MB kept instead of 79, kept in `split.json` beside the video.
- <a id="res-5"></a>**RES-5:** Research read in layers, so an agent reads 2–6k tokens before deciding what more to open. Built 8 Dec (`video_research.rs`, `mcp/video_research.rs`). `get` answers with the rhythm (shots, cuts a minute, median and middle half of shot lengths, shortest, longest), the picture change in about 60 digits (0 still to 9 busiest, a stretch's mean scaled to the video's 90th percentile, rows of 12 with their times) and the moments that stand out (at least twice the usual change), the notes' `card`, the transcript when short, and a map of what else is kept with rough token sizes (characters / 4). The change curve is the mean grey difference from the frame half a second before on a 64×36 copy, made by RES-3's pass and kept in `research.json` (`change`). `rhythm` gives the cuts (tenths of a second) and every half second in a range, 20 a row, 240 a call. `notes` keeps `## ` sections (`card` first, after any untitled lead; `shots` one line per shot; any other); `text` with `section` replaces that section, without `text` reads it. `frames` `atS` shows exact moments (cue frames, labelled to the tenth), `sharp: true` 1024 px frames, at most 2, stacked so a client shrinking the board keeps them readable. Checked with the research probe on a 19 s YouTube video: every op answers, the sharp board reads.
- <a id="clip-2"></a>**CLIP-2:** Excitement as a clip hint, Clipper's idea without chat. Built 22 Nov (`lively.rs`): `clips` `op: lively` lists the edit's lines whose speech runs 4 dB or more over the median of the lines within 5 minutes (from the speech file's measured loudness), and lines with reaction phrases ("no way", "let's go", "look at this"…), loudest first, with their word ids; the clips method reads it first. `create` with `hook: true` opens the clip on its loudest 3 s of speech (inside one line), widened to the whole line when that is 6 s or less (29 Nov: a 3 s window left half a sentence at the front and the other half later), moved to the front; its piece plays what is before and after it, since a moment plays once in a clip.
- <a id="ui-2"></a>**UI-2:** Timeline upgrades seen in OpenCut. Built 22 Nov: Duplicate (toolbar, Ctrl+Shift+D; `duplicate` edit) copies the selected clips with their partners, sound, look and speed to right after them; a gain line drawn on each sound clip, with its fades as ramps, dragged up or down for gain (double-click: 0 dB; the selection moves together). Box-select was already there. Markers: M drops one at the playhead (or removes the one there), [ and ] jump between them, a click on one goes there; anchored in source time like chapters, so they follow cuts; one undo step each; never exported. Zoom glide curve in the zoom settings (Smooth, Snappy, Gentle, Even; `curve` in a preset's zoom settings). Graphics already ease per look (app, calm, bold). Notes on markers in the Chapters tab (each marker with its time, a note to edit and remove).
- <a id="enc-1"></a>**ENC-1:** Software export at x264 `medium`, as HandBrake's quality presets. Done 22 Nov: 7% smaller than `fast` at the same SSIM on an upscaled screen recording, about as fast; CRF values and the GPU encoders unchanged.
- <a id="gfx-9"></a>**GFX-9:** 3D graphics with three.js, raea's 3D without a second renderer. Built 22 Nov (`graphics/three.rs`): a graphic maps `three` and `three/addons/` in an import map and draws on HyperFrames' `hf-seek` event; the render stages three.js 0.187 (MIT, fetched once from npm, 4.8 MB, checked by hash) and each addon it imports, and a CDN link becomes the local name. Templates `scene-title` (flat title over turning blocks in the look's colours) and `device` (a picture on a 3D laptop, or a phone when it is tall, turning to face the viewer by `cue`). `graphic_check`'s "3D drawn from the seek" fails a clock of its own and warns on type set in 3D. Both pass the real gate on software GL.
- <a id="fx-6"></a>**FX-6:** 3D tilt of the screen recording, George's pick after GFX-9. Built 22 Nov: the style's `frame.screen` `turnDeg` and `leanDeg` (-25 to 25; Style panel, Frame, "Screen 3D turn/lean") turn a fitted screen in 3D about its middle, seen in perspective, with its shadow, cursor and effects; it flattens as a zoom comes in (flat by 1.5×) and tilts back as it leaves. A layer's `Tilt` goes to the GPU as clip-space `w` (perspective-correct) and to the CPU path as the inverse homography (`gpu_cpu_tilted_screen_within_tolerance`). A filled screen never tilts.
- <a id="chk-1"></a>**CHK-1:** The exported file checked by itself, from raea (George picked it 23 Nov). Built 23 Nov (`export/output_check.rs`): after every export one FFmpeg pass over the file (about 0.07 s per second of video on the cloud VM) measures true peak (over -1 dBTP), loudness against the target (or quiet under -20 LUFS with none), no sound for 3 s or more (and whether the picture holds still then), black picture of 0.5 s or more away from the ends, and flashing faster than the three-flash rule. Findings go in the export's log, its line on the Export page and the agent's export reply. The edit check gained captions on screen under 0.3 s or over 6 words a second. 28 Nov: the edit check warns when caption text stands out under 3:1 (WCAG, large text) from what is right behind it (its box mixed over the picture, or its outline) over a dark or a light picture; every built-in style passes. Not built: music beds that stop dead (too many false alarms on speech).
- <a id="snd-8"></a>**SND-8:** Music beds on the bar, from Editroom (George picked it 25 Nov). Built 25 Nov (`dsp/beats.rs`): placing a library track reads it once (about 0.2 s for a 3-minute song) and finds its tempo (autocorrelation of a pitch-band onset envelope), its beats (dynamic programming) and its bars (four beats, the first where the bass hits hardest). The bed then starts on a bar, repeats from bar to bar with 60 ms join fades instead of 400 ms ones, and ends on a bar up to 4 s early. A song with no steady beat is placed as before. On six library songs the tempo matched librosa on all six (one at half speed) and the beats on five. 10 Dec, after George's "adding music stops the app's playback for good": a playback error left Play, Pause and Seek refusing until the next edit, and a panic in the media worker ended its thread until a restart. Play, Pause and Seek now start again from a paused state after an error (`PlaybackOwner::recover`), and a panic in a tick fails that playback instead of the thread (`engine::start`, `catch_unwind`). A bar-repeated bed under a voice mixes start to end (`a_bar_repeated_music_bed_under_a_voice_mixes_through`); what failed on his machine was not reproduced here.
- <a id="chk-2"></a>**CHK-2:** Repeated footage, from Editroom (George picked it 25 Nov). Built 25 Nov: `check` warns when the same part of one recording or video (1 s or more, on a shown video track) plays twice at different moments, with both times. Stills, graphics and copies shown at the same moment are left alone.
- <a id="chk-6-built"></a>**CHK-6:** "Said twice" leaves words said twice with a comma between alone ("πάρα, πάρα πολύ", "σόρι, σόρι", "μη φύγεις, μη φύγεις": all 18 warnings on the GTA 6 myths edit, 26 Dec). Built 26 Dec (`check::said_twice`). A comma and then a capital ("single, ‖ Single pastry") is how a restart is written, so that one is still named. Checked by `words_said_again_after_a_finished_sentence_are_meant`.
- <a id="chk-7-built"></a>**CHK-7:** `check` names a spoken ask with no overlay (`ask_not_shown`, a warning). Built 26 Dec (`check/asks.rs`). Asks for a like, a comment or a subscribe are whole phrases in Greek and English, accents off ("πάτα like", "κάντε εγγραφή", "στα σχόλια", "smash that like", "in the comments", "subscribe"), so "it looks like" and "1000 subscribers" are not asks. An overlay of the same kind answers it from 3 s before the ask to 5 s after: `like` or `video-page` for a like, `comment` for a comment, `subscribe`, `video-page` or `follow` for a subscribe, or a graphic of its own with the word in its name. The same ask again within 10 s is one line.
- <a id="cut-2-built"></a>**CUT-2:** Cuts made after the graphics and sounds clean up after themselves. Built 26 Dec. A short sound effect (3 s or less, on a track with the Effects role) that began before a cut plays out: the cut starts after it, as it goes round a graphic (`sequence::edit::cut_outside_graphics`); one that starts inside the cut goes with it, and a cut wholly under one is refused with its own reason. The proposal's "stays" line now quotes the words left under a graphic or a hit (up to 24), also for cuts by time (`proposals::words_left`).
- <a id="mus-2-built"></a>**MUS-2:** A short's game sound and a beat, by tool. Built 26 Dec. Footage in a take short (`short_footage`) brings its recording's own sound: a music file is never footage sound, even on a track given the background role, and a recording whose game sound is not on the timeline brings it anyway (`take_short::video_stretch`). `library` `kind: music` `op: use` takes `short` (id or title) and places the bed on that short's own timeline, by `atUs` only.
- <a id="mus-1-built"></a>**MUS-1:** Music that stops and changes with the story. Built 26 Dec. `library` `kind: music` `op: use` takes `hard`: the bed comes in at full and stops dead at `untilUs`, with a 15 ms fade against a click and no early end on a bar (`music_library::place`). Without it nothing changes (a 1 s fade in, 2.5 s out, the end on a bar).
- <a id="auto-4-sounds"></a>**AUTO-4, the template names its own sound.** Built 26 Dec. Every template names its sound, where its loudest moment lands after the graphic starts and its level under the voice (`templates::SOUNDS`, `Template::sound`): a soft whoosh on teaching cards, a pop on graphics over the picture, a click on the asks, whooshes and thunder on the gaming ones, the busted or confirmed sound used least so far on verdicts, none on a progress bar; a graphic of the agent's own takes a pop or a soft whoosh by its placement. A test fails when a template has no sound named. The sound is found by the template kept in the graphic's folder, so a library copy or a rewritten page keeps its template's sound. Each sound has a role (`in`, `pop`, `hit`, `click`, `whoosh`, `transition`, `fail`, `busted`, `confirmed`); a style's `sound.cues` give a role a sound of its own, and `library` `kind: style` `op: show` lists the roles. Gaming presets place it with the graphic as before ([SND-14](#snd-14-built)); elsewhere `library` `kind: sound` `op: cues` gives every graphic on the video its own where none plays, tied to it, one undo step (it took roles and marks the agent wrote before, SND-2, now gone with `data-cues`). The agent picks no sound for a graphic; the guides say so. Checked by `every_template_names_its_sound`, `every_template_has_a_sound_the_library_holds` and `each_graphic_gets_its_templates_own_sound_once`.
- <a id="res-2-left-built"></a>**RES-2 leftovers:** Built 26 Dec. Research keeps the site's `categories` (yt-dlp's info file; older research reads it from `video.info.json`). When most of a recipe's videos are filed under Gaming and they zoom, the draft turns mouse zooms off and turns on `moments` (the hype pass places snap zooms) with `limits.zoomsPerMinute` set to their zooms a minute, rounded up. While it works the recipe says each step per video (cuts and zooms, captions, music and sounds, graphics), and the activity line reads "Drafting a preset from researched videos".
- <a id="exp-3-built"></a>**EXP-3:** The same edit gives the same frames. Built 26 Dec (`media/ffmpeg.rs` `FrameStream::frame_start`). A decoder started between two of the file's frames had FFmpeg hand back the later one as its first, where a decoder already reading on showed the earlier one; so a cut showed one frame off depending on whether its decoder was ready. Every decoder now starts on the start of the file's frame showing at that time, so both give the same frame (test `a_new_decoder_and_one_reading_on_show_the_same_frame`).
- <a id="mat-1-built"></a>**MAT-1:** The person in the camera is found only where a look shows them cut out. Built 26 Dec (`face/matte.rs` `needed`). A style's camera background or a presenter base layout needs the whole camera; otherwise presenter sections (and the move out of one), graphics behind the person and background flashes, mapped from the timeline to each camera clip's own time, with 0.5 s either side. A matte file (`AEMATTE2`) says which stretches it holds; the export waits only for the missing ones, the preview asks for the same stretches, and stretches found later are added to the file, the old ones kept. A 1.5 s flash is about 2.5 s of camera instead of the whole recording.
- <a id="auto-4-limits"></a>**AUTO-4, limits kept by the app.** Built 26 Dec, George's pick of the next piece (`limits.rs`). A preset's `choices.limits`: `stickerGapS` (the least time between two `sticker` graphics), `zoomsPerMinute` (snap zooms and camera punches in any minute) and `memesPerMinute` (meme clips in any minute). GTA 6 has 10 s, 6 and 2; Tutorial has none. `graphic_add` leaves out a sticker that would break the gap and says so (all left out: an error), `effects` and `library` meme `use` refuse one over the minute's count, naming the limit and that the user changes it in Settings › Presets (a "Limits for your agent" row on the preset page; empty is none). What the user places by hand is never limited. The numbers left the GTA 6 method and the reaction kind's text. `freezeFrames: false` (GTA 6) takes freeze frames out of the hype pass and makes `effects` refuse one, pointing to the `arrow` graphic; a "Freeze frames" switch on the same row.
- <a id="auto-4-storyboard"></a>**AUTO-4, the last pass shows the edit.** Built 26 Dec, from [the talk](auto-4-talk.md) ("looking before the end"; the GTA edit was finished after one frame). `check` (not `retention`) ends with the storyboard of the timeline it checked, the video, a short or `vertical`, when this agent has not seen a whole one of the edit as it is now (`storyboard::after_check`). Seen means a `storyboard` without `fromUs`/`toUs` or `board`, or an earlier check's, at the same revision (a caption word fixed alone doesn't count); a `preset` call starts afresh, and so does another agent. So the agent can't finish without looking, and never pays for the same picture twice. A storyboard that can't be drawn is said in the answer, and the check still answers. The methods' separate `storyboard` step before the summary is gone.
- <a id="say-1"></a>**SAY-1:** Said against shown, in `check`. Built 23 Dec (`check/said_shown.rs`). For every graphic, the words that play from 2 s before it to 2 s after it are compared with what it shows. Four kinds of note, each with the time and both texts: another number than the one said (`said_number_differs`; numbers are read in words and digits, and compared only when they count the same thing, or when one number is the whole graphic; a round number said for an exact one, "twenty thousand" for 19,870, is fine), "three steps" over a list of six (`said_count_differs`), its main text or the line its `cue` brings on landing over 0.5 s after the words were said (`graphic_late`), and captions reading out one of its lines (`captions_repeat_graphic`: three words or more, 60% of the line, only where the captions show). Text shorter than its reading time was a note already (`graphic_reading_time`) and now quotes the text. What a graphic shows is read from its files: its variables as set, the text in its HTML, and its list lines, `<li>`s or repeated cards. Nothing is rendered, so text a script makes up is not seen. Number words are English only; digits work in any language. Words that play over another graphic are left to that one.
- <a id="chk-3-built"></a>**CHK-3:** Flashes and twitches, in `check`. Built 23 Dec (`check/flashes.rs`). `picture_flash`: the camera or screen showing for under 0.5 s between two whole-frame graphics; its fix holds the first graphic until the second starts, when nothing on its track is in the way, and is one undo step. Not noted under a high-energy effect (snap zoom, shake, flash, freeze, tint, camera punch, backdrop flash). `zoom_twitch`: a zoom that ends and starts again within 2 s on nearly the same place (centres within 0.12, sizes within 1.35×); no fix, the note says how to join them. A zoom under 1 s (was 0.8 s) is the older `zoom_too_short`.
- <a id="dir-1-built"></a>**DIR-1:** Spoken directions. Built 23 Dec (`directions.rs`). In a microphone's transcript, a sentence that starts with the trigger word is a direction to the editor; the word inside a sentence is not. The words are "editor", "μοντέρ" and "έντιτορ" (accents and capitals ignored); the preset choice `directionWord` sets another one, `""` turns it off. Each direction becomes a note (NOTE-1) at its moment, with `spoken` holding where its words end; found when notes are read, once each. Its note says whether the words are still heard and stays at the place after they are cut. Deleting it means "part of the video": it is not found again. `check` warns (`direction_heard`) while the words are in the edit, with no fix of its own.
- <a id="scr-1-built"></a>**SCR-1:** Cut against the user's script. Built 23 Dec (`script.rs`, `mcp/script.rs`). The script is `script.md` in the project; headings and [notes in brackets] are not lines. Each sentence is looked for in the words the edit keeps: 75% of its words in order make a complete take, its first three words an unfinished one, each word in one take only. The last complete take stays. The `script` tool (behind `more`) saves it and answers with takes to cut (word ids for `propose_cuts`), lines never said and stretches of six words or more outside it. `check` notes `script_line_twice` and `script_line_missing`. The user pastes it in the Notes tab under Script (`ScriptEditor.tsx`, `project_script`); names it writes with a capital go to transcription after the user's own key terms (`script::names`; words all in capitals are left out). Without a script nothing changes.
- <a id="dep-3"></a>**DEP-3:** Tailwind 3 to 4. Done 28 Nov: the upgrade tool's class renames were kept, and every prose or data change it made was put back (the saved `EffectKind` and camera backdrop value `"blur"`, labels and hints). Tailwind 3's defaults kept in `index.css` (border colour, placeholder colour, button pointer, table cell padding) and `postcss.config.js` (the old `space-x/y` rule: margin before each child but the first). Every dock tab, the start screen and the Export page at phone and desktop width match the old build element by element (computed style and box), except native `<option>` padding and a range input's unpainted background. macOS needs 13.3 now (Safari 16.4).
- <a id="fx-5"></a>**FX-5:** LUT import/simple grade with preview/export parity. Built 28 Nov (`render/grade.rs`): the style's `frame.camera.grade` (Style panel, Frame, "Camera colour"): exposure (stops), contrast, saturation, warmth and (since 23 Dec) tint, then a 3D `.cube` LUT (imported into the project's `luts/` from the panel or by `media_import`) at an amount. The whole grade is baked once into a 33³ table that the wgpu shader samples as a 3D texture and the CPU path samples the same way (`gpu_cpu_graded_camera_within_tolerance`, with and without a blurred or removed backdrop). Since 22 Dec `frame.screen.grade` ("Screen colour") does the same for the screen picture, its blurs and lenses, and a `blur` background made of it; blurs behind graphics follow whichever picture they blur. Each grade covers the whole video. A backdrop colour, the cursor and shadows are never graded. A missing LUT is left out and the rest still applies.
- <a id="app-behaviours-24-dec"></a>**Closing, switching and long sessions, tested 24 Dec** on a copy of the GTA 6 edit (225 cuts, about 60 graphics). **Closing** the window saves what is still being changed (`lib/closing.ts`, `window_close`): text being typed is taken as if the field was left, and saves land, for 3 s at most. Before, typed text was lost. **Switching** projects no longer waits behind the pictures of every graphic: they are drawn one at a time and dropped when their row goes (`lib/frameThumbs.ts`). **Previous and next cut** follow the project just opened; the first jump right after opening a big one lands 2 to 3 s late. **Thumbnails** on a dense timeline all fill in; rows too low and clips a few pixels wide show none, on purpose. **Memory** settled after 10 switches with seeks and zooms (app about 540 MB); an hours-long session was not run.
- <a id="res-2-run"></a>**RES-2, the first "edit like this video" run.** 24 Dec, a copy of the 10 Dec GTA recording, edited in the chat with preset My gta 6 after FoltynGaming's video (`bFFST0lu-jM`). No paid calls: the transcript and its review were reused, moments ran with `ai: false`. 13:12 to 3:50. Put in: camera top left at 38%, captions of 3 words, 15 camera sections, 15 hits, three best moments in the first 3.3 s, nine graphics, two meme clips. **What helped:** the notes written while watching the video (layout, cards, when each comes) decided almost everything; the measured recipe gave the pace, the music level and the number of graphics. **What didn't:** the recipe's sound count and its mouse zooms ([left](ROADMAP.md#res-2)).
- <a id="first-jump-built"></a>**The first jump after opening a big project.** Built 24 Dec, measured on a copy of the GTA 6 edit in a dev build, one run each. The playhead moved about 2 s after the key and the picture came after 11.3 s. Two causes: the engine built the preview for the web view, threw it away once the window's own surface was attached and built it again; and the graphics card was opened only at the first picture. Now the engine opens the card as it starts and waits for the surface (`playback/engine.rs` `tick`), and the playhead moves at the key press (`playbackControl.ts` `seekPlayback`; `seeksPending` keeps older answers from pulling it back). After: playhead at once, picture 3 to 4 s after the key while the app is still reading the project, about a second later on. George tried it on 24 Dec: works.
- <a id="eval-4"></a>**EVAL-4, past mistakes tested again.** Built 24 Dec. `python scripts/past-mistakes.py` runs the test behind each mistake in `test/past-mistakes.json` and says "stays fixed", "BACK" or "STILL OPEN"; `test-all.sh` runs it after the Rust tests. Five to start: a graphic over the face, a frozen picture in a GTA 6 video (still open, waits for [AUTO-4](ROADMAP.md#auto-4)), a question the preset already answers, a stray frame at a layout change, the same right or wrong sound each time. A new entry needs George's yes, a cause and a test on made-up media.
- <a id="auto-4-built"></a>**AUTO-4, the first four pieces.** Built 24 Dec. **The graphics guide** (`graphics`): the templates the project's preset uses in full (its `kinds`, the style's own for them, those its method names), the rest by name; `query` or `all: true` for more, `own: true` for the rules of writing one. A preset that names none gets every template with its job. From about 9,300 tokens to 4,300 for GTA 6 and 5,100 for Tutorial (estimated from characters). **Retakes** (`fillers`): the run that cuts gives the count and the time removed, and names only what the dry run did not list; sentences said twice are numbered and told once, then only their new times. A new `preset` call or another agent starts afresh. **A mark on a cut word** (`transcript/kept.rs`): a chapter or part moves to the next word kept, and the answer says so; with nothing kept after it, or when it lands on another one, it is left out and named. A graphic moves only within its sentence; anything else is refused with the word to use. **The parts of the video** (`parts.rs`, `commands/parts.rs`, tool `parts` behind `more`, Chapters panel › Parts): a list of parts (myth, mission, step), each with a title, a start and a myth's answers. The preset's `parts` says what a kind gets; only GTA 6 has any, for myths: the swoosh 0.6 s before the cut, the card, a 2 s build-up with a riser, the verdict (the small mark and a colour behind over the full camera, the mark on the game's side when the camera stands beside it, a colour in 9:16), their sounds and a chapter. One undo step. The list is kept in the project with each piece as it was placed: sent again, it leaves what already fits, replaces what nobody touched, keeps what was changed by hand, leaves out what was taken out, and never touches the rest. More graphics a minute than the preset's choice is said, and nothing is dropped for it.
- <a id="check-teaser-built"></a>**`check` and an opening teaser.** Fixed 24 Dec: footage shown in the first 15 s and played again later in its place is a teaser, not a repeat, and the screen and the camera of one moment are told once.
- <a id="mac-19"></a>**MAC-19, connecting Claude Code without its command.** Built 24 Dec: Settings → AI agents → Claude Code has a second box for people with only the Claude app, a text to paste into a Code session that adds the server for them. George tried it on 24 Dec: works.
- <a id="mac-15"></a>**MAC-15, the Mac check on GitHub.** Built 24 Dec: the optional macOS job also builds with `parakeet`, installs the graphics runtime and draws one real graphic (its sheet is the `macos-graphic-sheet` artifact).
- <a id="grd-1-built"></a>**GRD-1, first part:** the camera's colour measured from its own frames. Built 23 Dec (`render/auto_grade.rs`). About 24 small frames over every camera file; white balance from the densest near-grey colour when it covers 8% of the picture (else left alone, so coloured room lights stay), only as far as keeps the face a skin hue; brightness and contrast from the 1st and 98th percentile of luma, held back so the face's lighter parts stay under 0.68 and black stays above nothing. No face found: at most half a stop brighter. **Auto** beside "Camera colour" sets the sliders in the style, which every project with that style shares; the `camera_colour` tool (behind `more`) only answers the values. Since 24 Dec it is in the list of background work (`colour`) with its progress, pause and stop, also beside the button. **A clip's own colour, 24 Dec:** `Clip.grade` (edit `setColour`, several clips at once) replaces the style's grade for that clip: camera, screen, B-roll or picture; not graphics. "Own colour" is under More settings of a selected clip and starts from how the clip looks now. **Auto** measures 24 frames of the stretch the clip plays. **Match the main camera** (when a second camera is on the timeline) measures both and adds the difference to the main camera's look; the main camera is the one that plays longest. Two made-up cameras end up under a third as far apart as before; no real second camera was tried. The `camera_colour` tool takes `clipId` and `matchCamera` and answers a ready `setColour` edit. A file handed to another editor (Premiere) does not carry it. Closed 24 Dec: George tried Auto on his own camera and his face looks natural.
- <a id="loop-1"></a>**LOOP-1:** Use accepted/rejected proposals, restored cuts and redone graphics to propose improvements to methods, styles and templates. User accepts each change; no hidden learning. 21 Nov, first part (`corrections.rs`): `proposals_list` `corrections: true` counts what the user did with the agent's work on a project (cut items accepted and rejected by kind with examples, timeline edits turned down, actions undone, their own steps since: time put back, graphic files, zooms, layouts), and the skill sends a repeated correction to `propose_rule` for the user to accept.
- <a id="cost-3"></a>**COST-3:** Cheaper narrow reviewers, retained only if EVAL-1 quality holds. 28 Nov: the default AI model is now `gpt-6-luna`, a quarter of `gpt-4.1-mini`'s price. On the portable Greek case it missed 1–2 of 19 cuts with no wrong ones, against 8–12 misses for the old default ([measured](#speech-review-evaluation)). It is also the model the English cases were measured with.
- <a id="ver-1"></a>**VER-1:** Repeat Windows bridge-to-export verification on macOS. Closed 24 Dec with [MAC-8](#mac-8-built) and [MAC-13](#mac-13-built). 28 Nov, the part CI can do: `scripts/bridge-export-check.sh` runs in the macOS CI job (and the same on Linux). An agent's calls go through `aeroedits --mcp-stdio` to `aeroedits serve` over the macOS socket: handshake, tool list, `create` from the smoke recording, `status`, `export` and `export_status`. ffprobe then checks the MP4 (6 s, picture and sound); the file and logs are kept as the `macos-bridge-check` artifact.
- <a id="pub-1"></a>**PUB-1:** Generated thumbnails. Built 20 Nov (`publish/generate.rs`): Export page "Draw it" and `publish op: thumbnail` with `brief` draw one in the project's style (colours, `thumbnail` rules, references marked `thumbnail`) with an OpenRouter image model (about 4 cents), cut to 16:9 at 1280×720 JPEG, flagged when flat at 160 px. A style's thumbnail look is `Style.thumbnail` (rules) and its references marked `thumbnail`; Broadsheet has rules, no style has example thumbnails yet. Reworked 9 Dec: the photo library (`photo_library.rs`, `<config>/photos/` with `photos.json`: id, file, label) holds the user's own pictures (faces, products, screens); the Export page's "Photos to put in it" adds, picks (at most 4) and removes them, and agents use `library kind: photo` (list/show as a board, save with `file` and `note`, remove) and `publish` `photos`. Picked photos go to the image model first, each named by its label in the prompt ("keep a face exactly theirs"), the style's thumbnail references after them. Every picture prompt (thumbnails and `library` image draw) is first rewritten by the text model in the AI review settings (`generate::Improved`, JSON `{prompt}`, at most 200 words, keeps quoted words and facts); its cost joins the picture's, and the result notes say the prompt sent. With no text model set up, or when it fails, the prompt goes as written and the note says why. 14 Dec: a thumbnail from a frame (of the edit or an export) is drawn at the picture's own size, at most 1920 on its long side, so a short's is 1080×1920 (it was blown up to 1920×3412); one over 2 MB shrinks within 1920×1080, or 1080×1920 when it stands.
- <a id="pub-3-built"></a>**PUB-3:** The Thumbnails page. Built 26 Dec. Checked on the real key by `live_thumbnail` (paid, about 5 cents): a character, a tower and a made-up advert as the style, named @1, @2 and @3, came out each in its place, with none of the advert's words or its face ([left](ROADMAP.md#pub-3)). The section `thumbnails` (`components/thumbnails/`, `thumbnailStore`, `commands/thumbnails.rs`) is about the open video's own thumbnail; a short shows a frame. **Pictures** (`publish/drawings.rs`): everything drawn, changed, taken from the edit or picked from a file is kept in the project's `publish/drawings/` with what it was asked for and its cost, named by its digest. Keeping or looking at one never makes it the thumbnail; "Use this one" does, with Undo. A thumbnail set on the Export page or by an agent joins them (`adopt`), so none is lost. A removed one can be put back until the next is removed; the one in use can't be removed. **The page** (redone 26 Dec: George asked for subject, style and several results, in a simple page): on the left what goes in, in order (Subject, Style, Idea, how many), on the right what came out: one large, and all of them at the size a phone shows, which is the check that they read. The library opens over the page from the slot it is for (`PicturePicker`). **Its parts** (26 Dec, tabs; all but Make written without a build: the front end is type-checked and tested, the Rust is not compiled yet): *Make* is the above. In Make, *Layout* takes a sketch (`SketchPad`, `lib/sketch.ts`): boxes for the picked people and things, the words and anything named, moved and sized, with a pen over them; it shows the plan with the real pictures and words, and at phone size. It is sent as one plain picture whose boxes are marked "picture 1" and "words" (`sketchImage`), last (`Ask::sketch`), so no `@` number changes and it has none itself; its role says where the text and the sketch differ the sketch is right, a copied style then gives no layout, and several drawings differ in light and moment, not in composition (`SKETCHED`). *Refine* (`RefineView`) changes one picture step by step: a thumbnail of the video, one of the library or a file. Each change is a new picture; the steps stand under it to compare or go on from (`stepsTo` reads them back from `about.from` and `about.fromPhoto`). A library thumbnail changed (`DrawAsk.from_photo`) gives a thumbnail of this video; a person or thing keeps its shape and gives a new one in the library (`photo_change`). It takes its own pictures, not those of Make. *Character* (`CharacterTab`, `photo_sheet`) makes a character sheet: 1 to 6 pictures of one character in, one 16:9 picture out, five views on plain gray (a face close-up, then the full body from the front, in 3/4, from the side and from the back; `VIEWS`). One drawing, not five, so the views match each other. It is a library picture with `Photo.sheet` (the name); as a subject the image model is told it is one person seen several times, to show once (`Photo::told`), and a changed one stays a sheet. "Add to the cast" gives it to the character of that name in Settings, Characters, as a look reference (`character_from_sheet`). *Grab* (`GrabView`) gets the thumbnails of the YouTube links pasted, at the largest size there is, into the library as looks (`photo_add_link`, free). A channel's link (`@name`, `/channel/UC…`, `/c/…`, `/user/…`; `isChannelLink`) lists its latest videos instead, shorts and live streams left out (`photo_channel`, `photo_library::channel`: the page names the channel's id, YouTube's free feed of its `UULF` uploads list gives 15 videos with title, day and views; with a `SOCS` cookie so Europe gets the page and not the cookie question). The user picks which to keep; they come in as looks with the channel's name as their topic, so the gallery's search finds them. Checked on real channels 26 Dec (by handle, by id, a gaming one). *Gallery* (`GalleryView`) is the whole photo library, for every video: look at one large, copy its style, refine it, save it as a file (`photo_save_as`) or delete it (a second press; the file goes). "Save to the gallery" copies a thumbnail of the video there (`thumbnail_save`). The same thumbnail is kept once (`add_look`). Grab and Gallery work with no video open. **Drawing** (`generate::draw_ask`): words, the idea (empty: from the title), library pictures and 1 to 3 at once, each composed differently (`VERSIONS`); an edit makes a new one and goes as written. **One number for each picture:** `Ask::sent` fixes the order (the thumbnail being edited, subjects, styles; the page's `numbered` is the same order), the user writes `@2`, the image model reads "picture 2" (`by_number`), and `request_body` puts "Picture 2:" right before that picture. What each one is for (`Ask::roles`) is added after any rewriting, so the text model can't mix it up. The page keeps `@2` on its picture when others are picked or left out (`keepReferences`), and a number with no picture is refused before anything is sent. "Improve" (`improve_brief`) has the text model rewrite the request in its box, seeing the same pictures by the same numbers (`complete_json_seeing`; a model that takes no pictures gets the list only), to read, edit or put back; a request improved there is sent as it stands (`asWritten`). The price is on every button (`PRICE_USD`). A stopped drawing is not sent; one already sent is paid for, so it is kept, also when another project is open by then. **The library** (`photo_library.rs`): `Photo.kind` is `thing` (put in as it looks, 4 at most) or `look` (its style is copied in place of the project's, never its words or faces, 3 at most), with a `topic` to search by; a look also comes from a YouTube link (`add_link`), and a thing can be changed with words into a new one.
- <a id="gam-1-built"></a>**GAM-1:** Gameplay clip formats. Built 12 Dec. `clips` pieces (and `create`) take edited time (`fromUs`/`toUs`) as well as words, for play with no speech. `op: frame` with `clip` (and `piece`) sets `focusX`/`focusY` (0-1 on the picture) and `zoom` (1-3) on its screen and overlay clips (`ShortLayout.screenClips`, by clip id; it replaces the short's zoom, pan and following there, and applies even where the screen is fitted), to keep a HUD out of 9:16. A new clip starts with no framing of its own, since framing is by clip id (GAP-049), and `check` does not call a copy played slower repeated footage (GAP-050). George, 24 Dec: framing works; the slow replay of a clip's end had no value and is gone from the panel and the tool. `op: stack` makes a clip of two pieces lined up on `alignUs`, for as long as both last: each piece's screen pictures on an overlay track of their own with the new `Fit::Top` / `Fit::Bottom` (each fills its half, cover-cut, framing honoured; `Scene::push_overlay_in`), the top piece's sound (`shorts::stack_sequence`). `graphic_add` with `short` (a clip) places graphics on the clip's own timeline (`project_clip_graphics_add_impl`, via `under_take::put`). New `rank` template (#5 to #1, a bar that fills toward #1); myth tests use `verdict`. The Clips method has the formats (stunt attempts, two at once, myth test, ranking) and never offers a highlight scan. In the Clips tab (13 Dec), a clip's Look panel has Framing (across, down, zoom; Reset) and Stack with… (a clip or piece for each half, a moment in each to line up) sections; framing works on the whole clip or one piece. They call `project_clip_frame` and `project_clip_stack`, which share `shorts::frame_clip` and `stacked_clip` with the `clips` tool. 14 Dec: `clips` list says, on each clip's own timeline, where it is framed by hand, and for a stacked clip where its bottom half is in the video. **After George watched two clips (24 Dec):** a gathered clip counts its own myths (any graphic label like "Myth #6" becomes 1, 2, 3 in the clip's order: `create`, `add`, `arrange`, or `op: number`), and `graphic_set` with a clip as `short` changes or removes a graphic there only, both on copies (`commands/clip_graphics.rs`), so the video keeps its own. In shorts and clips captions give way to every graphic of 0.8 s or more (`graphics::render::caption_free_ranges`). A piece that ends or starts within 10 ms of a cut is trimmed to it (`shorts::without_slivers`; it left a black frame). While a game hides the pointer the narrow view stays in the middle instead of following it (`reframe.rs`; the hidden pointer lay in a corner and took the view off the character). A clip can mix recordings: each piece names its own when it is not the clip's (`ShortPiece.media`). A piece may start or end on a word kept only in part, and a refusal names the word that was cut. `check` tells a hole in the picture from 1 ms, and `fix` works on a clip for what its own timeline can take. The storyboard reads the voice of every recording. 25 Dec: `op: trim` with `piece` changes one piece only (inside what it played the clip's own cuts and framing stay, anything more comes from the video), and `add` with `piece` puts a new one in between; layout sections are picked in every recording the clip plays.
- <a id="rec-1-built"></a>**REC-1, an edit of any number of recordings.** Built 25 Dec. George: "Recordings might be over 5-6."
  - **One reader** (`transcript/speech.rs`, `Speech::read`): the speech of a timeline is every sound it plays as speech, each a `Voice` with its transcript and its clock. `words()` is all kept words in the order they play, `kept()` the same by voice, so two people talking at once stay two sentences. `stream` narrows a pass to one sound. With nobody's microphone on the timeline it is the first transcribed sound.
  - **One name for a word:** ids repeat between recordings, so with several voices a word is `<asset>.<stream>:w-12`, in every answer and every argument. The second word of a stretch needs no sound of its own (`rec-1.mic:w-3..w-9`). A bare id still works while it fits one voice; one that fits several is refused with the choices.
  - **What reads it:** `transcript_get`, `fillers` (one list, one undo step), `silence` gaps, `chapters`, `clips` (`create`, `add`, `range`, `trim`, `find`, `lively`, the hook), `check` `retention`, `parts`, `plan`, `propose_cuts` (each cut keeps its own sound and word stamp, so one batch cuts in several), `propose_edit`, `transcript_fix`, `atWord` of graphics, stickers and effects, the storyboard and `timeline_view`. `transcribe` and `mouth_noises` go through every recording heard. `fillers_review` reads one recording after another and knows by the `stamp` whose cuts it gets. `check`'s blips and words said twice, and the list of cuts to hear (`joins`), count every voice's cuts. A stretch by time over several recordings becomes a piece of each. Layouts are picked in every recording with a camera; only what opens gets the opening shot.
  - **Kept that way** by `mcp/any_recordings_tests.rs`: six recordings in mixed order with something planted in each, and a test that fails when a file starts reading a single transcript (`one_transcript.txt` counts the places that may).
  - **On a copy of the GTA 6 edit** each pass found things in both parts. Six recordings of an hour (54,000 words) are read in about 0.1 s.
- <a id="gam-3-built"></a>**GAM-3:** Gaming preset and mute only me. Built 12 Dec: the built-in `Gaming` preset (story gameplay walkthroughs, `methods/gaming.md`) sets the screen to the whole frame, captions off, hard layout cuts, and its choices say no zooms, no graphics and chapters; Tutorial is unchanged. The cleanup setting `muteOnly` (Cleanup panel, "Mute me instead of cut"; off by default) makes every cutting pass on the video (silence, gaps, fillers, retakes) mute only the microphones over its ranges (`speech_mutes`, `add_mutes`: one undo step, in each mic's own time) instead of cutting every track; picture, game sound and length stay, and the agent's answer says so. A short's take is still cut. `transcribe` lists words that mix alphabets, or Cyrillic words in mostly Greek or Latin speech (`language::mixed_alphabet_words`), as likely mishearings to fix, never to cut.
- <a id="gam-6-built"></a>**GAM-6:** What an agent that sees and hears gets. Built 12 Dec. `storyboard` tile lines (and each `board` image line, and `timeline_view`'s answer) add the stretch's clicks, keys and scrolls from the recorder's telemetry, the game sound's level (mean and peak dB, from the waveform of the first Background sound; a short's or clip's on its own timeline since 14 Dec) and what the game says (the first transcribed Background sound, spans joined across gaps under 1.5 s). `timeline_view` `slice: video|sound` renders its range, 20 s at most, as it will export: a 640x360 15 fps MP4 with sound or a WAV, in the "AeroEdits samples" temporary folder (`frames::slice`, sharing the range cut with `sample_clip`). The skill's Looking at the edit and the Gaming method say slices settle only a stretch in doubt, never a whole recording. 14 Dec: a tile line also names the hits starting in it (`hits: shake, pop "NO WAY", snap zoom`: whole-frame effects, freeze frames, sound effects and pop words), so a high-energy edit's storyboard shows where its moments are hit.
- <a id="gam-4-built"></a>**GAM-4:** Gaming layouts and captions. Built 12 Dec. (1) A `quiet` pick rule (`layouts` setting `pick.quiet`, `quietMinMs` default 4 s; Layouts › Rules, "Camera only while I talk (games)"): screen only wherever the speaker is silent that long, so the facecam shows only while they talk; it reads speech even with "only while I'm talking" off, and the screen still wins over the camera. The Gaming preset turns it on (rest off) and its method picks with it when there is a camera. (2) A `blur` background type (Style › Background, "Blurred screen"): the screen itself, cover-fitted, in blocks a 24th of the canvas and a third darker, fills what a fitted screen leaves instead of bars (`Scene::blurred_fill`, drawn as background so it never tilts or zooms; `gpu_cpu_blur_background_within_tolerance`). (3) Captions: `minOnScreenMs` (0 to 3000, off by default, 800 in Gaming) joins a caption to the next one when that starts sooner, else holds it into the pause; `clearCamera` (on by default) moves a caption off the camera wherever this moment's layout puts it, beside it when there is room, else above or below, moving with layout changes (`captions::clear_of_camera`); a camera over half the frame is left alone. Layout sections were already anchored in source time, so they follow cuts (LAY-1 tests). (4) Counts (13 Dec): each caption carries `CueCounts` (`split`, `joined`: where the hand marks change the grouping against the same words grouped without them; `held`: short captions joined in by `minOnScreenMs`; `hidden`: heard words hidden), summed on the caption track (lane header "12 shown · 1 split · 3 held", sentences in its tooltip and each caption's) and in the `captions` list; a caption edit answers with what changed on screen (`caption_changes`, before against after) and names asked splits or joins that changed nothing. `minOnScreenMs` no longer joins across a break made by hand. (5) Looks (13 Dec), in `style::Style` `captions`: `outlineWidth` (0.5 to 3 times the usual outline; 3 is a thick sticker edge), a `highlight` caption style ("Word colour": the whole caption shows and the word being said turns `activeColor`, default `#FACC15`, fading over 60 ms at each end; it does not grow, which would eat the space between words), and caption `position` `layout` (project setting): over the mouth (62% down the camera) wherever this moment's layout is the camera alone (over half the frame), else at the bottom, moving with layout changes (`captions::over_mouth`; shorts keep their own spots). Tests: `each_caption_look_differs_at_16x9_and_9x16`, `by_layout_a_caption_sits_over_the_mouth_of_a_camera_alone`; `AEROEDITS_CAPTION_LOOKS=<png> cargo test --lib caption_looks_sheet -- --ignored` draws the looks side by side at 16:9 and 9:16.
- <a id="gam-5-built"></a>**GAM-5:** Antigravity as a third agent app. Built 12 Dec: the Agents dialog connects Antigravity like Claude and Codex (`aeroedits --mcp-stdio` written to `mcp_config.json` in `~/.gemini/antigravity`, or `~/.gemini/config` when that one already has the file; `ANTIGRAVITY_HOME` overrides) and installs the skill to `~/.agents/skills` (or a `skills` folder under those two).
- <a id="ret-1-built"></a>**RET-1:** The goal, said once. Built 13 Dec: `mcp/skill/rules.md` opens with "The goal" (edit like a professional editor whose goal is that viewers watch to the end: the first 15 s show what the viewer gets, no dead air, repeats or tangents, something changes on screen every few seconds, each part ends on its payoff, never cut a step, a result or the game moment; the user's rules and the preset win). The Tutorial method adds "show the result first; never cut a step", the Gaming method "dead time out; the action and its payoff kept".
- <a id="hyp-2-built"></a>**HYP-2:** Snap zoom, shake and flash. Built 13 Dec. Three more `effects` kinds (`EffectKind::SnapZoom`, `Shake`, `Flash`; settings in `ScreenEffect.hype`), timed on the screen recording's clock like FX-2's, that move or cover the whole frame: everything drawn before the captions (screen, camera, overlays, badges, a short's graphics over its screen) moves, while captions and graphics over everything stay still. A snap zoom (`amount` 1.1-1.6x, default 1.3) punches in on the middle of its `box` or on the camera (`face`: the camera picture's middle, which is framed on the face), brought toward the frame's middle only as far as no edge shows; it is reached in `frames` (0-3 of 30 a second, default 1: frame i shows (i+1)/(frames+1) of it), held, then snapped back or eased out over 0.25 s (`easeOut`). A shake (`amount` 0.1-1, at most 4% of the height at 1; `decay` 0-1, default 0.6) follows smooth noise at 18 steps a second seeded by the effect's id (FNV-1a), so the preview and export draw the same path at any frame rate; it zooms in just enough that no edge shows. A flash (`color`, default white; `amount` its opacity, default 0.9) starts at full and fades as the square of the time left; it goes over the moved frame and under the captions. Defaults: 0.8, 0.5 and 0.25 s. The move is `Layer.view` (`effects::FrameView`, a scale and shift after any tilt): the GPU applies it to each quad's corners, the CPU path maps each pixel back through it (`layer_pixels`), so effects, shadows and rounded corners move with their layers (`gpu_cpu_snap_zoom_shake_and_flash_within_tolerance`, with a tilted screen too). The flash is a solid layer (`Scene::push_flash`). Smoke: `smoke::smoke_snap_zoom_shake_and_flash` (one of each; the flash frame's mean level against a plain one).
- <a id="hyp-1-built"></a>**HYP-1:** Moment finder pass. Built 13 Dec: `moments` (behind `more`) `op: find` lists the edit's jokes, fails, wins, shocks and reactions, each with its beat in edited time, a strength 0-1 and its reasons, and keeps them in the project as `moments.json`; `op: list` (the default) reads them. Signals (`moments.rs`): CLIP-2's loud lines and reaction phrases (a phrase names the kind: "oh no" a fail, "let's go" a win), game loudness spikes above the game sound's median (`scan_secondary_game_moments` now also gives each spike's onset and peak, and sudden quiet: 2 s at the normal level, then 1 s at least 25 dB under), laughter, screams and cheering the transcript tagged (in English or Greek), and one AI request (`ai/moments.rs`) over the kept lines cut as CLIP-2 cuts them, when a key is set (`ai: false` skips it; recorded in `spend.json` as "Moments"). Signals within 1 s or on one line are one moment; its beat is the most exact signal's (a sound's onset, then laughter or the AI's line, a joke at the line's end); each extra signal, and a key or mouse burst at the beat, adds 0.1 strength. Input bursts alone are not moments: gameplay is input all the time. A cut (any change to a clip's place, source or speed) deletes the file; `status` says "Moments: 2 jokes, 4 shocks... found in this edit" while they stand. Acceptance test: a made-up 3 minute gameplay take with ten planted moments finds all ten within 0.5 s with the right kind and no extra. **On a real GTA 6 edit, 24 Dec** (5:23, two recordings, no AI): 4 of 14 moments were right; 9 were a loud engine or a lift door, and nothing he said in Greek or in the second recording was heard. Now every recording's speech is read, Greek reactions are known (`lively.rs` `PHRASES`, compared without accents) and marked where they are said, and a game sound with no key press and no reaction up to 2.5 s after it is `unsure`: listed apart, left out by the hype pass. The same edit again: 16 moments, none only an engine or a door, 8 game sounds set aside (the roof at 4:26 with them); four are only him talking louder. The key press rule comes from this one edit. **On a second gameplay video, 25 Dec** (the 10 Dec recording, 13 min of story play, no AI): read from the words only, not watched. Of the lines in both videos that were only 4 dB louder, five of six were plain talk, and from 4.5 dB up most were not. So a line that is only louder is a moment from 4.5 dB (`LOUD_ALONE_DB`); under it, it still backs a reaction, a game sound or a key press. `check` no longer calls words people say in pairs ("πω πω", "ώπα ώπα", "no no") a word said twice at a cut (`SAID_IN_PAIRS`). The time given for drawing graphics is worked out from the middle one of the last 15 renders, so a few on a busy computer no longer count.

- <a id="hyp-3-built"></a>**HYP-3:** Hype pass. Built 13 Dec (`hype.rs`): `moments` `op: hype` turns the kept HYP-1 moments into one proposed batch (`Change::Hype`, kind `hype` in the Agent panel; autopilot accepts it) that is one undo step ("Hype pass") and replaces what the pass placed before (its "Hype" sound track, effects `hype-N`, pop words `hype-pop-N`). Each moment, strongest first, gets a library sound by kind and strength (tags: a strong shock `boom` else `impact`, a fail `thud`, a win `success` else `pop`, a joke `pop`, a reaction `punch` else `hit`; sounds over 2.5 s are not hits; taken in turn), a shake (shock, fail) or snap zoom (win, joke, reaction; on the face when a camera plays) sized by strength, and a pop word ("NO WAY", "OOF", "LET'S GO", "LOL", "WOW"...) when 0.75 or stronger and 6 s after the last one (a kind's words take turns among its pops, not its hits: 14 Dec, the G5 dogfood had four "WHAT?!" in a row). At most the style's `sound.perMinute` in each minute of the edit and `sound.gapS` apart (new `Style.sound` numbers, 6 and 1.5 s by default; graphic cues use them too). None inside a graphic clip; a zoom or shake ends at the clip it starts on and goes when less than 0.3 s is left before a cut. Each sound's loudest moment lands on its beat (`sound_library::place_hits`, shared with graphic cues); the track ducks 8 dB under speech. Sound effect clips no longer change the moments' stamp, so placing them keeps `moments.json`. Tests: `hype::tests` (HYP-1's ten planted moments at 12 a minute are all hit but the one inside a card; a denser take of about 20 a minute holds 10-14 in each minute, none under 1.5 s apart, no shake across the cut), `mcp::moments::tests::hype_proposes_one_batch_and_again_replaces_it`; smoke: `smoke::smoke_hype_pass` (three hits on a quiet take, each sound loudest on its beat; the shake, pop word and snap zoom in the frames). HYP-5 sets them in its style. 14 Dec: the Style panel's "Sound hits" section sets both (1-30 a minute, 0.5-10 s), and the Styles page lists them under Sounds. 14 Dec, the HYP-6 kinds (numbers are named guesses in `hype.rs` until HYP-7): the strongest shock or fail (0.85 or more, one a minute) with a screen playing gets a 1.5 s freeze (no box: moments have no place yet; it ends at a cut, gone under 0.75 s); a win of 0.8 or more with a music lane under it gets a 1 s music drop ending on its beat, its sound becoming `hit-boom` (`effects::DROP_HIT`, shared with the `effects` tool; one drop every 30 s); a joke or reaction whose beat lands on a transcribed word (playing there or starting within 0.3 s, at least 0.12 s long) gets echo, then pitch up, in turn, one every 20 s. All ride on the kept hits, so the density caps hold; effect ids are `hype-N` across all kinds. With no screen or camera picture anywhere in the edit (a faceless narration) moments inside graphics are hit too, and only sounds and sound effects go on, anchored on the speech (`effects::anchor_sound`; `effects::checked` now lets a sound kind sit on media with no picture). An extra that no longer fits the edit when accepted is left out rather than failing the batch. Tests: `the_planted_take_gets_one_freeze_and_voice_effects_on_its_words`, `a_narration_with_no_screen_gets_sounds_and_no_visuals`; `smoke_hype_pass` now shows the shock's freeze (the 1.5 s frame holds the recording's 1.0 s picture).
- <a id="ret-2-built"></a>**RET-2:** The retention review. Built 13 Dec: `check` with `retention: true` (`ai/retention.rs`) sends the edited transcript lines and the edit's pace (length, words and changes on screen a minute, pauses of 2 s or more, stretches of 20 s or more with no new shot, graphic or zoom) to the user's AI provider in one request. The model names at most five places a viewer may leave (slow opening, no hook in 15 s, nothing changing, tangent, repeat), each with a fix; the app keeps those whose lines and fix make sense (no overlaps, one hook of 2-15 s, cuts at most half the video). The fixes are one `Edits` batch the user accepts (autopilot too): the hook's lines copied to the start (split, duplicate, move to 0 on the magnetic timeline), the cuts as one ripple delete, and zooms (1.3x, following the mouse), which `Change::Edits` now carries as `zooms` on source time. Spend is recorded as "Retention review"; on `openai/gpt-4.1-mini` a 10-minute video costs about $0.002.
- <a id="hyp-4-built"></a>**HYP-4:** Pop words, fast. Built 13 Dec (`captions/pop.rs`): short punch words ("NO WAY", "+1 STAR", at most 24 characters, in capitals) kept on the document (`popWords`), anchored in a recording's time like markers, so they follow cuts and come along into a short. Drawn by the caption renderer once per word in the style's caption typeface and weight, letters in its accent with a dark outline, 9% of the canvas' short side; no HyperFrames render. Each bounces in on a damped spring (from 20% to about 125% and back to its size in about 0.4 s), stays 1.2 s and fades out, drawn as a scaled caption layer (GPU and CPU paths unchanged). It sits centred at 30% of the height, moved off the camera layer with the captions' `clear_of_camera`, and at 9:16 kept inside the platform bars (`mcp::graphic_checks` bands); none where a graphic fills the frame. By hand: `captions` `pop` (`text`, `atUs` or `atWord`) and `unpop` (ids), one undo step; the caption list ends with them. The hype pass adds its own (ids `hype-pop-N`). Tests: `captions::pop` and `pop_words_bounce_in_off_the_camera_at_16_9_and_9_16` (`POP_WORDS_FRAMES=<dir>` keeps the frames); smoke: `smoke::smoke_pop_words` (three words at 16:9, the settled one found by its accent pixels). No UI yet. 24 Dec: the hype pass writes them in Greek when a third of the speech is Greek (`spoken_in_greek`).
- <a id="hyp-5-built"></a>**HYP-5:** (Gone since [KIT-14](#kit-14-built): GTA 6 has its numbers now.) High-energy preset and style. Built 13 Dec. A built-in preset "High energy" (`preset::HIGH_ENERGY`, method `preset/methods/high-energy.md`) from Gaming: tight mouth-noise and gap passes, captions on (3 words, 600 ms at least), faster camera punch-ins (the `rest` pick after 2 s of resting hands while talking, game keys counted but not the mouse moving, `paced` at 6 shots a minute, so a long rest goes on as a 1.4x punch-in; the game alone after 3 s of quiet), no mouse zooms, a music bed (choices `music`, query "energetic"), then `moments` `op: find` and `op: hype` after the last cut (choices `moments`, `ai`). The app's own Run (`first_steps::plan`) adds the two moment steps after the cleanup, with the AI pass only when online steps are allowed and a key is set. Its style "High energy" (`style::HIGH_ENERGY`): Pop captions, weight 800, emphasis words 1.3x, outline 2x, and the hype density `sound.perMinute` 12, `sound.gapS` 1.0 s. All numbers are guesses from editing guides until HYP-7. Tests: `preset::tests::high_energy_is_gaming_quicker_with_its_style_and_the_hype_passes`, `mcp::first_steps::tests::high_energy_finds_the_moments_after_the_last_cut_then_hypes_them`.
- <a id="hyp-6-built"></a>**HYP-6:** Freeze frame, music drop, voice effects and bleep. Built 13 Dec. Five more `effects` kinds, timed on the screen recording's clock like HYP-2's, so the hype pass can propose each as an effect. A freeze (`EffectKind::Freeze`, 1.5 s by default) holds the picture of its first moment: `scene_at` decodes the screen, the camera and the cursor that far back (`effects::freeze_at`) while captions, graphics and the sound play on, and snap zooms, shakes and flashes keep their own time; a box makes it a spotlight (eased in and out, `amount` as a spotlight's). With `arrow` (14 Dec, `Hype::arrow`, kept only with a box) a thick amber arrow with a dark outline points at the box's corner from the side with the most room, sliding and fading in with the spotlight; `Scene::push_arrow` draws it on the CPU as a picture of its own, so both compositors show it as any layer (`a_freeze_arrow_points_at_its_box_from_the_most_room`, `gpu_cpu_freeze_arrow_within_tolerance`). The four sound kinds (`EffectKind::sound()`, no box) are applied by the mixer (`media/audio.rs`) to the clips playing that recording: a music drop (1 s) silences music lanes over its stretch on the timeline (30 ms out, 5 ms back in) and the `effects` tool places the library's `hit-boom` where it ends, as a clip of its own, one undo step; a bleep silences every lane of that recording over the word and adds a 1 kHz tone (about -10 dBFS, 5 ms edges); pitch up (`amount` 1.2-2x, default 1.5) silences the word on the speech lane and plays it on a span of its own, grains of 30 ms each read `pitch` times faster and lined up with the grain before (the stretch's `best_shift`), worked out from the word's start on every read so any chunk is the same; echo (`amount` 0.2-0.7, default 0.5) adds three repeats 0.18 s apart, each `amount` times the one before, as spans of their own. With `atWord` the sound kinds last to the word's end. On a clip played faster or slower (14 Dec) the word and its echoes play at the clip's speed: the pitched word's grains sit `speed` times further apart in its sound, the echoes are stretched as the clip is (`voice_effects_follow_a_sped_clip`: an octave up at 2x keeping the clip's pace, echoes 0.1 s long at 0.5 and 0.25 of the word). With no screen recording playing (a faceless narration, a camera-only take) a sound effect anchors on the speech playing there, on its clock (`effects::anchor_sound`; `a_bleep_on_a_narration_with_no_picture_plays`). Smoke: `smoke::smoke_freeze_music_drop_voice_and_bleep` (each checked by tone levels; the freeze by two of its frames being the same and its arrow by its colour beside the box).
- <a id="gta-1-built"></a>**GTA-1:** GTA 6 style and preset, beta. Built 20 Dec from the five channels studied with `video_research` (their notes in the research folder). Style `GTA 6` (`style::GTA6`, palette part `gta6`: red to orange, near-black ink, green for confirmed; type `bold`, motion `kinetic`; captions of 4 to 5 words, white with a heavy outline and the word being said in gold, always centred, no commas or full stops (`CaptionSettings.punctuation`); square picture corners; the camera in torn cyan paper) and preset `GTA 6` (`preset::GTA6`, its own values and choices since [KIT-14](#kit-14-built), graphics on, 10 a minute since 24 Dec, and `pace`; method `methods/gta6.md`: a swoosh wipe, a typed card, a tint and a verdict per myth, words on screen in the video's language, Greek or English). Five templates, the first that come in by themselves (`data-own-entrance` on the root: the gate's cut check then wants the card shown halfway and gone by the last frame instead of whole on the first and last): `myth-card` (an overlay: a crumpled ball unfolds by `clip-path`, the myth typed word by word at the times in `spoken`, which `graphic_add` fills from the transcript as `word@seconds|...` for any graphic declaring it, `graphics::SPOKEN_VARIABLE`; the gate leaves `spoken` out of its other-value check), `myth-verdict` (a stamp, busted or confirmed), `sticker` (a picture or a word), `check-verdict` (a check or cross blinking every two frames, then held) and `swoosh-title` (three curved bands over the whole frame, the last one a sunset with palms and a skyline, the number landing first; put on a cut). Four `effects` kinds, whole-frame like HYP-2's: `tint` (the colour over the frame and thick at its edges, a 96x54 vignette drawn as an alpha overlay, building to its end; red by default), `cam_punch` (the camera and its border drawn bigger about the camera's middle, `Scene::punch_camera`, up in two frames and settling), `backdrop_flash` (the camera's background behind the person, from its matte, one colour, blinking for half a second then held; asks for mattes like `behind_person`). The camera border takes `borderEdge: torn` (`CameraLook`): a generated paper picture with a ragged alpha edge and a faint grain, the same for the same size, reaching 12% of the camera's short side at the widest border; the CPU compositor now blends a camera border's alpha as the GPU always did. `check` with a preset `pace` (`changeEveryS` 4, `quietS` 8 in GTA 6; none in the others) flags stretches with no cut, zoom, effect, clip or layout change (`nothing_changes`) and talk-free stretches to speed up or cut (`quiet_gameplay`). Four sounds made for the app (CC0): `buzzer-wrong`, `chime-right`, `riser-long`, `glitch`. Checked by `a_tint_builds_to_its_end_and_a_camera_punch_settles_back`, `a_camera_punch_grows_the_camera_and_a_tint_reddens_the_edges_most`, `a_torn_border_is_paper_with_a_ragged_edge_round_the_camera`, the GPU parity test, `gaps_count_from_the_start_and_to_the_end` and the graphics gate. 22 Dec: the preset cuts by the speech alone (`silence` gaps for each microphone, no `protect`), so game noise no longer keeps a pause; since 24 Dec Gaming cuts the same way. 22 Dec: four drawn energy effects after a second look at Foltyn's intros, no words in them: `lightning` (bolts strike a point), `flash-cut` (speed lines or a slash, covered at 0.23 s), `energy-burst` (covers and tears open; `play` open for a first frame) and `scratch-hit` (claw marks). Captions can show key lines only (`CaptionSettings.key_lines_only`: lines with an emphasis word; off for shorts and in the transcript); on in the GTA 6 preset since 26 Dec, and `check` warns when it is on and no line is marked. 23 reaction sounds, 15 music tracks and the meme clips (`meme_library.rs`, `commands/memes.rs`, `library` `kind: meme`, the Memes page of Media).
- <a id="gen-1-built"></a>**GEN-1:** Genre part and one script model. Built 14 Dec (`faceless/genre.rs`). A preset's `faceless` part (`Preset.faceless`, `genre::Genre`) is a genre: `story` (`facts`, `research`, `fiction`), `script` (`narrated`, `lines`), `voices` (`narrator`, `cast`), `shotMakers` (names from `graphics`, `still`, `stickman`, `scene3d`, `aivideo`; only graphics and still are built, GEN-3 adds the rest) and `pace` ([shortest, longest] seconds a shot). Faceless long and short carry the explainer (facts, narrated, narrator, graphics and still, 5-8 s), the default. `faceless` `create` takes `preset` (a genre; default the format's explainer) and copies its part into `production.json` (`genre`), so a preset changed later doesn't move a production. The Faceless tab's new-video form has a Genre list (presets with a `faceless` part, the other format's explainer left out; default the format's explainer, shown as Explainer) with the genre's line under it, and passes the pick as `faceless_create`'s `preset`; each production in the list and the open production's panel show its genre in one line (`components/faceless/genre.ts`). The stage list comes from it (`Genre::stages`; stage ids stay): fiction drops research (the script then reads the topic, and `faceless_research` refuses), a cast adds `cast` after the review. A scene keeps `narration` (one line by "narrator") or gives `lines` ([{speaker, text, emotion}]), never both, and may plan `shots` ([{what, characters, camera, seconds}]); `Scene::spoken` is the narration itself for a narrated scene, so the explainer's checks, voice and release checks read exactly what they did. `script::check_in` runs the fact-id, number and title-fact checks only when the story needs research, refuses a speaker other than the narrator in a narrated genre, and notes a shot outside the pace. The cast stage writes `faceless/cast.json` ({voices: {speaker: voice}}) through `faceless` `op: cast` with `voices`, and is done once the review is done and every speaker of the script but the narrator (who reads in the channel's voice unless cast) has a voice; a cast is voiced since GEN-2. `voice`, draft too, refuses before any download while the cast is not done and names who lacks a voice; a cast's take names each speaker's voice, since the agent can't hear the draft's picks. 14 Dec dogfood (fiction short with two library characters and a narrator, draft voice to MP4): the cast asked for a narrator's voice, the draft downloaded Parakeet then said "Review the script first" when the cast was missing, and a fiction production with no script was told to read its research; fixed (`a_fiction_genre_with_a_cast_skips_research_and_needs_a_cast`, `commands::faceless::tests::a_cast_is_asked_for_before_the_voice_downloads_anything`, `mcp::faceless::tests`). A second pass: a preset copied from Faceless short keeps the explainer's method (research, facts), so the guide now puts a "This genre" note before the method for a fiction, lines or cast genre (`Genre::guide_note`: skip stories, research, facts and source tags; write from the topic; lines; cast before voice), which wins where they differ (`mcp::skill::tests::a_fiction_copy_of_the_faceless_short_is_told_its_genre_first`); the length error counts narration and lines. Tests: `faceless::genre::tests` (`a_fiction_genre_with_a_cast_skips_research_and_needs_a_cast`), `faceless::script::tests::narration_is_the_narrators_line_and_fiction_checks_no_facts`, `preset::tests::the_faceless_presets_are_the_explainer_genre`; the explainer's tests pass unchanged.
- <a id="gen-2-built"></a>**GEN-2:** Characters. Built 14 Dec (`character_library.rs`). `library` `kind: character` keeps a series' cast beside the user's other settings (`characters/characters.json`, pictures in `characters/<id>/`): `name` (the speaker its lines are written under; "narrator" is refused), `voice`, `note`, look references (`references`: PNG, JPEG, WebP or SVG files copied in, 12 at most) and `makers`, one free JSON block per shot maker keyed by its name (`stickman`, `scene3d`, `aivideo`...; null drops one), read by that maker in GEN-3. `op: save` makes a character or changes only what is given; list, show (the looks as full paths), remove. `faceless` `op: cast` takes `characters` (library names): each is the speaker of its name in its own voice, copied into `cast.json` (`voices`, plus `characters` speaker → id), so a character changed later doesn't move a production. `voice::make` voices take by take: a scene's lines each in its speaker's voice from the cast (the narrator in the channel's), 0.2 s apart within a scene, the scene padding after; a scene of one line keeps its files (`raw<i>`) and fingerprint, so a narrated production pays for nothing again. `voice.json` gains `cast` (speaker → voice) and each scene of lines its `lines` (speaker, start, end). The draft voice (Kokoro) gives each speaker of a cast its own voice (14 Dec): the narrator `am_michael`, the others one each of four men (`bm_george`, `am_adam`, `am_fenrir`, `bm_lewis`) and four women (`af_heart`, `af_bella`, `bf_emma`, `af_nicole`) (`kokoro::draft_cast`). A speaker whose own voice is a draft voice reads in it; one whose own voice is a known Inworld or ElevenLabs voice (`faceless::voices`, gender and accent) gets one of the same gender, British first for a British voice (`river` and unknown voices count as neither), and these choose before the rest; the rest go by a hash of their name. A taken voice moves to the next free one, so a re-draft keeps each speaker's voice; a fifth man or woman shares a voice rather than read as the other gender, and past eight speakers voices repeat. The cast dogfood's Mara (onyx) had come out `af_bella`. `voice.json` `cast` records the voice each got. Tests: `faceless::kokoro::tests::each_speaker_of_a_cast_gets_their_own_draft_voice`, `the_draft_follows_each_characters_own_voice`, `four_men_and_four_women_get_distinct_draft_voices`. Each speaker is voiced by the model that has their voice (`voices::model_for`), so a cast can mix Will and Inworld. A line's `emotion` goes to a model that takes instructions (Inworld TTS-2: `instructions` "Say it <emotion>."), and only there is it part of the take's fingerprint, so a changed emotion re-voices that line alone; other voices read it plainly and the result counts those lines (14 Dec). Tests: `faceless::voice::tests::the_emotion_is_sent_to_a_voice_that_takes_it` (a local speech server), `a_changed_emotion_voices_only_that_line_again`, `character_library::tests::a_character_is_saved_changed_found_and_removed`, `faceless::voice::tests::two_characters_voice_a_scene_and_a_second_production_reuses_them` (two library characters, a two-line scene, the mock speech gets alloy and onyx, the lines in order in one narration; a second production casts the same characters). Settings › Characters (`CharactersPage.tsx`, `commands/characters.rs`, 14 Dec): the list (name, voice, note, the first look as a thumbnail), New character, and a character's page to change its name (`character_library::rename`, the id and folder stay), voice (a field to type any voice id, with a Voices list under it: `character_voices` lists ElevenLabs' 21 voices on OpenRouter, 13 of Inworld TTS-2 and the free draft's 9, each with its model, gender and accent, from the code in `faceless/voices.rs`, no key or network; typing filters the list; 14 Dec) and note, add look pictures (a file picker) or take one off (`remove_look`, the file too), and Remove with a second click. The maker blocks stay the agent's; the page names the makers that have one. PNG and JPEG are shown made small; WebP and SVG as they are. Tests: `commands::characters::tests::the_characters_page_makes_changes_and_removes_a_character`, `faceless::voices::tests`.
- <a id="gen-3-built"></a>**GEN-3:** Shot-maker contract over today's makers. Built 14 Dec (`faceless/shots.rs`). A `ShotMaker` takes a `ShotSpec` (a script's shot: what, characters, camera, seconds, plus its start and each character's library block for that maker, from the cast) and gives a `VideoGraphic`, the clip `project_graphics_add_impl` places. `graphics` makes the shot's `template` (not `blank` or `picture`) with the shot's `what` in its main text and its other example text cleared, so none of the template's example words show (14 Dec dogfood; `a_graphics_shot_leaves_no_template_example_text`), rewritten after with `graphic_set`; `still` makes the `picture` template with no example label or caption and the FCL-11 depth `push` from the camera (held/still 0, slow 0.5, fast 1.5, else the template's 1); the picture comes in through `library` `kind: image`. Both ignore character blocks. `stickman`, `scene3d` and `aivideo` refuse as not built yet; a maker the genre doesn't list is refused. A shot gains `maker` (default the genre's first) and `template`; the script check refuses a maker the genre doesn't list. `faceless` `op: shots` with `scenes` (default all) places the planned shots back to back from each scene's first word (the first at 0:00), a shot with no seconds taking the middle of the pace, in one undo step. The visuals check reads the genre: no change for longer than 1.5 times its longest shot (the explainer's 8 s keeps the 12 s it had; a style's measured reference, FCL-14, still wins), a shot (not an overlay) under half its shortest (2.5 s for the explainer, a new note), a graphic by a maker it doesn't list (a `picture` graphic is a still, the rest graphics). Tests: `faceless::shots::tests` (`graphics_and_still_makers_give_clips_for_shot_specs`, `a_scenes_shots_go_back_to_back_from_where_it_is_said`, `an_unbuilt_or_unlisted_maker_is_refused`, `the_pace_check_comes_from_the_genre`), `faceless::visuals::tests::the_genres_pace_and_makers_are_checked`.
- <a id="gta-2-greek-built"></a>**GTA-2, Greek text in every graphic.** Built 24 Dec. All 47 built-in graphics that show words were drawn with real Greek (`test/fixtures/greek-graphics.json`) in 16:9 and 9:16 in the App type, and a part of them in Bold and Broadsheet: no missing accents or wrong letters. Fixed: a long word split over two lines ("Ανακεφαλαίωσ/η") now shrinks, with the texts like it, down to half size (`keepWords` in `graphics/motion.js`); "Up next", "Step 3 of 5" and "3 of 5" are Greek on a Greek page; month names under a chart shrink together before they touch; in 9:16 `this-or-that`'s VS no longer covers a label and `app-click`'s result no longer covers its text; `follow`'s tick keeps clear of the words. The renderer's own sans has no Greek at weights 400, 700 and 900 and fell to another font there, so a Greek page asks for 401, 701 and 899 (`greek_weights` in `graphics/render.rs`). Built-in Greek words in a template are written as `\u` escapes, or every render would count as Greek. Newsreader (Broadsheet's title font) has no Greek: those titles show in the sans. To look again: `KIT4_VARS=<that file> KIT4_TYPE=<type part>` with the ignored test `template_stills_real`. **Pace, 24 Dec:** George's own GTA 6 edit has about 10 graphics and 13 sounds a minute and feels right to him, so the preset aims for 10 graphics (it was 3), as a guide and not a limit.
- <a id="kit-14-built"></a>**KIT-14, part 1:** Fewer things to look through. Built 24 Dec. Each built-in graphic is in one group (`Template::group`: teaching, gaming or overlay). The Graphics page opens on what the project's preset uses (the graphics its `kinds` name), with "All" for the rest under group headings, and "Mine"; a preset that names none opens on All. Overlays keep their own page. The High energy preset and style are gone: what GTA 6 took from them is written in `preset::gta6`, and `gta_6_is_what_it_was_on_the_high_energy_preset` compares its values, choices and style with how they were (`test/fixtures/gta6-preset.json`; a wanted change to GTA 6 changes that file too). What else nothing uses is [listed in the roadmap](ROADMAP.md#kit-14-list).
- <a id="kit-14-part-2"></a>**KIT-14, part 2:** Broadsheet is gone. Built 25 Dec: the style, its type part and its palette, and the palette `slate` (no style used it; its teal is close to Afterglow's green). Both Faceless presets wear Afterglow. A project, preset or saved style naming a style or part that is gone takes App's (`a_style_or_part_that_is_gone_falls_back_to_app`). The ink pictures stay, under the look name `broadsheet`: 245 subjects the four sets of 60 do not have. A faceless video keeps them in any style (`image_library::look_of`). **Seen** 25 Dec: the saved production `apple-halo-robot` rendered in Afterglow, its glow rising through the video, and an ink picture on its pale card. Its graphics were copies from before KIT-4, which follow no style, so the saved production now has today's. **Kept on purpose**, though no preset names them: the nine overlays, `rank`, `arrow`, `app-click`, `device`, `shortcut` and `timeline-cut` (each does something no other does), `blank` (hidden, the start for a graphic written by hand), the grounds `dot-grid` and `glow`, and the four picture sets of 60, one for each kind of look.
- <a id="sty-2-built"></a>**STY-2 / KIT-5, two styles for long explainers.** Built 25 Dec, and George said yes to all three looks (Afterglow in green and orange, Workbench) the same day ([where the ideas come from](style-references.md#suggested-styles-our-own-blends)).
  - **Afterglow** (dark, green) and **Afterglow Orange:** Inter with one slanted Newsreader word, near-black, a glow from below. A style can be made for one colour set (`Style::color_set`): these are dark in every project. The marked word (`AeroMotion.marked`, `CaptionLook::marked`) is Newsreader for Latin letters; Newsreader has no Greek, so a Greek word keeps Inter, slanted. Own graphics: `glow-path`, `glow-line`, `glow-proof`.
  - **Workbench** (light): squared paper, white cards held by tape, typewriter labels (IBM Plex Mono), indigo for what matters now. Own graphics: `bench-board` (map and recap), `bench-compare`, `bench-note`.
  - **Worked out from the chapters** (`graphics/place.rs`, each time a graphic is drawn, part of its hash): the chapter under the graphic's middle is the current part; the board's filled places, the path's lit steps, the step bar and the glow (30%, rising by an equal step with each finished part to 100% in the second half of the last one) follow. With no chapters the glow follows the place in the video, in steps of 10%. `parts` or `current` set by hand win.
  - **Soft shade:** captions in a style with `softShade` get a soft dark blur behind them on any footage (`Scene::push_word_shade`), so white words read on a white page. It stops at the camera. The fade is wide and starts under the words, or it looks like a grey box.
  - **Looked at in a video** (25 Dec, 38 s of the 8 Dec tutorial, with the face, captions and chapters): the board and the path went on to the next part at each chapter by themselves, in Workbench and Afterglow Orange. All seven graphics pass the full gate at 16:9 and 9:16 and were drawn with Greek.

- <a id="stu-2-built"></a>**STU-2:** The side bar and Home. Built 25 Dec, on George's go for [Aero Studio](transition-to-aero-studio.md). `lib/sections.ts` lists the seven sections; only those marked `ready` show. `sectionStore` holds the one shown: the app opens on Home, a project that opens (from here or by an agent) shows Edit, closing it goes to Home. The other sections lie over the editor (`OverEditor`), which stays mounted, paused and `inert` with its size unchanged, so going back costs nothing; they carry `data-modal`, so no key reaches the timeline. The bar is narrow in Edit and lies over the page's edge elsewhere. **Home** (`home.rs`, `HomePage.tsx`) reads every project one folder deep in `Documents/AeroEdits` and its `Faceless` folder, plus recent ones kept elsewhere, without opening or changing them (7 real projects in 0.15 s). The stage comes from the files: no footage is an idea; footage lying whole is recorded; a cut, graphic, zoom, chapter, effect or short is editing; a finished export of the video (not a clip or a subtitle file) made from the edit as it is now is ready; an upload of the video is published. Edited after an export means editing again. Pictures are the thumbnail, else a frame, kept in the app's own `cache/pictures`. Measured in the preview build, 15 runs each: opening a project to its timeline took 406 ms before and 402 ms after. In the real window the editor was the same picture before and after a visit to Home.

- <a id="stu-4-built"></a>**STU-4:** The Record page and the recordings. Built 25 Dec (`RecordPage.tsx`, `home.rs`). It lists `Documents/AeroShootRec`, newest first, read when the page opens, on Refresh, when the window comes back to the front and when a recording ends. "Use in this video" (`project_recording_add`) imports the recording and places it at the end, on the track that shows the parts before it; with no video open, "Make a video" creates one. A recording that plays already says "In this video" and is refused a second time. An AeroShoot before 0.2.0, or on a Mac, is only opened.
- <a id="stu-5-built"></a>**STU-5:** Recording from the Record page, on Windows. Built 25 Dec, **never yet tried with a real recording** ([check](ROADMAP.md#checks-waiting-on-george)). AeroShoot records in its own process; `recorder.rs` starts it with `--from-editor` (no window, no camera before a recording) and talks to it over a named pipe of this Windows account. The contract is `docs/editor-control.md` in AeroShoot's repository (`src-tauri/src/control/`, from 0.2.0).
  - **It outlives the editor.** One connection says the editor is there. When it breaks, a recording goes on: with the keys on, Page Down ends it; without them, or when another app holds them, AeroShoot opens its window with the buttons. An idle recorder quits after 5 s. The recorder is never tied to the app's life (`tied.rs`). An editor that starts again finds the recording and shows it.
  - **The page** (`lib/recording.ts`, `recorderStore.ts`) keeps its own choices, a set for Gaming and one for Tutorial, starting from AeroShoot's presets; AeroShoot's window keeps its own. While the page is open and the keys are on, Page Up starts what is chosen, with no countdown. The recording is named "<video> - Part N". It is followed once a second, and shows in the side bar in every section.
  - **Leaving the page** lets go of the recorder 1.5 s later, unless it records. There is no live preview on the page: "See yourself first" opens AeroShoot's window.
  - **Trying it with nothing recorded:** AeroShoot's `fake_recorder` example and `AEROEDITS_RECORDER_DEV=<name>` (debug builds). The ignored test `a_recorder_is_driven_from_start_to_end` runs against it.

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
