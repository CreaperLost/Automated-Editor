//! Immutable-revision export job. Preview and export share one scene evaluator.
use crate::media::audio::{AudioMixer, CHANNELS, CHUNK_FRAMES, SAMPLE_RATE};
pub mod changes;
pub mod deliveries;
pub mod files;
pub mod graphics_out;
pub mod guide;
pub mod handoff;
pub mod output_check;
pub use deliveries::ExportOwner;

use crate::media::ffmpeg::{DecodeLimit, FfmpegExport};
use crate::media::{
    decode_h264_frame_limited, media_duration_us, EncoderGate, PixelFormat, RateControl,
    VideoFrame, VideoQuality, MAX_FRAME_DIM,
};
use crate::project::reader::{safe_path, SegmentSummary};
use crate::project::revision::EditDocument;
use crate::project::EditLayout;
use crate::render::present::{Placement, WindowPresenter, WindowTarget};
use crate::render::{Compositor, Scene};
use crate::sequence::{Asset, Clip, Role};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use uuid::Uuid;

pub const ALLOWED_FPS: [u32; 6] = [10, 15, 24, 25, 30, 60];
pub const MIN_BITRATE_KBPS: u32 = 1_000;
pub const MAX_BITRATE_KBPS: u32 = 200_000;
/// One AAC frame at 48 kHz plus a small encoder-delay allowance.
pub const AUDIO_DURATION_SLACK_US: u64 = 80_000;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ExportSettings {
    pub video_codec: String,
    pub audio_codec: String,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    #[serde(default)]
    pub destination: Option<String>,
    /// Constant-quality preset; ignored when `bitrate_kbps` is set.
    #[serde(default)]
    pub quality: VideoQuality,
    /// Average video bitrate. `None` uses `quality` instead.
    #[serde(default)]
    pub bitrate_kbps: Option<u32>,
}

impl ExportSettings {
    pub fn rate_control(&self) -> RateControl {
        match self.bitrate_kbps {
            Some(kbps) => RateControl::Bitrate(kbps as u64 * 1_000),
            None => RateControl::Quality(self.quality),
        }
    }
}

