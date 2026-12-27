//! FFmpeg subprocess backend for probing, decoding and encoding. Used on Windows and Linux,
//! and on macOS. Frames cross a pipe as raw BGRA.
use super::{
    validate_dim, ColorInfo, PixelFormat, RateControl, VideoFrame, VideoQuality, MAX_FRAME_DIM,
};
use crate::tied::Tied;
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::env;
use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, OnceLock};

/// Overrides the ffmpeg binary location.
pub const FFMPEG_ENV: &str = "AEROEDITS_FFMPEG";
/// Overrides the ffprobe binary location.
pub const FFPROBE_ENV: &str = "AEROEDITS_FFPROBE";
/// Decoded streams kept open between calls so sequential reads stay on one process. Enough
/// for the screen, the camera and a few overlays, plus the decoders started ahead of cuts.
const MAX_OPEN_STREAMS: usize = 8;
/// A decoder this many frames short of a time reads forward to it; further than that, one is
/// started there ahead of time (see [`prefetch`]).
const PREFETCH_MIN_FRAMES: u64 = 6;
/// Decoders being started ahead at once, at most. Each is an FFmpeg process seeking; more
/// than this (many tracks with cuts close together) would crowd out the decoders playing.
const MAX_PENDING_PREFETCH: usize = 4;
/// Keep decoders used by recent playback safe from speculative eviction. Older decoders
/// may yield their slot, otherwise a cache filled by past segments would disable lookahead.
const PREFETCH_PROTECT_TIME: std::time::Duration = std::time::Duration::from_secs(2);
/// Threads each preview decoder uses.
const PREVIEW_DECODE_THREADS: u32 = 4;
/// Interactive decoding uses the GPU only for sources bigger than this (in pixels).
const SOFTWARE_PREVIEW_MAX_PIXELS: u64 = 2560 * 1600;
/// A request this far past the stream position is read forward instead of re-seeking.
const MAX_FORWARD_READ_US: u64 = 2_000_000;
/// Decode rate used when the source does not report a usable frame rate.
const FALLBACK_RATE: (u32, u32) = (30, 1);
const MAX_DECODE_RATE: u32 = 120;
/// How far before the end to seek when a request lands past the last frame.
const TAIL_SEEK_US: u64 = 1_000_000;
/// Decoded frames a stream may hold ahead of the reader, so FFmpeg keeps decoding while the
/// caller composites. Bounded in bytes: large frames get fewer slots.
const READ_AHEAD_BYTES: usize = 32 << 20;
const MAX_READ_AHEAD_FRAMES: usize = 3;
/// Frames a preview decoder keeps behind its position, in bytes (about a second at 720p).
/// Stepping or scrubbing back a little reads them instead of starting a new FFmpeg process,
/// which costs 130-180 ms on a 1080p recording.
const HISTORY_BYTES: usize = 48 << 20;
/// Only the decoders used most recently keep their history.
const HISTORY_STREAMS: usize = 4;
/// A request at most this far behind the last frame served from the same file is a small
/// step back (frame steps, a slow drag): the decoder started for it begins [`BACK_LEAD_US`]
/// earlier, so the next steps are in its history. Bigger jumps would pay for reading that
/// second and step past it anyway, so their decoders start where they are asked to.
const BACK_STEP_US: u64 = 500_000;
const BACK_LEAD_US: u64 = 1_100_000;
const AUDIO_BITRATE: &str = "192k";

fn exe_name(base: &str) -> String {
    if cfg!(windows) {
        format!("{base}.exe")
    } else {
        base.to_string()
    }
}

pub(crate) fn locate(env_key: &str, base: &str) -> Option<PathBuf> {
    if let Some(value) = env::var_os(env_key) {
        let path = PathBuf::from(value);
        if path.is_file() {
            return Some(path);
        }
    }
    let name = exe_name(base);
    // A bundled copy next to the app wins over whatever is on PATH.
    if let Some(dir) = env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf))
    {
        let candidate = dir.join(&name);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    let mut dirs: Vec<PathBuf> = env::var_os("PATH")
        .map(|paths| env::split_paths(&paths).collect())
        .unwrap_or_default();
    // Apps started from Finder do not inherit the shell PATH.
    if cfg!(target_os = "macos") {
        dirs.push("/opt/homebrew/bin".into());
        dirs.push("/usr/local/bin".into());
    }
    dirs.into_iter()
        .map(|dir| dir.join(&name))
        .find(|candidate| candidate.is_file())
}

pub fn ffmpeg_path() -> Result<&'static Path, String> {
    static PATH: OnceLock<Option<PathBuf>> = OnceLock::new();
    PATH.get_or_init(|| locate(FFMPEG_ENV, "ffmpeg"))
        .as_deref()
        .ok_or_else(|| {
            format!("FFmpeg was not found. Install it and add it to PATH, or set {FFMPEG_ENV}.")
        })
}

pub fn ffprobe_path() -> Result<&'static Path, String> {
    static PATH: OnceLock<Option<PathBuf>> = OnceLock::new();
    PATH.get_or_init(|| locate(FFPROBE_ENV, "ffprobe"))
        .as_deref()
        .ok_or_else(|| {
            format!(
                "ffprobe was not found. Install FFmpeg and add it to PATH, or set {FFPROBE_ENV}."
            )
        })
}

pub fn available() -> bool {
    ffmpeg_path().is_ok() && ffprobe_path().is_ok()
}

/// `file:` keeps names containing `:` or starting with `-` from being read as options or
/// protocols.
fn file_arg(path: &Path) -> OsString {
    let mut arg = OsString::from("file:");
    arg.push(path.as_os_str());
    arg
}

/// Child processes log errors to an anonymous temp file so a full pipe can never stall them.
fn command(program: &Path) -> Result<(Command, File), String> {
    let log = tempfile::tempfile().map_err(|e| format!("FFmpeg log file: {e}"))?;
    let mut cmd = Command::new(program);
    cmd.arg("-hide_banner")
        .args(["-loglevel", "error"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::from(
            log.try_clone()
                .map_err(|e| format!("FFmpeg log file: {e}"))?,
        ));
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    Ok((cmd, log))
}

fn log_tail(log: &mut File) -> String {
    let mut text = String::new();
    if log.seek(SeekFrom::Start(0)).is_ok() {
        let _ = log.read_to_string(&mut text);
    }
    let text = text.trim();
    let start = text
        .char_indices()
        .rev()
        .nth(600)
        .map(|(index, _)| index)
        .unwrap_or(0);
    text[start..].to_string()
}

fn failure(what: &str, log: &mut File) -> String {
    let tail = log_tail(log);
    if tail.is_empty() {
        what.to_string()
    } else {
        format!("{what}: {tail}")
    }
}

fn run(mut cmd: Command, mut log: File, what: &str) -> Result<Vec<u8>, String> {
    let output = cmd
        .stdout(Stdio::piped())
        .output_tied()
        .map_err(|e| format!("{what}: could not start FFmpeg: {e}"))?;
    if output.status.success() {
        Ok(output.stdout)
    } else {
        Err(failure(what, &mut log))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct VideoInfo {
    pub width: u32,
    pub height: u32,
    /// Frame rate as numerator/denominator.
    pub rate: (u32, u32),
    pub alpha: Alpha,
}

/// How a video carries transparency, which decides how it has to be decoded.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Alpha {
    #[default]
    None,
    /// In the pixel format itself (ProRes 4444, QuickTime Animation, PNG, ...).
    InFormat,
    /// VP9 with its alpha in a side channel (`alpha_mode=1`, as WebM overlays are written).
    /// FFmpeg's own VP9 decoder drops it; only libvpx-vp9 reads it.
    Vp9,
}

impl Alpha {
    fn of(codec: Option<&str>, pix_fmt: Option<&str>, alpha_mode: Option<&str>) -> Self {
        let pix_fmt = pix_fmt.unwrap_or_default();
        if codec == Some("vp9") && alpha_mode.is_some_and(|mode| mode.trim() == "1") {
            Alpha::Vp9
        } else if ["yuva", "gbrap", "ya8", "ya16"]
            .iter()
            .any(|prefix| pix_fmt.starts_with(prefix))
            || ["rgba", "bgra", "argb", "abgr"]
                .iter()
                .any(|name| pix_fmt.contains(name))
        {
            Alpha::InFormat
        } else {
            Alpha::None
        }
    }
}

#[derive(Deserialize)]
struct ProbeOutput {
    #[serde(default)]
    streams: Vec<ProbeStream>,
    format: Option<ProbeFormat>,
}

#[derive(Deserialize)]
struct ProbeStream {
    width: Option<u32>,
    height: Option<u32>,
    avg_frame_rate: Option<String>,
    r_frame_rate: Option<String>,
    codec_name: Option<String>,
    pix_fmt: Option<String>,
    /// Sound streams: ffprobe writes the rate as a string.
    sample_rate: Option<String>,
    channels: Option<u32>,
    #[serde(default)]
    tags: Option<ProbeTags>,
}

#[derive(Deserialize)]
struct ProbeTags {
    title: Option<String>,
    handler_name: Option<String>,
    /// Matroska writes it in capitals.
    #[serde(alias = "ALPHA_MODE")]
    alpha_mode: Option<String>,
}

#[derive(Deserialize)]
struct ProbeFormat {
    duration: Option<String>,
}

/// What a see-through video covers: `side` x `side` pictures of its alpha, eight a second.
pub fn alpha_looks(path: &Path, side: u32) -> Result<Vec<u8>, String> {
    let (mut cmd, log) = command(ffmpeg_path()?)?;
    // FFmpeg's own VP9 decoder drops the alpha.
    cmd.args(["-c:v", "libvpx-vp9", "-i"])
        .arg(file_arg(path))
        .args(["-an", "-vf"])
        .arg(format!(
            "fps=8,alphaextract,scale={side}:{side}:flags=area,format=gray"
        ))
        .args(["-f", "rawvideo", "-"]);
    run(cmd, log, "Could not read the graphic's render")
}

fn probe(path: &Path, extra: &[&str]) -> Result<ProbeOutput, String> {
    let (mut cmd, log) = command(ffprobe_path()?)?;
    cmd.args(extra).args(["-of", "json"]).arg(file_arg(path));
    let stdout = run(cmd, log, "ffprobe failed")?;
    serde_json::from_slice(&stdout).map_err(|e| format!("Unreadable ffprobe output: {e}"))
}

fn parse_rate(value: Option<&str>) -> Option<(u32, u32)> {
    let (num, den) = value?.split_once('/')?;
    let num: u32 = num.trim().parse().ok()?;
    let den: u32 = den.trim().parse().ok()?;
    if num == 0 || den == 0 || num / den > MAX_DECODE_RATE {
        return None;
    }
    Some((num, den))
}

pub fn probe_video(path: &Path) -> Result<VideoInfo, String> {
    let output = probe(
        path,
        &[
            "-select_streams",
            "v:0",
            "-show_entries",
            "stream=width,height,avg_frame_rate,r_frame_rate,codec_name,pix_fmt:stream_tags=alpha_mode,ALPHA_MODE",
        ],
    )?;
    let stream = output
        .streams
        .into_iter()
        .next()
        .ok_or("Media file has no video stream")?;
    let (width, height) = match (stream.width, stream.height) {
        (Some(w), Some(h)) => (w, h),
        _ => return Err("Video stream has no dimensions".into()),
    };
    validate_dim(width, height)?;
    if width > MAX_FRAME_DIM || height > MAX_FRAME_DIM {
        return Err("Video exceeds the working-set limit".into());
    }
    let rate = parse_rate(stream.avg_frame_rate.as_deref())
        .or_else(|| parse_rate(stream.r_frame_rate.as_deref()))
        .unwrap_or(FALLBACK_RATE);
    let alpha = Alpha::of(
        stream.codec_name.as_deref(),
        stream.pix_fmt.as_deref(),
        stream.tags.as_ref().and_then(|t| t.alpha_mode.as_deref()),
    );
    Ok(VideoInfo {
        width,
        height,
        rate,
        alpha,
    })
}

pub fn duration_us(path: &Path) -> Result<u64, String> {
    let output = probe(path, &["-show_entries", "format=duration"])?;
    let seconds: f64 = output
        .format
        .and_then(|format| format.duration)
        .and_then(|value| value.trim().parse().ok())
        .ok_or("Media file reports no duration")?;
    if !seconds.is_finite() || seconds < 0.0 {
        return Err("Media file reports an invalid duration".into());
    }
    Ok((seconds * 1_000_000.0).round() as u64)
}

/// The first sound stream's sample rate and channel count; `None` when the file has no sound.
pub fn audio_format(path: &Path) -> Result<Option<(u32, u32)>, String> {
    let output = probe(
        path,
        &[
            "-select_streams",
            "a:0",
            "-show_entries",
            "stream=sample_rate,channels",
        ],
    )?;
    Ok(output.streams.into_iter().next().map(|stream| {
        (
            stream
                .sample_rate
                .and_then(|rate| rate.trim().parse().ok())
                .unwrap_or(48_000),
            stream.channels.unwrap_or(2).max(1),
        )
    }))
}

/// Display names of the file's audio streams, in stream order: the stream's title, or
/// "Audio N" when it has none. Empty when the file has no audio.
pub fn audio_stream_names(path: &Path) -> Result<Vec<String>, String> {
    let output = probe(
        path,
        &[
            "-select_streams",
            "a",
            "-show_entries",
            "stream=index:stream_tags=title,handler_name",
        ],
    )?;
    Ok(output
        .streams
        .into_iter()
        .enumerate()
        .map(|(i, stream)| {
            stream
                .tags
                .and_then(|tags| tags.title.or(tags.handler_name))
                .map(|name| name.trim().chars().take(64).collect::<String>())
                // Containers fill handler_name with generic values; those say nothing.
                .filter(|name| {
                    !name.is_empty()
                        && !matches!(
                            name.to_ascii_lowercase().as_str(),
                            "soundhandler" | "sound handler" | "core media audio"
                        )
                        // Encoders' handler names ("#Mainconcept MP4 Sound Media Handler").
                        && !name.to_ascii_lowercase().contains("handler")
                })
                .unwrap_or_else(|| format!("Audio {}", i + 1))
        })
        .collect())
}

/// Decodes audio stream `stream` (0-based among the audio streams) of `source` to 48 kHz
/// stereo 16-bit WAV at `target`, the format the audio mixer reads.
pub fn extract_audio_wav(source: &Path, stream: usize, target: &Path) -> Result<(), String> {
    let (mut cmd, log) = command(ffmpeg_path()?)?;
    cmd.args(["-nostdin", "-y", "-i"])
        .arg(file_arg(source))
        .args([
            "-map",
            &format!("0:a:{stream}"),
            "-vn",
            "-sn",
            "-ac",
            "2",
            "-ar",
            "48000",
        ])
        .args(["-c:a", "pcm_s16le", "-f", "wav"])
        .arg(file_arg(target));
    run(cmd, log, "Extracting the audio failed").map(|_| ())
}

/// `source`'s sound as mono floats at `rate`, at most `max_seconds` of it.
pub fn decode_mono(source: &Path, rate: u32, max_seconds: u32) -> Result<Vec<f32>, String> {
    let (mut cmd, log) = command(ffmpeg_path()?)?;
    cmd.args(["-nostdin", "-i"])
        .arg(file_arg(source))
        .args(["-vn", "-sn", "-t", &max_seconds.to_string(), "-ac", "1"])
        .args(["-ar", &rate.to_string(), "-f", "f32le", "-"]);
    let bytes = run(cmd, log, "Reading the sound failed")?;
    Ok(bytes
        .chunks_exact(4)
        .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        .collect())
}

/// Decodes `source`'s sound to 48 kHz stereo 16-bit WAV at `target`, played `speed` times as
/// fast without changing its pitch (FFmpeg's atempo): generated narration at the channel's pace.
pub fn retime_audio_wav(source: &Path, speed: f64, target: &Path) -> Result<(), String> {
    if !(0.5..=2.0).contains(&speed) {
        return Err(format!("A speed of {speed} is outside 0.5 to 2"));
    }
    let (mut cmd, log) = command(ffmpeg_path()?)?;
    cmd.args(["-nostdin", "-y", "-i"])
        .arg(file_arg(source))
        .args(["-vn", "-sn", "-filter:a", &format!("atempo={speed}")])
        .args(["-ac", "2", "-ar", "48000", "-c:a", "pcm_s16le", "-f", "wav"])
        .arg(file_arg(target));
    run(cmd, log, "Changing the narration's pace failed").map(|_| ())
}

/// One picture of the video every `every_s` seconds from its start, scaled to `w` x `h` and
/// packed BGR, handed to `each` in order (with their index) until it returns false. Only
/// keyframes are decoded, the picture nearest each moment standing in for it: a whole file
/// is read in a fraction of its length. For analysis passes that need a rough look, like
/// face framing; one FFmpeg thread, so it can run beside playback.
pub fn sample_bgr(
    path: &Path,
    every_s: u32,
    w: u32,
    h: u32,
    each: &mut dyn FnMut(usize, &[u8]) -> bool,
) -> Result<(), String> {
    sample_packed(
        path,
        None,
        &format!("1/{}", every_s.max(1)),
        true,
        "bgr24",
        w,
        h,
        each,
    )
}

/// `fps` pictures a second of the video from its start, or of `stretch` (from, length) of it
/// (every frame decoded), scaled to `w` x `h` (its shape not kept) and packed RGB, handed to
/// `each` in order (with their index) until it returns false. One FFmpeg thread, for passes
/// that run beside playback.
pub fn sample_rgb_fps(
    path: &Path,
    stretch: Option<(u64, u64)>,
    fps: u32,
    w: u32,
    h: u32,
    each: &mut dyn FnMut(usize, &[u8]) -> bool,
) -> Result<(), String> {
    sample_packed(
        path,
        stretch,
        &fps.max(1).to_string(),
        false,
        "rgb24",
        w,
        h,
        each,
    )
}

/// `count` pictures spread over a stretch of the video (`from_us` to `to_us`; a still picture
/// gives one), scaled to `w` x `h` and packed BGR, handed to `each` in order (with their index)
/// until it returns false. A stretch over half a minute is read by its keyframes.
#[allow(clippy::too_many_arguments)]
pub fn sample_bgr_between(
    path: &Path,
    from_us: u64,
    to_us: u64,
    count: u32,
    w: u32,
    h: u32,
    each: &mut dyn FnMut(usize, &[u8]) -> bool,
) -> Result<(), String> {
    let length_us = to_us.saturating_sub(from_us).max(1);
    sample_packed(
        path,
        Some((from_us, length_us)),
        &format!("{}/{length_us}", u64::from(count) * 1_000_000),
        length_us > 30_000_000,
        "bgr24",
        w,
        h,
        each,
    )
}

#[allow(clippy::too_many_arguments)]
fn sample_packed(
    path: &Path,
    // From here, for this long (microseconds); all of it when `None`.
    stretch: Option<(u64, u64)>,
    rate: &str,
    keyframes_only: bool,
    pix_fmt: &str,
    w: u32,
    h: u32,
    each: &mut dyn FnMut(usize, &[u8]) -> bool,
) -> Result<(), String> {
    validate_dim(w, h)?;
    let (mut cmd, mut log) = command(ffmpeg_path()?)?;
    cmd.args(["-nostdin", "-threads", "1"]);
    if keyframes_only {
        cmd.args(["-skip_frame", "nokey"]);
    }
    if let Some((from_us, length_us)) = stretch {
        cmd.args(["-ss", &format!("{:.3}", from_us as f64 / 1e6)]);
        cmd.args(["-t", &format!("{:.3}", length_us as f64 / 1e6)]);
    }
    cmd.arg("-i")
        .arg(file_arg(path))
        .args([
            "-an",
            "-sn",
            "-vf",
            &format!("fps={rate},scale={w}:{h}:flags=bilinear"),
            "-pix_fmt",
            pix_fmt,
            "-f",
            "rawvideo",
            "pipe:1",
        ])
        .stdout(Stdio::piped());
    let mut child = cmd
        .spawn_tied()
        .map_err(|e| format!("Could not start FFmpeg: {e}"))?;
    let mut stdout = child.stdout.take().ok_or("FFmpeg gave no output")?;
    let mut frame = vec![0u8; w as usize * h as usize * 3];
    let mut index = 0;
    let stopped = loop {
        match stdout.read_exact(&mut frame) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => break false,
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("Reading {} failed: {e}", path.display()));
            }
        }
        if !each(index, &frame) {
            break true;
        }
        index += 1;
    };
    drop(stdout);
    if stopped {
        let _ = child.kill();
        let _ = child.wait();
        return Ok(());
    }
    let status = child.wait().map_err(|e| e.to_string())?;
    if status.success() {
        Ok(())
    } else {
        Err(failure(
            &format!("Reading {} failed", path.display()),
            &mut log,
        ))
    }
}

