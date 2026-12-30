# AeroEdits

AeroEdits is a desktop video editor (Tauri v2: Rust back end, React/Vite front end) for
screen-recorded tutorials made with George's own recorder (from AeroShoot, now built in; `.aero` folders holding
screen, webcam, mic, system audio and mouse/keyboard telemetry). It cleans recordings up
(silence and filler cuts, mouth-noise muting, zooms from telemetry, layouts, captions, chapters),
makes shorts and clips, adds HyperFrames motion graphics, builds faceless explainer videos and
exports/uploads MP4s. It has no built-in chat and won't get one: the user's own agent (Claude Code, Codex) drives
the app's passes over MCP or `aeroedits do`, and the user approves.

The owner, George, works mostly from a phone through Claude Code cloud sessions until about June
2027, and only now and then at the Windows PC where the app is installed. Read
[docs/HANDOFF.md](docs/HANDOFF.md) first (how to work with George from the phone, standing decisions,
ideas never to re-pitch, gotchas), then pick work from [docs/ROADMAP.md](docs/ROADMAP.md) in
the order of the table at its top, starting with what [the cloud can finish](docs/HANDOFF.md#what-the-cloud-can-finish).

## Editing a video with the `aeroedits` tools

If you are editing a video with the `aeroedits` tools (not working on the app), write nothing
here: no copies of graphics, drafts, plans or notes. Graphics go into the project through
`graphic_write_file` (`edits` to change part of a file); everything else stays in the project.

## Map

| Path | What |
|---|---|
| `src-tauri/src/lib.rs` | Tauri app setup and command registration (`tauri-app` feature) |
| `src-tauri/src/main.rs` | Binary: GUI, `--mcp-stdio` bridge, `aeroedits do <tool>` CLI, `serve` (no window), `render` |
| `src-tauri/src/commands/` | Every UI command as `*_impl(&AppState, …)`; MCP calls the same functions |
| `src-tauri/src/project/` | Project folder, reader, revisions, undo history, silence analysis |
| `src-tauri/src/sequence/` | Tracks/clips model, `SequenceEdit`, source↔timeline clocks |
| `src-tauri/src/media/` | FFmpeg decode/encode, audio mixer and polish |
| `src-tauri/src/render/` | wgpu compositor (CPU path at parity), Windows window preview |
| `src-tauri/src/playback/`, `export/` | Preview engine; export jobs, delivery queue |
| `src-tauri/src/dsp/`, `transcript/`, `ai/` | Silence/noise DSP; transcripts (Parakeet, Scribe, OpenRouter); cloud/local review |
| `src-tauri/src/mcp/` | MCP server, tools, CLI, skill text (`mcp/skill/*.md`) |
| `src-tauri/src/preset/`, `style/` | Presets (what to do, `preset/methods/*.md`) and styles (how it looks) |
| `src-tauri/src/graphics/` | HyperFrames graphics: runtime download, templates, render gate |
| `src-tauri/src/faceless/`, `publish/` | Faceless explainer pipeline (FCL), package + Zernio upload (PUB) |
| `src-tauri/src/home.rs`, `recorder.rs` | Home's videos and their stages, the recordings list; driving the recorder from the Record page |
| `src-tauri/recorder/` | The recorder (crate `aero-recorder`, from AeroShoot): run as `aeroedits record --from-editor`, its own process; contract in [architecture](docs/architecture.md#recorder-control) |
| `src-tauri/src/jobs.rs`, `tied.rs` | The list of background work every slow task reports to; child programs that end with the app |
| `src-tauri/src/check.rs`, `check/` | `check`: what is wrong with an edit before export |
| `src-tauri/src/effects.rs`, `hype.rs`, `moments.rs` | Screen effects; the hype pass; finding jokes, fails and wins |
| `src-tauri/src/directions.rs`, `notes.rs`, `script.rs` | Spoken directions, timed notes, cutting against a script |
| `src-tauri/src/video_research.rs` | Research a video from a link (RES-1): download, transcript, shots, frames, notes (`video_research` tool) |
| `src-tauri/src/smoke.rs` | Headless end-to-end smoke tests: silence cut, mouth-noise mute + loudness, portrait captions → `aeroedits render` → ffprobe |
| `src-tauri/assets/` | Fonts, sounds, image library (compiled into the binary) |
| `front-end/src/` | React UI; `lib/ipc.ts` wraps every backend command; zustand stores |
| `test/fixtures/` | 6 s screen/voice/clip media (`scripts/make-fixtures.sh` regenerates) |
| `docs/` | HANDOFF, ROADMAP (Mac too), product, architecture, Aero Studio, style references ([index](docs/README.md)) |

## Setup and commands (Ubuntu, confirmed in CI)

```bash
bash scripts/cloud-setup.sh      # apt deps, Rust from rust-toolchain.toml, Node 22, npm ci, cargo fetch
bash scripts/check-env.sh        # tool versions + builds the core + renders the smoke export
bash scripts/test-all.sh --changed          # before a PR: every check the change touches
bash scripts/test-all.sh --changed --quick  # while working: no exports, GPU set or front-end build
bash scripts/test-all.sh         # everything below
```

| Check | Command |
|---|---|
| Rust format (gate) | `cd src-tauri && cargo fmt --check` (run `cargo fmt` before every commit touching Rust) |
| Rust tests | `cd src-tauri && cargo test --lib` (~1,400 tests; media tests need FFmpeg); the recorder: `cargo test -p aero-recorder` |
| GPU compositor/export tests | `cd src-tauri && cargo test --lib gpu -- --include-ignored` (software Vulkan via `mesa-vulkan-drivers`) |
| Smoke test | `cd src-tauri && AEROEDITS_SMOKE_OUT=/tmp/smoke.mp4 AEROEDITS_SMOKE_DIR=/tmp/smoke cargo test --lib smoke -- --nocapture` (the other smoke exports go to the folder) |
| Look at an output | `bash scripts/snapshot-frames.sh /tmp/smoke.mp4 6` then Read the PNGs / `contact-sheet.png` |
| Drive the app with no window | `cd src-tauri && NO_PROXY=localhost,127.0.0.1 cargo run --bin aeroedits -- serve --autopilot &` then `target/debug/aeroedits do <tool>` (`--autopilot` accepts proposed cuts and edits: there is no Agent panel) |
| Faceless renders | `test/productions/<name>/` (saved with `scripts/faceless-fixture.sh save`); `faceless-render.yml` renders each to 1080×1920 and uploads `faceless-shorts`. At most 3 and 10 MB (`faceless-fixture.sh check`): a new one replaces the oldest |
| Render a project, no app | `cd src-tauri && cargo run --bin aeroedits -- render <project> --out /tmp/x.mp4 --frames 6` (prints the MP4, stills and contact sheet) |
| Front-end | `cd front-end && npx tsc --noEmit && npm run test:cleanup && npm run build` (no ESLint configured; tests are node scripts, not vitest) |
| Look at the UI | `cd front-end && npm run build:preview && npm run screenshots` then Read `preview-screenshots/*.png` (canned backend; a new command needs an answer: `cargo test --lib preview_mock -- --ignored` rewrites `src/mock/backend.json`, odd ones go in `src/mock/backend.ts`) |
| Clippy (gate) | `cd src-tauri && cargo clippy --lib -- -D warnings` (no warnings; four style lints are allowed crate-wide in `lib.rs`); the recorder's Windows code: `rustup target add x86_64-pc-windows-msvc` then `cargo clippy -p aero-recorder --all-targets --target x86_64-pc-windows-msvc -- -D warnings` (CI's Windows job runs it) |
| Desktop shell compiles | `cd src-tauri && cargo check --features tauri-app` (needs `front-end/dist`, i.e. `npm run build`, and the WebKitGTK libs) |
| Doc links | `python3 scripts/check_doc_links.py --all` |
| Roadmap kept up (gate) | `python3 scripts/roadmap_status.py --check` |

You cannot run the GUI in a cloud session. The smoke test plus frame snapshots are how you
show that a pipeline change works; describe what the frames show in the PR.

## What makes a change good here

- **Rules with a number or a fixed order go into the app's code**, not into a prompt, skill or
  method. The agent decides what a moment means; the app does the placing, spacing and timing.
- **Plain words in the UI.** The people using it are not programmers. Say what is happening, what it
  costs in time, and how to stop it; nothing slow runs without showing itself.
- **The face is never covered** by a graphic, in any layout or shape. Look at frames of 16:9 and 9:16.
- **Look at the result**, not only at the tests: render, read the frames, and say what they show.
  Never say a sound or a movement is good; an agent can't hear or watch, George judges those.
- **Keep the preview fast.** Never subscribe a big React component to `currentTimeUs` (read it in the
  handler, or draw it in a small component); heavy Tauri commands are `async` + `spawn_blocking`;
  the window thread never waits on our locks.
- **Never export or upload a video without George's go.** Test on a copy of a project or recording.

## Conventions

- Rust 1.92 (pinned), edition 2021; `cargo fmt` is law. Tests live beside the code in
  `#[cfg(test)] mod tests`; probes on real recordings are `#[ignore]` and read env vars.
- New UI commands: write `commands::*_impl(&AppState, …)`, wrap it thinly in `lib.rs`, add the
  call to `front-end/src/lib/ipc.ts`. Heavy commands are `async` + `spawn_blocking`.
- Never migrate or stay compatible with old project files: drop old fields freely.
- New look settings go in `style::Style`, behaviour settings in a preset part. Never add a new
  saved-settings store or call user settings "template".
- Agent-facing text (`mcp/skill/*.md`, `preset/methods/*.md`, tool descriptions) is short and
  said once; correctness of tool calls and arguments beats token savings. `the_tool_list_stays_small`
  guards the tool list size.
- Docs: update the document that owns the fact (see `docs/README.md`); keep work IDs stable.
- Prose style in docs and UI: plain short sentences, no marketing words.
- Line endings: the Windows checkout is CRLF; `.sh` files are LF (`.gitattributes`).

## Rules for every session

- Say what George needs in the session's last message, short enough for a phone: what changed, one
  question at most, no tables wider than two columns. Send pictures of a visible change into the chat
  (screenshots, frames); a CI artifact is a zip and hard to open on a phone.
- Anything the next session must know goes into the repository (HANDOFF for decisions, ROADMAP for
  work, ARCHITECTURE for what was built). Memory notes on George's PC don't exist in the cloud.
- **The roadmap never falls behind the work** (George, 25 Dec). Before saying what is done or next, or starting an
  item, run `python scripts/roadmap_status.py` (`python3` on Linux and Mac): work on other branches and in other
  folders is not on your copy of the roadmap. A commit that changes the app updates `docs/ROADMAP.md` in the same
  commit, or says why not in its message (`Roadmap: a bug fix, no item`). When work stops half way, its item says
  so, with the branch. `test-all.sh` and every PR check this.
- Work in batches: 2 or 3 heavy features on one branch, then one PR. Once a PR is open only fixes for
  it go in; new notes and features go to the next batch, on a new branch. At most one PR open and one
  batch in progress (George, 23 Dec). Never push to `main`, never force-push, never
  rewrite history. Group several finished roadmap items per build and per PR, one commit each, and
  open the PR only after function and quality are checked locally; no drive-by refactors.
- Run `bash scripts/test-all.sh --changed` before finishing,
  and say in the PR what you ran and what passed. CI runs the same on every PR.
  The macOS job is optional: merge without waiting for it, and note a real failure in the [Mac roadmap](docs/ROADMAP.md#mac).
- PR description: **what changed**, **how it was verified** (commands and results, the smoke
  test's summary line), and **what George should check** (the click path to it, and what the frame
  snapshots you looked at show).
- Don't commit secrets, `.env`, build output or media over a few MB. Test media is made by
  `scripts/make-fixtures.sh`.
- Tests mock the HTTP server as the existing tests do. The cloud environment has
  `OPENROUTER_API_KEY` (main), `TREG_API_KEY` and `ZERNIO_API_KEY`: small live calls are fine
  when a task needs a real check; list them and their rough cost in the PR. Never upload or
  publish through Zernio unless George asks for that upload. No ElevenLabs key.
- Ask nothing you can decide: make the sensible choice, list it in the PR under "Choices I made".
  If a decision only George can make blocks you, write it as a question in the PR.

## Known limits in the cloud VM

- No GUI, no window preview (the Windows preview draws with wgpu under a transparent WebView2),
  no audio playback. UI changes are type-checked, unit-tested, built and screenshotted with a
  canned backend (`npm run screenshots`).
- No real GPU: wgpu runs on lavapipe (slow, fine for tiny tests). No NVENC/AMF/QSV encoders;
  exports use libx264.
- Local models (Parakeet, YuNet, Qwen via llama.cpp/Vulkan, CUDA pack) download from
  huggingface.co / NVIDIA on first use and are behind the `parakeet` / `local-llm` features; the
  cloud network allowlist normally blocks those hosts. `cargo check --features parakeet` works.
- The graphics runtime (Node + HyperFrames + chrome-headless-shell) downloads from nodejs.org,
  registry.npmjs.org and storage.googleapis.com; `graphics_gate_real` needs it (install:
  `cargo test --lib graphics_runtime_installs -- --ignored`; `GATE_SHEETS=<dir>` keeps the sheets).
  Tests reach a renderer only through `AEROEDITS_GRAPHICS_RUNTIME=<dir>`, never the computer's own.
  If npm fails with "error sending request", run with `NO_PROXY=localhost` (the cloud proxy
  list sends npm direct, which Rust's client can't reach). CI runs it in `graphics-gate.yml`.
- Windows-only: installer (`scripts/build-windows.ps1`), MCP named pipe, WASAPI audio, CUDA
  pack, keychain. macOS-only: Metal window preview, `.dmg`. Real recordings live only on George's computer.