impl Default for ExportSettings {
    fn default() -> Self {
        Self {
            video_codec: "h264".into(),
            audio_codec: "aac".into(),
            width: 1920,
            height: 1080,
            fps: 30,
            destination: None,
            quality: VideoQuality::default(),
            bitrate_kbps: None,
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ExportState {
    Idle,
    Queued,
    Running,
    Completed,
    Failed,
    Cancelled,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ExportFailure {
    Collision { message: String },
    Cancelled { message: String },
    InvalidSettings { message: String },
    SourcePath { message: String },
    EncoderBusy { message: String },
    Native { message: String },
    Io { message: String },
}

impl ExportFailure {
    pub fn message(&self) -> &str {
        match self {
            Self::Collision { message }
            | Self::Cancelled { message }
            | Self::InvalidSettings { message }
            | Self::SourcePath { message }
            | Self::EncoderBusy { message }
            | Self::Native { message }
            | Self::Io { message } => message,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ExportStatus {
    pub job_id: String,
    pub state: ExportState,
    pub captured_revision: u64,
    pub video_codec: String,
    pub audio_codec: String,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub progress_numerator: u32,
    pub progress_denominator: u32,
    pub output_path: Option<String>,
    pub failure: Option<ExportFailure>,
    pub diagnostics: Vec<String>,
    /// What it is doing before the frames (rendering a graphic), with how far along that is.
    #[serde(default)]
    pub stage: Option<String>,
    #[serde(default)]
    pub stage_fraction: Option<f64>,
    /// Its log, as it happens: the export page streams it.
    #[serde(default)]
    pub log: Vec<ExportLogLine>,
    /// What the check of the finished file found (`output_check`).
    #[serde(default)]
    pub findings: Vec<output_check::Found>,
}

/// One line of an export's log.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ExportLogLine {
    /// Seconds since the export started.
    pub secs: f64,
    pub level: ExportLogLevel,
    pub text: String,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum ExportLogLevel {
    Info,
    Warn,
    Error,
}

/// What an export says as it goes, besides its frames.
pub enum ExportNote {
    /// The step before the frames, and how far along it is (none: unknown).
    Stage(String, Option<f64>),
    Line(ExportLogLevel, String),
}

/// An export's log keeps its last lines only.
const MAX_LOG_LINES: usize = 400;

impl ExportStatus {
    pub fn idle() -> Self {
        Self {
            job_id: String::new(),
            state: ExportState::Idle,
            captured_revision: 0,
            video_codec: "h264".into(),
            audio_codec: "aac".into(),
            width: 1920,
            height: 1080,
            fps: 30,
            progress_numerator: 0,
            progress_denominator: 0,
            output_path: None,
            failure: None,
            diagnostics: Vec::new(),
            stage: None,
            stage_fraction: None,
            log: Vec::new(),
            findings: Vec::new(),
        }
    }

    /// Adds a line to the log, `started` being when the export began.
    pub(crate) fn log(&mut self, started: std::time::Instant, level: ExportLogLevel, text: String) {
        if self.log.len() >= MAX_LOG_LINES {
            self.log.remove(0);
        }
        self.log.push(ExportLogLine {
            secs: (started.elapsed().as_secs_f64() * 10.0).round() / 10.0,
            level,
            text,
        });
    }
}

#[derive(Clone)]
pub struct CapturedExport {
    pub job_id: String,
    pub root: PathBuf,
    pub document: EditDocument,
    pub dest: PathBuf,
    pub temp: PathBuf,
    pub settings: ExportSettings,
    pub lease: Arc<File>,
    /// What else it draws, as it was when Export was clicked (GAP-018): the transcripts its
    /// captions read, and a digest of its graphics' sources, checked again before rendering.
    pub inputs: ExportInputs,
}

/// The inputs of an export besides the edit document, captured with it.
#[derive(Clone, Debug, Default)]
pub struct ExportInputs {
    /// By sound key: the transcripts captions read.
    pub transcripts: std::collections::BTreeMap<String, crate::transcript::Transcript>,
    /// [`crate::graphics::render::sources_digest`] when captured.
    pub graphics: String,
}

impl ExportInputs {
    /// `document`'s inputs in the project at `root`, as they are now.
    pub fn capture(root: &Path, document: &EditDocument) -> Self {
        let keys: Vec<String> = match &document.captions.track_id {
            Some(id) => vec![id.clone()],
            None => caption_candidates(document),
        };
        let transcripts = keys
            .into_iter()
            .filter_map(|key| {
                let transcript = crate::transcript::store::load_transcript(root, &key)
                    .ok()
                    .flatten()?;
                Some((key, transcript))
            })
            .collect();
        Self {
            transcripts,
            graphics: crate::graphics::render::sources_digest(root, document),
        }
    }

    /// A digest of the transcripts, for telling whether the words drawn changed.
    pub fn words_digest(&self) -> String {
        use sha2::{Digest, Sha256};
        let text = serde_json::to_string(&self.transcripts).unwrap_or_default();
        format!("{:x}", Sha256::digest(text.as_bytes()))[..16].to_string()
    }
}

type Zooms = std::sync::Arc<Vec<crate::zoom::ZoomSuggestion>>;
/// Planned views by (recording, view width and height in hundredths).
type ViewPaths =
    std::collections::HashMap<(String, u32, u32), Option<std::sync::Arc<crate::reframe::ViewPath>>>;
/// A zoom this far in (1 + this) has the view wholly where it points.
const ZOOM_TAKES_OVER: f32 = 0.15;
/// The zoom (scale over 1) by which a tilted screen is flat again (FX-6).
const TILT_FLAT_AT: f32 = 0.5;

/// A cut that skips at most this much of what is playing reads on through it on the open
/// decoder (a few frames); a longer one gets a decoder of its own, started ahead.
const READ_ON_US: u64 = 200_000;

pub struct SceneEvaluator {
    root: PathBuf,
    document: EditDocument,
    compositor: Option<Compositor>,
    width: u32,
    height: u32,
    decode_limit: DecodeLimit,
    /// Frames come out as NV12 (for an encoder) rather than BGRA, when the GPU composites.
    nv12_output: bool,
    /// The document is fixed, so the wallpaper or gradient is built once rather than per frame.
    wallpaper: std::cell::OnceCell<Option<VideoFrame>>,
    /// The timeline's layouts as they play, worked out once.
    layouts: std::cell::OnceCell<crate::layouts::Resolved>,
    /// The stretches of each camera (asset, stream) whose person the edit cuts out (MAT-1).
    matte_needs: std::cell::RefCell<std::collections::HashMap<(String, String), Vec<(u64, u64)>>>,
    /// How each camera clip is framed (by clip id), once its face is known.
    camera_framing: std::cell::RefCell<
        std::collections::HashMap<String, (Option<crate::face::FocusPoint>, (f32, f32))>,
    >,
    /// How much closer each camera clip plays with push-ins on (FX-3), by clip id.
    push_ins: std::cell::OnceCell<std::collections::HashMap<String, f32>>,
    /// The camera's colour grade as one table (FX-5), read once.
    camera_grade: std::cell::OnceCell<Option<std::sync::Arc<crate::render::grade::Lut>>>,
    /// The camera's in black and white, for a fail (`fail_face`).
    grey_grade: std::cell::OnceCell<Option<std::sync::Arc<crate::render::grade::Lut>>>,
    /// And the screen's.
    screen_grade: std::cell::OnceCell<Option<std::sync::Arc<crate::render::grade::Lut>>>,
    /// The tables of clips with their own colour (GRD-1), by clip id and whether in grey.
    clip_grades: std::cell::RefCell<
        std::collections::HashMap<
            (String, bool),
            Option<std::sync::Arc<crate::render::grade::Lut>>,
        >,
    >,
    /// Where the camera fills the frame, for the graphics that ease in over it.
    full_camera: std::cell::OnceCell<Vec<(u64, u64)>>,
    /// Whether graphics are kept off the face (GFX-12), and where each graphic clip goes for
    /// it, by clip id and the render looked at.
    clear_face: std::cell::OnceCell<bool>,
    /// The window each graphic leaves for the video, by its media and the renders' generation.
    graphic_windows: std::cell::RefCell<
        std::collections::HashMap<(String, u64), Option<crate::graphics::window::Window>>,
    >,
    /// Every frame is the final one, even with a preview's decoders (see [`Self::settled`]).
    settled: bool,
    graphic_moves: std::cell::RefCell<
        std::collections::HashMap<(String, PathBuf), Option<crate::graphics::clear::Moved>>,
    >,
    /// The graphics renders it plays: the draft, or an export's final ones.
    graphics_quality: crate::graphics::render::Quality,
    /// The preview's own: a graphic playing as a page over it is left out (GFX-13).
    live_graphics: bool,
    /// An export's own copies of the renders it prepared, played in place of the cache's.
    pinned_graphics: std::collections::HashMap<crate::graphics::render::Spec, PathBuf>,
    /// How screen clips not on the project's framing are framed: a file's (no crop, full
    /// size), and each video track's own look by track id.
    screen_styles: std::cell::OnceCell<(EditLayout, std::collections::HashMap<String, EditLayout>)>,
    /// Caption cues from the captioned sound's transcript; empty when captions are off.
    caption_cues: std::cell::OnceCell<Vec<crate::captions::CaptionCue>>,
    /// Captured transcripts for captions; `None` reads the project's files.
    transcripts: Option<std::collections::BTreeMap<String, crate::transcript::Transcript>>,
    /// The captions' typeface and accent, from the style and the look.
    caption_look: std::cell::OnceCell<crate::captions::CaptionLook>,
    /// Where captions give way to graphics.
    caption_free: std::cell::OnceCell<Vec<(u64, u64)>>,
    /// The last cue drawn and its colored frame for its words' state.
    caption_cache: std::cell::RefCell<CaptionCache>,
    /// Recorded pointers by recording, looked up once per evaluator.
    cursors: std::cell::RefCell<Cursors>,
    /// Clip edges whose decoders have been started ahead (see [`SceneEvaluator::prefetch`]),
    /// and where that last looked from.
    prefetched: std::cell::RefCell<(u64, std::collections::BTreeSet<u64>)>,
    /// Zooms by recording, with the camera paths that follow the mouse, worked out once.
    zooms: std::cell::RefCell<std::collections::HashMap<String, Zooms>>,
    /// Where a narrow view of each recording looks (DLV-5), by recording and view size in
    /// hundredths, planned once.
    view_paths: std::cell::RefCell<ViewPaths>,
    /// What plays each stream, by asset and stream, looked up once: a lookup checks the
    /// recording's files on disk, too slow to repeat for every layer of every frame.
    sources: std::cell::RefCell<Sources>,
    /// Pointer pictures by file, decoded once.
    cursor_images: std::cell::RefCell<CursorImages>,
    /// Each graphic clip's render spec, with the graphics generation it was made at: building
    /// one reads and parses the graphic's source and its style, too slow for every frame
    /// (GAP-021). A change to a graphic or a style bumps the generation.
    graphic_specs: std::cell::RefCell<
        std::collections::HashMap<String, (u64, std::sync::Arc<crate::graphics::render::Spec>)>,
    >,
    /// What stands in for a graphic still rendering, by its name and size.
    graphic_placeholders:
        std::cell::RefCell<std::collections::HashMap<(String, u32, u32), VideoFrame>>,
    /// The last shortcut badge drawn, by recording and shortcut.
    shortcut_badge: std::cell::RefCell<Option<((String, usize), Option<VideoFrame>)>>,
    /// The crop to the active window by recording, worked out once (`None`: no crop).
    window_crops: std::cell::RefCell<
        std::collections::HashMap<String, Option<std::sync::Arc<crate::window_crop::CropPlan>>>,
    >,
    /// When the webcam bubble hides because the work is under it, on the timeline.
    bubble_hidden: std::cell::OnceCell<Vec<(u64, u64)>>,
    /// Pop words (HYP-4) on the edited timeline, and each one drawn once, by index.
    pop_words: std::cell::OnceCell<Vec<(u64, usize)>>,
    pop_frames: std::cell::RefCell<std::collections::HashMap<usize, Option<VideoFrame>>>,
}

type Cursors =
    std::collections::HashMap<String, Option<std::sync::Arc<crate::cursor::CursorTrack>>>;
type Sources = std::collections::HashMap<
    String,
    std::collections::HashMap<String, std::sync::Arc<crate::sequence::sources::StreamSource>>,
>;
type CursorImages = std::collections::HashMap<PathBuf, Option<VideoFrame>>;

/// What an evaluator looked up about the project's media alone (its folder and assets), not
/// its edit: still right for a rebuild after an edit or for another short of the same media.
struct MediaLookups {
    root: PathBuf,
    assets: Vec<Asset>,
    sources: Sources,
    cursors: Cursors,
    cursor_images: CursorImages,
}

impl MediaLookups {
    fn fits(&self, root: &Path, document: &EditDocument) -> bool {
        self.root == root && self.assets == document.assets
    }
}

#[derive(Default)]
struct CaptionCache {
    raster: Option<(usize, Option<crate::captions::CueRaster>)>,
    frame: Option<(CaptionKey, VideoFrame)>,
}

/// What a caption's picture was drawn for: its cue, its words' states and a verdict's colour.
type CaptionKey = (usize, Vec<crate::captions::WordState>, Option<[u8; 3]>);

/// State worth keeping when the playback worker rebuilds its evaluator after a seek or an
/// edit: the GPU device (slow to create), the background if the layout kept it, and the
/// media lookups if the media did not change.
pub struct EvaluatorReuse {
    compositor: Compositor,
    background: Option<(String, Option<VideoFrame>)>,
    media: MediaLookups,
}

/// Starts decoders for other documents (other shorts of the project) as an evaluator would
/// decode them, from any thread (see [`SceneEvaluator::decoder_warmer`]).
pub struct DecoderWarmer {
    root: PathBuf,
    width: u32,
    height: u32,
    decode_limit: DecodeLimit,
    yuv: bool,
    assets: Vec<Asset>,
    sources: Sources,
}

impl DecoderWarmer {
    /// Starts decoders for the first frame of `document`, so changing to it shows that frame
    /// without waiting for FFmpeg to start. False when one was turned away (too many starting).
    pub fn prefetch_start_of(&self, document: EditDocument) -> bool {
        let other = SceneEvaluator::with_parts(
            self.root.clone(),
            document,
            None,
            self.width,
            self.height,
            std::cell::OnceCell::new(),
        )
        .with_decode_limit(self.decode_limit);
        if other.document.assets == self.assets {
            *other.sources.borrow_mut() = self.sources.clone();
        }
        other.prefetch_shown(0, &[], self.yuv)
    }
}

/// The background a document draws (as its style dressed it).
fn background_layout(document: &EditDocument) -> crate::project::layout::EditLayout {
    document.layout.clone()
}

fn background_key(
    root: &Path,
    layout: &crate::project::layout::EditLayout,
    w: u32,
    h: u32,
) -> String {
    format!(
        "{}|{}|{:?}|{}|{}|{}|{w}x{h}",
        root.display(),
        layout.background_type,
        layout.wallpaper_asset,
        layout.background_preset,
        layout.color_start,
        layout.color_end
    )
}

/// The size of a recording's camera picture, from its manifest (16:9 when it says nothing).
fn camera_size(folder: &Path) -> (u32, u32) {
    let size = std::fs::read(folder.join("manifest.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
        .and_then(|manifest| {
            let track = manifest["tracks"]
                .as_array()?
                .iter()
                .find(|t| t["id"] == "webcam" || t["trackType"] == "webcam")?
                .clone();
            Some((
                track["width"].as_u64()? as u32,
                track["height"].as_u64()? as u32,
            ))
        });
    size.filter(|(w, h)| *w > 0 && *h > 0)
        .unwrap_or((1280, 720))
}

/// A picture to decode, with nothing borrowed, so screen and camera decode side by side.
enum PictureJob {
    Segment(SegmentSummary, u64),
    Video(PathBuf, u64),
    Ready(VideoFrame),
}

impl PictureJob {
    /// `yuv`: recording video comes as NV12, for a GPU compositor to convert (imported files
    /// stay BGRA: they may carry transparency).
    fn run(self, root: &Path, limit: DecodeLimit, yuv: bool) -> Result<VideoFrame, String> {
        match self {
            PictureJob::Segment(segment, time) => {
                decode_layer(root, &segment, time, DecodeLimit { yuv, ..limit })
            }
            PictureJob::Video(path, time) => {
                crate::media::ffmpeg::decode_bgra_limited(&path, time, limit)
            }
            PictureJob::Ready(frame) => Ok(frame),
        }
    }
}

/// Why [`SceneEvaluator::present_at`] drew nothing.
#[derive(Debug)]
pub enum PresentError {
    /// The frame could not be made (a source that will not decode, say).
    Scene(String),
    /// The window could not show it: the preview has to go back to the webview.
    Window(String),
}

/// The video clips showing at one moment: the screen, the camera and the overlays.
#[derive(Default)]
struct Shown<'a> {
    /// The topmost screen clip, with the index of its video track.
    screen: Option<(usize, &'a Clip)>,
    /// The topmost camera clip.
    webcam: Option<&'a Clip>,
    /// Overlay clips, bottom track first, with their track index and fit.
    overlays: Vec<(usize, &'a Clip)>,
    /// Graphics, bottom track first: drawn over everything else.
    graphics: Vec<&'a Clip>,
}

impl<'a> Shown<'a> {
    /// The clips whose pictures show: the screen, the camera (when the bubble is on) and the
    /// overlays.
    fn pictures(self, webcam: bool) -> Vec<&'a Clip> {
        self.screen
            .map(|(_, clip)| clip)
            .into_iter()
            .chain(self.webcam.filter(|_| webcam))
            .chain(self.overlays.into_iter().map(|(_, clip)| clip))
            .collect()
    }
}

impl SceneEvaluator {
    /// Whether a graphic still rendering was drawn as its placeholder in a scene so far.
    pub fn drew_placeholder(&self) -> bool {
        !self.graphic_placeholders.borrow().is_empty()
    }

    pub fn new(
        root: PathBuf,
        document: EditDocument,
        width: u32,
        height: u32,
    ) -> Result<Self, String> {
        Self::new_reusing(root, document, width, height, None)
    }

    pub fn new_reusing(
        root: PathBuf,
        document: EditDocument,
        width: u32,
        height: u32,
        reuse: Option<EvaluatorReuse>,
    ) -> Result<Self, String> {
        // Drawn in its style: the frame's and the captions' look.
        let mut document = document;
        crate::style::dress(&mut document);
        let key = background_key(&root, &background_layout(&document), width, height);
        let wallpaper = std::cell::OnceCell::new();
        let mut media = None;
        let compositor = match reuse {
            Some(reuse) => {
                if let Some((_, frame)) = reuse.background.filter(|(k, _)| *k == key) {
                    let _ = wallpaper.set(frame);
                }
                media = Some(reuse.media).filter(|media| media.fits(&root, &document));
                reuse.compositor
            }
            None => Compositor::new()?,
        };
        let evaluator =
            Self::with_parts(root, document, Some(compositor), width, height, wallpaper);
        if let Some(media) = media {
            evaluator.take_lookups(media);
        }
        Ok(evaluator)
    }

    /// What this evaluator has looked up about the project's media so far.
    fn lookups(&self) -> MediaLookups {
        MediaLookups {
            root: self.root.clone(),
            assets: self.document.assets.clone(),
            sources: self.sources.borrow().clone(),
            cursors: self.cursors.borrow().clone(),
            cursor_images: self.cursor_images.borrow().clone(),
        }
    }

    fn take_lookups(&self, media: MediaLookups) {
        *self.sources.borrow_mut() = media.sources;
        *self.cursors.borrow_mut() = media.cursors;
        *self.cursor_images.borrow_mut() = media.cursor_images;
    }

    fn with_parts(
        root: PathBuf,
        document: EditDocument,
        compositor: Option<Compositor>,
        width: u32,
        height: u32,
        wallpaper: std::cell::OnceCell<Option<VideoFrame>>,
    ) -> Self {
        Self {
            root,
            document,
            compositor,
            width,
            height,
            decode_limit: DecodeLimit::NONE,
            nv12_output: false,
            wallpaper,
            layouts: std::cell::OnceCell::new(),
            matte_needs: Default::default(),
            camera_framing: Default::default(),
            push_ins: std::cell::OnceCell::new(),
            camera_grade: std::cell::OnceCell::new(),
            grey_grade: std::cell::OnceCell::new(),
            clip_grades: Default::default(),
            graphic_windows: std::cell::RefCell::new(std::collections::HashMap::new()),
            screen_grade: std::cell::OnceCell::new(),
            full_camera: std::cell::OnceCell::new(),
            clear_face: std::cell::OnceCell::new(),
            settled: false,
            graphic_moves: Default::default(),
            graphics_quality: Default::default(),
            live_graphics: false,
            pinned_graphics: Default::default(),
            screen_styles: std::cell::OnceCell::new(),
            caption_cues: std::cell::OnceCell::new(),
            transcripts: None,
            caption_look: std::cell::OnceCell::new(),
            caption_free: std::cell::OnceCell::new(),
            caption_cache: std::cell::RefCell::new(CaptionCache::default()),
            cursors: Default::default(),
            prefetched: Default::default(),
            zooms: Default::default(),
            view_paths: Default::default(),
            sources: Default::default(),
            cursor_images: Default::default(),
            graphic_specs: Default::default(),
            graphic_placeholders: Default::default(),
            shortcut_badge: Default::default(),
            window_crops: Default::default(),
            bubble_hidden: std::cell::OnceCell::new(),
            pop_words: std::cell::OnceCell::new(),
            pop_frames: Default::default(),
        }
    }

    /// Gives up the parts a replacement evaluator can reuse.
    pub fn into_reuse(self) -> Option<EvaluatorReuse> {
        let key = background_key(
            &self.root,
            &background_layout(&self.document),
            self.width,
            self.height,
        );
        let media = self.lookups();
        let background = self.wallpaper.into_inner().map(|frame| (key, frame));
        self.compositor.map(|compositor| EvaluatorReuse {
            compositor,
            background,
            media,
        })
    }

    /// Plays `document`'s layout sections from now on (LAY-1): only what was worked out from
    /// them is dropped; decoders, media lookups, captions and the background stay.
    pub fn swap_layouts(&mut self, document: &EditDocument) {
        self.document.layouts = document.layouts.clone();
        self.document.revision = document.revision;
        self.layouts = std::cell::OnceCell::new();
        self.full_camera = std::cell::OnceCell::new();
        self.graphic_moves.borrow_mut().clear();
        self.bubble_hidden = std::cell::OnceCell::new();
        self.camera_framing.borrow_mut().clear();
        self.push_ins = std::cell::OnceCell::new();
        *self.prefetched.borrow_mut() = Default::default();
    }

    /// Whether recording video is decoded as NV12: a third of BGRA's bytes through the decoder
    /// pipe (its slowest part), converted by the GPU compositor. Without one, BGRA.
    fn yuv(&self) -> bool {
        self.compositor.is_some()
    }

    /// Waits for what playback fills in as it goes, so each frame is as the export draws it.
    pub fn settled(mut self) -> Self {
        self.settled = true;
        self
    }

    /// Decodes sources no larger or faster than `limit`, for preview.
    pub fn with_decode_limit(mut self, limit: DecodeLimit) -> Self {
        self.decode_limit = limit;
        self
    }

    /// Plays graphics from the renders `quality` names (an export's final ones).
    /// Captions read these transcripts (captured with an export) instead of the live files.
    pub fn with_transcripts(
        mut self,
        transcripts: std::collections::BTreeMap<String, crate::transcript::Transcript>,
    ) -> Self {
        self.transcripts = Some(transcripts);
        self
    }

    /// Leaves out a graphic whose page plays over the preview (GFX-13).
    pub fn with_live_graphics(mut self) -> Self {
        self.live_graphics = true;
        self
    }

    pub fn with_graphics_quality(mut self, quality: crate::graphics::render::Quality) -> Self {
        self.graphics_quality = quality;
        self
    }

    /// Plays each graphic from the render pinned for it (see [`crate::graphics::render::pin`]).
    pub fn with_pinned_graphics(
        mut self,
        renders: std::collections::HashMap<crate::graphics::render::Spec, PathBuf>,
    ) -> Self {
        self.pinned_graphics = renders;
        self
    }

    /// With `nv12` and a GPU compositor, frames come out as limited-range BT.709 NV12, as an
    /// H.264 encoder takes them (see [`SceneEvaluator::output_format`]).
    pub fn with_nv12_output(mut self, nv12: bool) -> Self {
        self.nv12_output = nv12;
        self
    }

    /// The format of the frames [`SceneEvaluator::preview_at`] makes.
    pub fn output_format(&self) -> PixelFormat {
        if self.nv12_output && self.compositor.is_some() {
            PixelFormat::Nv12
        } else {
            PixelFormat::Bgra8888
        }
    }

    pub fn preview_at(&mut self, edited_us: u64) -> Result<VideoFrame, String> {
        let scene = self.composed_scene(edited_us)?;
        draw(
            self.compositor.as_ref(),
            self.nv12_output,
            &scene,
            edited_us,
        )
    }

    /// What draws this evaluator's scenes on another thread, while the next one is decoded.
    fn painter(&self) -> Result<Painter, String> {
        Ok(Painter {
            compositor: match &self.compositor {
                // On the same device: only its textures are its own.
                Some(_) => Some(Compositor::new()?),
                None => None,
            },
            nv12: self.nv12_output,
        })
    }

    /// Like [`SceneEvaluator::preview_at`], but draws the frame straight into the window of
    /// `presenter` (made here on first use, and again if the compositor changed). Returns false
    /// when the window had nothing to draw into.
    pub fn present_at(
        &mut self,
        edited_us: u64,
        presenter: &mut Option<WindowPresenter>,
        window: &WindowTarget,
        placement: &Placement,
    ) -> Result<bool, PresentError> {
        let scene = self
            .composed_scene(edited_us)
            .map_err(PresentError::Scene)?;
        let started = std::time::Instant::now();
        let presenter = self
            .presenter_for(presenter, window)
            .map_err(PresentError::Window)?;
        let compositor = self.compositor.as_ref().ok_or(PresentError::Window(
            "The window preview needs the GPU compositor".into(),
        ))?;
        let presented = compositor
            .composite_present(&scene, presenter, placement)
            .map_err(PresentError::Window)?;
        crate::media::profile("composite and present", started);
        Ok(presented)
    }

    /// Draws the last frame into the window again, for a preview that moved. Returns false
    /// when there is no frame yet.
    pub fn present_again(
        &mut self,
        presenter: &mut Option<WindowPresenter>,
        window: &WindowTarget,
        placement: &Placement,
    ) -> Result<bool, String> {
        let presenter = self.presenter_for(presenter, window)?;
        let compositor = self.compositor.as_ref().ok_or("No GPU compositor")?;
        compositor.present_last(presenter, placement)
    }

    fn presenter_for<'p>(
        &self,
        presenter: &'p mut Option<WindowPresenter>,
        window: &WindowTarget,
    ) -> Result<&'p mut WindowPresenter, String> {
        let compositor = self
            .compositor
            .as_ref()
            .ok_or("The window preview needs the GPU compositor")?;
        if !presenter.as_ref().is_some_and(|p| compositor.owns(p)) {
            *presenter = None;
            *presenter = Some(compositor.window_presenter(window.clone())?);
        }
        Ok(presenter.as_mut().unwrap())
    }

    /// The scene at `edited_us`, with the static background marked for the GPU to keep.
    fn composed_scene(&mut self, edited_us: u64) -> Result<Scene, String> {
        let started = std::time::Instant::now();
        let mut scene = self.scene_at(edited_us)?;
        crate::media::profile("scene (decode)", started);
        // The background is the same picture on every frame: let the GPU keep it.
        if self.wallpaper.get().is_some_and(Option::is_some) {
            if let Some(layer) = scene
                .layers
                .iter_mut()
                .find(|layer| layer.role == crate::render::LayerRole::Background)
            {
                use std::hash::{Hash, Hasher};
                let mut hasher = std::collections::hash_map::DefaultHasher::new();
                background_key(
                    &self.root,
                    &background_layout(&self.document),
                    self.width,
                    self.height,
                )
                .hash(&mut hasher);
                layer.cache_key = Some(hasher.finish());
            }
        }
        Ok(scene)
    }

    /// What the video tracks show at `edited_us`, by role.
    fn shown(&self, edited_us: u64) -> Shown<'_> {
        let document = &self.document;
        let mut shown = Shown::default();
        for (index, track) in document.sequence.video_tracks().enumerate() {
            if track.hidden {
                continue;
            }
            let Some(clip) = track.clip_at(edited_us) else {
                continue;
            };
            if document.asset(&clip.asset).is_some_and(|a| a.is_graphic()) {
                shown.graphics.push(clip);
                continue;
            }
            match crate::sequence::clip_role(&document.assets, track, clip) {
                // A higher track's screen or camera takes over from a lower one's.
                Some(Role::Screen) => shown.screen = Some((index, clip)),
                Some(Role::Webcam) => shown.webcam = Some(clip),
                Some(_) => shown.overlays.push((index, clip)),
                None => {}
            }
        }
        shown
    }

    /// An evaluator for where things sit on the project's canvas, never for drawing: no GPU,
    /// nothing decoded.
    pub fn for_places(root: PathBuf, document: EditDocument) -> Result<Self, String> {
        let mut document = document;
        crate::style::dress(&mut document);
        let (width, height) = document.layout.preview_dimensions()?;
        Ok(Self::with_parts(
            root,
            document,
            None,
            width,
            height,
            std::cell::OnceCell::new(),
        ))
    }

    /// Where the screen recording shows at `edited_us`, worked out with no picture decoded:
    /// its asset, the canvas rectangle it fills, and the part of its picture in that rectangle
    /// (UV of the whole picture). The style's 3D tilt and the middle of a move between a fitted
    /// and a filled screen are left out. `None` when no screen shows.
    pub fn screen_place_at(
        &self,
        edited_us: u64,
    ) -> Option<(String, crate::layouts::arrange::Rect, (f32, f32, f32, f32))> {
        use crate::layouts::arrange::{arrange, blend, Canvas, Sources};
        let shown = self.shown(edited_us);
        let (index, clip) = shown.screen?;
        let layouts = self.layouts();
        if !layouts.shows_screen() {
            return None;
        }
        let asset = self.document.asset(&clip.asset)?;
        let size = match (asset.width, asset.height) {
            (w, h) if w > 0 && h > 0 => (w, h),
            _ => (1920, 1080),
        };
        let camera = shown
            .webcam
            .and_then(|c| self.document.asset(&c.asset))
            .map(|a| camera_size(Path::new(&a.path)));
        let local = clip.local_us(edited_us).unwrap_or(clip.in_us);
        let style = self.screen_style(index, clip);
        let frame = layouts.frame_at(edited_us);
        let canvas = Canvas {
            width: self.width,
            height: self.height,
            unit: crate::render::layout_px_unit(self.width, self.height),
        };
        let sources = Sources {
            screen: Some(size),
            camera,
        };
        let from = arrange(frame.from, style, canvas, sources);
        let to = arrange(frame.to, style, canvas, sources);
        let slot = blend(&from, &to, frame.weight).screen?;
        let framed = self
            .document
            .short_layout
            .as_ref()
            .is_some_and(|l| l.screen_clips.contains_key(&clip.id));
        let (rect, uv) = if slot.fill || framed {
            self.fill_view(&clip.id, &clip.asset, local, size, slot.rect, style)
        } else {
            (slot.rect, self.screen_view(&clip.asset, local, style))
        };
        Some((clip.asset.clone(), rect, uv))
    }

    /// The timeline's layouts as they play.
    fn layouts(&self) -> &crate::layouts::Resolved {
        self.layouts
            .get_or_init(|| crate::layouts::resolve::of_document(&self.document))
    }

    /// How camera clip `clip` is framed: its face, or the hand framing.
    /// The person in camera `clip` at `local` (its media's time), once its mattes are found;
    /// they are started in the background the first time they are asked for.
    fn camera_matte(&self, clip: &Clip, local: u64) -> Option<std::sync::Arc<Vec<u8>>> {
        use crate::face::matte;
        let asset = self.document.asset(&clip.asset)?;
        let found = matte::cached_track(&self.root, &clip.asset, &clip.stream)
            .filter(|t| matte::is_current(t, asset))
            .and_then(|t| t.at(local));
        if found.is_none() {
            let key = (clip.asset.clone(), clip.stream.clone());
            let mut needs = self.matte_needs.borrow_mut();
            let need = needs.entry(key).or_insert_with(|| {
                matte::needed(&self.document, self.layouts(), &clip.asset, &clip.stream)
            });
            matte::ensure(&self.root, asset, &clip.stream, need, false);
        }
        found.map(std::sync::Arc::new)
    }

    fn framing_of(&self, clip: &Clip) -> (Option<crate::face::FocusPoint>, (f32, f32)) {
        if let Some(found) = self.camera_framing.borrow().get(&clip.id) {
            return *found;
        }
        let style = &self.document.layout;
        let found = crate::shorts::camera_framing(&self.root, style, clip);
        // A face not found yet may be found while this plays (its track is made in the
        // background): look again next time.
        if found.0.is_some() || !style.face_framing || style.camera_clips.contains_key(&clip.id) {
            self.camera_framing
                .borrow_mut()
                .insert(clip.id.clone(), found);
        }
        found
    }

    /// The screen's place and the part of it that shows in a slot that fills: cut to the
    /// slot's shape, following the zooms (a short's own zoom and pan on top).
    fn fill_view(
        &self,
        clip_id: &str,
        asset: &str,
        local: u64,
        frame: (u32, u32),
        rect: crate::layouts::arrange::Rect,
        style: &EditLayout,
    ) -> (crate::layouts::arrange::Rect, (f32, f32, f32, f32)) {
        let short = self.document.short_layout.clone().unwrap_or_default();
        let crop = self.screen_crop_at(asset, local, style);
        // Framed by hand (GAM-1): its own centre and zoom, nothing followed.
        if let Some(framing) = short.screen_clips.get(clip_id) {
            let (placed, uv) = crate::shorts::screen_placement(
                frame.0,
                frame.1,
                crop,
                rect.pixels(self.width, self.height),
                framing.zoom,
                framing.center(crop),
                (0.0, 0.0),
            );
            return (crate::layouts::arrange::Rect::of(placed), uv);
        }
        // Where the work is, when a portrait view is narrower than the screen (DLV-5); else the
        // crop's middle: side by side on a landscape canvas cuts both sides equally.
        let base = (short.follow_action && self.width <= self.height)
            .then(|| self.view_path(asset, frame, rect, short.screen_zoom, style))
            .flatten()
            .and_then(|path| path.at(local))
            .unwrap_or((crop.0 + crop.2 / 2.0, crop.1 + crop.3 / 2.0));
        let (center, zoom) = if short.follow_zooms {
            let zooms = self.zooms_for(asset);
            let config = crate::zoom::eval_config_for(&self.document.zooms);
            let camera = crate::zoom::evaluate_at_source(&zooms, local, &config);
            // Into a zoom the view goes from where it was to where the zoom points.
            let k = ((camera.scale as f32 - 1.0) / ZOOM_TAKES_OVER).clamp(0.0, 1.0);
            (
                (
                    base.0 + (camera.center_x as f32 - base.0) * k,
                    base.1 + (camera.center_y as f32 - base.1) * k,
                ),
                short.screen_zoom * camera.scale.max(1.0) as f32,
            )
        } else {
            (base, short.screen_zoom)
        };
        let (placed, uv) = crate::shorts::screen_placement(
            frame.0,
            frame.1,
            crop,
            rect.pixels(self.width, self.height),
            zoom,
            center,
            (short.screen_pan_x, short.screen_pan_y),
        );
        (crate::layouts::arrange::Rect::of(placed), uv)
    }

    /// The planned view of `asset` in `rect` at `zoom` (no project zoom), when that view is
    /// narrower than the screen and the recording has telemetry.
    fn view_path(
        &self,
        asset: &str,
        frame: (u32, u32),
        rect: crate::layouts::arrange::Rect,
        zoom: f32,
        style: &EditLayout,
    ) -> Option<std::sync::Arc<crate::reframe::ViewPath>> {
        let crop = style.screen_crop_uv();
        let (_, uv) = crate::shorts::screen_placement(
            frame.0,
            frame.1,
            crop,
            rect.pixels(self.width, self.height),
            zoom,
            (crop.0 + crop.2 / 2.0, crop.1 + crop.3 / 2.0),
            (0.0, 0.0),
        );
        let key = (
            asset.to_string(),
            (uv.2 * 100.0).round() as u32,
            (uv.3 * 100.0).round() as u32,
        );
        if let Some(found) = self.view_paths.borrow().get(&key) {
            return found.clone();
        }
        let planned = self
            .document
            .asset(asset)
            .filter(|a| a.is_recording())
            .map(|a| crate::telemetry::activity::recording_activity(Path::new(&a.path)))
            .map(|activity| {
                crate::reframe::plan(
                    &activity,
                    (key.1 as f64 / 100.0, key.2 as f64 / 100.0),
                    (crop.0 as f64, crop.1 as f64, crop.2 as f64, crop.3 as f64),
                )
            })
            .filter(|path| !path.keys.is_empty())
            .map(std::sync::Arc::new);
        self.view_paths.borrow_mut().insert(key, planned.clone());
        planned
    }

    /// An evaluator that composes scenes but never draws them (no GPU): for asking where
    /// things are on the canvas.
    pub fn without_gpu(root: PathBuf, document: EditDocument, width: u32, height: u32) -> Self {
        let mut document = document;
        crate::style::dress(&mut document);
        Self::with_parts(
            root,
            document,
            None,
            width,
            height,
            std::cell::OnceCell::new(),
        )
    }

    /// The screen clip's media and its time at `edited_us`, when a screen plays there.
    pub fn screen_clip_at(&self, edited_us: u64) -> Option<(String, u64)> {
        let (_, clip) = self.shown(edited_us).screen?;
        Some((
            clip.asset.clone(),
            clip.local_us(edited_us).unwrap_or(clip.in_us),
        ))
    }

    pub fn scene_at(&self, edited_us: u64) -> Result<Scene, String> {
        use crate::layouts::arrange::{arrange, blend, Canvas, Sources};
        let shown = self.shown(edited_us);
        // A freeze frame on the screen recording holds every picture of its clock (HYP-6).
        let real = |clip: &Clip| clip.local_us(edited_us).unwrap_or(clip.in_us);
        let freeze = shown.screen.and_then(|(_, clip)| {
            crate::effects::freeze_at(&self.document.effects, &clip.asset, real(clip))
                .map(|(held, spot)| (real(clip), held, spot))
        });
        // Every picture (the camera too) goes back as far as the screen is held.
        let at = |clip: &Clip| match &freeze {
            Some((now, held, _)) => real(clip).saturating_sub(now - held).max(clip.in_us),
            None => real(clip),
        };
        let layouts = self.layouts();
        // Screen and camera decode in parallel; each waits on its own FFmpeg process. A picture
        // that some layout shows keeps decoding while hidden, so a layout change never waits
        // for a decoder to start.
        let screen_job = shown
            .screen
            .filter(|_| layouts.shows_screen())
            .map(|(_, clip)| self.picture_job(clip, at(clip)))
            .transpose()?
            .flatten();
        let webcam_job = shown
            .webcam
            .filter(|_| layouts.shows_camera())
            .map(|clip| self.picture_job(clip, at(clip)))
            .transpose()?
            .flatten();
        let (root, limit, yuv) = (&self.root, self.decode_limit, self.yuv());
        let (screen, webcam) = std::thread::scope(|scope| {
            let webcam = webcam_job.map(|job| scope.spawn(move || job.run(root, limit, yuv)));
            let screen = screen_job
                .map(|job| job.run(root, limit, yuv))
                .transpose()?;
            let webcam = match webcam {
                Some(handle) => Some(
                    handle
                        .join()
                        .map_err(|_| "Webcam decode panicked".to_string())??,
                ),
                None => None,
            };
            Ok::<_, String>((screen, webcam))
        })?;
        let style = &self.document.layout;
        let screen_style = shown
            .screen
            .map_or(style, |(index, clip)| self.screen_style(index, clip));
        let unit = crate::render::layout_px_unit(self.width, self.height);
        let screen_clip = shown.screen.map(|(_, clip)| clip);
        let local = screen_clip.map(at);
        // A fail: the face alone, in black and white, pushed in on slowly.
        let alone = crate::layouts::Layout::CameraOnly(Default::default());
        let fail_face = screen_clip.filter(|_| webcam.is_some()).and_then(|clip| {
            crate::effects::fail_face_at(&self.document.effects, &clip.asset, real(clip))
        });
        let frame = match fail_face {
            Some(_) => crate::layouts::resolve::Frame {
                from: &alone,
                to: &alone,
                weight: 1.0,
            },
            None => layouts.frame_at(edited_us),
        };
        let canvas = Canvas {
            width: self.width,
            height: self.height,
            unit,
        };
        // A graphic in a part of a short's split fills that part: without it a take (no screen
        // recording) would turn the split into the camera alone, cropped to the whole frame
        // behind the graphic, rather than framed into its own part.
        let split_graphic = |part: crate::shorts::GraphicSlot| {
            self.document.short_layout.as_ref().is_some_and(|short| {
                shown
                    .graphics
                    .iter()
                    .any(|clip| crate::shorts::graphic_slot(short, &clip.id) == part)
            })
        };
        let filled = |picture: &Option<crate::media::VideoFrame>, part| {
            picture
                .as_ref()
                .map(|f| (f.width, f.height))
                .or_else(|| split_graphic(part).then_some((1920, 1080)))
        };
        let sources = Sources {
            screen: filled(&screen, crate::shorts::GraphicSlot::Screen),
            camera: filled(&webcam, crate::shorts::GraphicSlot::Camera),
        };
        let from = arrange(frame.from, screen_style, canvas, sources);
        let to = arrange(frame.to, screen_style, canvas, sources);
        let parts = blend(&from, &to, frame.weight);
        // Nothing to frame: the canvas is black, with any overlays on it.
        let mut scene = if screen.is_some() || webcam.is_some() {
            Scene::backdrop(
                self.width,
                self.height,
                &background_layout(&self.document),
                self.background()?,
                unit,
            )?
        } else {
            Scene {
                width: self.width,
                height: self.height,
                background: [0.0, 0.0, 0.0, 1.0],
                layers: Vec::new(),
            }
        };
        if let (Some(picture), Some(slot), Some(clip), Some(local)) =
            (screen, parts.screen, screen_clip, local)
        {
            let size = (picture.width, picture.height);
            let framed = self
                .document
                .short_layout
                .as_ref()
                .is_some_and(|l| l.screen_clips.contains_key(&clip.id));
            let view = |s: &crate::layouts::arrange::ScreenSlot| {
                if s.fill || framed {
                    self.fill_view(&clip.id, &clip.asset, local, size, s.rect, screen_style)
                } else {
                    (s.rect, self.screen_view(&clip.asset, local, screen_style))
                }
            };
            // Between a fitted and a filled screen, each end's view blends into the other's.
            let (rect, uv) = match (from.screen, to.screen) {
                (Some(a), Some(b))
                    if a.fill != b.fill && frame.weight > 0.0 && frame.weight < 1.0 =>
                {
                    let ((ra, ua), (rb, ub), t) = (view(&a), view(&b), frame.weight);
                    let l = |x: f32, y: f32| x + (y - x) * t;
                    (
                        ra.lerp(rb, t),
                        (l(ua.0, ub.0), l(ua.1, ub.1), l(ua.2, ub.2), l(ua.3, ub.3)),
                    )
                }
                _ => view(&slot),
            };
            let slot = crate::layouts::arrange::ScreenSlot { rect, ..slot };
            scene.push_screen(picture, &slot, uv, screen_style, unit);
            self.push_cursor(&mut scene, &clip.asset, local)?;
            // Effects on what the recording shows (FX-2): anchored in its picture and clock,
            // so they follow the crop, zoom and layout just drawn.
            for (effect, weight) in
                crate::effects::on_screen_at(&self.document.effects, &clip.asset, local)
            {
                let a = effect.area;
                if effect.kind == crate::effects::EffectKind::Marker {
                    // It sweeps in whole and only its end fades.
                    let late = local + crate::effects::EASE_US >= effect.end_us;
                    scene.push_marker(
                        [a.x, a.y, a.w, a.h],
                        effect.arrow_rgb(),
                        effect.amount() * if late { weight } else { 1.0 },
                        crate::effects::marker_sweep(effect, local),
                        unit,
                    )?;
                    continue;
                }
                scene.push_screen_effect(
                    effect.kind,
                    [a.x, a.y, a.w, a.h],
                    effect.amount(),
                    weight,
                    unit,
                )?;
            }
            if let Some((_, _, Some((spot, weight)))) = &freeze {
                let a = spot.area;
                // At 0 the rest stays as bright as it was (FX-7).
                if spot.amount() > 0.0 {
                    scene.push_screen_effect(
                        crate::effects::EffectKind::Spotlight,
                        [a.x, a.y, a.w, a.h],
                        spot.amount(),
                        *weight,
                        unit,
                    )?;
                }
                if spot.arrow() {
                    scene.push_arrow([a.x, a.y, a.w, a.h], spot.arrow_rgb(), *weight, unit)?;
                }
            }
            let grade = self.own_grade(clip, false).unwrap_or_else(|| {
                self.screen_grade
                    .get_or_init(|| {
                        crate::render::grade::project_table(&self.root, &style.screen_grade)
                            .map(std::sync::Arc::new)
                    })
                    .clone()
            });
            if let Some(lut) = grade {
                scene.grade_screen(lut);
            }
            // The style's 3D tilt of a fitted screen (FX-6), flattening as a zoom comes in.
            if !slot.fill {
                let flat = 1.0 - self.zoom_weight(&clip.asset, local);
                scene.tilt_screen(
                    screen_style.screen_turn_deg * flat,
                    screen_style.screen_lean_deg * flat,
                );
            }
        }
        if let (Some(picture), Some(slot)) = (webcam, parts.camera) {
            let (focus, offset) = shown
                .webcam
                .map_or((None, (0.0, 0.0)), |clip| self.framing_of(clip));
            // A push-in at a jump cut plays this stretch closer (FX-3).
            let push = shown.webcam.map_or(1.0, |clip| {
                self.push_ins
                    .get_or_init(|| crate::shorts::push_ins(&self.document))
                    .get(&clip.id)
                    .copied()
                    .unwrap_or(1.0)
            });
            let slot = crate::layouts::arrange::CameraSlot {
                punch_in: slot.punch_in.max(1.0)
                    * push
                    * fail_face.unwrap_or_else(|| layouts.face_scale(edited_us)),
                ..slot
            };
            let uv =
                crate::render::camera_uv((picture.width, picture.height), &slot, focus, offset);
            let tear = crate::render::tear_at(edited_us, style.webcam_border_speed);
            scene.push_camera(picture, &slot, uv, style, unit, tear)?;
            let own = |grey| shown.webcam.and_then(|clip| self.own_grade(clip, grey));
            let grade = if fail_face.is_some() {
                own(true).unwrap_or_else(|| {
                    self.grey_grade
                        .get_or_init(|| {
                            let grade = crate::style::Grade {
                                saturation: -1.0,
                                ..style.webcam_grade.clone()
                            };
                            crate::render::grade::project_table(&self.root, &grade)
                                .map(std::sync::Arc::new)
                        })
                        .clone()
                })
            } else {
                own(false).unwrap_or_else(|| {
                    self.camera_grade
                        .get_or_init(|| {
                            crate::render::grade::project_table(&self.root, &style.webcam_grade)
                                .map(std::sync::Arc::new)
                        })
                        .clone()
                })
            };
            if let Some(lut) = grade {
                scene.grade_camera(lut);
            }
            // The person over a blurred, left-out or plain background (FX-1), or cut out of
            // their room in front of the screen (a presenter, LAY-4).
            // A background flash (a verdict's "yes") takes the backdrop while it shows.
            let flash = screen_clip.and_then(|clip| {
                crate::effects::backdrop_flash_at(&self.document.effects, &clip.asset, real(clip))
            });
            let (backdrop, color, strength) = if let Some((color, strength)) = &flash {
                (
                    crate::style::CameraBackdrop::Color,
                    color.as_str(),
                    *strength,
                )
            } else if slot.cutout > 0.0 {
                (
                    crate::style::CameraBackdrop::Remove,
                    style.webcam_backdrop_color.as_str(),
                    slot.cutout,
                )
            } else {
                (
                    style.webcam_backdrop,
                    style.webcam_backdrop_color.as_str(),
                    1.0,
                )
            };
            if backdrop != crate::style::CameraBackdrop::None {
                if let Some(matte) = shown
                    .webcam
                    .and_then(|clip| self.camera_matte(clip, at(clip)))
                {
                    scene.camera_backdrop(backdrop, color, matte, strength)?;
                }
            }
            // A bubble gets out of the way of work under it.
            let hidden = crate::bubble_hide::hidden_weight(self.bubble_hidden(), edited_us);
            if hidden > 0.0 {
                let bubble = frame.share(|l| matches!(l, crate::layouts::Layout::Bubble(_)));
                scene.fade_webcam(1.0 - hidden * bubble);
            }
        }
        self.push_overlays(&mut scene, &shown, edited_us)?;
        if let (Some(clip), Some(local)) = (screen_clip, local) {
            self.push_shortcut_badge(&mut scene, &clip.asset, local);
        }
        // A short's graphics over the screen go under the captions; graphics go over
        // everything else.
        self.push_graphics(&mut scene, &shown, edited_us, true)?;
        if let Some(clip) = screen_clip {
            self.push_frame_effects(&mut scene, &clip.asset, real(clip))?;
        }
        if let Some((caption, x, y)) = self.caption_at(edited_us) {
            let y = match &self.document.short_layout {
                // Where the short's layout puts them, moving as the layout changes.
                Some(short) => {
                    // A graphic filling one part of the split moves them into the other.
                    let filled = shown
                        .graphics
                        .iter()
                        .map(|clip| crate::shorts::graphic_slot(short, &clip.id))
                        .find(|slot| {
                            matches!(
                                slot,
                                crate::shorts::GraphicSlot::Screen
                                    | crate::shorts::GraphicSlot::Camera
                            )
                        });
                    let spot = |parts| {
                        crate::shorts::caption_y(
                            crate::shorts::caption_spot_beside(short.caption_spot, filled),
                            parts,
                            caption.height,
                            self.height,
                        )
                    };
                    let (a, b) = (spot(&from), spot(&to));
                    (a + (b - a) * frame.weight).round() as u32
                }
                None => y,
            };
            // Over the mouth where this moment's layout is the camera alone (position
            // `layout`), else off the camera wherever the layout puts it (GAM-4), moving with
            // it.
            let captions = &self.document.captions;
            let by_layout = captions.position == "layout";
            let (x, y) = if self.document.short_layout.is_none()
                && (captions.clear_camera || by_layout)
            {
                let at = |parts: &crate::layouts::arrange::Arrangement| {
                    let placed = match parts.camera.filter(|c| c.opacity > 0.05) {
                        Some(c) => {
                            let rect = (c.rect.x, c.rect.y, c.rect.w, c.rect.h);
                            let mouth = by_layout
                                .then(|| {
                                    crate::captions::over_mouth(
                                        caption.height,
                                        (self.width, self.height),
                                        rect,
                                    )
                                })
                                .flatten();
                            match mouth {
                                Some(mouth_y) => (x, mouth_y),
                                None if captions.clear_camera => crate::captions::clear_of_camera(
                                    (x, y),
                                    (caption.width, caption.height),
                                    (self.width, self.height),
                                    rect,
                                ),
                                None => (x, y),
                            }
                        }
                        None => (x, y),
                    };
                    (placed.0 as f32, placed.1 as f32)
                };
                let ((ax, ay), (bx, by), t) = (at(&from), at(&to), frame.weight);
                (
                    (ax + (bx - ax) * t).round() as u32,
                    (ay + (by - ay) * t).round() as u32,
                )
            } else {
                (x, y)
            };
            let shade = self.document.captions.soft_shade
                && [&from, &to].iter().all(|parts| {
                    parts.camera.is_some_and(|c| {
                        c.rect.w >= self.width as f32 * 0.95
                            && c.rect.h >= self.height as f32 * 0.95
                    })
                });
            let ((x, y), shaded) = if shade {
                let size = (caption.width, caption.height);
                let (at, part, weight) = self.key_line((x, y), size, edited_us);
                (at, Some((part, weight)))
            } else {
                ((x, y), None)
            };
            if let Some((part, weight)) = shaded {
                scene.push_soft_shade(part, weight)?;
            } else if self.document.captions.soft_shade {
                let cues = self.caption_cues.get().map_or(&[][..], |c| c.as_slice());
                let weight = crate::captions::cue_at(cues, edited_us)
                    .map_or(1.0, |i| crate::captions::shade_weight(cues, i, edited_us));
                scene.push_word_shade((x, y, caption.width, caption.height), weight)?;
            }
            scene.push_caption(caption, x, y);
        }
        self.push_pop_words(&mut scene, edited_us);
        self.push_graphics(&mut scene, &shown, edited_us, false)?;
        Ok(scene)
    }

    /// Snap zooms and shakes move everything drawn so far, a camera punch the camera on top of
    /// that, a tint builds over it, then a flash covers it (HYP-2):
    /// captions and the graphics over everything stay still and clear.
    fn push_frame_effects(&self, scene: &mut Scene, asset: &str, local: u64) -> Result<(), String> {
        use crate::effects::{
            cam_punch_at, clear_in_at, flash_at, frame_view_at, tint_at, verdict_at, EffectKind,
        };
        let effects = &self.document.effects;
        if !effects.iter().any(|e| e.kind.whole_frame()) {
            return Ok(());
        }
        let (w, h) = (scene.width as f32, scene.height as f32);
        let middle = |l: &crate::render::Layer| {
            [
                l.x as f32 + l.width as f32 / 2.0,
                l.y as f32 + l.height as f32 / 2.0,
            ]
        };
        let face = scene
            .layers
            .iter()
            .find(|l| l.role == crate::render::LayerRole::Webcam && l.opacity > 0.05)
            .map(middle);
        let point = |e: &crate::effects::ScreenEffect| {
            debug_assert_eq!(e.kind, EffectKind::SnapZoom);
            let on_face = e.hype.as_ref().is_some_and(|h| h.face);
            let a = e.area;
            let boxed = scene
                .screen_area([a.x, a.y, a.w, a.h])
                .map(|(_, [x, y, bw, bh], _)| {
                    [x as f32 + bw as f32 / 2.0, y as f32 + bh as f32 / 2.0]
                });
            Some((if on_face { face.or(boxed) } else { boxed }).unwrap_or([w / 2.0, h / 2.0]))
        };
        let view = frame_view_at(effects, asset, local, w, h, point);
        scene.move_frame(view);
        scene.punch_camera(cam_punch_at(effects, asset, local));
        let blurred = clear_in_at(effects, asset, local);
        if blurred > 0.0 {
            let canvas = (0, 0, scene.width, scene.height);
            scene.push_blur_behind(canvas, blurred, (blurred * 2.5).min(1.0))?;
        }
        if let Some((rgb, strength, _)) = verdict_at(effects, asset, local) {
            scene.push_tint(rgb.map(|v| v as f32 / 255.0), strength)?;
        }
        if let Some((rgb, strength)) = tint_at(effects, asset, local) {
            scene.push_tint(rgb, strength)?;
        }
        if let Some((rgb, opacity)) = flash_at(effects, asset, local) {
            scene.push_flash(rgb, opacity)?;
        }
        Ok(())
    }

    /// Overlay clips over the canvas in track order; one below the screen's track goes under
    /// it. A still keeps its texture on the GPU from frame to frame.
    /// The colour table of a clip with its own colour (GRD-1), `grey` in black and white;
    /// `None` when it has none of its own, `Some(None)` when its own is "as filmed".
    fn own_grade(
        &self,
        clip: &crate::sequence::Clip,
        grey: bool,
    ) -> Option<Option<std::sync::Arc<crate::render::grade::Lut>>> {
        let grade = clip.grade.as_ref()?;
        let mut tables = self.clip_grades.borrow_mut();
        let table = tables.entry((clip.id.clone(), grey)).or_insert_with(|| {
            let mut grade = grade.clone();
            if grey {
                grade.saturation = -1.0;
            }
            crate::render::grade::project_table(&self.root, &grade).map(std::sync::Arc::new)
        });
        Some(table.clone())
    }

    fn push_overlays(
        &self,
        scene: &mut Scene,
        shown: &Shown<'_>,
        edited_us: u64,
    ) -> Result<(), String> {
        let screen_track = shown.screen.map(|(index, _)| index);
        for (index, clip) in &shown.overlays {
            let local = clip.local_us(edited_us).unwrap_or(clip.in_us);
            let job = self.picture_job(clip, local)?;
            let still = matches!(job, Some(PictureJob::Ready(_)));
            if let Some(mut frame) = job
                .map(|job| job.run(&self.root, self.decode_limit, self.yuv()))
                .transpose()?
            {
                let key = still.then(|| {
                    use std::hash::{Hash, Hasher};
                    let mut hasher = std::collections::hash_map::DefaultHasher::new();
                    ("still", &clip.asset).hash(&mut hasher);
                    hasher.finish()
                });
                frame.pts_us = edited_us;
                let before = scene.layers.len();
                use crate::sequence::Fit;
                let framing = self
                    .document
                    .short_layout
                    .as_ref()
                    .and_then(|l| l.screen_clips.get(&clip.id))
                    .copied();
                let (w, h) = (self.width, self.height);
                // A half of two stacked clips, or a clip framed by hand (GAM-1).
                let rect = match clip.fit {
                    Fit::Top => Some((0, 0, w, h / 2)),
                    Fit::Bottom => Some((0, h / 2, w, h - h / 2)),
                    Fit::Cover if framing.is_some() => Some((0, 0, w, h)),
                    _ => None,
                };
                match rect {
                    Some(rect) => {
                        let framing = framing.unwrap_or_default();
                        let full = (0.0, 0.0, 1.0, 1.0);
                        let (placed, uv) = crate::shorts::screen_placement(
                            frame.width,
                            frame.height,
                            full,
                            rect,
                            framing.zoom,
                            framing.center(full),
                            (0.0, 0.0),
                        );
                        scene.push_overlay_in(frame, placed, uv, key);
                    }
                    None => scene.push_overlay(frame, clip.fit == Fit::Cover, key),
                }
                if scene.layers.len() > before {
                    if let Some(Some(lut)) = self.own_grade(clip, false) {
                        scene.grade_overlay(lut);
                    }
                }
                if screen_track.is_some_and(|screen| *index < screen) {
                    scene.move_under_main(before);
                }
            }
        }
        Ok(())
    }

    /// Graphics in their slots: each one's render for its slot and length, an older render while
    /// a new one is made, or a placeholder until there is one. `over_screen` picks the pass: the
    /// graphics a short shows over its screen and those behind the person (pushed before the
    /// captions), or the rest (over everything: the whole canvas, or a part of a short's split).
    fn push_graphics(
        &self,
        scene: &mut Scene,
        shown: &Shown<'_>,
        edited_us: u64,
        over_screen: bool,
    ) -> Result<(), String> {
        use crate::shorts::GraphicSlot;
        for clip in &shown.graphics {
            // Behind the person (LAY-5): under the captions, the person drawn again over it.
            let behind_person = shown.webcam.is_some()
                && self.document.effects.iter().any(|e| {
                    e.kind == crate::effects::EffectKind::BehindPerson
                        && e.graphic.as_deref() == Some(clip.id.as_str())
                });
            let rect = match &self.document.short_layout {
                Some(short) => {
                    let slot = crate::shorts::graphic_slot(short, &clip.id);
                    if (slot == GraphicSlot::OverScreen || behind_person) != over_screen {
                        continue;
                    }
                    crate::shorts::graphic_rect(&self.document, &clip.id, self.width, self.height)
                }
                None if over_screen != behind_person => continue,
                None => (0, 0, self.width, self.height),
            };
            let local = clip.local_us(edited_us).unwrap_or(clip.in_us);
            let Some(job) = self.picture_job(clip, local)? else {
                continue;
            };
            let key = match &job {
                PictureJob::Ready(frame) => Some({
                    use std::hash::{Hash, Hasher};
                    let mut hasher = std::collections::hash_map::DefaultHasher::new();
                    (
                        "graphic placeholder",
                        &clip.asset,
                        frame.width,
                        frame.height,
                    )
                        .hash(&mut hasher);
                    hasher.finish()
                }),
                _ => None,
            };
            let window = self.graphic_window(clip, rect);
            let moved = match &job {
                PictureJob::Video(path, _) if !behind_person && window.is_none() => {
                    self.graphic_move(clip, path)
                }
                _ => None,
            };
            let mut frame = match job.run(&self.root, self.decode_limit, false) {
                Ok(frame) => frame,
                // A render that will not decode shows nothing rather than stopping playback.
                Err(_) => continue,
            };
            frame.pts_us = edited_us;
            // The whole picture so far shrinks into the graphic's window (a video page).
            if let Some(window) = window {
                let view = window.view_at(
                    edited_us.saturating_sub(clip.start_us),
                    clip.duration_us,
                    (self.width as f32, self.height as f32),
                );
                scene.move_all(view);
            }
            if let Some((amount, weight)) = crate::effects::behind(
                &self.document.effects,
                crate::effects::EffectKind::BlurBehind,
                &clip.id,
                edited_us.saturating_sub(clip.start_us),
                clip.duration_us,
            ) {
                scene.push_blur_behind(rect, amount, weight)?;
            }
            if let Some(amount) = crate::effects::dim_behind(
                &self.document.effects,
                &clip.id,
                edited_us.saturating_sub(clip.start_us),
                clip.duration_us,
            ) {
                scene.push_dim(rect, amount)?;
            }
            match moved {
                Some(moved) => scene.push_graphic_moved(frame, moved, key),
                None => scene.push_graphic(frame, rect, key),
            }
            if behind_person {
                let matte = shown.webcam.and_then(|camera| {
                    let local = camera.local_us(edited_us).unwrap_or(camera.in_us);
                    self.camera_matte(camera, local)
                });
                scene.person_over(matte);
            }
        }
        Ok(())
    }

    /// The window graphic `clip` leaves for the video, when it has one and fills the frame.
    fn graphic_window(
        &self,
        clip: &Clip,
        rect: (u32, u32, u32, u32),
    ) -> Option<crate::graphics::window::Window> {
        if rect != (0, 0, self.width, self.height) {
            return None;
        }
        let key = (clip.asset.clone(), crate::graphics::render::generation());
        *self
            .graphic_windows
            .borrow_mut()
            .entry(key)
            .or_insert_with(|| {
                let entry =
                    crate::graphics::folder(&self.root, &clip.asset).join(crate::graphics::ENTRY);
                let html = std::fs::read_to_string(entry).ok()?;
                crate::graphics::window::Window::of(&html, self.height > self.width)
            })
    }

    /// Where graphic `clip`, played from `render`, goes so it leaves the face free (GFX-12):
    /// one place for as long as it plays. `None`: where it was made for.
    fn graphic_move(&self, clip: &Clip, render: &Path) -> Option<crate::graphics::clear::Moved> {
        use crate::graphics::clear;
        use crate::shorts::GraphicSlot;
        // On for longer it is part of the picture (a progress bar), not a moment.
        const LONGEST_US: u64 = 30_000_000;
        const LOOK_US: u64 = 400_000;
        let whole = self.document.short_layout.as_ref().is_none_or(|short| {
            matches!(
                crate::shorts::graphic_slot(short, &clip.id),
                GraphicSlot::Full | GraphicSlot::OverFace
            )
        });
        let wanted = *self
            .clear_face
            .get_or_init(|| crate::preset::of(&self.document).clear_face());
        if !wanted || !whole || clip.duration_us > LONGEST_US {
            return None;
        }
        let key = (clip.id.clone(), render.to_path_buf());
        if let Some(found) = self.graphic_moves.borrow().get(&key) {
            return *found;
        }
        let source =
            crate::graphics::read_source(&crate::graphics::folder(&self.root, &clip.asset));
        let movable = clear::movable(source.ok().and_then(|s| s.template).as_deref());
        let moved = if movable {
            // Playback never waits: it moves the graphic once it is measured.
            let wait = self.settled || !self.decode_limit.interactive;
            let drawn = clear::drawn(render, wait)?;
            if drawn.is_hit(clip.duration_us) {
                self.graphic_moves.borrow_mut().insert(key, None);
                return None;
            }
            let looks = (clip.duration_us / LOOK_US).clamp(2, 40);
            let mut around = clear::Around::default();
            for i in 0..looks {
                let at = clip.start_us + (clip.duration_us - 1) * i / (looks - 1);
                self.look_around(at, &mut around);
            }
            clear::place(&drawn, &around)
        } else {
            None
        };
        self.graphic_moves.borrow_mut().insert(key, moved);
        moved
    }

    /// Where a caption of `size` meant for `at` goes on a camera that fills the frame, the part
    /// of the picture to shade behind it, and how strongly at `edited_us`. One place for as long
    /// as the caption shows: clear of the face at its start, middle and end.
    fn key_line(
        &self,
        at: (u32, u32),
        size: (u32, u32),
        edited_us: u64,
    ) -> ((u32, u32), (u32, u32, u32, u32), f32) {
        let canvas = (self.width, self.height);
        let (cw, ch) = (self.width as f32, self.height as f32);
        let mut around = crate::graphics::clear::Around::default();
        let mut weight = 1.0;
        let cues = self.caption_cues.get().map_or(&[][..], |c| c.as_slice());
        if let Some(index) = crate::captions::cue_at(cues, edited_us) {
            let cue = &cues[index];
            weight = crate::captions::shade_weight(cues, index, edited_us);
            for t in [
                cue.start_us,
                (cue.start_us + cue.end_us) / 2,
                cue.end_us.saturating_sub(1),
            ] {
                self.look_around(t, &mut around);
            }
        }
        // The faces it has to clear, as one box.
        let face = around
            .faces
            .iter()
            .map(|f| {
                (
                    f.0 as f32,
                    f.1 as f32,
                    (f.0 + f.2) as f32,
                    (f.1 + f.3) as f32,
                )
            })
            .reduce(|a, b| (a.0.min(b.0), a.1.min(b.1), a.2.max(b.2), a.3.max(b.3)))
            .unwrap_or((0.35, 0.12, 0.65, 0.78));
        let face = (
            face.0 * cw,
            face.1 * ch,
            (face.2 - face.0) * cw,
            (face.3 - face.1) * ch,
        );
        let (at, part) = crate::captions::off_the_face(at, size, canvas, face);
        (at, part, weight)
    }

    /// Adds where the face, the camera and the captions are at `edited_us`.
    fn look_around(&self, edited_us: u64, around: &mut crate::graphics::clear::Around) {
        use crate::layouts::arrange::{arrange, blend, Canvas, Sources};
        let (cw, ch) = (self.width as f64, self.height as f64);
        let shown = self.shown(edited_us);
        let layouts = self.layouts();
        let frame = layouts.frame_at(edited_us);
        let screen_style = shown.screen.map_or(&self.document.layout, |(index, clip)| {
            self.screen_style(index, clip)
        });
        let canvas = Canvas {
            width: self.width,
            height: self.height,
            unit: crate::render::layout_px_unit(self.width, self.height),
        };
        let size = |clip: &Clip| {
            self.document
                .asset(&clip.asset)
                .filter(|a| a.width > 0 && a.height > 0 && !a.is_recording())
                .map_or((1920, 1080), |a| (a.width, a.height))
        };
        let sources = Sources {
            screen: shown.screen.map(|(_, clip)| size(clip)),
            camera: shown.webcam.map(size),
        };
        let to = arrange(frame.to, screen_style, canvas, sources);
        let parts = blend(
            &arrange(frame.from, screen_style, canvas, sources),
            &to,
            frame.weight,
        );
        let add = |areas: &mut Vec<crate::graphics::clear::Area>, area| {
            if !areas.contains(&area) {
                areas.push(area);
            }
        };
        if let Some((caption, x, y)) = self.caption_at(edited_us) {
            let (x, y) = match &self.document.short_layout {
                Some(short) => (
                    x as f64,
                    crate::shorts::caption_y(short.caption_spot, &to, caption.height, self.height)
                        as f64,
                ),
                None => (x as f64, y as f64),
            };
            add(
                &mut around.captions,
                (
                    x / cw,
                    y / ch,
                    caption.width as f64 / cw,
                    caption.height as f64 / ch,
                ),
            );
        }
        let (Some(slot), Some(clip)) = (parts.camera.filter(|c| c.opacity > 0.05), shown.webcam)
        else {
            return;
        };
        let slot = crate::layouts::arrange::CameraSlot {
            punch_in: slot.punch_in.max(1.0) * layouts.face_scale(edited_us),
            ..slot
        };
        let r = slot.rect;
        let (rx, ry, rw, rh) = (r.x as f64, r.y as f64, r.w as f64, r.h as f64);
        let (focus, offset) = self.framing_of(clip);
        let uv = crate::render::camera_uv(size(clip), &slot, focus, offset);
        let local = clip.local_us(edited_us).unwrap_or(clip.in_us);
        let seen = crate::face::cached_track(&self.root, &clip.asset, &clip.stream).and_then(|t| {
            t.samples
                .iter()
                .filter(|s| s.face.is_some())
                .min_by_key(|s| s.t_us.abs_diff(local))?
                .face
        });
        // In the camera's slot, as shares of it; without a face track, where faces mostly are.
        let (fx, fy, fw, fh) = seen.map_or((0.25, 0.12, 0.5, 0.6), |f| {
            let x = (f.x - uv.0) as f64 / uv.2 as f64;
            let w = f.w as f64 / uv.2 as f64;
            (
                if self.document.layout.webcam_mirror {
                    1.0 - x - w
                } else {
                    x
                },
                (f.y - uv.1) as f64 / uv.3 as f64,
                w,
                f.h as f64 / uv.3 as f64,
            )
        });
        let (x0, y0) = ((rx + fx * rw).max(rx), (ry + fy * rh).max(ry));
        let x1 = (rx + (fx + fw) * rw).min(rx + rw);
        let y1 = (ry + (fy + fh) * rh).min(ry + rh);
        if x1 > x0 && y1 > y0 {
            add(
                &mut around.faces,
                (x0 / cw, y0 / ch, (x1 - x0) / cw, (y1 - y0) / ch),
            );
        }
        add(&mut around.cameras, (rx / cw, ry / ch, rw / cw, rh / ch));
    }

    /// The picture job for a graphic clip at `local_us` into it.
    fn graphic_job(&self, clip: &Clip, local_us: u64) -> Option<PictureJob> {
        use crate::graphics::render::{self, Lookup};
        let asset = self.document.asset(&clip.asset)?;
        let full_camera = self
            .full_camera
            .get_or_init(|| crate::graphics::full_camera_ranges(&self.document));
        let generation = render::generation();
        let cached = self
            .graphic_specs
            .borrow()
            .get(&clip.id)
            .filter(|(made_at, _)| *made_at == generation)
            .map(|(_, spec)| spec.clone());
        let spec = cached.unwrap_or_else(|| {
            let spec = std::sync::Arc::new(render::Spec::for_clip(
                &self.root,
                &self.document,
                asset,
                clip,
                (self.width, self.height),
                full_camera,
                self.graphics_quality,
            ));
            self.graphic_specs
                .borrow_mut()
                .insert(clip.id.clone(), (generation, spec.clone()));
            spec
        });
        let spec = &*spec;
        // Never past a render's last frame.
        let last_frame = 1_000_000 / spec.fps as u64;
        if let Some(path) = self.pinned_graphics.get(spec) {
            return Some(PictureJob::Video(
                path.clone(),
                local_us.min(spec.length_us.saturating_sub(last_frame)),
            ));
        }
        let found = render::lookup(spec);
        if self.live_graphics && crate::graphics::live::stands_in(&clip.id, &found) {
            return None;
        }
        match found {
            Lookup::Ready(path) => Some(PictureJob::Video(
                path,
                local_us.min(spec.length_us.saturating_sub(last_frame)),
            )),
            Lookup::Stale(path, length) => Some(PictureJob::Video(
                path,
                local_us.min(length.saturating_sub(last_frame)),
            )),
            Lookup::Pending => {
                let mut placeholders = self.graphic_placeholders.borrow_mut();
                // The slot's shape: the whole canvas, or a part of a short's split.
                let frame = placeholders
                    .entry((asset.name.clone(), spec.width, spec.height))
                    .or_insert_with(|| {
                        crate::graphics::placeholder_frame(
                            spec.width,
                            spec.height,
                            &format!("{} (rendering)", asset.name),
                        )
                    })
                    .clone();
                Some(PictureJob::Ready(frame))
            }
        }
    }

    /// While playing: starts decoders for what the video tracks show at each clip edge in the
    /// next `horizon_us` after `edited_us`, so a cut plays from a decoder that is already
    /// there rather than waiting for one to start and seek.
    pub fn prefetch(&self, edited_us: u64, horizon_us: u64) {
        let end = edited_us.saturating_add(horizon_us);
        let mut edges = std::collections::BTreeSet::new();
        for track in self.document.sequence.video_tracks().filter(|t| !t.hidden) {
            // Clips are in order: skip those that end before now, stop after the horizon.
            let first = track.clips.partition_point(|c| c.end_us() <= edited_us);
            for clip in track.clips[first..]
                .iter()
                .take_while(|c| c.start_us <= end)
            {
                for edge in [clip.start_us, clip.end_us()] {
                    if edge > edited_us && edge <= end {
                        edges.insert(edge);
                    }
                }
            }
        }
        // A long recording is in segment files one after another: where the next one starts
        // inside a clip playing now, a decoder of that file is needed too.
        let webcam = self.layouts().shows_camera();
        for clip in self.shown(edited_us).pictures(webcam) {
            let Some(local) = clip.local_us(edited_us) else {
                continue;
            };
            let Some(source) = self.segments_of(clip) else {
                continue;
            };
            let crate::sequence::sources::StreamSource::Segments(segments) = &*source else {
                continue;
            };
            let reach = local
                .saturating_add(clip.source_offset(horizon_us))
                .min(clip.out_us());
            for segment in segments
                .iter()
                .filter(|s| s.available && s.start_us > local && s.start_us < reach)
            {
                edges.insert(clip.timeline_at(segment.start_us));
            }
        }
        let mut prefetched = self.prefetched.borrow_mut();
        let (from, done) = &mut *prefetched;
        // After a seek the edges ahead are new ones.
        if edited_us < *from || edited_us > from.saturating_add(horizon_us) {
            done.clear();
        }
        *from = edited_us;
        for edge in edges {
            if !done.insert(edge) {
                continue;
            }
            let before: Vec<(&Clip, u64)> = self
                .shown(edge - 1)
                .pictures(webcam)
                .into_iter()
                .filter_map(|clip| Some((clip, clip.local_us(edge - 1)?)))
                .collect();
            // Turned away for now (too many decoders starting): try this edge again later.
            if !self.prefetch_shown(edge, &before, self.yuv()) {
                done.remove(&edge);
            }
        }
    }

    /// Starts decoders for the pictures shown at `edge`, other than those a decoder already
    /// playing (`before`, with where it is) reads on to. False when one was turned away.
    fn prefetch_shown(&self, edge: u64, before: &[(&Clip, u64)], yuv: bool) -> bool {
        let webcam = self.layouts().shows_camera();
        let mut accepted = true;
        for clip in self.shown(edge).pictures(webcam) {
            let local = clip.local_us(edge).unwrap_or(clip.in_us);
            // A short jump on in the file already playing: its decoder reads on to it.
            let reads_on = before.iter().any(|(was, at)| {
                was.asset == clip.asset
                    && was.stream == clip.stream
                    && local >= *at
                    && local - at <= READ_ON_US
                    && self.segment_file(was, *at) == self.segment_file(clip, local)
            });
            if reads_on {
                continue;
            }
            let Some(asset) = self.document.asset(&clip.asset) else {
                continue;
            };
            use crate::sequence::sources::StreamSource;
            let Ok(source) = self.stream_source(asset, &clip.stream) else {
                continue;
            };
            match &*source {
                StreamSource::Segments(segments) => {
                    let Some(segment) = segments
                        .iter()
                        .find(|s| s.available && s.start_us <= local && local < s.end_us)
                    else {
                        continue;
                    };
                    if let Ok(path) = safe_path(&self.root, &segment.relative_path) {
                        accepted &= crate::media::prefetch_video(
                            &path,
                            local - segment.start_us,
                            DecodeLimit {
                                yuv,
                                ..self.decode_limit
                            },
                        );
                    }
                }
                StreamSource::Video(path) => {
                    accepted &= crate::media::prefetch_video(path, local, self.decode_limit)
                }
                _ => {}
            }
        }
        accepted
    }

    /// What another thread needs to start decoders the way this evaluator decodes.
    pub fn decoder_warmer(&self) -> DecoderWarmer {
        DecoderWarmer {
            root: self.root.clone(),
            width: self.width,
            height: self.height,
            decode_limit: self.decode_limit,
            yuv: self.yuv(),
            assets: self.document.assets.clone(),
            sources: self.sources.borrow().clone(),
        }
    }

    /// What plays stream `stream` of `asset`, from this evaluator's cache. A failed lookup (a
    /// recording that is gone) is not kept, so it shows again once it is back.
    fn stream_source(
        &self,
        asset: &crate::sequence::Asset,
        stream: &str,
    ) -> Result<std::sync::Arc<crate::sequence::sources::StreamSource>, String> {
        let cached = self
            .sources
            .borrow()
            .get(asset.id.as_str())
            .and_then(|streams| streams.get(stream))
            .cloned();
        if let Some(source) = cached {
            return Ok(source);
        }
        let source = std::sync::Arc::new(crate::sequence::sources::stream_source(
            &self.root, asset, stream,
        )?);
        self.sources
            .borrow_mut()
            .entry(asset.id.clone())
            .or_default()
            .insert(stream.to_string(), source.clone());
        Ok(source)
    }

    /// The segment files of a clip's stream, when it plays from a recording's segments.
    fn segments_of(
        &self,
        clip: &Clip,
    ) -> Option<std::sync::Arc<crate::sequence::sources::StreamSource>> {
        use crate::sequence::sources::StreamSource;
        let asset = self.document.asset(&clip.asset)?;
        let source = self.stream_source(asset, &clip.stream).ok()?;
        matches!(*source, StreamSource::Segments(_)).then_some(source)
    }

    /// Which segment file plays `local` of a clip's stream (none for other sources).
    fn segment_file(&self, clip: &Clip, local: u64) -> Option<String> {
        use crate::sequence::sources::StreamSource;
        let source = self.segments_of(clip)?;
        let StreamSource::Segments(segments) = &*source else {
            return None;
        };
        segments
            .iter()
            .find(|s| s.available && s.start_us <= local && local < s.end_us)
            .map(|s| s.relative_path.clone())
    }

    /// The wallpaper or gradient, built once per evaluator. A short draws its own choice.
    fn background(&self) -> Result<Option<VideoFrame>, String> {
        Ok(match self.wallpaper.get() {
            Some(cached) => cached.clone(),
            None => {
                let layout = background_layout(&self.document);
                let loaded =
                    crate::render::background_frame(&self.root, &layout, self.width, self.height)?;
                self.wallpaper.get_or_init(|| loaded).clone()
            }
        })
    }

    /// The zooms on a recording's clock, each following the mouse along it (unless fixed or
    /// following is off).
    fn zooms_for(&self, asset: &str) -> Zooms {
        if let Some(zooms) = self.zooms.borrow().get(asset) {
            return zooms.clone();
        }
        let settings = &self.document.zoom_settings;
        let samples = self
            .document
            .asset(asset)
            .filter(|a| a.is_recording() && settings.follow)
            .map(|a| crate::zoom::recording_cursor_samples(Path::new(&a.path)));
        // The glides are timed on what the edit keeps, so a cut never makes a zoom jump.
        let clock = self.document.picture_clock(asset);
        let zooms: Vec<crate::zoom::ZoomSuggestion> = self
            .document
            .zooms
            .iter()
            .filter(|zoom| self.document.clock_asset(zoom.media.as_deref()) == Some(asset))
            .map(|zoom| {
                let mut suggestion = zoom.as_suggestion();
                suggestion.curve = settings.curve;
                suggestion.kept = crate::zoom::kept_stretches(
                    &clock,
                    suggestion.source_start_us,
                    suggestion.source_end_us,
                );
                if let Some(samples) = samples.as_ref().filter(|_| !zoom.fixed) {
                    suggestion.path = crate::zoom::follow_path(
                        samples,
                        &suggestion,
                        settings.follow_ms as u64 * 1_000,
                    );
                }
                suggestion
            })
            .collect();
        let zooms = std::sync::Arc::new(zooms);
        self.zooms
            .borrow_mut()
            .insert(asset.to_string(), zooms.clone());
        zooms
    }

    /// The crop to the active window over recording `asset`, worked out once: `None` when it
    /// is off, or the recording has no window telemetry or never needs a crop.
    fn window_crop(&self, asset: &str) -> Option<std::sync::Arc<crate::window_crop::CropPlan>> {
        if let Some(plan) = self.window_crops.borrow().get(asset) {
            return plan.clone();
        }
        let layout = &self.document.layout;
        let base = layout.screen_crop_uv();
        let plan = self
            .document
            .asset(asset)
            .filter(|a| layout.window_crop && a.is_recording())
            .and_then(|recording| {
                let windows =
                    crate::telemetry::windows::recording_windows(Path::new(&recording.path));
                let windows = windows.as_ref().as_ref()?;
                let off: Vec<(u64, u64)> = layout
                    .window_crop_off
                    .iter()
                    .filter(|r| self.document.clock_asset(r.media.as_deref()) == Some(asset))
                    .map(|r| (r.source_start_us, r.source_end_us))
                    .collect();
                let aspect = match (recording.width, recording.height) {
                    (w, h) if w > 0 && h > 0 => w as f32 / h as f32,
                    _ => 16.0 / 9.0,
                };
                let plan = crate::window_crop::CropPlan::plan(
                    windows,
                    &off,
                    base,
                    aspect,
                    layout.window_crop_padding_pct,
                );
                plan.crops(base).then(|| std::sync::Arc::new(plan))
            });
        self.window_crops
            .borrow_mut()
            .insert(asset.to_string(), plan.clone());
        plan
    }

    /// The style screen clip `clip` (on video track `index`) is framed with: its track's own
    /// look, else the project's. A file other than a recording never takes the recording's
    /// crop or zoom-out.
    fn screen_style(&self, index: usize, clip: &Clip) -> &EditLayout {
        let (imported, tracks) = self.screen_styles.get_or_init(|| {
            let layout = &self.document.layout;
            let tracks = self
                .document
                .sequence
                .video_tracks()
                .filter_map(|t| Some((t.id.clone(), layout.with_screen_look(t.look.as_ref()?))))
                .collect();
            (
                layout.with_screen_look(&crate::sequence::ScreenLook::default()),
                tracks,
            )
        });
        let track = self.document.sequence.video_tracks().nth(index);
        if let Some(style) = track.and_then(|t| tracks.get(&t.id)) {
            return style;
        }
        if self
            .document
            .asset(&clip.asset)
            .is_some_and(|a| a.is_recording())
        {
            &self.document.layout
        } else {
            imported
        }
    }

    /// The part of `asset`'s screen kept at `local` on its clock: `style`'s crop, or the
    /// active window's on the project's own framing.
    fn screen_crop_at(&self, asset: &str, local: u64, style: &EditLayout) -> (f32, f32, f32, f32) {
        if !std::ptr::eq(style, &self.document.layout) {
            return style.screen_crop_uv();
        }
        match self.window_crop(asset) {
            Some(plan) => plan.rect_at(local),
            None => style.screen_crop_uv(),
        }
    }

    /// What of `asset`'s screen shows at `local` (UV of the full picture) framed by `style`:
    /// the crop with any zoom inside it.
    /// How far into a zoom the screen is at `local`, 0 (none) to 1 (zoomed by
    /// [`TILT_FLAT_AT`] or more): a tilted screen is flat by then.
    fn zoom_weight(&self, asset: &str, local: u64) -> f32 {
        let zooms = self.zooms_for(asset);
        if zooms.is_empty() {
            return 0.0;
        }
        let config = crate::zoom::eval_config_for(&self.document.zooms);
        let camera = crate::zoom::evaluate_at_source(&zooms, local, &config);
        ((camera.scale as f32 - 1.0) / TILT_FLAT_AT).clamp(0.0, 1.0)
    }

    fn screen_view(&self, asset: &str, local: u64, style: &EditLayout) -> (f32, f32, f32, f32) {
        let crop = self.screen_crop_at(asset, local, style);
        let zooms = self.zooms_for(asset);
        if zooms.is_empty() {
            return crop;
        }
        let config = crate::zoom::eval_config_for(&self.document.zooms);
        let camera = crate::zoom::evaluate_at_source(&zooms, local, &config);
        crate::window_crop::zoom_inside(style.screen_crop_uv(), crop, camera.uv_rect())
    }

    /// When the webcam bubble hides, worked out once per edit.
    fn bubble_hidden(&self) -> &[(u64, u64)] {
        self.bubble_hidden.get_or_init(|| self.find_bubble_hidden())
    }

    /// Timeline stretches where clicks, drags, scrolls, a resting pointer or the caret land on
    /// the camera bubble showing then, found on the style's own canvas size (not this
    /// evaluator's), so the preview and every export size hide it at the same moments. Only
    /// bubbles over a fitted screen: where the screen fills, its view moves with the zooms, and
    /// a big tall card has the screen beside it.
    fn find_bubble_hidden(&self) -> Vec<(u64, u64)> {
        use crate::bubble_hide::{hide_ranges, hits, on_bubble, probes, ENTER_MARGIN, STAY_MARGIN};
        use crate::layouts::Layout;
        let layout = &self.document.layout;
        if !layout.webcam_auto_hide {
            return Vec::new();
        }
        let Ok((width, height)) = layout.preview_dimensions() else {
            return Vec::new();
        };
        // Each bubble, with where it shows.
        let resolved = self.layouts();
        let mut bubbles: Vec<(crate::layouts::Bubble, Vec<(u64, u64)>)> = Vec::new();
        for shown in
            std::iter::once(&resolved.base).chain(resolved.pieces.iter().map(|p| &p.layout))
        {
            let Layout::Bubble(bubble) = shown else {
                continue;
            };
            if bubble.screen.fills(width, height)
                || crate::layouts::arrange::stands_beside(
                    bubble,
                    crate::layouts::arrange::Canvas::new(width, height),
                )
                || bubbles.iter().any(|(b, _)| b == bubble)
            {
                continue;
            }
            let ranges = resolved.ranges_where(|l| l == shown);
            bubbles.push((bubble.clone(), ranges));
        }
        if bubbles.is_empty() {
            return Vec::new();
        }
        let unit = crate::render::layout_px_unit(width, height);
        let short_side = width.min(height) as f32;
        let (mut enter, mut stay) = (Vec::new(), Vec::new());
        for asset in self.document.assets.iter().filter(|a| a.is_recording()) {
            let clock = self.document.picture_clock(&asset.id);
            if clock.intervals().is_empty() {
                continue;
            }
            let (source_w, source_h) = match (asset.width, asset.height) {
                (w, h) if w > 0 && h > 0 => (w, h),
                _ => (1920, 1080),
            };
            let screen =
                crate::render::screen_layer_rect(width, height, layout, source_w, source_h, unit);
            let (camera_w, camera_h) = camera_size(Path::new(&asset.path));
            let activity = crate::telemetry::activity::recording_activity(Path::new(&asset.path));
            // Only what plays.
            let probes: Vec<_> = probes(&activity)
                .into_iter()
                .filter(|&(a, b, _, _)| !clock.source_range_to_edited(a, b + 1).is_empty())
                .collect();
            if probes.is_empty() {
                continue;
            }
            // Where a point of the source lands on the canvas, if it shows at all.
            let canvas_point = |t: u64, x: f64, y: f64| {
                let (ux, uy, uw, uh) = self.screen_view(&asset.id, t, &self.document.layout);
                let (u, v) = (
                    (x as f32 - ux) / uw.max(1e-6),
                    (y as f32 - uy) / uh.max(1e-6),
                );
                ((0.0..=1.0).contains(&u) && (0.0..=1.0).contains(&v)).then_some((
                    screen.0 as f32 + u * screen.2 as f32,
                    screen.1 as f32 + v * screen.3 as f32,
                ))
            };
            for (bubble, showing) in &bubbles {
                let rect = crate::render::webcam_bubble_rect(
                    width, height, camera_w, camera_h, layout, bubble,
                );
                for (margin, out) in [(ENTER_MARGIN, &mut enter), (STAY_MARGIN, &mut stay)] {
                    let found = hits(&probes, |t, x, y| {
                        canvas_point(t, x, y)
                            .is_some_and(|(px, py)| on_bubble(rect, margin * short_side, px, py))
                    });
                    let edited: Vec<(u64, u64)> = found
                        .into_iter()
                        .flat_map(|(a, b)| clock.source_range_to_edited(a, b + 1))
                        .collect();
                    // Only while this bubble is the one showing.
                    out.extend(crate::ranges::subtract(
                        &edited,
                        &crate::ranges::subtract(&[(0, u64::MAX)], showing),
                    ));
                }
            }
        }
        hide_ranges(&enter, &stay)
    }

    /// A recording's recorded pointer, read once.
    fn cursor_track(&self, asset: &str) -> Option<std::sync::Arc<crate::cursor::CursorTrack>> {
        if let Some(track) = self.cursors.borrow().get(asset) {
            return track.clone();
        }
        // A pointer that cannot be read is simply not drawn.
        let track = self
            .document
            .asset(asset)
            .filter(|a| a.is_recording())
            .and_then(|a| crate::cursor::CursorTrack::load_cached(Path::new(&a.path)));
        self.cursors
            .borrow_mut()
            .insert(asset.to_string(), track.clone());
        track
    }

    /// Draws a recording's pointer at `source_us` on its clock over the screen.
    /// The keyboard shortcut pressed just before `source_us` of a recording, as a badge in a
    /// corner of the screen: bottom right, or top right when the captions or the camera are
    /// down there. Nothing when the recorder did not record the keyboard.
    fn push_shortcut_badge(&self, scene: &mut Scene, asset: &str, source_us: u64) {
        use crate::telemetry::keys::{badge_keys, recording_keys, BADGE_US};
        let layout = &self.document.layout;
        if !layout.shortcut_badges {
            return;
        }
        let Some(screen) = scene
            .layers
            .iter()
            .find(|layer| layer.role == crate::render::LayerRole::Screen)
        else {
            return;
        };
        let (sx, sy, sw, sh) = (screen.x, screen.y, screen.width, screen.height);
        let Some(recording) = self.document.asset(asset).filter(|a| a.is_recording()) else {
            return;
        };
        let keys = recording_keys(Path::new(&recording.path));
        let Some(keys) = keys.as_ref() else {
            return;
        };
        let Some((index, shortcut)) = keys.badge_at(source_us) else {
            return;
        };
        let key = (asset.to_string(), index);
        let frame = {
            let mut cache = self.shortcut_badge.borrow_mut();
            if cache.as_ref().map(|(k, _)| k) != Some(&key) {
                let text = badge_keys(shortcut, keys.platform.as_deref());
                let frame = crate::captions::rasterize_badge(&text, self.width, self.height);
                *cache = Some((key, frame));
            }
            cache.as_ref().and_then(|(_, frame)| frame.clone())
        };
        let Some(mut frame) = frame else {
            return;
        };
        // In quickly, out a little slower.
        let age = source_us - shortcut.t_us;
        let alpha = (age as f32 / 100_000.0)
            .min((BADGE_US - age) as f32 / 250_000.0)
            .clamp(0.0, 1.0);
        if alpha < 1.0 {
            for px in frame.data.chunks_exact_mut(4) {
                px[3] = (px[3] as f32 * alpha).round() as u8;
            }
        }
        let margin = (self.width.min(self.height) as f32 * 0.025).round() as u32;
        let x = (sx + sw).saturating_sub(frame.width + margin).max(sx);
        let captions = &self.document.captions;
        // A camera bubble in the screen's bottom right corner takes the badge's usual place.
        let bubble_there = scene.layers.iter().any(|l| {
            l.role == crate::render::LayerRole::Webcam
                && l.width < self.width / 2
                && l.x + l.width / 2 > sx + sw / 2
                && l.y + l.height / 2 > sy + sh / 2
        });
        let below_taken = (captions.enabled && captions.position == "bottom") || bubble_there;
        let y = if below_taken {
            sy + margin
        } else {
            (sy + sh).saturating_sub(frame.height + margin).max(sy)
        };
        scene.push_caption(frame, x, y);
    }

    fn push_cursor(&self, scene: &mut Scene, asset: &str, source_us: u64) -> Result<(), String> {
        let layout = &self.document.layout;
        if !layout.cursor_visible {
            return Ok(());
        }
        let Some(track) = self.cursor_track(asset) else {
            return Ok(());
        };
        let Some(pose) = track.at(source_us) else {
            return Ok(());
        };
        let path = track.image_path(&pose.shape);
        let frame = {
            let mut images = self.cursor_images.borrow_mut();
            images
                .entry(path.clone())
                .or_insert_with(|| crate::media_bin::decode_image(&path).ok())
                .clone()
        };
        let Some(frame) = frame else {
            return Ok(());
        };
        let size = (layout.cursor_size_pct as f64 / 100.0) * pose.scale;
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        std::hash::Hash::hash(&path, &mut hasher);
        scene.push_cursor(
            frame,
            (pose.x, pose.y),
            (pose.shape.hotspot_x * size, pose.shape.hotspot_y * size),
            (pose.shape.width * size, pose.shape.height * size),
            (track.source_width, track.source_height),
            std::hash::Hasher::finish(&hasher),
        );
        Ok(())
    }

    /// What to decode for a clip's picture at `local_us` on its asset's clock. In a
    /// recording's gap between segments the screen holds its last picture and the camera
    /// shows nothing; a missing file shows nothing.
    fn picture_job(&self, clip: &Clip, local_us: u64) -> Result<Option<PictureJob>, String> {
        use crate::sequence::sources::StreamSource;
        let Some(asset) = self.document.asset(&clip.asset) else {
            return Ok(None);
        };
        let source = match self.stream_source(asset, &clip.stream) {
            Ok(source) => source,
            // A recording that is gone shows nothing rather than stopping playback.
            Err(_) => return Ok(None),
        };
        Ok(match &*source {
            StreamSource::Segments(segments) => {
                let containing = segments
                    .iter()
                    .find(|s| s.available && s.start_us <= local_us && local_us < s.end_us)
                    .map(|s| (s, local_us));
                let screen = asset
                    .stream(&clip.stream)
                    .is_some_and(|s| s.role == Role::Screen);
                let job = containing.or_else(|| {
                    screen
                        .then(|| {
                            segments
                                .iter()
                                .rev()
                                .find(|s| s.available && s.end_us <= local_us)
                                .map(|s| (s, s.end_us.saturating_sub(1)))
                        })
                        .flatten()
                });
                let job = job.or_else(|| across_seam(segments, local_us));
                job.map(|(segment, time)| PictureJob::Segment(segment.clone(), time))
            }
            // A file moved or deleted since import shows nothing.
            StreamSource::Video(path) => path
                .is_file()
                .then(|| PictureJob::Video(path.clone(), local_us)),
            StreamSource::Graphic(_) => self.graphic_job(clip, local_us),
            StreamSource::Image(path) => {
                if !path.is_file() {
                    return Ok(None);
                }
                Some(PictureJob::Ready(crate::media_bin::decode_image_cached(
                    path,
                    (self.decode_limit.max_width, self.decode_limit.max_height),
                )?))
            }
        })
    }

    /// The pop words (HYP-4) bouncing at `edited_us`, over the captions, off the camera
    /// layer in the scene; none where a graphic fills the frame.
    fn push_pop_words(&self, scene: &mut Scene, edited_us: u64) {
        use crate::captions::pop;
        if self.document.pop_words.is_empty() {
            return;
        }
        let placed = self.pop_words.get_or_init(|| pop::timeline(&self.document));
        let from = edited_us.saturating_sub(pop::SHOWN_US);
        let shown: Vec<(u64, usize)> = placed
            .iter()
            .filter(|(at, _)| *at > from && *at <= edited_us)
            .copied()
            .collect();
        if shown.is_empty() {
            return;
        }
        let free = self.caption_free.get_or_init(|| {
            crate::graphics::render::caption_free_ranges(&self.root, &self.document)
        });
        if crate::graphics::render::in_ranges(free, edited_us) {
            return;
        }
        let camera = scene
            .layers
            .iter()
            .filter(|l| l.role == crate::render::LayerRole::Webcam)
            .max_by_key(|l| l.width as u64 * l.height as u64)
            .map(|l| (l.x as f32, l.y as f32, l.width as f32, l.height as f32));
        let look = self
            .caption_look
            .get_or_init(|| crate::captions::CaptionLook::of(&self.document));
        for (at, index) in shown {
            let Some((scale, alpha)) = pop::bounce(edited_us - at) else {
                continue;
            };
            let frame = self
                .pop_frames
                .borrow_mut()
                .entry(index)
                .or_insert_with(|| {
                    pop::rasterize(
                        &self.document.pop_words[index].text,
                        look,
                        self.width,
                        self.height,
                    )
                })
                .clone();
            let Some(mut frame) = frame else {
                continue;
            };
            // Placed by its settled size, then grown and shrunk around its middle.
            let size = |n: u32, by: f32| ((n as f32 * by).round() as u32).max(1);
            let settled = (
                size(frame.width, 1.0 / pop::PEAK),
                size(frame.height, 1.0 / pop::PEAK),
            );
            let (x, y) = pop::place(settled, (self.width, self.height), camera);
            let k = scale / pop::PEAK;
            let (w, h) = (size(frame.width, k), size(frame.height, k));
            let cx = x as f32 + settled.0 as f32 / 2.0;
            let cy = y as f32 + settled.1 as f32 / 2.0;
            let lx = (cx - w as f32 / 2.0).clamp(0.0, self.width.saturating_sub(w) as f32);
            let ly = (cy - h as f32 / 2.0).clamp(0.0, self.height.saturating_sub(h) as f32);
            if alpha < 1.0 {
                for px in frame.data.chunks_exact_mut(4) {
                    px[3] = (px[3] as f32 * alpha).round() as u8;
                }
            }
            scene.push_caption_in(frame, (lx.round() as u32, ly.round() as u32, w, h));
        }
    }

    fn caption_at(&self, edited_us: u64) -> Option<(VideoFrame, u32, u32)> {
        let settings = &self.document.captions;
        if !settings.enabled {
            return None;
        }
        let cues = self.caption_cues.get_or_init(|| {
            let load = |key: &str| match &self.transcripts {
                Some(captured) => captured.get(key).cloned(),
                None => crate::transcript::store::load_transcript(&self.root, key)
                    .ok()
                    .flatten(),
            };
            caption_track_cues(&self.document, settings, load)
                .unwrap_or_default()
                .into_iter()
                .map(|(_, cue)| cue)
                .collect()
        });
        let index = crate::captions::cue_at(cues, edited_us)?;
        let free = self.caption_free.get_or_init(|| {
            crate::graphics::render::caption_free_ranges(&self.root, &self.document)
        });
        if crate::graphics::render::in_ranges(free, edited_us) {
            return None;
        }
        let cue = &cues[index];
        let look = self
            .caption_look
            .get_or_init(|| crate::captions::CaptionLook::of(&self.document));
        let mut states = crate::captions::word_states(cue, settings.style, look, edited_us);
        // The words of a verdict take its colour, from when it lands.
        let verdict = self.screen_clip_at(edited_us).and_then(|(asset, local)| {
            crate::effects::verdict_at(&self.document.effects, &asset, local)
        });
        if let Some((_, _, since)) = verdict {
            let from = edited_us.saturating_sub(since);
            for (state, word) in states.iter_mut().zip(&cue.words) {
                state.active = if word.end_us > from { 1.0 } else { 0.0 };
            }
        }
        // Lighter than the picture's tint, so the words still read on it.
        let verdict = verdict.map(|(rgb, _, _)| rgb.map(|v| v + ((255 - v) as f32 * 0.45) as u8));
        let mut cache = self.caption_cache.borrow_mut();
        let frame = match &cache.frame {
            Some((key, frame)) if key.0 == index && key.1 == states && key.2 == verdict => {
                frame.clone()
            }
            _ => {
                if cache.raster.as_ref().map(|(i, _)| *i) != Some(index) {
                    let raster = crate::captions::rasterize_cue(
                        cue,
                        settings,
                        look,
                        self.width,
                        self.height,
                    );
                    cache.raster = Some((index, raster));
                }
                let raster = cache.raster.as_ref()?.1.as_ref()?;
                let frame = match verdict {
                    Some([r, g, b]) => {
                        let settings = crate::captions::CaptionSettings {
                            active_color: format!("#{r:02X}{g:02X}{b:02X}"),
                            ..settings.clone()
                        };
                        crate::captions::colorize(raster, &settings, look, &states)
                    }
                    None => crate::captions::colorize(raster, settings, look, &states),
                };
                cache.frame = Some(((index, states, verdict), frame.clone()));
                frame
            }
        };
        let (x, y) = crate::captions::placement(
            settings,
            self.width,
            self.height,
            frame.width,
            frame.height,
        );
        Some((frame, x, y))
    }
}

/// Whether `track` is heard in the output: not muted and not turned all the way down, as the
/// mixer plays it. Automatic captions read only what is heard (GAP-022).
fn audible(document: &EditDocument, track: &crate::sequence::Track) -> bool {
    !track.muted && document.audio.track_gain(&track.id) > 0.0
}

/// The sounds captions may read, best first: speech heard on the timeline (top audio track
/// first, earliest clip first), then the rest of the project's speech.
pub fn caption_candidates(document: &EditDocument) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut push = |key: String| {
        if !out.contains(&key) {
            out.push(key);
        }
    };
    for track in document
        .sequence
        .audio_tracks()
        .filter(|t| audible(document, t))
    {
        for clip in &track.clips {
            if !clip.mix.muted
                && crate::sequence::clip_role(&document.assets, track, clip) == Some(Role::Mic)
            {
                push(clip.source().key());
            }
        }
    }
    for asset in &document.assets {
        for stream in asset.streams.iter().filter(|s| s.role == Role::Mic) {
            push(crate::sequence::StreamRef::new(&asset.id, &stream.id).key());
        }
    }
    out
}

/// The captions of `document`, each with the transcript it reads, in edited time: the chosen
/// sound's, else the first transcribed speech of each recording or file, so every recording
/// on the timeline is captioned. Automatic captions follow only the clips that are heard; a
/// chosen sound is captioned even on a muted track (a guide track). A line that plays twice is
/// captioned each time. Where two speak at once the earlier caption gives way.
/// `None` when nothing is transcribed.
pub fn caption_track_cues(
    document: &EditDocument,
    settings: &crate::captions::CaptionSettings,
    load: impl Fn(&str) -> Option<crate::transcript::Transcript>,
) -> Option<Vec<(String, crate::captions::CaptionCue)>> {
    let transcripts: Vec<crate::transcript::Transcript> = match &settings.track_id {
        Some(id) => load(id).into_iter().collect(),
        None => {
            let mut captioned: Vec<String> = Vec::new();
            caption_candidates(document)
                .into_iter()
                .filter_map(|key| {
                    let asset = crate::sequence::StreamRef::parse(&key)?.asset;
                    if captioned.contains(&asset) {
                        return None;
                    }
                    let transcript = load(&key)?;
                    captioned.push(asset);
                    Some(transcript)
                })
                .collect()
        }
    };
    if transcripts.is_empty() {
        return None;
    }
    let mut cues: Vec<(String, crate::captions::CaptionCue)> = Vec::new();
    let chosen = settings.track_id.is_some();
    // Each myth's claim and answer are key lines of their own (AUTO-4).
    let keys = match settings.key_lines_only {
        true => crate::captions::key_moments(document),
        false => Vec::new(),
    };
    for transcript in &transcripts {
        let Ok(source) = document.stream_ref(&transcript.track_id) else {
            continue;
        };
        let plays = crate::sequence::clock::layers(&document.sequence, |track, clip| {
            clip.asset == source.asset
                && clip.stream == source.stream
                && (chosen || (audible(document, track) && !clip.mix.muted))
        });
        for entries in plays {
            let clock = crate::sequence::clock::mapper(&entries);
            cues.extend(
                crate::captions::build_cues_with(transcript, &clock, settings, &keys)
                    .into_iter()
                    .map(|cue| (transcript.track_id.clone(), cue)),
            );
        }
    }
    cues.sort_by_key(|(_, cue)| cue.start_us);
    for i in 1..cues.len() {
        let next = cues[i].1.start_us;
        let before = &mut cues[i - 1].1;
        before.end_us = before.end_us.min(next);
    }
    cues.retain(|(_, cue)| cue.end_us > cue.start_us);
    Some(cues)
}

/// Sources larger than twice the output are shrunk by FFmpeg's filtered scaler before
/// compositing; the compositor's bilinear sampling aliases at bigger reductions. Twice the
/// output keeps full detail for smart zoom up to 2x. Sources are decoded no faster than the
/// export's frame rate: a 60 fps recording in a 30 fps export would otherwise pass every
/// other frame through the decoder pipe for nothing (the pipe is the slowest part).
fn export_decode_limit(width: u32, height: u32, fps: u32) -> DecodeLimit {
    DecodeLimit {
        max_width: width.saturating_mul(2),
        max_height: height.saturating_mul(2),
        max_rate: fps,
        interactive: false,
        yuv: false,
    }
}

fn decode_layer(
    root: &Path,
    segment: &SegmentSummary,
    source_us: u64,
    limit: DecodeLimit,
) -> Result<VideoFrame, String> {
    let path = safe_path(root, &segment.relative_path)?;
    // Each independently written segment has an AVAsset timeline beginning at zero.
    // Journal source/host/media anchors describe recording time, not the asset time.
    let local_us = source_us
        .checked_sub(segment.start_us)
        .ok_or("Invalid segment timestamp")?;
    decode_h264_frame_limited(&path, local_us, limit).map_err(|error| {
        format!(
            "{} at local {}us: {}",
            segment.relative_path, local_us, error
        )
    })
}

/// `scene` as a frame at `pts_us`: on the GPU with a compositor, else on the CPU.
fn draw(
    compositor: Option<&Compositor>,
    nv12: bool,
    scene: &Scene,
    pts_us: u64,
) -> Result<VideoFrame, String> {
    let started = std::time::Instant::now();
    let mut frame = match compositor {
        Some(compositor) if nv12 => compositor.composite_nv12(scene)?,
        Some(compositor) => compositor.composite(scene)?,
        None => Compositor::composite_cpu(scene)?,
    };
    crate::media::profile("composite", started);
    frame.pts_us = pts_us;
    Ok(frame)
}

/// Draws an export's scenes on a thread of its own ([`SceneEvaluator::painter`]).
struct Painter {
    compositor: Option<Compositor>,
    nv12: bool,
}

/// While exporting, decoders start this far (in video time) ahead of the cuts coming up:
/// about as much wall time as a decoder takes to start, at export speed. Further ahead,
/// they crowd out the ones playing (and each other) in the decoder cache.
const EXPORT_PREFETCH_US: u64 = 1_500_000;

/// The longest gap between two of a recording's files that is the recorder changing files, not
/// the camera being off.
const SEAM_US: u64 = 250_000;

/// The picture at `local_us` when it falls in the moment between two files of one stream (or
/// just before the first): the last one of the file before, else the first of the next. A
/// camera without a picture there would leave the frame for a frame or two.
fn across_seam(
    segments: &[crate::project::reader::SegmentSummary],
    local_us: u64,
) -> Option<(&crate::project::reader::SegmentSummary, u64)> {
    let next = segments
        .iter()
        .filter(|s| s.available && s.start_us > local_us)
        .min_by_key(|s| s.start_us)?;
    let before = segments
        .iter()
        .filter(|s| s.available && s.end_us <= local_us)
        .max_by_key(|s| s.end_us);
    match before {
        Some(last) => (next.start_us - last.end_us <= SEAM_US)
            .then(|| (last, last.end_us.saturating_sub(1).max(last.start_us))),
        None => (next.start_us <= SEAM_US).then_some((next, next.start_us)),
    }
}

/// Whether a written file of `actual` µs is the edit of `intended` µs at `fps`. The last frame
/// is whole, so the picture can run up to one frame past the edit (most at 10 fps: 100 ms).
fn duration_matches(actual: u64, intended: u64, fps: u32) -> bool {
    let frame = 1_000_000 / u64::from(fps.max(1));
    actual.abs_diff(intended) <= AUDIO_DURATION_SLACK_US.max(frame)
}

pub fn validate_settings(settings: &ExportSettings) -> Result<(), ExportFailure> {
    let codec = settings.video_codec.to_ascii_lowercase();
    if codec != "h264" {
        return Err(ExportFailure::InvalidSettings {
            message: format!("Unsupported video codec: {}", settings.video_codec),
        });
    }
    if !settings.audio_codec.eq_ignore_ascii_case("aac") {
        return Err(ExportFailure::InvalidSettings {
            message: format!("Unsupported audio codec: {}", settings.audio_codec),
        });
    }
    if !ALLOWED_FPS.contains(&settings.fps) {
        return Err(ExportFailure::InvalidSettings {
            message: format!("Unsupported export frame rate: {}", settings.fps),
        });
    }
    if let Some(kbps) = settings.bitrate_kbps {
        if !(MIN_BITRATE_KBPS..=MAX_BITRATE_KBPS).contains(&kbps) {
            return Err(ExportFailure::InvalidSettings {
                message: format!(
                    "Export bitrate must be {}..={} Mbps",
                    MIN_BITRATE_KBPS / 1_000,
                    MAX_BITRATE_KBPS / 1_000
                ),
            });
        }
    }
    if settings.width < 16
        || settings.height < 16
        || settings.width > MAX_FRAME_DIM
        || settings.height > MAX_FRAME_DIM
        || !settings.width.is_multiple_of(2)
        || !settings.height.is_multiple_of(2)
    {
        return Err(ExportFailure::InvalidSettings {
            message: "Export canvas must be even, 16..=4096".into(),
        });
    }
    Ok(())
}

pub fn default_export_filename(project_name: &str) -> String {
    let mut out = String::new();
    for ch in project_name.chars() {
        if ch.is_control() || matches!(ch, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') {
            continue;
        }
        out.push(ch);
    }
    let out = out.trim().trim_matches('.').to_string();
    let stem = if out.is_empty() || out == "." || out == ".." {
        "Untitled"
    } else if let Some(stripped) = out
        .strip_suffix(".mp4")
        .or_else(|| out.strip_suffix(".MP4"))
    {
        stripped
    } else {
        &out
    };
    format!("{stem}.mp4")
}

/// Where a file asked for at `requested` goes: into it, named after `stem`, when it is a
/// folder; with `extension` added when it names a file without one.
pub fn destination_in(requested: &str, stem: &str, extension: &str) -> PathBuf {
    let path = Path::new(requested.trim());
    if path.is_dir() {
        path.join(default_export_filename(stem))
            .with_extension(extension)
    } else if path.extension().is_none() {
        path.with_extension(extension)
    } else {
        path.to_path_buf()
    }
}

pub fn is_inside_bundle(path: &Path, bundle_root: Option<&Path>) -> bool {
    if let Some(bundle) = bundle_root {
        if let Ok(canonical_bundle) = dunce::canonicalize(bundle) {
            if let Some(parent) = path.parent() {
                if let Ok(canonical_parent) = dunce::canonicalize(parent) {
                    if canonical_parent.starts_with(&canonical_bundle) {
                        return true;
                    }
                }
            }
            if let Ok(canonical_path) = dunce::canonicalize(path) {
                if canonical_path.starts_with(&canonical_bundle) {
                    return true;
                }
            }
        }
        if path.starts_with(bundle) {
            return true;
        }
        if let Some(parent) = path.parent() {
            if parent.starts_with(bundle) {
                return true;
            }
        }
    }

    if let Some(parent) = path.parent() {
        for component in parent.components() {
            let name = component.as_os_str().to_string_lossy();
            if name.to_ascii_lowercase().ends_with(".aero") {
                return true;
            }
        }
    }

    if path
        .to_string_lossy()
        .to_ascii_lowercase()
        .ends_with(".aero")
    {
        return true;
    }

    false
}

pub fn default_destination(project_root: &Path, project_name: &str, _revision: u64) -> PathBuf {
    let parent = project_root.parent().unwrap_or(project_root);
    parent.join(default_export_filename(project_name))
}

pub fn resolve_destination(
    project_root: &Path,
    project_name: &str,
    revision: u64,
    requested: Option<&str>,
    sources: &[Asset],
) -> Result<PathBuf, ExportFailure> {
    let dest = match requested {
        Some(path) if !path.trim().is_empty() => PathBuf::from(path),
        _ => default_destination(project_root, project_name, revision),
    };
    let project_root = dunce::canonicalize(project_root).map_err(|e| ExportFailure::Io {
        message: e.to_string(),
    })?;
    if dest.as_os_str().is_empty() {
        return Err(ExportFailure::InvalidSettings {
            message: "Export destination is empty".into(),
        });
    }
    let parent = dest.parent().ok_or_else(|| ExportFailure::Io {
        message: "Export destination has no parent directory".into(),
    })?;
    if !parent.exists() {
        return Err(ExportFailure::Io {
            message: "Export destination directory does not exist".into(),
        });
    }
    if parent.is_file() {
        return Err(ExportFailure::Io {
            message: "Export destination parent is not a directory".into(),
        });
    }
    let canonical_parent = dunce::canonicalize(parent).map_err(|e| ExportFailure::Io {
        message: e.to_string(),
    })?;
    let file_name = dest.file_name().ok_or_else(|| ExportFailure::Io {
        message: "Export destination is missing a file name".into(),
    })?;
    let resolved = canonical_parent.join(file_name);
    // An existing destination is checked as the file it really is: on a case-insensitive
    // volume `original.wav` is `Original.wav`, and a link is what it points at.
    let identity = if resolved.exists() {
        dunce::canonicalize(&resolved).map_err(|e| ExportFailure::Io {
            message: e.to_string(),
        })?
    } else {
        resolved.clone()
    };
    if identity.starts_with(&project_root) || is_inside_bundle(&identity, Some(&project_root)) {
        return Err(ExportFailure::SourcePath {
            message: "Export destination cannot be inside the project bundle".into(),
        });
    }
    // Never over the media it is made from, nor inside a recording.
    for asset in sources {
        let source = PathBuf::from(&asset.path);
        let canonical = dunce::canonicalize(&source).unwrap_or(source);
        let clash = if asset.is_recording() {
            identity.starts_with(&canonical)
        } else {
            identity == canonical
        };
        if clash {
            return Err(ExportFailure::SourcePath {
                message: "Export destination cannot overwrite the media it is made from".into(),
            });
        }
    }
    Ok(resolved)
}

pub fn frame_count(duration_us: u64, fps: u32) -> Result<u32, ExportFailure> {
    if duration_us == 0 {
        return Err(ExportFailure::InvalidSettings {
            message: "Edited timeline is empty".into(),
        });
    }
    if !ALLOWED_FPS.contains(&fps) {
        return Err(ExportFailure::InvalidSettings {
            message: "Unsupported frame rate".into(),
        });
    }
    let count =
        u32::try_from((duration_us as u128 * fps as u128).div_ceil(1_000_000)).map_err(|_| {
            ExportFailure::InvalidSettings {
                message: "Timeline exceeds output timestamp bounds".into(),
            }
        })?;
    Ok(count)
}

pub fn frame_time_us(index: u32, fps: u32) -> u64 {
    (index as u128 * 1_000_000 / fps as u128) as u64
}

fn status_from(
    job_id: &str,
    document: &EditDocument,
    settings: &ExportSettings,
    state: ExportState,
    failure: Option<ExportFailure>,
) -> ExportStatus {
    ExportStatus {
        job_id: job_id.into(),
        state,
        captured_revision: document.revision,
        video_codec: settings.video_codec.clone(),
        audio_codec: settings.audio_codec.clone(),
        width: settings.width,
        height: settings.height,
        fps: settings.fps,
        progress_numerator: 0,
        progress_denominator: 0,
        output_path: None,
        failure,
        diagnostics: Vec::new(),
        stage: None,
        stage_fraction: None,
        log: Vec::new(),
        findings: Vec::new(),
    }
}

pub fn prepare_job(
    root: &Path,
    project_name: &str,
    document: EditDocument,
    settings: ExportSettings,
    _owner: &mut ExportOwner,
) -> Result<CapturedExport, ExportStatus> {
    let job_id = Uuid::new_v4().to_string();
    if let Err(failure) = validate_settings(&settings) {
        return Err(status_from(
            &job_id,
            &document,
            &settings,
            ExportState::Failed,
            Some(failure),
        ));
    }
    let mut settings = settings;
    match document
        .layout
        .fit_export_size(settings.width, settings.height)
    {
        Ok((width, height)) => {
            settings.width = width;
            settings.height = height;
        }
        Err(message) => {
            return Err(status_from(
                &job_id,
                &document,
                &settings,
                ExportState::Failed,
                Some(ExportFailure::InvalidSettings { message }),
            ));
        }
    }
    let dest = match resolve_destination(
        root,
        project_name,
        document.revision,
        settings.destination.as_deref(),
        &document.assets,
    ) {
        Ok(path) => path,
        Err(failure) => {
            return Err(status_from(
                &job_id,
                &document,
                &settings,
                ExportState::Failed,
                Some(failure),
            ));
        }
    };
    if dest.exists() {
        return Err(status_from(
            &job_id,
            &document,
            &settings,
            ExportState::Failed,
            Some(ExportFailure::Collision {
                message: "Export destination already exists".into(),
            }),
        ));
    }
    let duration = document.duration_us();
    if let Err(failure) = frame_count(duration, settings.fps) {
        return Err(status_from(
            &job_id,
            &document,
            &settings,
            ExportState::Failed,
            Some(failure),
        ));
    }
    let temp = dest.with_file_name(format!(
        ".{}-aeroedits-partial-{}.mp4",
        dest.file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("export"),
        &job_id[..8.min(job_id.len())]
    ));
    let lease = crate::project::reader::acquire_read_lease(root).map_err(|message| {
        status_from(
            &job_id,
            &document,
            &settings,
            ExportState::Failed,
            Some(ExportFailure::Io { message }),
        )
    })?;
    Ok(CapturedExport {
        lease: Arc::new(lease),
        job_id,
        root: root.to_path_buf(),
        inputs: ExportInputs::capture(root, &document),
        document,
        dest,
        temp,
        settings,
    })
}

pub fn run_job(
    captured: CapturedExport,
    cancel: Arc<AtomicBool>,
    status: Arc<Mutex<ExportStatus>>,
    gate: &EncoderGate,
) {
    let started = std::time::Instant::now();
    {
        let mut slot = status.lock();
        slot.state = ExportState::Running;
        let s = &captured.settings;
        let text = format!(
            "Export started: {}x{} at {} fps, {} and {}, to {}",
            s.width,
            s.height,
            s.fps,
            s.video_codec,
            s.audio_codec,
            captured.dest.display()
        );
        slot.log(started, ExportLogLevel::Info, text);
    }
    let result = run_export_logged(
        &captured,
        &cancel,
        |done, total| {
            let mut slot = status.lock();
            slot.progress_numerator = done;
            slot.progress_denominator = total;
            slot.state = ExportState::Running;
        },
        &mut |note| {
            let mut slot = status.lock();
            match note {
                ExportNote::Stage(text, fraction) => {
                    slot.stage = Some(text);
                    slot.stage_fraction = fraction;
                }
                ExportNote::Line(level, text) => slot.log(started, level, text),
            }
        },
        gate,
    );
    // The finished file checked by itself, before it counts as done.
    let findings = match &result {
        Ok(path) => {
            status.lock().stage = Some("Checking the file".into());
            match output_check::check(path, &captured.document, &cancel) {
                Ok(found) => {
                    let mut slot = status.lock();
                    for line in output_check::lines(&found) {
                        slot.log(started, ExportLogLevel::Warn, line);
                    }
                    found
                }
                Err(e) => {
                    let text = format!("The file was not checked: {e}");
                    status.lock().log(started, ExportLogLevel::Warn, text);
                    Vec::new()
                }
            }
        }
        Err(_) => Vec::new(),
    };
    let mut slot = status.lock();
    slot.stage = None;
    slot.stage_fraction = None;
    slot.findings = findings;
    match result {
        Ok(path) => {
            slot.state = ExportState::Completed;
            slot.output_path = Some(path.to_string_lossy().into());
            slot.progress_numerator = slot.progress_denominator.max(1);
            slot.failure = None;
            let text = format!("Done in {:.0} s", started.elapsed().as_secs_f64());
            slot.log(started, ExportLogLevel::Info, text);
        }
        Err(failure) => {
            let cancelled = matches!(failure, ExportFailure::Cancelled { .. });
            slot.state = if cancelled {
                ExportState::Cancelled
            } else {
                ExportState::Failed
            };
            let (level, what) = if cancelled {
                (ExportLogLevel::Warn, "Cancelled")
            } else {
                (ExportLogLevel::Error, "Failed")
            };
            slot.log(started, level, format!("{what}: {}", failure.message()));
            slot.failure = Some(failure);
            slot.output_path = None;
        }
    }
}

/// An export at least this long is made in [`PIECES`] pieces at the same time (EXP-2).
const PIECES_FROM_US: u64 = 60_000_000;
/// Two: each piece has its own encoder, and older NVIDIA drivers allow three encoders at once
/// on a GeForce card, one of which another program may be using.
const PIECES: u32 = 2;

/// The frames of each piece of an export of `frames` at `fps`, in order.
fn pieces_of(frames: u32, fps: u32) -> Vec<std::ops::Range<u32>> {
    let length_us = frames as u64 * 1_000_000 / fps.max(1) as u64;
    let count = if length_us < PIECES_FROM_US {
        1
    } else {
        PIECES
    };
    #[cfg(test)]
    let count = tests::FORCE_PIECES.with(|n| n.get()).unwrap_or(count);
    (0..count)
        .map(|i| {
            let at = |i: u32| (frames as u64 * i as u64 / count as u64) as u32;
            at(i)..at(i + 1)
        })
        .collect()
}

fn sibling_of(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path
        .file_name()
        .map(std::ffi::OsString::from)
        .unwrap_or_default();
    name.push(suffix);
    path.with_file_name(name)
}

/// The export's pieces and sound, removed when it ends.
struct Leftovers(Vec<PathBuf>);

impl Drop for Leftovers {
    fn drop(&mut self) {
        for path in &self.0 {
            let _ = fs::remove_file(path);
        }
    }
}

/// The whole export's sound as raw PCM in `path`.
fn write_pcm(
    mixer: &AudioMixer,
    path: &Path,
    stopped: &(dyn Fn() -> bool + Sync),
) -> Result<(), ExportFailure> {
    use std::io::Write;
    let io = |e: std::io::Error| ExportFailure::Io {
        message: format!("Could not write the export's sound: {e}"),
    };
    let mut file = std::io::BufWriter::new(File::create(path).map_err(io)?);
    let mut at = 0;
    while at < mixer.total_frames {
        if stopped() {
            return Err(ExportFailure::Cancelled {
                message: "Export cancelled".into(),
            });
        }
        let count = CHUNK_FRAMES.min((mixer.total_frames - at) as usize);
        let chunk = mixer
            .read_frames(at, count)
            .map_err(|message| ExportFailure::Io { message })?;
        let bytes: Vec<u8> = chunk.iter().flat_map(|s| s.to_le_bytes()).collect();
        file.write_all(&bytes).map_err(io)?;
        at += count as u64;
    }
    file.flush().map_err(io)
}

/// Frames `range` of the export as a video-only MP4 at `out`: read on this thread, drawn on a
/// second (EXP-1) and encoded on a third, a couple of frames behind each other. Adds each
/// frame written to `done`.
fn write_piece(
    captured: &CapturedExport,
    range: std::ops::Range<u32>,
    out: &Path,
    graphics_quality: crate::graphics::render::Quality,
    pinned: &std::collections::HashMap<crate::graphics::render::Spec, PathBuf>,
    stopped: &(dyn Fn() -> bool + Sync),
    done: &std::sync::atomic::AtomicU32,
) -> Result<(), ExportFailure> {
    let native = |message| ExportFailure::Native { message };
    let cancelled = || ExportFailure::Cancelled {
        message: "Export cancelled".into(),
    };
    let duration_us = captured.document.duration_us();
    let mut evaluator = SceneEvaluator::new(
        captured.root.clone(),
        captured.document.clone(),
        captured.settings.width,
        captured.settings.height,
    )
    .map_err(native)?
    .with_decode_limit(export_decode_limit(
        captured.settings.width,
        captured.settings.height,
        captured.settings.fps,
    ))
    .with_graphics_quality(graphics_quality)
    .with_pinned_graphics(pinned.clone())
    .with_transcripts(captured.inputs.transcripts.clone())
    // The GPU converts frames to the encoder's YUV: a third of the bytes to read back and
    // pipe, and no conversion on the CPU.
    .with_nv12_output(true);
    let mut session = FfmpegExport::begin_with_rate(
        out,
        captured.settings.width,
        captured.settings.height,
        captured.settings.fps,
        0,
        0,
        captured.settings.rate_control(),
        evaluator.output_format(),
    )
    .map_err(native)?;
    let painter = evaluator.painter().map_err(native)?;
    std::thread::scope(|scope| {
        let (frames_out, to_write) = std::sync::mpsc::sync_channel::<VideoFrame>(2);
        let writer = scope.spawn(move || -> Result<FfmpegExport, String> {
            for frame in to_write {
                session.write_video(&frame)?;
                done.fetch_add(1, Ordering::SeqCst);
            }
            Ok(session)
        });
        let (scenes, to_draw) = std::sync::mpsc::sync_channel::<(Scene, u64)>(2);
        let drawer = scope.spawn(move || -> Result<(), String> {
            for (scene, pts_us) in to_draw {
                let frame = draw(painter.compositor.as_ref(), painter.nv12, &scene, pts_us)?;
                let started = std::time::Instant::now();
                // A writer that stopped has dropped its end: its error comes when it is joined.
                if frames_out.send(frame).is_err() {
                    break;
                }
                crate::media::profile("export encode (waiting)", started);
            }
            Ok(())
        });
        let mut read = Ok(());
        for index in range {
            if stopped() {
                read = Err(cancelled());
                break;
            }
            let pts_us = frame_time_us(index, captured.settings.fps);
            if pts_us >= duration_us {
                break;
            }
            let scene = match evaluator.composed_scene(pts_us) {
                Ok(scene) => scene,
                Err(message) => {
                    read = Err(native(message));
                    break;
                }
            };
            // Decoders for the cuts coming up start while this stretch is exported.
            evaluator.prefetch(pts_us, EXPORT_PREFETCH_US);
            let started = std::time::Instant::now();
            // A thread that stopped has dropped its end: its error comes back when joined.
            if scenes.send((scene, pts_us)).is_err() {
                break;
            }
            crate::media::profile("export drawing (waiting)", started);
        }
        drop(scenes);
        let drawn = drawer
            .join()
            .unwrap_or_else(|_| Err("The export's drawing stopped unexpectedly".into()));
        let written = writer
            .join()
            .unwrap_or_else(|_| Err("The export writer stopped unexpectedly".into()));
        read?;
        drawn.map_err(native)?;
        let session = written.map_err(native)?;
        if stopped() {
            return Err(cancelled());
        }
        session.finish().map_err(native)
    })
}

struct TempGuard {
    path: PathBuf,
    keep: bool,
}

impl Drop for TempGuard {
    fn drop(&mut self) {
        if !self.keep {
            let _ = fs::remove_file(&self.path);
        }
    }
}

pub fn run_export(
    captured: &CapturedExport,
    cancel: &AtomicBool,
    on_progress: impl FnMut(u32, u32),
    gate: &EncoderGate,
) -> Result<PathBuf, ExportFailure> {
    run_export_logged(captured, cancel, on_progress, &mut |_| {}, gate)
}

/// [`run_export`], telling `note` what it is doing as it goes, for the export's log.
pub fn run_export_logged(
    captured: &CapturedExport,
    cancel: &AtomicBool,
    on_progress: impl FnMut(u32, u32),
    note: &mut dyn FnMut(ExportNote),
    gate: &EncoderGate,
) -> Result<PathBuf, ExportFailure> {
    let result = export_to_temp(captured, cancel, on_progress, note, gate);
    // Decoder processes opened for the export are not needed once it ends.
    crate::media::release_decoders();
    result
}

fn export_to_temp(
    captured: &CapturedExport,
    cancel: &AtomicBool,
    mut on_progress: impl FnMut(u32, u32),
    note: &mut dyn FnMut(ExportNote),
    gate: &EncoderGate,
) -> Result<PathBuf, ExportFailure> {
    let _slot = gate
        .try_acquire()
        .map_err(|message| ExportFailure::EncoderBusy { message })?;
    if cancel.load(Ordering::SeqCst) {
        return Err(ExportFailure::Cancelled {
            message: "Export cancelled".into(),
        });
    }
    if captured.dest.exists() {
        return Err(ExportFailure::Collision {
            message: "Export destination already exists".into(),
        });
    }
    if fs::symlink_metadata(&captured.temp).is_ok() {
        return Err(ExportFailure::Collision {
            message: "Temporary export path exists".into(),
        });
    }
    let mut temp = TempGuard {
        path: captured.temp.clone(),
        keep: false,
    };
    let duration_us = captured.document.duration_us();
    let frames = frame_count(duration_us, captured.settings.fps)?;
    // Cameras are framed on the face: an export started before its track is found waits for
    // it rather than use the centre crop.
    let finding = "Finding the face in the camera";
    let waited =
        crate::face::wait_for_tracks(&captured.root, &captured.document, cancel, &mut |share| {
            note(ExportNote::Stage(finding.into(), Some(share as f64)))
        });
    if waited {
        note(ExportNote::Line(
            ExportLogLevel::Info,
            format!("{finding}: done"),
        ));
    }
    // The person in the camera too, when the style draws them over another background.
    let finding = "Finding the person in the camera";
    let waited = crate::face::matte::wait_for_mattes(
        &captured.root,
        &captured.document,
        cancel,
        &mut |share| note(ExportNote::Stage(finding.into(), Some(share as f64))),
    );
    if waited {
        note(ExportNote::Line(
            ExportLogLevel::Info,
            format!("{finding}: done"),
        ));
    }
    // The export draws the project as it was when Export was clicked: a graphic changed
    // since would not be that (GAP-018).
    if crate::graphics::render::sources_digest(&captured.root, &captured.document)
        != captured.inputs.graphics
    {
        return Err(ExportFailure::Native {
            message: "A graphic changed after Export was clicked: export again to include it"
                .into(),
        });
    }
    // Every graphic's final render must be there before the first frame: at the export's
    // frame rate, and sharper than the preview's draft when the export is larger.
    let graphics_quality = crate::graphics::render::Quality::Final {
        fps: captured.settings.fps,
    };
    let graphics = crate::graphics::render::specs_for(
        &captured.root,
        &captured.document,
        (captured.settings.width, captured.settings.height),
        graphics_quality,
    );
    if !graphics.is_empty() {
        note(ExportNote::Line(
            ExportLogLevel::Info,
            format!(
                "{} graphic{} at the export's quality ({} fps): rendering those not rendered yet",
                graphics.len(),
                if graphics.len() == 1 { "" } else { "s" },
                captured.settings.fps
            ),
        ));
    }
    // Each graphic's label comes once as it starts; it is logged then and when it ends.
    let mut current: Option<(String, std::time::Instant)> = None;
    let mut rendered = 0;
    let ensured =
        crate::graphics::render::ensure(&graphics, cancel, &mut |fraction, label, line| {
            // HyperFrames' own output, as it prints it.
            if let Some(line) = line {
                note(ExportNote::Line(ExportLogLevel::Info, format!("  {line}")));
                return;
            }
            if current.as_ref().map(|(l, _)| l.as_str()) != Some(label) {
                if let Some((done, at)) = current.take() {
                    note(ExportNote::Line(
                        ExportLogLevel::Info,
                        format!("{done}: done in {:.0} s", at.elapsed().as_secs_f64()),
                    ));
                }
                note(ExportNote::Line(ExportLogLevel::Info, label.to_string()));
                current = Some((label.to_string(), std::time::Instant::now()));
                rendered += 1;
            }
            note(ExportNote::Stage(label.to_string(), Some(fraction)));
        });
    if let Some((done, at)) = current.take() {
        let (level, how) = match &ensured {
            Ok(_) => (ExportLogLevel::Info, "done"),
            Err(_) => (ExportLogLevel::Error, "stopped"),
        };
        note(ExportNote::Line(
            level,
            format!("{done}: {how} after {:.0} s", at.elapsed().as_secs_f64()),
        ));
    }
    let renders = ensured.map_err(|message| {
        if cancel.load(Ordering::SeqCst) {
            ExportFailure::Cancelled { message }
        } else {
            ExportFailure::Native { message }
        }
    })?;
    // Held to the end: the video plays these renders whatever changes meanwhile.
    let pinned = crate::graphics::render::pin(renders)
        .map_err(|message| ExportFailure::Native { message })?;
    if !graphics.is_empty() && rendered == 0 {
        note(ExportNote::Line(
            ExportLogLevel::Info,
            "Every graphic was rendered already".into(),
        ));
    }
    note(ExportNote::Stage(
        "Getting the sound ready (cleaning up the voice)".into(),
        None,
    ));
    let mixer = AudioMixer::new(&captured.root, &captured.document)
        .map_err(|message| ExportFailure::Io { message })?;
    note(ExportNote::Stage("Writing frames".into(), None));
    note(ExportNote::Line(
        ExportLogLevel::Info,
        format!("Writing {frames} frames"),
    ));
    let channels = if mixer.has_audio() { CHANNELS } else { 0 };
    // The video in pieces made at the same time (EXP-2), each on its own decoders, drawing and
    // encoder; the sound mixed once for the whole, beside them.
    let pieces = pieces_of(frames, captured.settings.fps);
    if pieces.len() > 1 {
        note(ExportNote::Line(
            ExportLogLevel::Info,
            format!("In {} pieces made at the same time", pieces.len()),
        ));
    }
    let leftovers = Leftovers(
        (0..pieces.len())
            .map(|i| sibling_of(&captured.temp, &format!(".piece{i}.mp4")))
            .chain([sibling_of(&captured.temp, ".audio.pcm")])
            .collect(),
    );
    let piece_files = &leftovers.0[..pieces.len()];
    let pcm_path = &leftovers.0[pieces.len()];
    let failed = AtomicBool::new(false);
    let done = std::sync::atomic::AtomicU32::new(0);
    let most_decoders = std::sync::atomic::AtomicUsize::new(0);
    let stopped = || cancel.load(Ordering::SeqCst) || failed.load(Ordering::SeqCst);
    let results: Vec<Result<(), ExportFailure>> = std::thread::scope(|scope| {
        let mut work = Vec::new();
        for (range, out) in pieces.iter().zip(piece_files) {
            let (range, pinned) = (range.clone(), &pinned.renders);
            let (failed, done, stopped) = (&failed, &done, &stopped);
            work.push(scope.spawn(move || {
                let result = write_piece(
                    captured,
                    range,
                    out,
                    graphics_quality,
                    pinned,
                    stopped,
                    done,
                );
                if result.is_err() {
                    failed.store(true, Ordering::SeqCst);
                }
                result
            }));
        }
        if channels > 0 {
            let (mixer, failed, stopped) = (&mixer, &failed, &stopped);
            work.push(scope.spawn(move || {
                let result = write_pcm(mixer, pcm_path, stopped);
                if result.is_err() {
                    failed.store(true, Ordering::SeqCst);
                }
                result
            }));
        }
        while work.iter().any(|w| !w.is_finished()) {
            on_progress(done.load(Ordering::SeqCst).min(frames), frames);
            most_decoders.fetch_max(crate::media::ffmpeg::open_decoders(), Ordering::SeqCst);
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        work.into_iter()
            .map(|w| {
                w.join().unwrap_or_else(|_| {
                    Err(ExportFailure::Native {
                        message: "A piece of the export stopped unexpectedly".into(),
                    })
                })
            })
            .collect()
    });
    if cancel.load(Ordering::SeqCst) {
        return Err(ExportFailure::Cancelled {
            message: "Export cancelled".into(),
        });
    }
    // The first real failure, not the pieces stopped because of it.
    if let Some(failure) = results
        .into_iter()
        .filter_map(Result::err)
        .find(|f| !matches!(f, ExportFailure::Cancelled { .. }))
    {
        return Err(failure);
    }
    on_progress(frames, frames);
    note(ExportNote::Line(
        ExportLogLevel::Info,
        format!(
            "At most {} decoders were open",
            most_decoders.load(Ordering::SeqCst)
        ),
    ));
    let started = std::time::Instant::now();
    crate::media::ffmpeg::join_export(
        piece_files,
        (channels > 0).then_some((pcm_path.as_path(), SAMPLE_RATE, CHANNELS)),
        &captured.temp,
    )
    .map_err(|message| ExportFailure::Native { message })?;
    drop(leftovers);
    crate::media::profile("export finish", started);
    let started = std::time::Instant::now();
    let actual_duration =
        media_duration_us(&captured.temp).map_err(|message| ExportFailure::Native { message })?;
    if !duration_matches(actual_duration, duration_us, captured.settings.fps) {
        return Err(ExportFailure::Native {
            message: format!(
                "Output duration {} differs from {}",
                actual_duration, duration_us
            ),
        });
    }
    // Two frames are decoded to check the file: as the preview decodes (in software on
    // Windows), which starts far sooner than a GPU decoder for so little.
    let check = DecodeLimit {
        max_width: captured.settings.width,
        max_height: captured.settings.height,
        max_rate: 0,
        interactive: true,
        yuv: false,
    };
    for pts in [0, frame_time_us(frames - 1, captured.settings.fps)] {
        let decoded = decode_h264_frame_limited(&captured.temp, pts, check)
            .map_err(|message| ExportFailure::Native { message })?;
        if (decoded.width, decoded.height) != (captured.settings.width, captured.settings.height) {
            return Err(ExportFailure::Native {
                message: "Output dimensions do not match settings".into(),
            });
        }
    }
    if cancel.load(Ordering::SeqCst) {
        return Err(ExportFailure::Cancelled {
            message: "Export cancelled".into(),
        });
    }
    crate::media::profile("export verify", started);
    // Windows cannot rename or delete the temp file while a decoder still has it open.
    crate::media::release_decoders();
    write_chapters(&captured.temp, &captured.document, duration_us)
        .map_err(|message| ExportFailure::Native { message })?;
    publish_output(&captured.temp, &captured.dest)?;
    temp.keep = true;
    Ok(captured.dest.clone())
}

/// Adds the document's chapters to the finished file, in place. Nothing to do without any.
fn write_chapters(temp: &Path, document: &EditDocument, duration_us: u64) -> Result<(), String> {
    let timeline = crate::chapters::timeline(&document.chapters, document);
    if timeline.is_empty() {
        return Ok(());
    }
    let side = |suffix: &str| {
        let mut name = temp.as_os_str().to_owned();
        name.push(suffix);
        PathBuf::from(name)
    };
    let metadata = side(".chapters.txt");
    let with_chapters = side(".chapters.mp4");
    let result = (|| {
        fs::write(
            &metadata,
            crate::chapters::ffmetadata(&timeline, duration_us),
        )
        .map_err(|e| e.to_string())?;
        crate::media::ffmpeg::add_chapters(temp, &metadata, &with_chapters)?;
        fs::rename(&with_chapters, temp).map_err(|e| e.to_string())
    })();
    let _ = fs::remove_file(&metadata);
    let _ = fs::remove_file(&with_chapters);
    result
}

fn publish_output(temp: &Path, dest: &Path) -> Result<(), ExportFailure> {
    if dest.exists() {
        let _ = fs::remove_file(temp);
        return Err(ExportFailure::Collision {
            message: "Export destination already exists".into(),
        });
    }
    {
        // Windows only flushes a handle opened for writing; a read-only one is "Access is denied".
        let opened = fs::OpenOptions::new().write(true).open(temp);
        let file = opened.map_err(|e| ExportFailure::Io {
            message: e.to_string(),
        })?;
        file.sync_all().map_err(|e| ExportFailure::Io {
            message: e.to_string(),
        })?;
    }
    match fs::hard_link(temp, dest) {
        Ok(()) => {
            let _ = fs::remove_file(temp);
            Ok(())
        }
        Err(_) if dest.exists() => {
            let _ = fs::remove_file(temp);
            Err(ExportFailure::Collision {
                message: "Export destination already exists".into(),
            })
        }
        Err(_err) => {
            if dest.exists() {
                let _ = fs::remove_file(temp);
                return Err(ExportFailure::Collision {
                    message: "Export destination already exists".into(),
                });
            }
            // No hard links there (exFAT, FAT32): move the file instead, never replacing one.
            match move_no_replace(temp, dest) {
                Ok(()) => Ok(()),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                    Err(ExportFailure::Collision {
                        message: "Export destination already exists".into(),
                    })
                }
                Err(error) if error.kind() == std::io::ErrorKind::Unsupported => {
                    Err(ExportFailure::Io {
                        message: _err.to_string(),
                    })
                }
                Err(error) => Err(ExportFailure::Io {
                    message: error.to_string(),
                }),
            }
        }
    }
}

/// Renames `from` to `to` on the same volume, failing with `AlreadyExists` instead of
/// replacing a file at `to`.
fn move_no_replace(from: &Path, to: &Path) -> std::io::Result<()> {
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    {
        use std::os::unix::ffi::OsStrExt;
        let c = |p: &Path| {
            std::ffi::CString::new(p.as_os_str().as_bytes())
                .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidInput, e))
        };
        let (from, to) = (c(from)?, c(to)?);
        #[cfg(target_os = "macos")]
        let done = unsafe { libc::renamex_np(from.as_ptr(), to.as_ptr(), libc::RENAME_EXCL) };
        #[cfg(target_os = "linux")]
        let done = unsafe {
            libc::renameat2(
                libc::AT_FDCWD,
                from.as_ptr(),
                libc::AT_FDCWD,
                to.as_ptr(),
                libc::RENAME_NOREPLACE,
            )
        };
        if done == 0 {
            Ok(())
        } else {
            Err(std::io::Error::last_os_error())
        }
    }
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::Storage::FileSystem::{MoveFileExW, MOVEFILE_WRITE_THROUGH};
        let wide = |p: &Path| {
            p.as_os_str()
                .encode_wide()
                .chain(Some(0))
                .collect::<Vec<u16>>()
        };
        let (from, to) = (wide(from), wide(to));
        // Without MOVEFILE_REPLACE_EXISTING an existing `to` fails as ERROR_ALREADY_EXISTS.
        if unsafe { MoveFileExW(from.as_ptr(), to.as_ptr(), MOVEFILE_WRITE_THROUGH) } != 0 {
            Ok(())
        } else {
            Err(std::io::Error::last_os_error())
        }
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
    {
        let _ = (from, to);
        Err(std::io::ErrorKind::Unsupported.into())
    }
}

#[cfg(test)]
mod tests {
    thread_local! {
        /// Makes this thread's exports in this many pieces, whatever their length.
        pub(super) static FORCE_PIECES: std::cell::Cell<Option<u32>> = const { std::cell::Cell::new(None) };
    }

    /// The recorder starts a new file every 55 s, a frame or two after the last: the camera
    /// keeps its picture there, and still leaves when it really was off.
    #[test]
    fn a_camera_keeps_its_picture_between_two_files() {
        let segment = |start_us: u64, end_us: u64| crate::project::reader::SegmentSummary {
            track_id: "webcam".into(),
            relative_path: format!("{start_us}.mp4"),
            start_us,
            end_us,
            size_bytes: 1,
            media_timescale: 60_000,
            media_start_value: 0,
            host_anchor_us: start_us as i64,
            is_keyframe_start: Some(true),
            available: true,
        };
        let segments = [
            segment(30_196, 55_076_596),
            segment(55_123_782, 110_154_082),
            segment(120_000_000, 130_000_000),
        ];
        let at = |us| across_seam(&segments, us).map(|(s, time)| (s.start_us, time));
        assert_eq!(at(0), Some((30_196, 30_196)));
        assert_eq!(at(55_076_596), Some((30_196, 55_076_595)));
        assert_eq!(at(55_123_781), Some((30_196, 55_076_595)));
        assert_eq!(at(115_000_000), None, "the camera was off");
        assert_eq!(at(130_000_000), None, "the camera ended");
    }

    #[test]
    fn a_destination_folder_gets_the_file_name_and_a_bare_name_its_extension() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().display().to_string();
        let to = |d: &str, ext| super::destination_in(d, "My video", ext);
        assert_eq!(to(&folder, "mp4"), dir.path().join("My video.mp4"));
        assert_eq!(to(&folder, "srt"), dir.path().join("My video.srt"));
        assert_eq!(
            to(&format!("{folder}/take"), "mp4"),
            dir.path().join("take.mp4")
        );
        assert_eq!(
            to(&format!("{folder}/take.mov"), "mp4"),
            dir.path().join("take.mov")
        );
    }

    use super::*;
    use crate::media::decode_h264_frame;

    #[test]
    fn a_whole_last_frame_is_not_a_wrong_duration() {
        // 1.01 s at 10 fps is 11 whole frames: 1.10 s of picture.
        assert_eq!(frame_count(1_010_000, 10).unwrap(), 11);
        assert!(duration_matches(1_100_000, 1_010_000, 10));
        assert!(duration_matches(1_010_000, 1_010_000, 60));
        // More than a frame (or the audio slack) off is still wrong.
        assert!(!duration_matches(1_200_000, 1_010_000, 10));
        assert!(!duration_matches(1_100_000, 1_010_000, 30));
    }

    #[test]
    fn the_hard_link_fallback_moves_without_replacing() {
        let dir = tempfile::tempdir().unwrap();
        let (temp, dest) = (dir.path().join("a.tmp"), dir.path().join("a.mp4"));
        fs::write(&temp, b"new").unwrap();
        move_no_replace(&temp, &dest).unwrap();
        assert!(!temp.exists());
        assert_eq!(fs::read(&dest).unwrap(), b"new");

        fs::write(&temp, b"newer").unwrap();
        let error = move_no_replace(&temp, &dest).unwrap_err();
        assert_eq!(error.kind(), std::io::ErrorKind::AlreadyExists);
        assert_eq!(fs::read(&dest).unwrap(), b"new");
        assert!(temp.exists());
    }

    #[test]
    fn rejects_prores_and_odd_dimensions() {
        let mut settings = ExportSettings::default();
        settings.video_codec = "prores".into();
        assert!(matches!(
            validate_settings(&settings),
            Err(ExportFailure::InvalidSettings { .. })
        ));
        settings.video_codec = "h264".into();
        settings.width = 63;
        assert!(matches!(
            validate_settings(&settings),
            Err(ExportFailure::InvalidSettings { .. })
        ));
    }

    #[test]
    fn quality_defaults_to_high_and_bitrate_is_bounded() {
        let settings: ExportSettings = serde_json::from_value(serde_json::json!({
            "videoCodec": "h264", "audioCodec": "aac", "width": 1920, "height": 1080, "fps": 30
        }))
        .unwrap();
        assert_eq!(
            settings.rate_control(),
            RateControl::Quality(VideoQuality::High)
        );
        let custom: ExportSettings = serde_json::from_value(serde_json::json!({
            "videoCodec": "h264", "audioCodec": "aac", "width": 1920, "height": 1080, "fps": 60,
            "quality": "max", "bitrateKbps": 24000
        }))
        .unwrap();
        assert_eq!(custom.rate_control(), RateControl::Bitrate(24_000_000));
        assert!(validate_settings(&custom).is_ok());
        for kbps in [MIN_BITRATE_KBPS - 1, MAX_BITRATE_KBPS + 1] {
            let settings = ExportSettings {
                bitrate_kbps: Some(kbps),
                ..ExportSettings::default()
            };
            assert!(matches!(
                validate_settings(&settings),
                Err(ExportFailure::InvalidSettings { .. })
            ));
        }
    }

    #[test]
    fn export_decode_limit_is_twice_the_output() {
        let limit = export_decode_limit(1920, 1080, 30);
        assert_eq!(
            (limit.max_width, limit.max_height, limit.max_rate),
            (3840, 2160, 30)
        );
    }

    #[test]
    fn exclusive_end_is_not_an_output_sample() {
        assert_eq!(frame_count(200_000, 10).unwrap(), 2);
        assert_eq!(frame_count(250_000, 10).unwrap(), 3);
        assert_eq!(frame_count(1, 30).unwrap(), 1);
        assert!(frame_count(u64::MAX, 60).is_err());
        assert_eq!(frame_time_us(0, 10), 0);
        assert_eq!(frame_time_us(1, 10), 100_000);
        assert!(frame_time_us(2, 10) >= 200_000);
    }

    /// A `.aero` recording with two seconds of 64x64 screen video, whose grey level steps up
    /// every 100ms, and a mic track. Returns the recording folder.
    fn screen_and_mic_project(dir: &Path) -> PathBuf {
        project_with_tracks(dir, false)
    }

    /// The screen (grey ramp) and mic recording, plus a solid red webcam when `webcam` is set.
    fn project_with_tracks(dir: &Path, webcam: bool) -> PathBuf {
        let red = || {
            (0..20)
                .map(|_| VideoFrame::solid(64, 64, 0, 0, 255, 0).unwrap())
                .collect()
        };
        project_with_camera(dir, webcam.then(red))
    }

    /// A 2 s recording of a screen, a microphone and, given its pictures (10 fps), a camera.
    fn project_with_camera(dir: &Path, webcam: Option<Vec<VideoFrame>>) -> PathBuf {
        use crate::fixtures::{generate_pcm16_wav, TestProject};
        use crate::project::manifest::{TrackDescriptor, TrackType};
        use crate::project::JournalRecord;
        let mut bundle = TestProject::create(dir, "export");
        let root = bundle.root_path().to_path_buf();
        let frames: Vec<VideoFrame> = (0..20u8)
            .map(|i| VideoFrame::solid(64, 64, 10 + i * 12, 10 + i * 12, 10 + i * 12, 0).unwrap())
            .collect();
        let screen_path = root.join("media/screen/000001.mp4");
        crate::media::ffmpeg::encode_bgra_mp4(&screen_path, &frames, 10).unwrap();
        let wav = generate_pcm16_wav(48_000, 1, &vec![8_000i16; 96_000]);
        fs::write(root.join("media/mic/000001.wav"), &wav).unwrap();
        let mut tracks = vec![(
            "screen",
            TrackType::Screen,
            "h264",
            "media/screen/000001.mp4",
            10,
        )];
        if let Some(pictures) = webcam {
            let path = root.join("media/webcam/000001.mp4");
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            crate::media::ffmpeg::encode_bgra_mp4(&path, &pictures, 10).unwrap();
            tracks.push((
                "webcam",
                TrackType::Webcam,
                "h264",
                "media/webcam/000001.mp4",
                10,
            ));
        }
        tracks.push((
            "mic",
            TrackType::MicAudio,
            "pcm",
            "media/mic/000001.wav",
            48_000,
        ));
        for (id, track_type, codec, path, timescale) in tracks {
            let audio = track_type == TrackType::MicAudio;
            bundle.manifest_mut().tracks.push(TrackDescriptor {
                id: id.into(),
                track_type,
                codec: codec.into(),
                relative_path: path.into(),
                width: (!audio).then_some(64),
                height: (!audio).then_some(64),
                fps: (!audio).then_some(10),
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
                end_us: 2_000_000,
                size_bytes: fs::metadata(root.join(path)).unwrap().len(),
                is_keyframe_start: true,
                media_timescale: timescale,
                media_start_value: 0,
                host_anchor_us: 0,
            });
        }
        bundle.manifest_mut().duration_us = 2_000_000;
        bundle.manifest_mut().active_duration_us = 2_000_000;
        bundle.save_manifest();
        drop(bundle);

        root
    }

    /// A recording opened as a new project, the way the app makes one.
    fn opened(recording: &Path) -> (PathBuf, crate::project::ProjectReader) {
        let parent = recording.parent().unwrap().join("projects");
        let folder =
            crate::project::folder::create_project_folder(&parent, "Edit", Some(recording))
                .unwrap();
        let reader = crate::project::ProjectReader::open(&folder).unwrap();
        (folder, reader)
    }

    fn edit(reader: &mut crate::project::ProjectReader, edit: crate::sequence::edit::SequenceEdit) {
        let revision = reader.summary.revision;
        reader
            .edit_sequence(revision, &edit, None)
            .unwrap_or_else(|e| panic!("{edit:?}: {e}"));
    }

    /// Source 0.5 s to 1.2 s cut out of every track.
    fn cut_project(dir: &Path) -> (PathBuf, crate::project::ProjectReader) {
        let (folder, mut reader) = opened(&screen_and_mic_project(dir));
        reader.ripple_cuts(0, &[(500_000, 1_200_000)]).unwrap();
        (folder, reader)
    }

    /// The source 1.2 s to 2.0 s set first, then 0 to 0.5 s.
    fn reordered_project(dir: &Path) -> (PathBuf, crate::project::ProjectReader) {
        let (folder, mut reader) = cut_project(dir);
        let second = reader.summary.sequence.tracks[0].clips[1].id.clone();
        edit(
            &mut reader,
            crate::sequence::edit::SequenceEdit::MoveClips {
                clip_ids: vec![second],
                delta_us: -500_000,
                track_id: None,
                anchor_id: None,
            },
        );
        (folder, reader)
    }

    fn track_id(reader: &crate::project::ProjectReader, number: &str) -> String {
        let sequence = &reader.summary.sequence;
        sequence
            .tracks
            .iter()
            .find(|t| sequence.number(&t.id).as_deref() == Some(number))
            .unwrap()
            .id
            .clone()
    }

    fn red_video_with_tone(path: &Path, seconds: f64) {
        let status = std::process::Command::new(crate::media::ffmpeg::ffmpeg_path().unwrap())
            .args(["-v", "error", "-y", "-f", "lavfi", "-i"])
            .arg(format!("color=c=red:s=64x36:r=30:d={seconds}"))
            .args(["-f", "lavfi", "-i"])
            .arg(format!(
                "sine=frequency=440:sample_rate=48000:duration={seconds}"
            ))
            .args([
                "-c:v",
                "libx264",
                "-pix_fmt",
                "yuv420p",
                "-c:a",
                "aac",
                "-shortest",
            ])
            .arg(path)
            .status()
            .unwrap();
        assert!(status.success());
    }

    fn blue_png(path: &Path) {
        image::RgbaImage::from_pixel(32, 18, image::Rgba([0, 0, 255, 255]))
            .save(path)
            .unwrap();
    }

    fn small() -> ExportSettings {
        ExportSettings {
            width: 320,
            height: 180,
            fps: 30,
            ..ExportSettings::default()
        }
    }

    fn export(root: &Path, document: EditDocument, settings: ExportSettings) -> PathBuf {
        let mut owner = ExportOwner::new();
        let captured = prepare_job(root, "export", document, settings, &mut owner)
            .unwrap_or_else(|status| panic!("prepare failed: {:?}", status.failure));
        run_export(
            &captured,
            &AtomicBool::new(false),
            |_, _| {},
            &EncoderGate::new(),
        )
        .unwrap_or_else(|failure| panic!("export failed: {failure:?}"))
    }

    /// Video tracks over the recording: a higher track draws over a lower one, a hidden track
    /// draws nothing, and a clip's sound plays unless its track is muted.
    #[test]
    #[cfg_attr(
        not(target_os = "macos"),
        ignore = "needs a GPU adapter and FFmpeg; run with --ignored on a machine that has them"
    )]
    fn gpu_overlay_tracks_draw_in_order_and_play_their_sound() {
        use crate::sequence::edit::SequenceEdit;
        use crate::sequence::{SourceRange, TrackKind};
        let dir = tempfile::tempdir().unwrap();
        let (root, mut reader) = opened(&screen_and_mic_project(dir.path()));
        let png = dir.path().join("blue.png");
        blue_png(&png);
        let clip = dir.path().join("red.mp4");
        red_video_with_tone(&clip, 1.0);
        let summary = reader.import_media(0, &[png, clip]).unwrap();
        let (image_id, video_id) = (summary.assets[1].id.clone(), summary.assets[2].id.clone());
        edit(
            &mut reader,
            SequenceEdit::AddTrack {
                track_kind: TrackKind::Video,
            },
        );
        edit(
            &mut reader,
            SequenceEdit::AddTrack {
                track_kind: TrackKind::Video,
            },
        );
        // The red video on V2 from 0.2 s, the blue image on V3 from 0.6 s to 1.4 s.
        let (v2, v3) = (track_id(&reader, "V2"), track_id(&reader, "V3"));
        edit(
            &mut reader,
            SequenceEdit::PlaceAsset {
                asset_id: video_id.clone(),
                at_us: 200_000,
                track_id: Some(v2),
                streams: vec![],
                range: None,
            },
        );
        edit(
            &mut reader,
            SequenceEdit::PlaceAsset {
                asset_id: image_id,
                at_us: 600_000,
                track_id: Some(v3.clone()),
                streams: vec![],
                range: Some(SourceRange {
                    start_us: 0,
                    end_us: 800_000,
                }),
            },
        );
        // Nothing was pushed along: 2 s of recording.
        assert_eq!(reader.summary.duration_us, 2_000_000);
        let mut document = reader.history().current.clone();
        if std::env::var("NOCURSOR").is_ok() {
            document.layout.cursor_visible = false;
        }
        let colour = |document: &EditDocument, t: u64| {
            let mut evaluator =
                SceneEvaluator::new(root.clone(), document.clone(), 320, 180).unwrap();
            let frame = evaluator.preview_at(t).unwrap();
            let i = ((90 * frame.stride) + 160 * 4) as usize;
            (frame.data[i], frame.data[i + 2])
        };
        let (b, r) = colour(&document, 100_000);
        assert!(b < 120 && r < 120, "recording first, got b{b} r{r}");
        let (b, r) = colour(&document, 400_000);
        assert!(r > 180 && b < 80, "the V2 video covers it, got b{b} r{r}");
        let (b, r) = colour(&document, 700_000);
        assert!(b > 180 && r < 80, "the V3 image is on top, got b{b} r{r}");
        let mut hidden = document.clone();
        let index = hidden
            .sequence
            .tracks
            .iter()
            .position(|t| t.id == v3)
            .unwrap();
        hidden.sequence.tracks[index].hidden = true;
        let (b, r) = colour(&hidden, 700_000);
        assert!(
            r > 180 && b < 80,
            "with V3 hidden the video shows, got b{b} r{r}"
        );

        let frame = 400_000 * SAMPLE_RATE as u64 / 1_000_000;
        let with_sound = AudioMixer::new(&root, &document)
            .unwrap()
            .read_frames(frame, 480)
            .unwrap();
        let mut muted = document.clone();
        let (sound_track, _) = muted
            .sequence
            .clips()
            .find(|(_, c)| c.asset == video_id && c.stream == "sound0")
            .unwrap();
        let sound_track = sound_track.id.clone();
        for track in &mut muted.sequence.tracks {
            if track.id == sound_track {
                track.muted = true;
            }
        }
        let without = AudioMixer::new(&root, &muted)
            .unwrap()
            .read_frames(frame, 480)
            .unwrap();
        let spread = |pcm: &[i16]| {
            let (lo, hi) = pcm
                .iter()
                .fold((i16::MAX, i16::MIN), |(lo, hi), &s| (lo.min(s), hi.max(s)));
            hi as i32 - lo as i32
        };
        assert!(
            spread(&with_sound) > 2_000,
            "the clip's tone plays over the recording"
        );
        assert!(spread(&without) < 200, "a muted track is silent");

        // Exported too: the frame at 0.4 s is the video's red.
        let output = export(&root, document, small());
        let frame = decode_h264_frame(&output, 450_000).unwrap();
        let i = ((90 * frame.stride) + 160 * 4) as usize;
        assert!(
            frame.data[i + 2] > 180 && frame.data[i] < 80,
            "export shows the video over the recording"
        );
        crate::media::release_decoders();
    }

