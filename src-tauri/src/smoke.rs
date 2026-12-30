//! End-to-end smoke test of the core pipeline on the committed fixtures in `test/fixtures/`:
//! a recording (screen + mic) opens as a project, the silence pass finds the pause, the cut
//! is applied as the app applies it, and `aeroedits render` exports the saved edit to an MP4
//! (with stills) that ffprobe checks.
//!
//! Runs headless on Linux: it needs FFmpeg/ffprobe and a wgpu adapter (a software Vulkan
//! adapter such as Mesa's lavapipe is enough). Without them it skips with a message, unless
//! `AEROEDITS_REQUIRE_FFMPEG=1` / `AEROEDITS_REQUIRE_GPU=1` make a missing tool a failure.
//! `AEROEDITS_SMOKE_OUT=<file.mp4>` keeps the export (for `scripts/snapshot-frames.sh`).
//!
//! Run alone: `cargo test --lib smoke -- --nocapture`.

use crate::commands::{
    detect_silence_impl, open_project_impl, project_sequence_edit_impl, AppState,
};
use crate::dsp::SilenceConfig;
use crate::fixtures::TestProject;
use crate::project::{JournalRecord, TrackDescriptor, TrackType};
use crate::sequence::edit::SequenceEdit;
use std::path::{Path, PathBuf};

const FIXTURE_US: u64 = 6_000_000;

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("test")
        .join("fixtures")
}

fn required(var: &str) -> bool {
    std::env::var(var).is_ok_and(|v| !v.is_empty() && v != "0")
}

/// Why the test can't run here, or None when it can.
fn missing_tools() -> Option<String> {
    if crate::media::ffmpeg::ffmpeg_path().is_err() || crate::media::ffmpeg::ffprobe_path().is_err()
    {
        assert!(
            !required("AEROEDITS_REQUIRE_FFMPEG"),
            "AEROEDITS_REQUIRE_FFMPEG is set but FFmpeg/ffprobe were not found"
        );
        return Some("FFmpeg/ffprobe not found".into());
    }
    if let Err(error) = crate::render::Compositor::new() {
        assert!(
            !required("AEROEDITS_REQUIRE_GPU"),
            "AEROEDITS_REQUIRE_GPU is set but no wgpu adapter: {error}"
        );
        return Some(format!(
            "no wgpu adapter ({error}); install mesa-vulkan-drivers for a software one"
        ));
    }
    None
}

/// A 6 s `.aero` recording made of the fixtures: screen.mp4 (30 fps) and voice.wav (mic).
pub(crate) fn recording(dir: &Path) -> PathBuf {
    let voice = std::fs::read(fixtures().join("voice.wav"))
        .unwrap_or_else(|e| panic!("read voice.wav: {e} (run scripts/make-fixtures.sh)"));
    recording_with_voice(dir, &voice)
}

/// A 6 s `.aero` recording of screen.mp4 and `voice` (a 48 kHz mono WAV) as its mic.
fn recording_with_voice(dir: &Path, voice: &[u8]) -> PathBuf {
    recording_of(dir, &fixtures().join("screen.mp4"), voice)
}

/// A 6 s `.aero` recording of `screen` (320×180, 30 fps) and `voice` as its mic.
fn recording_of(dir: &Path, screen: &Path, voice: &[u8]) -> PathBuf {
    recording_with(dir, screen, voice, false)
}

/// [`recording_of`], with the screen's picture as its camera too when `camera`.
pub(crate) fn recording_with(dir: &Path, screen: &Path, voice: &[u8], camera: bool) -> PathBuf {
    recording_lasting(dir, screen, voice, camera, FIXTURE_US)
}

/// A 24 s recording: the fixture's screen four times over, with a quiet hum for its mic.
pub(crate) fn long_recording(dir: &Path, camera: bool) -> PathBuf {
    let screen = dir.join("long-screen.mp4");
    let source = fixtures().join("screen.mp4");
    ffmpeg(&[
        "-y",
        "-stream_loop",
        "3",
        "-i",
        &source.to_string_lossy(),
        "-an",
        "-c:v",
        "libx264",
        "-pix_fmt",
        "yuv420p",
        "-g",
        "30",
        "-t",
        "24",
        &screen.to_string_lossy(),
    ]);
    let hum: Vec<i16> = (0..48_000 * 24)
        .map(|i| ((i as f64 * 180.0 * std::f64::consts::TAU / 48_000.0).sin() * 600.0) as i16)
        .collect();
    let voice = crate::fixtures::generate_pcm16_wav(48_000, 1, &hum);
    recording_lasting(dir, &screen, &voice, camera, 24_000_000)
}

/// `folder` exported to look at: see [`output`].
pub(crate) fn export(folder: &Path, dir: &Path, name: &str) -> PathBuf {
    let written = render(folder, &output(dir, name), "1920x1080");
    eprintln!("{}", written.display());
    written
}

pub(crate) fn recording_lasting(
    dir: &Path,
    screen: &Path,
    voice: &[u8],
    camera: bool,
    length_us: u64,
) -> PathBuf {
    let mut bundle = TestProject::create(dir, "smoke");
    let root = bundle.root_path().to_path_buf();
    let tracks = [
        (
            "screen",
            TrackType::Screen,
            "h264",
            "screen.mp4",
            "media/screen/000001.mp4",
            30,
        ),
        (
            "mic",
            TrackType::MicAudio,
            "pcm",
            "voice.wav",
            "media/mic/000001.wav",
            48_000,
        ),
    ];
    let webcam = camera.then_some((
        "webcam",
        TrackType::Webcam,
        "h264",
        "screen.mp4",
        "media/webcam/000001.mp4",
        30,
    ));
    for (id, track_type, codec, fixture, path, timescale) in tracks.into_iter().chain(webcam) {
        std::fs::create_dir_all(root.join(path).parent().unwrap()).unwrap();
        if fixture == "voice.wav" {
            std::fs::write(root.join(path), voice).unwrap();
        } else {
            std::fs::copy(screen, root.join(path)).unwrap_or_else(|e| {
                panic!(
                    "copy {}: {e} (run scripts/make-fixtures.sh)",
                    screen.display()
                )
            });
        }
        let size = std::fs::metadata(root.join(path)).unwrap().len();
        let audio = track_type == TrackType::MicAudio;
        bundle.manifest_mut().tracks.push(TrackDescriptor {
            id: id.into(),
            track_type,
            codec: codec.into(),
            relative_path: path.into(),
            width: (!audio).then_some(320),
            height: (!audio).then_some(180),
            fps: (!audio).then_some(30),
            sample_rate: audio.then_some(48_000),
            channels: audio.then_some(1),
            gaps_total: 0,
            media_timescale: Some(timescale),
        });
        bundle.append_journal(JournalRecord::SegmentCommitted {
            seq: 0,
            track_id: id.into(),
            relative_path: path.into(),
            start_us: 0,
            end_us: length_us,
            size_bytes: size,
            is_keyframe_start: true,
            media_timescale: timescale,
            media_start_value: 0,
            host_anchor_us: 0,
        });
    }
    bundle.manifest_mut().duration_us = length_us;
    bundle.manifest_mut().active_duration_us = length_us;
    bundle.save_manifest();
    root
}

/// `key=value` lines from ffprobe for one stream (`v:0`, `a:0`) or the format.
fn probe(file: &Path, select: Option<&str>, entries: &str) -> Vec<(String, String)> {
    let mut command = std::process::Command::new(crate::media::ffmpeg::ffprobe_path().unwrap());
    command.args(["-v", "error", "-count_packets"]);
    if let Some(stream) = select {
        command.args(["-select_streams", stream]);
    }
    let output = command
        .args(["-show_entries", entries, "-of", "default=nw=1"])
        .arg(file)
        .output()
        .unwrap();
    assert!(output.status.success(), "ffprobe failed on {file:?}");
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter_map(|line| line.split_once('='))
        .map(|(k, v)| (k.trim().to_string(), v.trim().to_string()))
        .collect()
}

fn value<'a>(entries: &'a [(String, String)], key: &str) -> &'a str {
    entries
        .iter()
        .find(|(k, _)| k == key)
        .map(|(_, v)| v.as_str())
        .unwrap_or_else(|| panic!("ffprobe gave no {key}: {entries:?}"))
}

/// Writes the smoke test's 6 s `.aero` recording into `AEROEDITS_SMOKE_RECORDING` and prints
/// its path, for scripts that drive the built app (`scripts/bridge-export-check.sh`).
#[test]
#[ignore]
fn smoke_recording_for_scripts() {
    let dir = std::env::var("AEROEDITS_SMOKE_RECORDING")
        .expect("set AEROEDITS_SMOKE_RECORDING to a folder");
    std::fs::create_dir_all(&dir).unwrap();
    println!("RECORDING={}", recording(Path::new(&dir)).display());
}

