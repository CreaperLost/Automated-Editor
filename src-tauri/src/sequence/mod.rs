//! The timeline, as editors like Premiere have it: **assets** (things that can be played, each
//! with one or more streams on one clock) and a **sequence** of video and audio tracks that
//! hold clips of those streams.
//!
//! A recording is an asset like any imported file: its screen and camera are picture streams,
//! its microphone and system audio are sound streams, all on the recording's own clock. A clip
//! plays one stream from `in_us` for `duration_us`, starting at `start_us` on the timeline.
//! Clips cut from one moment of an asset share a `link`, so they move and trim together until
//! they are unlinked. Picture never carries sound: a video's sound is its own clips on audio
//! tracks, linked to the picture.
//!
//! Features that work in an asset's time (zooms, cursor, transcripts, pauses, webcam focus,
//! chapters, shorts) find the timeline through the clips that play it: see [`clock`].
pub mod clock;
pub mod edit;
pub mod sources;

use serde::{Deserialize, Serialize};

pub const MAX_ASSETS: usize = 512;
pub const MAX_STREAMS: usize = 16;
/// Video tracks and audio tracks, each.
pub const MAX_TRACKS: usize = 16;
pub const MAX_CLIPS: usize = 20_000;
/// How long an image plays when first placed on the timeline.
pub const IMAGE_CLIP_US: u64 = 5_000_000;
/// How long an image can be stretched to.
pub const IMAGE_MAX_US: u64 = 3_600_000_000;
/// Pieces shorter than this are dropped when a cut leaves them (well under a frame).
pub const MIN_PIECE_US: u64 = 10_000;
const MAX_SAFE_US: u64 = 9_007_199_254_740_991;
/// Where the timeline ends at the latest: 48 hours. Mixing and analysis hold per-block state
/// for the whole timeline (gaps too), so its length bounds their memory.
pub const MAX_TIMELINE_US: u64 = 48 * 3_600_000_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AssetKind {
    /// An AeroEdits recording folder: screen, camera, microphone and system audio.
    Recording,
    Video,
    Image,
    Audio,
    /// A motion graphic: a HyperFrames composition in the project's `graphics/<id>/` folder,
    /// which the app renders for the canvas it plays on. Edited like a still (any length up to
    /// [`IMAGE_MAX_US`]), drawn over everything, never cut into.
    Graphic,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StreamKind {
    Picture,
    Sound,
}

/// What a stream stands for, so it is drawn or heard like that part of a recording.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    /// Picture drawn with the canvas layout (size, corners, shadow, crop), zooms and cursor.
    Screen,
    /// Picture drawn in the camera bubble (or full frame under webcam focus).
    Webcam,
    /// Picture drawn over the whole canvas (contain or cover).
    Overlay,
    /// Sound that is speech: it can be transcribed and captioned, and ducks background sound.
    Mic,
    /// Game or desktop sound.
    Background,
    /// A music bed: kept at the project's level under speech when that is set.
    Music,
    /// Sound effects placed by hand or by an agent.
    Effects,
}

impl Role {
    pub fn kind(self) -> StreamKind {
        match self {
            Role::Screen | Role::Webcam | Role::Overlay => StreamKind::Picture,
            Role::Mic | Role::Background | Role::Music | Role::Effects => StreamKind::Sound,
        }
    }
}

/// A half-open range of an asset's own time.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SourceRange {
    pub start_us: u64,
    pub end_us: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Stream {
    /// A recording's own track id (`screen`, `webcam`, `mic`, `system`); for a file,
    /// `picture` or `sound0`, `sound1`, ...
    pub id: String,
    pub kind: StreamKind,
    pub role: Role,
    pub name: String,
    /// A file's sound, extracted once to a 48 kHz WAV, relative to the project root.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audio_path: Option<String>,
    /// A recording's frame rate for this stream, when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fps: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Asset {
    pub id: String,
    /// The file or recording's name, for display.
    pub name: String,
    pub kind: AssetKind,
    /// Where it is, used in place (absolute): a recording's folder or the file.
    pub path: String,
    pub streams: Vec<Stream>,
    /// The asset's length; for an image, how far a clip can be stretched.
    pub duration_us: u64,
    #[serde(default)]
    pub width: u32,
    #[serde(default)]
    pub height: u32,
    /// A recording's pauses: time on its clock that holds no media.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pauses: Vec<SourceRange>,
    /// The file or folder is no longer there. Worked out when the project is read.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub missing: bool,
    /// What it may be used for and where it came from (music and sound effects); none: not
    /// known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub licence: Option<Licence>,
}

