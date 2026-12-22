//! Shared decoder/encoder adapters. Frames are owned on the native/Rust side.
pub mod audio;
pub mod caption_read;
pub mod declick;
pub mod ffmpeg;
pub mod graphics_read;
pub mod motion;
mod native;
pub mod polish;
pub mod room_tone;
pub mod shots;
pub mod sound_read;
pub mod sound_split;
pub mod transition_looks;
pub mod transitions;

use crate::project::pcm::PcmReader;
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::OnceLock;

pub const MAX_FRAME_DIM: u32 = 4096;
pub const MAX_ENCODE_FRAMES: u32 = 8;
pub const CONCURRENT_ENCODER_LIMIT: u32 = 1;
pub const COMPOSITOR_BACKEND: &str = "wgpu-27.0.1";
pub const COPIES_DECODE: u32 = 1;
pub const COPIES_ENCODE: u32 = 1;
/// Mean absolute BGRA delta allowed between preview readback and independently decoded export.
pub const PARITY_MEAN_TOLERANCE: f32 = 16.0;
pub const PARITY_REGION_MEAN_TOLERANCE: f32 = 48.0;
pub const COMPOSITOR_MEAN_TOLERANCE: f32 = 3.0;
pub const COMPOSITOR_MAX_TOLERANCE: u8 = 40;

/// Constant-quality presets for H.264 export.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum VideoQuality {
    /// Smaller files; fine for drafts and talking-head footage.
    Standard,
    /// Sharp screen text at a reasonable size. The default.
    #[default]
    High,
    /// Near-lossless; large files.
    Max,
}

impl VideoQuality {
    /// Bits per pixel per frame for encoders that only take a bitrate target.
    pub fn bits_per_pixel(self) -> f64 {
        match self {
            Self::Standard => 0.08,
            Self::High => 0.15,
            Self::Max => 0.25,
        }
    }
}

/// How the H.264 encoder spends bits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RateControl {
    /// Constant quality: the encoder picks the bitrate.
    Quality(VideoQuality),
    /// Average bitrate in bits per second, with peaks up to 1.5x.
    Bitrate(u64),
}

impl Default for RateControl {
    fn default() -> Self {
        Self::Quality(VideoQuality::default())
    }
}

