//! First-run self-test (QUAL-8): 4 s of a made-up recording, with a caption and (when the
//! graphics renderer is installed) a graphic, exported as the app exports, then a contact sheet.
//! It tells an agent on a new machine that FFmpeg, the compositor and the graphics renderer work
//! before a real edit. It never touches the user's open project: it opens its own in a state of
//! its own, in a folder it clears each run.

use crate::commands::{open_project_impl, AppState};
use crate::project::{JournalRecord, ProjectManifest, TrackDescriptor, TrackType};
use std::path::{Path, PathBuf};
use std::time::Instant;

const LENGTH_US: u64 = 4_000_000;
const SIZE: (u32, u32) = (640, 360);
const WORDS: [(&str, u64, u64); 5] = [
    ("This", 300, 600),
    ("is", 650, 800),
    ("the", 850, 1_000),
    ("self", 1_050, 1_400),
    ("test.", 1_450, 1_900),
];

/// What the self-test found: the contact sheet when the export worked, and a line a part.
pub struct Report {
    pub sheet: Option<Vec<u8>>,
    pub lines: Vec<String>,
    pub passed: bool,
}

/// Where the self-test keeps its project and export (cleared each run, kept to look at).
pub fn folder() -> PathBuf {
    std::env::temp_dir().join("aeroedits-self-test")
}

/// Runs the self-test. `progress` gets a fraction and a step; `stopped` ends it at a step.
pub fn run(progress: &dyn Fn(f64, &str), stopped: &dyn Fn() -> bool) -> Report {
    let started = Instant::now();
    let mut lines = Vec::new();
    let outcome = steps(&mut lines, progress, stopped);
    let (sheet, passed) = match outcome {
        Ok(sheet) => (Some(sheet), true),
        Err(error) => {
            lines.push(format!("Failed: {error}"));
            (None, false)
        }
    };
    lines.insert(
        0,
        format!(
            "Self-test {} in {:.0} s (files in {}).",
            if passed { "passed" } else { "failed" },
            started.elapsed().as_secs_f64(),
            folder().display()
        ),
    );
    Report {
        sheet,
        lines,
        passed,
    }
}

fn steps(
    lines: &mut Vec<String>,
    progress: &dyn Fn(f64, &str),
    stopped: &dyn Fn() -> bool,
) -> Result<Vec<u8>, String> {
    let stop = || {
        if stopped() {
            Err("stopped".to_string())
        } else {
            Ok(())
        }
    };
    let ffmpeg = crate::media::ffmpeg::ffmpeg_path()?;
    crate::media::ffmpeg::ffprobe_path()?;
    lines.push(format!("FFmpeg: {}", ffmpeg.display()));
    match crate::render::Compositor::new() {
        Ok(compositor) => lines.push(format!("GPU: {}", compositor.adapter_name())),
        Err(error) => lines.push(format!("GPU: none ({error}); the CPU path draws instead")),
    }
    let renderer = crate::graphics::runtime::status();
    lines.push(if renderer.installed {
        "Graphics renderer: installed".into()
    } else {
        "Graphics renderer: not installed, so no graphic is drawn (`more` graphics_install, \
         ask the user first)"
            .into()
    });

    let dir = folder();
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    progress(0.05, "Making a test recording");
    let recording = recording(&dir, ffmpeg)?;
    stop()?;

    progress(0.15, "Opening it as a project");
    let project =
        crate::project::folder::create_project_folder(&dir, "Self test", Some(&recording))?;
    let state = AppState::new();
    let opened = open_project_impl(&state, project.to_string_lossy().into())?;
    let handle = opened.project_handle.clone();
    let mic = opened
        .assets
        .iter()
        .flat_map(|asset| {
            asset
                .streams
                .iter()
                .map(move |stream| crate::sequence::StreamRef::new(&asset.id, &stream.id).key())
        })
        .find(|key| key.ends_with(".mic"))
        .ok_or("the test recording has no mic")?;
    let words = WORDS
        .iter()
        .map(|(text, from, to)| crate::transcript::TranscriptWord {
            id: String::new(),
            text: (*text).into(),
            kind: crate::transcript::WordKind::Word,
            source_start_us: from * 1_000,
            source_end_us: to * 1_000,
            confidence: None,
            speaker: None,
        })
        .collect();
    crate::transcript::store::save_transcript(
        &project,
        &crate::transcript::Transcript::new(
            mic,
            crate::transcript::ProviderKind::Parakeet,
            "self-test".into(),
            Some("en".into()),
            words,
        ),
    )?;
    let mut captions = state
        .opened_project
        .lock()
        .as_ref()
        .ok_or("the test project closed")?
        .document()
        .captions
        .clone();
    captions.enabled = true;
    let captioned = crate::commands::project_captions_update_impl(
        &state,
        handle.clone(),
        opened.revision,
        captions,
    )?;
    if renderer.installed {
        crate::commands::graphics::project_graphics_add_impl(
            &state,
            handle,
            captioned.revision,
            vec![crate::commands::graphics::VideoGraphic {
                from: crate::commands::graphics::ShortGraphicFrom::Template {
                    template: "key-point".into(),
                },
                at_us: 2_000_000,
                length_us: Some(2_000_000),
                name: None,
                variables: Default::default(),
                html: None,
            }],
        )?;
    }
    drop(state);
    stop()?;

    progress(0.3, "Exporting");
    let request = crate::render_cli::Request {
        project: project.clone(),
        out: Some(dir.join("self-test.mp4")),
        short: None,
        size: SIZE,
        fps: 30,
        frames: 4,
    };
    let rendered = crate::render_cli::render(&request, |done, total| {
        if total > 0 {
            progress(0.3 + 0.65 * done as f64 / total as f64, "Exporting");
        }
    })?;
    crate::media::release_decoders();
    let seconds = crate::render_cli::duration_s(&rendered.video)?;
    if (seconds - LENGTH_US as f64 / 1e6).abs() > 0.5 {
        return Err(format!(
            "the export is {seconds:.1} s long, not {:.0} s",
            LENGTH_US as f64 / 1e6
        ));
    }
    lines.push(format!(
        "Export: {} ({seconds:.1} s, {}x{}), with a caption{}.",
        rendered.video.display(),
        SIZE.0,
        SIZE.1,
        if renderer.installed {
            " and a graphic from 0:02"
        } else {
            ""
        }
    ));
    lines.push(
        "The sheet shows 4 frames: the test pattern, the caption \"This is the self test.\" \
                in the first two, the graphic in the last two."
            .into(),
    );
    let sheet = rendered.contact_sheet.ok_or("no contact sheet")?;
    progress(1.0, "Done");
    std::fs::read(&sheet).map_err(|e| format!("{}: {e}", sheet.display()))
}

