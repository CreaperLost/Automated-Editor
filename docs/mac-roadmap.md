# Mac roadmap

What is left before AeroEdits works on a Mac as it does on Windows, from the same codebase.
Started 22 December 2026 from commit `a089b19` on George's Mac (Apple M1, 8 GB, macOS 27.3).
Only Mac work lives here; features for every platform stay in the [Roadmap](ROADMAP.md).
When an item ships, move what was built to [Architecture](architecture.md) and delete its row.
Sizes as in the Roadmap: S ≈ two days, M ≈ a week, L > a week.

## Where the Mac stands

Work is on the local branch `mac-parity`, not pushed. Windows CI has not run on it.

| Item | State on 22 December | Still to prove |
|---|---|---|
| MAC-1 FFmpeg by default | Built. Swift only when asked for, or with no FFmpeg | A real recording |
| MAC-2 Hardware export | Built. A 20 s 1080p export took 6.7-7.9 s, libx264 12.6-18.9 s; files are larger, and a still screen measured slightly lower | A real recording |
| MAC-4 Sound through cpal | Built. 1x to 2x measured on this Mac's output | Real headphone changes, 10 minutes in sync |
| MAC-6 FFmpeg bundled | Built: Martin Riedl's 9.1, Apple Silicon | An installed app on a Mac with no Homebrew |
| MAC-11 Menu and shortcuts | Built | Real key presses |
| MAC-12 Panels in WebKit | Sliders, selects and focus rings fixed | Transcript settings, Faceless Production panel, dropping files |
| MAC-3, 9, 10, 15 | In progress | |
| MAC-5, 7, 8, 13, 14 | Not started | |

**Tests:** 1,245 passed, 0 failed, 58 ignored on the FFmpeg path with MAC-1, 2, 4 and 6 together.
With no window, the app made a project from a made-up recording and exported it with the bundled
FFmpeg.

**Why the Swift path went:** its decoder could not open `.webm` or `.mkv`, and a frame at 30 s of a
1080p60 clip took 2.4 s, since it reads from the start. FFmpeg gave the frame at 59 s in 0.34 s.

## The main decision: one media path

**Recommended: use the shared FFmpeg, wgpu and cpal path on the Mac, and retire the Swift
bridges.** The Mac has its own decoder, exporter, preview and sound output in about 1,240 lines
of Swift. Every feature built since for Windows (decode ahead of cuts, NV12 export, faster
playback, transparent graphics) went into the shared path only.

- The Swift path cannot simply be fixed: Apple's reader does not open WebM, and every graphic
  is one. FFmpeg would be needed beside it anyway.
- FFmpeg still uses Apple's hardware through VideoToolbox, for decoding and encoding.
- The cost is a bundled FFmpeg (GPL, a separate program), as on Windows.

Until MAC-3 is built the preview goes to the page as JPEGs, which is the fallback Windows has too.
`AEROEDITS_MEDIA_BACKEND=native` goes back to Swift until MAC-5.

## Step 1: the editor works on this Mac

| ID | Work and acceptance | Size |
|---|---|---|
| <a id="mac-3"></a>MAC-3 | **Preview drawn in the window, on Metal.** Use the Windows underlay (`render/present.rs`) on the Mac: a window made see-through when it is created (wry's `set_background_color`, which Windows uses at run time, does nothing on a Mac), the window size from AppKit, Retina scale. **Try it first, in a day:** whether wgpu can draw under Tauri's webview here is the one unproven part of this plan. If not, keep the JPEG preview and measure it. Acceptance: menus and dialogs show over the preview; it follows a resize and a move between displays; 60 fps at 1080p. | M |
| <a id="mac-5"></a>MAC-5 | **Remove the Swift bridges**, once 1 to 4 pass: `native/macos/`, the `build.rs` step, the FFI in `media/`, `export/` and `playback/native.rs`, `AEROEDITS_SKIP_SWIFT`. | S |

## Step 2: an app you can install

| ID | Work and acceptance | Size |
|---|---|---|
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

## Step 5: proof on real work

| ID | Work and acceptance | Size |
|---|---|---|
| <a id="mac-13"></a>MAC-13 | **A real recording end to end**: an `.aero` made by AeroShoot on a Mac, with its cursor, keys and window data, edited and exported. Also open one made on Windows. | S |
| <a id="mac-14"></a>MAC-14 | **Speed and memory on the M1**: seek, preview rate, export speed and memory with `perf.rs`, written in [Verification](verification.md) beside the Windows numbers. | S |
| <a id="mac-15"></a>MAC-15 | **CI matches what ships**: the Mac job tests the FFmpeg path and the `parakeet` build, draws one real graphic, and packages with the bundled FFmpeg. | S |

## Order

MAC-3's trial decides whether MAC-5 can go ahead. Then MAC-8 on an installed build, and MAC-13.

## What only George can give

1. **An Apple Developer account** for MAC-7. Without it the `.dmg` opens with a warning.
2. **A Mac `.aero` recording** for MAC-13: none was found on this computer.
3. **The other computer's branch.** It is not on GitHub, and may touch the same files.