/// Lays audio files out on one timeline (each at its start time, silence between) and writes
/// `duration_us` of it as 48 kHz stereo 16-bit WAV: a recording's audio segments as one file.
pub fn assemble_audio_wav(
    parts: &[(PathBuf, u64)],
    duration_us: u64,
    target: &Path,
) -> Result<(), String> {
    if parts.is_empty() || parts.len() > 256 {
        return Err("A recording track needs 1 to 256 audio segments".into());
    }
    let (mut cmd, log) = command(ffmpeg_path()?)?;
    cmd.arg("-nostdin").arg("-y");
    for (path, _) in parts {
        cmd.arg("-i").arg(file_arg(path));
    }
    let mut graph = String::new();
    for (i, (_, start_us)) in parts.iter().enumerate() {
        let delay = (*start_us as u128 * 48_000 / 1_000_000) as u64;
        graph.push_str(&format!(
            "[{i}:a:0]aresample=48000,aformat=channel_layouts=stereo,adelay=delays={delay}S:all=1[a{i}];"
        ));
    }
    for i in 0..parts.len() {
        graph.push_str(&format!("[a{i}]"));
    }
    // The length is bound twice (the pad's own end and the output's `-t`), and the run is
    // watched: a bare `apad` once wrote silence until the disk was full.
    let seconds = seconds_arg(duration_us);
    graph.push_str(&format!(
        "amix=inputs={}:normalize=0:dropout_transition=0,apad=whole_dur={seconds},atrim=end={seconds}[out]",
        parts.len(),
    ));
    cmd.args(["-filter_complex", &graph, "-map", "[out]"])
        .args([
            "-c:a",
            "pcm_s16le",
            "-ar",
            "48000",
            "-ac",
            "2",
            "-t",
            &seconds,
        ])
        .args(["-f", "wav"])
        .arg(file_arg(target));
    // Twice the WAV's own size, and a minute plus twice its length (mixing runs far faster).
    let bytes = (duration_us as u128 * 48_000 * 4 / 1_000_000) as u64;
    let limits = Limits {
        max_bytes: 2 * bytes + 64 * 1024,
        timeout: std::time::Duration::from_secs(60)
            + std::time::Duration::from_micros(2 * duration_us),
    };
    run_watched(
        cmd,
        log,
        "Joining the recording's audio failed",
        target,
        limits,
    )
}

/// How far a watched FFmpeg run may go before it is stopped.
#[derive(Clone, Copy, Debug)]
struct Limits {
    max_bytes: u64,
    timeout: std::time::Duration,
}

/// Runs FFmpeg writing `target`, stopping it (and deleting what it wrote) if the file grows
/// past `limits.max_bytes` or the run takes longer than `limits.timeout`.
fn run_watched(
    mut cmd: Command,
    mut log: File,
    what: &str,
    target: &Path,
    limits: Limits,
) -> Result<(), String> {
    let mut child = cmd
        .spawn_tied()
        .map_err(|e| format!("{what}: could not start FFmpeg: {e}"))?;
    let started = std::time::Instant::now();
    let stop = |child: &mut Child, why: String| {
        let _ = child.kill();
        let _ = child.wait();
        let _ = fs::remove_file(target);
        Err(format!("{what}: {why}"))
    };
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => return Ok(()),
            Ok(Some(_)) => {
                let _ = fs::remove_file(target);
                return Err(failure(what, &mut log));
            }
            Ok(None) => {}
            Err(e) => return stop(&mut child, e.to_string()),
        }
        let size = fs::metadata(target).map(|m| m.len()).unwrap_or(0);
        if size > limits.max_bytes {
            return stop(
                &mut child,
                format!(
                    "the file grew past {} MB, more than its length needs",
                    limits.max_bytes / 1_000_000
                ),
            );
        }
        if started.elapsed() > limits.timeout {
            return stop(
                &mut child,
                format!("it ran past {} s", limits.timeout.as_secs()),
            );
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
}

/// Copies `source` to `target` with the chapters from an FFmpeg metadata file, keeping every
/// stream and the source's own metadata.
pub fn add_chapters(source: &Path, metadata: &Path, target: &Path) -> Result<(), String> {
    let (mut cmd, log) = command(ffmpeg_path()?)?;
    cmd.args(["-nostdin", "-y", "-i"])
        .arg(file_arg(source))
        .args(["-f", "ffmetadata", "-i"])
        .arg(file_arg(metadata))
        .args([
            "-map",
            "0",
            "-map_metadata",
            "0",
            "-map_chapters",
            "1",
            "-c",
            "copy",
        ])
        .args(["-movflags", "+faststart"])
        .arg(file_arg(target));
    run(cmd, log, "Adding the chapters failed").map(|_| ())
}

fn seconds_arg(us: u64) -> String {
    format!("{}.{:06}", us / 1_000_000, us % 1_000_000)
}

/// Caps on decoded size and frame rate, so preview does not pull full-resolution frames
/// through the pipe. Zero means no limit.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DecodeLimit {
    pub max_width: u32,
    pub max_height: u32,
    pub max_rate: u32,
    /// For the preview, where seeks and cuts wait on a new decoder: see [`hwaccel_for_stream`].
    pub interactive: bool,
    /// Frames come as NV12 (a third of BGRA's bytes through the pipe, which is the slowest
    /// part of decoding) for a GPU compositor to convert; otherwise BGRA.
    pub yuv: bool,
}

impl DecodeLimit {
    pub const NONE: Self = Self {
        max_width: 0,
        max_height: 0,
        max_rate: 0,
        interactive: false,
        yuv: false,
    };

    /// Output size and rate for a source, keeping its aspect ratio. NV12 needs even sizes.
    fn apply(&self, info: &VideoInfo) -> VideoInfo {
        let mut scale = 1.0f64;
        if self.max_width > 0 && info.width > self.max_width {
            scale = scale.min(self.max_width as f64 / info.width as f64);
        }
        if self.max_height > 0 && info.height > self.max_height {
            scale = scale.min(self.max_height as f64 / info.height as f64);
        }
        let even = self.yuv;
        let fit = |value: u32| {
            let v = ((value as f64 * scale).round() as u32).max(2);
            if even {
                v & !1
            } else {
                v
            }
        };
        let (num, den) = info.rate;
        let rate = if self.max_rate > 0 && num > self.max_rate.saturating_mul(den) {
            (self.max_rate, 1)
        } else {
            info.rate
        };
        VideoInfo {
            width: fit(info.width),
            height: fit(info.height),
            rate,
            alpha: info.alpha,
        }
    }

    /// Whether frames of `source` come as NV12. A source with transparency always comes as
    /// BGRA, since NV12 has nowhere to keep it.
    fn nv12_for(&self, source: &VideoInfo) -> bool {
        self.yuv && source.alpha == Alpha::None
    }
}

/// Forces a GPU decode API for preview, playback and export (`d3d11va`, `cuda`, `qsv`,
/// `videotoolbox`, ...), or `none` for software decoding.
pub const HWACCEL_ENV: &str = "AEROEDITS_HWACCEL";

/// Tried in order; the first whose test decode succeeds is used.
#[cfg(windows)]
const HWACCEL_CANDIDATES: &[&str] = &["d3d11va", "cuda", "qsv"];
#[cfg(target_os = "macos")]
const HWACCEL_CANDIDATES: &[&str] = &["videotoolbox"];
#[cfg(not(any(windows, target_os = "macos")))]
const HWACCEL_CANDIDATES: &[&str] = &[];

/// Set once a GPU decode fails at runtime; software decoding is used from then on.
static HWACCEL_BROKEN: AtomicBool = AtomicBool::new(false);
static HWACCEL_CHOSEN: OnceLock<Option<&'static str>> = OnceLock::new();