/// An imported file's licence. Music in an export must need no credit (George, 21 Oct).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Licence {
    pub kind: LicenceKind,
    /// Where it came from: a site, a pack, "made by me".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum LicenceKind {
    /// CC0: no rights reserved.
    Cc0,
    PublicDomain,
    /// Free to use without credit (a site's own licence, or the user's own work).
    NoCredit,
    /// Needs the author credited.
    CreditRequired,
    /// Not for monetised videos (CC BY-NC and the like), credit or not.
    NonCommercial,
    Unknown,
}

impl LicenceKind {
    /// Usable in an export without crediting anyone.
    pub fn needs_no_credit(self) -> bool {
        matches!(self, Self::Cc0 | Self::PublicDomain | Self::NoCredit)
    }
}

impl Asset {
    pub fn stream(&self, id: &str) -> Option<&Stream> {
        self.streams.iter().find(|s| s.id == id)
    }

    /// A picture with no clock of its own: an image or a graphic, stretched to any length.
    pub fn is_still(&self) -> bool {
        matches!(self.kind, AssetKind::Image | AssetKind::Graphic)
    }

    pub fn is_graphic(&self) -> bool {
        self.kind == AssetKind::Graphic
    }

    pub fn is_recording(&self) -> bool {
        self.kind == AssetKind::Recording
    }

    /// The parts of the asset's clock that hold media, in order: a recording between its
    /// pauses, anything else whole.
    pub fn spans(&self) -> Vec<SourceRange> {
        let mut spans = Vec::new();
        let mut cursor = 0;
        let mut pauses = self.pauses.clone();
        pauses.sort_by_key(|p| p.start_us);
        for pause in pauses {
            if pause.start_us > cursor {
                spans.push(SourceRange {
                    start_us: cursor,
                    end_us: pause.start_us.min(self.duration_us),
                });
            }
            cursor = cursor.max(pause.end_us);
        }
        if cursor < self.duration_us {
            spans.push(SourceRange {
                start_us: cursor,
                end_us: self.duration_us,
            });
        }
        spans.retain(|s| s.end_us > s.start_us);
        spans
    }

    /// The span holding source time `us` (for a clip starting there, the span it may use).
    pub fn span_at(&self, us: u64) -> Option<SourceRange> {
        if self.is_still() {
            return Some(SourceRange {
                start_us: 0,
                end_us: self.duration_us,
            });
        }
        self.spans()
            .into_iter()
            .find(|s| s.start_us <= us && us < s.end_us)
    }

    /// Whether `[in_us, in_us + duration_us)` is media the asset holds, without a pause.
    pub fn holds(&self, in_us: u64, duration_us: u64) -> bool {
        if self.is_still() {
            return in_us == 0 && duration_us <= self.duration_us;
        }
        self.span_at(in_us).is_some_and(|span| {
            in_us
                .checked_add(duration_us)
                .is_some_and(|end| end <= span.end_us)
        })
    }

    /// The length a clip of this asset starts with on the timeline.
    pub fn default_clip_us(&self) -> u64 {
        if self.is_still() {
            IMAGE_CLIP_US
        } else {
            self.duration_us
        }
    }

    /// The first sound stream that is speech, else the first sound stream.
    pub fn speech_stream(&self) -> Option<&Stream> {
        self.streams
            .iter()
            .find(|s| s.role == Role::Mic)
            .or_else(|| self.streams.iter().find(|s| s.kind == StreamKind::Sound))
    }
}

#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum TrackKind {
    #[default]
    Video,
    Audio,
}

impl TrackKind {
    pub fn holds(self, stream: StreamKind) -> bool {
        matches!(
            (self, stream),
            (TrackKind::Video, StreamKind::Picture) | (TrackKind::Audio, StreamKind::Sound)
        )
    }
}