#[test]
fn smoke_recording_silence_cut_exports_a_shorter_mp4() {
    if let Some(reason) = missing_tools() {
        eprintln!("SKIPPED smoke test: {reason}");
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let recording = recording(dir.path());
    let folder =
        crate::project::folder::create_project_folder(dir.path(), "Smoke", Some(&recording))
            .unwrap();

    // Open, as the app does.
    let state = AppState::new();
    let opened = open_project_impl(&state, folder.to_string_lossy().into()).unwrap();
    assert_eq!(
        opened.duration_us, FIXTURE_US,
        "the recording opens at its length"
    );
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
        .unwrap_or_else(|| panic!("no mic stream in {:?}", opened.assets));

    // The silence pass: the 2 s of digital silence between the tones, less its margins.
    let found = detect_silence_impl(
        &state,
        opened.project_handle.clone(),
        mic,
        SilenceConfig::default(),
    )
    .unwrap();
    assert_eq!(
        found.suggestions.len(),
        1,
        "one pause: {:?}",
        found.suggestions
    );
    let pause = &found.suggestions[0];
    let removed = pause.end_us - pause.start_us;
    assert!(
        (1_600_000..=2_000_000).contains(&removed),
        "the pause is most of 2.0-4.0 s: {pause:?}"
    );
    assert!(
        pause.start_us >= 1_900_000 && pause.end_us <= 4_100_000,
        "{pause:?}"
    );

    // Cut it out with ripple, as accepting the suggestion does.
    let cut = project_sequence_edit_impl(
        &state,
        opened.project_handle.clone(),
        opened.revision,
        SequenceEdit::DeleteRange {
            ranges: vec![crate::zoom::EditedRange {
                start_us: pause.start_us,
                end_us: pause.end_us,
            }],
            ripple: Some(true),
        },
        None,
    )
    .unwrap();
    let edited_us = FIXTURE_US - removed;
    assert_eq!(cut.duration_us, edited_us);

    // Export the saved edit.
    let output = match std::env::var("AEROEDITS_SMOKE_OUT") {
        Ok(path) if !path.is_empty() => PathBuf::from(path),
        _ => dir.path().join("smoke.mp4"),
    };
    if let Some(parent) = output.parent() {
        std::fs::create_dir_all(parent).unwrap();
    }
    // Export the saved edit as `aeroedits render <project> --out x.mp4 --frames 3` does.
    let request = crate::render_cli::parse(&[
        folder.to_string_lossy().into(),
        "--out".into(),
        output.to_string_lossy().into(),
        "--size".into(),
        "320x180".into(),
        "--frames".into(),
        "3".into(),
    ])
    .unwrap();
    let rendered = crate::render_cli::render(&request, |_, _| {})
        .unwrap_or_else(|message| panic!("render failed: {message}"));
    let written = rendered.video.clone();
    crate::media::release_decoders();
    assert_eq!(rendered.stills.len(), 3, "{rendered:?}");
    for still in rendered.stills.iter().chain(&rendered.contact_sheet) {
        assert!(still.is_file(), "no still {still:?}");
    }
    assert!(written.is_file(), "export wrote {written:?}");

    // Check the file the way a person would with ffprobe.
    let format = probe(&written, None, "format=duration");
    let duration: f64 = value(&format, "duration").parse().unwrap();
    let expected = edited_us as f64 / 1e6;
    assert!(
        (duration - expected).abs() < 0.15,
        "duration {duration:.3} s, expected {expected:.3} s"
    );
    let video = probe(
        &written,
        Some("v:0"),
        "stream=codec_name,width,height,nb_read_packets",
    );
    assert_eq!(value(&video, "codec_name"), "h264");
    assert_eq!(value(&video, "width"), "320");
    assert_eq!(value(&video, "height"), "180");
    let frames: f64 = value(&video, "nb_read_packets").parse().unwrap();
    assert!(
        (frames - expected * 30.0).abs() <= 3.0,
        "{frames} frames for {expected:.3} s at 30 fps"
    );
    let audio = probe(&written, Some("a:0"), "stream=codec_name");
    assert!(
        !value(&audio, "codec_name").is_empty(),
        "the export has a sound stream"
    );
    eprintln!(
        "smoke: {:.3} s recording -> cut {:.3} s of silence -> {} ({duration:.3} s, {frames} frames)",
        FIXTURE_US as f64 / 1e6,
        removed as f64 / 1e6,
        written.display()
    );
}

/// The project made from `recording`, opened as the app opens it, with its mic's sound key.
pub(crate) fn open(
    dir: &Path,
    recording: &Path,
) -> (AppState, crate::project::OpenedProject, PathBuf, String) {
    let folder =
        crate::project::folder::create_project_folder(dir, "Smoke", Some(recording)).unwrap();
    let state = AppState::new();
    let opened = open_project_impl(&state, folder.to_string_lossy().into()).unwrap();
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
        .unwrap_or_else(|| panic!("no mic stream in {:?}", opened.assets));
    (state, opened, folder, mic)
}

/// Exports `folder` with `aeroedits render <folder> --out <out> --size <size>`.
fn render(folder: &Path, out: &Path, size: &str) -> PathBuf {
    let request = crate::render_cli::parse(&[
        folder.to_string_lossy().into(),
        "--out".into(),
        out.to_string_lossy().into(),
        "--size".into(),
        size.into(),
    ])
    .unwrap();
    let rendered = crate::render_cli::render(&request, |_, _| {})
        .unwrap_or_else(|message| panic!("render failed: {message}"));
    crate::media::release_decoders();
    rendered.video
}

/// Where a test's export goes: `AEROEDITS_SMOKE_DIR/<name>.mp4` when set (to look at), else `dir`.
fn output(dir: &Path, name: &str) -> PathBuf {
    let folder = match std::env::var("AEROEDITS_SMOKE_DIR") {
        Ok(path) if !path.is_empty() => PathBuf::from(path),
        _ => dir.to_path_buf(),
    };
    std::fs::create_dir_all(&folder).unwrap();
    let file = folder.join(format!("{name}.mp4"));
    let _ = std::fs::remove_file(&file);
    file
}

/// ffmpeg's output (stdout, stderr) for these arguments; panics when it fails.
fn ffmpeg(args: &[&str]) -> (Vec<u8>, String) {
    let output = std::process::Command::new(crate::media::ffmpeg::ffmpeg_path().unwrap())
        .args(["-hide_banner", "-nostats"])
        .args(args)
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    assert!(output.status.success(), "ffmpeg {args:?}: {stderr}");
    (output.stdout, stderr)
}

/// The loudest sample of `file` from `from` to `to` seconds, mono, 0..1.
fn peak(file: &Path, from: f64, to: f64) -> f32 {
    let (raw, _) = ffmpeg(&[
        "-v",
        "error",
        "-i",
        &file.to_string_lossy(),
        "-ss",
        &format!("{from:.3}"),
        "-t",
        &format!("{:.3}", to - from),
        "-vn",
        "-ac",
        "1",
        "-ar",
        "48000",
        "-f",
        "f32le",
        "-",
    ]);
    raw.chunks_exact(4)
        .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]).abs())
        .fold(0.0, f32::max)
}

/// Integrated loudness of `file`'s sound (EBU R128), in LUFS.
fn loudness(file: &Path) -> f64 {
    let (_, log) = ffmpeg(&[
        "-i",
        &file.to_string_lossy(),
        "-vn",
        "-af",
        "ebur128",
        "-f",
        "null",
        "-",
    ]);
    let summary = log.rsplit("Summary:").next().unwrap();
    summary
        .lines()
        .find_map(|line| line.trim().strip_prefix("I:"))
        .and_then(|rest| rest.trim().trim_end_matches("LUFS").trim().parse().ok())
        .unwrap_or_else(|| panic!("no integrated loudness in {summary}"))
}

/// How many pixels of the frame at `at` seconds are near white (where caption text is drawn;
/// the test pattern has none).
fn white_pixels(file: &Path, at: f64) -> usize {
    let (raw, _) = ffmpeg(&[
        "-v",
        "error",
        "-ss",
        &format!("{at:.3}"),
        "-i",
        &file.to_string_lossy(),
        "-frames:v",
        "1",
        "-f",
        "rawvideo",
        "-pix_fmt",
        "rgb24",
        "-",
    ]);
    raw.chunks_exact(3)
        .filter(|p| p.iter().all(|&c| c > 220))
        .count()
}

/// 6 s of 48 kHz mono: a quiet tone (about -29 LUFS), room sound with one sharp click at
/// 3.0 s, then the tone again.
fn quiet_voice_with_click() -> Vec<u8> {
    let rate = 48_000usize;
    let mut seed = 7u64;
    let samples: Vec<i16> = (0..rate * 6)
        .map(|i| {
            let t = i as f64 / rate as f64;
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            let room = ((seed >> 40) as f64 / (1u64 << 24) as f64 - 0.5) * 0.004;
            let tone = if !(2.0..4.0).contains(&t) {
                0.05 * (std::f64::consts::TAU * 440.0 * t).sin()
            } else {
                0.0
            };
            let since = t - 3.0;
            let click = if (0.0..0.004).contains(&since) {
                let n = i - 3 * rate;
                0.3 * (-(n as f64) / 40.0).exp() * if n % 2 == 0 { 1.0 } else { -1.0 }
            } else {
                0.0
            };
            ((room + tone + click) * i16::MAX as f64) as i16
        })
        .collect();
    crate::fixtures::generate_pcm16_wav(48_000, 1, &samples)
}