/// The GPU decode API for a decoder of `path` at `limit`. On Windows and macOS the preview
/// decodes in software: starting a GPU decoder costs hundreds of milliseconds more than a
/// software one, and every seek and every cut far into a clip starts one; at preview sizes the
/// CPU also keeps up. Sources larger than 1600p still use the GPU, as does anything when it is forced.
fn hwaccel_for_stream(path: &Path, info: &VideoInfo, limit: DecodeLimit) -> Option<&'static str> {
    if info.alpha != Alpha::None {
        // GPU decoders hand back frames without their alpha.
        return None;
    }
    let forced = env::var(HWACCEL_ENV).is_ok_and(|v| !v.trim().is_empty());
    let pixels = info.width as u64 * info.height as u64;
    if cfg!(any(windows, target_os = "macos"))
        && limit.interactive
        && !forced
        && pixels <= SOFTWARE_PREVIEW_MAX_PIXELS
    {
        return None;
    }
    hwaccel_for(path)
}

/// The GPU decode API to use, probed once per machine against `sample` (any source video).
fn hwaccel_for(sample: &Path) -> Option<&'static str> {
    if HWACCEL_BROKEN.load(Ordering::Relaxed) {
        return None;
    }
    *HWACCEL_CHOSEN.get_or_init(|| {
        let started = std::time::Instant::now();
        let chosen = choose_hwaccel(sample);
        super::profile(
            &format!("GPU decode probe ({})", chosen.unwrap_or("software")),
            started,
        );
        chosen
    })
}

fn choose_hwaccel(sample: &Path) -> Option<&'static str> {
    if let Some(forced) = env::var(HWACCEL_ENV).ok().filter(|v| !v.trim().is_empty()) {
        let forced = forced.trim().to_ascii_lowercase();
        if forced == "none" || forced == "software" {
            return None;
        }
        return Some(Box::leak(forced.into_boxed_str()));
    }
    if HWACCEL_CANDIDATES.is_empty() {
        return None;
    }
    let ffmpeg = ffmpeg_path().ok()?;
    let cache = hwaccel_cache_path();
    let key = HwaccelProbe::key_for(ffmpeg);
    if let (Some(cache), Some(key)) = (&cache, &key) {
        if let Some(cached) = HwaccelProbe::read(cache).filter(|probe| probe.matches(key)) {
            return cached.api();
        }
    }
    let listed = {
        let (mut cmd, log) = command(ffmpeg).ok()?;
        cmd.arg("-hwaccels");
        String::from_utf8_lossy(&run(cmd, log, "Listing FFmpeg hwaccels failed").ok()?).into_owned()
    };
    let chosen = HWACCEL_CANDIDATES
        .iter()
        .copied()
        .filter(|api| listed.lines().any(|line| line.trim() == *api))
        .find(|api| hwaccel_works(ffmpeg, api, sample));
    if let (Some(cache), Some(key)) = (cache, key) {
        HwaccelProbe::from_key(key, chosen).write(&cache);
    }
    chosen
}

/// Decodes two frames of `sample` with `api`. FFmpeg logs at error level only, so any log
/// output (for example "Device creation failed") counts as a failure.
fn hwaccel_works(ffmpeg: &Path, api: &str, sample: &Path) -> bool {
    let Ok((mut cmd, mut log)) = command(ffmpeg) else {
        return false;
    };
    cmd.args(["-nostdin", "-hwaccel", api, "-i"])
        .arg(file_arg(sample))
        .args(["-map", "0:v:0", "-frames:v", "2", "-f", "null", "-"]);
    let ok = cmd.status().is_ok_and(|status| status.success());
    ok && log_tail(&mut log).is_empty()
}

fn hwaccel_cache_path() -> Option<PathBuf> {
    Some(
        dirs::cache_dir()?
            .join("aeroedits")
            .join("hwaccel-probe.json"),
    )
}

/// The probe result for one FFmpeg binary, cached so later launches skip the test decode.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct HwaccelProbe {
    ffmpeg: String,
    size: u64,
    modified_secs: u64,
    hwaccel: Option<String>,
}

impl HwaccelProbe {
    fn key_for(ffmpeg: &Path) -> Option<(String, u64, u64)> {
        let meta = fs::metadata(ffmpeg).ok()?;
        let modified = meta
            .modified()
            .ok()?
            .duration_since(std::time::UNIX_EPOCH)
            .ok()?
            .as_secs();
        Some((ffmpeg.to_string_lossy().into_owned(), meta.len(), modified))
    }

    fn from_key(key: (String, u64, u64), api: Option<&str>) -> Self {
        Self {
            ffmpeg: key.0,
            size: key.1,
            modified_secs: key.2,
            hwaccel: api.map(str::to_string),
        }
    }

    fn matches(&self, key: &(String, u64, u64)) -> bool {
        (&self.ffmpeg, self.size, self.modified_secs) == (&key.0, key.1, key.2)
    }

    /// Only APIs this build would try are trusted from the cache.
    fn api(&self) -> Option<&'static str> {
        let wanted = self.hwaccel.as_deref()?;
        HWACCEL_CANDIDATES
            .iter()
            .copied()
            .find(|api| *api == wanted)
    }

    fn read(path: &Path) -> Option<Self> {
        let bytes = fs::read(path).ok()?;
        if bytes.len() > 4096 {
            return None;
        }
        serde_json::from_slice(&bytes).ok()
    }

    fn write(&self, path: &Path) {
        if let Some(dir) = path.parent() {
            let _ = fs::create_dir_all(dir);
        }
        if let Ok(json) = serde_json::to_vec(self) {
            let _ = fs::write(path, json);
        }
    }
}

/// Switches to software decoding for the rest of the session and forgets the cached probe,
/// so the next launch tests the GPU again.
fn disable_hwaccel(api: &str, error: &str) {
    if !HWACCEL_BROKEN.swap(true, Ordering::Relaxed) {
        eprintln!("[media] GPU decode ({api}) failed, using software decoding: {error}");
        if let Some(cache) = hwaccel_cache_path() {
            let _ = fs::remove_file(cache);
        }
    }
}

/// One ffmpeg process emitting constant-rate BGRA frames from `start_us` onward.
/// What the reader thread passes on from the decoder pipe.
enum Piped {
    Frame(Vec<u8>),
    /// The pipe closed; `partial` when it closed in the middle of a frame.
    End {
        partial: bool,
    },
    Failed(String),
}

/// Reads whole frames from the decoder pipe on a thread of its own, up to a few ahead of the
/// caller. A pipe holds far less than one frame, so without this FFmpeg could only decode
/// while the caller was waiting on it. Spent buffers come back through the second channel.
fn spawn_frame_reader(
    mut stdout: ChildStdout,
    frame_len: usize,
) -> Result<(mpsc::Receiver<Piped>, mpsc::SyncSender<Vec<u8>>), String> {
    let ahead = (READ_AHEAD_BYTES / frame_len.max(1)).clamp(1, MAX_READ_AHEAD_FRAMES);
    let (frames, received) = mpsc::sync_channel(ahead);
    let (recycle, recycled) = mpsc::sync_channel::<Vec<u8>>(ahead + 1);
    std::thread::Builder::new()
        .name("aeroedits-decode-pipe".into())
        .spawn(move || loop {
            let mut buffer = recycled.try_recv().unwrap_or_default();
            buffer.resize(frame_len, 0);
            let mut filled = 0;
            while filled < frame_len {
                match stdout.read(&mut buffer[filled..]) {
                    Ok(0) => break,
                    Ok(n) => filled += n,
                    Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                    Err(e) => {
                        let _ =
                            frames.send(Piped::Failed(format!("FFmpeg decoder pipe failed: {e}")));
                        return;
                    }
                }
            }
            let piped = if filled < frame_len {
                Piped::End {
                    partial: filled > 0,
                }
            } else {
                Piped::Frame(buffer)
            };
            let end = !matches!(piped, Piped::Frame(_));
            // The stream was dropped, or the pipe is done: either way this thread is finished.
            if frames.send(piped).is_err() || end {
                return;
            }
        })
        .map_err(|e| format!("Could not start the decoder reader: {e}"))?;
    Ok((received, recycle))
}

struct FrameStream {
    path: PathBuf,
    /// The limit asked for, which decoders are matched by.
    limit: DecodeLimit,
    /// Frames come as NV12 (else BGRA): `limit.yuv`, unless the source has transparency.
    nv12: bool,
    child: Child,
    frames: mpsc::Receiver<Piped>,
    recycle: mpsc::SyncSender<Vec<u8>>,
    log: File,
    /// The GPU decode API this process was started with, if any.
    hwaccel: Option<&'static str>,
    /// FFmpeg exited with an error or the pipe broke (not a clean end of file).
    failed: bool,
    width: u32,
    height: u32,
    rate: (u32, u32),
    start_us: u64,
    /// Index of the next frame the pipe will deliver.
    next_index: u64,
    /// The frame at `next_index - 1`, if any has been read. Shared with the frames handed out,
    /// so handing one out copies nothing.
    last: Option<crate::media::PixelBuffer>,
    /// The frames read before `last`, oldest first: the newest is `next_index - 2`.
    history: VecDeque<crate::media::PixelBuffer>,
    /// Frames `history` may hold; none for exports, which never read backwards.
    history_cap: usize,
    eof: bool,
}

impl FrameStream {
    fn open(
        path: &Path,
        source: &VideoInfo,
        limit: DecodeLimit,
        start_us: u64,
        hwaccel: Option<&'static str>,
    ) -> Result<Self, String> {
        // Started on a frame of the file: between two, FFmpeg's first frame would be the
        // later one where a decoder reading on shows the earlier (EXP-3).
        let start_us = Self::frame_start(source, start_us);
        let info = limit.apply(source);
        let nv12 = limit.nv12_for(source);
        let (mut cmd, log) = command(ffmpeg_path()?)?;
        let (num, den) = info.rate;
        let (width, height) = (info.width, info.height);
        cmd.arg("-nostdin");
        if source.alpha == Alpha::Vp9 {
            cmd.args(["-c:v", "libvpx-vp9"]);
        }
        if let Some(api) = hwaccel {
            // Frames come back to system memory, so the filters below work unchanged.
            cmd.args(["-hwaccel", api]);
        }
        if limit.interactive {
            // Several decoders run at once while previewing (the clip playing and those started
            // ahead of cuts). Four threads decode as fast as all of them here, and leave the
            // other cores to the decoders already playing.
            cmd.args(["-threads", &PREVIEW_DECODE_THREADS.to_string()]);
        }
        cmd.args(["-ss", &seconds_arg(start_us)])
            .arg("-i")
            .arg(file_arg(path))
            .args(["-map", "0:v:0", "-an", "-sn"])
            .arg("-vf")
            .arg(if nv12 {
                // Limited range keeps the recording's own values (no range conversion).
                format!(
                    "fps={num}/{den},scale={width}:{height}:flags=bilinear:in_color_matrix=auto:in_range=auto:out_color_matrix=bt709:out_range=tv,format=nv12"
                )
            } else {
                format!(
                    "fps={num}/{den},scale={width}:{height}:flags=bilinear:in_color_matrix=auto:in_range=auto:out_range=full,format=bgra"
                )
            })
            .args(["-f", "rawvideo", "pipe:1"])
            .stdout(Stdio::piped());
        let mut child = cmd
            .spawn_tied()
            .map_err(|e| format!("Could not start the FFmpeg decoder: {e}"))?;
        let stdout = child
            .stdout
            .take()
            .ok_or("FFmpeg decoder has no output pipe")?;
        let frame_len = if nv12 {
            width as usize * height as usize * 3 / 2
        } else {
            width as usize * height as usize * 4
        };
        let (frames, recycle) = spawn_frame_reader(stdout, frame_len)?;
        let history_cap = Self::history_frames(source, limit) as usize;
        Ok(Self {
            path: path.to_path_buf(),
            limit,
            nv12,
            child,
            frames,
            recycle,
            log,
            hwaccel,
            failed: false,
            width: info.width,
            height: info.height,
            rate: info.rate,
            start_us,
            next_index: 0,
            last: None,
            history: VecDeque::new(),
            history_cap,
            eof: false,
        })
    }

    /// The start of the frame of `source` that shows at `time_us`, rounded down to the
    /// microsecond.
    fn frame_start(source: &VideoInfo, time_us: u64) -> u64 {
        let (num, den) = source.rate;
        if num == 0 || den == 0 {
            return time_us;
        }
        let (num, den) = (num as u128, den as u128 * 1_000_000);
        // One microsecond of slack, as in `index_at`, for frame times already rounded down.
        let frame = (time_us as u128 + 1) * num / den;
        (frame * den / num) as u64
    }

    /// Frames a preview decoder of `source` at `limit` keeps behind its position.
    fn history_frames(source: &VideoInfo, limit: DecodeLimit) -> u64 {
        if !limit.interactive {
            return 0;
        }
        let info = limit.apply(source);
        let frame_len =
            info.width as usize * info.height as usize * if limit.nv12_for(source) { 3 } else { 8 };
        // In half bytes, so NV12's 1.5 bytes a pixel stays whole.
        (HISTORY_BYTES * 2 / frame_len.max(1)) as u64
    }

    /// Where to start a decoder for a step back to `time_us`: [`BACK_LEAD_US`] earlier, rounded
    /// up to a whole number of frames (so `time_us` is still a frame of its own), but no
    /// earlier than the file's start or than its history can hold.
    fn back_start(source: &VideoInfo, limit: DecodeLimit, time_us: u64) -> u64 {
        let (num, den) = limit.apply(source).rate;
        let (num, den) = (num as u128, den as u128 * 1_000_000);
        let wanted = (BACK_LEAD_US as u128 * num).div_ceil(den) as u64;
        let room = (time_us as u128 * num / den) as u64;
        let fit = Self::history_frames(source, limit).saturating_sub(1);
        let frames = wanted.min(room).min(fit);
        time_us - (frames as u128 * den / num) as u64
    }

    /// Index of the oldest frame still held (in `history`, else `last`).
    fn oldest_index(&self) -> Option<u64> {
        self.next_index
            .checked_sub(1 + self.history.len() as u64)
            .filter(|_| self.last.is_some())
    }

    /// Gives a frame nobody else holds back to the reader to fill again.
    fn recycle_buffer(&self, spent: crate::media::PixelBuffer) {
        if spent.is_unique() {
            let _ = self.recycle.try_send(spent.into_vec());
        }
    }

    fn remember(&mut self, frame: crate::media::PixelBuffer) {
        if self.history_cap == 0 {
            return self.recycle_buffer(frame);
        }
        self.history.push_back(frame);
        while self.history.len() > self.history_cap {
            if let Some(oldest) = self.history.pop_front() {
                self.recycle_buffer(oldest);
            }
        }
    }

