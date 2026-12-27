//! Bounded stereo PCM mixer shared by playback and export. Times are output frames.
use super::polish::PolishPlan;
use crate::project::{
    pcm::PcmReader,
    reader::{safe_path, SegmentSummary},
    revision::EditDocument,
};
use crate::sequence::{join_slack, source_len, sources::sound_segments, timeline_len, Role};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
pub const SAMPLE_RATE: u32 = 48_000;
pub const CHANNELS: u16 = 2;
pub const CHUNK_FRAMES: usize = 4_800;
const FADE_US: u64 = 8_000;
const RADIUS: i64 = 24;
/// Sub-sample phases the resampling table holds; a 1/1024-sample step is far below hearing.
const SINC_PHASES: usize = 1024;
const SINC_TAPS: usize = (2 * RADIUS) as usize;

/// Windowed-sinc weights for every phase, for low-pass `cutoff`: row `p` holds the taps
/// `center - RADIUS + 1 ..= center + RADIUS` for a position `p / SINC_PHASES` past `center`.
/// Built once per cutoff and kept, so the mixer does no trigonometry per sample.
fn sinc_table(cutoff: f64) -> std::sync::Arc<Vec<f64>> {
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex, OnceLock};
    static TABLES: OnceLock<Mutex<HashMap<u64, Arc<Vec<f64>>>>> = OnceLock::new();
    let tables = TABLES.get_or_init(|| Mutex::new(HashMap::new()));
    let mut tables = tables.lock().unwrap_or_else(|e| e.into_inner());
    tables
        .entry(cutoff.to_bits())
        .or_insert_with(|| {
            let mut table = Vec::with_capacity((SINC_PHASES + 1) * SINC_TAPS);
            for phase in 0..=SINC_PHASES {
                let frac = phase as f64 / SINC_PHASES as f64;
                for j in 0..SINC_TAPS {
                    let distance = (j as i64 - RADIUS + 1) as f64 - frac;
                    let x = std::f64::consts::PI * distance * cutoff;
                    let sinc = if x.abs() < 1e-12 { 1.0 } else { x.sin() / x };
                    table.push(
                        sinc * (0.5
                            + 0.5 * (std::f64::consts::PI * distance / RADIUS as f64).cos()),
                    );
                }
            }
            Arc::new(table)
        })
        .clone()
}

/// How a span's sound comes in or goes out at one of its ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Edge {
    /// Where its sound starts or ends anyway, or carries straight on into the next clip.
    Hard,
    /// Faded over [`FADE_US`] to silence: a cut with nothing to blend into.
    Fade,
    /// Played [`FADE_US`] past the cut and blended with the clip on the other side over twice
    /// that, at equal power: the room tone carries on, with no dip to silence at the cut.
    Cross,
}

/// The gain `distance_us` into an edge of kind `edge`.
fn edge_gain(edge: Edge, distance_us: f64) -> f64 {
    match edge {
        Edge::Hard => 1.0,
        Edge::Fade => (distance_us / FADE_US as f64).clamp(0.0, 1.0),
        Edge::Cross => {
            let x = (distance_us / (2 * FADE_US) as f64).clamp(0.0, 1.0);
            (x * std::f64::consts::FRAC_PI_2).sin()
        }
    }
}

/// One clip of sound where it plays, faded where it does not join on to its neighbour.
#[derive(Clone)]
struct Span {
    edited_start: u64,
    edited_end: u64,
    source_start: u64,
    source_end: u64,
    fade_in: Edge,
    fade_out: Edge,
    /// The audio track it plays on: its mix gain, ducking and noise reduction.
    lane: String,
    gain: f64,
    segments: Arc<Vec<SegmentSummary>>,
    /// Moments of its sound that are muted, in the sound's own time.
    mutes: Mutes,
    /// Its sound's room, played where it is muted (SND-4).
    room: Option<Arc<super::room_tone::RoomTone>>,
    /// The clip's own gain and fades, over where the clip itself plays (not the crossfade
    /// either side of it).
    mix: crate::sequence::ClipMix,
    clip_start: u64,
    clip_len: u64,
    /// How fast it plays its sound; other than 1, stretched in time keeping its pitch.
    speed: f64,
    /// Clips that carry straight on from each other share the grains of one stretch (so a
    /// split plays as if it were not there): its number, and where it starts on the timeline
    /// and in the sound.
    stretch: usize,
    stretch_edited: u64,
    stretch_source: u64,
    /// Moments of its sound made silent by a bleep or a pitched word (HYP-6), with no room.
    hush: Mutes,
    /// How much higher it plays (a pitched word, HYP-6), keeping its length; 1 as recorded.
    pitch: f64,
    /// Its lane is a music bed: a music drop silences it.
    music: bool,
}

/// How long a muted moment fades out before it and back in after it (so the mute itself
/// makes no click).
const MUTE_FADE_US: f64 = 3_000.0;

/// Muted moments of a sound, in its own time (merged, in order).
type Mutes = Arc<Vec<(u64, u64)>>;

/// The gain at `source_us` of a sound with `mutes` (merged, in order): silent inside a muted
/// moment, fading over [`MUTE_FADE_US`] either side of it.
fn mute_gain(mutes: &[(u64, u64)], source_us: f64) -> f64 {
    let at = mutes.partition_point(|&(_, end)| (end as f64) < source_us);
    let distance = |i: usize| {
        mutes.get(i).map_or(f64::MAX, |&(a, b)| {
            if source_us < a as f64 {
                a as f64 - source_us
            } else if source_us >= b as f64 {
                source_us - b as f64
            } else {
                0.0
            }
        })
    };
    let nearest = distance(at).min(at.checked_sub(1).map_or(f64::MAX, distance));
    (nearest / MUTE_FADE_US).clamp(0.0, 1.0)
}

impl Span {
    /// The sound itself, at the output rate: output frame `n` is its time `n / SAMPLE_RATE`.
    fn source(&self) -> Self {
        Self {
            edited_start: 0,
            edited_end: SOURCE_END_US,
            source_start: 0,
            source_end: SOURCE_END_US,
            fade_in: Edge::Hard,
            fade_out: Edge::Hard,
            lane: self.lane.clone(),
            gain: 1.0,
            segments: self.segments.clone(),
            mutes: self.mutes.clone(),
            room: None,
            mix: Default::default(),
            clip_start: 0,
            clip_len: SOURCE_END_US,
            speed: 1.0,
            stretch: 0,
            stretch_edited: 0,
            stretch_source: 0,
            hush: Arc::default(),
            pitch: 1.0,
            music: false,
        }
    }
}

/// Far past any sound (about 140 years), where [`Span::source`] ends.
const SOURCE_END_US: u64 = 1 << 52;

pub struct AudioMixer {
    root: PathBuf,
    /// Every audible clip, by lane, each lane's by where they start. Clips on one lane never
    /// overlap, so a chunk finds the few it needs by binary search.
    lanes: Vec<Vec<Span>>,
    polish: Option<PolishPlan>,
    clean_files: super::declick::CleanFiles,
    /// Open sound files, so sequential chunks do not open and parse them again.
    readers: std::sync::Mutex<Vec<(PathBuf, PcmReader)>>,
    /// Grain shifts of stretched sound, by stretch and block of grains.
    shifts: std::sync::Mutex<GrainShifts>,
    /// Clicks and whooshes on their own lane, when it makes any sound.
    effects: Option<crate::sound_effects::SoundEffectsLane>,
    /// Music drops and bleeps on the timeline (HYP-6).
    drops: Vec<(u64, u64)>,
    bleeps: Vec<(u64, u64)>,
    pub total_frames: u64,
}

/// A word's echo: repeats this far apart (HYP-6).
const ECHO_DELAY_US: u64 = 180_000;
const ECHO_REPEATS: i32 = 3;
/// Output frames either side of a pitched grain's centre, and between centres (30 ms).
const PITCH_HOP: i64 = 1_440;
/// A bleep's tone and level (about -10 dBFS).
const BLEEP_HZ: f64 = 1_000.0;
const BLEEP_LEVEL: f64 = 0.32;
const BLEEP_EDGE_US: f64 = 5_000.0;
/// A music drop fades the music out over this long before it, and back in this fast after.
const DROP_OUT_US: f64 = 30_000.0;
const DROP_IN_US: f64 = 5_000.0;

/// The gain at timeline time `t` (µs) of music under `drops`: silent inside each.
fn drop_gain(drops: &[(u64, u64)], t: f64) -> f64 {
    drops
        .iter()
        .map(|&(a, b)| {
            let (a, b) = (a as f64, b as f64);
            if t < a {
                ((a - t) / DROP_OUT_US).min(1.0)
            } else if t < b {
                0.0
            } else {
                ((t - b) / DROP_IN_US).min(1.0)
            }
        })
        .fold(1.0, f64::min)
}

/// The bleep tone at timeline time `t` (µs) under `bleeps`, ramped at each end.
fn bleep_at(bleeps: &[(u64, u64)], t: f64) -> f64 {
    let level = bleeps
        .iter()
        .map(|&(a, b)| {
            let (a, b) = (a as f64, b as f64);
            if t < a || t >= b {
                0.0
            } else {
                ((t - a).min(b - t) / BLEEP_EDGE_US).min(1.0)
            }
        })
        .fold(0.0, f64::max);
    level * BLEEP_LEVEL * (std::f64::consts::TAU * BLEEP_HZ * t / 1e6).sin()
}

/// Grain moves of stretched sound, by stretch and block of grains.
type GrainShifts = HashMap<(usize, i64), Arc<Vec<i64>>>;

/// Sound files a mixer keeps open.
const MAX_OPEN_READERS: usize = 16;

/// One audio track as the mixer plays it.
pub struct Lane {
    /// The audio track's id: its mix settings are kept under it.
    pub id: String,
    /// Its clips are speech (they duck background lanes and get noise reduction by default).
    pub speech: bool,
    /// Its clips are a music bed (kept at the project's level under speech, when set).
    pub music: bool,
    /// Its clips are sound effects (as loud as the voice even under speech, with the voice on top).
    pub effects: bool,
    pub gain: f64,
    pub clips: Vec<LaneClip>,
}

/// One clip of a lane: where it plays and the segments of its stream.
pub struct LaneClip {
    /// The media it plays.
    pub asset: String,
    pub edited_start: u64,
    pub in_us: u64,
    /// How much of its sound it plays.
    pub len: u64,
    /// How long it plays on the timeline (`len` at `speed`).
    pub edited_len: u64,
    pub speed: f64,
    /// Where its sound ends: a clip running to it needs no fade out.
    pub source_end: u64,
    pub segments: Arc<Vec<SegmentSummary>>,
    /// Moments of its sound that are muted, in the sound's own time (merged, in order).
    pub mutes: Arc<Vec<(u64, u64)>>,
    /// Its sound's room tone, for its muted moments (SND-4).
    pub room: Option<Arc<super::room_tone::RoomTone>>,
    /// Its own gain and fades.
    pub mix: crate::sequence::ClipMix,
}

impl LaneClip {
    /// Where its sound's time `source_us` plays on the timeline.
    pub fn edited_at(&self, source_us: u64) -> u64 {
        self.edited_start + timeline_len(source_us.saturating_sub(self.in_us), self.speed)
    }

    /// Its sound's time playing at timeline time `edited_us`, unless that is before it.
    pub fn source_at(&self, edited_us: u64) -> Option<u64> {
        Some(self.in_us + source_len(edited_us.checked_sub(self.edited_start)?, self.speed))
    }
}