impl RateControl {
    /// A bitrate for encoders that cannot do constant quality.
    pub fn target_bps(self, width: u32, height: u32, fps: u32) -> u64 {
        match self {
            Self::Bitrate(bps) => bps,
            Self::Quality(quality) => {
                let pixels = width as f64 * height as f64 * fps.max(1) as f64;
                ((pixels * quality.bits_per_pixel()) as u64).max(1_000_000)
            }
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum PixelFormat {
    Bgra8888,
    /// 4:2:0 video as decoded: a full-size luma plane, then a half-size plane of interleaved
    /// chroma pairs, each `stride` bytes a row. Limited-range BT.709, as FFmpeg is asked for.
    /// A third of BGRA's bytes; the GPU compositor converts it to RGB.
    Nv12,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ColorInfo {
    pub primaries: String,
    pub transfer: String,
    pub matrix: String,
    pub range: String,
    pub compositing_space: String,
}

impl ColorInfo {
    /// SDR Rec.709 RGB, full range in the in-process BGRA buffer.
    pub fn rec709_full() -> Self {
        Self {
            primaries: "bt709".into(),
            transfer: "bt709".into(),
            matrix: "identity".into(),
            range: "full".into(),
            compositing_space: "bt709_encoded".into(),
        }
    }

    /// SDR Rec.709 YCbCr, limited range: NV12 as decoded, or as made for the encoder.
    pub fn rec709_limited() -> Self {
        Self {
            matrix: "bt709".into(),
            range: "limited".into(),
            ..Self::rec709_full()
        }
    }
}

/// A frame's pixels, shared: cloning a frame (a cached still, the wallpaper, a decoded frame
/// handed to the compositor) does not copy them. Writing to them copies only if another frame
/// still shares them. Reads and writes like a `Vec<u8>`.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct PixelBuffer(std::sync::Arc<Vec<u8>>);

impl PixelBuffer {
    /// The bytes, copied only if they are shared.
    pub fn into_vec(self) -> Vec<u8> {
        std::sync::Arc::try_unwrap(self.0).unwrap_or_else(|shared| (*shared).clone())
    }

    /// Whether no other frame shares these bytes.
    pub fn is_unique(&self) -> bool {
        std::sync::Arc::strong_count(&self.0) == 1
    }
}

impl From<Vec<u8>> for PixelBuffer {
    fn from(bytes: Vec<u8>) -> Self {
        Self(std::sync::Arc::new(bytes))
    }
}

impl std::ops::Deref for PixelBuffer {
    type Target = Vec<u8>;
    fn deref(&self) -> &Vec<u8> {
        &self.0
    }
}

impl std::ops::DerefMut for PixelBuffer {
    fn deref_mut(&mut self) -> &mut Vec<u8> {
        std::sync::Arc::make_mut(&mut self.0)
    }
}

impl std::fmt::Debug for PixelBuffer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "PixelBuffer({} bytes)", self.0.len())
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct VideoFrame {
    pub pts_us: u64,
    pub width: u32,
    pub height: u32,
    pub stride: u32,
    pub format: PixelFormat,
    pub color: ColorInfo,
    pub data: PixelBuffer,
}

impl VideoFrame {
    /// Bytes the pixels take: BGRA rows, or NV12's luma rows then half as many chroma rows.
    pub fn byte_len(&self) -> usize {
        let rows = match self.format {
            PixelFormat::Bgra8888 => self.height as usize,
            PixelFormat::Nv12 => self.height as usize + (self.height as usize).div_ceil(2),
        };
        self.stride as usize * rows
    }

    /// The picture as BGRA, for code that works on RGB pixels (the CPU compositor). NV12 is
    /// converted the way the GPU compositor's shader does it.
    pub fn to_bgra(&self) -> VideoFrame {
        if self.format == PixelFormat::Bgra8888 {
            return self.clone();
        }
        let (w, h, stride) = (
            self.width as usize,
            self.height as usize,
            self.stride as usize,
        );
        let mut data = vec![0u8; w * h * 4];
        let chroma = &self.data[stride * h..];
        let clamp = |v: f32| (v * 255.0).round().clamp(0.0, 255.0) as u8;
        for y in 0..h {
            for x in 0..w {
                let luma = self.data.get(y * stride + x).copied().unwrap_or(16);
                let i = (y / 2) * stride + (x / 2) * 2;
                let cb = chroma.get(i).copied().unwrap_or(128);
                let cr = chroma.get(i + 1).copied().unwrap_or(128);
                let l = (luma as f32 - 16.0) / 219.0;
                let u = (cb as f32 - 128.0) / 224.0;
                let v = (cr as f32 - 128.0) / 224.0;
                let o = (y * w + x) * 4;
                data[o] = clamp(l + 1.8556 * u);
                data[o + 1] = clamp(l - 0.1873 * u - 0.4681 * v);
                data[o + 2] = clamp(l + 1.5748 * v);
                data[o + 3] = 255;
            }
        }
        VideoFrame {
            pts_us: self.pts_us,
            width: self.width,
            height: self.height,
            stride: self.width * 4,
            format: PixelFormat::Bgra8888,
            color: ColorInfo::rec709_full(),
            data: data.into(),
        }
    }

    pub fn solid(
        width: u32,
        height: u32,
        b: u8,
        g: u8,
        r: u8,
        pts_us: u64,
    ) -> Result<Self, String> {
        validate_dim(width, height)?;
        let stride = width.saturating_mul(4);
        let mut data = vec![0u8; (stride * height) as usize];
        for pixel in data.chunks_exact_mut(4) {
            pixel[0] = b;
            pixel[1] = g;
            pixel[2] = r;
            pixel[3] = 255;
        }
        Ok(Self {
            pts_us,
            width,
            height,
            stride,
            format: PixelFormat::Bgra8888,
            color: ColorInfo::rec709_full(),
            data: data.into(),
        })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct AudioBuffer {
    pub pts_us: u64,
    pub sample_rate: u32,
    pub channels: u16,
    pub samples: Vec<f32>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MediaInteropStatus {
    pub decoder_backend: String,
    pub compositor_backend: String,
    pub encoder_backend: String,
    pub ffmpeg_pinned: bool,
    pub supported: bool,
    pub preview_available: bool,
    pub copies_decode: u32,
    pub copies_composite: u32,
    pub copies_encode: u32,
    pub concurrent_encoder_limit: u32,
    pub color_space: String,
    pub wgpu_adapter: Option<String>,
    pub diagnostics: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MediaParityReport {
    pub matched: bool,
    pub preview_width: u32,
    pub preview_height: u32,
    pub export_width: u32,
    pub export_height: u32,
    pub preview_pts_us: u64,
    pub export_pts_us: u64,
    pub max_abs_delta: u8,
    pub mean_abs_delta: f32,
    pub region_mean_delta: f32,
    pub compositor_mean_delta: f32,
    pub compositor_max_delta: u8,
    pub copies_decode: u32,
    pub copies_composite: u32,
    pub copies_encode: u32,
    pub concurrent_encoder_limit: u32,
    pub decoder_backend: String,
    pub compositor_backend: String,
    pub encoder_backend: String,
    pub ffmpeg_pinned: bool,
    pub color_space: String,
    pub pcm_peak: f32,
    pub pcm_rms: f32,
    pub diagnostics: Vec<String>,
}

#[derive(Debug)]
pub struct EncoderGate {
    busy: AtomicBool,
    in_flight: AtomicU32,
}

#[derive(Debug)]
pub struct EncoderSlot<'a> {
    gate: &'a EncoderGate,
}

impl EncoderGate {
    pub fn new() -> Self {
        Self {
            busy: AtomicBool::new(false),
            in_flight: AtomicU32::new(0),
        }
    }

    pub fn try_acquire(&self) -> Result<EncoderSlot<'_>, String> {
        if self
            .busy
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            return Err("Concurrent encoder limit is 1".into());
        }
        self.in_flight.store(1, Ordering::SeqCst);
        Ok(EncoderSlot { gate: self })
    }

    pub fn in_flight(&self) -> u32 {
        self.in_flight.load(Ordering::SeqCst)
    }
}

impl Drop for EncoderSlot<'_> {
    fn drop(&mut self) {
        self.gate.in_flight.store(0, Ordering::SeqCst);
        self.gate.busy.store(false, Ordering::SeqCst);
    }
}

impl Default for EncoderGate {
    fn default() -> Self {
        Self::new()
    }
}

pub fn validate_dim(width: u32, height: u32) -> Result<(), String> {
    if width == 0 || height == 0 || width > MAX_FRAME_DIM || height > MAX_FRAME_DIM {
        return Err("Invalid media frame dimensions".into());
    }
    Ok(())
}

/// Set to log per-stage preview and decode timings to stderr.
pub const PROFILE_ENV: &str = "AEROEDITS_PROFILE";

/// Logs how long `stage` took when `AEROEDITS_PROFILE` is set.
/// Whether `AEROEDITS_PROFILE` is set.
pub(crate) fn profiling() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var_os(PROFILE_ENV).is_some())
}

pub(crate) fn profile(stage: &str, started: std::time::Instant) {
    if profiling() {
        eprintln!(
            "[profile] {stage}: {:.1} ms",
            started.elapsed().as_secs_f64() * 1000.0
        );
    }
}

/// When the Shorts Studio last switched shorts, while its first frame is on its way.
static SWITCH_STARTED: std::sync::Mutex<Option<std::time::Instant>> = std::sync::Mutex::new(None);

/// With `AEROEDITS_PROFILE` set, starts timing a switch between shorts.
pub(crate) fn switch_started() {
    if profiling() {
        *SWITCH_STARTED.lock().unwrap() = Some(std::time::Instant::now());
    }
}

/// Logs how long after the switch `stage` came; `last` ends the switch.
#[allow(dead_code)] // Only the native preview paths call it.
pub(crate) fn switch_stage(stage: &str, last: bool) {
    if !profiling() {
        return;
    }
    let mut started = SWITCH_STARTED.lock().unwrap();
    if let Some(at) = *started {
        eprintln!(
            "[profile] short switch: {stage} at {:.1} ms",
            at.elapsed().as_secs_f64() * 1000.0
        );
        if last {
            *started = None;
        }
    }
}

/// Set to `native` on macOS for the Swift bridge, or `ffmpeg` for FFmpeg even where it is missing.
pub const MEDIA_BACKEND_ENV: &str = "AEROEDITS_MEDIA_BACKEND";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MediaBackend {
    /// The Swift AVFoundation/VideoToolbox bridge (macOS only).
    Native,
    /// FFmpeg subprocesses, on every platform.
    Ffmpeg,
}

/// FFmpeg, on every platform. On macOS the Swift bridge runs when it is asked for, or when
/// FFmpeg is not installed: it cannot open WebM (every motion graphic) or MKV.
pub fn media_backend() -> MediaBackend {
    static BACKEND: OnceLock<MediaBackend> = OnceLock::new();
    *BACKEND.get_or_init(|| {
        let native_built = cfg!(all(target_os = "macos", not(stub_swift_ffi)));
        let asked = std::env::var(MEDIA_BACKEND_ENV).unwrap_or_default();
        let backend = choose_backend(native_built, &asked, ffmpeg::available);
        if backend == MediaBackend::Native && !asked.trim().eq_ignore_ascii_case("native") {
            eprintln!("{NO_FFMPEG_ON_MAC}");
        }
        backend
    })
}

const NO_FFMPEG_ON_MAC: &str = "FFmpeg was not found, so the built-in macOS media code is used: \
    motion graphics, WebM and MKV files will not open. Install FFmpeg (`brew install ffmpeg`) \
    and restart AeroEdits.";

fn choose_backend(
    native_built: bool,
    asked: &str,
    ffmpeg_available: impl FnOnce() -> bool,
) -> MediaBackend {
    let asked = asked.trim();
    if !native_built || asked.eq_ignore_ascii_case("ffmpeg") {
        MediaBackend::Ffmpeg
    } else if asked.eq_ignore_ascii_case("native") || !ffmpeg_available() {
        MediaBackend::Native
    } else {
        MediaBackend::Ffmpeg
    }
}

/// Decodes with the Swift bridge, saying what is missing when it cannot open the container.
fn decode_native(path: &Path, time_us: u64) -> Result<VideoFrame, String> {
    native::decode_bgra(path, time_us).map_err(|error| {
        let needs_ffmpeg = path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("webm") || ext.eq_ignore_ascii_case("mkv"));
        if needs_ffmpeg {
            format!("{error}: WebM and MKV need FFmpeg on macOS (`brew install ffmpeg`)")
        } else {
            error
        }
    })
}