/// Voice polish end to end: the mouth-noise pass finds the click, muting it silences it in the
/// export, and loudness normalizing brings the quiet voice to -14 LUFS.
#[test]
fn smoke_mouth_noise_is_muted_and_loudness_is_normalized() {
    if let Some(reason) = missing_tools() {
        eprintln!("SKIPPED smoke test: {reason}");
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let recording = recording_with_voice(dir.path(), &quiet_voice_with_click());
    let source = recording.join("media/mic/000001.wav");
    assert!(
        peak(&source, 2.98, 3.03) > 0.25,
        "the click is in the source"
    );
    let (state, opened, folder, mic) = open(dir.path(), &recording);
    let handle = opened.project_handle.clone();

    let scan = crate::commands::noises::detect_mouth_noises_impl(
        &state,
        handle.clone(),
        mic.clone(),
        crate::dsp::noises::NoiseConfig::default(),
        None,
    )
    .unwrap();
    let click = scan
        .noises
        .iter()
        .find(|n| n.source_start_us <= 3_000_000 && 3_003_000 <= n.source_end_us)
        .unwrap_or_else(|| panic!("no noise over the click at 3.0 s: {:?}", scan.noises));
    let muted = crate::commands::noises::project_noise_mutes_impl(
        &state,
        handle.clone(),
        opened.revision,
        mic,
        click.parts.clone(),
        false,
        None,
    )
    .unwrap();
    let mut audio = state
        .opened_project
        .lock()
        .as_ref()
        .unwrap()
        .document()
        .audio
        .clone();
    audio.normalize = true;
    audio.target_lufs = -14.0;
    crate::commands::project_audio_update_impl(&state, handle, muted.revision, audio).unwrap();
    drop(state);

    let written = render(&folder, &output(dir.path(), "voice-polish"), "320x180");
    let lufs = loudness(&written);
    assert!(
        (lufs + 14.0).abs() <= 1.0,
        "integrated loudness {lufs:.1} LUFS, wanted -14 ±1"
    );
    let at_click = peak(&written, 2.98, 3.03);
    let room = peak(&written, 2.3, 2.8);
    assert!(
        at_click <= room * 1.5 + 0.005,
        "the click is muted: peak {at_click:.3} there, room peaks at {room:.3}"
    );
    eprintln!(
        "smoke: click at 3.0 s found ({} noise(s)) and muted (peak {at_click:.3}, room {room:.3}); {lufs:.1} LUFS",
        scan.noises.len()
    );
}

/// How strong the `hz` tone is in `file` from `from` to `to` seconds (mono, Hann window), in
/// dB of its amplitude: two tones' difference is how far one sits under the other.
fn tone_db(file: &Path, from: f64, to: f64, hz: f64) -> f64 {
    let (raw, _) = ffmpeg(&[
        "-v",
        "error",
        "-i",
        &file.to_string_lossy(),
        "-ss",
        &format!("{from:.3}"),
        "-t",
        &format!("{:.3}", to - from),
        "-vn",
        "-ac",
        "1",
        "-ar",
        "48000",
        "-f",
        "f32le",
        "-",
    ]);
    let samples: Vec<f64> = raw
        .chunks_exact(4)
        .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]) as f64)
        .collect();
    let n = samples.len() as f64;
    let (mut re, mut im, mut window_sum) = (0.0, 0.0, 0.0);
    for (i, sample) in samples.iter().enumerate() {
        let window = 0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / n).cos();
        let phase = std::f64::consts::TAU * hz * i as f64 / 48_000.0;
        re += sample * window * phase.cos();
        im -= sample * window * phase.sin();
        window_sum += window;
    }
    20.0 * (2.0 * (re * re + im * im).sqrt() / window_sum)
        .max(1e-9)
        .log10()
}

