# Mac roadmap

What is left before AeroEdits works on a Mac as it does on Windows, from the same codebase.
Started 22 December 2026 from commit `a089b19` on George's Mac (Apple M1, 8 GB, macOS 27.3).
Only Mac work lives here; features for every platform stay in the [Roadmap](ROADMAP.md).
When an item ships, move what was built to [Architecture](architecture.md) and delete its row.
Sizes as in the Roadmap: S ≈ two days, M ≈ a week, L > a week.

## Where the Mac stands

Merged into `main` on 23 December (PR 188), with the Windows, Linux and macOS checks passing.

| Item | State on 23 December | Still to prove |
|---|---|---|
| MAC-1 FFmpeg by default | Built. A real 12 s Mac recording opened and exported | |
| MAC-2 Hardware export | Built. A 20 s 1080p export took 6.7-7.9 s, libx264 12.6-18.9 s; files are larger, and a still screen measured slightly lower. 10 s of a real recording took 10 s, with a camera, a zoom and three cuts | |
| MAC-4 Sound through cpal | Built. 1x to 2x measured on this Mac's output | Real headphone changes, 10 minutes of playback in sync. The export is in sync: [below](#sync) |
| MAC-6 FFmpeg bundled | Built: Martin Riedl's 9.1, Apple Silicon | A Mac with no Homebrew. The installed app used its own copy on 23 December |
| MAC-11 Menu and shortcuts | Built | Real key presses |
| MAC-12 Panels in WebKit | Sliders, selects and focus rings fixed | Transcript settings, Faceless Production panel, dropping files |
| MAC-3 Preview in the window, on Metal | Built. In the packaged app: a real 1080p60 video at 60 fps presented across cuts, in a window and in full screen, back at once after minimising, menus and the Export window drawn over it | Two displays |
| MAC-15 Mac CI | Built, but no graphic render and no `parakeet` build yet | A run on GitHub |
| MAC-9 Models on ONNX Runtime | Built, on the CPU: transcription, faces, cut-out, depth, draft voice, sound split | Any model run on real work: words, speed, memory; Core ML against the CPU |
| MAC-10 Local review model on Metal | Built. Refused when under about 3.5 GB is free | A review with the model |
| MAC-7 `.dmg` in GitHub releases | Built: signed ad hoc, attached to the draft with the Windows installer | A release on GitHub |
| MAC-8 First run of the packaged app | Partly done: [the steps](#first-run) | The steps marked "not tried" |
| MAC-5 Swift bridges removed | Built: FFmpeg, wgpu and cpal are the only path, as on Windows | |
| MAC-14 Speed and memory | Measured on the packaged app: [Verification](verification.md#the-packaged-mac-app-mac-14-22-dec). Export matches the recorded Windows rate with jump cuts; jumping about the timeline takes about 0.14 s, was 0.57 | An hour-long edit, memory over a long session |
| MAC-13 A real recording | Edited and exported on 23 December, 12 s with four clicks. Sound in sync; the pointer and the zoom are off to the side ([MAC-16](#mac-16)) | A recording with typing; one made on Windows |

**Tests:** 1,247 passed, 0 failed, 58 ignored with everything built here together.
With no window, the app made a project from a made-up recording and exported it with the bundled
FFmpeg.

**Why the Swift path went:** its decoder could not open `.webm` or `.mkv`, and a frame at 30 s of a
1080p60 clip took 2.4 s, since it reads from the start. FFmpeg gave the frame at 59 s in 0.34 s.

<a id="first-run"></a>
### First run, 23 December

Built on the MacBook from `f1a85f5` with `scripts/build-macos.sh --no-local-llm`, checked with
`mac-dmg-check.sh` (passed) and copied to Applications. The `.dmg` from GitHub was not downloaded, so
the first-time "Open Anyway" steps of the README were not tried. "No window" means the installed
app's own program ran the step without its window, because macOS blocked Claude's mouse and keys.

| Step | Result |
|---|---|
| Start it | Worked, with `open`; a double click in Finder not tried |
| Open a recording, cut the pauses | Worked, no window |
| Undo, redo | Worked, no window; keys not tried |
| Save and open again | Worked, no window: the same edit came back |
| Quit from the menu, then open again | Not tried on this build |
| API key in Settings (Keychain) | Not tried |
| Graphics renderer and one graphic | Worked, no window: installed in under a minute, a 3 s card drew in 34 s and is in the export |
| Video from a link | Worked for the 11 reference videos. One was refused twice by YouTube (403) and worked on a later try |
| Agent | The connection program answers with its 33 tools and the open project. Connecting Claude Code from the Agents window not tried |
| Export | Worked, no window: 1080p60, -14.4 LUFS, the file check found nothing wrong |

<a id="sync"></a>
### Sound against picture, 23 December

A 10 minute test video with a flash and a beep every 5 s, 39 uneven cuts, exported to 8:36 at 30
frames a second: all 120 flashes have their beep, between 44 ms early and 13 ms late, 16 ms early on
average. No drift: 20 ms early in the first quarter, 14 ms in the last. This is the exported file;
playback in the window was not measured.

## The main decision: one media path

**Done: the Mac uses the shared FFmpeg, wgpu and cpal path, and the Swift bridges are gone.** The
Mac had its own decoder, exporter, preview and sound output in about 1,240 lines of Swift. Every
feature built since for Windows (decode ahead of cuts, NV12 export, faster playback, transparent
graphics) went into the shared path only.

- The Swift path cannot simply be fixed: Apple's reader does not open WebM, and every graphic
  is one. FFmpeg would be needed beside it anyway.
- FFmpeg still uses Apple's hardware through VideoToolbox, for decoding and encoding.
- The cost is a bundled FFmpeg (GPL, a separate program), as on Windows.

The preview falls back to JPEGs sent to the page when it cannot draw in the window, as on Windows.

## Step 1: an app you can install

| ID | Work and acceptance | Size |
|---|---|---|
| <a id="mac-8"></a>MAC-8 | **First run of the installed app**, started from Finder: open and save, Keychain, the graphics runtime download and one graphic, a link download, connecting Claude and Codex, and an agent edit to an exported MP4. Fix what breaks. Takes over the app half of [VER-1](ROADMAP.md#ver-1). | S-M |

## Step 2: proof on real work

| ID | Work and acceptance | Size |
|---|---|---|
| <a id="mac-13"></a>MAC-13 | **A real recording end to end**: an `.aero` made by AeroShoot on a Mac, with its cursor, keys and window data, edited and exported. Also open one made on Windows. | S |
| <a id="mac-15"></a>MAC-15 | **CI matches what ships**: the Mac job tests the FFmpeg path and the `parakeet` build, draws one real graphic, and packages with the bundled FFmpeg. | S |

## Bugs found on 23 December

| ID | Work and acceptance | Size |
|---|---|---|
| <a id="mac-16"></a>MAC-16 | **The pointer and the zooms are off to the side when the screen is not 16:9.** The MacBook's screen is 16:10 (1680×1050) and AeroShoot records it into 1920×1080 with a 96 px black bar on each side. The positions it writes (`norm_x`) count across the screen, not across the picture, and AeroEdits uses them as if there were no bars. The error is zero in the middle, 35 px at the click on the AeroShoot icon in the Dock, 66 px at the last click, 96 px at the edges. The zoom's centre takes the same number (0.87 where the picture has it at 0.83). See it again: open the 23 December recording and look at 0:12.0; the hand is right of where the click was. Fix it in AeroEdits, so recordings already made come out right: `geometry.jsonl` has the screen's size (`bounds`) and the picture's (`output_width`, `output_height`), enough to work out the bars. Look at Windows too, on a screen that is not 16:9. Also in AeroShoot (George, 23 Dec: add 16:10): a "Same as my screen" shape beside 16:9, which gives this Mac 16:10 with no bars, and also fits newer MacBooks, whose screens are a little taller than 16:10. That fixes new recordings of a whole screen; the AeroEdits fix is still needed for old ones and for windows of other shapes. A 16:10 screen in a 16:9 video must show whole ([MAC-17](#mac-17)). Acceptance: a test with a 16:10 geometry; on this recording the pointer is on the icon at the Dock click. | S |
| <a id="mac-17"></a>MAC-17 | **The default frame cuts the Dock.** The screen's place in the default look is wider than 16:9, so the top and bottom are cropped, and the Dock icon George clicked is half gone with the pointer on it. See it again: a new project from the recording, at 0:10.5. Show the whole screen, or keep a click in view. Acceptance: the pointer shows at every click. | S |
| <a id="mac-18"></a>MAC-18 | **Cutting by time needs a transcript.** `propose_cuts` with `startUs` and `endUs` on a project where nothing is transcribed answers "Invalid track id for a transcript". `propose_edit` with `deleteRange` did the same cuts. Not only on the Mac. Acceptance: a test with time cuts and no transcript. | S |

## Order

MAC-16 first: it makes every recording from this Mac look wrong. Then what is left of MAC-8, MAC-17
and MAC-18.

## Decided

No Apple Developer account, signing or notarizing (George, 22 December). The `.dmg` on GitHub is
signed ad hoc, and the release notes say how to open it the first time.

## What only George can give

1. **A Mac `.aero` recording with typing**: the one of 23 December has clicks only.
2. **The other computer's branch.** It is not on GitHub, and may touch the same files.
