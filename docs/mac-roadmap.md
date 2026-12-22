# Mac roadmap

What is left before AeroEdits works on a Mac as it does on Windows, from the same codebase.
Written 22 December 2026 from commit `a089b19` on George's Mac (Apple M1, 8 GB, macOS 27.3).
Only Mac work lives here; features for every platform stay in the [Roadmap](ROADMAP.md).
When an item ships, move what was built to [Architecture](architecture.md) and delete its row.
Sizes as in the Roadmap: S ≈ two days, M ≈ a week, L > a week.

## Where the Mac stands

It builds and opens; the default media path is what holds it back. Checked on 22 December:

- **App build:** the desktop app compiles (12 min the first time), starts and stays up. Its
  window was not looked at or clicked through.
- **CI:** the macOS job passed on 21 December. It does not build the local models.
- **Swift decoder** (its source compiled alone, on made-up clips): a `.webm` and an `.mkv` fail to
  open. In a 1-minute 1080p60 clip, a frame at 30 s took 2.4 s, and stepping back from 60 s to
  59 s took 4.9 s, since it reads again from the start.
- **FFmpeg on the same clips:** the frame at 59 s took 0.34 s, and the `.webm` kept its
  transparency (read with `libvpx-vp9`).
- **Encoding 15 s of 1080p60** while the Mac was busy: VideoToolbox 5.0 s, libx264 `veryfast`
  8.2 s. The app uses the slower `medium`. A rough guide only.
- **Tests on both paths:** TESTS_PLACEHOLDER

| Area | Windows | Mac today | Item |
|---|---|---|---|
| Motion graphics in preview and export | Yes | **Broken by default.** Graphics render to WebM; the Swift decoder cannot open it | MAC-1 |
| Imported `.mkv` and `.webm` | Yes | **Broken by default**, same cause | MAC-1 |
| Seeking | Starts near the target | **Slow.** Reads from the start of the file, so later is slower | MAC-1 |
| Hardware export (H.264) | NVENC, AMF, Quick Sync | Swift path only, at most 50 Mbps; the FFmpeg path picks libx264 (CPU) first | MAC-2 |
| Preview | Drawn in the window, under the page | A Swift view **above** the page, so page menus and dialogs cannot draw over it | MAC-3 |
| Sound at 1.25×, 1.5×, 2× | Yes | Silent | MAC-4 |
| FFmpeg in the installer | Yes | No: needs Homebrew, also for sound clean-up | MAC-6 |
| Signed installer and release | Unsigned installer, released on a tag | Unsigned `.dmg` from CI only; the release job is Windows only | MAC-7 |
| Local transcription, face framing, person cut-out, picture depth, free draft voice, sound split | Yes | Left out of the Mac build (all behind the `parakeet` feature) | MAC-9 |
| Local filler and retake model | Vulkan | Left out; the Cargo feature is tied to Vulkan | MAC-10 |
| Projects, Keychain, agent socket, Finder, fonts, graphics runtime, yt-dlp | Yes | Mac code exists | MAC-8 checks it |

## The main decision: one media path

**Recommended: use the shared FFmpeg, wgpu and cpal path on the Mac, and retire the Swift
bridges.** The Mac has its own decoder, exporter, preview and sound output in about 1,240 lines
of Swift. Every feature built since for Windows (decode ahead of cuts, NV12 export, faster
playback, transparent graphics) went into the shared path only.

- The Swift path cannot simply be fixed: Apple's reader does not open WebM, and every graphic
  is one. FFmpeg would be needed beside it anyway.
- FFmpeg still uses Apple's hardware through VideoToolbox, for decoding and encoding.
- The cost is a bundled FFmpeg (GPL, a separate program), as on Windows.

The switch already exists: `AEROEDITS_MEDIA_BACKEND=ffmpeg`. Until MAC-3 is built it sends the
preview to the page as JPEGs, which is the fallback Windows has too.

## Step 1: the editor works on this Mac