/// The faceless presets' sound (FCL-7): a music bed placed under narration (the 440 Hz tone of
/// voice.wav, on the mic) exports at -14 LUFS with the bed (a 330 Hz tone) at least 15 dB under
/// the speech, and still playing where nobody speaks.
#[test]
fn smoke_faceless_bed_sits_under_the_narration() {
    use crate::music_library as library;
    if let Some(reason) = missing_tools() {
        eprintln!("SKIPPED smoke test: {reason}");
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let recording = recording(dir.path());
    let (state, opened, folder, _) = open(dir.path(), &recording);
    let handle = opened.project_handle.clone();
    let opened = crate::commands::preset::project_preset_set_impl(
        &state,
        handle.clone(),
        opened.revision,
        crate::preset::FACELESS_LONG.into(),
        crate::commands::preset::PresetTarget::Video,
    )
    .unwrap();

    // A 12 s bed (the library takes ten seconds or more) at about -21 dBFS.
    let bed = dir.path().join("bed.wav");
    ffmpeg(&[
        "-v",
        "error",
        "-f",
        "lavfi",
        "-i",
        "sine=frequency=330:duration=12:sample_rate=48000",
        &bed.to_string_lossy(),
    ]);
    // The music library is the app's own folder, shared by these tests: one at a time.
    let _library = library::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let library_dir = library::dir();
    let track = library::add(
        &library_dir,
        &bed,
        Some("Smoke bed".into()),
        vec!["calm".into()],
        crate::sequence::Licence {
            kind: crate::sequence::LicenceKind::NoCredit,
            source: None,
        },
    )
    .unwrap();
    let placed = crate::commands::music::project_music_place_impl(
        &state,
        handle,
        opened.revision,
        track.id.clone(),
        0,
        None,
        false,
        false,
        None,
    );
    let placed = placed.unwrap();
    assert_eq!(
        placed.bed.under_speech_db, None,
        "the preset already keeps music under the speech"
    );
    let under = state
        .opened_project
        .lock()
        .as_ref()
        .unwrap()
        .document()
        .audio
        .music_under_speech_db;
    assert_eq!(under, Some(library::DEFAULT_UNDER_SPEECH_DB));
    drop(state);

    // The project plays the library's file in place: it goes once the render is done.
    let written = render(&folder, &output(dir.path(), "faceless-bed"), "320x180");
    library::remove(&library_dir, &track.id).unwrap();
    let lufs = loudness(&written);
    assert!(
        (lufs + 14.0).abs() <= 1.0,
        "integrated loudness {lufs:.1} LUFS, wanted -14 ±1"
    );
    // Past the bed's 1 s fade-in, while the voice speaks; then in the voice's pause.
    let speech = tone_db(&written, 1.2, 1.9, 440.0);
    let music = tone_db(&written, 1.2, 1.9, 330.0);
    let in_pause = tone_db(&written, 2.3, 3.2, 330.0);
    assert!(
        speech - music >= 15.0,
        "bed {:.1} dB under the speech ({speech:.1} vs {music:.1} dB), wanted 15 or more",
        speech - music
    );
    assert!(
        in_pause > -50.0 && (in_pause - music).abs() <= 3.0,
        "the bed plays on in the pause at the same level ({in_pause:.1} vs {music:.1} dB)"
    );
    eprintln!(
        "smoke: faceless bed {:.1} dB under the narration, {in_pause:.1} dB in the pause; {lufs:.1} LUFS",
        speech - music
    );
}

/// Research measures the sound under the voice (RES-7) on our own export: a music bed under
/// the narration and a punch placed in the voice's pause. It finds the bed, how far under the
/// voice it sits (within 3 dB of the tones' measured gap) and the punch in the pause.
#[test]
fn research_reads_the_bed_and_a_hit_under_our_own_export() {
    use crate::music_library as library;
    if let Some(reason) = missing_tools() {
        eprintln!("SKIPPED: {reason}");
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let recording = recording(dir.path());
    let (state, opened, folder, _) = open(dir.path(), &recording);
    let handle = opened.project_handle.clone();
    let opened = crate::commands::preset::project_preset_set_impl(
        &state,
        handle.clone(),
        opened.revision,
        crate::preset::FACELESS_LONG.into(),
        crate::commands::preset::PresetTarget::Video,
    )
    .unwrap();
    let bed = dir.path().join("bed.wav");
    ffmpeg(&[
        "-v",
        "error",
        "-f",
        "lavfi",
        "-i",
        "sine=frequency=330:duration=12:sample_rate=48000",
        &bed.to_string_lossy(),
    ]);
    // The music library is the app's own folder, shared by these tests: one at a time.
    let _library = library::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let library_dir = library::dir();
    let track = library::add(
        &library_dir,
        &bed,
        Some("Smoke bed for research".into()),
        vec!["calm".into()],
        crate::sequence::Licence {
            kind: crate::sequence::LicenceKind::NoCredit,
            source: None,
        },
    )
    .unwrap();
    let placed = crate::commands::music::project_music_place_impl(
        &state,
        handle.clone(),
        opened.revision,
        track.id.clone(),
        0,
        None,
        false,
        false,
        None,
    )
    .unwrap();
    crate::commands::sounds::project_sound_place_impl(
        &state,
        handle,
        placed.project.revision,
        "hit-punch".into(),
        2_800_000,
        None,
    )
    .unwrap();
    drop(state);
    let written = render(&folder, &output(dir.path(), "research-sound"), "320x180");
    library::remove(&library_dir, &track.id).unwrap();

    let speech = [(0, 2_000_000), (4_000_000, 6_000_000)];
    let read = crate::media::sound_read::read(&written, 0, 6_000_000, &speech, &|| false).unwrap();
    let measured = tone_db(&written, 1.2, 1.9, 440.0) - tone_db(&written, 1.2, 1.9, 330.0);
    let under = read.bed_under_voice_db().expect("a bed under the voice") as f64;
    assert!(
        (under - measured).abs() <= 3.0,
        "bed {under:.1} dB under the voice, the tones say {measured:.1}: {read:?}"
    );
    assert!(
        read.bed
            .iter()
            .any(|&(a, b)| a <= 2_000_000 && b >= 4_000_000),
        "the bed plays through the pause: {:?}",
        read.bed
    );
    let hit = read
        .hits
        .iter()
        .find(|h| h.at_us.abs_diff(2_800_000) <= 100_000)
        .unwrap_or_else(|| panic!("the punch at 2.8 s is found: {:?}", read.hits));
    assert!(!hit.in_speech);
    assert!(
        read.hits
            .iter()
            .all(|h| h.at_us.abs_diff(2_800_000) <= 1_000_000),
        "nothing else hits: {:?}",
        read.hits
    );
    eprintln!(
        "smoke: research sound: bed {under:.1} dB under the voice (tones {measured:.1}), \
         punch at {:.2} s for {:.2} s, {:+.0} dB against the voice",
        hit.at_us as f64 / 1e6,
        hit.length_us as f64 / 1e6,
        hit.over_db
    );
}

/// The look check (KIT-9) on a screen recording with a transcript: one board, a row a style
/// (its frame with a caption, 9:16, its graphic light and dark), drawn in under a minute;
/// the graphic's light and dark differ, and nothing about the project changes.
#[test]
fn smoke_look_check_board() {
    use crate::transcript::{store, test_word, ProviderKind, Transcript};
    if let Some(reason) = missing_tools() {
        eprintln!("SKIPPED smoke test: {reason}");
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let recording = recording(dir.path());
    let (state, opened, folder, mic) = open(dir.path(), &recording);
    store::save_transcript(
        &folder,
        &Transcript::new(
            mic,
            ProviderKind::ElevenLabs,
            "scribe_v2".into(),
            None,
            vec![
                test_word("Pick", 1_500, 1_900),
                test_word("a", 1_950, 2_050),
                test_word("look.", 2_100, 2_700),
            ],
        ),
    )
    .unwrap();
    let started = std::time::Instant::now();
    let (png, said) = crate::mcp::look_check::board(&state, &[]).unwrap();
    let took = started.elapsed();
    let board = image::load_from_memory(&png).unwrap().to_rgba8();
    if let Ok(out) = std::env::var("AEROEDITS_SMOKE_DIR") {
        if !out.is_empty() {
            std::fs::create_dir_all(&out).unwrap();
            std::fs::write(std::path::Path::new(&out).join("look-check.png"), &png).unwrap();
        }
    }
    assert!(took.as_secs() < 60, "{took:?}");
    assert!(board.width() < 1800, "{}", board.width());
    assert!(said.contains("- Style: 1 App (saved), 2 "), "{said}");
    assert!(said.contains("saying \"Pick a look.\""), "{said}");
    if said.contains("Graphics not drawn") {
        eprintln!("smoke: look check without graphics (no renderer): {said}");
    } else {
        // The first row's graphic, light then dark (the third and fourth tiles of four).
        let cell = (board.width() / 4) as f64;
        let mean = |col: f64| {
            let (mut sum, mut n) = (0u64, 0u64);
            let x0 = (cell * col + cell * 0.2) as u32;
            for y in 40..200 {
                for x in x0..x0 + (cell * 0.6) as u32 {
                    let p = board.get_pixel(x, y);
                    sum += p[0] as u64 + p[1] as u64 + p[2] as u64;
                    n += 3;
                }
            }
            sum as f64 / n as f64
        };
        let (light, dark) = (mean(2.0), mean(3.0));
        assert!(
            light - dark > 40.0,
            "the graphic's light {light:.0} and dark {dark:.0} differ too little"
        );
        eprintln!("smoke: graphic light {light:.0} vs dark {dark:.0}");
    }
    let after = state
        .opened_project
        .lock()
        .as_ref()
        .unwrap()
        .document()
        .revision;
    assert_eq!(after, opened.revision, "the look check changes nothing");
    eprintln!("smoke: look check board in {took:?}");
}

/// A 9:16 project exports portrait (a landscape size asked for is turned) with its captions
/// drawn from the transcript.
#[test]
fn smoke_portrait_export_draws_captions() {
    use crate::transcript::{store, test_word, ProviderKind, Transcript};
    if let Some(reason) = missing_tools() {
        eprintln!("SKIPPED smoke test: {reason}");
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let recording = recording(dir.path());
    let (state, opened, folder, mic) = open(dir.path(), &recording);
    let handle = opened.project_handle.clone();
    store::save_transcript(
        &folder,
        &Transcript::new(
            mic,
            ProviderKind::ElevenLabs,
            "scribe_v2".into(),
            None,
            vec![test_word("HELLO", 0, 900), test_word("WORLD", 1000, 1900)],
        ),
    )
    .unwrap();
    let (mut layout, mut captions) = {
        let opened = state.opened_project.lock();
        let document = opened.as_ref().unwrap().document();
        (document.layout.clone(), document.captions.clone())
    };
    layout.aspect_ratio = "9:16".into();
    let laid = crate::commands::project_layout_update_impl(
        &state,
        handle.clone(),
        opened.revision,
        layout,
        None,
    )
    .unwrap();
    captions.enabled = true;
    crate::commands::project_captions_update_impl(&state, handle, laid.revision, captions).unwrap();
    drop(state);

    let written = render(
        &folder,
        &output(dir.path(), "portrait-captions"),
        "1280x720",
    );
    let video = probe(&written, Some("v:0"), "stream=width,height");
    assert_eq!(
        (value(&video, "width"), value(&video, "height")),
        ("720", "1280"),
        "a 9:16 project exports portrait"
    );
    // "HELLO" shows from 0 to 0.9 s, nothing from 2 s on.
    let (with_word, without) = (white_pixels(&written, 0.5), white_pixels(&written, 3.0));
    assert!(
        with_word > 1_000 && without * 10 < with_word,
        "caption text: {with_word} white pixels with a word, {without} without"
    );
    eprintln!(
        "smoke: 9:16 project -> 720x1280 export; caption \"HELLO\" is {with_word} white pixels \
         at 0.5 s, {without} at 3.0 s -> {}",
        written.display()
    );
}

/// CAP-1: a 9:16 short's captions break at whole phrases. A sentence whose lines would end on
/// "the big" by width alone is laid out, checked line by line, and exported
/// for its frames.
#[test]
fn smoke_short_captions_break_at_whole_phrases() {
    use crate::transcript::{store, test_word, ProviderKind, Transcript};
    if let Some(reason) = missing_tools() {
        eprintln!("SKIPPED smoke test: {reason}");
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let recording = recording(dir.path());
    let (state, opened, folder, mic) = open(dir.path(), &recording);
    let handle = opened.project_handle.clone();
    let said = "Now click the big green button to open the settings menu.";
    let words = said
        .split(' ')
        .enumerate()
        .map(|(i, w)| test_word(w, i as u64 * 420, i as u64 * 420 + 380))
        .collect();
    store::save_transcript(
        &folder,
        &Transcript::new(
            mic,
            ProviderKind::ElevenLabs,
            "scribe_v2".into(),
            None,
            words,
        ),
    )
    .unwrap();
    let (mut layout, mut captions) = {
        let opened = state.opened_project.lock();
        let document = opened.as_ref().unwrap().document();
        (document.layout.clone(), document.captions.clone())
    };
    layout.aspect_ratio = "9:16".into();
    let laid = crate::commands::project_layout_update_impl(
        &state,
        handle.clone(),
        opened.revision,
        layout,
        None,
    )
    .unwrap();
    captions.enabled = true;
    captions.max_words = 6;
    captions.max_lines = 2;
    crate::commands::project_captions_update_impl(&state, handle, laid.revision, captions).unwrap();
    let lines: Vec<Vec<String>> = {
        let opened = state.opened_project.lock();
        let reader = opened.as_ref().unwrap();
        let document = reader.document();
        let look = crate::captions::CaptionLook::of(document);
        let (_, cues) = crate::commands::transcript::caption_cues(reader, None, false).unwrap();
        cues.unwrap()
            .iter()
            .map(|(_, cue)| crate::captions::cue_lines(cue, &document.captions, &look, 720, 1280))
            .collect()
    };
    drop(state);
    eprintln!("smoke: short caption lines {lines:?}");
    let ends = ["the", "big", "green"];
    for line in lines.iter().flatten() {
        let last = line.rsplit(' ').next().unwrap_or_default().to_lowercase();
        assert!(
            !ends.contains(&last.as_str()),
            "a line ends on {last:?}: {lines:?}"
        );
    }
    assert!(
        lines.iter().any(|cue| cue.len() == 2),
        "a caption on two lines: {lines:?}"
    );

    let written = render(&folder, &output(dir.path(), "short-phrases"), "720x1280");
    assert!(white_pixels(&written, 1.0) > 1_000, "captions drawn");
    eprintln!(
        "smoke: CAP-1 short captions at whole phrases -> {}",
        written.display()
    );
}

/// GUIDE-1: a written guide from a tutorial. The 6 s recording gets three clicks (two in one
/// sentence) and a transcript; the guide folder holds a page, Markdown, a pinned comment and a
/// screenshot per step. With `AEROEDITS_SMOKE_DIR` the folder is copied there to look at.
#[test]
fn smoke_tutorial_guide_from_clicks() {
    use crate::transcript::{store, test_word, ProviderKind, Transcript};
    if let Some(reason) = missing_tools() {
        eprintln!("SKIPPED smoke test: {reason}");
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let recording = recording(dir.path());
    let telemetry = recording.join("telemetry");
    std::fs::create_dir_all(&telemetry).unwrap();
    std::fs::write(
        telemetry.join("geometry.jsonl"),
        r#"{"geometry_id":"g1","t_us":0,"physical_width":320,"physical_height":180,"scale_factor":1,"crop_x":0,"crop_y":0,"crop_width":320,"crop_height":180}"#,
    )
    .unwrap();
    let click = |seq: u64, t_us: u64, x: f64, y: f64| {
        format!(
            r#"{{"version":1,"seq":{seq},"t_us":{t_us},"geometry_id":"g1","kind":"click","norm_x":{x},"norm_y":{y},"inside_source":true,"visible":true}}"#
        )
    };
    let lines = [
        click(0, 1_700_000, 0.2, 0.3),
        click(1, 3_300_000, 0.6, 0.4),
        click(2, 4_000_000, 0.7, 0.6),
    ];
    std::fs::write(telemetry.join("events.jsonl"), lines.join("\n")).unwrap();
    let (state, opened, folder, mic) = open(dir.path(), &recording);
    let said = [
        ("Today", 0, 300),
        ("we", 320, 500),
        ("change", 520, 800),
        ("the", 820, 900),
        ("theme.", 920, 1300),
        ("First", 1400, 1600),
        ("open", 1620, 1800),
        ("the", 1820, 1900),
        ("menu.", 1920, 2300),
        ("(laughter)", 2400, 2900),
        ("Then", 3000, 3200),
        ("pick", 3220, 3400),
        ("settings", 3420, 3800),
        ("and", 3820, 3900),
        ("appearance.", 3920, 4500),
    ];
    // A sound Scribe tags is no step's words.
    let words: Vec<_> = said
        .iter()
        .map(|&(w, a, b)| {
            let mut word = test_word(w, a, b);
            if w.starts_with('(') {
                word.kind = crate::transcript::WordKind::AudioEvent;
            }
            word
        })
        .collect();
    let save = |language: Option<&str>, words: Vec<_>| {
        store::save_transcript(
            &folder,
            &Transcript::new(
                mic.clone(),
                ProviderKind::ElevenLabs,
                "scribe_v2".into(),
                language.map(str::to_string),
                words,
            ),
        )
        .unwrap();
    };
    save(None, words.clone());
    let export = || {
        crate::commands::export_file_impl(
            &state,
            opened.project_handle.clone(),
            None,
            crate::export::files::FileKind::Guide,
            None,
            &mut |_| {},
        )
        .unwrap()
    };
    let guide = export();
    assert!(guide.ends_with("Smoke guide"), "{}", guide.display());
    let md = std::fs::read_to_string(guide.join("guide.md")).unwrap();
    assert_eq!(
        md,
        "# Smoke\n\nToday we change the theme.\n\n\
         ### Step 1 (0:01)\n\nFirst open the menu.\n\n![Step 1](step-01.jpg)\n\n\
         ### Step 2 (0:03)\n\nThen pick settings and appearance.\n\n![Step 2](step-02.jpg)\n"
    );
    assert_eq!(
        std::fs::read_to_string(guide.join("pinned comment.txt")).unwrap(),
        "Steps in this video:\n0:01 First open the menu\n0:03 Then pick settings and appearance\n"
    );
    assert!(std::fs::read_to_string(guide.join("index.html"))
        .unwrap()
        .contains("<img src=\"step-02.jpg\""));
    for n in [1, 2] {
        let shot = image::open(guide.join(format!("step-0{n}.jpg"))).unwrap();
        assert_eq!(shot.width(), 1280, "step {n}");
    }
    assert!(!guide.join("step-03.jpg").exists());
    // Said in Greek, the guide's own words are Greek too.
    save(Some("el"), words);
    let greek = export();
    let md = std::fs::read_to_string(greek.join("guide.md")).unwrap();
    assert!(md.contains("### Βήμα 1 (0:01)"), "{md}");
    assert!(std::fs::read_to_string(greek.join("pinned comment.txt"))
        .unwrap()
        .starts_with("Τα βήματα του βίντεο:\n"));
    assert!(std::fs::read_to_string(greek.join("index.html"))
        .unwrap()
        .contains("<html lang=\"el\">"));
    if let Ok(out) = std::env::var("AEROEDITS_SMOKE_DIR") {
        let to = Path::new(&out).join("guide");
        std::fs::create_dir_all(&to).unwrap();
        for entry in std::fs::read_dir(&guide).unwrap().flatten() {
            std::fs::copy(entry.path(), to.join(entry.file_name())).unwrap();
        }
    }
    eprintln!(
        "smoke: GUIDE-1 written guide, 2 steps -> {}",
        guide.display()
    );
}

/// HYP-2: a snap zoom (1.5x on the top left of the screen, reached in 2 frames, eased back)
/// at 0.8-1.8 s, a shake at 2.3-3.1 s and a white flash at 4.4-4.8 s, exported; six frames
/// at 0.5, 1.5 ... 5.5 s land on each. The flash is checked by the frame's mean level; the
/// zoom and shake are looked at in the frames.
#[test]
fn smoke_snap_zoom_shake_and_flash() {
    use crate::commands::effects::project_effect_add_with_impl;
    use crate::effects::{Area, EffectKind, Hype};
    if let Some(reason) = missing_tools() {
        eprintln!("SKIPPED smoke test: {reason}");
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let recording = recording(dir.path());
    let (state, opened, folder, _) = open(dir.path(), &recording);
    let handle = opened.project_handle.clone();
    let mut revision = opened.revision;
    let whole = Area {
        x: 0.0,
        y: 0.0,
        w: 1.0,
        h: 1.0,
    };
    for (kind, at, length, area, hype) in [
        (
            EffectKind::SnapZoom,
            800_000,
            1_000_000,
            Area {
                x: 0.2,
                y: 0.2,
                w: 0.2,
                h: 0.2,
            },
            Hype {
                frames: Some(2),
                ease_out: true,
                ..Hype::default()
            },
        ),
        (
            EffectKind::Shake,
            2_300_000,
            800_000,
            whole,
            Hype::default(),
        ),
        (
            EffectKind::Flash,
            4_400_000,
            400_000,
            whole,
            Hype::default(),
        ),
    ] {
        let amount = (kind == EffectKind::SnapZoom).then_some(1.5);
        revision = project_effect_add_with_impl(
            &state,
            handle.clone(),
            revision,
            kind,
            at,
            length,
            area,
            amount,
            Some(hype),
        )
        .unwrap_or_else(|e| panic!("add {kind:?}: {e}"))
        .project
        .revision;
    }
    drop(state);
    let written = render(&folder, &output(dir.path(), "hype-effects"), "1280x720");
    let (flash, after) = (mean_level(&written, 4.45), mean_level(&written, 5.0));
    assert!(
        flash > after + 60.0,
        "flash: mean level {flash:.0} at 4.45 s, {after:.0} at 5.0 s"
    );
    eprintln!(
        "smoke: snap zoom 0.8-1.8 s, shake 2.3-3.1 s, flash 4.4-4.8 s (mean level {flash:.0} \
         at 4.45 s, {after:.0} at 5.0 s) -> {}",
        written.display()
    );
}

/// FX-5 on the screen: the same recording exported as filmed and in a style whose screen is a
/// stop brighter.
#[test]
fn smoke_brighter_screen() {
    if let Some(reason) = missing_tools() {
        eprintln!("SKIPPED smoke test: {reason}");
        return;
    }
    let style = crate::style::Style::default()
        .patched(&serde_json::json!({ "frame": { "screen": { "grade": { "exposure": 1.0 } } } }))
        .unwrap();
    crate::style::store::save(&crate::style::store::StyleInput {
        name: "Brighter screen".into(),
        previous: None,
        style,
        design: None,
    })
    .unwrap();
    let dir = tempfile::tempdir().unwrap();
    let recording = recording(dir.path());
    let (state, opened, folder, _) = open(dir.path(), &recording);
    let plain = render(&folder, &output(dir.path(), "screen-as-filmed"), "640x360");
    crate::commands::style::project_style_set_impl(
        &state,
        opened.project_handle.clone(),
        opened.revision,
        "Brighter screen".into(),
    )
    .unwrap();
    drop(state);
    let bright = render(&folder, &output(dir.path(), "screen-brighter"), "640x360");
    let (before, after) = (mean_level(&plain, 1.0), mean_level(&bright, 1.0));
    assert!(
        after > before + 5.0,
        "mean level {before:.0} as filmed, {after:.0} a stop brighter"
    );
    eprintln!("smoke: screen a stop brighter, mean level {before:.0} -> {after:.0}");
}

/// GRD-1: the camera's colour is measured from the project's own files, and a project with no
/// camera says so.
#[test]
fn smoke_camera_colour_is_measured() {
    if let Some(reason) = missing_tools() {
        eprintln!("SKIPPED smoke test: {reason}");
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let recording = recording(dir.path());
    let (state, opened, folder, _) = open(dir.path(), &recording);
    let handle = Some(opened.project_handle.clone());
    let mut document = state
        .opened_project
        .lock()
        .as_ref()
        .unwrap()
        .document()
        .clone();
    for stream in document.assets.iter_mut().flat_map(|a| &mut a.streams) {
        if stream.role == crate::sequence::Role::Webcam {
            stream.role = crate::sequence::Role::Screen;
        }
    }
    let none = crate::render::auto_grade::measure_camera(&folder, &document, &mut |_| true);
    assert_eq!(none.unwrap_err(), "This project has no camera footage");
    // The screen's file, read as if it were the camera's.
    for stream in document.assets.iter_mut().flat_map(|a| &mut a.streams) {
        if stream.role == crate::sequence::Role::Screen {
            stream.role = crate::sequence::Role::Webcam;
        }
    }
    let mut heard = Vec::new();
    let found = crate::render::auto_grade::measure_camera(&folder, &document, &mut |f| {
        heard.push(f);
        true
    })
    .unwrap();
    assert!(heard.len() > 2 && heard.is_sorted(), "{heard:?}");
    assert!(heard[0] == 0.0 && *heard.last().unwrap() > 0.8, "{heard:?}");
    // Told to stop half way, it answers nothing.
    let stopped = crate::render::auto_grade::measure_camera(&folder, &document, &mut |f| f < 0.5);
    assert_eq!(stopped.unwrap_err(), crate::render::auto_grade::STOPPED);
    // One clip alone, over what it plays: its frames are read from its own stretch.
    let mut clip = document
        .sequence
        .clips()
        .map(|(_, c)| c)
        .find(|c| {
            crate::face::camera_streams(&document).contains(&(c.asset.clone(), c.stream.clone()))
        })
        .unwrap()
        .clone();
    clip.in_us += 1_000_000;
    clip.duration_us = 2_000_000;
    let own = crate::render::auto_grade::measure_clip(&folder, &document, &clip, false, &mut |f| {
        (0.0..=1.0).contains(&f)
    })
    .unwrap();
    assert!((-0.5..=0.5).contains(&own.exposure), "{own:?}");
    assert!(crate::render::auto_grade::main_camera(&document, &clip).is_none());
    // No face in it, so never more than half a stop brighter.
    assert!((-0.5..=0.5).contains(&found.exposure), "{found:?}");
    assert!((0.0..=0.3).contains(&found.contrast), "{found:?}");
    assert!(crate::commands::style::camera_colour_impl(&state, Some("other".into())).is_err());
    let _ = crate::commands::style::camera_colour_impl(&state, handle);
    eprintln!("smoke: camera colour measured {found:?}");
}

/// HYP-6: a freeze frame with a spotlight and an arrow (1.0-2.6 s), a pitched word (0.5-0.9 s), an echoed
/// word (1.7-2.0 s, its repeats in the pause), a music drop (2.8-3.6 s, back in with a hit)
/// and a bleep (4.2-4.6 s), over a 330 Hz bed under the 440 Hz voice. The sound is checked
/// by the tones' levels, the freeze by two of its frames being the same and its arrow by
/// its colour by the box.
#[test]
fn smoke_freeze_music_drop_voice_and_bleep() {
    use crate::commands::effects::project_effect_add_with_impl;
    use crate::effects::{Area, EffectKind, Hype};
    use crate::music_library as library;
    if let Some(reason) = missing_tools() {
        eprintln!("SKIPPED smoke test: {reason}");
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let recording = recording(dir.path());
    let (state, opened, folder, _) = open(dir.path(), &recording);
    let handle = opened.project_handle.clone();
    let opened = crate::commands::preset::project_preset_set_impl(
        &state,
        handle.clone(),
        opened.revision,
        crate::preset::FACELESS_LONG.into(),
        crate::commands::preset::PresetTarget::Video,
    )
    .unwrap();
    let bed = dir.path().join("bed.wav");
    ffmpeg(&[
        "-v",
        "error",
        "-f",
        "lavfi",
        "-i",
        "sine=frequency=330:duration=12:sample_rate=48000",
        &bed.to_string_lossy(),
    ]);
    // The music library is the app's own folder, shared by these tests: one at a time.
    let _library = library::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let library_dir = library::dir();
    let track = library::add(
        &library_dir,
        &bed,
        Some("Smoke bed for extras".into()),
        vec!["calm".into()],
        crate::sequence::Licence {
            kind: crate::sequence::LicenceKind::NoCredit,
            source: None,
        },
    )
    .unwrap();
    let mut revision = crate::commands::music::project_music_place_impl(
        &state,
        handle.clone(),
        opened.revision,
        track.id.clone(),
        0,
        None,
        false,
        false,
        None,
    )
    .unwrap()
    .project
    .revision;
    let whole = Area {
        x: 0.0,
        y: 0.0,
        w: 1.0,
        h: 1.0,
    };
    let spot = Area {
        x: 0.3,
        y: 0.3,
        w: 0.4,
        h: 0.4,
    };
    for (kind, at, length, area) in [
        (EffectKind::Freeze, 1_000_000, 1_600_000, spot),
        (EffectKind::PitchUp, 500_000, 400_000, whole),
        (EffectKind::Echo, 1_700_000, 300_000, whole),
        (EffectKind::MusicDrop, 2_800_000, 800_000, whole),
        (EffectKind::Bleep, 4_200_000, 400_000, whole),
    ] {
        revision = project_effect_add_with_impl(
            &state,
            handle.clone(),
            revision,
            kind,
            at,
            length,
            area,
            None,
            (kind == EffectKind::Freeze).then(|| Hype {
                arrow: true,
                ..Hype::default()
            }),
        )
        .unwrap_or_else(|e| panic!("add {kind:?}: {e}"))
        .project
        .revision;
    }
    // The music drop's hit, as the `effects` tool places it.
    crate::commands::sounds::project_sound_place_impl(
        &state,
        handle,
        revision,
        "hit-boom".into(),
        3_600_000,
        None,
    )
    .unwrap();
    drop(state);
    let written = render(&folder, &output(dir.path(), "hype-extras"), "1280x720");
    library::remove(&library_dir, &track.id).unwrap();

    let db = |from: f64, to: f64, hz: f64| tone_db(&written, from, to, hz);
    // Pitched: the word plays at 660 Hz, not 440.
    let (pitched, plain) = (db(0.55, 0.85, 660.0), db(0.55, 0.85, 440.0));
    let voice = db(0.1, 0.45, 440.0);
    assert!(
        pitched > plain + 10.0 && pitched > voice - 12.0,
        "pitch up: 660 Hz {pitched:.1} dB, 440 Hz {plain:.1} dB (voice {voice:.1} dB)"
    );
    // Echo: the voice sounds on in the pause, quieter each repeat.
    let echo = db(2.08, 2.3, 440.0);
    let silent = db(3.0, 3.5, 440.0);
    assert!(
        echo > silent + 20.0 && echo < voice,
        "echo: 440 Hz {echo:.1} dB in the pause, {silent:.1} dB later, voice {voice:.1} dB"
    );
    // Music drop: the bed stops, then comes back (with the hit).
    let (bed_before, bed_dropped, bed_back) = (
        db(2.56, 2.79, 330.0),
        db(2.9, 3.5, 330.0),
        db(3.75, 3.98, 330.0),
    );
    assert!(
        bed_dropped < bed_before - 30.0 && bed_back > bed_dropped + 20.0,
        "music drop: bed {bed_before:.1} dB before, {bed_dropped:.1} dB in it, {bed_back:.1} dB after"
    );
    let (hit, quiet) = (peak(&written, 3.5, 3.9), peak(&written, 3.0, 3.4));
    assert!(
        hit > 4.0 * quiet.max(0.01),
        "hit: peak {hit:.3}, {quiet:.3} in the drop"
    );
    // Bleep: a 1 kHz tone over the word, the voice gone.
    let (tone, under) = (db(4.25, 4.55, 1_000.0), db(4.25, 4.55, 440.0));
    let voice_after = db(4.7, 5.0, 440.0);
    assert!(
        tone > voice_after - 10.0 && under < voice_after - 30.0,
        "bleep: 1 kHz {tone:.1} dB, 440 Hz {under:.1} dB under it, voice {voice_after:.1} dB"
    );
    // Freeze: two frames of it are the same picture; two frames after it are not.
    let frame = |at: f64| {
        ffmpeg(&[
            "-v",
            "error",
            "-ss",
            &format!("{at:.3}"),
            "-i",
            &written.to_string_lossy(),
            "-frames:v",
            "1",
            "-f",
            "rawvideo",
            "-pix_fmt",
            "rgb24",
            "-",
        ])
        .0
    };
    let change = |a: f64, b: f64| {
        let (x, y) = (frame(a), frame(b));
        x.iter()
            .zip(&y)
            .map(|(p, q)| f64::from(p.abs_diff(*q)))
            .sum::<f64>()
            / x.len().max(1) as f64
    };
    let (held, moving) = (change(1.4, 2.2), change(3.0, 3.8));
    assert!(
        held < 1.5 && moving > held + 2.0,
        "freeze: frames change {held:.2} in it, {moving:.2} after"
    );
    // Its arrow: its amber (255, 214, 10) below and right of the box (the canvas's lower
    // right quarter, clear of the fixture's yellow bar) while it holds, none after.
    let yellow = |at: f64| {
        frame(at)
            .chunks_exact(3)
            .enumerate()
            .filter(|(i, p)| {
                let (x, y) = (i % 1280, i / 1280);
                x >= 640 && y >= 400 && p[0] > 200 && (170..236).contains(&p[1]) && p[2] < 90
            })
            .count()
    };
    let (arrow, after) = (yellow(1.8), yellow(3.0));
    assert!(
        arrow > 800 && after < arrow / 10,
        "freeze arrow: {arrow} yellow pixels in it, {after} after"
    );
    let lufs = loudness(&written);
    eprintln!(
        "smoke: extras: freeze 1.0-2.6 s (frames change {held:.2} in it, {moving:.2} after, \
         arrow {arrow} yellow px); \
         pitch up 660 Hz {pitched:.1} dB vs 440 Hz {plain:.1} dB; echo {echo:.1} dB in the \
         pause (voice {voice:.1}); music drop bed {bed_before:.1} -> {bed_dropped:.1} -> \
         {bed_back:.1} dB, hit peak {hit:.2}; bleep 1 kHz {tone:.1} dB, voice under it \
         {under:.1} dB; {lufs:.1} LUFS -> {}",
        written.display()
    );
}

/// HYP-4: three pop words at 16:9 ("NO WAY" at 0.3 s, "+1 STAR" at 2.0 s, "LET'S GO" at
/// 4.3 s), exported; six frames at 0.5, 1.5 ... 5.5 s show two bouncing in, one settled and
/// three without. The settled word is checked by its accent pixels against a frame without
/// (the test screen's own bars count some too).
#[test]
fn smoke_pop_words() {
    if let Some(reason) = missing_tools() {
        eprintln!("SKIPPED smoke test: {reason}");
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let recording = recording(dir.path());
    let (state, opened, folder, _) = open(dir.path(), &recording);
    let words = [
        ("no way", 300_000),
        ("+1 star", 2_000_000),
        ("let's go", 4_300_000),
    ];
    crate::commands::pop_words::project_pop_words_edit_impl(
        &state,
        opened.project_handle.clone(),
        opened.revision,
        words.iter().map(|(t, at)| (t.to_string(), *at)).collect(),
        Vec::new(),
    )
    .unwrap();
    let accent = {
        let opened = state.opened_project.lock();
        let document = opened.as_ref().unwrap().document();
        assert_eq!(document.pop_words.len(), 3);
        crate::captions::CaptionLook::of(document).accent
    };
    let accent = crate::project::layout::parse_hex_rgb(&accent).unwrap();
    drop(state);
    let written = render(&folder, &output(dir.path(), "pop-words"), "1280x720");
    let lit = |at: f64| {
        let (raw, _) = ffmpeg(&[
            "-v",
            "error",
            "-ss",
            &format!("{at:.3}"),
            "-i",
            &written.to_string_lossy(),
            "-frames:v",
            "1",
            "-f",
            "rawvideo",
            "-pix_fmt",
            "rgb24",
            "-",
        ]);
        raw.chunks_exact(3)
            .filter(|p| (0..3).all(|i| p[i].abs_diff(accent[i]) < 40))
            .count()
    };
    let (with_word, without) = (lit(2.6), lit(3.5));
    assert!(
        with_word > without * 3 + 2_000,
        "pop word: {with_word} accent pixels at 2.6 s, {without} at 3.5 s"
    );
    eprintln!(
        "smoke: pop words at 0.3, 2.0, 4.3 s; {with_word} accent pixels at 2.6 s, {without} \
         at 3.5 s -> {}",
        written.display()
    );
}

/// HYP-3: the hype pass on three moments of a quiet take (a strong shock at 1.0 s, a win at
/// 3.0 s, a joke at 4.6 s): each sound plays loudest on its beat, the take stays quiet between
/// them, and the shock's shake and pop word and the win's snap zoom are in the frames.
#[test]
fn smoke_hype_pass() {
    use crate::moments::{Kind, Moment};
    if let Some(reason) = missing_tools() {
        eprintln!("SKIPPED smoke test: {reason}");
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let rate = 48_000usize;
    let mut seed = 3u64;
    let room: Vec<i16> = (0..rate * 6)
        .map(|_| {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (((seed >> 40) as f64 / (1u64 << 24) as f64 - 0.5) * 0.004 * i16::MAX as f64) as i16
        })
        .collect();
    let voice = crate::fixtures::generate_pcm16_wav(48_000, 1, &room);
    let recording = recording_with_voice(dir.path(), &voice);
    let (state, _, folder, _) = open(dir.path(), &recording);
    let beats = [
        (1.0, Kind::Shock, 0.9),
        (3.0, Kind::Win, 0.6),
        (4.6, Kind::Joke, 0.8),
    ];
    let hits = {
        let mut opened = state.opened_project.lock();
        let reader = opened.as_mut().unwrap();
        let document = reader.document().clone();
        let moments: Vec<Moment> = beats
            .iter()
            .map(|&(at, kind, strength)| Moment {
                at_us: (at * 1e6) as u64,
                from_us: (at * 1e6) as u64,
                to_us: (at * 1e6) as u64 + 300_000,
                kind,
                strength,
                why: Vec::new(),
                text: String::new(),
                unsure: false,
            })
            .collect();
        let sounds = crate::sound_library::list(&crate::sound_library::dir()).unwrap();
        let sound = crate::style::of(&document).sound;
        let hits = crate::hype::plan(
            &document,
            &moments,
            &sounds,
            &[],
            sound.per_minute as usize,
            sound.gap_us(),
        );
        assert_eq!(hits.len(), 3, "{hits:#?}");
        let root = reader.root().to_path_buf();
        let next = crate::hype::apply(&document, &root, &hits, &mut Vec::new()).unwrap();
        reader.commit_document(document.revision, next).unwrap();
        hits
    };
    drop(state);
    let written = render(&folder, &output(dir.path(), "hype-pass"), "1280x720");
    let quiet = peak(&written, 1.9, 2.6);
    let mut said = Vec::new();
    for hit in &hits {
        let at = hit.at_us as f64 / 1e6;
        let loud = peak(&written, at - 0.08, at + 0.15);
        assert!(
            loud > 0.1 && loud > quiet * 4.0,
            "{}: peak {loud:.3} at its beat, {quiet:.3} between",
            crate::hype::line(hit)
        );
        said.push(format!("{} (peak {loud:.2})", crate::hype::line(hit)));
    }
    eprintln!(
        "smoke: hype pass {}; quiet between {quiet:.3} -> {}",
        said.join("; "),
        written.display()
    );
}

/// The mean of every colour value (0 to 255) of the frame at `at` seconds.
fn mean_level(file: &Path, at: f64) -> f64 {
    let (raw, _) = ffmpeg(&[
        "-v",
        "error",
        "-ss",
        &format!("{at:.3}"),
        "-i",
        &file.to_string_lossy(),
        "-frames:v",
        "1",
        "-f",
        "rawvideo",
        "-pix_fmt",
        "rgb24",
        "-",
    ]);
    raw.iter().map(|&v| f64::from(v)).sum::<f64>() / raw.len().max(1) as f64
}

/// RES-4's acceptance: research's camera moves find the zoom in one of our own exports, where
/// the zoom is known (1.8× centred at 30%, 35% from 1.5 s to 4.5 s, gliding 0.4 s).
#[test]
fn research_finds_the_zoom_in_our_own_export() {
    if let Some(reason) = missing_tools() {
        eprintln!("SKIPPED: {reason}");
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let screen = dir.path().join("textured.mp4");
    // A screen with detail everywhere, as text is, in place of the test pattern's flat bars
    // (nothing to track once zoomed) and moving stripe (a pan of its own).
    ffmpeg(&[
        "-v",
        "error",
        "-y",
        "-f",
        "lavfi",
        "-i",
        "nullsrc=s=320x180:r=30:d=6,geq=lum='128+50*sin(X/5)*cos(Y/4)+40*sin((X+2*Y)/13)+30*cos(X*Y/700)':cb=128:cr=128",
        "-c:v",
        "libx264",
        "-pix_fmt",
        "yuv420p",
        "-g",
        "30",
        "-bf",
        "0",
        "-video_track_timescale",
        "30",
        &screen.to_string_lossy(),
    ]);
    let voice = std::fs::read(fixtures().join("voice.wav")).unwrap();
    let recording = recording_of(dir.path(), &screen, &voice);
    let (state, opened, folder, _) = open(dir.path(), &recording);
    // A manual zoom glides in and out over 0.4 s, smoothly.
    crate::commands::project_zoom_add_impl(
        &state,
        opened.project_handle.clone(),
        opened.revision,
        crate::commands::ManualZoomInput {
            edited_start_us: 1_500_000,
            edited_end_us: 4_500_000,
            center_x: 0.3,
            center_y: 0.35,
            scale: 1.8,
        },
    )
    .unwrap();
    drop(state);
    let out = output(dir.path(), "research-zoom");
    let request = crate::render_cli::parse(&[
        folder.to_string_lossy().into(),
        "--out".into(),
        out.to_string_lossy().into(),
        "--size".into(),
        "640x360".into(),
    ])
    .unwrap();
    let rendered = crate::render_cli::render(&request, |_, _| {}).unwrap();
    crate::media::release_decoders();
    let found = crate::media::transitions::measure(&rendered.video, &|| false).unwrap();
    eprintln!("research zoom: {:?}", found.moves);
    use crate::media::transitions::MoveKind;
    assert!(found.transitions.is_empty(), "{:?}", found.transitions);
    assert_eq!(found.moves.len(), 2, "{:?}", found.moves);
    let (zoom_in, zoom_out) = (found.moves[0], found.moves[1]);
    assert_eq!(zoom_in.kind, MoveKind::ZoomIn);
    assert!(
        (1_300_000..=1_600_000).contains(&zoom_in.start_us)
            && (1_800_000..=2_000_000).contains(&zoom_in.end_us),
        "{zoom_in:?}"
    );
    assert!(
        (zoom_in.scale - 1.8).abs() < 0.08 && zoom_in.eased,
        "{zoom_in:?}"
    );
    // Toward the screen's 30%, 35%: the style draws the screen inset in the frame, so in the
    // frame that is a little nearer the middle.
    let toward = zoom_in.toward.unwrap();
    assert!(
        (0.28..0.38).contains(&toward.0) && (0.33..0.45).contains(&toward.1),
        "{zoom_in:?}"
    );
    assert_eq!(zoom_out.kind, MoveKind::ZoomOut);
    assert!(
        (3_900_000..=4_200_000).contains(&zoom_out.start_us)
            && (4_400_000..=4_600_000).contains(&zoom_out.end_us),
        "{zoom_out:?}"
    );
    assert!((zoom_out.scale * 1.8 - 1.0).abs() < 0.05, "{zoom_out:?}");
}

/// RES-6's acceptance: captions read from the frames of one of our own exports, where they are
/// known (three words in one caption at the bottom, the middle one the emphasis word).
#[test]
fn research_reads_the_captions_of_our_own_export() {
    use crate::transcript::{store, test_word, ProviderKind, Transcript};
    if let Some(reason) = missing_tools() {
        eprintln!("SKIPPED: {reason}");
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let screen = dir.path().join("still.mp4");
    // A still screen with detail, so only the captions change.
    ffmpeg(&[
        "-v",
        "error",
        "-y",
        "-f",
        "lavfi",
        "-i",
        "nullsrc=s=320x180:r=30:d=6,geq=lum='110+40*sin(X/7)*cos(Y/5)':cb=128:cr=128",
        "-c:v",
        "libx264",
        "-pix_fmt",
        "yuv420p",
        &screen.to_string_lossy(),
    ]);
    let voice = std::fs::read(fixtures().join("voice.wav")).unwrap();
    let recording = recording_of(dir.path(), &screen, &voice);
    let (state, opened, folder, mic) = open(dir.path(), &recording);
    let mut transcript = Transcript::new(
        mic,
        ProviderKind::ElevenLabs,
        "scribe_v2".into(),
        None,
        vec![
            test_word("Keep", 500, 1100),
            test_word("WORLD", 1200, 1800),
            test_word("simple.", 1900, 2600),
        ],
    );
    let emphasis = transcript.words[1].id.clone();
    transcript
        .set_caption_mark(&emphasis, |m| m.emphasis = true)
        .unwrap();
    store::save_transcript(&folder, &transcript).unwrap();
    let (captions, accent) = {
        let opened = state.opened_project.lock();
        let document = opened.as_ref().unwrap().document();
        (
            document.captions.clone(),
            crate::captions::CaptionLook::of(document).accent,
        )
    };
    let mut captions = captions;
    captions.enabled = true;
    captions.max_words = 3;
    crate::commands::project_captions_update_impl(
        &state,
        opened.project_handle.clone(),
        opened.revision,
        captions,
    )
    .unwrap();
    drop(state);
    let written = render(&folder, &output(dir.path(), "research-captions"), "640x360");
    crate::media::release_decoders();
    let read = crate::media::caption_read::read(
        &written,
        [0.0, 0.6, 1.0, 0.4],
        0,
        6_000_000,
        &[500_000, 1_200_000, 1_900_000],
        &|| false,
    )
    .unwrap();
    eprintln!("research captions: {read:?}");
    assert_eq!((read.lines, read.words), (1, 3), "{read:?}");
    // At the bottom, in the middle.
    assert!((0.45..0.55).contains(&read.centre.0), "{read:?}");
    assert!((0.8..0.95).contains(&read.centre.1), "{read:?}");
    // On while the words are said (0.5 to 2.6 s, then a short linger), of 6 s.
    assert!((0.3..0.5).contains(&read.shown), "{read:?}");
    let near = |s: &Option<crate::style::measure::Swatch>, hex: &str| {
        let want = crate::project::layout::parse_hex_rgb(hex).unwrap();
        s.as_ref().is_some_and(|s| {
            s.rgb
                .iter()
                .zip(want)
                .all(|(a, b)| (*a as i32 - b as i32).abs() <= 40)
        })
    };
    assert!(near(&read.fill, "#FFFFFF"), "{read:?}");
    assert!(near(&read.emphasis, &accent), "{read:?} vs {accent}");
}

/// FX-6 by eye: a project in a style with the screen tilted in 3D and a zoom from 3.5 s to
/// 5.5 s, rendered with six stills and a contact sheet into `AEROEDITS_SMOKE_DIR` (or a
/// temporary folder). The screen should be tilted before the zoom and flat at its height.
/// Sets `AEROEDITS_STYLES_DIR`, so run it alone:
/// `cargo test --lib probe_tilted_screen -- --ignored --nocapture`.
#[test]
#[ignore]
fn probe_tilted_screen_flattens_into_a_zoom() {
    if let Some(reason) = missing_tools() {
        eprintln!("SKIPPED: {reason}");
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    std::env::set_var("AEROEDITS_STYLES_DIR", dir.path().join("styles"));
    let style = crate::style::Style::default()
        .patched(&serde_json::json!({
            "frame": { "screen": { "turnDeg": 16, "leanDeg": 5, "shadowBlurPx": 28 } }
        }))
        .unwrap();
    crate::style::store::save(&crate::style::store::StyleInput {
        name: "Tilted".into(),
        previous: None,
        style,
        design: None,
    })
    .unwrap();
    let recording = recording(dir.path());
    let (state, opened, folder, _) = open(dir.path(), &recording);
    let handle = opened.project_handle.clone();
    let styled = crate::commands::style::project_style_set_impl(
        &state,
        handle.clone(),
        opened.revision,
        "Tilted".into(),
    )
    .unwrap();
    crate::commands::project_zoom_add_impl(
        &state,
        handle,
        styled.revision,
        crate::commands::ManualZoomInput {
            edited_start_us: 3_500_000,
            edited_end_us: 5_500_000,
            center_x: 0.5,
            center_y: 0.5,
            scale: 1.8,
        },
    )
    .unwrap();
    drop(state);
    let out = output(dir.path(), "tilted-screen");
    let request = crate::render_cli::parse(&[
        folder.to_string_lossy().into(),
        "--out".into(),
        out.to_string_lossy().into(),
        "--size".into(),
        "1280x720".into(),
        "--frames".into(),
        "6".into(),
    ])
    .unwrap();
    let rendered = crate::render_cli::render(&request, |_, _| {}).unwrap();
    crate::media::release_decoders();
    eprintln!(
        "tilted screen: {} stills, sheet {:?}",
        rendered.stills.len(),
        rendered.contact_sheet
    );
}

/// VAR-1: a clip with two hooks and two palettes renders as four shorts, each its hook and
/// then the clip's body, in its own colours (the caption's emphasis word wears the palette's
/// accent). Stills of each go to `AEROEDITS_SMOKE_DIR` to look at.
#[test]
fn smoke_versions_of_one_clip() {
    use crate::transcript::{store, test_word, ProviderKind, Transcript};
    if let Some(reason) = missing_tools() {
        eprintln!("SKIPPED smoke test: {reason}");
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let voice = std::fs::read(fixtures().join("voice.wav")).unwrap();
    let recording = recording_with(dir.path(), &fixtures().join("screen.mp4"), &voice, true);
    let (state, opened, folder, mic) = open(dir.path(), &recording);
    let handle = opened.project_handle.clone();
    let said = [
        ("WAIT", 0, 600),
        ("WHAT", 700, 1300),
        ("LOOK", 1500, 2100),
        ("HERE", 2200, 2800),
        ("THIS", 3000, 3600),
        ("BUTTON", 3700, 4400),
        ("SAVES", 4500, 5100),
        ("HOURS", 5200, 5900),
    ];
    let mut transcript = Transcript::new(
        mic,
        ProviderKind::ElevenLabs,
        "scribe_v2".into(),
        None,
        said.iter().map(|&(w, a, b)| test_word(w, a, b)).collect(),
    );
    // "BUTTON" stands out, in each palette's accent.
    let button = transcript.words[5].id.clone();
    transcript.caption_marks.insert(
        button,
        crate::transcript::CaptionMark {
            emphasis: true,
            ..Default::default()
        },
    );
    store::save_transcript(&folder, &transcript).unwrap();
    let ms = |ms: u64| ms * 1000;
    let mut clip = {
        let opened = state.opened_project.lock();
        let document = opened.as_ref().unwrap().document();
        let media = document.clock_asset(None).unwrap().to_string();
        crate::shorts::new_clip(document, media, ms(2900), ms(6000), "Body".into())
    };
    let hook = |a: u64, b: u64| {
        Some(crate::shorts::ShortPiece {
            media: None,
            source_start_us: ms(a),
            source_end_us: ms(b),
            edited_start_us: None,
        })
    };
    let mut n = 0;
    for (h, hook) in [(1, hook(0, 1400)), (2, hook(1400, 2900))] {
        for palette in ["gta6", "workbench"] {
            n += 1;
            clip.versions.push(crate::shorts::ShortVersion {
                id: format!("v{n}"),
                name: format!("hook {h}, {palette}"),
                hook: hook.clone(),
                palette: Some(palette.into()),
                length_us: None,
            });
        }
    }
    let id = clip.id.clone();
    let keys: Vec<String> = clip
        .versions
        .iter()
        .map(|v| crate::shorts::version_key(&clip, v))
        .collect();
    crate::commands::project_shorts_set_impl(&state, handle, opened.revision, vec![clip]).unwrap();
    drop(state);
    let shoot = |short: &str, name: &str| {
        let out = output(dir.path(), name);
        let request = crate::render_cli::parse(&[
            folder.to_string_lossy().into(),
            "--out".into(),
            out.to_string_lossy().into(),
            "--short".into(),
            short.into(),
            "--size".into(),
            "540x960".into(),
            "--frames".into(),
            "4".into(),
        ])
        .unwrap();
        let rendered = crate::render_cli::render(&request, |_, _| {})
            .unwrap_or_else(|message| panic!("render of {short} failed: {message}"));
        crate::media::release_decoders();
        let seconds = crate::render_cli::duration_s(&rendered.video).unwrap();
        (rendered, seconds)
    };
    let (_, body) = shoot(&id, "version-body");
    let mut lines = vec![format!("body {body:.2} s")];
    for (n, key) in keys.iter().enumerate() {
        let (rendered, seconds) = shoot(key, &format!("version-{}", n + 1));
        let hook = if n < 2 { 1.4 } else { 1.5 };
        assert!(
            (seconds - body - hook).abs() < 0.15,
            "{key}: {seconds:.2} s, the body is {body:.2} s and its hook {hook} s"
        );
        lines.push(format!(
            "{key} {seconds:.2} s, sheet {}",
            rendered.contact_sheet.unwrap().display()
        ));
    }
    eprintln!("smoke: four versions of one clip: {}", lines.join("; "));
}