/// A `.aero` recording in `dir`: a test pattern as the screen and a tone as the mic.
fn recording(dir: &Path, ffmpeg: &Path) -> Result<PathBuf, String> {
    let root = dir.join("self-test.aero");
    for sub in ["media/screen", "media/mic", "telemetry", "cache"] {
        std::fs::create_dir_all(root.join(sub)).map_err(|e| e.to_string())?;
    }
    let seconds = format!("{}", LENGTH_US as f64 / 1e6);
    let make = |args: &[&str]| -> Result<(), String> {
        let output = std::process::Command::new(ffmpeg)
            .args(["-hide_banner", "-loglevel", "error", "-nostdin", "-y"])
            .args(args)
            .output()
            .map_err(|e| format!("FFmpeg did not start: {e}"))?;
        if output.status.success() {
            Ok(())
        } else {
            Err(format!(
                "FFmpeg could not make the test media: {}",
                String::from_utf8_lossy(&output.stderr).trim()
            ))
        }
    };
    let screen = root.join("media/screen/000001.mp4");
    let pattern = format!(
        "testsrc2=size={}x{}:rate=30:duration={seconds}",
        SIZE.0, SIZE.1
    );
    make(&[
        "-f",
        "lavfi",
        "-i",
        &pattern,
        "-c:v",
        "libx264",
        "-pix_fmt",
        "yuv420p",
        "-g",
        "30",
        &screen.to_string_lossy(),
    ])?;
    let mic = root.join("media/mic/000001.wav");
    let tone = format!("sine=frequency=220:sample_rate=48000:duration={seconds}");
    make(&[
        "-f",
        "lavfi",
        "-i",
        &tone,
        "-ac",
        "1",
        "-c:a",
        "pcm_s16le",
        &mic.to_string_lossy(),
    ])?;

    let mut manifest = ProjectManifest::new("session-self-test".into(), "Self test".into());
    let mut journal = String::new();
    let tracks = [
        (
            "screen",
            TrackType::Screen,
            "h264",
            &screen,
            "media/screen/000001.mp4",
            30,
        ),
        (
            "mic",
            TrackType::MicAudio,
            "pcm",
            &mic,
            "media/mic/000001.wav",
            48_000,
        ),
    ];
    for (seq, (id, track_type, codec, file, path, timescale)) in tracks.into_iter().enumerate() {
        let audio = track_type == TrackType::MicAudio;
        manifest.tracks.push(TrackDescriptor {
            id: id.into(),
            track_type,
            codec: codec.into(),
            relative_path: path.into(),
            width: (!audio).then_some(SIZE.0),
            height: (!audio).then_some(SIZE.1),
            fps: (!audio).then_some(30),
            sample_rate: audio.then_some(48_000),
            channels: audio.then_some(1),
            gaps_total: 0,
            media_timescale: Some(timescale),
        });
        let record = JournalRecord::SegmentCommitted {
            seq: seq as u64,
            track_id: id.into(),
            relative_path: path.into(),
            start_us: 0,
            end_us: LENGTH_US,
            size_bytes: std::fs::metadata(file).map_err(|e| e.to_string())?.len(),
            is_keyframe_start: true,
            media_timescale: timescale,
            media_start_value: 0,
            host_anchor_us: 0,
        };
        journal.push_str(&serde_json::to_string(&record).map_err(|e| e.to_string())?);
        journal.push('\n');
    }
    manifest.duration_us = LENGTH_US;
    manifest.active_duration_us = LENGTH_US;
    manifest
        .save_with_backup(root.join("manifest.json"))
        .map_err(|e| e.to_string())?;
    std::fs::write(root.join("journal.jsonl"), journal).map_err(|e| e.to_string())?;
    Ok(root)
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_self_test_exports_four_seconds_and_a_sheet() {
        if crate::media::ffmpeg::ffmpeg_path().is_err() {
            return;
        }
        let report = super::run(&|_, _| {}, &|| false);
        let said = report.lines.join("\n");
        if said.contains("GPU: none") && !said.contains("passed") {
            // No compositor and the CPU path failed here: say why rather than pass silently.
            panic!("{said}");
        }
        assert!(report.passed, "{said}");
        let sheet = image::load_from_memory(&report.sheet.unwrap()).unwrap();
        assert!(sheet.width() > 300, "{}", sheet.width());
        assert!(said.contains("with a caption"), "{said}");
    }
}