/// The audible audio tracks of a document (muted ones and silent clips left out).
pub fn lanes(root: &Path, document: &EditDocument) -> Vec<Lane> {
    let mut sounds: HashMap<(String, String), Arc<Vec<SegmentSummary>>> = HashMap::new();
    let mut muted: HashMap<(String, String), Mutes> = HashMap::new();
    let mut out = Vec::new();
    for track in document.sequence.audio_tracks().filter(|t| !t.muted) {
        let gain = document.audio.track_gain(&track.id);
        if gain <= 0.0 {
            continue;
        }
        let mut speech = false;
        let mut music = false;
        let mut effects = false;
        let mut clips = Vec::new();
        for clip in &track.clips {
            let Some(asset) = document.asset(&clip.asset) else {
                continue;
            };
            let role = crate::sequence::clip_role(&document.assets, track, clip);
            speech |= role == Some(Role::Mic);
            music |= role == Some(Role::Music);
            effects |= role == Some(Role::Effects);
            let segments = sounds
                .entry((clip.asset.clone(), clip.stream.clone()))
                .or_insert_with(|| {
                    // Sound that cannot be found plays as silence.
                    Arc::new(sound_segments(root, asset, &clip.stream).unwrap_or_default())
                })
                .clone();
            let mutes = muted
                .entry((clip.asset.clone(), clip.stream.clone()))
                .or_insert_with(|| {
                    let key = crate::sequence::StreamRef::new(&clip.asset, &clip.stream).key();
                    Arc::new(
                        document
                            .noise_mutes
                            .get(&key)
                            .map(|ranges| ranges.iter().map(|r| (r.start_us, r.end_us)).collect())
                            .unwrap_or_default(),
                    )
                })
                .clone();
            // The room under its muted moments, from the sound's first file.
            let room = (!mutes.is_empty())
                .then(|| segments.iter().find(|s| s.available))
                .flatten()
                .and_then(|s| crate::project::reader::safe_path(root, &s.relative_path).ok())
                .and_then(|path| super::room_tone::of_file(&path));
            clips.push(LaneClip {
                asset: clip.asset.clone(),
                edited_start: clip.start_us,
                in_us: clip.in_us,
                len: clip.source_len_us(),
                edited_len: clip.duration_us,
                speed: clip.speed,
                source_end: asset.duration_us,
                segments,
                mutes,
                room,
                mix: clip.mix,
            });
        }
        out.push(Lane {
            id: track.id.clone(),
            speech,
            music: music && !speech,
            effects: effects && !music && !speech,
            gain,
            clips,
        });
    }
    out
}

fn ceil_frame(us: u64) -> u64 {
    ((us as u128 * SAMPLE_RATE as u128).div_ceil(1_000_000)) as u64
}
impl AudioMixer {
    pub fn new(root: &Path, document: &EditDocument) -> Result<Self, String> {
        Self::with(root, document, super::declick::prepare)
    }

    /// For the preview: sound still being cleaned up plays as recorded, and the cleaning goes on
    /// in the background (SND-16).
    pub fn new_live(root: &Path, document: &EditDocument) -> Result<Self, String> {
        Self::with(root, document, super::declick::ready)
    }

    fn with(
        root: &Path,
        document: &EditDocument,
        clean: fn(
            &Path,
            &crate::project::AudioSettings,
            &[Lane],
        ) -> Result<super::declick::CleanFiles, String>,
    ) -> Result<Self, String> {
        let duration = document.duration_us();
        let mut lanes = lanes(root, document);
        let clean_files = clean(root, &document.audio, &lanes)?;
        // The sound effects lane ducks under speech like background sound.
        let effects = crate::sound_effects::SoundEffectsLane::new(document);
        let mut audio = std::borrow::Cow::Borrowed(&document.audio);
        if effects.is_some() {
            use crate::sound_effects::{DUCK_DB, LANE_ID};
            audio
                .to_mut()
                .tracks
                .entry(LANE_ID.into())
                .or_default()
                .duck_db = Some(DUCK_DB);
            lanes.push(Lane {
                id: LANE_ID.into(),
                speech: false,
                music: false,
                effects: false,
                gain: 1.0,
                clips: Vec::new(),
            });
        }
        let polish = PolishPlan::build_with(root, &audio, &lanes, duration, &clean_files);
        // Bleeps, music drops and voice effects (HYP-6), on their recording's clock.
        use crate::effects::EffectKind;
        let sound_effects: Vec<&crate::effects::ScreenEffect> = document
            .effects
            .iter()
            .filter(|e| e.kind.sound() && e.asset.is_some())
            .collect();
        let on_timeline = |kind: EffectKind| -> Vec<(u64, u64)> {
            sound_effects
                .iter()
                .filter(|e| e.kind == kind)
                .filter_map(|e| crate::effects::edited_span(document, e))
                .collect()
        };
        let (drops, bleeps) = (
            on_timeline(EffectKind::MusicDrop),
            on_timeline(EffectKind::Bleep),
        );
        let mut extras: Vec<Vec<Span>> = Vec::new();
        let mut by_lane = Vec::new();
        let mut stretches = 0;
        for lane in &lanes {
            let mut spans: Vec<Span> = Vec::new();
            for (i, clip) in lane.clips.iter().enumerate() {
                // Sound fades in and out where a clip cuts into it, not where it starts or ends
                // anyway, nor where it carries straight on into the next clip on the lane.
                let joins = |a: &LaneClip, b: &LaneClip| {
                    a.edited_start + a.edited_len == b.edited_start
                        && a.speed == b.speed
                        && (a.in_us + a.len).abs_diff(b.in_us) <= join_slack(a.speed)
                        && Arc::ptr_eq(&a.segments, &b.segments)
                };
                let joined = i > 0 && joins(&lane.clips[i - 1], clip);
                let (stretch, stretch_edited, stretch_source) = match spans.last() {
                    Some(last) if joined => {
                        (last.stretch, last.stretch_edited, last.stretch_source)
                    }
                    _ => {
                        stretches += 1;
                        (stretches, clip.edited_start, clip.in_us)
                    }
                };
                let fade_in = clip.in_us > 0 && !joined;
                let fade_out = clip.in_us + clip.len < clip.source_end
                    && !lane.clips.get(i + 1).is_some_and(|next| joins(clip, next));
                // A cut between two clips that meet, each with sound to spare past it,
                // crossfades: each plays on [`FADE_US`] into the other's side.
                let crosses = |a: &LaneClip, b: &LaneClip| {
                    a.edited_start + a.edited_len == b.edited_start
                        && a.speed == 1.0
                        && b.speed == 1.0
                        && !joins(a, b)
                        && a.in_us + a.len + FADE_US <= a.source_end
                        && b.in_us >= FADE_US
                        // Long enough that spans stay in order on the lane once widened.
                        && a.edited_len >= 4 * FADE_US
                        && b.edited_len >= 4 * FADE_US
                };
                let cross_in = i > 0 && crosses(&lane.clips[i - 1], clip);
                let cross_out = lane
                    .clips
                    .get(i + 1)
                    .is_some_and(|next| crosses(clip, next));
                let edge = |fade: bool, cross: bool| match (fade, cross) {
                    (_, true) => Edge::Cross,
                    (true, false) => Edge::Fade,
                    (false, false) => Edge::Hard,
                };
                let before = if cross_in { FADE_US } else { 0 };
                let after = if cross_out { FADE_US } else { 0 };
                // The effects on this clip's stretch of its sound: bleeped and pitched words
                // go silent here; a pitched word and a word's echoes play on spans of their own,
                // at the clip's speed.
                let mut hush = Vec::new();
                for e in sound_effects
                    .iter()
                    .filter(|e| e.asset.as_deref() == Some(clip.asset.as_str()))
                {
                    let voice = lane.speech;
                    let (a, b) = (
                        e.start_us.max(clip.in_us),
                        e.end_us.min(clip.in_us + clip.len),
                    );
                    if a >= b {
                        continue;
                    }
                    if e.kind == EffectKind::Bleep || (voice && e.kind == EffectKind::PitchUp) {
                        hush.push((a, b));
                    }
                    let copies: Vec<(u64, f64, f64)> = match e.kind {
                        EffectKind::PitchUp if voice => vec![(0, 1.0, f64::from(e.amount()))],
                        EffectKind::Echo if voice => (1..=ECHO_REPEATS)
                            .map(|k| {
                                let level = f64::from(e.amount()).powi(k);
                                (k as u64 * ECHO_DELAY_US, level, 1.0)
                            })
                            .collect(),
                        _ => Vec::new(),
                    };
                    for (delay, level, pitch) in copies {
                        stretches += 1;
                        let at = clip.edited_at(a) + delay;
                        let len = timeline_len(b - a, clip.speed);
                        extras.push(vec![Span {
                            edited_start: at,
                            edited_end: at + len,
                            source_start: a,
                            source_end: b,
                            fade_in: Edge::Fade,
                            fade_out: Edge::Fade,
                            lane: lane.id.clone(),
                            gain: level
                                * lane.gain
                                * polish.as_ref().map_or(1.0, |p| p.lane_gain(&lane.id)),
                            segments: clip.segments.clone(),
                            mutes: clip.mutes.clone(),
                            room: None,
                            mix: Default::default(),
                            clip_start: at,
                            clip_len: len,
                            speed: clip.speed,
                            stretch: stretches,
                            stretch_edited: at,
                            stretch_source: a,
                            hush: Arc::default(),
                            pitch,
                            music: false,
                        }]);
                    }
                }
                hush.sort_unstable();
                spans.push(Span {
                    edited_start: clip.edited_start - before,
                    edited_end: clip.edited_start + clip.edited_len + after,
                    source_start: clip.in_us - before,
                    source_end: clip.in_us + clip.len + after,
                    fade_in: edge(fade_in, cross_in),
                    fade_out: edge(fade_out, cross_out),
                    lane: lane.id.clone(),
                    gain: lane.gain * polish.as_ref().map_or(1.0, |p| p.lane_gain(&lane.id)),
                    segments: clip.segments.clone(),
                    mutes: clip.mutes.clone(),
                    room: clip.room.clone(),
                    mix: clip.mix,
                    clip_start: clip.edited_start,
                    clip_len: clip.edited_len,
                    speed: clip.speed,
                    stretch,
                    stretch_edited,
                    stretch_source,
                    hush: Arc::new(hush),
                    pitch: 1.0,
                    music: lane.music,
                });
            }
            spans.sort_by_key(|s| s.edited_start);
            by_lane.push(spans);
        }
        by_lane.extend(extras);
        Ok(Self {
            root: root.into(),
            lanes: by_lane,
            polish,
            clean_files,
            readers: std::sync::Mutex::new(Vec::new()),
            shifts: std::sync::Mutex::new(HashMap::new()),
            effects,
            drops,
            bleeps,
            total_frames: (duration as u128 * SAMPLE_RATE as u128 / 1_000_000) as u64,
        })
    }
    pub fn has_audio(&self) -> bool {
        self.effects.is_some()
            || !self.bleeps.is_empty()
            || self
                .lanes
                .iter()
                .flatten()
                .any(|s| s.segments.iter().any(|segment| segment.available))
    }

    /// Runs `read` on an open reader of `path`, opening it once.
    fn with_reader<T>(
        &self,
        path: &Path,
        read: impl FnOnce(&mut PcmReader) -> Result<T, String>,
    ) -> Result<T, String> {
        let mut readers = self.readers.lock().unwrap_or_else(|e| e.into_inner());
        let index = match readers.iter().position(|(p, _)| p == path) {
            Some(index) => index,
            None => {
                if readers.len() >= MAX_OPEN_READERS {
                    readers.remove(0);
                }
                readers.push((path.to_path_buf(), PcmReader::open(path)?));
                readers.len() - 1
            }
        };
        read(&mut readers[index].1)
    }
    pub fn read_frames(&self, start: u64, count: usize) -> Result<Vec<i16>, String> {
        if count > CHUNK_FRAMES {
            return Err("Audio request exceeds chunk limit".into());
        }
        let count = count.min(self.total_frames.saturating_sub(start) as usize);
        let end = start + count as u64;
        let mut out = vec![0f64; count * 2];
        for spans in &self.lanes {
            let first = spans.partition_point(|s| ceil_frame(s.edited_end) <= start);
            for span in spans[first..]
                .iter()
                .take_while(|s| ceil_frame(s.edited_start) < end)
            {
                self.mix_span(span, start, end, &mut out)?;
            }
        }
        if let Some(effects) = &self.effects {
            effects.mix(start, &mut out, |t| match &self.polish {
                Some(plan) => plan.lane_duck_gain(crate::sound_effects::LANE_ID, t),
                None => 1.0,
            });
        }
        if !self.bleeps.is_empty() {
            for (i, pair) in out.chunks_exact_mut(2).enumerate() {
                let tone = bleep_at(
                    &self.bleeps,
                    (start + i as u64) as f64 * 1e6 / SAMPLE_RATE as f64,
                );
                pair[0] += tone;
                pair[1] += tone;
            }
        }
        Ok(out
            .into_iter()
            .enumerate()
            .map(|(i, s)| match &self.polish {
                Some(plan) => {
                    let frame = start + i as u64 / 2;
                    plan.finish(s, frame as f64 * 1e6 / SAMPLE_RATE as f64)
                }
                None => s,
            })
            .map(|s| (s.clamp(-1.0, 1.0) * 32767.0).round() as i16)
            .collect())
    }