    fn clear_history(&mut self) {
        while let Some(frame) = self.history.pop_front() {
            self.recycle_buffer(frame);
        }
    }

    fn video_frame(&self, index: u64, data: crate::media::PixelBuffer) -> VideoFrame {
        let (stride, format) = if self.nv12 {
            (self.width, PixelFormat::Nv12)
        } else {
            (self.width * 4, PixelFormat::Bgra8888)
        };
        VideoFrame {
            pts_us: self.time_of(index),
            width: self.width,
            height: self.height,
            stride,
            format,
            color: if self.nv12 {
                ColorInfo::rec709_limited()
            } else {
                ColorInfo::rec709_full()
            },
            data,
        }
    }

    fn time_of(&self, index: u64) -> u64 {
        let (num, den) = self.rate;
        self.start_us + (index as u128 * 1_000_000 * den as u128 / num as u128) as u64
    }

    /// Index of the frame on screen at `time_us`: the last one starting at or before it.
    fn index_at(&self, time_us: u64) -> u64 {
        let (num, den) = self.rate;
        // One microsecond of slack so frame times rounded down by `time_of` still land.
        let offset = time_us.saturating_sub(self.start_us) as u128 + 1;
        (offset * num as u128 / (1_000_000 * den as u128)) as u64
    }

    /// Whether `time_us` can be served by reading forward from the current position.
    fn can_serve(&self, time_us: u64) -> bool {
        if time_us < self.start_us {
            return false;
        }
        let target = self.index_at(time_us);
        if let Some(current) = self.next_index.checked_sub(1) {
            if target < current {
                return self.oldest_index().is_some_and(|oldest| oldest <= target);
            }
            if target == current || self.eof {
                // At the end of the file every later time shows the last frame.
                return self.last.is_some();
            }
        }
        time_us
            <= self
                .time_of(self.next_index)
                .saturating_add(MAX_FORWARD_READ_US)
    }

    /// Frames to read before `time_us` (which it can serve) is on screen.
    fn frames_to(&self, time_us: u64) -> u64 {
        if self.eof {
            return 0;
        }
        (self.index_at(time_us) + 1).saturating_sub(self.next_index)
    }

    fn read_next(&mut self) -> Result<bool, String> {
        if self.eof {
            return Ok(false);
        }
        // A reader that is gone without a word saw the pipe close.
        let piped = self.frames.recv().unwrap_or(Piped::End { partial: false });
        match piped {
            Piped::Frame(buffer) => {
                if let Some(previous) = self.last.replace(buffer.into()) {
                    self.remember(previous);
                }
                self.next_index += 1;
                Ok(true)
            }
            Piped::End { partial } => {
                self.eof = true;
                let status = self.child.wait().ok();
                if !partial && status.is_some_and(|s| s.success()) {
                    // A clean end of stream: keep showing the last frame.
                    return Ok(false);
                }
                self.failed = true;
                Err(failure("FFmpeg decoder stopped early", &mut self.log))
            }
            Piped::Failed(error) => {
                self.failed = true;
                Err(error)
            }
        }
    }

    fn frame_at(&mut self, time_us: u64) -> Result<VideoFrame, String> {
        let target = self.index_at(time_us);
        if let Some(current) = self.next_index.checked_sub(1) {
            if target < current {
                // A step back: the frame is in the history, or nowhere in this decoder.
                let back = (current - target) as usize;
                let data = self
                    .history
                    .len()
                    .checked_sub(back)
                    .and_then(|i| self.history.get(i).cloned())
                    .ok_or_else(|| format!("No video frame at {}us", time_us))?;
                return Ok(self.video_frame(target, data));
            }
        }
        while self.next_index <= target {
            if !self.read_next()? {
                break;
            }
        }
        let data = self
            .last
            .clone()
            .ok_or_else(|| format!("No video frame at {}us", time_us))?;
        Ok(self.video_frame(self.next_index.saturating_sub(1), data))
    }
}

impl Drop for FrameStream {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Speculative work never displaces a recently used decoder. Both groups share one
/// capacity limit; a used warm decoder is promoted on its return.
struct StreamCache<T> {
    active: Vec<(T, std::time::Instant)>,
    prefetched: Vec<T>,
}

impl<T> StreamCache<T> {
    fn len(&self) -> usize {
        self.active.len() + self.prefetched.len()
    }

    fn iter(&self) -> impl Iterator<Item = &T> {
        self.active
            .iter()
            .map(|(stream, _)| stream)
            .chain(&self.prefetched)
    }

    fn remove(&mut self, index: usize) -> T {
        if index < self.active.len() {
            self.active.remove(index).0
        } else {
            self.prefetched.remove(index - self.active.len())
        }
    }

    fn keep_active(&mut self, stream: T) -> Vec<T> {
        self.active.insert(0, (stream, std::time::Instant::now()));
        let mut evicted = Vec::new();
        while self.len() > MAX_OPEN_STREAMS {
            // Discard unused warm-ups before any active decoder.
            if let Some(stream) = self
                .prefetched
                .pop()
                .or_else(|| self.active.pop().map(|(stream, _)| stream))
            {
                evicted.push(stream);
            }
        }
        evicted
    }

    fn keep_prefetched(&mut self, stream: T) -> Vec<T> {
        let mut evicted = Vec::new();
        if self.len() >= MAX_OPEN_STREAMS
            && self
                .active
                .last()
                .is_some_and(|(_, used)| used.elapsed() >= PREFETCH_PROTECT_TIME)
        {
            evicted.push(self.active.pop().unwrap().0);
        }
        if self.len() < MAX_OPEN_STREAMS {
            self.prefetched.push(stream);
            evicted
        } else {
            // Demand may have filled the slot while the warm-up was opening.
            vec![stream]
        }
    }

    fn prefetch_slots(&self) -> usize {
        let protected = self
            .active
            .iter()
            .filter(|(_, used)| used.elapsed() < PREFETCH_PROTECT_TIME)
            .count();
        MAX_OPEN_STREAMS.saturating_sub(protected + self.prefetched.len())
    }

    fn drain(&mut self) -> Vec<T> {
        let mut streams: Vec<T> = self.active.drain(..).map(|(stream, _)| stream).collect();
        streams.append(&mut self.prefetched);
        streams
    }
}

struct DecoderCache {
    info: Vec<(PathBuf, VideoInfo)>,
    streams: StreamCache<FrameStream>,
    /// Decoders being started ahead of time: file, limit, start and cache generation.
    pending: Vec<(PathBuf, DecodeLimit, u64, u64)>,
    generation: u64,
    /// The last time served from each file and limit, most recent first.
    served: Vec<(PathBuf, DecodeLimit, u64)>,
}

static DECODERS: Mutex<DecoderCache> = Mutex::new(DecoderCache {
    info: Vec::new(),
    streams: StreamCache {
        active: Vec::new(),
        prefetched: Vec::new(),
    },
    pending: Vec::new(),
    generation: 0,
    served: Vec::new(),
});

fn cached_info(path: &Path) -> Result<VideoInfo, String> {
    if let Some((_, info)) = DECODERS.lock().info.iter().find(|(p, _)| p == path) {
        return Ok(info.clone());
    }
    let info = probe_video(path)?;
    let mut cache = DECODERS.lock();
    if cache.info.len() >= 64 {
        cache.info.remove(0);
    }
    cache.info.push((path.to_path_buf(), info.clone()));
    Ok(info)
}

/// Keeps `stream` as the most recently used. Returns the streams that no longer fit, to be
/// stopped with [`stop_streams`] once the lock is released.
fn keep_stream(cache: &mut DecoderCache, stream: FrameStream) -> Vec<FrameStream> {
    let evicted = cache.streams.keep_active(stream);
    for (older, _) in cache.streams.active.iter_mut().skip(HISTORY_STREAMS) {
        older.clear_history();
    }
    evicted
}

/// Remembers `time_us` as the last time served from `path` at `limit`.
fn note_served(cache: &mut DecoderCache, path: &Path, limit: DecodeLimit, time_us: u64) {
    match cache
        .served
        .iter()
        .position(|(p, l, _)| p == path && *l == limit)
    {
        Some(index) => {
            cache.served[index].2 = time_us;
            cache.served[..=index].rotate_right(1);
        }
        None => {
            cache.served.insert(0, (path.to_path_buf(), limit, time_us));
            cache.served.truncate(MAX_OPEN_STREAMS * 2);
        }
    }
}

/// Whether `time_us` is a small step behind the last frame served from `path` (see
/// [`BACK_STEP_US`]).
fn stepping_back(path: &Path, limit: DecodeLimit, time_us: u64) -> bool {
    DECODERS
        .lock()
        .served
        .iter()
        .find(|(p, l, _)| p == path && *l == limit)
        .is_some_and(|&(_, _, last)| last > time_us && last - time_us <= BACK_STEP_US)
}

/// Stops decoders on a thread of their own: waiting for a killed FFmpeg to exit takes long
/// enough on Windows to hold up the frame being drawn.
fn stop_streams(streams: Vec<FrameStream>) {
    if streams.is_empty() {
        return;
    }
    // Without a thread to spare, the closure and its streams are dropped right here.
    let _ = std::thread::Builder::new()
        .name("aeroedits-decoder-stop".into())
        .spawn(move || drop(streams));
}

/// The open decoder of `path` that reaches `time_us` with the least reading, taken out.
fn take_stream(path: &Path, limit: DecodeLimit, time_us: u64) -> Option<FrameStream> {
    let mut cache = DECODERS.lock();
    let best = cache
        .streams
        .iter()
        .enumerate()
        .filter(|(_, s)| s.path == path && s.limit == limit && s.can_serve(time_us))
        .min_by_key(|(_, s)| s.frames_to(time_us))
        .map(|(index, _)| index)?;
    Some(cache.streams.remove(best))
}

/// Starts a decoder of `path` at `time_us` in the background, unless an open one already
/// gets there within a few frames. The playback worker calls it for the clip edges coming
/// up, so a cut far into a clip plays from a decoder that is already there.
/// Returns false when it is turned away (too many being started), to be asked again later.
pub fn prefetch(path: &Path, time_us: u64, limit: DecodeLimit) -> bool {
    let generation = {
        let mut cache = DECODERS.lock();
        let ready = cache.streams.iter().any(|s| {
            s.path == path
                && s.limit == limit
                && s.can_serve(time_us)
                && s.frames_to(time_us) <= PREFETCH_MIN_FRAMES
        });
        let pending = cache.pending.iter().any(|(p, l, t, generation)| {
            p == path && *l == limit && *t == time_us && *generation == cache.generation
        });
        if ready || pending {
            return true;
        }
        if cache.pending.len() >= MAX_PENDING_PREFETCH
            || cache.pending.len() >= cache.streams.prefetch_slots()
        {
            return false;
        }
        let generation = cache.generation;
        cache
            .pending
            .push((path.to_path_buf(), limit, time_us, generation));
        generation
    };
    let owned = path.to_path_buf();
    let started = std::thread::Builder::new()
        .name("aeroedits-prefetch".into())
        .spawn(move || {
            let opened = cached_info(&owned).and_then(|info| {
                let hwaccel = hwaccel_for_stream(&owned, &info, limit);
                FrameStream::open(&owned, &info, limit, time_us, hwaccel)
            });
            let evicted = {
                let mut cache = DECODERS.lock();
                cache.pending.retain(|(p, l, t, g)| {
                    !(p == &owned && *l == limit && *t == time_us && *g == generation)
                });
                match opened {
                    Ok(stream) if cache.generation == generation => {
                        cache.streams.keep_prefetched(stream)
                    }
                    // release_decoders happened during the open: do not repopulate it.
                    Ok(stream) => vec![stream],
                    Err(_) => Vec::new(),
                }
            };
            stop_streams(evicted);
        });
    if started.is_err() {
        DECODERS.lock().pending.retain(|(p, l, t, g)| {
            !(p == path && *l == limit && *t == time_us && *g == generation)
        });
        return false;
    }
    true
}

/// A small JPEG of the picture near `time_us`, `height` pixels tall: the keyframe at or
/// before it, so it costs one short process and no decoding up to the moment (UI-1, clip
/// thumbnails). Its own process, never one of the preview's decoders.
pub fn thumbnail_jpeg(path: &Path, time_us: u64, height: u32) -> Result<Vec<u8>, String> {
    let (mut cmd, mut log) = command(ffmpeg_path()?)?;
    cmd.args(["-noaccurate_seek", "-ss"])
        .arg(format!("{:.3}", time_us as f64 / 1e6))
        .arg("-i")
        .arg(file_arg(path))
        .args(["-map", "0:v:0", "-frames:v", "1", "-an", "-vf"])
        .arg(format!("scale=-2:{}", height.clamp(16, 360) & !1))
        .args(["-q:v", "6", "-f", "image2pipe", "-c:v", "mjpeg", "pipe:1"])
        .stdout(Stdio::piped());
    let output = cmd
        .output_tied()
        .map_err(|e| format!("FFmpeg did not start: {e}"))?;
    if !output.status.success() || output.stdout.is_empty() {
        return Err(failure("No thumbnail", &mut log));
    }
    Ok(output.stdout)
}

/// A video's frame at `time_us` as a sharp JPEG `width` pixels wide, for a YouTube thumbnail
/// (PUB-1). Seeks exactly, so the frame is the one chosen.
pub fn frame_jpeg(path: &Path, time_us: u64, width: u32) -> Result<Vec<u8>, String> {
    let (mut cmd, mut log) = command(ffmpeg_path()?)?;
    cmd.arg("-ss")
        .arg(format!("{:.3}", time_us as f64 / 1e6))
        .arg("-i")
        .arg(file_arg(path))
        .args(["-map", "0:v:0", "-frames:v", "1", "-an", "-vf"])
        .arg(format!("scale={}:-2", width.clamp(320, 3840) & !1))
        .args(["-q:v", "2", "-f", "image2pipe", "-c:v", "mjpeg", "pipe:1"])
        .stdout(Stdio::piped());
    let output = cmd
        .output_tied()
        .map_err(|e| format!("FFmpeg did not start: {e}"))?;
    if !output.status.success() || output.stdout.is_empty() {
        return Err(failure("No frame", &mut log));
    }
    Ok(output.stdout)
}

/// An image file (or a video's first frame) as a JPEG no wider or taller than `long_side`.
pub fn still_jpeg(path: &Path, long_side: u32) -> Result<Vec<u8>, String> {
    let side = long_side.clamp(64, 2048);
    let (mut cmd, mut log) = command(ffmpeg_path()?)?;
    cmd.arg("-i")
        .arg(file_arg(path))
        .args(["-map", "0:v:0", "-frames:v", "1", "-an", "-vf"])
        .arg(format!(
            "scale='min({side},iw)':'min({side},ih)':force_original_aspect_ratio=decrease"
        ))
        .args(["-q:v", "4", "-f", "image2pipe", "-c:v", "mjpeg", "pipe:1"])
        .stdout(Stdio::piped());
    let output = cmd
        .output_tied()
        .map_err(|e| format!("FFmpeg did not start: {e}"))?;
    if !output.status.success() || output.stdout.is_empty() {
        return Err(failure("Could not read the image", &mut log));
    }
    Ok(output.stdout)
}

/// An image file as a PNG `height` pixels high, keeping its transparency.
pub fn still_png(path: &Path, height: u32) -> Result<Vec<u8>, String> {
    let (mut cmd, mut log) = command(ffmpeg_path()?)?;
    cmd.arg("-i")
        .arg(file_arg(path))
        .args(["-map", "0:v:0", "-frames:v", "1", "-an", "-vf"])
        .arg(format!("scale=-2:{},format=rgba", height.clamp(16, 2048)))
        .args(["-f", "image2pipe", "-c:v", "png", "pipe:1"])
        .stdout(Stdio::piped());
    let output = cmd
        .output_tied()
        .map_err(|e| format!("FFmpeg did not start: {e}"))?;
    if !output.status.success() || output.stdout.is_empty() {
        return Err(failure("Could not read the image", &mut log));
    }
    Ok(output.stdout)
}

/// A clip as one board of `frames` frames, one every `every_s` seconds from its start, each
/// `tile_width` wide, left to right in rows of `columns`, as a JPEG.
pub fn board_jpeg(
    path: &Path,
    every_s: f64,
    frames: u32,
    tile_width: u32,
    columns: u32,
) -> Result<Vec<u8>, String> {
    let frames = frames.max(1);
    let columns = columns.clamp(1, frames);
    let rows = frames.div_ceil(columns);
    let (mut cmd, mut log) = command(ffmpeg_path()?)?;
    cmd.arg("-i")
        .arg(file_arg(path))
        .args(["-map", "0:v:0", "-an", "-frames:v", "1", "-vf"])
        .arg(format!(
            "fps=1/{every:.4},scale={w}:-2,tile={columns}x{rows}:padding=6:margin=6:color=white",
            every = every_s.max(0.05),
            w = tile_width.clamp(64, 960) & !1,
        ))
        .args(["-q:v", "4", "-f", "image2pipe", "-c:v", "mjpeg", "pipe:1"])
        .stdout(Stdio::piped());
    let output = cmd
        .output_tied()
        .map_err(|e| format!("FFmpeg did not start: {e}"))?;
    if !output.status.success() || output.stdout.is_empty() {
        return Err(failure("Could not read the clip", &mut log));
    }
    Ok(output.stdout)
}

/// Decodes the frame shown at `time_us` (relative to the start of the file) as BGRA.
pub fn decode_bgra(path: &Path, time_us: u64) -> Result<VideoFrame, String> {
    decode_bgra_limited(path, time_us, DecodeLimit::NONE)
}

/// Like [`decode_bgra`], scaled down and rate-capped to `limit`.
pub fn decode_bgra_limited(
    path: &Path,
    time_us: u64,
    limit: DecodeLimit,
) -> Result<VideoFrame, String> {
    let mut reused = None;
    if let Some(mut stream) = take_stream(path, limit, time_us) {
        let frame = stream.frame_at(time_us);
        // A decoder started ahead that failed before its first frame (a GPU that does not
        // work, say) is replaced below by a fresh one, which can fall back to software.
        if frame.is_ok() || stream.next_index > 0 || !stream.failed {
            reused = Some((stream, frame));
        }
    }
    let (mut stream, mut frame) = match reused {
        Some(found) => found,
        None => {
            let started = std::time::Instant::now();
            let info = cached_info(path)?;
            let hwaccel = hwaccel_for_stream(path, &info, limit);
            // Stepping back past a decoder's history: start a little earlier, so the next
            // steps back are read from this one's history.
            let start = if stepping_back(path, limit, time_us) {
                FrameStream::back_start(&info, limit, time_us)
            } else {
                time_us
            };
            let mut stream = FrameStream::open(path, &info, limit, start, hwaccel)?;
            let mut frame = stream.frame_at(time_us);
            if let (Err(error), Some(api)) = (&frame, stream.hwaccel) {
                // Only a failed process, not a seek past the last frame, rules out the GPU.
                if stream.failed && stream.next_index == 0 {
                    disable_hwaccel(api, error);
                    stream = FrameStream::open(path, &info, limit, start, None)?;
                    frame = stream.frame_at(time_us);
                }
            }
            super::profile(
                &format!(
                    "decoder seek (new FFmpeg process) {} at {time_us}",
                    path.display()
                ),
                started,
            );
            (stream, frame)
        }
    };
    if frame.is_err() && stream.next_index == 0 && stream.eof {
        // Seeking past the last frame yields nothing; hold the final frame instead.
        let info = cached_info(path)?;
        let tail_start = duration_us(path)?.saturating_sub(TAIL_SEEK_US);
        stream = FrameStream::open(
            path,
            &info,
            limit,
            tail_start.min(time_us),
            hwaccel_for_stream(path, &info, limit),
        )?;
        frame = stream.frame_at(time_us);
    }
    if frame.is_ok() {
        let evicted = {
            let mut cache = DECODERS.lock();
            note_served(&mut cache, path, limit, time_us);
            keep_stream(&mut cache, stream)
        };
        stop_streams(evicted);
    }
    frame
}

/// Stops every cached decoder process, e.g. once an export finishes.
pub fn release_decoders() {
    let streams = {
        let mut cache = DECODERS.lock();
        cache.generation = cache.generation.wrapping_add(1);
        cache.served.clear();
        cache.streams.drain()
    };
    drop(streams);
}

/// Forces one H.264 encoder by FFmpeg name, e.g. `libx264` or `h264_nvenc`.
pub const ENCODER_ENV: &str = "AEROEDITS_H264_ENCODER";

/// Which rate-control options an encoder understands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EncoderFamily {
    Nvenc,
    Amf,
    Qsv,
    /// Apple's hardware encoder. Its constant quality needs Apple Silicon: on an Intel Mac the
    /// test encode fails and libx264 is used.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    VideoToolbox,
    X264,
    /// Takes only `-b:v`.
    BitrateOnly,
}