    /// A project with no recording: made from imported media only, it previews and exports.
    #[test]
    #[cfg_attr(
        not(target_os = "macos"),
        ignore = "needs a GPU adapter and FFmpeg; run with --ignored on a machine that has them"
    )]
    fn gpu_project_without_a_recording_previews_and_exports() {
        use crate::project::reader::ProjectReader;
        use crate::sequence::edit::SequenceEdit;
        let dir = tempfile::tempdir().unwrap();
        let folder =
            crate::project::folder::create_project_folder(dir.path(), "Slides", None).unwrap();
        let png = dir.path().join("card.png");
        blue_png(&png);
        let mut reader = ProjectReader::open(&folder).unwrap();
        let id = reader.import_media(0, &[png]).unwrap().assets[0].id.clone();
        edit(
            &mut reader,
            SequenceEdit::PlaceAsset {
                asset_id: id,
                at_us: 0,
                track_id: None,
                streams: vec![],
                range: Some(crate::sequence::SourceRange {
                    start_us: 0,
                    end_us: 1_000_000,
                }),
            },
        );
        let document = reader.history().current.clone();
        let mut evaluator =
            SceneEvaluator::new(folder.clone(), document.clone(), 320, 180).unwrap();
        let frame = evaluator.preview_at(500_000).unwrap();
        let i = ((90 * frame.stride) + 160 * 4) as usize;
        assert!(
            frame.data[i] > 180 && frame.data[i + 2] < 80,
            "the card is blue"
        );
        let output = export(&folder, document, small());
        let duration = media_duration_us(&output).unwrap();
        assert!(
            duration.abs_diff(1_000_000) <= AUDIO_DURATION_SLACK_US + 40_000,
            "duration {duration}"
        );
        let frame = decode_h264_frame(&output, 500_000).unwrap();
        let i = ((90 * frame.stride) + 160 * 4) as usize;
        assert!(
            frame.data[i] > 180 && frame.data[i + 2] < 80,
            "export shows the card"
        );
        crate::media::release_decoders();
    }

    /// A recording imported into an empty project is an asset like the project's own: its
    /// screen on V1, its camera in the bubble, its microphone as sound, its zoom on its clock.
    #[test]
    #[cfg_attr(
        not(target_os = "macos"),
        ignore = "needs a GPU adapter and FFmpeg; run with --ignored on a machine that has them"
    )]
    fn gpu_imported_recording_plays_with_its_camera_sound_and_zoom() {
        use crate::project::reader::ProjectReader;
        use crate::sequence::edit::SequenceEdit;
        use crate::sequence::{AssetKind, Role};
        let dir = tempfile::tempdir().unwrap();
        let recording = project_with_tracks(&dir.path().join("rec"), true);
        let folder =
            crate::project::folder::create_project_folder(dir.path(), "Joined", None).unwrap();
        let mut reader = ProjectReader::open(&folder).unwrap();
        let summary = reader.import_media(0, &[recording.clone()]).unwrap();
        let asset = summary.assets[0].clone();
        assert_eq!(asset.kind, AssetKind::Recording);
        let roles: Vec<_> = asset
            .streams
            .iter()
            .map(|s| (s.id.as_str(), s.role))
            .collect();
        assert_eq!(
            roles,
            vec![
                ("screen", Role::Screen),
                ("webcam", Role::Webcam),
                ("mic", Role::Mic)
            ]
        );
        edit(
            &mut reader,
            SequenceEdit::PlaceAsset {
                asset_id: asset.id.clone(),
                at_us: 0,
                track_id: None,
                streams: vec![],
                range: Some(crate::sequence::SourceRange {
                    start_us: 0,
                    end_us: 1_000_000,
                }),
            },
        );
        // A zoom drawn over the clip is on the recording's clock.
        let revision = reader.summary.revision;
        reader
            .add_manual_zoom(revision, 100_000, 900_000, 0.25, 0.25, 2.0)
            .unwrap();
        let document = reader.history().current.clone();
        assert_eq!(document.zooms[0].media.as_deref(), Some(asset.id.as_str()));
        assert!(!reader.summary.zooms[0].edited_ranges.is_empty());
        let mixer = AudioMixer::new(&folder, &document).unwrap();
        assert!(
            mixer.has_audio(),
            "its microphone plays from its own folder"
        );

        let mut layout_only = document.clone();
        layout_only.zooms.clear();
        let evaluator = SceneEvaluator::new(folder.clone(), layout_only, 320, 180).unwrap();
        let scene = evaluator.scene_at(500_000).unwrap();
        assert!(
            scene
                .layers
                .iter()
                .any(|l| l.role == crate::render::LayerRole::Screen),
            "the recording's screen is on V1"
        );
        assert!(
            scene
                .layers
                .iter()
                .any(|l| l.role == crate::render::LayerRole::Webcam),
            "its camera is in the bubble"
        );
        let zoomed = SceneEvaluator::new(folder.clone(), document, 320, 180)
            .unwrap()
            .scene_at(500_000)
            .unwrap();
        let screen = zoomed
            .layers
            .iter()
            .find(|l| l.role == crate::render::LayerRole::Screen)
            .unwrap();
        assert!(
            screen.uv_w < 0.9,
            "its zoom crops into the screen: {}",
            screen.uv_w
        );
        crate::media::release_decoders();
    }

    /// Imported media on V1: an image and a video with sound inserted between parts of the
    /// recording (magnetic pushes the rest along), in preview and export.
    #[test]
    #[cfg_attr(
        not(target_os = "macos"),
        ignore = "needs a GPU adapter and FFmpeg; run with --ignored on a machine that has them"
    )]
    fn gpu_export_plays_imported_media_between_recording_clips() {
        use crate::sequence::edit::SequenceEdit;
        let dir = tempfile::tempdir().unwrap();
        let (root, mut reader) = opened(&screen_and_mic_project(dir.path()));
        let png = dir.path().join("blue.png");
        blue_png(&png);
        let clip = dir.path().join("red.mp4");
        red_video_with_tone(&clip, 0.6);
        let summary = reader.import_media(0, &[png, clip]).unwrap();
        assert_eq!(summary.assets.len(), 3);
        let image_id = summary.assets[1].id.clone();
        let video = summary.assets[2].clone();
        assert!(
            video.streams.iter().any(|s| s.audio_path.is_some()),
            "the video's sound was extracted"
        );
        let v1 = track_id(&reader, "V1");
        edit(
            &mut reader,
            SequenceEdit::PlaceAsset {
                asset_id: video.id.clone(),
                at_us: 500_000,
                track_id: Some(v1.clone()),
                streams: vec![],
                range: None,
            },
        );
        edit(
            &mut reader,
            SequenceEdit::PlaceAsset {
                asset_id: image_id,
                at_us: 500_000 + video.duration_us,
                track_id: Some(v1),
                streams: vec![],
                range: Some(crate::sequence::SourceRange {
                    start_us: 0,
                    end_us: 1_000_000,
                }),
            },
        );
        let total = 2_000_000 + video.duration_us + 1_000_000;
        assert_eq!(reader.summary.duration_us, total);

        let document = reader.history().current.clone();
        let mut evaluator = SceneEvaluator::new(root.clone(), document.clone(), 320, 180).unwrap();
        let preview = evaluator
            .preview_at(500_000 + video.duration_us + 200_000)
            .unwrap();
        let centre = ((90 * preview.stride) + 160 * 4) as usize;
        assert!(
            preview.data[centre] > 200 && preview.data[centre + 2] < 60,
            "image clip is blue"
        );
        let mixer = AudioMixer::new(&root, &document).unwrap();
        assert!(mixer.has_audio());
        let frame = (500_000 + 300_000) as u64 * SAMPLE_RATE as u64 / 1_000_000;
        let tone = mixer.read_frames(frame, 480).unwrap();
        assert!(
            tone.iter().any(|&s| s.unsigned_abs() > 1_000),
            "the imported clip's tone plays"
        );

        let output = export(&root, document, small());
        let duration = media_duration_us(&output).unwrap();
        assert!(
            duration.abs_diff(total) <= AUDIO_DURATION_SLACK_US + 40_000,
            "duration {duration}"
        );
        let at = |t: u64| {
            let frame = decode_h264_frame(&output, t).unwrap();
            let i = ((90 * frame.stride) + 160 * 4) as usize;
            (frame.data[i], frame.data[i + 1], frame.data[i + 2])
        };
        let (b, _, r) = at(800_000);
        assert!(r > 180 && b < 80, "video clip is red, got b{b} r{r}");
        let (b, _, r) = at(500_000 + video.duration_us + 500_000);
        assert!(b > 180 && r < 80, "image clip is blue, got b{b} r{r}");
        crate::media::release_decoders();
    }

    /// Chapters land in the MP4 in playback order, from 0, with cut ones left out.
    #[test]
    #[cfg_attr(
        not(target_os = "macos"),
        ignore = "needs a GPU adapter and FFmpeg; run with --ignored on a machine that has them"
    )]
    fn gpu_export_writes_chapters_in_playback_order() {
        use crate::chapters::Chapter;
        use std::process::Command;

        let dir = tempfile::tempdir().unwrap();
        // Source 1.0 s to 2.0 s first, then 0 to 0.6 s.
        let (root, mut reader) = opened(&screen_and_mic_project(dir.path()));
        reader.ripple_cuts(0, &[(600_000, 1_000_000)]).unwrap();
        let second = reader.summary.sequence.tracks[0].clips[1].id.clone();
        edit(
            &mut reader,
            crate::sequence::edit::SequenceEdit::MoveClips {
                clip_ids: vec![second],
                delta_us: -600_000,
                track_id: None,
                anchor_id: None,
            },
        );
        let mut document = reader.history().current.clone();
        let chapter = |id: &str, source_us: u64, title: &str| Chapter {
            id: id.into(),
            source_us,
            title: title.into(),
            media: None,
            edited_us: None,
        };
        document.chapters = vec![
            chapter("a", 100_000, "Intro; part=1"),
            chapter("b", 800_000, "Cut away"),
            chapter("c", 1_200_000, "Main"),
        ];
        let output = export(&root, document, small());
        let read = Command::new(crate::media::ffmpeg::ffmpeg_path().unwrap())
            .args(["-v", "error", "-i"])
            .arg(&output)
            .args(["-f", "ffmetadata", "-"])
            .output()
            .unwrap();
        assert!(read.status.success());
        let text = String::from_utf8_lossy(&read.stdout);
        let titles: Vec<&str> = text
            .lines()
            .filter_map(|l| l.strip_prefix("title="))
            .collect();
        // "Main" plays first (from 0); "Intro" starts after the 1 s clip; "Cut away" is gone.
        assert_eq!(titles, vec!["Main", "Intro\\; part\\=1"], "{text}");
        let starts: Vec<&str> = text
            .lines()
            .filter_map(|l| l.strip_prefix("START="))
            .collect();
        assert_eq!(starts.len(), 2, "{text}");
        assert_eq!(starts[0], "0");
        // The second chapter starts at 1.1 s (1.0 s clip + 0.1 s into the next one).
        // FFmpeg may rewrite the timebase (macOS writes 1/48000, the audio track's), so read
        // the one it reports.
        let timebase: f64 = text
            .lines()
            .find_map(|l| l.strip_prefix("TIMEBASE=1/"))
            .unwrap_or_else(|| panic!("no timebase in {text}"))
            .parse()
            .unwrap();
        let second_s = starts[1].parse::<f64>().unwrap() / timebase;
        assert!((second_s - 1.1).abs() < 0.01, "{text}");
        assert!(media_duration_us(&output).unwrap() > 1_500_000);
        assert!(decode_h264_frame(&output, 0).is_ok(), "video still decodes");
        crate::media::release_decoders();
    }

    /// A short exports as a 9:16 split-screen video of just its stretch of the edit: the
    /// camera across the top, the screen below.
    #[test]
    #[cfg_attr(
        not(target_os = "macos"),
        ignore = "needs a GPU adapter and FFmpeg; run with --ignored on a machine that has them"
    )]
    fn gpu_export_renders_a_short_as_a_split_vertical_clip() {
        use crate::shorts::{short_document, Short, ShortLayout};

        let dir = tempfile::tempdir().unwrap();
        let (root, reader) = opened(&project_with_tracks(dir.path(), true));
        let base = reader.history().current.clone();
        let short = Short {
            id: "s".into(),
            title: "Short".into(),
            source_start_us: 300_000,
            source_end_us: 1_200_000,
            reason: String::new(),
            layout: ShortLayout::default(),
            layouts: crate::layouts::LayoutTrack::for_short(),
            media: None,
            edit: None,
            take: None,
            caption_marks: Default::default(),
            idea: String::new(),
            pieces: Vec::new(),
            length_us: None,
            edited_start_us: None,
            edited_end_us: None,
            versions: Vec::new(),
            palette: None,
        };
        // Real shorts are at least 3 s; this fixture is 2 s, so build the document by hand.
        assert!(short_document(&base, &short, false).is_err());
        let mut document = base.clone();
        document.sequence =
            crate::shorts::slice_sequence(&base.sequence, &base.assets, 300_000, 1_200_000);
        document.layout.aspect_ratio = "9:16".into();
        document.short_layout = Some(short.layout.clone());
        document.layouts = short.layouts.clone();

        // Standard sizes are reshaped to the canvas: 720p becomes 720x1280.
        let output = export(
            &root,
            document,
            ExportSettings {
                width: 1280,
                height: 720,
                fps: 30,
                ..ExportSettings::default()
            },
        );
        let frame = decode_h264_frame(&output, 100_000).unwrap();
        assert_eq!((frame.width, frame.height), (720, 1280));
        let pixel = |y: u32| {
            let i = (y * frame.stride + 360 * 4) as usize;
            (frame.data[i], frame.data[i + 1], frame.data[i + 2])
        };
        // The camera takes the top 35% (448 px): red.
        let (b, g, r) = pixel(200);
        assert!(
            r > 180 && g < 70 && b < 70,
            "camera band is red, got b{b} g{g} r{r}"
        );
        // The screen fills the rest: grey, not red, not the black background.
        let (b, g, r) = pixel(900);
        assert!(
            r.abs_diff(b) < 30 && r.abs_diff(g) < 30 && r > 20,
            "screen band is grey, got b{b} g{g} r{r}"
        );
        let duration = media_duration_us(&output).unwrap();
        assert!(
            duration.abs_diff(900_000) <= AUDIO_DURATION_SLACK_US + 40_000,
            "duration {duration}"
        );
        crate::media::release_decoders();
    }

    /// Export with the clips reordered: the later recording plays first.
    #[test]
    #[cfg_attr(
        not(target_os = "macos"),
        ignore = "needs a GPU adapter and FFmpeg; run with --ignored on a machine that has them"
    )]
    fn gpu_export_plays_reordered_clips_in_timeline_order() {
        let dir = tempfile::tempdir().unwrap();
        let (root, reader) = reordered_project(dir.path());
        let output = export(&root, reader.history().current.clone(), small());
        let duration = media_duration_us(&output).unwrap();
        assert!(
            duration.abs_diff(1_300_000) <= AUDIO_DURATION_SLACK_US,
            "duration {duration}"
        );
        // The screen fixture is 10 fps with level 10 + 12 * frame.
        let level_at = |t: u64| {
            let frame = decode_h264_frame(&output, t).unwrap();
            frame.data[((90 * frame.stride) + 160 * 4) as usize + 1]
        };
        let first = level_at(150_000);
        assert!(
            first.abs_diff(10 + 12 * 13) <= 14,
            "opens on source 1.35s, got {first}"
        );
        let later = level_at(1_050_000);
        assert!(
            later.abs_diff(10 + 12 * 2) <= 14,
            "then source 0.25s, got {later}"
        );
        crate::media::release_decoders();
    }

    /// Full export of a recording project with a cut: decode, composite, encode, mux.
    #[test]
    #[cfg_attr(
        not(target_os = "macos"),
        ignore = "needs a GPU adapter and FFmpeg; run with --ignored on a machine that has them"
    )]
    fn gpu_export_writes_a_playable_mp4_across_a_cut() {
        let dir = tempfile::tempdir().unwrap();
        let (root, reader) = cut_project(dir.path());
        let output = export(&root, reader.history().current.clone(), small());
        assert!(output.is_file());
        let duration = media_duration_us(&output).unwrap();
        assert!(
            duration.abs_diff(1_300_000) <= AUDIO_DURATION_SLACK_US,
            "duration {duration}"
        );
        let leftovers: Vec<_> = fs::read_dir(output.parent().unwrap())
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|name| name.contains("partial"))
            .collect();
        assert!(
            leftovers.is_empty(),
            "temp files left behind: {leftovers:?}"
        );
        // Just after the cut the screen shows source frame 12, not frame 5.
        let after_cut = decode_h264_frame(&output, 550_000).unwrap();
        assert_eq!((after_cut.width, after_cut.height), (320, 180));
        let centre = ((90 * after_cut.stride) + 160 * 4) as usize;
        let level = after_cut.data[centre + 1];
        let expected = 10 + 12 * 12;
        assert!(
            level.abs_diff(expected) <= 14,
            "level {level} after the cut, expected about {expected}"
        );
        crate::media::release_decoders();
    }

    /// An export in pieces has the frames and the sound of one made whole (EXP-2).
    #[test]
    #[cfg_attr(
        not(target_os = "macos"),
        ignore = "needs a GPU adapter and FFmpeg; run with --ignored on a machine that has them"
    )]
    fn gpu_an_export_in_pieces_has_the_frames_of_one_made_whole() {
        let dir = tempfile::tempdir().unwrap();
        let (root, mut reader) = opened(&project_with_tracks(dir.path(), true));
        reader.ripple_cuts(0, &[(500_000, 1_200_000)]).unwrap();
        let document = reader.history().current.clone();
        let made = |pieces: u32, name: &str| {
            FORCE_PIECES.with(|n| n.set(Some(pieces)));
            let out = export(&root, document.clone(), small());
            FORCE_PIECES.with(|n| n.set(None));
            let kept = dir.path().join(name);
            fs::rename(&out, &kept).unwrap();
            crate::media::release_decoders();
            kept
        };
        let whole = made(1, "whole.mp4");
        let pieces = made(3, "pieces.mp4");
        assert_eq!(pieces_of(39, 30).len(), 1, "a short export stays whole");
        assert_eq!(pieces_of(1800, 30), vec![0..900, 900..1800]);
        assert_eq!(
            media_duration_us(&pieces).unwrap(),
            media_duration_us(&whole).unwrap()
        );
        let count = |path: &Path| {
            let out = std::process::Command::new(crate::media::ffmpeg::ffprobe_path().unwrap())
                .args(["-v", "error", "-count_frames", "-select_streams", "v:0"])
                .args(["-show_entries", "stream=nb_read_frames", "-of", "csv=p=0"])
                .arg(path)
                .output()
                .unwrap();
            String::from_utf8_lossy(&out.stdout).trim().to_string()
        };
        assert_eq!(count(&pieces), count(&whole));
        let leftovers: Vec<_> = fs::read_dir(dir.path().join("projects"))
            .unwrap()
            .flat_map(|e| fs::read_dir(e.unwrap().path()).into_iter().flatten())
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|n| n.contains(".piece") || n.contains(".pcm"))
            .collect();
        assert!(leftovers.is_empty(), "{leftovers:?}");
        // Every frame shows the same picture, give or take the encoder.
        for index in 0..39u32 {
            let at = frame_time_us(index, 30);
            let (a, b) = (
                crate::media::ffmpeg::decode_bgra(&whole, at).unwrap(),
                crate::media::ffmpeg::decode_bgra(&pieces, at).unwrap(),
            );
            let diff = a
                .data
                .iter()
                .zip(b.data.iter())
                .map(|(x, y)| x.abs_diff(*y) as u64)
                .sum::<u64>() as f64
                / a.data.len() as f64;
            assert!(diff < 2.0, "frame {index}: {diff:.2} apart on average");
        }
        crate::media::release_decoders();
    }

    /// Times an export of a long video whole and in pieces:
    /// `AEROEDITS_PIECES_PROBE=<seconds> cargo test --lib pieces_probe -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn pieces_probe() {
        use crate::sequence::edit::SequenceEdit;
        let Ok(seconds) = std::env::var("AEROEDITS_PIECES_PROBE") else {
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let (root, mut reader) = opened(&screen_and_mic_project(dir.path()));
        let video = dir.path().join("long.mp4");
        let status = std::process::Command::new(crate::media::ffmpeg::ffmpeg_path().unwrap())
            .args(["-v", "error", "-y", "-f", "lavfi", "-i"])
            .arg(format!("testsrc2=size=1280x720:rate=30:duration={seconds}"))
            .args(["-f", "lavfi", "-i"])
            .arg(format!("sine=frequency=440:duration={seconds}"))
            .args([
                "-c:v", "libx264", "-preset", "veryfast", "-g", "60", "-pix_fmt", "yuv420p",
            ])
            .args(["-c:a", "aac", "-shortest"])
            .arg(&video)
            .status()
            .unwrap();
        assert!(status.success());
        let summary = reader.import_media(0, &[video]).unwrap();
        let id = summary.assets.last().unwrap().id.clone();
        edit(
            &mut reader,
            SequenceEdit::AddTrack {
                track_kind: crate::sequence::TrackKind::Video,
            },
        );
        let v2 = track_id(&reader, "V2");
        edit(
            &mut reader,
            SequenceEdit::PlaceAsset {
                asset_id: id,
                at_us: 0,
                track_id: Some(v2),
                streams: vec![],
                range: None,
            },
        );
        let document = reader.history().current.clone();
        let settings = ExportSettings {
            width: 1280,
            height: 720,
            fps: 30,
            ..ExportSettings::default()
        };
        for pieces in std::env::var("AEROEDITS_PIECES").map_or(vec![1, 2, 3, 1, 2, 3], |p| {
            p.split(",").map(|n| n.parse().unwrap()).collect()
        }) {
            FORCE_PIECES.with(|n| n.set(Some(pieces)));
            let started = std::time::Instant::now();
            let out = export(&root, document.clone(), settings.clone());
            eprintln!(
                "{pieces} piece(s): {:.1} s for {:.1} s of video",
                started.elapsed().as_secs_f64(),
                media_duration_us(&out).unwrap() as f64 / 1e6
            );
            fs::remove_file(out).unwrap();
            crate::media::release_decoders();
        }
    }

    /// The webview preview path: small canvas, capped decode, JPEG out.
    #[test]
    #[cfg_attr(
        not(target_os = "macos"),
        ignore = "needs a GPU adapter and FFmpeg; run with --ignored on a machine that has them"
    )]
    fn gpu_webview_preview_frame_across_a_cut() {
        use crate::playback::preview::{encode_webview_frame, PreviewQuality};
        let dir = tempfile::tempdir().unwrap();
        let (root, reader) = cut_project(dir.path());
        let (width, height) = PreviewQuality::default_for(true).canvas(1920, 1080);
        let mut evaluator =
            SceneEvaluator::new(root, reader.history().current.clone(), width, height)
                .unwrap()
                .with_decode_limit(DecodeLimit {
                    max_width: 32,
                    max_height: 32,
                    max_rate: 30,
                    interactive: true,
                    yuv: false,
                });
        // Play forward across the cut the way the playback worker does.
        let mut last = None;
        for edited_us in (0..1_300_000).step_by(33_333) {
            last = Some(evaluator.preview_at(edited_us).unwrap());
        }
        let frame = last.unwrap();
        assert_eq!((frame.width, frame.height), (1280, 720));
        let jpeg = encode_webview_frame(&frame).unwrap();
        let decoded = image::load_from_memory(&jpeg).unwrap().to_rgb8();
        assert_eq!(decoded.dimensions(), (1280, 720));
        // The last frame shows source frame 19, the brightest step.
        let level = decoded.get_pixel(640, 360).0[1];
        let expected = 10 + 19 * 12;
        assert!(
            level.abs_diff(expected) <= 16,
            "level {level}, expected about {expected}"
        );
        crate::media::release_decoders();
    }

    /// A file over the recording's screen takes none of its crop or zoom-out, and a track's
    /// own look frames whatever plays on it.
    #[test]
    fn screen_clips_take_their_tracks_look_and_files_skip_the_recordings_crop() {
        use crate::sequence::tests::{recording, video};
        use crate::sequence::{Role, ScreenLook, Track, TrackKind};

        const S: u64 = 1_000_000;
        let dir = tempfile::tempdir().unwrap();
        let mut document = EditDocument::from_recording(recording("rec", 4 * S, &[])).unwrap();
        document.layout.screen_crop_bottom = 5.0;
        document.layout.screen_scale_pct = 90.0;
        document.assets.push(video("vid", 2 * S));
        let screen = document
            .sequence
            .video_tracks()
            .flat_map(|t| &t.clips)
            .find(|c| document.asset(&c.asset).is_some() && c.stream == "screen")
            .cloned()
            .unwrap();
        let mut track = Track::new("over".into(), TrackKind::Video);
        track.clips.push(Clip {
            id: "vid-clip".into(),
            asset: "vid".into(),
            stream: "picture".into(),
            start_us: S,
            in_us: 0,
            duration_us: 2 * S,
            ..screen
        });
        document.sequence.tracks.push(track);
        let style_at = |document: &EditDocument, us: u64| {
            let scenes = scenes(dir.path(), document.clone(), 320, 180);
            let (index, clip) = scenes.shown(us).screen.unwrap();
            let style = scenes.screen_style(index, clip);
            (
                clip.asset.clone(),
                style.screen_crop_bottom,
                style.screen_scale_pct,
            )
        };
        assert_eq!(style_at(&document, 0), ("rec".into(), 5.0, 90.0));
        assert_eq!(style_at(&document, 2 * S), ("vid".into(), 0.0, 100.0));
        // The file's track framed its own way.
        let over = document.sequence.tracks.last_mut().unwrap();
        assert_eq!(
            crate::sequence::clip_role(&document.assets, over, &over.clips[0]),
            Some(Role::Screen)
        );
        over.look = Some(ScreenLook {
            crop_bottom: 10.0,
            scale_pct: 80.0,
            ..ScreenLook::default()
        });
        assert_eq!(style_at(&document, 2 * S), ("vid".into(), 10.0, 80.0));
        assert_eq!(style_at(&document, 0), ("rec".into(), 5.0, 90.0));
    }

    /// Recordings one after the other: each is captioned from its own transcript.
    #[test]
    fn captions_read_every_recording_on_the_timeline() {
        use crate::project::revision::EditDocument;
        use crate::sequence::tests::recording;
        use crate::transcript::{test_word, ProviderKind, Transcript};

        const S: u64 = 1_000_000;
        let mut document = EditDocument::from_recording(recording("a", 2 * S, &[])).unwrap();
        let second = EditDocument::from_recording(recording("b", 2 * S, &[])).unwrap();
        document.assets.extend(second.assets);
        for (track, more) in document
            .sequence
            .tracks
            .iter_mut()
            .zip(second.sequence.tracks)
        {
            for mut clip in more.clips {
                clip.id = format!("b-{}", clip.id);
                clip.start_us += 2 * S;
                track.clips.push(clip);
            }
        }
        let transcript = |key: &str, word: &str| {
            Transcript::new(
                key.into(),
                ProviderKind::ElevenLabs,
                "scribe_v2".into(),
                None,
                vec![test_word(word, 0, 400)],
            )
        };
        let load = |key: &str| match key {
            "a.mic" => Some(transcript(key, "first")),
            "b.mic" => Some(transcript(key, "second")),
            _ => None,
        };
        let cues = caption_track_cues(&document, &document.captions, load).unwrap();
        let read: Vec<_> = cues
            .iter()
            .map(|(id, cue)| (id.as_str(), cue.words[0].text.as_str(), cue.start_us))
            .collect();
        assert_eq!(read, [("a.mic", "first", 0), ("b.mic", "second", 2 * S)]);
        // A sound chosen for captions is the only one read.
        let mut chosen = document.captions.clone();
        chosen.track_id = Some("b.mic".into());
        let cues = caption_track_cues(&document, &chosen, load).unwrap();
        assert_eq!(cues.len(), 1);
        assert!(caption_track_cues(&document, &document.captions, |_| None).is_none());
    }

    /// Captions follow what is heard: a muted speech track is not captioned unless chosen
    /// (GAP-022), and a line that plays twice is captioned both times (GAP-023).
    #[test]
    fn captions_follow_the_speech_that_plays() {
        use crate::project::revision::EditDocument;
        use crate::sequence::tests::recording;
        use crate::transcript::{test_word, ProviderKind, Transcript};

        const S: u64 = 1_000_000;
        let mut document = EditDocument::from_recording(recording("a", S, &[])).unwrap();
        let load = |key: &str| {
            (key == "a.mic").then(|| {
                Transcript::new(
                    key.into(),
                    ProviderKind::ElevenLabs,
                    "scribe_v2".into(),
                    None,
                    vec![test_word("again", 100, 400)],
                )
            })
        };
        let starts = |document: &EditDocument, settings: &crate::captions::CaptionSettings| {
            caption_track_cues(document, settings, load)
                .unwrap()
                .iter()
                .map(|(_, cue)| cue.start_us)
                .collect::<Vec<_>>()
        };
        // The same second of speech again at 2 s.
        let mic = document
            .sequence
            .tracks
            .iter()
            .position(|t| t.clips.iter().any(|c| c.stream == "mic"))
            .unwrap();
        let mut repeat = document.sequence.tracks[mic].clips[0].clone();
        repeat.id = "repeat".into();
        repeat.start_us = 2 * S;
        repeat.link = None;
        document.sequence.tracks[mic].clips.push(repeat);
        assert_eq!(starts(&document, &document.captions), [100_000, 2_100_000]);
        // Muted: nothing heard, nothing captioned; chosen, it is read as a guide track.
        document.sequence.tracks[mic].muted = true;
        assert!(starts(&document, &document.captions).is_empty());
        let mut chosen = document.captions.clone();
        chosen.track_id = Some("a.mic".into());
        assert_eq!(starts(&document, &chosen), [100_000, 2_100_000]);
        // The same sound on a muted track and a heard one: only the heard one counts.
        let mut heard = document.sequence.tracks[mic].clone();
        heard.id = "heard".into();
        heard.muted = false;
        heard.clips.retain(|c| c.id == "repeat");
        heard.clips[0].id = "heard-repeat".into();
        document.sequence.tracks.push(heard);
        assert_eq!(starts(&document, &document.captions), [2_100_000]);
        // A muted clip is not heard either, though its track is.
        let last = document.sequence.tracks.len() - 1;
        document.sequence.tracks[last].clips[0].mix.muted = true;
        assert!(starts(&document, &document.captions).is_empty());
        assert_eq!(starts(&document, &chosen), [100_000, 2_100_000]);
    }

    /// Captions come from the mic transcript, skip cut words and land in the frame.
    #[test]
    fn captions_render_from_the_transcript_in_edited_time() {
        use crate::fixtures::{generate_pcm16_wav, TestProject};
        use crate::project::manifest::{TrackDescriptor, TrackType};
        use crate::project::JournalRecord;
        use crate::transcript::{store, test_word, ProviderKind, Transcript};

        let dir = tempfile::tempdir().unwrap();
        let mut bundle = TestProject::create(dir.path(), "captions");
        let recording = bundle.root_path().to_path_buf();
        let path = "media/mic/000001.wav";
        fs::write(
            recording.join(path),
            generate_pcm16_wav(48_000, 1, &vec![0i16; 96_000]),
        )
        .unwrap();
        bundle.manifest_mut().tracks.push(TrackDescriptor {
            id: "mic".into(),
            track_type: TrackType::MicAudio,
            codec: "pcm".into(),
            relative_path: path.into(),
            width: None,
            height: None,
            fps: None,
            sample_rate: Some(48_000),
            channels: Some(1),
            gaps_total: 0,
            media_timescale: Some(48_000),
        });
        bundle.append_journal(JournalRecord::SegmentCommitted {
            seq: 0,
            track_id: "mic".into(),
            relative_path: path.into(),
            start_us: 0,
            end_us: 2_000_000,
            size_bytes: fs::metadata(recording.join(path)).unwrap().len(),
            is_keyframe_start: true,
            media_timescale: 48_000,
            media_start_value: 0,
            host_anchor_us: 0,
        });
        bundle.manifest_mut().duration_us = 2_000_000;
        bundle.manifest_mut().active_duration_us = 2_000_000;
        bundle.save_manifest();
        drop(bundle);
        let (root, mut reader) = opened(&recording);
        let key = format!("{}.mic", reader.summary.assets[0].id);
        store::save_transcript(
            &root,
            &Transcript::new(
                key.clone(),
                ProviderKind::ElevenLabs,
                "scribe_v2".into(),
                None,
                vec![
                    test_word("Hello", 0, 400),
                    test_word("um", 600, 900),
                    test_word("world", 1300, 1700),
                ],
            ),
        )
        .unwrap();
        // "um" is cut out: source 500-1200 removed.
        reader.ripple_cuts(0, &[(500_000, 1_200_000)]).unwrap();
        let mut document = reader.history().current.clone();
        document.layout.background_type = "solid".into();
        document.layout.color_start = "#000000".into();
        document.layout.color_end = "#000000".into();
        document.captions.enabled = true;
        document.captions.text_color = "#FFFFFF".into();
        document.captions.style = crate::captions::CaptionStyle::Static;
        let evaluator = SceneEvaluator::with_parts(
            root.clone(),
            document,
            None,
            320,
            180,
            std::cell::OnceCell::new(),
        );
        let (_, _, y) = evaluator.caption_at(100_000).unwrap();
        assert!(y > 90, "caption sits in the lower half, y {y}");
        // Every style draws a moment the same whatever was drawn before (the preview seeks,
        // the export plays straight through).
        for style in [
            crate::captions::CaptionStyle::Pop,
            crate::captions::CaptionStyle::Karaoke,
        ] {
            let mut document = evaluator.document.clone();
            document.captions.style = style;
            let straight = scenes(dir.path(), document.clone(), 320, 180);
            let seeking = scenes(dir.path(), document, 320, 180);
            for at in [0, 50_000, 100_000, 150_000, 650_000, 700_000] {
                let a = straight
                    .caption_at(at)
                    .map(|(f, x, y)| (f.data.to_vec(), x, y));
                let _ = seeking.caption_at(900_000 - at);
                let b = seeking
                    .caption_at(at)
                    .map(|(f, x, y)| (f.data.to_vec(), x, y));
                assert!(a == b, "{style:?} at {at}");
            }
        }
        let cues = evaluator.caption_cues.get().unwrap();
        let words: Vec<_> = cues
            .iter()
            .flat_map(|c| c.words.iter().map(|w| w.text.as_str()))
            .collect();
        assert_eq!(words, vec!["Hello", "world"]);
        // "world" starts at edited 600 ms once the cut closes up.
        assert_eq!(cues.last().unwrap().words.last().unwrap().start_us, 600_000);

        let scene = evaluator.scene_at(100_000).unwrap();
        let frame = Compositor::composite_cpu(&scene).unwrap();
        let bright = frame
            .data
            .chunks_exact(4)
            .filter(|p| p[0] > 200 && p[1] > 200 && p[2] > 200)
            .count();
        assert!(bright > 50, "caption text drawn, {bright} white pixels");
        // The GPU blends the caption the same way, where a GPU adapter exists.
        if let Ok(gpu) = Compositor::new() {
            let frame = gpu.composite(&scene).unwrap();
            let gpu_bright = frame
                .data
                .chunks_exact(4)
                .filter(|p| p[0] > 200 && p[1] > 200 && p[2] > 200)
                .count();
            assert!(
                gpu_bright.abs_diff(bright) <= bright / 10,
                "gpu {gpu_bright} vs cpu {bright}"
            );
        }
    }

    /// An evaluator without a GPU: scenes only.
    fn scenes(root: &Path, document: EditDocument, width: u32, height: u32) -> SceneEvaluator {
        SceneEvaluator::with_parts(
            root.into(),
            document,
            None,
            width,
            height,
            std::cell::OnceCell::new(),
        )
    }

    /// A 2x2 red picture on `count` video tracks, as overlays.
    fn overlays_document(dir: &Path, count: usize) -> EditDocument {
        let path = dir.join("logo.png");
        image::RgbaImage::from_pixel(2, 2, image::Rgba([255, 0, 0, 255]))
            .save(&path)
            .unwrap();
        let mut document = EditDocument::default();
        document.assets = vec![serde_json::from_value(serde_json::json!({
            "id": "logo", "name": "Logo", "kind": "image", "path": path,
            "durationUs": 5_000_000, "width": 2, "height": 2,
            "streams": [{"id": "picture", "name": "Picture", "kind": "picture", "role": "overlay"}]
        }))
        .unwrap()];
        for i in 1..=count {
            let mut track =
                crate::sequence::Track::new(format!("t{i}"), crate::sequence::TrackKind::Video);
            track.clips.push(Clip {
                mix: Default::default(),
                grade: None,
                id: format!("c{i}"),
                asset: "logo".into(),
                stream: "picture".into(),
                start_us: 0,
                in_us: 0,
                duration_us: 5_000_000,
                link: None,
                follows: None,
                fit: crate::sequence::Fit::Contain,
                speed: 1.0,
            });
            document.sequence.tracks.push(track);
        }
        document.validate().unwrap();
        document
    }

    #[test]
    fn every_video_track_and_the_captions_have_a_layer() {
        let dir = tempfile::tempdir().unwrap();
        let document = overlays_document(dir.path(), 16);
        let scene = scenes(dir.path(), document, 64, 64)
            .scene_at(1_000_000)
            .unwrap();
        let overlays = scene
            .layers
            .iter()
            .filter(|l| l.role == crate::render::LayerRole::Overlay)
            .count();
        assert_eq!(overlays, 16);
        // Stills keep their texture on the GPU from frame to frame.
        assert!(scene.layers.iter().all(|l| l.cache_key.is_some()));
        let mut scene = scene;
        let caption = scene.layers[0].frame.clone();
        scene.push_caption(caption, 0, 0);
        assert!(scene
            .layers
            .iter()
            .any(|l| l.role == crate::render::LayerRole::Caption));
    }

    /// HYP-4: pop words bounce in over the scene at 16:9 and 9:16, off the camera and, at
    /// 9:16, off the platform bars. `POP_WORDS_FRAMES=<dir>` keeps the frames as PNGs.
    #[test]
    fn pop_words_bounce_in_off_the_camera_at_16_9_and_9_16() {
        let dir = tempfile::tempdir().unwrap();
        let keep = std::env::var_os("POP_WORDS_FRAMES").map(PathBuf::from);
        let mut document = EditDocument::default();
        document.assets = vec![serde_json::from_value(serde_json::json!({
            "id": "rec", "name": "Take", "kind": "recording", "path": dir.path().join("t.aero"),
            "durationUs": 10_000_000, "streams": []
        }))
        .unwrap()];
        let mut track = crate::sequence::Track::new("v".into(), crate::sequence::TrackKind::Video);
        // The first second is cut: the word at 3 s of the take pops at 2 s of the edit.
        track.clips.push(Clip {
            mix: Default::default(),
            grade: None,
            id: "c".into(),
            asset: "rec".into(),
            stream: "screen".into(),
            start_us: 0,
            in_us: 1_000_000,
            duration_us: 9_000_000,
            link: None,
            follows: None,
            fit: crate::sequence::Fit::Contain,
            speed: 1.0,
        });
        document.sequence.tracks.push(track);
        document.pop_words = vec![crate::captions::pop::PopWord {
            id: "pop-1".into(),
            text: "NO WAY".into(),
            source_us: 3_000_000,
            media: Some("rec".into()),
        }];
        let ages = [
            0u64, 40_000, 80_000, 120_000, 160_000, 240_000, 400_000, 1_100_000,
        ];
        for (w, h) in [(640u32, 360u32), (360, 640)] {
            let evaluator = scenes(dir.path(), document.clone(), w, h);
            // A camera bubble right where the word would sit, over a grey screen.
            let camera = if w > h {
                (260, 60, 120, 90)
            } else {
                (120, 120, 120, 120)
            };
            let scene_at = |at: u64| {
                let mut scene = Scene {
                    width: w,
                    height: h,
                    background: [0.1, 0.1, 0.12, 1.0],
                    layers: Vec::new(),
                };
                let screen = VideoFrame::solid(16, 16, 90, 80, 70, 0).unwrap();
                scene
                    .layers
                    .push(crate::render::Layer::placed(screen, 0, 0, w, h));
                let face = VideoFrame::solid(16, 16, 60, 140, 220, 0).unwrap();
                let (x, y, cw, ch) = camera;
                scene.layers.push(
                    crate::render::Layer::placed(face, x, y, cw, ch)
                        .with_role(crate::render::LayerRole::Webcam),
                );
                evaluator.push_pop_words(&mut scene, at);
                scene
            };
            let words = |scene: &Scene| -> Vec<(u32, u32, u32, u32)> {
                scene
                    .layers
                    .iter()
                    .filter(|l| l.role == crate::render::LayerRole::Caption)
                    .map(|l| (l.x, l.y, l.width, l.height))
                    .collect()
            };
            assert!(words(&scene_at(1_900_000)).is_empty());
            assert!(words(&scene_at(2_000_000 + crate::captions::pop::SHOWN_US)).is_empty());
            let mut sizes = Vec::new();
            for (i, age) in ages.iter().enumerate() {
                let scene = scene_at(2_000_000 + age);
                let shown = words(&scene);
                assert_eq!(shown.len(), 1, "{w}x{h} at +{age}");
                let (x, y, lw, lh) = shown[0];
                sizes.push(lw);
                let (cx, cy, cw, ch) = camera;
                let off = x + lw <= cx || cx + cw <= x || y + lh <= cy || cy + ch <= y;
                // Clear of the camera once it has grown to its size.
                if *age >= 400_000 {
                    assert!(off, "{w}x{h} at +{age}: {:?} over the camera", shown[0]);
                }
                if h > w && *age >= 400_000 {
                    let (fw, fh) = (w as f32, h as f32);
                    assert!(y as f32 >= fh * 0.08 && (y + lh) as f32 <= fh * 0.8);
                    assert!(x as f32 >= fw * 0.05 && (x + lw) as f32 <= fw * 0.95);
                }
                if let Some(keep) = &keep {
                    std::fs::create_dir_all(keep).unwrap();
                    let frame = crate::render::Compositor::composite_cpu(&scene).unwrap();
                    let mut rgba = frame.data.to_vec();
                    for px in rgba.chunks_exact_mut(4) {
                        px.swap(0, 2);
                    }
                    image::RgbaImage::from_raw(frame.width, frame.height, rgba)
                        .unwrap()
                        .save(keep.join(format!("{w}x{h}-{i}-{}ms.png", age / 1000)))
                        .unwrap();
                }
            }
            // Small, then past its size (the overshoot), then settled.
            let settled = *sizes.last().unwrap();
            assert!(sizes[0] < settled / 2, "{sizes:?}");
            assert!(
                sizes.iter().any(|s| *s as f32 > settled as f32 * 1.1),
                "{sizes:?}"
            );
        }
    }

    #[test]
    fn a_shortcut_shows_as_a_badge_in_a_corner_of_the_screen() {
        let dir = tempfile::tempdir().unwrap();
        let recording = dir.path().join("take.aero");
        std::fs::create_dir_all(recording.join("telemetry")).unwrap();
        std::fs::write(
            recording.join("telemetry/keys.jsonl"),
            concat!(
                r#"{"version":1,"seq":0,"t_us":0,"kind":"capture","platform":"windows"}"#,
                "\n",
                r#"{"version":1,"seq":1,"t_us":2000000,"kind":"shortcut","modifiers":["ctrl"],"code":"KeyS","label":"S"}"#,
                "\n"
            ),
        )
        .unwrap();
        let mut document = EditDocument::default();
        document.assets = vec![serde_json::from_value(serde_json::json!({
            "id": "rec", "name": "Take", "kind": "recording", "path": recording,
            "durationUs": 10_000_000, "streams": []
        }))
        .unwrap()];
        document.layouts.base = crate::layouts::Layout::ScreenOnly(Default::default());
        let evaluator = scenes(dir.path(), document, 640, 360);
        let screen = || {
            let mut scene = Scene {
                width: 640,
                height: 360,
                background: [0.0; 4],
                layers: Vec::new(),
            };
            let frame = VideoFrame::solid(64, 36, 0, 0, 0, 0).unwrap();
            scene
                .layers
                .push(crate::render::Layer::placed(frame, 20, 10, 600, 340));
            scene
        };
        // Each badge's place, size and the opacity at its middle.
        let badges = |scene: &Scene| {
            scene
                .layers
                .iter()
                .filter(|l| l.role == crate::render::LayerRole::Caption)
                .map(|l| {
                    let (w, h) = (l.frame.width as usize, l.frame.height as usize);
                    let alpha = l.frame.data[(h / 2 * w + w / 2) * 4 + 3];
                    (l.x, l.y, l.width, l.height, alpha)
                })
                .collect::<Vec<_>>()
        };
        // Before the press, and long after it, nothing.
        let mut scene = screen();
        evaluator.push_shortcut_badge(&mut scene, "rec", 1_000_000);
        evaluator.push_shortcut_badge(&mut scene, "rec", 9_000_000);
        assert!(badges(&scene).is_empty());
        // Just after: bottom right of the screen, fully shown.
        let mut scene = screen();
        evaluator.push_shortcut_badge(&mut scene, "rec", 2_500_000);
        let shown = badges(&scene);
        assert_eq!(shown.len(), 1);
        let (x, y, w, h, alpha) = shown[0];
        assert_eq!(x + w, 620 - 9);
        assert_eq!(y + h, 350 - 9);
        assert!(alpha > 200, "{alpha}");
        // Fading in at the very start.
        let mut scene = screen();
        evaluator.push_shortcut_badge(&mut scene, "rec", 2_020_000);
        assert!(badges(&scene)[0].4 < alpha);
    }

    /// A transparent WebM over a red picture: red shows through where the clip is clear.
    #[test]
    fn a_transparent_video_overlay_shows_what_is_below() {
        if !crate::media::ffmpeg::available() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let mut document = overlays_document(dir.path(), 1);
        let path = dir.path().join("graphic.webm");
        let status = std::process::Command::new(crate::media::ffmpeg::ffmpeg_path().unwrap())
            .args(["-nostdin", "-loglevel", "error", "-y", "-f", "lavfi", "-i"])
            .arg("color=c=black@0.0:s=64x64:r=10:d=1,format=rgba,drawbox=x=16:y=16:w=32:h=32:color=white:t=fill:replace=1")
            .args(["-c:v", "libvpx-vp9", "-pix_fmt", "yuva420p", "-b:v", "0", "-crf", "20"])
            .arg(&path)
            .status()
            .unwrap();
        assert!(status.success());
        document.assets.push(
            serde_json::from_value(serde_json::json!({
                "id": "graphic", "name": "Graphic", "kind": "video", "path": path,
                "durationUs": 1_000_000, "width": 64, "height": 64,
                "streams": [{"id": "picture", "name": "Picture", "kind": "picture", "role": "overlay"}]
            }))
            .unwrap(),
        );
        let mut track = crate::sequence::Track::new("t2".into(), crate::sequence::TrackKind::Video);
        track.clips.push(Clip {
            mix: Default::default(),
            grade: None,
            id: "g".into(),
            asset: "graphic".into(),
            stream: "picture".into(),
            start_us: 0,
            in_us: 0,
            duration_us: 1_000_000,
            link: None,
            follows: None,
            fit: crate::sequence::Fit::Contain,
            speed: 1.0,
        });
        document.sequence.tracks.push(track);
        document.validate().unwrap();
        let scene = scenes(dir.path(), document, 64, 64)
            .scene_at(500_000)
            .unwrap();
        let frame = crate::render::Compositor::composite_cpu(&scene).unwrap();
        let bgra = |x: u32, y: u32| {
            let i = (y * frame.stride + x * 4) as usize;
            [frame.data[i], frame.data[i + 1], frame.data[i + 2]]
        };
        let (corner, centre) = (bgra(4, 4), bgra(32, 32));
        assert!(
            corner[2] > 230 && corner[0] < 25 && corner[1] < 25,
            "corner {corner:?}"
        );
        assert!(centre.iter().all(|&c| c > 230), "centre {centre:?}");
        crate::media::ffmpeg::release_decoders();
    }

    #[test]
    fn a_clip_plays_in_its_own_colour_and_goes_back_to_the_styles() {
        use crate::render::LayerRole;
        use crate::sequence::Role;
        let dir = tempfile::tempdir().unwrap();
        let grey = crate::style::Grade {
            saturation: -1.0,
            ..Default::default()
        };
        // The spread of the middle pixel's colours: none in grey, most in the red picture.
        let spread = |document: &EditDocument, role| {
            let scene = scenes(dir.path(), document.clone(), 64, 64)
                .scene_at(500_000)
                .unwrap();
            let graded = scene
                .layers
                .iter()
                .any(|l| l.role == role && l.grade.is_some());
            let frame = crate::render::Compositor::composite_cpu(&scene).unwrap();
            let i = (32 * frame.stride + 32 * 4) as usize;
            let c = &frame.data[i..i + 3];
            (graded, c.iter().max().unwrap() - c.iter().min().unwrap())
        };
        for (role, layer) in [
            (Role::Overlay, LayerRole::Overlay),
            (Role::Screen, LayerRole::Screen),
            (Role::Webcam, LayerRole::Webcam),
        ] {
            let mut document = overlays_document(dir.path(), 1);
            for stream in document.assets.iter_mut().flat_map(|a| &mut a.streams) {
                stream.role = role;
            }
            let (graded, colour) = spread(&document, layer);
            assert!(!graded && colour > 200, "{role:?} as filmed: {colour}");
            document.sequence.tracks[0].clips[0].grade = Some(grey.clone());
            let (graded, colour) = spread(&document, layer);
            assert!(graded && colour < 8, "{role:?} in its own grey: {colour}");
        }
        // "As filmed" is a colour of its own: the style's grey does not reach that clip.
        let mut document = overlays_document(dir.path(), 1);
        for stream in document.assets.iter_mut().flat_map(|a| &mut a.streams) {
            stream.role = Role::Screen;
        }
        document.layout.screen_grade = grey;
        assert!(spread(&document, LayerRole::Screen).1 < 8);
        document.sequence.tracks[0].clips[0].grade = Some(Default::default());
        assert!(spread(&document, LayerRole::Screen).1 > 200);
    }

    #[test]
    fn a_short_draws_its_overlays_and_its_own_background() {
        let dir = tempfile::tempdir().unwrap();
        let document = overlays_document(dir.path(), 1);
        let short: crate::shorts::Short = serde_json::from_value(serde_json::json!({
            "id": "s1", "title": "Short", "media": "logo",
            "sourceStartUs": 0, "sourceEndUs": 5_000_000
        }))
        .unwrap();
        let mut short_document = crate::shorts::short_document(&document, &short, false).unwrap();
        let scene = scenes(dir.path(), short_document.clone(), 64, 64)
            .scene_at(1_000_000)
            .unwrap();
        assert!(scene
            .layers
            .iter()
            .any(|l| l.role == crate::render::LayerRole::Overlay));
        // A preview kept across edits keeps its background only while the style's stays the
        // same.
        let key = |document: &EditDocument| {
            background_key(dir.path(), &background_layout(document), 64, 64)
        };
        let before = key(&short_document);
        short_document.layout.background_type = "gradient".into();
        short_document.layout.color_start = "#0000FF".into();
        assert_ne!(key(&short_document), before);
    }

    #[test]
    fn a_short_draws_each_graphic_in_its_slot() {
        use crate::shorts::GraphicSlot;
        let dir = tempfile::tempdir().unwrap();
        let mut document = overlays_document(dir.path(), 1);
        let graphic =
            crate::graphics::create(dir.path(), "title", None, &serde_json::Map::new()).unwrap();
        let mut track =
            crate::sequence::Track::new("tg".to_string(), crate::sequence::TrackKind::Video);
        track.clips.push(Clip {
            mix: Default::default(),
            grade: None,
            id: "g1".into(),
            asset: graphic.id.clone(),
            stream: "picture".into(),
            start_us: 0,
            in_us: 0,
            duration_us: 3_000_000,
            link: None,
            follows: None,
            fit: crate::sequence::Fit::Contain,
            speed: 1.0,
        });
        document.assets.push(graphic);
        document.sequence.tracks.push(track);
        document.validate().unwrap();
        let short: crate::shorts::Short = serde_json::from_value(serde_json::json!({
            "id": "s1", "title": "Short", "media": "logo",
            "sourceStartUs": 0, "sourceEndUs": 5_000_000
        }))
        .unwrap();
        let base = crate::shorts::short_document(&document, &short, false).unwrap();
        // The camera takes the top 35%: 56 of 160 rows.
        for (slot, rect) in [
            (GraphicSlot::Full, (0, 0, 90, 160)),
            (GraphicSlot::Camera, (0, 0, 90, 56)),
            (GraphicSlot::Screen, (0, 56, 90, 104)),
            (GraphicSlot::OverScreen, (0, 56, 90, 104)),
        ] {
            let mut short_document = base.clone();
            let layout = short_document.short_layout.as_mut().unwrap();
            layout.graphic_slots.insert("g1".into(), slot);
            let evaluator = scenes(dir.path(), short_document.clone(), 90, 160);
            let scene = evaluator.scene_at(1_000_000).unwrap();
            let last = scene.layers.last().unwrap();
            assert_eq!((last.x, last.y, last.width, last.height), rect, "{slot:?}");
            // It renders for that space, at the render scale (1080 wide).
            let spec = crate::graphics::render::specs_for(
                dir.path(),
                &short_document,
                (90, 160),
                Default::default(),
            );
            assert_eq!(spec.len(), 1);
            let expected_h = (rect.3 as f64 * 1920.0 / 160.0).round() as u32 & !1;
            assert_eq!(
                (spec[0].width, spec[0].height),
                (1080, expected_h),
                "{slot:?}"
            );
        }
        // In the 16:9 video it is the whole canvas.
        let scene = scenes(dir.path(), document, 160, 90)
            .scene_at(1_000_000)
            .unwrap();
        let last = scene.layers.last().unwrap();
        assert_eq!((last.x, last.y, last.width, last.height), (0, 0, 160, 90));
    }

    #[test]
    fn captions_give_way_where_a_graphic_fills_the_frame() {
        use crate::graphics::render::{in_ranges, whole_frame_ranges};
        use crate::shorts::GraphicSlot;
        let dir = tempfile::tempdir().unwrap();
        let mut document = overlays_document(dir.path(), 1);
        let card =
            crate::graphics::create(dir.path(), "title", None, &serde_json::Map::new()).unwrap();
        let overlay =
            crate::graphics::create(dir.path(), "blank", None, &serde_json::Map::new()).unwrap();
        let html_path = std::path::Path::new(&overlay.path).join(crate::graphics::ENTRY);
        let html = std::fs::read_to_string(&html_path).unwrap();
        std::fs::write(
            &html_path,
            html.replacen(
                "data-composition-id=\"graphic\"",
                "data-composition-id=\"graphic\" data-overlay",
                1,
            ),
        )
        .unwrap();
        crate::graphics::render::sources_changed();
        let clip = |id: &str, asset: &str, start_us: u64| Clip {
            mix: Default::default(),
            grade: None,
            id: id.into(),
            asset: asset.into(),
            stream: "picture".into(),
            start_us,
            in_us: 0,
            duration_us: 1_000_000,
            link: None,
            follows: None,
            fit: crate::sequence::Fit::Contain,
            speed: 1.0,
        };
        let mut track =
            crate::sequence::Track::new("tg".to_string(), crate::sequence::TrackKind::Video);
        track.clips.push(clip("g1", &card.id, 1_000_000));
        track.clips.push(clip("g2", &overlay.id, 3_000_000));
        document.assets.push(card);
        document.assets.push(overlay);
        document.sequence.tracks.push(track);
        document.validate().unwrap();

        // The video: the card fills the frame, the see-through overlay doesn't.
        let free = whole_frame_ranges(dir.path(), &document);
        assert_eq!(free, vec![(1_000_000, 2_000_000)]);
        assert!(in_ranges(&free, 1_500_000) && !in_ranges(&free, 2_000_000));
        assert!(!in_ranges(&free, 3_500_000));

        // A short: only a graphic shown full; split or over the face, captions stay.
        let short: crate::shorts::Short = serde_json::from_value(serde_json::json!({
            "id": "s1", "title": "Short", "media": "logo",
            "sourceStartUs": 0, "sourceEndUs": 5_000_000
        }))
        .unwrap();
        assert!(
            short.layout.captions,
            "a short has captions unless turned off"
        );
        let mut short_document = crate::shorts::short_document(&document, &short, false).unwrap();
        assert_eq!(
            whole_frame_ranges(dir.path(), &short_document),
            vec![(1_000_000, 2_000_000), (3_000_000, 4_000_000)]
        );
        let layout = short_document.short_layout.as_mut().unwrap();
        layout
            .graphic_slots
            .insert("g1".into(), GraphicSlot::Screen);
        layout
            .graphic_slots
            .insert("g2".into(), GraphicSlot::OverFace);
        assert!(whole_frame_ranges(dir.path(), &short_document).is_empty());
        // The captions still give way there: a graphic and captions at once is too much.
        assert_eq!(
            crate::graphics::render::caption_free_ranges(dir.path(), &short_document),
            vec![(1_000_000, 2_000_000), (3_000_000, 4_000_000)]
        );
        assert_eq!(
            crate::graphics::render::caption_free_ranges(dir.path(), &document),
            free
        );
        // A video's captions are off until turned on.
        assert!(!EditDocument::default().captions.enabled);
    }

    #[test]
    fn only_a_graphic_over_the_full_screen_camera_eases() {
        use crate::graphics::Entrance;
        use crate::shorts::GraphicSlot;
        let dir = tempfile::tempdir().unwrap();
        let mut document = overlays_document(dir.path(), 1);
        let card =
            crate::graphics::create(dir.path(), "title", None, &serde_json::Map::new()).unwrap();
        let lower_third =
            crate::graphics::create(dir.path(), "blank", None, &serde_json::Map::new()).unwrap();
        let html_path = std::path::Path::new(&lower_third.path).join(crate::graphics::ENTRY);
        let html = std::fs::read_to_string(&html_path).unwrap();
        std::fs::write(
            &html_path,
            html.replacen(
                "data-composition-id=\"graphic\"",
                "data-composition-id=\"graphic\" data-overlay",
                1,
            ),
        )
        .unwrap();
        crate::graphics::render::sources_changed();
        let clip = |id: &str, asset: &str| Clip {
            mix: Default::default(),
            grade: None,
            id: id.into(),
            asset: asset.into(),
            stream: "picture".into(),
            start_us: 1_000_000,
            in_us: 0,
            duration_us: 3_000_000,
            link: None,
            follows: None,
            fit: crate::sequence::Fit::Contain,
            speed: 1.0,
        };
        let (card_clip, lower_clip) = (clip("g1", &card.id), clip("g2", &lower_third.id));
        document.assets.push(card.clone());
        document.assets.push(lower_third.clone());
        let camera = [(0, 5_000_000)];
        let entrance = |document: &EditDocument, asset, clip, full_camera: &[(u64, u64)]| {
            crate::graphics::render::Spec::for_clip(
                dir.path(),
                document,
                asset,
                clip,
                (160, 90),
                full_camera,
                Default::default(),
            )
            .entrance
        };
        // The 16:9 video: the full-screen card cuts, over the camera or not.
        assert_eq!(
            entrance(&document, &card, &card_clip, &camera),
            Entrance::Cut
        );
        assert_eq!(entrance(&document, &card, &card_clip, &[]), Entrance::Cut);
        // The lower third eases over the full-screen camera, and cuts over the screen.
        assert_eq!(
            entrance(&document, &lower_third, &lower_clip, &camera),
            Entrance::Ease
        );
        assert_eq!(
            entrance(&document, &lower_third, &lower_clip, &[]),
            Entrance::Cut
        );
        // A short: the card on the whole frame still cuts; in the camera's part of the split it
        // covers only part of the frame, so over a camera scene it eases.
        let short: crate::shorts::Short = serde_json::from_value(serde_json::json!({
            "id": "s1", "title": "Short", "media": "logo",
            "sourceStartUs": 0, "sourceEndUs": 5_000_000
        }))
        .unwrap();
        let mut short_document = crate::shorts::short_document(&document, &short, false).unwrap();
        assert_eq!(
            entrance(&short_document, &card, &card_clip, &camera),
            Entrance::Cut
        );
        let layout = short_document.short_layout.as_mut().unwrap();
        layout
            .graphic_slots
            .insert("g1".into(), GraphicSlot::Camera);
        assert_eq!(
            entrance(&short_document, &card, &card_clip, &camera),
            Entrance::Ease
        );
        assert_eq!(
            entrance(&short_document, &card, &card_clip, &[]),
            Entrance::Cut
        );
        // Without a camera-only section nothing fills the frame with the camera.
        assert!(crate::graphics::full_camera_ranges(&document).is_empty());
    }

    #[test]
    fn an_export_plays_final_graphics_at_its_frame_rate_and_size() {
        use crate::graphics::render::{Quality, Spec};
        let dir = tempfile::tempdir().unwrap();
        let mut document = overlays_document(dir.path(), 1);
        let card =
            crate::graphics::create(dir.path(), "title", None, &serde_json::Map::new()).unwrap();
        let clip = Clip {
            mix: Default::default(),
            grade: None,
            id: "g1".into(),
            asset: card.id.clone(),
            stream: "picture".into(),
            start_us: 1_000_000,
            in_us: 0,
            duration_us: 3_000_000,
            link: None,
            follows: None,
            fit: crate::sequence::Fit::Contain,
            speed: 1.0,
        };
        document.assets.push(card.clone());
        let spec = |canvas, quality| {
            Spec::for_clip(dir.path(), &document, &card, &clip, canvas, &[], quality)
        };
        let draft = spec((1920, 1080), Quality::Draft);
        // At the export settings' frame rate (60 by default).
        assert_eq!(
            (draft.width, draft.height, draft.density, draft.fps),
            (1920, 1080, 1, 60)
        );
        // A 1080p export at that rate plays the preview's own render.
        assert_eq!(spec((1920, 1080), Quality::Final { fps: 60 }), draft);
        // At another rate, and at twice the density for 1440p and 4K: the same layout, sharper.
        let other = spec((1920, 1080), Quality::Final { fps: 30 });
        assert_eq!((other.density, other.fps), (1, 30));
        for canvas in [(2560, 1440), (3840, 2160)] {
            let sharp = spec(canvas, Quality::Final { fps: 30 });
            assert_eq!((sharp.width, sharp.height, sharp.density), (1920, 1080, 2));
        }
        // The preview of a 4K project still plays the draft.
        assert_eq!(spec((3840, 2160), Quality::Draft).density, 1);
    }

    /// A graphic's spec is built once per clip, not for every frame, and again only after a
    /// graphic or style changed (GAP-021).
    #[test]
    fn a_graphic_spec_is_built_once_until_graphics_change() {
        use crate::graphics::render::{Quality, Spec};
        let dir = tempfile::tempdir().unwrap();
        let mut document = overlays_document(dir.path(), 1);
        let card =
            crate::graphics::create(dir.path(), "title", None, &serde_json::Map::new()).unwrap();
        let clip = Clip {
            mix: Default::default(),
            grade: None,
            id: "g1".into(),
            asset: card.id.clone(),
            stream: "picture".into(),
            start_us: 0,
            in_us: 0,
            duration_us: 1_000_000,
            link: None,
            follows: None,
            fit: crate::sequence::Fit::Contain,
            speed: 1.0,
        };
        document.assets.push(card.clone());
        let spec = Spec::for_clip(dir.path(), &document, &card, &clip, (320, 180), &[], {
            Quality::Draft
        });
        let render = dir.path().join("pinned.mp4");
        let evaluator = SceneEvaluator::new(dir.path().to_path_buf(), document, 320, 180)
            .unwrap()
            .with_pinned_graphics([(spec, render.clone())].into());
        let built = || {
            evaluator
                .graphic_specs
                .borrow()
                .get("g1")
                .unwrap()
                .1
                .clone()
        };
        for at in [0, 100_000, 500_000] {
            assert!(matches!(
                evaluator.graphic_job(&clip, at),
                Some(PictureJob::Video(path, _)) if path == render
            ));
        }
        let first = built();
        let before = crate::graphics::render::generation();
        evaluator.graphic_job(&clip, 600_000);
        // Other tests may change graphics meanwhile: only compare within one generation.
        if crate::graphics::render::generation() == before {
            assert!(
                std::sync::Arc::ptr_eq(&first, &built()),
                "one spec for every frame"
            );
        }
        crate::graphics::render::sources_changed();
        evaluator.graphic_job(&clip, 700_000);
        assert!(
            !std::sync::Arc::ptr_eq(&first, &built()),
            "built again after a change"
        );
        assert_eq!(*first, *built());
    }

    /// Recording video is decoded as NV12 and converted on the GPU; the picture must match the
    /// BGRA FFmpeg makes itself.
    #[test]
    #[cfg_attr(
        not(target_os = "macos"),
        ignore = "needs a GPU adapter and FFmpeg; run with --ignored on a machine that has them"
    )]
    fn gpu_nv12_layers_match_bgra() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("pattern.mp4");
        let status = std::process::Command::new(crate::media::ffmpeg::ffmpeg_path().unwrap())
            .args([
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "testsrc2=size=640x360:rate=30",
                "-t",
                "1",
            ])
            .args(["-pix_fmt", "yuv420p", "-c:v", "libx264", "-y"])
            .arg(&path)
            .status()
            .unwrap();
        assert!(status.success());
        let limit = |yuv| DecodeLimit {
            max_width: 640,
            max_height: 360,
            max_rate: 30,
            interactive: true,
            yuv,
        };
        let compositor = Compositor::new().unwrap();
        let draw = |frame: VideoFrame| {
            let scene = Scene {
                width: 640,
                height: 360,
                background: [0.0, 0.0, 0.0, 1.0],
                layers: vec![crate::render::Layer::placed(frame, 0, 0, 640, 360)],
            };
            compositor.composite(&scene).unwrap()
        };
        let bgra = crate::media::ffmpeg::decode_bgra_limited(&path, 500_000, limit(false)).unwrap();
        let nv12 = crate::media::ffmpeg::decode_bgra_limited(&path, 500_000, limit(true)).unwrap();
        assert_eq!(nv12.format, crate::media::PixelFormat::Nv12);
        let (a, b) = (draw(bgra), draw(nv12.clone()));
        let total: u64 = a
            .data
            .chunks_exact(4)
            .zip(b.data.chunks_exact(4))
            .map(|(x, y)| (0..3).map(|c| x[c].abs_diff(y[c]) as u64).sum::<u64>())
            .sum();
        let mean = total as f64 / (640.0 * 360.0 * 3.0);
        assert!(
            mean < 3.0,
            "NV12 differs from BGRA by {mean:.2} levels on average"
        );
        // The CPU conversion (for the CPU compositor) agrees with the shader.
        let cpu = nv12.to_bgra();
        let total: u64 = cpu
            .data
            .chunks_exact(4)
            .zip(b.data.chunks_exact(4))
            .map(|(x, y)| (0..3).map(|c| x[c].abs_diff(y[c]) as u64).sum::<u64>())
            .sum();
        assert!((total as f64 / (640.0 * 360.0 * 3.0)) < 3.0);
        crate::media::ffmpeg::release_decoders();
    }

    /// Export frames are converted to the encoder's YUV on the GPU; they must match FFmpeg's
    /// own conversion of the same picture to a level. (Its default bicubic filter shrinks colour
    /// a little differently at sharp colour edges, up to 9 levels there and 0.3 on average; the
    /// GPU averages each 2x2 block, like FFmpeg's `area`.)
    #[test]
    #[cfg_attr(
        not(target_os = "macos"),
        ignore = "needs a GPU adapter and FFmpeg; run with --ignored on a machine that has them"
    )]
    fn gpu_nv12_output_matches_ffmpeg_conversion() {
        use std::io::{Read, Write};
        let (w, h) = (640usize, 360usize);
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("pattern.mp4");
        let ffmpeg = crate::media::ffmpeg::ffmpeg_path().unwrap();
        // Colour bars, gradients, moving shapes and text: sharp colour edges included.
        let status = std::process::Command::new(ffmpeg)
            .args(["-v", "error", "-f", "lavfi", "-i"])
            .arg(format!("testsrc2=size={w}x{h}:rate=30"))
            .args([
                "-t", "1", "-pix_fmt", "yuv444p", "-c:v", "libx264", "-qp", "0", "-y",
            ])
            .arg(&path)
            .status()
            .unwrap();
        assert!(status.success());
        let limit = DecodeLimit {
            max_width: w as u32,
            max_height: h as u32,
            max_rate: 30,
            interactive: true,
            yuv: false,
        };
        let picture = crate::media::ffmpeg::decode_bgra_limited(&path, 500_000, limit).unwrap();
        let compositor = Compositor::new().unwrap();
        let scene = Scene {
            width: w as u32,
            height: h as u32,
            background: [0.0, 0.0, 0.0, 1.0],
            layers: vec![crate::render::Layer::placed(
                picture, 0, 0, w as u32, h as u32,
            )],
        };
        let bgra = compositor.composite(&scene).unwrap();
        let nv12 = compositor.composite_nv12(&scene).unwrap();
        assert_eq!(nv12.format, crate::media::PixelFormat::Nv12);
        assert_eq!((nv12.stride as usize, nv12.data.len()), (w, w * h * 3 / 2));
        // FFmpeg's conversion, as the export ran it, with a box filter for colour.
        let mut child = std::process::Command::new(ffmpeg)
            .args([
                "-v",
                "error",
                "-f",
                "rawvideo",
                "-pix_fmt",
                "bgra",
                "-video_size",
            ])
            .arg(format!("{w}x{h}"))
            .args(["-i", "pipe:0", "-vf"])
            .arg("scale=out_color_matrix=bt709:out_range=tv:flags=area,format=yuv420p")
            .args(["-f", "rawvideo", "pipe:1"])
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let mut stdin = child.stdin.take().unwrap();
        let pixels = bgra.data.clone();
        let feed = std::thread::spawn(move || stdin.write_all(&pixels).unwrap());
        let mut expected = Vec::new();
        child
            .stdout
            .take()
            .unwrap()
            .read_to_end(&mut expected)
            .unwrap();
        feed.join().unwrap();
        assert!(child.wait().unwrap().success());
        assert_eq!(expected.len(), w * h * 3 / 2);
        // (worst, mean) difference in levels.
        let differ = |a: &mut dyn Iterator<Item = (u8, u8)>| {
            let (mut worst, mut total, mut count) = (0u8, 0u64, 0u64);
            for (x, y) in a {
                worst = worst.max(x.abs_diff(y));
                total += x.abs_diff(y) as u64;
                count += 1;
            }
            (worst, total as f64 / count as f64)
        };
        let quarter = w * h / 4;
        let chroma = &nv12.data[w * h..];
        let luma = differ(
            &mut nv12.data[..w * h]
                .iter()
                .copied()
                .zip(expected[..w * h].iter().copied()),
        );
        let cb = differ(
            &mut chroma
                .iter()
                .step_by(2)
                .copied()
                .zip(expected[w * h..][..quarter].iter().copied()),
        );
        let cr = differ(
            &mut chroma[1..]
                .iter()
                .step_by(2)
                .copied()
                .zip(expected[w * h + quarter..].iter().copied()),
        );
        println!("luma {luma:?}, cb {cb:?}, cr {cr:?} (worst, mean levels)");
        for plane in [luma, cb, cr] {
            assert!(plane.0 <= 1 && plane.1 < 0.05, "differs: {plane:?}");
        }
    }

    /// A recording with screen and camera, opened as a project, with `telemetry` files
    /// (name, lines) written into it.
    fn telemetry_project(dir: &Path, telemetry: &[(&str, &[&str])]) -> (PathBuf, EditDocument) {
        let recording = project_with_tracks(dir, true);
        std::fs::create_dir_all(recording.join("telemetry")).unwrap();
        for (name, lines) in telemetry {
            let mut text = lines.join("\n");
            text.push('\n');
            std::fs::write(recording.join("telemetry").join(name), text).unwrap();
        }
        let (folder, reader) = opened(&recording);
        let mut document = reader.document().clone();
        document.zooms.clear();
        (folder, document)
    }

    fn screen_uv(scene: &Scene) -> (f32, f32, f32, f32) {
        let screen = scene
            .layers
            .iter()
            .find(|l| l.role == crate::render::LayerRole::Screen)
            .unwrap();
        (screen.uv_x, screen.uv_y, screen.uv_w, screen.uv_h)
    }

    const ONE_WINDOW: &str = r#"{"version":1,"seq":1,"t_us":0,"kind":"front","window":"0x1","role":"window","bounds":{"norm_x":0.0,"norm_y":0.0,"norm_w":0.5,"norm_h":0.5}}"#;

    #[test]
    fn the_screen_crops_to_the_active_window_and_zooms_inside_it() {
        let dir = tempfile::tempdir().unwrap();
        let (folder, mut document) =
            telemetry_project(dir.path(), &[("windows.jsonl", &[ONE_WINDOW])]);
        let base = document.layout.screen_crop_uv();
        let cropped = screen_uv(
            &scenes(&folder, document.clone(), 320, 180)
                .scene_at(500_000)
                .unwrap(),
        );
        // The window's top-left quarter, padded, in the screen's own shape.
        assert!(
            cropped.2 < 0.6 && cropped.0 == 0.0 && cropped.1 == 0.0,
            "{cropped:?}"
        );
        assert!((cropped.2 / cropped.3 - base.2 / base.3).abs() < 1e-3);
        // A 2x zoom on the window's middle works inside the crop and stays on its target.
        let recording = document.assets[0].id.clone();
        let zoom = crate::zoom::ZoomKeyframe {
            id: "z".into(),
            source_start_us: 0,
            source_end_us: 2_000_000,
            center_x: 0.25,
            center_y: 0.25,
            scale: 2.0,
            transition_us: 0,
            origin: crate::zoom::ZoomOrigin::Click,
            contributing_event_seqs: Vec::new(),
            source: crate::zoom::ZoomSource::Manual,
            edited_ranges: Vec::new(),
            media: Some(recording.clone()),
            fixed: true,
        };
        document.zooms = vec![zoom];
        let zoomed = screen_uv(
            &scenes(&folder, document.clone(), 320, 180)
                .scene_at(500_000)
                .unwrap(),
        );
        assert!((zoomed.2 - cropped.2 / 2.0).abs() < 1e-4, "{zoomed:?}");
        assert!((zoomed.0 + zoomed.2 / 2.0 - 0.25).abs() < 1e-4);
        // Off for the whole video, or for this stretch: the layout's own crop.
        document.zooms.clear();
        document.layout.window_crop = false;
        let off = screen_uv(
            &scenes(&folder, document.clone(), 320, 180)
                .scene_at(500_000)
                .unwrap(),
        );
        assert_eq!(off, base);
        document.layout.window_crop = true;
        document.layout.window_crop_off = vec![crate::window_crop::CropOffRange {
            media: Some(recording),
            source_start_us: 0,
            source_end_us: 2_000_000,
        }];
        let stretch = screen_uv(
            &scenes(&folder, document, 320, 180)
                .scene_at(500_000)
                .unwrap(),
        );
        assert_eq!(stretch, base);
    }

    #[test]
    fn a_portrait_screen_looks_where_the_clicks_are() {
        let dir = tempfile::tempdir().unwrap();
        // A click near the left at 0.2 s, one near the right at 1.6 s.
        let (left, right) = (
            click_line(0, 200_000, 0.1, 0.5),
            click_line(1, 1_600_000, 0.9, 0.5),
        );
        let (folder, mut document) = telemetry_project(
            dir.path(),
            &[
                ("geometry.jsonl", &[GEOMETRY]),
                ("events.jsonl", &[left.as_str(), right.as_str()]),
            ],
        );
        document.layout.aspect_ratio = "9:16".into();
        document.layout.window_crop = false;
        document.layout.screen_crop_bottom = 0.0;
        document.layouts.base = crate::layouts::Layout::ScreenOnly(Default::default());
        let uv = |document: &EditDocument, t: u64| {
            screen_uv(
                &scenes(&folder, document.clone(), 180, 320)
                    .scene_at(t)
                    .unwrap(),
            )
        };
        // Filled, the square screen shows a little over half its width.
        let at_first = uv(&document, 500_000);
        assert!((at_first.2 - 0.5625).abs() < 0.01, "{at_first:?}");
        assert!(at_first.0 < 0.01, "on the left click: {at_first:?}");
        let at_second = uv(&document, 1_700_000);
        assert!(
            at_second.0 + at_second.2 > 0.99,
            "on the right click: {at_second:?}"
        );
        // Off, the middle throughout.
        let mut still = document.clone();
        still.short_layout = Some(crate::shorts::ShortLayout {
            follow_action: false,
            ..Default::default()
        });
        for t in [500_000, 1_700_000] {
            let middle = uv(&still, t);
            assert!((middle.0 + middle.2 / 2.0 - 0.5).abs() < 0.01, "{middle:?}");
        }
    }

    #[test]
    fn side_by_side_on_a_landscape_video_cuts_both_sides_equally() {
        let dir = tempfile::tempdir().unwrap();
        let (left, right) = (
            click_line(0, 200_000, 0.1, 0.5),
            click_line(1, 1_600_000, 0.9, 0.5),
        );
        let (folder, mut document) = telemetry_project(
            dir.path(),
            &[
                ("geometry.jsonl", &[GEOMETRY]),
                ("events.jsonl", &[left.as_str(), right.as_str()]),
            ],
        );
        document.layout.window_crop = false;
        document.layout.screen_crop_bottom = 0.0;
        // A camera wide enough that the square test screen is cut at its sides.
        document.layouts.base = crate::layouts::Layout::SideBySide(crate::layouts::SideBySide {
            camera_pct: 60.0,
            ..Default::default()
        });
        for t in [500_000, 1_700_000] {
            let view = screen_uv(
                &scenes(&folder, document.clone(), 320, 180)
                    .scene_at(t)
                    .unwrap(),
            );
            assert!(view.2 < 0.9, "the sides are cut: {view:?}");
            assert!((view.0 + view.2 / 2.0 - 0.5).abs() < 0.01, "{view:?}");
        }
    }

    /// A click at (x, y) of the source at `t_us`, as an old recorder wrote it.
    fn click_line(seq: u32, t_us: u64, x: f64, y: f64) -> String {
        format!(
            r#"{{"version":1,"seq":{seq},"t_us":{t_us},"geometry_id":"g1","kind":"click","norm_x":{x},"norm_y":{y},"inside_source":true,"visible":true}}"#
        )
    }

    const GEOMETRY: &str = r#"{"geometry_id":"g1","t_us":0,"physical_width":64,"physical_height":64,"scale_factor":1,"crop_x":0,"crop_y":0,"crop_width":64,"crop_height":64}"#;

    #[test]
    fn the_bubble_fades_out_while_clicks_land_under_it() {
        let dir = tempfile::tempdir().unwrap();
        // The default bubble sits bottom left; (0.08, 0.7) of the screen is under it.
        let under = click_line(0, 1_000_000, 0.08, 0.7);
        let (folder, mut document) = telemetry_project(
            dir.path(),
            &[
                ("geometry.jsonl", &[GEOMETRY]),
                ("events.jsonl", &[under.as_str()]),
            ],
        );
        let webcam_layers = |document: &EditDocument, t: u64| {
            scenes(&folder, document.clone(), 320, 180)
                .scene_at(t)
                .unwrap()
                .layers
                .iter()
                .filter(|l| l.role == crate::render::LayerRole::Webcam)
                .map(|l| l.opacity)
                .collect::<Vec<_>>()
        };
        assert_eq!(webcam_layers(&document, 200_000), vec![1.0]);
        assert!(
            webcam_layers(&document, 1_000_000).is_empty(),
            "hidden at the click"
        );
        // Fading in between.
        let fading = webcam_layers(&document, 700_000);
        assert!(
            fading.len() == 1 && fading[0] > 0.0 && fading[0] < 1.0,
            "{fading:?}"
        );
        // A click elsewhere leaves it alone; so does switching it off.
        document.layout.webcam_auto_hide = false;
        assert_eq!(webcam_layers(&document, 1_000_000), vec![1.0]);
        let elsewhere = click_line(0, 1_000_000, 0.9, 0.2);
        std::fs::create_dir_all(dir.path().join("b")).unwrap();
        let (folder, document) = telemetry_project(
            &dir.path().join("b"),
            &[
                ("geometry.jsonl", &[GEOMETRY]),
                ("events.jsonl", &[elsewhere.as_str()]),
            ],
        );
        let scene = scenes(&folder, document, 320, 180)
            .scene_at(1_000_000)
            .unwrap();
        assert!(scene
            .layers
            .iter()
            .any(|l| l.role == crate::render::LayerRole::Webcam));
    }

    /// The screen sits beside a big tall card, so work where the card stands is not under it.
    #[test]
    fn a_tall_card_beside_the_screen_never_hides() {
        let dir = tempfile::tempdir().unwrap();
        let clicks = [
            click_line(0, 1_000_000, 0.85, 0.5),
            click_line(1, 1_050_000, 0.5, 0.5),
        ];
        let (folder, mut document) = telemetry_project(
            dir.path(),
            &[
                ("geometry.jsonl", &[GEOMETRY]),
                ("events.jsonl", &[clicks[0].as_str(), clicks[1].as_str()]),
            ],
        );
        let webcam_shows = |document: &EditDocument| {
            scenes(&folder, document.clone(), 320, 180)
                .scene_at(1_000_000)
                .unwrap()
                .layers
                .iter()
                .any(|l| l.role == crate::render::LayerRole::Webcam && l.opacity == 1.0)
        };
        document.layouts.base = crate::layouts::built_in("Tall card").unwrap();
        assert!(webcam_shows(&document));
        // In the middle it stands over the screen: it still gets out of the way.
        let crate::layouts::Layout::Bubble(card) = &mut document.layouts.base else {
            unreachable!()
        };
        card.spot = crate::layouts::BubbleSpot::Center;
        assert!(!webcam_shows(&document));
    }

    #[test]
    fn clicks_sound_on_their_own_quiet_lane_that_mutes() {
        let dir = tempfile::tempdir().unwrap();
        let lines = [
            click_line(0, 1_000_000, 0.9, 0.2),
            click_line(1, 1_050_000, 0.5, 0.5),
        ];
        let (folder, mut document) = telemetry_project(
            dir.path(),
            &[
                ("geometry.jsonl", &[GEOMETRY]),
                ("events.jsonl", &[lines[0].as_str(), lines[1].as_str()]),
            ],
        );
        document.audio.sound_effects.clicks = true;
        // The click's own level, not raised by a new project's loudness normalization.
        document.audio.normalize = false;
        let effects = crate::sound_effects::plan(&document);
        // Two presses 50 ms apart: one click sound.
        assert_eq!(effects.len(), 1, "{effects:?}");
        assert_eq!(effects[0].at_us, 1_000_000);
        let read = |document: &EditDocument| {
            let mixer = AudioMixer::new(&folder, document).unwrap();
            let start = 48_000 - 2_400;
            let mut samples = Vec::new();
            for chunk in 0..2 {
                samples.extend(mixer.read_frames(start + chunk * 4_800, 4_800).unwrap());
            }
            samples
        };
        let with = read(&document);
        document.audio.sound_effects.muted = true;
        assert!(crate::sound_effects::plan(&document).is_empty());
        let without = read(&document);
        let differences: Vec<i32> = with
            .iter()
            .zip(&without)
            .map(|(a, b)| (*a as i32 - *b as i32).abs())
            .collect();
        // Silent before the click, a click just after it, and quiet.
        assert!(differences[..4_800].iter().all(|&d| d == 0));
        let loudest = *differences.iter().max().unwrap();
        assert!(loudest > 300, "{loudest}");
        assert!(loudest < (0.13 * 32_767.0) as i32, "{loudest}");
    }

    /// A short of a recording whose 16:9 camera (160x90, red) has the speaker right of centre
    /// (blue, columns 88-120, a face track saying so), with the camera taking 70% of the frame.
    fn off_centre_face_short(dir: &Path) -> (PathBuf, EditDocument) {
        use crate::face::{FaceBox, FaceSample, FaceTrack};
        let frames: Vec<VideoFrame> = (0..20)
            .map(|_| {
                let mut frame = VideoFrame::solid(160, 90, 0, 0, 255, 0).unwrap();
                for y in 0..90u32 {
                    for x in 88..120u32 {
                        let i = (y * frame.stride + x * 4) as usize;
                        frame.data[i..i + 3].copy_from_slice(&[255, 0, 0]);
                    }
                }
                frame
            })
            .collect();
        let (root, reader) = opened(&project_with_camera(dir, Some(frames)));
        let base = reader.history().current.clone();
        let (asset, stream) = crate::face::camera_streams(&base).remove(0);
        let face = FaceBox {
            x: 0.55,
            y: 0.2,
            w: 0.2,
            h: 0.5,
            eye_y: 0.4,
            score: 0.9,
        };
        crate::face::save_track(
            &root,
            &FaceTrack {
                version: crate::face::TRACK_VERSION,
                asset,
                stream,
                source: String::new(),
                model: "test".into(),
                sample_us: crate::face::SAMPLE_US,
                samples: (0..8)
                    .map(|i| FaceSample {
                        t_us: i * crate::face::SAMPLE_US,
                        face: Some(face),
                    })
                    .collect(),
            },
        )
        .unwrap();
        let mut document = base.clone();
        document.sequence =
            crate::shorts::slice_sequence(&base.sequence, &base.assets, 300_000, 1_200_000);
        document.layout.aspect_ratio = "9:16".into();
        document.short_layout = Some(crate::shorts::ShortLayout::default());
        document.layouts.base = crate::layouts::Layout::SideBySide(crate::layouts::SideBySide {
            camera_first: true,
            camera_pct: 70.0,
            ..Default::default()
        });
        (root, document)
    }

    /// A take short (a camera, no screen recording) with a graphic in the split's screen part:
    /// the camera keeps its own part as it does beside a screen, rather than filling the frame
    /// behind the graphic.
    #[test]
    fn a_graphic_in_the_split_keeps_the_camera_in_its_part() {
        use crate::shorts::GraphicSlot;
        let dir = tempfile::tempdir().unwrap();
        let (root, mut document) = off_centre_face_short(dir.path());
        for track in &mut document.sequence.tracks {
            track.clips.retain(|c| c.stream != "screen");
        }
        document.layouts.base = crate::layouts::Layout::SideBySide(crate::layouts::SideBySide {
            camera_first: true,
            camera_pct: 35.0,
            ..Default::default()
        });
        let graphic =
            crate::graphics::create(&root, "title", None, &serde_json::Map::new()).unwrap();
        let mut track =
            crate::sequence::Track::new("tg".to_string(), crate::sequence::TrackKind::Video);
        track.clips.push(Clip {
            mix: Default::default(),
            grade: None,
            id: "g1".into(),
            asset: graphic.id.clone(),
            stream: "picture".into(),
            start_us: 0,
            in_us: 0,
            duration_us: 800_000,
            link: None,
            follows: None,
            fit: crate::sequence::Fit::Contain,
            speed: 1.0,
        });
        document.assets.push(graphic);
        document.sequence.tracks.push(track);
        let camera_rect = |document: &EditDocument| {
            let scene = scenes(&root, document.clone(), 1080, 1920)
                .scene_at(400_000)
                .unwrap();
            let layer = scene
                .layers
                .iter()
                .find(|l| l.role == crate::render::LayerRole::Webcam)
                .expect("a camera layer")
                .clone();
            (layer.x, layer.y, layer.width, layer.height)
        };
        // Over the whole frame the camera has no screen to share it with.
        assert_eq!(camera_rect(&document), (0, 0, 1080, 1920));
        let layout = document.short_layout.as_mut().unwrap();
        layout
            .graphic_slots
            .insert("g1".into(), GraphicSlot::Screen);
        assert_eq!(camera_rect(&document), (0, 0, 1080, 672));
    }

    /// A graphic marked behind the person (LAY-5) goes over the camera's room and under its
    /// person: the person is drawn again over it from the camera's matte, under the captions.
    #[test]
    fn a_graphic_behind_the_person_has_the_person_drawn_over_it() {
        use crate::render::LayerRole;
        let dir = tempfile::tempdir().unwrap();
        let (root, mut document) = off_centre_face_short(dir.path());
        for track in &mut document.sequence.tracks {
            track.clips.retain(|c| c.stream != "screen");
        }
        let graphic =
            crate::graphics::create(&root, "title", None, &serde_json::Map::new()).unwrap();
        let mut track =
            crate::sequence::Track::new("tg".to_string(), crate::sequence::TrackKind::Video);
        track.clips.push(Clip {
            mix: Default::default(),
            grade: None,
            id: "g1".into(),
            asset: graphic.id.clone(),
            stream: "picture".into(),
            start_us: 0,
            in_us: 0,
            duration_us: 800_000,
            link: None,
            follows: None,
            fit: crate::sequence::Fit::Contain,
            speed: 1.0,
        });
        document.assets.push(graphic);
        document.sequence.tracks.push(track);
        document.captions.enabled = true;
        // The person is the left half of every camera picture.
        let (asset, stream) = crate::face::camera_streams(&document).remove(0);
        let camera = document.asset(&asset).unwrap().clone();
        let mut mattes = crate::face::matte::MatteTrack {
            asset: asset.clone(),
            stream: stream.clone(),
            source: format!("{}|{}", camera.path, camera.duration_us),
            covered: vec![(0, camera.duration_us)],
            frames: Vec::new(),
        };
        let side = crate::face::matte::SIZE;
        let left: Vec<u8> = (0..side * side)
            .map(|i| if i % side < side / 2 { 255 } else { 0 })
            .collect();
        for i in 0..30 {
            mattes.push(i * 100_000, &left);
        }
        crate::face::matte::save_track(&root, &mattes).unwrap();

        let roles = |document: &EditDocument| {
            let scene = scenes(&root, document.clone(), 540, 960)
                .scene_at(400_000)
                .unwrap();
            scene
                .layers
                .iter()
                .map(|l| (l.role, l.shares.is_some(), l.matte.is_some()))
                .collect::<Vec<_>>()
        };
        let plain = roles(&document);
        assert_eq!(
            plain.iter().filter(|r| r.0 == LayerRole::Webcam).count(),
            1,
            "{plain:?}"
        );
        document.effects.push(crate::effects::ScreenEffect {
            id: "e1".into(),
            kind: crate::effects::EffectKind::BehindPerson,
            asset: None,
            start_us: 0,
            end_us: 0,
            area: crate::effects::Area {
                x: 0.0,
                y: 0.0,
                w: 1.0,
                h: 1.0,
            },
            amount: None,
            graphic: Some("g1".into()),
            hype: None,
        });
        let behind = roles(&document);
        let at = |role: LayerRole, shared: bool| {
            behind
                .iter()
                .position(|r| r.0 == role && r.1 == shared)
                .unwrap_or_else(|| panic!("{role:?} in {behind:?}"))
        };
        let (camera, graphic, person) = (
            at(LayerRole::Webcam, false),
            at(LayerRole::Overlay, false),
            at(LayerRole::Webcam, true),
        );
        assert!(camera < graphic && graphic < person, "{behind:?}");
        assert!(behind[person].2, "the person is cut out by the matte");
        if let Some(caption) = behind.iter().position(|r| r.0 == LayerRole::Caption) {
            assert!(caption > person, "captions stay on top: {behind:?}");
        }
    }

    /// The document with its camera clips framed by hand, in the middle.
    fn framed_by_hand(document: &EditDocument) -> EditDocument {
        let mut manual = document.clone();
        let cameras: Vec<String> = document
            .sequence
            .tracks
            .iter()
            .flat_map(|t| &t.clips)
            .filter(|c| c.stream == "webcam")
            .map(|c| c.id.clone())
            .collect();
        assert!(!cameras.is_empty());
        for id in cameras {
            manual.layout.camera_clips.insert(id, Default::default());
        }
        manual
    }

    fn camera_uv(scene: &Scene) -> (f32, f32, f32, f32) {
        let layer = scene
            .layers
            .iter()
            .find(|l| l.role == crate::render::LayerRole::Webcam)
            .expect("a camera layer");
        // The camera is mirrored by default: the window is the same, read right to left.
        if layer.uv_w < 0.0 {
            (layer.uv_x + layer.uv_w, layer.uv_y, -layer.uv_w, layer.uv_h)
        } else {
            (layer.uv_x, layer.uv_y, layer.uv_w, layer.uv_h)
        }
    }

    /// The preview (smaller, decoding the camera at half size) and export cut a short's camera
    /// around the face identically; manual framing keeps the centre crop.
    #[test]
    fn a_shorts_camera_is_framed_on_an_off_centre_face_in_preview_and_export_alike() {
        let dir = tempfile::tempdir().unwrap();
        let (root, document) = off_centre_face_short(dir.path());
        let preview = scenes(&root, document.clone(), 360, 640).with_decode_limit(DecodeLimit {
            max_width: 80,
            max_height: 45,
            max_rate: 0,
            interactive: true,
            yuv: false,
        });
        let export = scenes(&root, document.clone(), 1080, 1920);
        let at = 400_000;
        let (px, py, pw, ph) = camera_uv(&preview.scene_at(at).unwrap());
        let (ex, ey, ew, eh) = camera_uv(&export.scene_at(at).unwrap());
        for (a, b) in [(px, ex), (py, ey), (pw, ew), (ph, eh)] {
            assert!((a - b).abs() < 1e-3, "preview {a} vs export {b}");
        }
        // The camera spot is 1080x1344: a window 0.45 of the camera's width, centred on the
        // face at 0.65 rather than on the middle.
        assert!((ew - 0.45).abs() < 0.01, "{ew}");
        assert!((ex + ew / 2.0 - 0.65).abs() < 1e-3, "{ex}");
        // That clip framed by hand, in the middle: the old centre crop.
        let manual = framed_by_hand(&document);
        let (mx, ..) = camera_uv(&scenes(&root, manual, 1080, 1920).scene_at(at).unwrap());
        assert!((mx - (1.0 - ew) / 2.0).abs() < 1e-3, "{mx}");
        crate::media::release_decoders();
    }

    /// Footage without a camera (gaming, say) has no face track to find and nothing changes.
    #[test]
    fn a_recording_without_a_camera_has_no_face_track() {
        let dir = tempfile::tempdir().unwrap();
        let (root, reader) = opened(&project_with_tracks(dir.path(), false));
        let document = reader.history().current.clone();
        assert!(crate::face::camera_streams(&document).is_empty());
        assert!(crate::face::status(&root, &document).is_empty());
        crate::face::ensure(&root, &document, true);
        assert!(!root.join(crate::face::FACES_DIR).exists());
    }

    /// The same, drawn: the middle of the camera band is the face (blue) in preview and
    /// export, where the centre crop shows the red beside it.
    #[test]
    #[cfg_attr(
        not(target_os = "macos"),
        ignore = "needs a GPU adapter and FFmpeg; run with --ignored on a machine that has them"
    )]
    fn gpu_a_shorts_camera_shows_the_off_centre_face_in_preview_and_export() {
        let dir = tempfile::tempdir().unwrap();
        let (root, document) = off_centre_face_short(dir.path());
        let compositor = Compositor::new().unwrap();
        let middle = |document: EditDocument, w: u32, h: u32, limit: DecodeLimit| {
            let scene = scenes(&root, document, w, h)
                .with_decode_limit(limit)
                .scene_at(400_000)
                .unwrap();
            let frame = compositor.composite(&scene).unwrap();
            // The middle of the camera band (the top 70%).
            let i = ((h * 35 / 100) * frame.stride + (w / 2) * 4) as usize;
            (frame.data[i], frame.data[i + 1], frame.data[i + 2])
        };
        let small = DecodeLimit {
            max_width: 80,
            max_height: 45,
            max_rate: 0,
            interactive: true,
            yuv: false,
        };
        for (b, g, r) in [
            middle(document.clone(), 360, 640, small),
            middle(document.clone(), 1080, 1920, DecodeLimit::NONE),
        ] {
            assert!(b > 180 && r < 80 && g < 80, "the face: b{b} g{g} r{r}");
        }
        let manual = framed_by_hand(&document);
        let (b, _, r) = middle(manual, 1080, 1920, DecodeLimit::NONE);
        assert!(r > 180 && b < 80, "the centre crop misses it: b{b} r{r}");
        crate::media::release_decoders();
    }

    #[test]
    fn status_json_omits_pixels() {
        let json = serde_json::to_value(ExportStatus::idle()).unwrap();
        assert!(json.get("pixels").is_none());
        assert!(json.get("samples").is_none());
        assert_eq!(json["state"], "idle");
    }

    /// Draws the looks of STY-3 the app itself makes (the tall cards, a key line, the effects)
    /// over a copied recording with a screen and a webcam, both shapes, for looking at.
    /// `AEROEDITS_LOOKS=<copied .aero>`, `AEROEDITS_LOOKS_OUT=<folder>`.
    #[test]
    #[ignore = "set AEROEDITS_LOOKS to a copied recording"]
    fn new_looks_probe() {
        use crate::effects::{Area, EffectKind, Hype, ScreenEffect};
        use crate::layouts::Layout;
        let out = PathBuf::from(std::env::var("AEROEDITS_LOOKS_OUT").unwrap());
        let work = tempfile::tempdir().unwrap();
        let recording = PathBuf::from(std::env::var("AEROEDITS_LOOKS").unwrap());
        let folder = crate::project::folder::create_project_folder(
            &work.path().join("projects"),
            "Looks",
            Some(&recording),
        )
        .unwrap();
        let reader = crate::project::ProjectReader::open(&folder).unwrap();
        let base = reader.document().clone();
        let asset = reader.summary.assets[0].id.clone();
        let key = format!("{asset}.mic");
        let words = ["this", "one", "line", "changes", "everything"]
            .iter()
            .enumerate()
            .map(|(i, w)| crate::transcript::test_word(w, i as u64 * 500, i as u64 * 500 + 450))
            .collect();
        crate::transcript::store::save_transcript(
            &folder,
            &crate::transcript::Transcript::new(
                key,
                crate::transcript::ProviderKind::ElevenLabs,
                "scribe_v2".into(),
                None,
                words,
            ),
        )
        .unwrap();
        let effect = |kind, area: [f32; 4], color: Option<&str>| ScreenEffect {
            id: "fx1".into(),
            kind,
            asset: Some(asset.clone()),
            start_us: 0,
            end_us: 2_400_000,
            area: Area {
                x: area[0],
                y: area[1],
                w: area[2],
                h: area[3],
            },
            amount: None,
            graphic: None,
            hype: color.map(|c| Hype {
                color: Some(c.into()),
                ..Default::default()
            }),
        };
        let whole = [0.0, 0.0, 1.0, 1.0];
        let named = |name: &str| crate::layouts::built_in(name).unwrap();
        let alone = || Layout::CameraOnly(Default::default());
        let looks: Vec<(&str, Layout, bool, Option<ScreenEffect>, u64)> = vec![
            ("tall", named("Tall card"), false, None, 1_200_000),
            (
                "tall-corner",
                named("Tall card, corner"),
                false,
                None,
                1_200_000,
            ),
            ("key-line", alone(), true, None, 1_200_000),
            (
                "marker",
                Layout::default(),
                false,
                Some(effect(EffectKind::Marker, [0.27, 0.104, 0.3, 0.03], None)),
                1_200_000,
            ),
            (
                "verdict-yes",
                Layout::default(),
                true,
                Some(effect(EffectKind::Verdict, whole, None)),
                1_200_000,
            ),
            (
                "verdict-no",
                Layout::default(),
                true,
                Some(effect(EffectKind::Verdict, whole, Some("#E5262E"))),
                1_200_000,
            ),
            (
                "fail-face",
                Layout::default(),
                false,
                Some(effect(EffectKind::FailFace, whole, None)),
                2_200_000,
            ),
            (
                "clear-in",
                alone(),
                false,
                Some(effect(EffectKind::ClearIn, whole, None)),
                600_000,
            ),
            (
                "clear-in-later",
                alone(),
                false,
                Some(effect(EffectKind::ClearIn, whole, None)),
                2_000_000,
            ),
        ];
        for (shape, w, h) in [("wide", 960, 540), ("tall", 540, 960)] {
            for (name, layout, captions, effect, at) in &looks {
                let mut document = base.clone();
                document.layout.aspect_ratio = if h > w { "9:16" } else { "16:9" }.into();
                document.layouts.base = layout.clone();
                document.captions.enabled = *captions;
                document.captions.soft_shade = true;
                document.captions.emphasis = true;
                document.effects = effect.clone().into_iter().collect();
                let scene = scenes(&folder, document, w, h).scene_at(*at).unwrap();
                let frame = crate::render::Compositor::composite_cpu(&scene).unwrap();
                image::RgbImage::from_fn(frame.width, frame.height, |x, y| {
                    let i = (y * frame.stride + x * 4) as usize;
                    image::Rgb([frame.data[i + 2], frame.data[i + 1], frame.data[i]])
                })
                .save(out.join(format!("{name}-{shape}.png")))
                .unwrap();
            }
        }
    }

    /// Draws a stretch of a project as a vertical clip or as the video, for looking at.
    /// `AEROEDITS_FACE_PROBE=<copied project>`, `AEROEDITS_FACE_RANGE=0-21`,
    /// `AEROEDITS_FACE_AT=1.5,4` (seconds into it), `AEROEDITS_FACE_OUT=<folder>`.
    #[test]
    #[ignore = "set AEROEDITS_FACE_PROBE to a copied project folder"]
    fn face_probe() {
        let var = |name: &str| std::env::var(name).unwrap();
        let root = PathBuf::from(var("AEROEDITS_FACE_PROBE"));
        let out = PathBuf::from(var("AEROEDITS_FACE_OUT"));
        let reader = crate::project::ProjectReader::open(&root).unwrap();
        let base = reader.document().clone();
        let range = var("AEROEDITS_FACE_RANGE");
        let (from, to) = range.split_once('-').unwrap();
        let us = |s: &str| (s.trim().parse::<f64>().unwrap() * 1e6) as u64;
        let (from, to) = (us(from), us(to));
        let portrait = std::env::var("AEROEDITS_FACE_VIDEO").is_err();
        let document = if portrait {
            let media = base
                .sequence
                .video_tracks()
                .find_map(|t| t.clip_at(from))
                .map(|c| (c.asset.clone(), c.local_us(from).unwrap()))
                .unwrap();
            let clock = base.asset_clock(&media.0);
            let end = clock
                .edited_range_to_source(from, to)
                .last()
                .map_or(media.1 + to - from, |r| r.1);
            let short: crate::shorts::Short = serde_json::from_value(serde_json::json!({
                "id": "probe", "title": "Probe", "media": media.0,
                "sourceStartUs": media.1, "sourceEndUs": end
            }))
            .unwrap();
            crate::shorts::short_document(&base, &short, true).unwrap()
        } else {
            base
        };
        let (w, h) = if portrait { (540, 960) } else { (960, 540) };
        let missing =
            crate::graphics::render::specs_for(&root, &document, (w, h), Default::default());
        println!("PROBE {} graphics", missing.len());
        for spec in &missing {
            let state = match crate::graphics::render::lookup(spec) {
                crate::graphics::render::Lookup::Ready(_) => "ready",
                crate::graphics::render::Lookup::Stale(..) => "old",
                crate::graphics::render::Lookup::Pending => "pending",
            };
            println!("PROBE {} {}x{} {state}", spec.name, spec.width, spec.height);
        }
        let evaluator = scenes(&root, document, w, h);
        for at in var("AEROEDITS_FACE_AT").split(',').map(us) {
            let scene = evaluator.scene_at(at).unwrap();
            let frame = crate::render::Compositor::composite_cpu(&scene).unwrap();
            let picture = image::RgbImage::from_fn(frame.width, frame.height, |x, y| {
                let i = (y * frame.stride + x * 4) as usize;
                image::Rgb([frame.data[i + 2], frame.data[i + 1], frame.data[i]])
            });
            let name = format!(
                "{}-{:07}.png",
                if portrait { "clip" } else { "video" },
                at / 1000
            );
            picture.save(out.join(name)).unwrap();
        }
        for (key, moved) in evaluator.graphic_moves.borrow().iter() {
            println!("PROBE {} {moved:?}", key.0);
        }
    }
}