    /// Adds one span's audio, faded at its cut edges, to `out` (frames `start..end`).
    fn mix_span(&self, span: &Span, start: u64, end: u64, out: &mut [f64]) -> Result<(), String> {
        let mut mixed = if span.pitch != 1.0 {
            self.pitched(span, start, end)?
        } else if span.speed == 1.0 {
            self.render(span, start, end, true)?
        } else {
            self.stretch(span, start, end)?
        };
        let a = start.max(ceil_frame(span.edited_start));
        let b = end.min(ceil_frame(span.edited_end));
        let own = !span.mix.is_default();
        let clip_gain = span.mix.gain();
        for frame in a..b {
            let t = frame as f64 * 1e6 / SAMPLE_RATE as f64;
            let mut gain = edge_gain(span.fade_in, t - span.edited_start as f64)
                .min(edge_gain(span.fade_out, span.edited_end as f64 - t));
            if own {
                gain *= clip_gain
                    * span
                        .mix
                        .fade_gain(t - span.clip_start as f64, span.clip_len as f64);
            }
            if span.music && !self.drops.is_empty() {
                gain *= drop_gain(&self.drops, t);
            }
            if !span.hush.is_empty() {
                let source = span.source_start as f64 + (t - span.edited_start as f64) * span.speed;
                gain = gain.min(mute_gain(&span.hush, source));
            }
            // A stretched span's mutes are in the sound it stretches (see `sound`).
            let mut room = 0.0;
            if span.speed == 1.0 && !span.mutes.is_empty() {
                let source = span.source_start as f64 + (t - span.edited_start as f64);
                let muted = mute_gain(&span.mutes, source);
                // The room fills what the mute takes away, at the track's level.
                if let Some(tone) = &span.room {
                    room = tone.at(source) * (1.0 - muted) * gain * span.gain;
                }
                gain = gain.min(muted);
            }
            for ch in 0..2 {
                let at = (frame - start) as usize * 2 + ch;
                mixed[at] = mixed[at] * gain + room;
            }
        }
        for (sum, sample) in out.iter_mut().zip(mixed) {
            *sum += sample;
        }
        Ok(())
    }

    /// One span's audio at normal speed for frames `start..end`. On the timeline it has its
    /// track's gain and ducking; off it (the sound itself, to be stretched) it has neither.
    fn render(
        &self,
        span: &Span,
        start: u64,
        end: u64,
        on_timeline: bool,
    ) -> Result<Vec<f64>, String> {
        let mut mixed = vec![0f64; (end - start) as usize * 2];
        let gain = if on_timeline { span.gain } else { 1.0 };
        {
            let out = &mut mixed;
            let a = start.max(ceil_frame(span.edited_start));
            let b = end.min(ceil_frame(span.edited_end));
            let source_a = span.source_start
                + ((a as u128 * 1_000_000 / SAMPLE_RATE as u128) as u64)
                    .saturating_sub(span.edited_start);
            let source_b = span.source_start
                + ((b as u128 * 1_000_000 / SAMPLE_RATE as u128) as u64)
                    .saturating_sub(span.edited_start)
                + 1;
            for (track_gain, track) in [(&gain, span.segments.as_slice())] {
                let first = track.partition_point(|s| s.end_us <= source_a);
                for segment in track[first..].iter().take_while(|s| s.start_us < source_b) {
                    if !segment.available {
                        continue;
                    }
                    let overlap_start = span.source_start.max(segment.start_us);
                    let overlap_end = span.source_end.min(segment.end_us);
                    if overlap_end <= overlap_start {
                        continue;
                    }
                    let lo = a.max(ceil_frame(
                        span.edited_start + overlap_start - span.source_start,
                    ));
                    let hi = b.min(ceil_frame(
                        span.edited_start + overlap_end - span.source_start,
                    ));
                    if hi <= lo {
                        continue;
                    }
                    let path = match self
                        .clean_files
                        .get(&(span.lane.clone(), segment.relative_path.clone()))
                    {
                        Some(clean) => clean.path().to_path_buf(),
                        None => safe_path(&self.root, &segment.relative_path)?,
                    };
                    let info = self
                        .with_reader(&path, |reader| Ok(reader.info().clone()))
                        .map_err(|e| format!("{}: {}", segment.relative_path, e))?;
                    let rate = info.sample_rate as f64;
                    let local = |frame: u64| {
                        ((frame as f64 / SAMPLE_RATE as f64 * 1e6 - span.edited_start as f64
                            + span.source_start as f64
                            - segment.start_us as f64)
                            * rate
                            / 1e6)
                            .max(0.0)
                    };
                    let read_start = (local(lo).floor() as i64 - RADIUS).max(0) as u64;
                    let read_end =
                        ((local(hi - 1).ceil() as u64) + RADIUS as u64 + 1).min(info.frame_count);
                    if read_end <= read_start {
                        continue;
                    }
                    let channels = info.channels as usize;
                    // Noise reduction where its lane has it on, recorded or imported.
                    let denoiser = self
                        .polish
                        .as_ref()
                        .and_then(|plan| plan.denoiser(&span.lane, &segment.relative_path));
                    // A take matched to the others (AUTO-2) is filtered from a little earlier,
                    // so its filter has settled by `read_start`.
                    let take = self
                        .polish
                        .as_ref()
                        .and_then(|plan| plan.take(&span.lane, &segment.relative_path));
                    let first = take.map_or(read_start, |t| t.input_range(read_start, read_end).0);
                    let (samples, got) = match denoiser {
                        Some(denoiser) => {
                            let (from, to) = denoiser.input_range(first, read_end);
                            let input =
                                self.with_reader(&path, |reader| read_padded(reader, from, to))?;
                            let samples = denoiser.process(&input, channels, first, read_end);
                            (samples, (read_end - first) as usize)
                        }
                        None => self.with_reader(&path, |reader| {
                            reader.seek_to_frame(first)?;
                            let want = (read_end - first) as usize;
                            let mut samples = vec![0f32; want * channels];
                            let got = reader.read_frames(&mut samples, want)?;
                            Ok((samples, got))
                        })?,
                    };
                    let (samples, got) = match take {
                        Some(take) => {
                            let got = got.min(samples.len() / channels.max(1));
                            let out = take.process(
                                &samples[..got * channels],
                                channels,
                                first,
                                read_start,
                            );
                            (out, got.saturating_sub((read_start - first) as usize))
                        }
                        None => (samples, got),
                    };
                    if got == 0 {
                        continue;
                    }
                    // Ducking where its lane has it on, under speech anywhere on the timeline.
                    let ducked = on_timeline
                        && self
                            .polish
                            .as_ref()
                            .is_some_and(|plan| plan.ducks(&span.lane));
                    // Fold a sample frame to stereo: stereo stays stereo; more channels
                    // average even ones left and odd ones right.
                    let fold = |values: &[f32]| -> [f64; 2] {
                        match values {
                            [mono] => [*mono as f64, *mono as f64],
                            [left, right] => [*left as f64, *right as f64],
                            _ => {
                                let mut sums = [0.0f64; 2];
                                let mut counts = [0usize; 2];
                                for (c, v) in values.iter().enumerate() {
                                    sums[c % 2] += *v as f64;
                                    counts[c % 2] += 1;
                                }
                                [
                                    sums[0] / counts[0].max(1) as f64,
                                    sums[1] / counts[1].max(1) as f64,
                                ]
                            }
                        }
                    };
                    let frame_at = |tap: i64| {
                        let index = tap.clamp(read_start as i64, read_start as i64 + got as i64 - 1)
                            as usize
                            - read_start as usize;
                        &samples[index * channels..(index + 1) * channels]
                    };
                    // Already at the output rate (imported sound, most recordings): take the
                    // nearest sample, at most half a sample (10 us) off.
                    let direct = info.sample_rate == SAMPLE_RATE;
                    let table = (!direct).then(|| sinc_table((SAMPLE_RATE as f64 / rate).min(1.0)));
                    for frame in lo..hi {
                        let pos = local(frame);
                        if pos >= info.frame_count as f64 {
                            continue;
                        }
                        let (stereo, weights) = match &table {
                            None => (fold(frame_at(pos.round() as i64)), 1.0),
                            Some(table) => {
                                // Windowed-sinc low-pass resampling prevents aliasing when
                                // downsampling; the weights come from a table by sub-sample phase.
                                let center = pos.floor() as i64;
                                let phase =
                                    ((pos - center as f64) * SINC_PHASES as f64).round() as usize;
                                let row = &table[phase * SINC_TAPS..(phase + 1) * SINC_TAPS];
                                let mut stereo = [0f64; 2];
                                let mut weights = 0.0;
                                for (j, weight) in row.iter().enumerate() {
                                    let v = fold(frame_at(center - RADIUS + 1 + j as i64));
                                    stereo[0] += weight * v[0];
                                    stereo[1] += weight * v[1];
                                    weights += weight;
                                }
                                (stereo, weights)
                            }
                        };
                        if weights.abs() > 1e-12 {
                            let gain = track_gain
                                * match &self.polish {
                                    Some(plan) if ducked => plan.lane_duck_gain(
                                        &span.lane,
                                        frame as f64 * 1e6 / SAMPLE_RATE as f64,
                                    ),
                                    _ => 1.0,
                                };
                            for ch in 0..2 {
                                out[(frame - start) as usize * 2 + ch] +=
                                    stereo[ch] / weights * gain;
                            }
                        }
                    }
                }
            }
        }
        Ok(mixed)
    }

    /// A pitched word (HYP-6) for frames `start..end`: grains of its sound every
    /// [`PITCH_HOP`] frames (`speed` times that far apart in its sound, so a sped clip's word
    /// keeps its timeline length), each read `pitch` times faster from about where it would play
    /// (moved by up to [`GRAIN_SEEK`] to line up with the grain before), so it sounds higher
    /// and keeps its length; with its track's gain and ducking. The moves are worked out from
    /// the word's start on every read, so any chunk is the same however the output is read.
    fn pitched(&self, span: &Span, start: u64, end: u64) -> Result<Vec<f64>, String> {
        let mut mixed = vec![0f64; (end - start) as usize * 2];
        let a = (start.max(ceil_frame(span.edited_start))) as i64;
        let b = (end.min(ceil_frame(span.edited_end))) as i64;
        if b <= a {
            return Ok(mixed);
        }
        let (hop, rate) = (PITCH_HOP, span.pitch);
        let origin = ceil_frame(span.edited_start) as i64;
        let source = (span.source_start as f64 * SAMPLE_RATE as f64 / 1e6).round() as i64;
        let last = (ceil_frame(span.edited_end) as i64 - origin + hop).div_euclid(hop);
        let reach = (hop as f64 * rate).ceil() as i64 + GRAIN_SEEK + 2;
        let centre = |k: i64| source + (k as f64 * hop as f64 * span.speed).round() as i64;
        let base = centre(0) - reach;
        let sound = self.sound(span, vec![(base, centre(last) + reach)])?;
        let all = sound.frames(base, (centre(last) + reach - base) as usize);
        let at = |p: f64, ch: usize| {
            let p = (p - base as f64).clamp(0.0, (all.len() / 2 - 2) as f64);
            let (i, f) = (p.floor() as usize, p.fract());
            all[i * 2 + ch] * (1.0 - f) + all[(i + 1) * 2 + ch] * f
        };
        let mono = |p: f64| (at(p, 0) + at(p, 1)) as f32;
        // Each grain's move, lining its start up with the end of the grain before.
        let k1 = (b - 1 - origin + hop).div_euclid(hop).min(last);
        let mut moves = vec![0i64];
        for k in 1..=k1 {
            let before = (centre(k - 1) + moves[k as usize - 1]) as f64;
            let target: Vec<f32> = (0..hop).map(|j| mono(before + j as f64 * rate)).collect();
            let candidates: Vec<f32> = (-GRAIN_SEEK..hop + GRAIN_SEEK)
                .map(|j| mono(centre(k) as f64 + (j - hop) as f64 * rate))
                .collect();
            // A move of the grain's output by `s` frames reads `s * rate` of its sound.
            moves.push((best_shift(&candidates, &target) as f64 * rate).round() as i64);
        }
        let k0 = (a - origin - hop).div_euclid(hop) + 1;
        for k in k0.max(0)..=k1 {
            let middle = origin + k * hop;
            let from = (centre(k) + moves[k as usize]) as f64;
            for n in (middle - hop).max(a)..(middle + hop).min(b) {
                let j = n - middle;
                let weight = 0.5 * (1.0 + (std::f64::consts::PI * j as f64 / hop as f64).cos());
                let p = from + j as f64 * rate;
                for ch in 0..2 {
                    mixed[(n as u64 - start) as usize * 2 + ch] += weight * at(p, ch);
                }
            }
        }
        let ducked = self.polish.as_ref().filter(|plan| plan.ducks(&span.lane));
        for n in a as u64..b as u64 {
            let gain = span.gain
                * ducked.map_or(1.0, |plan| {
                    plan.lane_duck_gain(&span.lane, n as f64 * 1e6 / SAMPLE_RATE as f64)
                });
            for ch in 0..2 {
                mixed[(n - start) as usize * 2 + ch] *= gain;
            }
        }
        Ok(mixed)
    }