#[derive(Clone, Debug)]
struct H264Encoder {
    name: &'static str,
    family: EncoderFamily,
    /// GPU encoders are listed by any build that supports them, so they are only used after a
    /// one-frame test encode succeeds on this machine.
    hardware: bool,
}

/// In order of preference: GPU encoders first, then libx264, then the remaining fallbacks.
const H264_ENCODERS: &[H264Encoder] = &[
    H264Encoder {
        name: "h264_nvenc",
        family: EncoderFamily::Nvenc,
        hardware: true,
    },
    H264Encoder {
        name: "h264_amf",
        family: EncoderFamily::Amf,
        hardware: true,
    },
    H264Encoder {
        name: "h264_qsv",
        family: EncoderFamily::Qsv,
        hardware: true,
    },
    #[cfg(target_os = "macos")]
    H264Encoder {
        name: "h264_videotoolbox",
        family: EncoderFamily::VideoToolbox,
        hardware: true,
    },
    H264Encoder {
        name: "libx264",
        family: EncoderFamily::X264,
        hardware: false,
    },
    H264Encoder {
        name: "h264_mf",
        family: EncoderFamily::BitrateOnly,
        hardware: false,
    },
    H264Encoder {
        name: "h264_videotoolbox",
        family: EncoderFamily::BitrateOnly,
        hardware: false,
    },
    H264Encoder {
        name: "libopenh264",
        family: EncoderFamily::BitrateOnly,
        hardware: false,
    },
];

/// Frames between keyframes, as libx264 does. FFmpeg's default for VideoToolbox is 12, which
/// made a still screen ten times bigger.
const VIDEOTOOLBOX_GOP: &str = "250";

impl H264Encoder {
    /// FFmpeg options for `rate` at this size and frame rate.
    fn rate_args(&self, rate: RateControl, width: u32, height: u32, fps: u32) -> Vec<String> {
        match (self.family, rate) {
            (EncoderFamily::Nvenc, RateControl::Quality(quality)) => {
                let cq = match quality {
                    VideoQuality::Standard => "23",
                    VideoQuality::High => "19",
                    VideoQuality::Max => "15",
                };
                [
                    "-preset", "p5", "-tune", "hq", "-rc", "vbr", "-cq", cq, "-b:v", "0",
                ]
                .map(String::from)
                .to_vec()
            }
            (EncoderFamily::Amf, RateControl::Quality(quality)) => {
                let (qp_i, qp_p) = match quality {
                    VideoQuality::Standard => ("22", "24"),
                    VideoQuality::High => ("18", "20"),
                    VideoQuality::Max => ("14", "16"),
                };
                [
                    "-quality", "quality", "-rc", "cqp", "-qp_i", qp_i, "-qp_p", qp_p,
                ]
                .map(String::from)
                .to_vec()
            }
            (EncoderFamily::Qsv, RateControl::Quality(quality)) => {
                let global = match quality {
                    VideoQuality::Standard => "24",
                    VideoQuality::High => "20",
                    VideoQuality::Max => "16",
                };
                ["-preset", "medium", "-global_quality", global]
                    .map(String::from)
                    .to_vec()
            }
            (EncoderFamily::VideoToolbox, RateControl::Quality(quality)) => {
                // Measured on an M1 (22 Dec) against libx264's presets below, on three 1080p30
                // screen clips: XPSNR level or higher on moving pictures; files a quarter to
                // two thirds bigger.
                let q = match quality {
                    VideoQuality::Standard => "72",
                    VideoQuality::High => "79",
                    VideoQuality::Max => "84",
                };
                ["-q:v", q, "-g", VIDEOTOOLBOX_GOP]
                    .map(String::from)
                    .to_vec()
            }
            (EncoderFamily::X264, RateControl::Quality(quality)) => {
                let crf = match quality {
                    VideoQuality::Standard => "21",
                    VideoQuality::High => "17",
                    VideoQuality::Max => "14",
                };
                // `medium`, as HandBrake's quality presets: 7% smaller than `fast` at the same
                // SSIM on an upscaled screen recording, about as fast (22 Nov).
                ["-preset", "medium", "-crf", crf]
                    .map(String::from)
                    .to_vec()
            }
            (family, rate) => {
                let bps = rate.target_bps(width, height, fps);
                let mut args = match family {
                    EncoderFamily::Nvenc => ["-preset", "p5", "-tune", "hq", "-rc", "vbr"]
                        .map(String::from)
                        .to_vec(),
                    EncoderFamily::Amf => ["-quality", "quality", "-rc", "vbr_peak"]
                        .map(String::from)
                        .to_vec(),
                    EncoderFamily::Qsv => vec!["-preset".into(), "medium".into()],
                    EncoderFamily::VideoToolbox => vec!["-g".into(), VIDEOTOOLBOX_GOP.into()],
                    EncoderFamily::X264 => vec!["-preset".into(), "fast".into()],
                    EncoderFamily::BitrateOnly => Vec::new(),
                };
                args.extend(["-b:v".into(), bps.to_string()]);
                if family != EncoderFamily::BitrateOnly {
                    args.extend([
                        "-maxrate".into(),
                        (bps + bps / 2).to_string(),
                        "-bufsize".into(),
                        (bps * 2).to_string(),
                    ]);
                }
                args
            }
        }
    }
}

/// Encodes one frame at `width`x`height` to check the encoder's device and driver are present
/// and accept that size (NVENC, for one, refuses frames below a minimum size).
fn encoder_works(ffmpeg: &Path, encoder: &H264Encoder, width: u32, height: u32) -> bool {
    let Ok((mut cmd, log)) = command(ffmpeg) else {
        return false;
    };
    cmd.args([
        "-f",
        "lavfi",
        "-i",
        &format!("color=black:size={width}x{height}:rate=30"),
    ])
    .args([
        "-frames:v",
        "1",
        "-vf",
        "format=yuv420p",
        "-c:v",
        encoder.name,
    ])
    .args(encoder.rate_args(RateControl::default(), width, height, 30))
    .args(["-f", "null", "-"]);
    run(cmd, log, "Test encode failed").is_ok()
}

/// The size the first test encode uses; it shows whether a GPU encoder works at all.
const PROBE_DIM: u32 = 256;

/// The usable H.264 encoders, in order of preference: present in this FFmpeg build and, for
/// GPU encoders, able to encode a frame on this machine. Only the forced one, when forced.
fn h264_encoders() -> Result<&'static [&'static H264Encoder], String> {
    static ENCODERS: OnceLock<Result<Vec<&'static H264Encoder>, String>> = OnceLock::new();
    ENCODERS
        .get_or_init(|| {
            let ffmpeg = ffmpeg_path()?;
            let (mut cmd, log) = command(ffmpeg)?;
            cmd.arg("-encoders");
            let listing =
                String::from_utf8_lossy(&run(cmd, log, "Listing FFmpeg encoders failed")?)
                    .into_owned();
            let has = |name: &str| {
                listing
                    .lines()
                    .any(|line| line.split_whitespace().nth(1) == Some(name))
            };
            if let Some(forced) = env::var(ENCODER_ENV).ok().filter(|v| !v.is_empty()) {
                let named: Vec<_> = H264_ENCODERS
                    .iter()
                    .filter(|encoder| encoder.name == forced && has(encoder.name))
                    .collect();
                // VideoToolbox is listed twice on macOS: by quality, then by bitrate only.
                return named
                    .iter()
                    .find(|encoder| {
                        named.len() == 1
                            || !encoder.hardware
                            || encoder_works(ffmpeg, encoder, PROBE_DIM, PROBE_DIM)
                    })
                    .map(|encoder| vec![*encoder])
                    .ok_or_else(|| format!("{ENCODER_ENV}={forced} is not available"));
            }
            let usable: Vec<_> = H264_ENCODERS
                .iter()
                .filter(|encoder| has(encoder.name))
                .filter(|encoder| {
                    !encoder.hardware || encoder_works(ffmpeg, encoder, PROBE_DIM, PROBE_DIM)
                })
                .collect();
            if usable.is_empty() {
                Err("This FFmpeg build has no H.264 encoder".to_string())
            } else {
                Ok(usable)
            }
        })
        .as_ref()
        .map(Vec::as_slice)
        .map_err(Clone::clone)
}