pub fn decoder_backend() -> &'static str {
    match media_backend() {
        MediaBackend::Native => "videotoolbox",
        MediaBackend::Ffmpeg => "ffmpeg",
    }
}

pub fn encoder_backend() -> String {
    match media_backend() {
        MediaBackend::Native => "videotoolbox-h264".into(),
        MediaBackend::Ffmpeg => match ffmpeg::encoder_name() {
            Some(name) => format!("ffmpeg-{name}"),
            None => "ffmpeg-unavailable".into(),
        },
    }
}

/// Whether decode and export can run here.
pub fn media_supported() -> bool {
    match media_backend() {
        MediaBackend::Native => true,
        MediaBackend::Ffmpeg => ffmpeg::available() && ffmpeg::encoder_name().is_some(),
    }
}

pub fn decode_h264_frame(path: &Path, time_us: u64) -> Result<VideoFrame, String> {
    match media_backend() {
        MediaBackend::Native => decode_native(path, time_us),
        MediaBackend::Ffmpeg => ffmpeg::decode_bgra(path, time_us),
    }
}

/// Decode for preview: the FFmpeg backend scales and rate-caps to `limit`; the Swift bridge
/// ignores it.
pub fn decode_h264_frame_limited(
    path: &Path,
    time_us: u64,
    limit: ffmpeg::DecodeLimit,
) -> Result<VideoFrame, String> {
    match media_backend() {
        MediaBackend::Native => decode_native(path, time_us),
        MediaBackend::Ffmpeg => ffmpeg::decode_bgra_limited(path, time_us, limit),
    }
}