    /// A span played faster or slower, for frames `start..end`: its sound stretched in time
    /// keeping its pitch (WSOLA), with its track's gain and ducking.
    ///
    /// Grains of [`GRAIN_HOP`] either side of their centre, one every [`GRAIN_HOP`] output
    /// frames from where the stretch starts, each read from the sound where the speed puts it,
    /// moved by up to [`GRAIN_SEEK`] to line up with the grain before. The moves are worked
    /// out a block of grains at a time, each block from a few grains before it, so any chunk
    /// of output is the same however the output is read.
    fn stretch(&self, span: &Span, start: u64, end: u64) -> Result<Vec<f64>, String> {
        let mut mixed = vec![0f64; (end - start) as usize * 2];
        let a = (start.max(ceil_frame(span.edited_start))) as i64;
        let b = (end.min(ceil_frame(span.edited_end))) as i64;
        if b <= a {
            return Ok(mixed);
        }
        let grid = Grains::of(span);
        let (k0, k1) = (grid.first_reaching(a), grid.last_reaching(b - 1));
        let shifts = self.grain_shifts(span, &grid, k0, k1)?;
        let centres: Vec<i64> = (k0..=k1)
            .zip(&shifts)
            .map(|(k, shift)| grid.input(k) + shift)
            .collect();
        let sound = self.sound(
            span,
            centres
                .iter()
                .map(|c| (c - GRAIN_HOP, c + GRAIN_HOP))
                .collect(),
        )?;
        for (k, centre) in (k0..=k1).zip(centres) {
            let at = grid.output(k);
            let samples = sound.frames(centre - GRAIN_HOP, 2 * GRAIN_HOP as usize);
            for n in (at - GRAIN_HOP).max(a)..(at + GRAIN_HOP).min(b) {
                let j = n - at;
                let weight =
                    0.5 * (1.0 + (std::f64::consts::PI * j as f64 / GRAIN_HOP as f64).cos());
                let from = (j + GRAIN_HOP) as usize * 2;
                for ch in 0..2 {
                    mixed[(n as u64 - start) as usize * 2 + ch] += weight * samples[from + ch];
                }
            }
        }
        let ducked = self.polish.as_ref().filter(|plan| plan.ducks(&span.lane));
        for n in a as u64..b as u64 {
            let gain = span.gain
                * ducked.map_or(1.0, |plan| {
                    plan.lane_duck_gain(&span.lane, n as f64 * 1e6 / SAMPLE_RATE as f64)
                });
            for ch in 0..2 {
                mixed[(n - start) as usize * 2 + ch] *= gain;
            }
        }
        Ok(mixed)
    }

    /// The moves of grains `k0..=k1` of `span`'s stretch, from blocks worked out once.
    fn grain_shifts(
        &self,
        span: &Span,
        grid: &Grains,
        k0: i64,
        k1: i64,
    ) -> Result<Vec<i64>, String> {
        let mut out = Vec::with_capacity((k1 - k0 + 1) as usize);
        for block in k0.div_euclid(SHIFT_BLOCK)..=k1.div_euclid(SHIFT_BLOCK) {
            let key = (span.stretch, block);
            let cached = self
                .shifts
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .get(&key)
                .cloned();
            let shifts = match cached {
                Some(shifts) => shifts,
                None => {
                    let shifts = Arc::new(self.block_shifts(span, grid, block)?);
                    let mut cache = self.shifts.lock().unwrap_or_else(|e| e.into_inner());
                    if cache.len() >= MAX_SHIFT_BLOCKS {
                        cache.clear();
                    }
                    cache.insert(key, shifts.clone());
                    shifts
                }
            };
            let first = block * SHIFT_BLOCK;
            for k in k0.max(first)..=k1.min(first + SHIFT_BLOCK - 1) {
                out.push(shifts[(k - first) as usize]);
            }
        }
        Ok(out)
    }

    /// Works out the moves of block `block`'s grains: from a few grains before it (or the
    /// stretch's first, which stays where it is), each grain moves to where its start best
    /// carries on from the last one's centre.
    fn block_shifts(&self, span: &Span, grid: &Grains, block: i64) -> Result<Vec<i64>, String> {
        let first = block * SHIFT_BLOCK;
        let from = (first - SHIFT_LEAD).max(0);
        let end = first + SHIFT_BLOCK;
        let sound = self.sound(
            span,
            (from..end)
                .map(|k| {
                    let m = grid.input(k);
                    (m - GRAIN_SEEK - GRAIN_HOP, m + GRAIN_SEEK + GRAIN_HOP)
                })
                .collect(),
        )?;
        let mono = |at: i64, len: usize| -> Vec<f32> {
            sound
                .frames(at, len)
                .chunks_exact(2)
                .map(|s| ((s[0] + s[1]) * 0.5) as f32)
                .collect()
        };
        let mut shifts = Vec::with_capacity(SHIFT_BLOCK as usize);
        if from == first {
            shifts.push(0);
        }
        let mut last = grid.input(from);
        for k in from + 1..end {
            let m = grid.input(k);
            let target = mono(last, GRAIN_HOP as usize);
            let candidates = mono(
                m - GRAIN_SEEK - GRAIN_HOP,
                (2 * GRAIN_SEEK + GRAIN_HOP) as usize,
            );
            let shift = best_shift(&candidates, &target);
            last = m + shift;
            if k >= first {
                shifts.push(shift);
            }
        }
        Ok(shifts)
    }

    /// `span`'s sound itself at the output rate over `windows` of frames of its own time
    /// (merged where they meet), silent before it starts.
    fn sound(&self, span: &Span, mut windows: Vec<(i64, i64)>) -> Result<Sound, String> {
        windows.sort_unstable();
        let mut merged: Vec<(i64, i64)> = Vec::new();
        for (a, b) in windows {
            match merged.last_mut() {
                Some(last) if a <= last.1 => last.1 = last.1.max(b),
                _ => merged.push((a, b)),
            }
        }
        let source = span.source();
        let mut pieces = Vec::with_capacity(merged.len());
        for (a, b) in merged {
            let mut samples = vec![0f64; (b - a) as usize * 2];
            let from = a.max(0);
            if b > from {
                let rendered = self.render(&source, from as u64, b as u64, false)?;
                samples[(from - a) as usize * 2..].copy_from_slice(&rendered);
                // Its muted moments, before it is stretched.
                if !span.mutes.is_empty() {
                    for n in from..b {
                        let us = n as f64 * 1e6 / SAMPLE_RATE as f64;
                        let gain = mute_gain(&span.mutes, us);
                        if gain < 1.0 {
                            let room = span.room.as_ref().map_or(0.0, |t| t.at(us) * (1.0 - gain));
                            let at = (n - a) as usize * 2;
                            samples[at] = samples[at] * gain + room;
                            samples[at + 1] = samples[at + 1] * gain + room;
                        }
                    }
                }
            }
            pieces.push((a, samples));
        }
        Ok(Sound { pieces })
    }
}

/// Output frames either side of a stretch grain's centre, and between centres (15 ms).
const GRAIN_HOP: i64 = 720;
/// How far a grain may move in the sound to line up with the one before (10 ms).
const GRAIN_SEEK: i64 = 480;
/// Grains whose moves are worked out together.
const SHIFT_BLOCK: i64 = 32;
/// Grains before a block its moves are worked out from.
const SHIFT_LEAD: i64 = 4;
/// Blocks of moves kept (about 8 minutes of stretched sound).
const MAX_SHIFT_BLOCKS: usize = 1024;

/// The grains of a stretch: grain `k` is centred `k` hops after where the stretch starts on
/// the timeline, read from as far into its sound as the speed takes it.
struct Grains {
    output: i64,
    source: f64,
    speed: f64,
}

impl Grains {
    fn of(span: &Span) -> Self {
        Self {
            output: ceil_frame(span.stretch_edited) as i64,
            source: span.stretch_source as f64 * SAMPLE_RATE as f64 / 1e6,
            speed: span.speed,
        }
    }

    fn output(&self, k: i64) -> i64 {
        self.output + k * GRAIN_HOP
    }

    /// Where grain `k` is read from before it moves.
    fn input(&self, k: i64) -> i64 {
        (self.source + (k * GRAIN_HOP) as f64 * self.speed).round() as i64
    }

    /// The first grain reaching output frame `n` or later.
    fn first_reaching(&self, n: i64) -> i64 {
        ((n - self.output - GRAIN_HOP).div_euclid(GRAIN_HOP) + 1).max(0)
    }

    /// The last grain reaching output frame `n` or earlier.
    fn last_reaching(&self, n: i64) -> i64 {
        (n - self.output + GRAIN_HOP).div_euclid(GRAIN_HOP)
    }
}

/// How far (within [`GRAIN_SEEK`]) to move a grain so the start of it best matches `target`:
/// `candidates` holds the sound from `GRAIN_SEEK` before its start to `GRAIN_SEEK` after.
/// Searched coarsely, then around the best; no move wins ties.
fn best_shift(candidates: &[f32], target: &[f32]) -> i64 {
    let len = target.len();
    let score = |shift: i64, step: usize| {
        let window = &candidates[(shift + GRAIN_SEEK) as usize..][..len];
        let (mut cross, mut energy) = (0f32, 0f32);
        for i in (0..len).step_by(step) {
            cross += window[i] * target[i];
            energy += window[i] * window[i];
        }
        cross / (energy + 1e-9).sqrt()
    };
    let mut best = (score(0, 4), 0);
    for shift in (-GRAIN_SEEK..=GRAIN_SEEK).step_by(4) {
        let s = score(shift, 4);
        if s > best.0 {
            best = (s, shift);
        }
    }
    let coarse = best.1;
    best = (score(coarse, 1), coarse);
    for shift in (coarse - 3).max(-GRAIN_SEEK)..=(coarse + 3).min(GRAIN_SEEK) {
        let s = score(shift, 1);
        if s > best.0 {
            best = (s, shift);
        }
    }
    best.1
}

/// Stretches of a sound at the output rate: (first frame, stereo samples).
struct Sound {
    pieces: Vec<(i64, Vec<f64>)>,
}

impl Sound {
    /// Frames `[at, at + len)`, which lie in one stretch.
    fn frames(&self, at: i64, len: usize) -> &[f64] {
        let i = self.pieces.partition_point(|(start, _)| *start <= at) - 1;
        let (start, samples) = &self.pieces[i];
        let from = (at - start) as usize * 2;
        &samples[from..from + len * 2]
    }
}