| ID | Work and acceptance | Size |
|---|---|---|
| <a id="mac-1"></a>MAC-1 | **FFmpeg by default on the Mac.** Change `media_backend()` (`media/mod.rs`); keep a way back to Swift until MAC-5. Acceptance: a project with a graphic, an `.mkv` and a `.webm` with transparency previews and exports; the whole test set passes on this path. | S |
| <a id="mac-2"></a>MAC-2 | **Hardware export.** Put `h264_videotoolbox` before `libx264` in `H264_ENCODERS` (`media/ffmpeg.rs`), tested with a one-frame encode like the other GPU encoders, with its own quality settings (today it gets a bitrate only). Acceptance: speed and picture compared with libx264 at the same quality on a real recording; keep libx264 for Max if it looks better. | S |
| <a id="mac-3"></a>MAC-3 | **Preview drawn in the window, on Metal.** Use the Windows underlay (`render/present.rs`) on the Mac: a window made see-through when it is created (wry's `set_background_color`, which Windows uses at run time, does nothing on a Mac), the window size from AppKit, Retina scale. **Try it first, in a day:** whether wgpu can draw under Tauri's webview here is the one unproven part of this plan. If not, keep the JPEG preview and measure it. Acceptance: menus and dialogs show over the preview; it follows a resize and a move between displays; 60 fps at 1080p. | M |
| <a id="mac-4"></a>MAC-4 | **Sound through cpal.** Build `audio_cpal.rs` for CoreAudio: its device code is generic cpal, held to Windows by `cfg` and by `Cargo.toml`. Acceptance: sound at 1×, 1.25×, 1.5× and 2×; picture and sound stay together for 10 minutes; changing headphones does not stop playback. | S |
| <a id="mac-5"></a>MAC-5 | **Remove the Swift bridges**, once 1 to 4 pass: `native/macos/`, the `build.rs` step, the FFI in `media/`, `export/` and `playback/native.rs`, `AEROEDITS_SKIP_SWIFT`. | S |

## Step 2: an app you can install

| ID | Work and acceptance | Size |
|---|---|---|
| <a id="mac-6"></a>MAC-6 | **Bundle FFmpeg.** `fetch-ffmpeg.mjs` has no Mac build because its source (BtbN) makes none. Candidate: [Martin Riedl's builds](https://ffmpeg.martin-riedl.de/) (Apple Silicon, 9.1, with x264 and libvpx; Windows ships 8.1), or build our own in CI; pin its version and SHA-256, ship its licence. It must have `libx264`, `libvpx` (graphics lose their transparency without it), VideoToolbox and `adeclick`. Acceptance: the app works on a Mac with no Homebrew. | S-M |
| <a id="mac-7"></a>MAC-7 | **Sign, notarize, release.** A Developer ID certificate, the hardened runtime with FFmpeg signed inside the app, notarization in CI, and a Mac job in `release.yml`. Needs George's paid Apple Developer account. Acceptance: the downloaded `.dmg` opens on another Mac with no warning. | M |
| <a id="mac-8"></a>MAC-8 | **First run of the installed app**, started from Finder: open and save, Keychain, the graphics runtime download and one graphic, a link download, connecting Claude and Codex, and an agent edit to an exported MP4. Fix what breaks. Takes over the app half of [VER-1](ROADMAP.md#ver-1). | S-M |

## Step 3: the local models

| ID | Work and acceptance | Size |
|---|---|---|
| <a id="mac-9"></a>MAC-9 | **Turn on `parakeet` in the Mac build.** CPU first, then measure `webgpu` and CoreML and keep the fastest that gives the same words. The same feature brings back face framing, the person cut-out, picture depth, the free draft voice and the sound split: check each one. Acceptance: a 15-minute recording transcribes on the M1 with the time written down, and memory stays usable on 8 GB. | M |
| <a id="mac-10"></a>MAC-10 | **Local review model on Metal.** Split `local-llm` so the Mac asks llama.cpp for `metal`, not `vulkan`. The model is 2.7 GB, tight on 8 GB: load it only for the review, and say so in settings. Cloud review works without it. Acceptance: the review cases give the same cuts as on Windows. | S-M |

## Step 4: it feels like a Mac app

| ID | Work and acceptance | Size |
|---|---|---|
| <a id="mac-11"></a>MAC-11 | **Menu, shortcuts, words.** The app sets no menu of its own, so it gets Tauri's default one, whose Edit items use ⌘Z, ⌘C, ⌘V and ⌘A as the timeline does: check who wins, then build a proper menu. Show ⌘Z, not ⌘+Z. Replace fixed "Ctrl+D" and "NVIDIA" texts. Acceptance: every shortcut in the Shortcuts dialog works in the timeline and in a text field. | S-M |
| <a id="mac-12"></a>MAC-12 | **Every panel in Safari's engine.** Windows uses Chromium; the Mac uses WebKit. Go through each panel for layout, scrolling, drag and drop, and trackpad gestures. Acceptance: a list of what was looked at, with fixes. | S-M |

## Step 5: proof on real work

| ID | Work and acceptance | Size |
|---|---|---|
| <a id="mac-13"></a>MAC-13 | **A real recording end to end**: an `.aero` made by AeroShoot on a Mac, with its cursor, keys and window data, edited and exported. Also open one made on Windows. | S |
| <a id="mac-14"></a>MAC-14 | **Speed and memory on the M1**: seek, preview rate, export speed and memory with `perf.rs`, written in [Verification](verification.md) beside the Windows numbers. | S |
| <a id="mac-15"></a>MAC-15 | **CI matches what ships**: the Mac job tests the FFmpeg path and the `parakeet` build, draws one real graphic, and packages with the bundled FFmpeg. | S |

## Order

MAC-1, then the MAC-3 trial, since its result decides how much Swift can go. Then MAC-2 and
MAC-4, MAC-5, MAC-6. After that the app is usable daily on this Mac, and MAC-9 matters most.
MAC-7 can wait until someone else installs it.

## Decisions for George

1. **The other computer's branch.** It is ahead on the main roadmap and not on GitHub. MAC-1 to
   MAC-5 touch the same files that work probably touches (`export/mod.rs`, `media/`,
   `playback/`). Push it first and start the Mac work from it.
2. **Apple Silicon only, or Intel too?** Recommended: Apple Silicon only.
3. **Apple Developer account** for MAC-7: is there one already (for AeroShoot)?
4. **A Mac `.aero` recording** for MAC-13: Spotlight finds none on this computer.