/// Starts decoding `path` at `time_us` ahead of need, where the backend keeps decoders open
/// (FFmpeg): a cut coming up then plays without waiting for one.
/// False when it was turned away for now (ask again later).
pub fn prefetch_video(path: &Path, time_us: u64, limit: ffmpeg::DecodeLimit) -> bool {
    media_backend() != MediaBackend::Ffmpeg || ffmpeg::prefetch(path, time_us, limit)
}

/// Container duration of a media file.
pub fn media_duration_us(path: &Path) -> Result<u64, String> {
    match media_backend() {
        MediaBackend::Native => crate::export::native_media_duration_us(path),
        MediaBackend::Ffmpeg => ffmpeg::duration_us(path),
    }
}

/// Frees decoder state kept between calls, such as open FFmpeg processes.
pub fn release_decoders() {
    if media_backend() == MediaBackend::Ffmpeg {
        ffmpeg::release_decoders();
    }
}

pub fn encode_h264_frames(path: &Path, frames: &[VideoFrame], fps: u32) -> Result<(), String> {
    match media_backend() {
        MediaBackend::Native => native::encode_bgra_mp4(path, frames, fps),
        MediaBackend::Ffmpeg => {
            if frames.is_empty() || frames.len() as u32 > MAX_ENCODE_FRAMES {
                return Err("Encoder requires 1..=8 frames".into());
            }
            ffmpeg::encode_bgra_mp4(path, frames, fps)
        }
    }
}