/// Reads frames `[from, to)` interleaved, with zeros before and after the file.
fn read_padded(reader: &mut PcmReader, from: i64, to: i64) -> Result<Vec<f32>, String> {
    let info = reader.info().clone();
    let channels = info.channels as usize;
    let mut out = vec![0f32; (to - from).max(0) as usize * channels];
    let a = from.max(0) as u64;
    let b = (to.max(0) as u64).min(info.frame_count);
    if b > a {
        reader.seek_to_frame(a)?;
        let offset = (a as i64 - from) as usize * channels;
        let want = (b - a) as usize;
        reader.read_frames(&mut out[offset..offset + want * channels], want)?;
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::generate_pcm16_wav;
    use crate::project::audio::TrackMix;
    use crate::sequence::edit::SequenceEdit;
    use crate::sequence::{Asset, AssetKind, Clip, Fit, Stream, StreamKind};

    /// A project of sound files, each `(id, role, rate, channels, samples)` an audio asset in
    /// `assets/media` placed at the start of its own audio track (A1, A2, ...).
    fn files(sounds: Vec<(&str, Role, u32, u16, Vec<i16>)>) -> (tempfile::TempDir, EditDocument) {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("assets/media")).unwrap();
        let mut doc = EditDocument::default();
        for (id, role, rate, channels, values) in sounds {
            let relative = format!("assets/media/{id}.wav");
            std::fs::write(
                dir.path().join(&relative),
                generate_pcm16_wav(rate, channels, &values),
            )
            .unwrap();
            let duration =
                (values.len() as u128 / channels as u128 * 1_000_000 / rate as u128) as u64;
            doc.assets.push(Asset {
                licence: None,
                id: id.into(),
                name: format!("{id}.wav"),
                kind: AssetKind::Audio,
                path: dir
                    .path()
                    .join(format!("{id}.wav"))
                    .to_string_lossy()
                    .into_owned(),
                streams: vec![Stream {
                    id: "sound0".into(),
                    kind: StreamKind::Sound,
                    role,
                    name: id.into(),
                    audio_path: Some(relative),
                    fps: None,
                }],
                duration_us: duration,
                width: 0,
                height: 0,
                pauses: Vec::new(),
                missing: false,
            });
            let at = doc.sequence.audio_tracks().count();
            doc.sequence = crate::sequence::edit::apply(
                &doc.sequence,
                &doc.assets,
                &SequenceEdit::PlaceAsset {
                    asset_id: id.into(),
                    at_us: 0,
                    track_id: None,
                    streams: vec![],
                    range: None,
                },
            )
            .unwrap()
            .0;
            assert_eq!(doc.sequence.audio_tracks().count(), at + 1);
        }
        (dir, doc)
    }

    fn fixture(rate: u32, channels: u16, values: Vec<i16>) -> (tempfile::TempDir, EditDocument) {
        files(vec![("mic", Role::Mic, rate, channels, values)])
    }

    #[test]
    fn mouth_click_cleanup_preserves_timing_background_and_chunked_reads() {
        if super::super::ffmpeg::ffmpeg_path().is_err() {
            return;
        }
        let mut values = vec![0i16; 48_000];
        values[24_000] = 25_000;
        let (dir, mut doc) = files(vec![
            ("mic", Role::Mic, 48_000, 1, values.clone()),
            ("pc", Role::Background, 48_000, 1, values),
        ]);
        let original = std::fs::read(dir.path().join("assets/media/mic.wav")).unwrap();
        let before = AudioMixer::new(dir.path(), &doc).unwrap();
        let plain = before.read_frames(23_000, 2_000).unwrap();
        doc.audio.mouth_clicks = true;
        doc.audio.mouth_click_strength = 75;
        let repaired = AudioMixer::new(dir.path(), &doc).unwrap();
        assert_eq!(before.total_frames, repaired.total_frames);
        assert_eq!(
            repaired.clean_files.len(),
            1,
            "Background audio is never repaired"
        );
        let whole = repaired.read_frames(23_000, 2_000).unwrap();
        let pieces: Vec<_> = [
            repaired.read_frames(23_000, 777).unwrap(),
            repaired.read_frames(23_777, 1_223).unwrap(),
        ]
        .concat();
        assert_eq!(whole, pieces);
        assert!(
            whole[2_000].abs() < plain[2_000].abs(),
            "The mic impulse must be reduced"
        );
        assert!(whole[2_000] > 20_000, "The PC impulse must remain");
        assert_eq!(
            std::fs::read(dir.path().join("assets/media/mic.wav")).unwrap(),
            original
        );
        // Bypass is sample-identical, including after another mixer has prepared cleanup.
        doc.audio.mouth_clicks = false;
        assert_eq!(
            AudioMixer::new(dir.path(), &doc)
                .unwrap()
                .read_frames(23_000, 2_000)
                .unwrap(),
            plain
        );
        // Reordered/repeated excerpts read the same repaired source, not a new repair at cuts.
        doc.audio.mouth_clicks = true;
        doc.sequence
            .tracks
            .retain(|t| t.clips.iter().any(|c| c.asset == "mic"));
        clips(
            &mut doc,
            &[(0, 400_000, 200_000), (200_000, 400_000, 200_000)],
        );
        let repeated = AudioMixer::new(dir.path(), &doc).unwrap();
        assert_eq!(
            repeated.read_frames(2_000, 3_000).unwrap(),
            repeated.read_frames(11_600, 3_000).unwrap()
        );
    }

    #[test]
    fn noise_reduction_is_each_tracks_own_where_two_play_one_sound() {
        // A second of faint hiss, then a tone over it: enough quiet for a noise profile.
        let rate = 48_000u32;
        let mut state = 1u64;
        let values: Vec<i16> = (0..rate * 2)
            .map(|i| {
                state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
                let hiss = ((state >> 40) as f32 / (1u64 << 24) as f32 - 0.5) * 300.0;
                let tone = if i >= rate {
                    8000.0 * (std::f32::consts::TAU * 220.0 * i as f32 / rate as f32).sin()
                } else {
                    0.0
                };
                (hiss + tone) as i16
            })
            .collect();
        let (dir, mut doc) = fixture(rate, 1, values);
        doc.sequence = crate::sequence::edit::apply(
            &doc.sequence,
            &doc.assets,
            &SequenceEdit::PlaceAsset {
                asset_id: "mic".into(),
                at_us: 0,
                track_id: None,
                streams: vec![],
                range: None,
            },
        )
        .unwrap()
        .0;
        let (a1, a2) = (lane(&doc, 0), lane(&doc, 1));
        // The spectral denoiser in the mix (a model cleans a copy before it instead).
        doc.audio.noise_model = crate::project::audio::NoiseModel::Spectral;
        doc.audio.tracks.insert(
            a1.clone(),
            TrackMix {
                denoise_db: Some(18.0),
                ..Default::default()
            },
        );
        let lanes = lanes(dir.path(), &doc);
        let plan = PolishPlan::build(dir.path(), &doc.audio, &lanes, doc.duration_us()).unwrap();
        assert!(plan.denoiser(&a1, "assets/media/mic.wav").is_some());
        assert!(
            plan.denoiser(&a2, "assets/media/mic.wav").is_none(),
            "A2 has it off"
        );
    }

    /// The id of audio track `n` (0 is A1).
    fn lane(doc: &EditDocument, n: usize) -> String {
        doc.sequence.audio_tracks().nth(n).unwrap().id.clone()
    }

    /// Clips of the first track's sound at `(start, in, length)`.
    fn clips(doc: &mut EditDocument, parts: &[(u64, u64, u64)]) {
        let parts: Vec<_> = parts.iter().map(|&(s, i, d)| (s, i, d, 1.0)).collect();
        clips_at_speed(doc, &parts);
    }

    /// Clips of the first track's sound at `(start, in, length, speed)`.
    fn clips_at_speed(doc: &mut EditDocument, parts: &[(u64, u64, u64, f64)]) {
        let asset = doc.sequence.tracks[0].clips[0].asset.clone();
        doc.sequence.tracks[0].clips = parts
            .iter()
            .enumerate()
            .map(|(i, &(start_us, in_us, duration_us, speed))| Clip {
                mix: Default::default(),
                grade: None,
                id: format!("c{}", i + 100),
                asset: asset.clone(),
                stream: "sound0".into(),
                start_us,
                in_us,
                duration_us,
                link: None,
                follows: None,
                fit: Fit::Contain,
                speed,
            })
            .collect();
    }

    /// Times a signal crosses zero upwards in `samples` (interleaved stereo, left channel).
    fn rising_crossings(samples: &[f64]) -> usize {
        samples
            .chunks_exact(2)
            .map(|f| f[0])
            .collect::<Vec<_>>()
            .windows(2)
            .filter(|w| w[0] < 0.0 && w[1] >= 0.0)
            .count()
    }

    /// A clip at twice the speed plays its sound in half the time at the same pitch and level,
    /// reads the same however it is chunked, and split in two sounds as if it were whole.
    #[test]
    fn a_faster_clip_keeps_its_pitch_and_splits_without_a_seam() {
        let rate = 48_000usize;
        let values: Vec<i16> = (0..rate * 2)
            .map(|i| {
                (8000.0 * (std::f64::consts::TAU * 220.0 * i as f64 / rate as f64).sin()) as i16
            })
            .collect();
        let (dir, mut doc) = fixture(rate as u32, 1, values);
        clips_at_speed(&mut doc, &[(0, 0, 1_000_000, 2.0)]);
        let mixer = AudioMixer::new(dir.path(), &doc).unwrap();
        assert_eq!(mixer.total_frames, 48_000);
        let whole = mix_all(&mixer);
        let middle = seconds(&whole, 0.1, 0.9);
        // 220 Hz for 0.8 s: 176 cycles (it would be 352 if the pitch went up).
        let cycles = rising_crossings(middle);
        assert!((cycles as i64 - 176).abs() <= 2, "{cycles} cycles");
        let level = rms(middle) / (8000.0 / 32767.0 / 2f64.sqrt());
        assert!((level - 1.0).abs() < 0.1, "level {level}");
        let a = mixer.read_frames(20_000, 3_000).unwrap();
        let mut b = mixer.read_frames(20_000, 1_111).unwrap();
        b.extend(mixer.read_frames(21_111, 1_889).unwrap());
        assert_eq!(a, b);
        // Split at 0.4 s of the timeline (0.8 s of the sound).
        clips_at_speed(
            &mut doc,
            &[(0, 0, 400_000, 2.0), (400_000, 800_000, 600_000, 2.0)],
        );
        let split = mix_all(&AudioMixer::new(dir.path(), &doc).unwrap());
        assert_eq!(split, whole);
        // Half speed: twice as long, same pitch.
        clips_at_speed(&mut doc, &[(0, 0, 4_000_000, 0.5)]);
        let slow = mix_all(&AudioMixer::new(dir.path(), &doc).unwrap());
        assert_eq!(slow.len(), 4 * 96_000);
        let cycles = rising_crossings(seconds(&slow, 0.5, 3.5));
        assert!((cycles as i64 - 660).abs() <= 2, "{cycles} cycles");
    }

    /// A pitched word (HYP-6) plays an octave up for its stretch, keeps its length and reads
    /// the same however it is chunked; the voice around it is untouched.
    #[test]
    fn a_pitched_word_goes_up_and_reads_the_same_in_any_chunks() {
        use crate::effects::{EffectKind, ScreenEffect};
        let rate = 48_000usize;
        let values: Vec<i16> = (0..rate * 2)
            .map(|i| {
                (8000.0 * (std::f64::consts::TAU * 220.0 * i as f64 / rate as f64).sin()) as i16
            })
            .collect();
        let (dir, mut doc) = fixture(rate as u32, 1, values);
        let asset = doc.assets[0].id.clone();
        doc.effects.push(ScreenEffect {
            id: "fx1".into(),
            kind: EffectKind::PitchUp,
            asset: Some(asset),
            start_us: 500_000,
            end_us: 1_000_000,
            area: crate::effects::Area {
                x: 0.0,
                y: 0.0,
                w: 1.0,
                h: 1.0,
            },
            amount: Some(2.0),
            graphic: None,
            hype: None,
        });
        let mixer = AudioMixer::new(dir.path(), &doc).unwrap();
        let whole = mix_all(&mixer);
        // 0.3 s at 440 Hz: 132 cycles; before it, 0.3 s at 220 Hz: 66.
        let up = rising_crossings(seconds(&whole, 0.6, 0.9));
        assert!((up as i64 - 132).abs() <= 3, "{up} cycles pitched");
        let plain = rising_crossings(seconds(&whole, 0.1, 0.4));
        assert!((plain as i64 - 66).abs() <= 1, "{plain} cycles plain");
        let level = rms(seconds(&whole, 0.6, 0.9)) / rms(seconds(&whole, 0.1, 0.4));
        assert!((level - 1.0).abs() < 0.15, "level {level}");
        let a = mixer.read_frames(30_000, 3_000).unwrap();
        let mut b = mixer.read_frames(30_000, 1_111).unwrap();
        b.extend(mixer.read_frames(31_111, 1_889).unwrap());
        assert_eq!(a, b);
    }

    /// A sound effect of `kind` over `start_us..end_us` of the fixture's sound.
    fn voice_effect(
        doc: &mut EditDocument,
        kind: crate::effects::EffectKind,
        start_us: u64,
        end_us: u64,
        amount: f32,
    ) {
        let asset = doc.assets[0].id.clone();
        doc.effects.push(crate::effects::ScreenEffect {
            id: format!("fx{}", doc.effects.len() + 1),
            kind,
            asset: Some(asset),
            start_us,
            end_us,
            area: crate::effects::Area {
                x: 0.0,
                y: 0.0,
                w: 1.0,
                h: 1.0,
            },
            amount: Some(amount),
            graphic: None,
            hype: None,
        });
    }

    /// On a clip played twice as fast, a pitched word goes up and keeps the clip's pace, and
    /// a word's echoes are as short as the word plays, each its delay after the one before.
    #[test]
    fn voice_effects_follow_a_sped_clip() {
        use crate::effects::EffectKind;
        let rate = 48_000usize;
        let tone = |i: usize| {
            (8000.0 * (std::f64::consts::TAU * 220.0 * i as f64 / rate as f64).sin()) as i16
        };
        let values: Vec<i16> = (0..rate * 2).map(tone).collect();
        let (dir, mut doc) = fixture(rate as u32, 1, values);
        clips_at_speed(&mut doc, &[(0, 0, 1_000_000, 2.0)]);
        voice_effect(&mut doc, EffectKind::PitchUp, 1_000_000, 1_600_000, 2.0);
        let mixer = AudioMixer::new(dir.path(), &doc).unwrap();
        let whole = mix_all(&mixer);
        assert_eq!(whole.len(), 96_000);
        // The word plays from 0.5 s to 0.8 s of the timeline: 0.24 s at 440 Hz is 105.6
        // cycles; before it, 0.3 s at 220 Hz is 66.
        let up = rising_crossings(seconds(&whole, 0.53, 0.77));
        assert!((up as i64 - 106).abs() <= 3, "{up} cycles pitched");
        let plain = rising_crossings(seconds(&whole, 0.1, 0.4));
        assert!((plain as i64 - 66).abs() <= 1, "{plain} cycles plain");
        let after = rising_crossings(seconds(&whole, 0.85, 0.95));
        assert!((after as i64 - 22).abs() <= 1, "{after} cycles after");
        let a = mixer.read_frames(30_000, 3_000).unwrap();
        let mut b = mixer.read_frames(30_000, 1_111).unwrap();
        b.extend(mixer.read_frames(31_111, 1_889).unwrap());
        assert_eq!(a, b);

        // A word of tone from 0.4 s to 0.6 s of the sound, silence round it.
        let values: Vec<i16> = (0..rate * 2)
            .map(|i| {
                if (19_200..28_800).contains(&i) {
                    tone(i)
                } else {
                    0
                }
            })
            .collect();
        let (dir, mut doc) = fixture(rate as u32, 1, values);
        clips_at_speed(&mut doc, &[(0, 0, 1_000_000, 2.0)]);
        voice_effect(&mut doc, EffectKind::Echo, 400_000, 600_000, 0.5);
        let whole = mix_all(&AudioMixer::new(dir.path(), &doc).unwrap());
        // The word at 0.2-0.3 s, its echoes at 0.38-0.48, 0.56-0.66 and 0.74-0.84 s.
        let word = rms(seconds(&whole, 0.22, 0.28));
        let first = rms(seconds(&whole, 0.40, 0.46)) / word;
        assert!((first - 0.5).abs() < 0.08, "first echo {first}");
        let second = rms(seconds(&whole, 0.58, 0.64)) / word;
        assert!((second - 0.25).abs() < 0.05, "second echo {second}");
        for (from, to) in [(0.31, 0.37), (0.495, 0.545), (0.675, 0.725)] {
            let gap = rms(seconds(&whole, from, to));
            assert!(gap < word * 0.01, "sound at {from}-{to} s: {gap}");
        }
    }

    /// A bleep on speech with no screen recording (a faceless narration, HYP-6) anchors on the
    /// speech and plays over its word, the voice gone under it.
    #[test]
    fn a_bleep_on_a_narration_with_no_picture_plays() {
        use crate::effects::EffectKind;
        let rate = 48_000usize;
        let values: Vec<i16> = (0..rate * 2)
            .map(|i| {
                (8000.0 * (std::f64::consts::TAU * 220.0 * i as f64 / rate as f64).sin()) as i16
            })
            .collect();
        let (dir, mut doc) = fixture(rate as u32, 1, values);
        assert!(doc.sequence.video_tracks().all(|t| t.clips.is_empty()));
        assert!(crate::effects::anchor(&doc, 500_000, 900_000).is_err());
        let (asset, start, end) =
            crate::effects::anchor_sound(&doc, 500_000, 900_000).expect("anchors on the speech");
        assert_eq!(
            (asset.as_str(), start, end),
            (doc.assets[0].id.as_str(), 500_000, 900_000)
        );
        voice_effect(&mut doc, EffectKind::Bleep, start, end, 1.0);
        let whole = mix_all(&AudioMixer::new(dir.path(), &doc).unwrap());
        let (voice, bleeped) = (rms(seconds(&whole, 0.1, 0.4)), seconds(&whole, 0.55, 0.85));
        assert!(rms(bleeped) > voice * 0.5, "the bleep's tone plays");
        // 0.3 s of 1 kHz: 300 cycles, not 66 of the voice.
        let cycles = rising_crossings(bleeped);
        assert!((cycles as i64 - 300).abs() <= 3, "{cycles} cycles");
    }

    #[test]
    fn music_drops_and_bleeps_follow_the_timeline() {
        let drops = [(1_000_000, 2_000_000)];
        assert_eq!(drop_gain(&drops, 1_500_000.0), 0.0);
        assert_eq!(drop_gain(&drops, 900_000.0), 1.0);
        assert!(drop_gain(&drops, 985_000.0) > 0.4 && drop_gain(&drops, 985_000.0) < 0.6);
        assert_eq!(drop_gain(&drops, 2_010_000.0), 1.0);
        let bleeps = [(1_000_000, 1_400_000)];
        assert_eq!(bleep_at(&bleeps, 999_999.0), 0.0);
        let peak = (0..96)
            .map(|i| bleep_at(&bleeps, 1_200_000.0 + i as f64 * 1e6 / 48_000.0).abs())
            .fold(0.0, f64::max);
        assert!((peak - BLEEP_LEVEL).abs() < 0.01, "peak {peak}");
    }

    /// Mic: hiss, then a 220 Hz "voice" from 1 s to 2 s, then hiss. System: a steady
    /// 1 kHz stereo tone. Both 3 s at 48 kHz.
    fn polish_fixture(with_system: bool) -> (tempfile::TempDir, EditDocument) {
        let rate = 48_000usize;
        let mut state = 9u64;
        let mic: Vec<i16> = (0..rate * 3)
            .map(|i| {
                state = state
                    .wrapping_mul(6364136223846793005)
                    .wrapping_add(1442695040888963407);
                let hiss = ((state >> 40) as f64 / (1u64 << 24) as f64 - 0.5) * 600.0;
                let voice = if (rate..rate * 2).contains(&i) {
                    9000.0 * (std::f64::consts::TAU * 220.0 * i as f64 / rate as f64).sin()
                } else {
                    0.0
                };
                (hiss + voice) as i16
            })
            .collect();
        let mut sounds = vec![("mic", Role::Mic, rate as u32, 1, mic)];
        if with_system {
            let system: Vec<i16> = (0..rate * 3)
                .flat_map(|i| {
                    let v =
                        8000.0 * (std::f64::consts::TAU * 1000.0 * i as f64 / rate as f64).sin();
                    [v as i16, v as i16]
                })
                .collect();
            sounds.push(("system", Role::Background, rate as u32, 2, system));
        }
        files(sounds)
    }

    fn mix_all(mixer: &AudioMixer) -> Vec<f64> {
        let mut out = Vec::new();
        let mut frame = 0;
        while frame < mixer.total_frames {
            let pcm = mixer.read_frames(frame, CHUNK_FRAMES).unwrap();
            out.extend(pcm.iter().map(|&s| s as f64 / 32767.0));
            frame += CHUNK_FRAMES as u64;
        }
        out
    }

    fn rms(samples: &[f64]) -> f64 {
        (samples.iter().map(|s| s * s).sum::<f64>() / samples.len() as f64).sqrt()
    }

    /// Interleaved stereo samples for `[a, b)` seconds.
    fn seconds(samples: &[f64], a: f64, b: f64) -> &[f64] {
        &samples[(a * 96_000.0) as usize..(b * 96_000.0) as usize]
    }

    #[test]
    fn ducking_lowers_background_sound_only_under_speech() {
        let (dir, mut doc) = polish_fixture(true);
        let plain = mix_all(&AudioMixer::new(dir.path(), &doc).unwrap());
        doc.audio.duck_system_audio = true;
        doc.audio.duck_db = 12.0;
        let ducked = mix_all(&AudioMixer::new(dir.path(), &doc).unwrap());
        let diff: Vec<f64> = plain.iter().zip(&ducked).map(|(a, b)| a - b).collect();
        assert!(
            rms(seconds(&diff, 0.2, 0.6)) < 1e-3,
            "no speech, no ducking"
        );
        // Under speech the system tone (rms 8000/32767/sqrt 2) drops by 12 dB.
        let system_rms = 8000.0 / 32767.0 / 2f64.sqrt();
        let removed = rms(seconds(&diff, 1.2, 1.8)) / system_rms;
        let expected = 1.0 - 10f64.powf(-12.0 / 20.0);
        assert!((removed - expected).abs() < 0.03, "removed {removed}");
        // The hold keeps it ducked briefly after speech, then it recovers.
        assert!(rms(seconds(&diff, 2.0, 2.2)) > 0.05);
        assert!(rms(seconds(&diff, 2.8, 3.0)) < 1e-3);
    }

    /// A clip's own gain lowers it on top of its track's, and its fade starts from silence.
    #[test]
    fn a_clips_gain_and_fade_change_only_that_clip() {
        let (dir, mut doc) = polish_fixture(true);
        let plain = mix_all(&AudioMixer::new(dir.path(), &doc).unwrap());
        let system = lane(&doc, 1);
        let track = doc
            .sequence
            .tracks
            .iter_mut()
            .find(|t| t.id == system)
            .unwrap();
        track.clips[0].mix = crate::sequence::ClipMix {
            gain_db: -6.0,
            fade_in_us: 1_000_000,
            fade_out_us: 0,
            muted: false,
        };
        let changed = mix_all(&AudioMixer::new(dir.path(), &doc).unwrap());
        let diff: Vec<f64> = plain.iter().zip(&changed).map(|(a, b)| a - b).collect();
        let system_rms = 8000.0 / 32767.0 / 2f64.sqrt();
        // Past the fade, 6 dB down.
        let removed = rms(seconds(&diff, 2.2, 2.8)) / system_rms;
        let expected = 1.0 - 10f64.powf(-6.0 / 20.0);
        assert!((removed - expected).abs() < 0.03, "removed {removed}");
        // At the start of the fade, nearly all of it is gone.
        assert!(rms(seconds(&diff, 0.0, 0.05)) / system_rms > 0.95);
        // Muted, the clip is gone throughout.
        let track = doc
            .sequence
            .tracks
            .iter_mut()
            .find(|t| t.id == system)
            .unwrap();
        track.clips[0].mix.muted = true;
        let muted = mix_all(&AudioMixer::new(dir.path(), &doc).unwrap());
        let diff: Vec<f64> = plain.iter().zip(&muted).map(|(a, b)| a - b).collect();
        assert!((rms(seconds(&diff, 2.2, 2.8)) / system_rms - 1.0).abs() < 0.03);
    }

    /// Ducking set on one lane lowers it; marking the speech track as background takes the
    /// speech away, so nothing ducks.
    #[test]
    fn a_lane_ducks_under_speech_on_any_other_lane() {
        let (dir, mut doc) = polish_fixture(true);
        let plain = mix_all(&AudioMixer::new(dir.path(), &doc).unwrap());
        let system = lane(&doc, 1);
        doc.audio.tracks.insert(
            system,
            TrackMix {
                duck_db: Some(12.0),
                ..Default::default()
            },
        );
        let ducked = mix_all(&AudioMixer::new(dir.path(), &doc).unwrap());
        let diff: Vec<f64> = plain.iter().zip(&ducked).map(|(a, b)| a - b).collect();
        let music_rms = 8000.0 / 32767.0 / 2f64.sqrt();
        let removed = rms(seconds(&diff, 1.2, 1.8)) / music_rms;
        let expected = 1.0 - 10f64.powf(-12.0 / 20.0);
        assert!((removed - expected).abs() < 0.03, "removed {removed}");

        let speech = doc.sequence.audio_tracks().next().unwrap().id.clone();
        let index = doc
            .sequence
            .tracks
            .iter()
            .position(|t| t.id == speech)
            .unwrap();
        doc.sequence.tracks[index].role = Some(Role::Background);
        let unmarked = mix_all(&AudioMixer::new(dir.path(), &doc).unwrap());
        let diff: Vec<f64> = plain.iter().zip(&unmarked).map(|(a, b)| a - b).collect();
        assert!(rms(seconds(&diff, 1.2, 1.8)) < 1e-3);
    }

    #[test]
    fn track_mute_and_volume_apply_to_the_mix() {
        let (dir, mut doc) = polish_fixture(true);
        let both = mix_all(&AudioMixer::new(dir.path(), &doc).unwrap());
        let system = doc
            .sequence
            .tracks
            .iter()
            .position(|t| t.id == lane(&doc, 1))
            .unwrap();
        doc.sequence.tracks[system].muted = true;
        let mixer = AudioMixer::new(dir.path(), &doc).unwrap();
        assert!(mixer.has_audio());
        let mic_only = mix_all(&mixer);
        // The 1 kHz system tone is gone; only the mic is left.
        let system_rms = 8000.0 / 32767.0 / 2f64.sqrt();
        let diff: Vec<f64> = both.iter().zip(&mic_only).map(|(a, b)| a - b).collect();
        assert!((rms(seconds(&diff, 0.2, 2.8)) / system_rms - 1.0).abs() < 0.02);

        doc.sequence.tracks[system].muted = false;
        doc.audio.tracks.insert(
            lane(&doc, 1),
            TrackMix {
                volume_db: -6.0,
                ..Default::default()
            },
        );
        let quieter = mix_all(&AudioMixer::new(dir.path(), &doc).unwrap());
        let diff: Vec<f64> = quieter.iter().zip(&mic_only).map(|(a, b)| a - b).collect();
        let level = rms(seconds(&diff, 0.2, 2.8)) / system_rms;
        assert!(
            (level - 10f64.powf(-6.0 / 20.0)).abs() < 0.02,
            "level {level}"
        );

        for track in doc.sequence.tracks.iter_mut() {
            track.muted = true;
        }
        let silent = AudioMixer::new(dir.path(), &doc).unwrap();
        assert!(
            !silent.has_audio(),
            "every track muted means no audio stream"
        );
    }

    #[test]
    fn noise_reduction_quiets_hiss_and_keeps_speech() {
        let (dir, mut doc) = polish_fixture(false);
        let plain = mix_all(&AudioMixer::new(dir.path(), &doc).unwrap());
        doc.audio.noise_reduction = true;
        doc.audio.noise_reduction_db = 18.0;
        // Spectral: the tone standing in for a voice would be noise to a speech model.
        doc.audio.noise_model = crate::project::audio::NoiseModel::Spectral;
        let clean = mix_all(&AudioMixer::new(dir.path(), &doc).unwrap());
        let hiss_drop =
            20.0 * (rms(seconds(&clean, 0.2, 0.8)) / rms(seconds(&plain, 0.2, 0.8))).log10();
        assert!(hiss_drop < -10.0, "hiss dropped {hiss_drop} dB");
        let voice_change =
            20.0 * (rms(seconds(&clean, 1.2, 1.8)) / rms(seconds(&plain, 1.2, 1.8))).log10();
        assert!(voice_change.abs() < 1.0, "voice changed {voice_change} dB");
    }

    #[test]
    fn normalization_hits_the_target_and_polish_is_chunk_independent() {
        use crate::dsp::loudness::{integrated_lufs, KWeighting};
        let (dir, mut doc) = polish_fixture(true);
        doc.audio.normalize = true;
        doc.audio.target_lufs = -20.0;
        let out = mix_all(&AudioMixer::new(dir.path(), &doc).unwrap());
        let mut filters = [KWeighting::new(48_000), KWeighting::new(48_000)];
        let blocks: Vec<f64> = out
            .chunks(9_600)
            .map(|block| {
                block
                    .chunks_exact(2)
                    .map(|f| {
                        let l = filters[0].process(f[0] as f32);
                        let r = filters[1].process(f[1] as f32);
                        l * l + r * r
                    })
                    .sum::<f64>()
                    / (block.len() / 2) as f64
            })
            .collect();
        let lufs = integrated_lufs(&blocks).unwrap();
        assert!((lufs + 20.0).abs() < 1.0, "measured {lufs} LUFS");

        doc.audio.noise_reduction = true;
        doc.audio.duck_system_audio = true;
        doc.sequence = crate::sequence::edit::apply(
            &doc.sequence,
            &doc.assets,
            &SequenceEdit::DeleteRange {
                ranges: vec![crate::zoom::EditedRange {
                    start_us: 1_100_007,
                    end_us: 1_500_013,
                }],
                ripple: Some(true),
            },
        )
        .unwrap()
        .0;
        let mixer = AudioMixer::new(dir.path(), &doc).unwrap();
        let a = mixer.read_frames(52_700, 300).unwrap();
        let mut b = mixer.read_frames(52_700, 100).unwrap();
        b.extend(mixer.read_frames(52_800, 200).unwrap());
        assert_eq!(a, b);
    }

    #[test]
    fn resamples_24khz_and_keeps_right_channel() {
        let (dir, doc) = fixture(24_000, 2, (0..24_000).flat_map(|_| [0, 16384]).collect());
        let mixer = AudioMixer::new(dir.path(), &doc).unwrap();
        assert_eq!(mixer.total_frames, 48_000);
        for start in [0, 24_000, 43_200] {
            let pcm = mixer.read_frames(start, CHUNK_FRAMES).unwrap();
            assert_eq!(pcm.len(), 9_600);
            assert!(pcm
                .chunks_exact(2)
                .all(|s| s[0] == 0 && (s[1] as i32 - 16384).abs() <= 2));
        }
    }

    #[test]
    fn cuts_are_chunk_independent_and_long_timeline_is_streamed() {
        let (dir, mut doc) = fixture(44_100, 1, vec![16384; 44100]);
        clips(&mut doc, &[(0, 0, 100_013), (100_013, 300_017, 100_082)]);
        let mixer = AudioMixer::new(dir.path(), &doc).unwrap();
        let a = mixer.read_frames(4_700, 300).unwrap();
        let mut b = mixer.read_frames(4_700, 100).unwrap();
        b.extend(mixer.read_frames(4_800, 200).unwrap());
        assert_eq!(a, b);
        // At the cut: both sides of a crossfade, never a dip.
        assert!(a[202] >= 16_000, "{}", a[202]);
        doc.assets[0].duration_us = 3_600_000_000;
        clips(&mut doc, &[(0, 0, 3_600_000_000)]);
        let mixer = AudioMixer::new(dir.path(), &doc).unwrap();
        assert_eq!(
            mixer.read_frames(48_000 * 3599, CHUNK_FRAMES).unwrap(),
            vec![0; CHUNK_FRAMES * 2]
        );
        assert!(mixer.read_frames(0, CHUNK_FRAMES + 1).is_err());
    }

    /// Clips that carry straight on from each other play through without a dip; a real cut
    /// crossfades where both sides have sound to spare, and fades out and in where not.
    #[test]
    fn joined_clips_play_through_and_cuts_crossfade() {
        let (dir, mut doc) = fixture(48_000, 1, vec![16384; 48_000]);
        clips(&mut doc, &[(0, 0, 500_000), (500_000, 500_000, 500_000)]);
        let mixer = AudioMixer::new(dir.path(), &doc).unwrap();
        let pcm = mixer.read_frames(24_000 - 10, 20).unwrap();
        assert!(
            pcm.iter().all(|&s| (s as i32 - 16384).abs() <= 2),
            "{pcm:?}"
        );
        // A cut: over the 16 ms around it both sides play, at equal power (on one steady tone,
        // which adds in phase, up to 3 dB louder at the middle), never dipping.
        clips(&mut doc, &[(0, 0, 500_000), (500_000, 600_000, 400_000)]);
        let mixer = AudioMixer::new(dir.path(), &doc).unwrap();
        let pcm = mixer.read_frames(24_000 - 480, 960).unwrap();
        assert!(pcm.iter().all(|&s| s >= 16_000), "the cut never dips");
        assert!(pcm.iter().all(|&s| s <= 23_200), "{:?}", pcm.iter().max());
        // Frame 480, left channel: the cut.
        assert!(pcm[960] > 23_000, "both sides at the cut: {}", pcm[960]);
        // Nothing before the second clip's first sound: it can only fade in.
        clips(&mut doc, &[(0, 0, 500_000), (500_000, 0, 400_000)]);
        let mixer = AudioMixer::new(dir.path(), &doc).unwrap();
        let pcm = mixer.read_frames(24_000 - 10, 20).unwrap();
        assert!(pcm.iter().any(|&s| (s as i32) < 8_000), "the cut fades");
    }

    /// A muted moment of a sound is silent wherever it plays, fading at its edges; the rest
    /// plays as before.
    #[test]
    fn muted_moments_are_silent_and_fade() {
        let (dir, mut doc) = fixture(48_000, 1, vec![16384; 48_000]);
        let plain = mix_all(&AudioMixer::new(dir.path(), &doc).unwrap());
        let key = crate::sequence::StreamRef::new("mic", "sound0").key();
        doc.noise_mutes.insert(
            key,
            vec![crate::sequence::SourceRange {
                start_us: 500_000,
                end_us: 520_000,
            }],
        );
        let muted = mix_all(&AudioMixer::new(dir.path(), &doc).unwrap());
        let frame = |samples: &[f64], us: u64| samples[(us * 48 / 1000) as usize * 2];
        assert_eq!(frame(&muted, 510_000), 0.0);
        let edge = frame(&muted, 498_500);
        assert!(
            edge > 0.1 && edge < frame(&plain, 498_500),
            "fading: {edge}"
        );
        assert_eq!(frame(&muted, 490_000), frame(&plain, 490_000));
        assert_eq!(frame(&muted, 530_000), frame(&plain, 530_000));
    }

    /// A muted moment plays the sound's own room (its quietest stretch that isn't silence)
    /// instead of silence (SND-4); a sound with no quiet stretch keeps silence.
    #[test]
    fn muted_moments_play_the_rooms_tone() {
        // Half a second of a faint hum (the room), then speech.
        let mut samples: Vec<i16> = (0..24_000)
            .map(|i| ((i as f64 * 0.05).sin() * 80.0) as i16)
            .collect();
        samples.extend(std::iter::repeat_n(16384, 24_000));
        let (dir, mut doc) = fixture(48_000, 1, samples);
        let key = crate::sequence::StreamRef::new("mic", "sound0").key();
        doc.noise_mutes.insert(
            key,
            vec![crate::sequence::SourceRange {
                start_us: 700_000,
                end_us: 760_000,
            }],
        );
        let muted = mix_all(&AudioMixer::new(dir.path(), &doc).unwrap());
        let middle: Vec<f64> = (710..750)
            .map(|ms| muted[(ms * 48) as usize * 2].abs())
            .collect();
        let loudest = middle.iter().copied().fold(0.0, f64::max);
        assert!(
            loudest > 0.0005 && loudest < 0.01,
            "the room, not silence nor speech: {loudest}"
        );
    }

    /// A muted moment of a clip played at twice the speed is silent where it plays, half as
    /// far into the timeline.
    #[test]
    fn muted_moments_follow_speed() {
        let (dir, mut doc) = fixture(48_000, 1, vec![16384; 96_000]);
        clips_at_speed(&mut doc, &[(0, 0, 1_000_000, 2.0)]);
        let plain = mix_all(&AudioMixer::new(dir.path(), &doc).unwrap());
        let key = crate::sequence::StreamRef::new("mic", "sound0").key();
        doc.noise_mutes.insert(
            key,
            vec![crate::sequence::SourceRange {
                start_us: 1_000_000,
                end_us: 1_100_000,
            }],
        );
        let muted = mix_all(&AudioMixer::new(dir.path(), &doc).unwrap());
        let frame = |samples: &[f64], us: u64| samples[(us * 48 / 1000) as usize * 2];
        assert!(
            frame(&muted, 525_000).abs() < 1e-3,
            "{}",
            frame(&muted, 525_000)
        );
        assert!((frame(&muted, 400_000) - frame(&plain, 400_000)).abs() < 1e-3);
        assert!((frame(&muted, 650_000) - frame(&plain, 650_000)).abs() < 1e-3);
    }

    #[test]
    fn downsampling_rejects_above_nyquist_energy() {
        let values = (0..19_200)
            .map(|i| {
                (16000.0 * (std::f64::consts::TAU * 60_000.0 * i as f64 / 192_000.0).sin()) as i16
            })
            .collect();
        let (dir, doc) = fixture(192_000, 1, values);
        let mixer = AudioMixer::new(dir.path(), &doc).unwrap();
        let pcm = mixer.read_frames(0, CHUNK_FRAMES).unwrap();
        let peak = pcm[100..pcm.len() - 100]
            .iter()
            .map(|s| s.abs())
            .max()
            .unwrap();
        assert!(peak < 100, "aliased signal peak={peak}");
    }

    /// Mixes a whole edit, normalized to `AEROEDITS_LOUDNESS_TARGET` (default -14), as export
    /// does, and prints the loudness it reaches and how often the limiter works. Run on a copy
    /// of a project folder, never the original.
    #[test]
    #[ignore = "set AEROEDITS_LOUDNESS_PROBE to a copied project folder"]
    fn loudness_probe() {
        use crate::dsp::loudness::{integrated_lufs, KWeighting};
        let root = std::path::PathBuf::from(std::env::var("AEROEDITS_LOUDNESS_PROBE").unwrap());
        let target: f32 = std::env::var("AEROEDITS_LOUDNESS_TARGET")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(-14.0);
        let reader = crate::project::ProjectReader::open(&root).unwrap();
        let mut doc = reader.document().clone();
        // `AEROEDITS_LOUDNESS_RANGE=0-21`: only those seconds of the edit, as a clip plays them.
        if let Some((from, to)) = std::env::var("AEROEDITS_LOUDNESS_RANGE")
            .ok()
            .and_then(|v| {
                let (a, b) = v.split_once('-')?;
                Some((a.parse::<u64>().ok()?, b.parse::<u64>().ok()?))
            })
        {
            doc.sequence = crate::shorts::slice_sequence(
                &doc.sequence,
                &doc.assets,
                from * 1_000_000,
                to * 1_000_000,
            );
        }
        let measure = |doc: &EditDocument| {
            let mixer = AudioMixer::new(&root, doc).unwrap();
            let mut filters = [KWeighting::new(SAMPLE_RATE), KWeighting::new(SAMPLE_RATE)];
            let (mut blocks, mut sum, mut n) = (Vec::new(), 0.0, 0usize);
            let (mut limited, mut peak, mut frames) = (0usize, 0i16, 0usize);
            let mut at = 0;
            while at < mixer.total_frames {
                let pcm = mixer.read_frames(at, CHUNK_FRAMES).unwrap();
                for frame in pcm.chunks(2) {
                    for (c, &s) in frame.iter().enumerate() {
                        let y = filters[c].process(s as f32 / 32768.0);
                        sum += y * y;
                        peak = peak.max(s.saturating_abs());
                        limited += (s.unsigned_abs() as f64 / 32767.0 > 0.708) as usize;
                    }
                    n += 1;
                    frames += 1;
                    if n == 4_800 {
                        blocks.push(sum / n as f64);
                        (sum, n) = (0.0, 0);
                    }
                }
                at += CHUNK_FRAMES as u64;
            }
            (
                integrated_lufs(&blocks).unwrap_or(f64::NAN),
                20.0 * (peak as f64 / 32767.0).log10(),
                limited as f64 / (2 * frames).max(1) as f64 * 100.0,
            )
        };
        doc.audio.normalize = false;
        let (raw, raw_peak, _) = measure(&doc);
        doc.audio.normalize = true;
        doc.audio.target_lufs = target;
        let (lufs, peak, limited) = measure(&doc);
        println!(
            "PROBE {:.0}s raw {raw:.1} LUFS (peak {raw_peak:.1} dBFS) -> {lufs:.1} LUFS for {target} \
             (peak {peak:.1} dBFS, {limited:.2}% of samples in the limiter)",
            doc.duration_us() as f64 / 1e6
        );
    }

    /// Mixes a short's sound as playback does and lists its quiet stretches. Run on a copy of a
    /// project (its project.json, aeroedits.json and transcripts), never the original.
    #[test]
    #[ignore = "set AEROEDITS_SHORT_PROBE to a copied project folder"]
    fn short_sound_probe() {
        let root = std::path::PathBuf::from(std::env::var("AEROEDITS_SHORT_PROBE").unwrap());
        let reader = crate::project::ProjectReader::open(&root).unwrap();
        let base = reader.document();
        let short = base.shorts.iter().find(|s| s.take.is_some()).unwrap();
        let doc = crate::shorts::short_document(base, short, true).unwrap();
        println!(
            "PROBE short {} length {:.2}s",
            short.id,
            doc.duration_us() as f64 / 1e6
        );
        for track in &doc.sequence.tracks {
            println!(
                "PROBE track {} {:?} clips {}",
                track.id,
                track.kind,
                track.clips.len()
            );
        }
        let mixer = AudioMixer::new(reader.root(), &doc).unwrap();
        let mut frames = Vec::new();
        let mut at = 0u64;
        while at < mixer.total_frames {
            let chunk = mixer.read_frames(at, 4_800).unwrap();
            if chunk.is_empty() {
                break;
            }
            at += (chunk.len() / 2) as u64;
            frames.extend(chunk);
        }
        let window = (SAMPLE_RATE / 100) as usize;
        let mut quiet_from: Option<usize> = None;
        let level = |w: &[i16]| {
            let sum: f64 = w.iter().map(|&x| (x as f64 / 32768.0).powi(2)).sum();
            10.0 * (sum / w.len().max(1) as f64).log10()
        };
        let chunks: Vec<f64> = frames.chunks(window * 2).map(level).collect();
        let mut stretches = Vec::new();
        for (i, db) in chunks.iter().enumerate() {
            match (quiet_from, *db < -35.0) {
                (None, true) => quiet_from = Some(i),
                (Some(from), false) => {
                    if i - from >= 4 {
                        stretches.push((from, i));
                    }
                    quiet_from = None;
                }
                _ => {}
            }
        }
        for (a, b) in &stretches {
            println!(
                "PROBE quiet {:.2}-{:.2} ({} ms)",
                *a as f64 / 100.0,
                *b as f64 / 100.0,
                (b - a) * 10
            );
        }
        println!("PROBE quiet stretches over 120 ms: {}", stretches.len());
    }

    /// The median pitch of voiced 40 ms windows of interleaved stereo `samples`, in Hz.
    fn median_pitch(samples: &[i16]) -> f64 {
        let mono: Vec<f64> = samples
            .chunks_exact(2)
            .map(|s| (s[0] as f64 + s[1] as f64) / 65536.0)
            .collect();
        let (window, lo, hi) = (1920usize, 120usize, 600usize); // 80-400 Hz
        let mut pitches = Vec::new();
        for frame in mono.chunks_exact(window) {
            let energy: f64 = frame.iter().map(|x| x * x).sum();
            if energy < 1e-3 {
                continue;
            }
            let (mut best, mut lag) = (0.0, 0);
            for l in lo..hi {
                let r: f64 = (0..window - l)
                    .map(|i| frame[i] * frame[i + l])
                    .sum::<f64>()
                    / energy;
                if r > best {
                    best = r;
                    lag = l;
                }
            }
            if best > 0.5 {
                pitches.push(SAMPLE_RATE as f64 / lag as f64);
            }
        }
        pitches.sort_by(|a, b| a.partial_cmp(b).unwrap());
        pitches.get(pitches.len() / 2).copied().unwrap_or(0.0)
    }

    /// Speech played faster or slower keeps its pitch: the median pitch of a sped stretch of a
    /// real project against the same speech at normal speed. Set AEROEDITS_SPEED_PROBE to a
    /// project folder and AEROEDITS_SPEED_RANGE to `edited_from,edited_to,source_from,
    /// source_to` in seconds. Read only.
    #[test]
    #[ignore = "set AEROEDITS_SPEED_PROBE and AEROEDITS_SPEED_RANGE"]
    fn speed_pitch_probe() {
        let root = std::path::PathBuf::from(std::env::var("AEROEDITS_SPEED_PROBE").unwrap());
        let range: Vec<f64> = std::env::var("AEROEDITS_SPEED_RANGE")
            .unwrap()
            .split(',')
            .map(|v| v.trim().parse().unwrap())
            .collect();
        let reader = crate::project::ProjectReader::open(&root).unwrap();
        let sped = reader.document().clone();
        let mut plain = sped.clone();
        let asset = plain
            .assets
            .iter()
            .find(|a| a.is_recording())
            .unwrap()
            .id
            .clone();
        plain.sequence = crate::sequence::edit::starting_sequence(&plain.assets, &asset).unwrap();
        let read = |doc: &EditDocument, from: f64, to: f64| {
            let mixer = AudioMixer::new(reader.root(), doc).unwrap();
            let (mut at, end) = ((from * 48_000.0) as u64, (to * 48_000.0) as u64);
            let mut out = Vec::new();
            while at < end {
                let n = (end - at).min(CHUNK_FRAMES as u64) as usize;
                out.extend(mixer.read_frames(at, n).unwrap());
                at += n as u64;
            }
            out
        };
        let fast = median_pitch(&read(&sped, range[0], range[1]));
        let normal = median_pitch(&read(&plain, range[2], range[3]));
        println!(
            "PROBE pitch sped {fast:.1} Hz, normal {normal:.1} Hz, ratio {:.3}",
            fast / normal
        );
    }

    /// A music bed repeated from bar to bar (SND-8) under a voice mixes from start to end.
    #[test]
    fn a_bar_repeated_music_bed_under_a_voice_mixes_through() {
        const S: u64 = 1_000_000;
        let voice: Vec<i16> = (0..48_000 * 45)
            .map(|i| ((i % 97) as i16 - 48) * 100)
            .collect();
        let (dir, doc) = fixture(48_000, 1, voice);
        let song: Vec<i16> = (0..44_100 * 20 * 2)
            .map(|i| ((i % 89) as i16 - 44) * 200)
            .collect();
        std::fs::write(
            dir.path().join("assets/media/song.wav"),
            generate_pcm16_wav(44_100, 2, &song),
        )
        .unwrap();
        let mut asset = doc.assets[0].clone();
        asset.id = "song".into();
        asset.name = "song".into();
        asset.duration_us = 20 * S;
        asset.streams[0].role = Role::Music;
        asset.streams[0].audio_path = Some("assets/media/song.wav".into());
        let track = crate::music_library::Track {
            id: "song".into(),
            name: "Song".into(),
            tags: vec![],
            duration_us: 20 * S,
            start_us: 0,
            path: asset.path.clone(),
            built_in: false,
            downloaded: true,
            licence: crate::sequence::Licence {
                kind: crate::sequence::LicenceKind::Cc0,
                source: None,
            },
            lufs: Some(-20.0),
        };
        let beats = crate::dsp::beats::Beats {
            bpm: 120.0,
            beats_us: (0..40).map(|i| S / 2 + S / 2 * i).collect(),
            bars_us: (0..10).map(|i| S / 2 + 2 * S * i).collect(),
            until_us: 20 * S,
        };
        for beats in [Some(&beats), None] {
            let (placed, _) = crate::music_library::place(
                &doc,
                &track,
                asset.clone(),
                beats,
                0,
                None,
                false,
                false,
                &[],
            )
            .unwrap();
            let mixer = AudioMixer::new(dir.path(), &placed).unwrap();
            let mut at = 0;
            while at < mixer.total_frames {
                let chunk = mixer.read_frames(at, CHUNK_FRAMES).unwrap();
                assert!(!chunk.is_empty());
                at += (chunk.len() / 2) as u64;
            }
        }
    }
}