/// The preferred encoder that accepts `width`x`height` frames. GPU encoders have size limits
/// of their own, so each is checked once per size; libx264 takes any size.
fn h264_encoder_for(width: u32, height: u32) -> Result<&'static H264Encoder, String> {
    static SIZES: Mutex<Vec<(&'static str, u32, u32, bool)>> = Mutex::new(Vec::new());
    let encoders = h264_encoders()?;
    // A forced encoder is used as is, so its own error shows if it cannot take the size.
    if encoders.len() == 1 {
        return Ok(encoders[0]);
    }
    let ffmpeg = ffmpeg_path()?;
    for &encoder in encoders {
        if !encoder.hardware || (width, height) == (PROBE_DIM, PROBE_DIM) {
            return Ok(encoder);
        }
        let known = SIZES
            .lock()
            .iter()
            .find(|(name, w, h, _)| *name == encoder.name && (*w, *h) == (width, height))
            .map(|entry| entry.3);
        let works = known.unwrap_or_else(|| {
            let works = encoder_works(ffmpeg, encoder, width, height);
            let mut sizes = SIZES.lock();
            if sizes.len() >= 64 {
                sizes.remove(0);
            }
            sizes.push((encoder.name, width, height, works));
            works
        });
        if works {
            return Ok(encoder);
        }
    }
    Err(format!(
        "No H.264 encoder here can encode {width}x{height} video"
    ))
}

pub fn encoder_name() -> Option<&'static str> {
    h264_encoders()
        .ok()
        .and_then(|encoders| encoders.first())
        .map(|encoder| encoder.name)
}

fn sibling(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.file_name().map(OsString::from).unwrap_or_default();
    name.push(suffix);
    path.with_file_name(name)
}

fn check_export_size(width: u32, height: u32) -> Result<(), String> {
    validate_dim(width, height)?;
    if !width.is_multiple_of(2) || !height.is_multiple_of(2) {
        return Err("H.264 export requires even dimensions".into());
    }
    if width > MAX_FRAME_DIM || height > MAX_FRAME_DIM {
        return Err("Export canvas exceeds the working-set limit".into());
    }
    Ok(())
}

/// Streams BGRA or NV12 frames into an H.264 video track and PCM into a side file, then
/// muxes them with AAC audio into one MP4 on `finish`.
pub struct FfmpegExport {
    path: PathBuf,
    width: u32,
    height: u32,
    /// The frames it takes.
    input: PixelFormat,
    sample_rate: u32,
    channels: u16,
    child: Option<Child>,
    stdin: Option<BufWriter<ChildStdin>>,
    log: File,
    video_path: PathBuf,
    audio: Option<(PathBuf, BufWriter<File>)>,
    row: Vec<u8>,
}

impl FfmpegExport {
    pub fn begin(
        path: &Path,
        width: u32,
        height: u32,
        fps: u32,
        sample_rate: u32,
        channels: u16,
    ) -> Result<Self, String> {
        Self::begin_with_rate(
            path,
            width,
            height,
            fps,
            sample_rate,
            channels,
            RateControl::default(),
            PixelFormat::Bgra8888,
        )
    }