/// How an overlay picture fills the canvas.
#[derive(
    Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq, schemars::JsonSchema,
)]
#[serde(rename_all = "camelCase")]
pub enum Fit {
    /// The whole picture, centred; what is below shows around it.
    #[default]
    Contain,
    /// The whole canvas, cropping the picture's edges.
    Cover,
    /// The canvas's top half, cropping the picture's edges: two clips stacked (GAM-1).
    Top,
    /// The canvas's bottom half, cropping the picture's edges.
    Bottom,
}

impl Fit {
    pub fn is_default(&self) -> bool {
        *self == Fit::Contain
    }
}

/// The slowest and fastest a clip can play.
pub const MIN_SPEED: f64 = 0.25;
pub const MAX_SPEED: f64 = 8.0;

fn normal_speed() -> f64 {
    1.0
}

fn is_normal_speed(speed: &f64) -> bool {
    *speed == 1.0
}

/// `len` of timeline time played at `speed`: how much of the asset's time it takes.
pub fn source_len(len: u64, speed: f64) -> u64 {
    if speed == 1.0 {
        len
    } else {
        (len as f64 * speed).round() as u64
    }
}

/// How long `len` of the asset's time plays for at `speed`.
pub fn timeline_len(len: u64, speed: f64) -> u64 {
    if speed == 1.0 {
        len
    } else {
        (len as f64 / speed).round() as u64
    }
}