pub fn write_solid_h264(
    path: &Path,
    width: u32,
    height: u32,
    r: f32,
    g: f32,
    b: f32,
) -> Result<(), String> {
    match media_backend() {
        MediaBackend::Native => native::write_solid_mp4(path, width, height, r, g, b),
        MediaBackend::Ffmpeg => ffmpeg::write_solid_mp4(path, width, height, r, g, b),
    }
}

pub fn decode_pcm(path: &Path, max_frames: usize) -> Result<AudioBuffer, String> {
    let mut reader = PcmReader::open(path)?;
    let info = reader.info().clone();
    let mut buf = vec![
        0.0f32;
        max_frames
            .saturating_mul(info.channels as usize)
            .max(info.channels as usize)
    ];
    let frames = reader.read_frames(&mut buf, max_frames)?;
    buf.truncate(frames * info.channels as usize);
    Ok(AudioBuffer {
        pts_us: 0,
        sample_rate: info.sample_rate,
        channels: info.channels,
        samples: buf,
    })
}

pub fn compare_frames(preview: &VideoFrame, exported: &VideoFrame) -> Result<(u8, f32), String> {
    if preview.width != exported.width || preview.height != exported.height {
        return Err("Preview and export dimensions differ".into());
    }
    if preview.format != exported.format {
        return Err("Preview and export pixel formats differ".into());
    }
    let inset = preview.width.min(preview.height).saturating_div(8).max(4);
    let mut max_delta = 0u8;
    let mut sum = 0u64;
    let mut count = 0u64;
    for y in inset..preview.height.saturating_sub(inset) {
        for x in inset..preview.width.saturating_sub(inset) {
            let pi = (y * preview.stride + x * 4) as usize;
            let ei = (y * exported.stride + x * 4) as usize;
            for c in 0..3 {
                let delta = preview.data[pi + c].abs_diff(exported.data[ei + c]);
                max_delta = max_delta.max(delta);
                sum += u64::from(delta);
                count += 1;
            }
        }
    }
    if count == 0 {
        return Err("Parity compare window was empty".into());
    }
    Ok((max_delta, sum as f32 / count as f32))
}

fn region_mean(frame: &VideoFrame, x: u32, y: u32, w: u32, h: u32) -> [f32; 3] {
    let mut sum = [0.0f32; 3];
    let mut count = 0.0f32;
    for row in y..y.saturating_add(h).min(frame.height) {
        for col in x..x.saturating_add(w).min(frame.width) {
            let i = (row * frame.stride + col * 4) as usize;
            sum[0] += f32::from(frame.data[i]);
            sum[1] += f32::from(frame.data[i + 1]);
            sum[2] += f32::from(frame.data[i + 2]);
            count += 1.0;
        }
    }
    if count > 0.0 {
        [sum[0] / count, sum[1] / count, sum[2] / count]
    } else {
        [0.0, 0.0, 0.0]
    }
}

pub fn region_mean_delta(preview: &VideoFrame, exported: &VideoFrame) -> f32 {
    let mut worst = 0.0f32;
    for (x, y, w, h) in [(2u32, 50, 6, 6), (22, 26, 12, 8), (50, 8, 4, 4)] {
        let a = region_mean(preview, x, y, w, h);
        let b = region_mean(exported, x, y, w, h);
        for i in 0..3 {
            worst = worst.max((a[i] - b[i]).abs());
        }
    }
    worst
}