    /// `input`: the frames it will be given. NV12 must already be limited-range BT.709 (as the
    /// GPU compositor makes it): it goes to the encoder as it is. BGRA is converted here, on
    /// the CPU.
    #[allow(clippy::too_many_arguments)]
    pub fn begin_with_rate(
        path: &Path,
        width: u32,
        height: u32,
        fps: u32,
        sample_rate: u32,
        channels: u16,
        rate: RateControl,
        input: PixelFormat,
    ) -> Result<Self, String> {
        check_export_size(width, height)?;
        let encoder = h264_encoder_for(width, height)?;
        Self::begin_with(
            encoder,
            path,
            width,
            height,
            fps,
            sample_rate,
            channels,
            rate,
            input,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn begin_with(
        encoder: &H264Encoder,
        path: &Path,
        width: u32,
        height: u32,
        fps: u32,
        sample_rate: u32,
        channels: u16,
        rate: RateControl,
        input: PixelFormat,
    ) -> Result<Self, String> {
        let fps = fps.max(1);
        let video_path = sibling(path, ".video.mp4");
        let (mut cmd, log) = command(ffmpeg_path()?)?;
        cmd.args(["-nostdin", "-y", "-f", "rawvideo"]);
        match input {
            PixelFormat::Bgra8888 => cmd.args(["-pix_fmt", "bgra"]),
            PixelFormat::Nv12 => cmd.args(["-pix_fmt", "nv12", "-color_range", "tv"]).args([
                "-colorspace",
                "bt709",
                "-color_primaries",
                "bt709",
                "-color_trc",
                "bt709",
            ]),
        };
        cmd.args(["-video_size", &format!("{width}x{height}")])
            .args(["-framerate", &fps.to_string()])
            .args(["-i", "pipe:0", "-an"]);
        if input == PixelFormat::Bgra8888 {
            cmd.args([
                "-vf",
                "scale=out_color_matrix=bt709:out_range=tv,format=yuv420p",
            ]);
        }
        cmd.args(["-c:v", encoder.name])
            .args(encoder.rate_args(rate, width, height, fps));
        cmd.args([
            "-colorspace",
            "bt709",
            "-color_primaries",
            "bt709",
            "-color_trc",
            "bt709",
            "-color_range",
            "tv",
            "-f",
            "mp4",
        ])
        .arg(file_arg(&video_path))
        .stdin(Stdio::piped());
        let audio = if sample_rate > 0 && channels > 0 {
            let audio_path = sibling(path, ".audio.pcm");
            let file = File::create(&audio_path)
                .map_err(|e| format!("Could not create the export audio file: {e}"))?;
            Some((audio_path, BufWriter::new(file)))
        } else {
            None
        };
        let mut child = cmd
            .spawn_tied()
            .map_err(|e| format!("Could not start the FFmpeg encoder: {e}"))?;
        let stdin = child.stdin.take().map(BufWriter::new);
        Ok(Self {
            path: path.to_path_buf(),
            width,
            height,
            input,
            sample_rate,
            channels,
            child: Some(child),
            stdin,
            log,
            video_path,
            audio,
            row: Vec::new(),
        })
    }

    pub fn write_video(&mut self, frame: &VideoFrame) -> Result<(), String> {
        if frame.width != self.width || frame.height != self.height {
            return Err("Export frame geometry does not match the session".into());
        }
        if frame.format != self.input {
            return Err("Export frame format does not match the session".into());
        }
        // NV12: the luma rows, then half as many rows of chroma pairs, as wide.
        let (row_len, rows) = match self.input {
            PixelFormat::Bgra8888 => (self.width as usize * 4, self.height as usize),
            PixelFormat::Nv12 => (self.width as usize, self.height as usize * 3 / 2),
        };
        let stride = frame.stride as usize;
        if stride < row_len || frame.data.len() < stride * (rows - 1) + row_len {
            return Err("Export frame buffer is truncated".into());
        }
        let stdin = self.stdin.as_mut().ok_or("Export session is closed")?;
        let result = if stride == row_len {
            stdin.write_all(&frame.data[..row_len * rows])
        } else {
            self.row.clear();
            for y in 0..rows {
                self.row
                    .extend_from_slice(&frame.data[y * stride..y * stride + row_len]);
            }
            stdin.write_all(&self.row)
        };
        result.map_err(|_| failure("FFmpeg encoder stopped accepting frames", &mut self.log))
    }

    pub fn write_audio(&mut self, pcm: &[i16]) -> Result<(), String> {
        let (_, file) = self
            .audio
            .as_mut()
            .ok_or("Export session has no audio track")?;
        let mut bytes = Vec::with_capacity(pcm.len() * 2);
        for sample in pcm {
            bytes.extend_from_slice(&sample.to_le_bytes());
        }
        file.write_all(&bytes)
            .map_err(|e| format!("Could not write export audio: {e}"))
    }

    pub fn finish(mut self) -> Result<(), String> {
        let mut stdin = self.stdin.take().ok_or("Export session is closed")?;
        let flushed = stdin.flush();
        drop(stdin);
        let mut child = self.child.take().ok_or("Export session is closed")?;
        let status = child
            .wait()
            .map_err(|e| format!("FFmpeg encoder did not finish: {e}"))?;
        if flushed.is_err() || !status.success() {
            return Err(failure("FFmpeg video encode failed", &mut self.log));
        }
        match self.audio.take() {
            None => fs::rename(&self.video_path, &self.path)
                .map_err(|e| format!("Could not move the encoded video: {e}")),
            Some((audio_path, mut file)) => {
                let result = file
                    .flush()
                    .map_err(|e| format!("Could not write export audio: {e}"))
                    .and_then(|_| self.mux(&audio_path));
                drop(file);
                let _ = fs::remove_file(&audio_path);
                result
            }
        }
    }

    fn mux(&self, audio_path: &Path) -> Result<(), String> {
        let (mut cmd, log) = command(ffmpeg_path()?)?;
        cmd.args(["-nostdin", "-y", "-i"])
            .arg(file_arg(&self.video_path))
            .args(["-f", "s16le", "-ar", &self.sample_rate.to_string()])
            .args(["-ac", &self.channels.to_string(), "-i"])
            .arg(file_arg(audio_path))
            .args(["-map", "0:v:0", "-map", "1:a:0", "-c:v", "copy"])
            .args(["-c:a", "aac", "-b:a", AUDIO_BITRATE])
            .args(["-movflags", "+faststart", "-f", "mp4"])
            .arg(file_arg(&self.path));
        run(cmd, log, "FFmpeg audio mux failed").map(|_| ())
    }
}

impl Drop for FfmpegExport {
    fn drop(&mut self) {
        drop(self.stdin.take());
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        if let Some((audio_path, file)) = self.audio.take() {
            drop(file);
            let _ = fs::remove_file(audio_path);
        }
        let _ = fs::remove_file(&self.video_path);
    }
}

/// Joins video-only pieces written by [`FfmpegExport`] (each starting on a keyframe, all with
/// the same encoder settings) into one MP4 without encoding them again, with `audio` (raw
/// 16-bit PCM: file, rate, channels) encoded as AAC beside them (EXP-2).
pub fn join_export(
    pieces: &[PathBuf],
    audio: Option<(&Path, u32, u16)>,
    out: &Path,
) -> Result<(), String> {
    if pieces.is_empty() {
        return Err("No video to join".into());
    }
    let list = sibling(out, ".pieces.txt");
    let mut text = String::new();
    for piece in pieces {
        let absolute = std::path::absolute(piece).map_err(|e| e.to_string())?;
        let quoted = absolute.to_string_lossy().replace('\'', "'\\''");
        text.push_str(&format!("file '{quoted}'\n"));
    }
    fs::write(&list, text).map_err(|e| format!("Could not list the export's pieces: {e}"))?;
    let (mut cmd, log) = command(ffmpeg_path()?)?;
    cmd.args(["-nostdin", "-y", "-f", "concat", "-safe", "0", "-i"])
        .arg(file_arg(&list));
    if let Some((path, rate, channels)) = audio {
        cmd.args(["-f", "s16le", "-ar", &rate.to_string()])
            .args(["-ac", &channels.to_string(), "-i"])
            .arg(file_arg(path))
            .args(["-map", "0:v:0", "-map", "1:a:0", "-c:v", "copy"])
            .args(["-c:a", "aac", "-b:a", AUDIO_BITRATE]);
    } else {
        cmd.args(["-map", "0:v:0", "-c:v", "copy"]);
    }
    cmd.args(["-movflags", "+faststart", "-f", "mp4"])
        .arg(file_arg(out));
    let result = run(cmd, log, "FFmpeg could not join the export's pieces").map(|_| ());
    let _ = fs::remove_file(&list);
    result
}

/// Decoder processes open now, for the export's log.
pub fn open_decoders() -> usize {
    DECODERS.lock().streams.len()
}

/// Encodes `frames` as a short H.264 MP4 with no audio.
pub fn encode_bgra_mp4(path: &Path, frames: &[VideoFrame], fps: u32) -> Result<(), String> {
    let first = frames
        .first()
        .ok_or("Encoder requires at least one frame")?;
    let mut session = FfmpegExport::begin(path, first.width, first.height, fps, 0, 0)?;
    for frame in frames {
        session.write_video(frame)?;
    }
    session.finish()
}

/// Writes one second of a solid colour, for fixtures and parity checks.
pub fn write_solid_mp4(
    path: &Path,
    width: u32,
    height: u32,
    r: f32,
    g: f32,
    b: f32,
) -> Result<(), String> {
    let to_u8 = |value: f32| (value.clamp(0.0, 1.0) * 255.0).round() as u8;
    let frame = VideoFrame::solid(width, height, to_u8(b), to_u8(g), to_u8(r), 0)?;
    encode_bgra_mp4(path, &vec![frame; 30], 30)
}

#[cfg(test)]
mod tests {
    #[test]
    fn joined_audio_is_exactly_its_length_and_a_runaway_run_is_stopped() {
        if !super::available() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let tone = |name: &str, seconds: &str| {
            let path = dir.path().join(name);
            let status = std::process::Command::new(super::ffmpeg_path().unwrap())
                .args(["-v", "error", "-y", "-f", "lavfi", "-i"])
                .arg(format!("sine=frequency=440:duration={seconds}"))
                .arg(&path)
                .status()
                .unwrap();
            assert!(status.success());
            path
        };
        // Two clips laid out with delays, the second running past the end asked for.
        let parts = [
            (tone("a.wav", "0.6"), 250_000),
            (tone("b.wav", "1.0"), 1_100_000),
        ];
        let out = dir.path().join("joined.wav");
        super::assemble_audio_wav(&parts, 1_500_000, &out).unwrap();
        let length = super::duration_us(&out).unwrap();
        // One 48 kHz sample is about 21 us: allow one.
        assert!(length.abs_diff(1_500_000) <= 21, "{length} us");
        let samples_bytes = 72_000 * 4;
        let size = std::fs::metadata(&out).unwrap().len();
        assert!(
            (samples_bytes..samples_bytes + 256).contains(&size),
            "{size} bytes"
        );

        // A run with no end is stopped at its size cap and leaves no file behind.
        let endless = dir.path().join("endless.wav");
        let (mut cmd, log) = super::command(&super::ffmpeg_path().unwrap()).unwrap();
        cmd.args([
            "-nostdin",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "anullsrc=r=48000:cl=stereo",
        ])
        .args(["-c:a", "pcm_s16le", "-f", "wav"])
        .arg(&endless);
        let limits = super::Limits {
            max_bytes: 200_000,
            timeout: std::time::Duration::from_secs(30),
        };
        let stopped = super::run_watched(cmd, log, "Endless", &endless, limits).unwrap_err();
        assert!(stopped.contains("grew past"), "{stopped}");
        assert!(!endless.exists());

        // And at its time cap.
        let (mut cmd, log) = super::command(&super::ffmpeg_path().unwrap()).unwrap();
        cmd.args([
            "-nostdin",
            "-y",
            "-re",
            "-f",
            "lavfi",
            "-i",
            "anullsrc=r=8000:cl=mono",
        ])
        .args(["-c:a", "pcm_s16le", "-f", "wav"])
        .arg(&endless);
        let limits = super::Limits {
            max_bytes: u64::MAX,
            timeout: std::time::Duration::from_millis(800),
        };
        let stopped = super::run_watched(cmd, log, "Slow", &endless, limits).unwrap_err();
        assert!(stopped.contains("ran past"), "{stopped}");
        assert!(!endless.exists());
    }

    use super::*;

    fn active_streams(values: impl IntoIterator<Item = usize>) -> Vec<(usize, std::time::Instant)> {
        values
            .into_iter()
            .map(|value| (value, std::time::Instant::now()))
            .collect()
    }

    #[test]
    fn speculative_decoders_cannot_evict_the_active_working_set() {
        let mut cache = StreamCache {
            active: active_streams(0..MAX_OPEN_STREAMS),
            prefetched: vec![],
        };
        assert_eq!(cache.keep_prefetched(100), vec![100]);
        assert_eq!(
            cache.iter().copied().collect::<Vec<_>>(),
            (0..MAX_OPEN_STREAMS).collect::<Vec<_>>()
        );
        assert_eq!(cache.prefetch_slots(), 0);
        assert!(cache.prefetched.is_empty());
        assert_eq!(cache.len(), MAX_OPEN_STREAMS);
    }

    #[test]
    fn demand_evicts_warmups_before_active_decoders_and_promotes_hits() {
        let mut cache = StreamCache {
            active: active_streams(0..MAX_OPEN_STREAMS - 2),
            prefetched: vec![100, 101],
        };
        assert_eq!(cache.keep_active(200), vec![101]);
        assert_eq!(cache.prefetched, vec![100]);
        assert_eq!(cache.active.len(), MAX_OPEN_STREAMS - 1);
        let index = cache.iter().position(|&value| value == 100).unwrap();
        let warm = cache.remove(index);
        assert!(cache.keep_active(warm).is_empty());
        assert!(cache.prefetched.is_empty());
        assert_eq!(cache.active[0].0, 100);
        // With no warm-ups left, the least recently used active decoder goes.
        assert_eq!(cache.keep_active(300), vec![MAX_OPEN_STREAMS - 3]);
        assert_eq!(cache.len(), MAX_OPEN_STREAMS);
        let drained = cache.drain();
        assert_eq!(drained.len(), MAX_OPEN_STREAMS);
        assert_eq!(cache.len(), 0);
    }

    #[test]
    fn late_warmup_completion_is_discarded_when_demand_filled_its_slot() {
        let mut cache = StreamCache {
            active: active_streams(0..MAX_OPEN_STREAMS - 1),
            prefetched: vec![],
        };
        assert!(cache.keep_active(100).is_empty());
        assert_eq!(cache.keep_prefetched(200), vec![200]);
        assert_eq!(cache.active[0].0, 100);
        assert_eq!(cache.len(), MAX_OPEN_STREAMS);
    }

    #[test]
    fn old_recording_segments_yield_slots_without_displacing_recent_frames() {
        let mut cache = StreamCache {
            active: active_streams(0..MAX_OPEN_STREAMS),
            prefetched: vec![],
        };
        cache.active.last_mut().unwrap().1 -= PREFETCH_PROTECT_TIME;
        assert_eq!(cache.prefetch_slots(), 1);
        assert_eq!(cache.keep_prefetched(100), vec![MAX_OPEN_STREAMS - 1]);
        assert_eq!(cache.len(), MAX_OPEN_STREAMS);
        assert_eq!(cache.prefetched, vec![100]);
        assert_eq!(cache.prefetch_slots(), 0);
        assert!(cache
            .active
            .iter()
            .all(|(value, _)| *value < MAX_OPEN_STREAMS - 1));
    }

    /// CI sets this so a missing FFmpeg fails the run instead of skipping media tests.
    const REQUIRE_ENV: &str = "AEROEDITS_REQUIRE_FFMPEG";

    fn encoder(name: &str) -> &'static H264Encoder {
        H264_ENCODERS.iter().find(|e| e.name == name).unwrap()
    }

    fn value_after<'a>(args: &'a [String], flag: &str) -> Option<&'a str> {
        let at = args.iter().position(|arg| arg == flag)?;
        args.get(at + 1).map(String::as_str)
    }

    #[test]
    fn quality_presets_map_to_each_encoders_constant_quality_option() {
        let high = RateControl::Quality(VideoQuality::High);
        let max = RateControl::Quality(VideoQuality::Max);
        let x264 = encoder("libx264").rate_args(high, 1920, 1080, 30);
        assert_eq!(value_after(&x264, "-crf"), Some("17"));
        assert_eq!(
            value_after(&encoder("libx264").rate_args(max, 1920, 1080, 30), "-crf"),
            Some("14")
        );
        let nvenc = encoder("h264_nvenc").rate_args(high, 1920, 1080, 30);
        assert_eq!(value_after(&nvenc, "-cq"), Some("19"));
        assert_eq!(value_after(&nvenc, "-b:v"), Some("0"));
        let amf = encoder("h264_amf").rate_args(max, 1920, 1080, 30);
        assert_eq!(value_after(&amf, "-qp_i"), Some("14"));
        let qsv = encoder("h264_qsv").rate_args(high, 1920, 1080, 30);
        assert_eq!(value_after(&qsv, "-global_quality"), Some("20"));
        #[cfg(target_os = "macos")]
        {
            let q = |quality| {
                let rate = RateControl::Quality(quality);
                let args = encoder("h264_videotoolbox").rate_args(rate, 1920, 1080, 30);
                assert_eq!(value_after(&args, "-b:v"), None);
                assert_eq!(value_after(&args, "-g"), Some("250"));
                value_after(&args, "-q:v").unwrap().to_string()
            };
            assert_eq!(q(VideoQuality::Standard), "72");
            assert_eq!(q(VideoQuality::High), "79");
            assert_eq!(q(VideoQuality::Max), "84");
        }
        // Bitrate-only encoders get a bitrate scaled from the preset.
        let mf = encoder("h264_mf").rate_args(high, 1920, 1080, 30);
        let bps: u64 = value_after(&mf, "-b:v").unwrap().parse().unwrap();
        assert_eq!(bps, (1920.0 * 1080.0 * 30.0 * 0.15) as u64);
    }

    /// macOS prefers VideoToolbox, tested first like the other GPU encoders, then libx264;
    /// elsewhere the order is as it was.
    #[test]
    fn encoders_are_tried_in_order() {
        let order: Vec<_> = H264_ENCODERS.iter().map(|e| (e.name, e.hardware)).collect();
        let mut expected = vec![
            ("h264_nvenc", true),
            ("h264_amf", true),
            ("h264_qsv", true),
            ("libx264", false),
            ("h264_mf", false),
            ("h264_videotoolbox", false),
            ("libopenh264", false),
        ];
        if cfg!(target_os = "macos") {
            expected.insert(3, ("h264_videotoolbox", true));
        }
        assert_eq!(order, expected);
    }

    /// Every encoder that works here writes limited-range BT.709 at each quality and at a set
    /// bitrate.
    #[cfg(target_os = "macos")]
    #[test]
    fn working_encoders_take_every_rate_and_tag_the_colour_alike() {
        if !ffmpeg_or_skip() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        for encoder in h264_encoders().unwrap() {
            for (i, rate) in [
                RateControl::Quality(VideoQuality::Standard),
                RateControl::Quality(VideoQuality::High),
                RateControl::Quality(VideoQuality::Max),
                RateControl::Bitrate(5_000_000),
            ]
            .into_iter()
            .enumerate()
            {
                let path = dir.path().join(format!("{}-{i}.mp4", encoder.name));
                let mut export = FfmpegExport::begin_with(
                    encoder,
                    &path,
                    320,
                    180,
                    30,
                    0,
                    0,
                    rate,
                    PixelFormat::Nv12,
                )
                .unwrap();
                // As the GPU compositor hands them over: a flat grey.
                let mut data = vec![100u8; 320 * 180];
                data.resize(320 * 180 * 3 / 2, 128);
                let frame = VideoFrame {
                    pts_us: 0,
                    width: 320,
                    height: 180,
                    stride: 320,
                    format: PixelFormat::Nv12,
                    color: ColorInfo::rec709_limited(),
                    data: data.into(),
                };
                for _ in 0..3 {
                    export.write_video(&frame).unwrap();
                }
                export.finish().unwrap();
                let (mut cmd, log) = command(ffprobe_path().unwrap()).unwrap();
                cmd.args([
                    "-show_entries",
                    "stream=color_range,color_space,color_transfer,color_primaries,pix_fmt",
                ])
                .args(["-of", "default=nk=1:nw=1"])
                .arg(file_arg(&path));
                let tags = String::from_utf8(run(cmd, log, "probe").unwrap()).unwrap();
                assert_eq!(
                    tags.split_whitespace().collect::<Vec<_>>(),
                    ["yuv420p", "tv", "bt709", "bt709", "bt709"],
                    "{} {rate:?}",
                    encoder.name
                );
                let back = decode_bgra(&path, 0).unwrap();
                for got in &back.data[..3] {
                    assert!(got.abs_diff(98) <= 3, "{}: {got}", encoder.name);
                }
            }
        }
        release_decoders();
    }

    #[test]
    fn custom_bitrate_sets_average_and_peak_on_every_encoder() {
        let rate = RateControl::Bitrate(20_000_000);
        for e in H264_ENCODERS {
            let args = e.rate_args(rate, 1920, 1080, 60);
            assert_eq!(value_after(&args, "-b:v"), Some("20000000"), "{}", e.name);
            assert!(
                !args
                    .iter()
                    .any(|a| a == "-crf" || a == "-cq" || a == "-q:v"),
                "{}",
                e.name
            );
            if e.family != EncoderFamily::BitrateOnly {
                assert_eq!(
                    value_after(&args, "-maxrate"),
                    Some("30000000"),
                    "{}",
                    e.name
                );
            }
        }
    }

    #[test]
    fn hwaccel_probe_cache_round_trips_and_trusts_only_known_apis() {
        let dir = tempfile::tempdir().unwrap();
        let cache = dir.path().join("nested").join("hwaccel-probe.json");
        let key = ("/opt/ffmpeg".to_string(), 1234, 99);
        let probe = HwaccelProbe::from_key(key.clone(), Some("cuda"));
        probe.write(&cache);
        let read = HwaccelProbe::read(&cache).unwrap();
        assert_eq!(read, probe);
        assert!(read.matches(&key));
        // A different FFmpeg binary (size or date) needs a new probe.
        assert!(!read.matches(&("/opt/ffmpeg".to_string(), 1235, 99)));
        // Only APIs this platform would try are trusted.
        let expected = HWACCEL_CANDIDATES.contains(&"cuda").then_some("cuda");
        assert_eq!(read.api(), expected);
        assert_eq!(HwaccelProbe::from_key(key, Some("bogus")).api(), None);
        fs::write(&cache, b"not json").unwrap();
        assert!(HwaccelProbe::read(&cache).is_none());
    }

    fn ffmpeg_or_skip() -> bool {
        if available() {
            return true;
        }
        assert!(
            env::var_os(REQUIRE_ENV).is_none(),
            "{REQUIRE_ENV} is set but FFmpeg was not found"
        );
        eprintln!("FFmpeg not found; skipping");
        false
    }

    /// Frame `i` is a distinct grey level so tests can tell which frame came back.
    fn numbered_frames(count: u8, width: u32, height: u32) -> Vec<VideoFrame> {
        (0..count)
            .map(|i| {
                let level = 20 + i * (200 / count.max(1));
                VideoFrame::solid(width, height, level, level, level, 0).unwrap()
            })
            .collect()
    }

    fn mean_level(frame: &VideoFrame) -> f32 {
        let sum: u64 = frame.data.chunks_exact(4).map(|px| u64::from(px[1])).sum();
        sum as f32 / (frame.width * frame.height) as f32
    }

    #[test]
    fn parses_rates_and_rejects_nonsense() {
        assert_eq!(parse_rate(Some("30000/1001")), Some((30000, 1001)));
        assert_eq!(parse_rate(Some("60/1")), Some((60, 1)));
        assert_eq!(parse_rate(Some("0/0")), None);
        assert_eq!(parse_rate(Some("90000/1")), None);
        assert_eq!(parse_rate(None), None);
        assert_eq!(seconds_arg(1_500_000), "1.500000");
        assert_eq!(seconds_arg(42), "0.000042");
    }

    #[test]
    fn solid_colour_round_trips() {
        if !ffmpeg_or_skip() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("solid.mp4");
        write_solid_mp4(&path, 64, 48, 0.92, 0.12, 0.10).unwrap();
        let info = probe_video(&path).unwrap();
        assert_eq!((info.width, info.height), (64, 48));
        let duration = duration_us(&path).unwrap();
        assert!(duration.abs_diff(1_000_000) < 50_000, "duration {duration}");
        let frame = decode_bgra(&path, 500_000).unwrap();
        assert_eq!((frame.width, frame.height, frame.stride), (64, 48, 256));
        let centre = ((24 * 64 + 32) * 4) as usize;
        let bgr = &frame.data[centre..centre + 3];
        let expected = [26u8, 31, 235];
        for (got, want) in bgr.iter().zip(expected) {
            assert!(
                got.abs_diff(want) <= 12,
                "decoded {bgr:?}, expected {expected:?}"
            );
        }
        release_decoders();
    }

    #[test]
    fn sequential_and_random_access_return_the_right_frames() {
        if !ffmpeg_or_skip() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ramp.mp4");
        let frames = numbered_frames(10, 32, 32);
        encode_bgra_mp4(&path, &frames, 10).unwrap();
        let expected: Vec<f32> = frames.iter().map(mean_level).collect();
        let check = |time_us: u64, index: usize| {
            let frame = decode_bgra(&path, time_us).unwrap();
            let level = mean_level(&frame);
            assert!(
                (level - expected[index]).abs() < 6.0,
                "at {time_us}us got level {level}, expected frame {index} ({})",
                expected[index]
            );
        };
        // Forward reads, including a time between frames and a skipped frame.
        check(0, 0);
        check(100_000, 1);
        check(150_000, 1);
        check(300_000, 3);
        // Backwards seek, then the same frame twice.
        check(200_000, 2);
        check(200_000, 2);
        // Past the end holds the last frame.
        check(900_000, 9);
        check(5_000_000, 9);
        release_decoders();
    }

    #[test]
    fn preview_decoders_step_back_through_their_history() {
        if !ffmpeg_or_skip() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ramp.mp4");
        let frames = numbered_frames(10, 32, 32);
        encode_bgra_mp4(&path, &frames, 10).unwrap();
        let expected: Vec<f32> = frames.iter().map(mean_level).collect();
        let info = probe_video(&path).unwrap();
        let preview = DecodeLimit {
            interactive: true,
            ..DecodeLimit::NONE
        };
        let mut stream = FrameStream::open(&path, &info, preview, 0, None).unwrap();
        stream.frame_at(800_000).unwrap();
        assert!(stream.can_serve(500_000) && stream.can_serve(0));
        for (time_us, index) in [(500_000, 5), (550_000, 5), (0, 0), (700_000, 7)] {
            let frame = stream.frame_at(time_us).unwrap();
            assert_eq!(frame.pts_us, index as u64 * 100_000);
            let level = mean_level(&frame);
            assert!(
                (level - expected[index]).abs() < 6.0,
                "at {time_us}us got level {level}, expected frame {index}"
            );
        }
        // Reading on afterwards carries on from where it was.
        assert_eq!(stream.frame_at(900_000).unwrap().pts_us, 900_000);
        // Exports never read backwards, so they keep nothing.
        let mut export = FrameStream::open(&path, &info, DecodeLimit::NONE, 0, None).unwrap();
        export.frame_at(800_000).unwrap();
        assert!(!export.can_serve(500_000));
        assert!(export.history.is_empty());
    }

    #[test]
    fn a_new_decoder_and_one_reading_on_show_the_same_frame() {
        if !ffmpeg_or_skip() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ramp.mp4");
        let frames = numbered_frames(10, 32, 32);
        encode_bgra_mp4(&path, &frames, 10).unwrap();
        let expected: Vec<f32> = frames.iter().map(mean_level).collect();
        let info = probe_video(&path).unwrap();
        // Between frame starts: frame 5 shows from 0.5 s to 0.6 s.
        for time_us in [560_000u64, 510_000, 590_000, 500_000] {
            let mut fresh =
                FrameStream::open(&path, &info, DecodeLimit::NONE, time_us, None).unwrap();
            let mut on = FrameStream::open(&path, &info, DecodeLimit::NONE, 0, None).unwrap();
            on.frame_at(200_000).unwrap();
            let (a, b) = (
                fresh.frame_at(time_us).unwrap(),
                on.frame_at(time_us).unwrap(),
            );
            for (frame, how) in [(&a, "new"), (&b, "reading on")] {
                let level = mean_level(frame);
                assert!(
                    (level - expected[5]).abs() < 6.0,
                    "{how} decoder at {time_us}us shows level {level}, frame 5 is {}",
                    expected[5]
                );
            }
            assert_eq!(a.pts_us, b.pts_us, "at {time_us}us");
        }
    }

    #[test]
    fn a_step_back_past_the_history_starts_its_decoder_early() {
        if !ffmpeg_or_skip() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ramp.mp4");
        let frames = numbered_frames(10, 32, 32);
        encode_bgra_mp4(&path, &frames, 10).unwrap();
        let expected: Vec<f32> = frames.iter().map(mean_level).collect();
        let preview = DecodeLimit {
            interactive: true,
            ..DecodeLimit::NONE
        };
        decode_bgra_limited(&path, 700_000, preview).unwrap();
        // Behind the decoder at 0.7 s, which started there: a new one starts a second earlier.
        let frame = decode_bgra_limited(&path, 600_000, preview).unwrap();
        assert_eq!(frame.pts_us, 600_000);
        let starts = |path: &Path| -> Vec<u64> {
            let cache = DECODERS.lock();
            let streams = cache.streams.iter().filter(|s| s.path == path);
            streams.map(|s| s.start_us).collect()
        };
        assert!(starts(&path).contains(&0));
        let frame = decode_bgra_limited(&path, 200_000, preview).unwrap();
        assert_eq!(frame.pts_us, 200_000);
        assert!((mean_level(&frame) - expected[2]).abs() < 6.0);

        // A bigger jump back starts its decoder where it is asked to. (Other tests share the
        // decoder cache, so only what was started is checked, not how many are left.)
        let other = dir.path().join("other.mp4");
        encode_bgra_mp4(&other, &frames, 10).unwrap();
        decode_bgra_limited(&other, 900_000, preview).unwrap();
        decode_bgra_limited(&other, 300_000, preview).unwrap();
        assert!(starts(&other).contains(&300_000));
        release_decoders();
    }

    #[test]
    fn back_starts_land_on_whole_frames_within_the_history() {
        let source = VideoInfo {
            width: 1920,
            height: 1080,
            rate: (60, 1),
            alpha: Alpha::None,
        };
        let preview = DecodeLimit {
            max_width: 1280,
            max_height: 720,
            max_rate: 30,
            interactive: true,
            yuv: true,
        };
        // 33 frames back at 30 fps, and the request is a whole frame of the new decoder.
        assert_eq!(
            FrameStream::back_start(&source, preview, 5_000_000),
            3_900_000
        );
        assert_eq!(FrameStream::back_start(&source, preview, 300_000), 0);
        assert_eq!(FrameStream::back_start(&source, preview, 316_000), 16_000);
        let odd = DecodeLimit {
            max_rate: 0,
            ..preview
        };
        // A camera's average rate just under 30 fps still reaches more than a second back.
        for rate in [(30000, 1001), (4125000, 137509)] {
            let camera = VideoInfo { rate, ..source };
            let start = FrameStream::back_start(&camera, odd, 7_777_777);
            assert!(7_777_777 - start > 1_000_000, "{rate:?}: back to {start}");
            let frames =
                (7_777_777 - start + 1) as u128 * rate.0 as u128 / (1_000_000 * rate.1 as u128);
            assert_eq!(frames, 33, "{rate:?}: whole frames back");
        }
        // Big frames: no further back than the history holds.
        let full = DecodeLimit {
            max_width: 0,
            max_height: 0,
            ..preview
        };
        let held = FrameStream::history_frames(&source, full);
        let frame_us = 1_000_000 / 30;
        assert!(5_000_000 - FrameStream::back_start(&source, full, 5_000_000) < held * frame_us);
        // Exports keep no history.
        assert_eq!(FrameStream::history_frames(&source, DecodeLimit::NONE), 0);
    }

    #[test]
    fn limits_keep_aspect_and_cap_rate() {
        let source = VideoInfo {
            width: 3840,
            height: 2160,
            rate: (60, 1),
            alpha: Alpha::None,
        };
        let limit = DecodeLimit {
            max_width: 1280,
            max_height: 1280,
            max_rate: 30,
            interactive: false,
            yuv: false,
        };
        assert_eq!(
            limit.apply(&source),
            VideoInfo {
                width: 1280,
                height: 720,
                rate: (30, 1),
                alpha: Alpha::None,
            }
        );
        assert_eq!(DecodeLimit::NONE.apply(&source), source);
        let small = VideoInfo {
            width: 640,
            height: 480,
            rate: (24000, 1001),
            alpha: Alpha::None,
        };
        assert_eq!(limit.apply(&small), small);
    }

    #[test]
    fn limited_decode_scales_frames() {
        if !ffmpeg_or_skip() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("big.mp4");
        write_solid_mp4(&path, 128, 64, 0.1, 0.8, 0.1).unwrap();
        let limit = DecodeLimit {
            max_width: 32,
            max_height: 32,
            max_rate: 10,
            interactive: true,
            yuv: false,
        };
        let frame = decode_bgra_limited(&path, 250_000, limit).unwrap();
        assert_eq!((frame.width, frame.height), (32, 16));
        // A fresh stream starts on the file's frame showing then (30 fps); the next frame is
        // one 10 fps step on.
        assert_eq!(frame.pts_us, 233_333);
        let next = decode_bgra_limited(&path, 350_000, limit).unwrap();
        assert_eq!(next.pts_us, 333_333);
        let full = decode_bgra(&path, 250_000).unwrap();
        assert_eq!((full.width, full.height), (128, 64));
        release_decoders();
    }

    #[test]
    fn alpha_is_read_from_the_pixel_format_or_the_vp9_tag() {
        assert_eq!(
            Alpha::of(Some("prores"), Some("yuva444p12le"), None),
            Alpha::InFormat
        );
        assert_eq!(
            Alpha::of(Some("qtrle"), Some("argb"), None),
            Alpha::InFormat
        );
        assert_eq!(
            Alpha::of(Some("png"), Some("rgba64be"), None),
            Alpha::InFormat
        );
        assert_eq!(
            Alpha::of(Some("vp9"), Some("yuv420p"), Some("1")),
            Alpha::Vp9
        );
        assert_eq!(
            Alpha::of(Some("vp9"), Some("yuv420p"), Some("0")),
            Alpha::None
        );
        assert_eq!(Alpha::of(Some("h264"), Some("yuv420p"), None), Alpha::None);
        assert_eq!(
            Alpha::of(Some("h264"), Some("nv12"), Some("1")),
            Alpha::None
        );
    }

    /// Writes a 64x48, 1 s clip that is clear except an opaque white box at its centre.
    fn write_transparent(path: &Path, codec: &[&str]) {
        let (mut cmd, log) = command(ffmpeg_path().unwrap()).unwrap();
        cmd.args(["-nostdin", "-y", "-f", "lavfi", "-i"])
            .arg("color=c=black@0.0:s=64x48:r=10:d=1,format=rgba,drawbox=x=16:y=12:w=32:h=24:color=white:t=fill:replace=1")
            .args(codec)
            .arg(file_arg(path));
        run(cmd, log, "writing a transparent clip failed").unwrap();
    }

    #[test]
    fn transparent_clips_decode_with_their_alpha_even_when_nv12_is_asked_for() {
        if !ffmpeg_or_skip() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let webm = dir.path().join("overlay.webm");
        let mov = dir.path().join("overlay.mov");
        write_transparent(
            &webm,
            &[
                "-c:v",
                "libvpx-vp9",
                "-pix_fmt",
                "yuva420p",
                "-b:v",
                "0",
                "-crf",
                "20",
            ],
        );
        write_transparent(
            &mov,
            &[
                "-c:v",
                "prores_ks",
                "-profile:v",
                "4444",
                "-pix_fmt",
                "yuva444p10le",
            ],
        );
        let preview = DecodeLimit {
            max_width: 0,
            max_height: 0,
            max_rate: 0,
            interactive: true,
            yuv: true,
        };
        for (path, alpha) in [(&webm, Alpha::Vp9), (&mov, Alpha::InFormat)] {
            assert_eq!(
                probe_video(path).unwrap().alpha,
                alpha,
                "{}",
                path.display()
            );
            let frame = decode_bgra_limited(path, 500_000, preview).unwrap();
            assert_eq!(frame.format, PixelFormat::Bgra8888, "{}", path.display());
            let alpha_at = |x: u32, y: u32| frame.data[(y * frame.stride + x * 4 + 3) as usize];
            assert!(
                alpha_at(2, 2) < 8,
                "{}: corner alpha {}",
                path.display(),
                alpha_at(2, 2)
            );
            assert!(
                alpha_at(32, 24) > 247,
                "{}: centre alpha {}",
                path.display(),
                alpha_at(32, 24)
            );
        }
        // An opaque clip still comes as NV12.
        let opaque = dir.path().join("opaque.mp4");
        write_solid_mp4(&opaque, 64, 48, 0.1, 0.8, 0.1).unwrap();
        let frame = decode_bgra_limited(&opaque, 500_000, preview).unwrap();
        assert_eq!(frame.format, PixelFormat::Nv12);
        release_decoders();
    }

    #[test]
    fn export_muxes_video_and_audio() {
        if !ffmpeg_or_skip() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("export.mp4");
        let mut session = FfmpegExport::begin(&path, 64, 64, 30, 48_000, 2).unwrap();
        let frame = VideoFrame::solid(64, 64, 10, 200, 30, 0).unwrap();
        let tone: Vec<i16> = (0..1_600 * 2).map(|i| ((i % 100) * 100) as i16).collect();
        for _ in 0..30 {
            session.write_video(&frame).unwrap();
            session.write_audio(&tone).unwrap();
        }
        session.finish().unwrap();
        assert!(path.is_file());
        let leftovers: Vec<_> = fs::read_dir(dir.path())
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .filter(|name| name != "export.mp4")
            .collect();
        assert!(
            leftovers.is_empty(),
            "temp files left behind: {leftovers:?}"
        );
        let duration = duration_us(&path).unwrap();
        assert!(
            duration.abs_diff(1_000_000) <= 80_000,
            "duration {duration}"
        );
        let output = probe(&path, &["-show_entries", "stream=codec_name"]).unwrap();
        assert_eq!(output.streams.len(), 2);
    }

    #[test]
    fn dropped_session_cleans_up() {
        if !ffmpeg_or_skip() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("aborted.mp4");
        let mut session = FfmpegExport::begin(&path, 32, 32, 30, 48_000, 2).unwrap();
        session
            .write_video(&VideoFrame::solid(32, 32, 0, 0, 0, 0).unwrap())
            .unwrap();
        drop(session);
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
    }
}
