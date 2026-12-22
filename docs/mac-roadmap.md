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
| MAC-3 Preview in the window, on Metal | Built. In the packaged app: a real 1080p60 video at 60 fps presented across cuts, in a window and in full screen, back at once after minimising, menus and the Export window drawn over it | Two displays |
| MAC-15 Mac CI | Built, but no graphic render and no `parakeet` build yet | A run on GitHub |
| MAC-9 Models on ONNX Runtime | Built, on the CPU: transcription, faces, cut-out, depth, draft voice, sound split | Any model run on real work: words, speed, memory; Core ML against the CPU |
| MAC-10 Local review model on Metal | Built. Refused when under about 3.5 GB is free | A review with the model |
| MAC-7 `.dmg` in GitHub releases | Built: signed ad hoc, attached to the draft with the Windows installer | A release on GitHub |
| MAC-8 First run of the packaged app | Partly done, 22 December: opened the `.dmg` build's app, played, split, undid and redid from the Mac menu, changed the canvas, exported 30 s of 1080p60 from the Export window in about 16 s, quit cleanly | Real key presses, opening from Finder, Keychain, the graphics runtime, connecting an agent |
| MAC-5, 13, 14 | Not started | A 1080p60 YouTube video was cut and exported for MAC-13; a Mac `.aero` was not |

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

The preview falls back to JPEGs sent to the page when it cannot draw in the window, as on Windows.
`AEROEDITS_MEDIA_BACKEND=native` goes back to Swift until MAC-5.

## Step 1: the editor works on this Mac

| ID | Work and acceptance | Size |
|---|---|---|
| <a id="mac-5"></a>MAC-5 | **Remove the Swift bridges**, once 1 to 4 pass: `native/macos/`, the `build.rs` step, the FFI in `media/`, `export/` and `playback/native.rs`, `AEROEDITS_SKIP_SWIFT`. | S |

## Step 2: an app you can install

| ID | Work and acceptance | Size |
|---|---|---|
| <a id="mac-8"></a>MAC-8 | **First run of the installed app**, started from Finder: open and save, Keychain, the graphics runtime download and one graphic, a link download, connecting Claude and Codex, and an agent edit to an exported MP4. Fix what breaks. Takes over the app half of [VER-1](ROADMAP.md#ver-1). | S-M |

## Step 3: proof on real work

| ID | Work and acceptance | Size |
|---|---|---|
| <a id="mac-13"></a>MAC-13 | **A real recording end to end**: an `.aero` made by AeroShoot on a Mac, with its cursor, keys and window data, edited and exported. Also open one made on Windows. | S |
| <a id="mac-14"></a>MAC-14 | **Speed and memory on the M1**: seek, preview rate, export speed and memory with `perf.rs`, written in [Verification](verification.md) beside the Windows numbers. | S |
| <a id="mac-15"></a>MAC-15 | **CI matches what ships**: the Mac job tests the FFmpeg path and the `parakeet` build, draws one real graphic, and packages with the bundled FFmpeg. | S |

## Order

MAC-8 on an installed build, which also proves MAC-3. Then MAC-5, and MAC-13.

## Decided

No Apple Developer account, signing or notarizing (George, 22 December). The `.dmg` on GitHub is
signed ad hoc, and the release notes say how to open it the first time.

## What only George can give

1. **A Mac `.aero` recording** for MAC-13: none was found on this computer.
2. **The other computer's branch.** It is not on GitHub, and may touch the same files.