pub fn interop_status(
    adapter_name: Option<String>,
    diagnostics: Vec<String>,
) -> MediaInteropStatus {
    MediaInteropStatus {
        decoder_backend: decoder_backend().into(),
        compositor_backend: COMPOSITOR_BACKEND.into(),
        encoder_backend: encoder_backend(),
        ffmpeg_pinned: false,
        supported: media_supported(),
        preview_available: false,
        copies_decode: COPIES_DECODE,
        copies_composite: crate::render::COPIES_COMPOSITE,
        copies_encode: COPIES_ENCODE,
        concurrent_encoder_limit: CONCURRENT_ENCODER_LIMIT,
        color_space: "rec709_full".into(),
        wgpu_adapter: adapter_name,
        diagnostics,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encoder_gate_rejects_a_second_encode() {
        let gate = EncoderGate::new();
        let first = gate.try_acquire().unwrap();
        assert_eq!(gate.in_flight(), 1);
        assert!(gate
            .try_acquire()
            .unwrap_err()
            .contains("Concurrent encoder"));
        drop(first);
        assert_eq!(gate.in_flight(), 0);
        let _second = gate.try_acquire().expect("gate should release");
    }

    #[test]
    fn ffmpeg_is_the_default_backend_and_swift_the_way_back() {
        use MediaBackend::{Ffmpeg, Native};
        // Without the Swift bridge (Windows, Linux) it is always FFmpeg.
        for asked in ["", "native", "ffmpeg"] {
            assert_eq!(choose_backend(false, asked, || false), Ffmpeg);
        }
        assert_eq!(choose_backend(true, "", || true), Ffmpeg);
        assert_eq!(choose_backend(true, "", || false), Native);
        assert_eq!(choose_backend(true, "Native", || true), Native);
        assert_eq!(choose_backend(true, "FFmpeg", || false), Ffmpeg);
    }

    /// What the Swift reader could not do on macOS: a transparent VP9 WebM (as every motion
    /// graphic is), an MKV, and a frame late in a long file without reading all before it.
    #[test]
    fn default_backend_reads_transparent_webm_mkv_and_late_frames() {
        if media_backend() != MediaBackend::Ffmpeg || !ffmpeg::available() {
            eprintln!("SKIPPED: the FFmpeg backend is not in use");
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let make = |name: &str, args: &[&str]| {
            let path = dir.path().join(name);
            let made = std::process::Command::new(ffmpeg::ffmpeg_path().unwrap())
                .args(["-v", "error", "-nostdin", "-y", "-f", "lavfi", "-i"])
                .args(args)
                .arg(&path)
                .status()
                .unwrap();
            assert!(made.success(), "making {name}");
            path
        };
        let pixel = |frame: &VideoFrame, x: u32, y: u32| {
            let i = (y * frame.stride + x * 4) as usize;
            [0, 1, 2, 3].map(|c| frame.data[i + c])
        };

        let webm = make(
            "graphic.webm",
            &[
                "color=c=black@0.0:s=64x48:r=10:d=1,format=rgba,\
                 drawbox=x=16:y=12:w=32:h=24:color=white:t=fill:replace=1",
                "-c:v",
                "libvpx-vp9",
                "-pix_fmt",
                "yuva420p",
            ],
        );
        let frame = decode_h264_frame(&webm, 500_000).unwrap();
        assert_eq!((frame.width, frame.height), (64, 48));
        assert!(pixel(&frame, 2, 2)[3] < 8, "the corner is clear");
        assert!(pixel(&frame, 32, 24)[3] > 247, "the box is opaque");
        assert!(pixel(&frame, 32, 24)[0] > 240, "the box is white");

        // Black for 50 s, then white: only a frame from the right time is white.
        let late = "color=c=black:s=64x48:r=10:d=60,\
                    drawbox=color=white:t=fill:enable='gte(t,50)'";
        let h264 = ["-c:v", "libx264", "-pix_fmt", "yuv420p"];
        for name in ["late.mkv", "late.mp4"] {
            let path = make(name, &[&[late][..], &h264[..]].concat());
            assert!(media_duration_us(&path).unwrap().abs_diff(60_000_000) < 200_000);
            let white = decode_h264_frame(&path, 55_000_000).unwrap();
            assert!(white.pts_us.abs_diff(55_000_000) <= 100_000, "{name}");
            assert!(pixel(&white, 32, 24)[0] > 240, "{name} at 55 s");
            let limit = ffmpeg::DecodeLimit {
                max_width: 0,
                max_height: 0,
                max_rate: 0,
                interactive: true,
                yuv: false,
            };
            let black = decode_h264_frame_limited(&path, 45_000_000, limit).unwrap();
            assert!(pixel(&black, 32, 24)[0] < 15, "{name} back at 45 s");
        }
        release_decoders();
    }

    #[test]
    fn solid_frame_is_owned_bgra() {
        let frame = VideoFrame::solid(16, 16, 16, 32, 48, 1_000).unwrap();
        assert_eq!(frame.format, PixelFormat::Bgra8888);
        assert_eq!(frame.data.len(), 16 * 16 * 4);
        assert_eq!(&frame.data[..4], &[16, 32, 48, 255]);
        let json = serde_json::to_value(interop_status(None, Vec::new())).unwrap();
        assert!(json.get("pixels").is_none());
        assert_eq!(json["previewAvailable"], false);
        assert_eq!(json["ffmpegPinned"], false);
        assert_eq!(json["copiesComposite"], 2);
    }
}