/// How far apart in the media two pieces of one stretch played at `speed` can be, after
/// rounding their lengths to whole microseconds of timeline time.
pub fn join_slack(speed: f64) -> u64 {
    if speed == 1.0 {
        0
    } else {
        speed.ceil() as u64
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Clip {
    pub id: String,
    pub asset: String,
    pub stream: String,
    /// Where the clip starts on the timeline.
    pub start_us: u64,
    /// Where in the asset's time it starts.
    pub in_us: u64,
    /// How long it plays on the timeline.
    pub duration_us: u64,
    /// Clips cut from one moment of an asset share this, so they move and trim together.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link: Option<String>,
    /// A sound that came with a graphic (SND-14): that graphic's clip. Moving or deleting the
    /// graphic takes it along; trims and splits leave it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub follows: Option<String>,
    #[serde(default, skip_serializing_if = "Fit::is_default")]
    pub fit: Fit,
    /// How fast it plays its media: 2 plays twice as much of the asset in its duration.
    #[serde(default = "normal_speed", skip_serializing_if = "is_normal_speed")]
    pub speed: f64,
    /// Its sound's own level and fades (SND-1); pictures ignore it.
    #[serde(default, skip_serializing_if = "ClipMix::is_default")]
    pub mix: ClipMix,
    /// Its picture's own colour (GRD-1), instead of the style's; sounds ignore it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grade: Option<crate::style::Grade>,
}

/// A clip's sound: a gain on top of its track's, and fades at its own ends.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase", default)]
pub struct ClipMix {
    /// In dB, -60 to +12; 0 leaves it as recorded.
    #[serde(skip_serializing_if = "is_zero_f32")]
    pub gain_db: f32,
    /// How long it fades in from silence at its start, and out at its end (microseconds).
    #[serde(skip_serializing_if = "is_zero_u64")]
    pub fade_in_us: u64,
    #[serde(skip_serializing_if = "is_zero_u64")]
    pub fade_out_us: u64,
    /// Silent in the output and preview; its gain is kept for when it is unmuted.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub muted: bool,
}

pub const CLIP_GAIN_DB_RANGE: (f32, f32) = (-60.0, 12.0);

fn is_zero_f32(v: &f32) -> bool {
    *v == 0.0
}

fn is_zero_u64(v: &u64) -> bool {
    *v == 0
}

impl ClipMix {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    /// Linear gain: none when muted.
    pub fn gain(&self) -> f64 {
        if self.muted {
            return 0.0;
        }
        10f64.powf(self.gain_db as f64 / 20.0)
    }

    /// Within range, and fades no longer than a clip of `duration_us`.
    pub fn clamped(mut self, duration_us: u64) -> Self {
        self.gain_db = self
            .gain_db
            .clamp(CLIP_GAIN_DB_RANGE.0, CLIP_GAIN_DB_RANGE.1);
        self.fade_in_us = self.fade_in_us.min(duration_us);
        self.fade_out_us = self.fade_out_us.min(duration_us - self.fade_in_us);
        self
    }

    /// The fade's gain `t_us` into a clip of `duration_us`.
    pub fn fade_gain(&self, t_us: f64, duration_us: f64) -> f64 {
        let mut gain = 1.0;
        if self.fade_in_us > 0 {
            gain = (t_us / self.fade_in_us as f64).clamp(0.0, 1.0);
        }
        if self.fade_out_us > 0 {
            gain = gain.min(((duration_us - t_us) / self.fade_out_us as f64).clamp(0.0, 1.0));
        }
        gain
    }
}

impl Clip {
    pub fn end_us(&self) -> u64 {
        self.start_us + self.duration_us
    }

    /// How much of the asset's time it plays.
    pub fn source_len_us(&self) -> u64 {
        source_len(self.duration_us, self.speed)
    }

    pub fn out_us(&self) -> u64 {
        self.in_us + self.source_len_us()
    }

    /// The asset time `offset` into the clip on the timeline.
    pub fn source_offset(&self, offset: u64) -> u64 {
        source_len(offset, self.speed)
    }

    /// The asset time playing at timeline time `us`, if the clip covers it.
    pub fn local_us(&self, us: u64) -> Option<u64> {
        (self.start_us <= us && us < self.end_us()).then(|| {
            (self.in_us + self.source_offset(us - self.start_us))
                .min(self.out_us().saturating_sub(1).max(self.in_us))
        })
    }

    /// Where asset time `source_us` (inside the clip's media) plays on the timeline.
    pub fn timeline_at(&self, source_us: u64) -> u64 {
        self.start_us + timeline_len(source_us.saturating_sub(self.in_us), self.speed)
    }

    /// Asset time `[a, b)` as the timeline time it plays, clamped to the clip.
    pub fn timeline_range(&self, a: u64, b: u64) -> Option<(u64, u64)> {
        let (a, b) = (a.max(self.in_us), b.min(self.out_us()));
        (b > a).then(|| (self.timeline_at(a), self.timeline_at(b).min(self.end_us())))
    }

    /// Whether `next` carries straight on from this clip: the same stream at the same speed,
    /// from where this one's media ends (to within rounding when it is not at normal speed).
    pub fn continues_into(&self, next: &Clip) -> bool {
        self.asset == next.asset
            && self.stream == next.stream
            && self.speed == next.speed
            && self.end_us() == next.start_us
            && self.out_us().abs_diff(next.in_us) <= self.join_slack()
    }

    pub fn join_slack(&self) -> u64 {
        join_slack(self.speed)
    }

    pub fn source(&self) -> StreamRef {
        StreamRef::new(&self.asset, &self.stream)
    }
}

/// A video track's own screen framing: imported footage often wants none of the recording's
/// crop or zoom-out. The frame's corners and shadow stay the style's.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase", default)]
pub struct ScreenLook {
    /// Percent of the picture trimmed from each edge.
    pub crop_left: f32,
    pub crop_top: f32,
    pub crop_right: f32,
    pub crop_bottom: f32,
    /// Size as a percent of the padded content area.
    pub scale_pct: f32,
}

impl Default for ScreenLook {
    fn default() -> Self {
        Self {
            crop_left: 0.0,
            crop_top: 0.0,
            crop_right: 0.0,
            crop_bottom: 0.0,
            scale_pct: 100.0,
        }
    }
}

impl ScreenLook {
    pub fn validate(&self) -> Result<(), String> {
        use crate::project::layout::{MAX_SCREEN_CROP_PCT, MIN_SCREEN_SCALE_PCT};
        let crops = [
            self.crop_left,
            self.crop_top,
            self.crop_right,
            self.crop_bottom,
        ];
        if crops
            .iter()
            .any(|v| !v.is_finite() || !(0.0..=MAX_SCREEN_CROP_PCT).contains(v))
        {
            return Err(format!("A crop is 0 to {MAX_SCREEN_CROP_PCT}%"));
        }
        if !self.scale_pct.is_finite() || !(MIN_SCREEN_SCALE_PCT..=100.0).contains(&self.scale_pct)
        {
            return Err(format!("The size is {MIN_SCREEN_SCALE_PCT} to 100%"));
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Track {
    pub id: String,
    pub kind: TrackKind,
    /// The user's name for it; empty shows its number (V1, A2, ...).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    /// Not drawn.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hidden: bool,
    /// Not heard.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub muted: bool,
    /// Never changed by edits, ripples included.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub locked: bool,
    /// What the track's clips stand for; unset, each stream's own role.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<Role>,
    /// How the track's screen clips are framed instead of the project's screen settings.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub look: Option<ScreenLook>,
    /// In timeline order, never overlapping.
    #[serde(default)]
    pub clips: Vec<Clip>,
}

impl Track {
    pub fn new(id: String, kind: TrackKind) -> Self {
        Self {
            id,
            kind,
            name: String::new(),
            hidden: false,
            muted: false,
            locked: false,
            role: None,
            look: None,
            clips: Vec::new(),
        }
    }

    pub fn clip_at(&self, us: u64) -> Option<&Clip> {
        let i = self.clips.partition_point(|c| c.end_us() <= us);
        self.clips.get(i).filter(|c| c.start_us <= us)
    }

    /// Whether nothing on the track plays in `[a, b)`.
    pub fn is_free(&self, a: u64, b: u64) -> bool {
        !self.clips.iter().any(|c| c.start_us < b && a < c.end_us())
    }

    pub fn end_us(&self) -> u64 {
        self.clips.last().map_or(0, Clip::end_us)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Sequence {
    /// Video tracks bottom to top, then audio tracks top to bottom.
    #[serde(default)]
    pub tracks: Vec<Track>,
    /// Ripple editing: cuts close up on every track, moves and longer clips make room.
    #[serde(default = "yes")]
    pub magnetic: bool,
}

fn yes() -> bool {
    true
}

impl Default for Sequence {
    fn default() -> Self {
        Self {
            tracks: Vec::new(),
            magnetic: true,
        }
    }
}

impl Sequence {
    /// Where the last clip ends.
    pub fn duration_us(&self) -> u64 {
        self.tracks.iter().map(Track::end_us).max().unwrap_or(0)
    }

    pub fn video_tracks(&self) -> impl DoubleEndedIterator<Item = &Track> {
        self.tracks.iter().filter(|t| t.kind == TrackKind::Video)
    }

    pub fn audio_tracks(&self) -> impl Iterator<Item = &Track> {
        self.tracks.iter().filter(|t| t.kind == TrackKind::Audio)
    }

    pub fn track(&self, id: &str) -> Option<&Track> {
        self.tracks.iter().find(|t| t.id == id)
    }

    pub fn clips(&self) -> impl Iterator<Item = (&Track, &Clip)> {
        self.tracks
            .iter()
            .flat_map(|t| t.clips.iter().map(move |c| (t, c)))
    }

    pub fn clip(&self, id: &str) -> Option<(&Track, &Clip)> {
        self.clips().find(|(_, c)| c.id == id)
    }

    /// "V1", "A2": the track's number among its kind.
    pub fn number(&self, track_id: &str) -> Option<String> {
        let track = self.track(track_id)?;
        let index = self
            .tracks
            .iter()
            .filter(|t| t.kind == track.kind)
            .position(|t| t.id == track_id)?;
        Some(match track.kind {
            TrackKind::Video => format!("V{}", index + 1),
            TrackKind::Audio => format!("A{}", index + 1),
        })
    }

    /// Every clip of `asset`'s stream `stream`, in timeline order.
    pub fn clips_of<'a>(
        &'a self,
        asset: &'a str,
        stream: &'a str,
    ) -> impl Iterator<Item = (&'a Track, &'a Clip)> + 'a {
        self.clips()
            .filter(move |(_, c)| c.asset == asset && c.stream == stream)
    }

    /// The edit points: every clip's start and end, sorted and unique, with 0.
    pub fn edges(&self) -> Vec<u64> {
        let mut edges: Vec<u64> = std::iter::once(0)
            .chain(self.clips().flat_map(|(_, c)| [c.start_us, c.end_us()]))
            .collect();
        edges.sort_unstable();
        edges.dedup();
        edges
    }
}

/// One stream of one asset: what a clip plays, what a transcript or a waveform is of.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StreamRef {
    pub asset: String,
    pub stream: String,
}

impl StreamRef {
    pub fn new(asset: &str, stream: &str) -> Self {
        Self {
            asset: asset.into(),
            stream: stream.into(),
        }
    }

    /// `<asset>.<stream>`: the name transcripts and waveforms are kept under.
    pub fn key(&self) -> String {
        format!("{}.{}", self.asset, self.stream)
    }

    pub fn parse(key: &str) -> Option<Self> {
        let (asset, stream) = key.split_once('.')?;
        (!asset.is_empty() && !stream.is_empty()).then(|| Self::new(asset, stream))
    }
}

/// The role a clip plays as: its track's, else its stream's.
pub fn clip_role(assets: &[Asset], track: &Track, clip: &Clip) -> Option<Role> {
    let stream = assets
        .iter()
        .find(|a| a.id == clip.asset)?
        .stream(&clip.stream)?;
    Some(
        track
            .role
            .filter(|r| r.kind() == stream.kind)
            .unwrap_or(stream.role),
    )
}

fn valid_stream_id(id: &str) -> bool {
    crate::project::reader::is_safe_track_id(id) && id.len() <= 64
}

/// Checks assets: unique ids, streams that make sense, paths that are absolute.
pub fn validate_assets(assets: &[Asset]) -> Result<(), String> {
    if assets.len() > MAX_ASSETS {
        return Err("Too many imported files".into());
    }
    let mut ids = std::collections::BTreeSet::new();
    for asset in assets {
        if !crate::ids::is_plain_id(&asset.id) || !ids.insert(asset.id.as_str()) {
            return Err("Invalid media id".into());
        }
        if asset.path.is_empty()
            || asset.path.len() > 4096
            || asset.path.contains('\0')
            || !std::path::Path::new(&asset.path).is_absolute()
        {
            return Err(format!("{} needs its full path", asset.name));
        }
        if asset.duration_us == 0 || asset.duration_us > MAX_SAFE_US {
            return Err(format!("{} has no length", asset.name));
        }
        if asset.streams.is_empty() || asset.streams.len() > MAX_STREAMS {
            return Err(format!("{} has nothing to play", asset.name));
        }
        let mut stream_ids = std::collections::BTreeSet::new();
        for stream in &asset.streams {
            if !valid_stream_id(&stream.id) || !stream_ids.insert(stream.id.as_str()) {
                return Err(format!("{} has an invalid stream", asset.name));
            }
            if stream.role.kind() != stream.kind {
                return Err(format!("{}: a stream's role must suit it", asset.name));
            }
            if let Some(path) = &stream.audio_path {
                if !path.starts_with("assets/media/") || path.contains("..") || path.contains('\\')
                {
                    return Err("Extracted sound must live in assets/media".into());
                }
            }
        }
        if asset
            .pauses
            .iter()
            .any(|p| p.end_us <= p.start_us || p.end_us > asset.duration_us)
        {
            return Err(format!("{} has invalid pauses", asset.name));
        }
    }
    Ok(())
}

/// Checks the sequence against the assets: clips in order without overlaps, each on a track of
/// its kind and inside what its asset holds; ids unique.
pub fn validate_sequence(sequence: &Sequence, assets: &[Asset]) -> Result<(), String> {
    let videos = sequence.video_tracks().count();
    if videos > MAX_TRACKS || sequence.tracks.len() - videos > MAX_TRACKS {
        return Err(format!(
            "Use at most {MAX_TRACKS} video and {MAX_TRACKS} audio tracks"
        ));
    }
    // Video tracks come first, then audio tracks.
    if sequence
        .tracks
        .windows(2)
        .any(|w| w[0].kind == TrackKind::Audio && w[1].kind == TrackKind::Video)
    {
        return Err("Video tracks must come before audio tracks".into());
    }
    let mut track_ids = std::collections::BTreeSet::new();
    let mut clip_ids = std::collections::BTreeSet::new();
    let mut count = 0;
    for track in &sequence.tracks {
        if !crate::ids::is_plain_id(&track.id) || !track_ids.insert(track.id.as_str()) {
            return Err("Invalid track id".into());
        }
        if track.name.chars().count() > 40 || track.name.chars().any(char::is_control) {
            return Err("A track name is one line of at most 40 characters".into());
        }
        let kind = match track.kind {
            TrackKind::Video => StreamKind::Picture,
            TrackKind::Audio => StreamKind::Sound,
        };
        if track.role.is_some_and(|r| r.kind() != kind) {
            return Err("A track's role must suit the track".into());
        }
        count += track.clips.len();
        if count > MAX_CLIPS {
            return Err("Too many clips".into());
        }
        let mut end = 0;
        for clip in &track.clips {
            if !crate::ids::is_plain_id(&clip.id) || !clip_ids.insert(clip.id.as_str()) {
                return Err("Invalid clip id".into());
            }
            if clip
                .link
                .as_deref()
                .is_some_and(|l| !crate::ids::is_plain_id(l))
            {
                return Err("Invalid link id".into());
            }
            if clip.duration_us == 0 {
                return Err("A clip must have a length".into());
            }
            // Checked before `end_us()`, whose sum would overflow on a malformed start.
            if clip
                .start_us
                .checked_add(clip.duration_us)
                .is_none_or(|end| end > MAX_TIMELINE_US)
            {
                return Err("The timeline can be at most 48 hours long".into());
            }
            if clip.start_us < end {
                return Err("Clips on a track must not overlap".into());
            }
            end = clip.end_us();
            let asset = assets.iter().find(|a| a.id == clip.asset).ok_or_else(|| {
                format!(
                    "The timeline uses media {} that is not imported",
                    clip.asset
                )
            })?;
            let stream = asset
                .stream(&clip.stream)
                .ok_or_else(|| format!("{} has no stream {}", asset.name, clip.stream))?;
            if stream.kind != kind {
                return Err(match kind {
                    StreamKind::Picture => "Sound goes on audio tracks".into(),
                    StreamKind::Sound => "Pictures go on video tracks".into(),
                });
            }
            if !(MIN_SPEED..=MAX_SPEED).contains(&clip.speed) {
                return Err(format!(
                    "A clip plays at {MIN_SPEED}x to {MAX_SPEED}x its speed"
                ));
            }
            if clip.speed != 1.0 && asset.is_still() {
                return Err("A picture has no speed".into());
            }
            if !asset.holds(clip.in_us, clip.source_len_us()) {
                return Err(format!("A clip of {} runs past its media", asset.name));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub fn stream(id: &str, kind: StreamKind, role: Role) -> Stream {
        Stream {
            id: id.into(),
            kind,
            role,
            name: id.into(),
            audio_path: None,
            fps: None,
        }
    }

    /// A recording `rec` of `duration_us` with screen, webcam, mic and system streams.
    pub fn recording(id: &str, duration_us: u64, pauses: &[(u64, u64)]) -> Asset {
        Asset {
            licence: None,
            id: id.into(),
            name: "Recording".into(),
            kind: AssetKind::Recording,
            path: if cfg!(windows) { "C:\\rec" } else { "/rec" }.into(),
            streams: vec![
                stream("screen", StreamKind::Picture, Role::Screen),
                stream("webcam", StreamKind::Picture, Role::Webcam),
                stream("mic", StreamKind::Sound, Role::Mic),
                stream("system", StreamKind::Sound, Role::Background),
            ],
            duration_us,
            width: 1920,
            height: 1080,
            pauses: pauses
                .iter()
                .map(|&(start_us, end_us)| SourceRange { start_us, end_us })
                .collect(),
            missing: false,
        }
    }

    /// A video file with a picture and one sound stream.
    pub fn video(id: &str, duration_us: u64) -> Asset {
        Asset {
            licence: None,
            id: id.into(),
            name: format!("{id}.mp4"),
            kind: AssetKind::Video,
            path: if cfg!(windows) { "C:\\v.mp4" } else { "/v.mp4" }.into(),
            streams: vec![
                stream("picture", StreamKind::Picture, Role::Screen),
                Stream {
                    audio_path: Some(format!("assets/media/{id}.audio.wav")),
                    ..stream("sound0", StreamKind::Sound, Role::Mic)
                },
            ],
            duration_us,
            width: 1280,
            height: 720,
            pauses: Vec::new(),
            missing: false,
        }
    }

    pub fn image(id: &str) -> Asset {
        Asset {
            licence: None,
            id: id.into(),
            name: format!("{id}.png"),
            kind: AssetKind::Image,
            path: if cfg!(windows) { "C:\\i.png" } else { "/i.png" }.into(),
            streams: vec![stream("picture", StreamKind::Picture, Role::Overlay)],
            duration_us: IMAGE_MAX_US,
            width: 10,
            height: 10,
            pauses: Vec::new(),
            missing: false,
        }
    }

    #[test]
    fn spans_skip_pauses_and_clips_stay_inside_them() {
        let rec = recording("rec", 10_000_000, &[(4_000_000, 5_000_000)]);
        assert_eq!(
            rec.spans(),
            vec![
                SourceRange {
                    start_us: 0,
                    end_us: 4_000_000
                },
                SourceRange {
                    start_us: 5_000_000,
                    end_us: 10_000_000
                }
            ]
        );
        assert!(rec.holds(0, 4_000_000));
        assert!(!rec.holds(3_000_000, 2_000_000), "across the pause");
        assert!(!rec.holds(4_500_000, 100), "inside the pause");
        assert!(rec.holds(5_000_000, 5_000_000));
        let still = image("img");
        assert!(still.holds(0, 60_000_000));
        assert!(!still.holds(1, 10));
    }

    #[test]
    fn stream_keys_round_trip() {
        let r = StreamRef::new("m-abc", "sound1");
        assert_eq!(r.key(), "m-abc.sound1");
        assert_eq!(StreamRef::parse("m-abc.sound1"), Some(r));
        assert_eq!(StreamRef::parse("nodot"), None);
    }

    #[test]
    fn validation_catches_overlaps_wrong_tracks_and_unknown_media() {
        let assets = vec![video("m1", 10_000_000)];
        let clip = |id: &str, stream: &str, start: u64, len: u64| Clip {
            mix: Default::default(),
            grade: None,
            id: id.into(),
            asset: "m1".into(),
            stream: stream.into(),
            start_us: start,
            in_us: 0,
            duration_us: len,
            link: None,
            follows: None,
            fit: Fit::Contain,
            speed: 1.0,
        };
        let mut v1 = Track::new("t1".into(), TrackKind::Video);
        v1.clips = vec![
            clip("c1", "picture", 0, 1_000_000),
            clip("c2", "picture", 1_000_000, 1_000_000),
        ];
        let mut seq = Sequence {
            tracks: vec![v1],
            magnetic: true,
        };
        validate_sequence(&seq, &assets).unwrap();
        seq.tracks[0].clips[1].start_us = 500_000;
        assert!(validate_sequence(&seq, &assets).is_err(), "overlap");
        seq.tracks[0].clips[1].start_us = 1_000_000;
        seq.tracks[0].clips[1].stream = "sound0".into();
        assert!(
            validate_sequence(&seq, &assets).is_err(),
            "sound on a video track"
        );
        seq.tracks[0].clips[1].stream = "picture".into();
        seq.tracks[0].clips[1].duration_us = 20_000_000;
        assert!(validate_sequence(&seq, &assets).is_err(), "past the end");
        seq.tracks[0].clips[1].duration_us = 1_000_000;
        seq.tracks[0].clips[1].asset = "gone".into();
        assert!(validate_sequence(&seq, &assets).is_err(), "unknown media");
        seq.tracks[0].clips[1].asset = "m1".into();

        // A clip far out makes a timeline too long to mix; one whose end overflows is refused
        // rather than wrapping (or panicking in a debug build).
        seq.tracks[0].clips[1].start_us = MAX_TIMELINE_US;
        assert!(validate_sequence(&seq, &assets).is_err(), "too long");
        seq.tracks[0].clips[1].start_us = u64::MAX - 10;
        assert!(validate_sequence(&seq, &assets).is_err(), "overflow");
        seq.tracks[0].clips[1].start_us = MAX_TIMELINE_US - 1_000_000;
        validate_sequence(&seq, &assets).unwrap();
        assert!(!assets[0].holds(1, u64::MAX));
    }

    #[test]
    fn edits_far_past_the_longest_timeline_are_refused_before_they_are_applied() {
        let assets = vec![video("m1", 10_000_000)];
        for at_us in [MAX_TIMELINE_US + 1, u64::MAX] {
            let edit = edit::SequenceEdit::PlaceAsset {
                asset_id: "m1".into(),
                at_us,
                track_id: None,
                streams: Vec::new(),
                range: None,
            };
            assert!(edit::apply(&Sequence::default(), &assets, &edit).is_err());
        }
    }
}
