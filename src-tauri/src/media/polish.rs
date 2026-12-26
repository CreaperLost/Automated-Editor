//! Audio polish for the shared mixer: loudness normalization, noise reduction on speech and
//! ducking of background sound under speech.
//!
//! Each audio file is analyzed once (speech activity, loudness, a noise profile) and kept
//! in a process-wide cache, because the playback mixer is rebuilt on every seek. Everything
//! derived from the analysis is a pure function of source time, so playback and export
//! produce the same samples however they chunk their reads.
use super::audio::Lane;
use crate::dsp::denoise::{fft_size_for, Denoiser, NoiseProfile, ProfileBuilder};
use crate::dsp::loudness::{integrated_lufs, KWeighting};
use crate::dsp::takes::{BandMeter, SpeechProfile, TakeFilter, TakeMatch};
use crate::project::{
    pcm::{PcmReader, READ_FRAME_CHUNK},
    reader::{safe_path, SegmentSummary},
};
use parking_lot::Mutex;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use std::time::SystemTime;

/// Speech activity resolution.
pub const VOICE_BLOCK_US: u64 = 10_000;
/// BS.1770 sub-block length; four make one 400 ms gating block.
pub const LOUDNESS_BLOCK_US: u64 = 100_000;
/// Blocks quieter than this are digital silence (muted mic, padding), not room noise.
const SILENCE_DB: f32 = -100.0;
/// Speech must sit this far above the noise floor.
const VOICE_ABOVE_FLOOR_DB: f32 = 10.0;
const VOICE_MIN_DB: f32 = -60.0;
/// Windows this close to the noise floor are treated as noise only.
const NOISE_WINDOW_ABOVE_FLOOR_DB: f32 = 6.0;
const MIN_NOISE_WINDOWS: usize = 8;
const MAX_NOISE_WINDOWS: usize = 400;
/// Ducking starts this early so the first syllable is not masked.
const DUCK_LOOKAHEAD_BLOCKS: usize = 5;
/// Ducking holds through short pauses between words.
const DUCK_HOLD_BLOCKS: usize = 30;
const DUCK_ATTACK_BLOCKS: f32 = 8.0;
const DUCK_RELEASE_BLOCKS: f32 = 40.0;
/// Normalization never boosts or cuts by more than this.
const MAX_NORMALIZE_DB: f64 = 20.0;
/// After normalization, peaks above -3 dBFS are softly limited, and never pass -1 dBFS: a
/// ceiling at full scale let AAC overshoot it by up to 3 dB on export, which clips on playback.
const LIMIT_KNEE: f64 = 0.708;
const LIMIT_CEILING: f64 = 0.891;
/// Normalization boosts no further than this share of the edit's loud blocks can take
/// without reaching the limiter: the rest are rare transients (a clap, a plosive). Boosting
/// a quiet recording to the target regardless clipped every syllable into the limiter, so
/// the edit sounded squashed and much louder than its LUFS.
const PEAK_PERCENTILE: f64 = 0.995;
/// In a short clip that share is less than one block: up to this many loud blocks are let go
/// (a second), but never more than this share of them.
const PEAK_SPARE_BLOCKS: f64 = 10.0;
const PEAK_SPARE_SHARE: f64 = 0.05;
/// Times the gain is corrected for what the levellers took: each leaves a fraction of a dB.
const LEVEL_ROUNDS: usize = 6;
/// The leveller turns a loud 100 ms block down only as far as its peak needs to stay under
/// the limiter, so normalization can boost quiet speech to the target instead of stopping at
/// the first loud syllable (real edits fell 4-5 dB short of -14 LUFS). Normalization still
/// stops where the edit's loud blocks (`PEAK_PERCENTILE`) would need more than this.
const LEVEL_MAX_DB: f64 = 6.0;
/// How fast the leveller turns down ahead of a loud block and back up after one, per block.
const LEVEL_ATTACK_DB: f64 = 6.0;
const LEVEL_RELEASE_DB: f64 = 1.5;
/// With the voice on top: a 100 ms block this close to the voice's level is it talking (a room or
/// a breath is further down), and it counts as talking for these blocks more, so the game doesn't
/// bob up between sentences.
const TALKING_UNDER_VOICE_DB: f64 = 20.0;
const TALKING_HOLD_BLOCKS: usize = 6;
/// A sound's level there is its mean over this many blocks either side, so it is ridden and not
/// squeezed; one block alone may pass that by this much.
const RIDE_BLOCKS: usize = 7;
const RIDE_BLOCK_OVER_DB: f64 = 3.0;
/// Analyses kept for reuse, in bytes: an hour of sound analyses to well under a megabyte, so
/// this holds every segment of many long recordings. The least recently used go first.
const CACHE_BYTES: usize = 128 << 20;

/// What one audio file sounds like, at its own sample rate.
#[derive(Debug)]
pub struct SegmentAnalysis {
    pub sample_rate: u32,
    /// One flag per 10 ms from the start of the file: speech-level audio.
    pub voice: Vec<bool>,
    /// K-weighted mean square per 100 ms, summed over the two output channels.
    pub loudness: Vec<f64>,
    /// Largest sample magnitude per 100 ms on either output channel.
    pub peaks: Vec<f32>,
    /// Absent when the file has too little quiet audio to measure.
    pub noise: Option<NoiseProfile>,
    /// How its speech sounds (level and tone), for matching takes; absent with too little
    /// speech.
    pub speech: Option<SpeechProfile>,
}

type CacheKey = (PathBuf, u64, Option<SystemTime>);

/// Analyses with when each was last used.
#[derive(Default)]
struct AnalysisCache {
    entries: HashMap<CacheKey, (Arc<SegmentAnalysis>, u64)>,
    tick: u64,
    bytes: usize,
}

impl SegmentAnalysis {
    fn bytes(&self) -> usize {
        std::mem::size_of::<Self>()
            + self.voice.capacity()
            + self.loudness.capacity() * std::mem::size_of::<f64>()
            + self.peaks.capacity() * std::mem::size_of::<f32>()
            + self
                .noise
                .as_ref()
                .map_or(0, |n| n.power.capacity() * std::mem::size_of::<f32>())
    }
}

fn cache() -> &'static Mutex<AnalysisCache> {
    static CACHE: OnceLock<Mutex<AnalysisCache>> = OnceLock::new();
    CACHE.get_or_init(Default::default)
}

/// Cached analysis of the file at `path`; recomputed when its size or mtime changes.
pub fn analyze_cached(path: &Path) -> Result<Arc<SegmentAnalysis>, String> {
    let metadata = std::fs::metadata(path).map_err(|e| e.to_string())?;
    let key = (path.to_path_buf(), metadata.len(), metadata.modified().ok());
    {
        let mut cache = cache().lock();
        cache.tick += 1;
        let tick = cache.tick;
        if let Some((hit, used)) = cache.entries.get_mut(&key) {
            *used = tick;
            return Ok(Arc::clone(hit));
        }
    }
    let analysis = Arc::new(analyze(path)?);
    let mut cache = cache().lock();
    cache.tick += 1;
    let tick = cache.tick;
    cache.bytes += analysis.bytes();
    if let Some((old, _)) = cache.entries.insert(key, (Arc::clone(&analysis), tick)) {
        cache.bytes -= old.bytes();
    }
    // Over budget: the least recently used go, never the whole cache at once.
    while cache.bytes > CACHE_BYTES && cache.entries.len() > 1 {
        let Some(oldest) = cache
            .entries
            .iter()
            .min_by_key(|(_, (_, used))| *used)
            .map(|(k, _)| k.clone())
        else {
            break;
        };
        if let Some((gone, _)) = cache.entries.remove(&oldest) {
            cache.bytes -= gone.bytes();
        }
    }
    Ok(analysis)
}

fn to_db(rms: f32) -> f32 {
    20.0 * rms.max(1e-10).log10()
}

/// Folds interleaved `frame` to the mixer's stereo output (mono plays on both sides).
/// Called per sample frame, so it allocates nothing.
fn fold_stereo(frame: &[f32]) -> [f32; 2] {
    match frame {
        [mono] => [*mono, *mono],
        [left, right] => [*left, *right],
        _ => {
            // More channels: even ones average to the left, odd ones to the right.
            let mut sums = [0.0f32; 2];
            let mut counts = [0usize; 2];
            for (i, value) in frame.iter().enumerate() {
                sums[i % 2] += value;
                counts[i % 2] += 1;
            }
            [
                sums[0] / counts[0].max(1) as f32,
                sums[1] / counts[1].max(1) as f32,
            ]
        }
    }
}

fn analyze(path: &Path) -> Result<SegmentAnalysis, String> {
    let mut reader = PcmReader::open(path)?;
    let info = reader.info().clone();
    let channels = info.channels as usize;
    let rate = info.sample_rate;
    let voice_frames = (rate as u64 * VOICE_BLOCK_US / 1_000_000).max(1) as usize;
    let loudness_frames = (rate as u64 * LOUDNESS_BLOCK_US / 1_000_000).max(1) as usize;
    let mut filters = [KWeighting::new(rate), KWeighting::new(rate)];
    let mut block_db = Vec::new();
    let mut loudness = Vec::new();
    let (mut peaks, mut peak) = (Vec::new(), 0f32);
    // Per channel, the louder one counting: a channel in opposite phase cancels in a mix.
    let (mut voice_sum, mut voice_n) = ([0f64; 2], 0usize);
    let (mut loud_sum, mut loud_n) = (0f64, 0usize);
    let mut buf = vec![0f32; READ_FRAME_CHUNK * channels];
    loop {
        let got = reader.read_frames(&mut buf, READ_FRAME_CHUNK)?;
        if got == 0 {
            break;
        }
        for frame in buf[..got * channels].chunks_exact(channels) {
            let stereo = fold_stereo(frame);
            voice_sum[0] += (stereo[0] * stereo[0]) as f64;
            voice_sum[1] += (stereo[1] * stereo[1]) as f64;
            voice_n += 1;
            if voice_n == voice_frames {
                let energy = voice_sum[0].max(voice_sum[1]);
                block_db.push(to_db((energy / voice_n as f64).sqrt() as f32));
                (voice_sum, voice_n) = ([0.0; 2], 0);
            }
            peak = peak.max(stereo[0].abs()).max(stereo[1].abs());
            let l = filters[0].process(stereo[0]);
            let r = filters[1].process(stereo[1]);
            loud_sum += l * l + r * r;
            loud_n += 1;
            if loud_n == loudness_frames {
                loudness.push(loud_sum / loud_n as f64);
                peaks.push(peak);
                (loud_sum, loud_n, peak) = (0.0, 0, 0.0);
            }
        }
    }
    if voice_n > 0 {
        let energy = voice_sum[0].max(voice_sum[1]);
        block_db.push(to_db((energy / voice_n as f64).sqrt() as f32));
    }
    if loud_n > 0 {
        loudness.push(loud_sum / loud_n as f64);
        peaks.push(peak);
    }

    let mut audible: Vec<f32> = block_db
        .iter()
        .copied()
        .filter(|&db| db > SILENCE_DB)
        .collect();
    audible.sort_by(f32::total_cmp);
    let floor_db = audible.get(audible.len() / 10).copied();
    let voice = match floor_db {
        Some(floor) => {
            let threshold = (floor + VOICE_ABOVE_FLOOR_DB).max(VOICE_MIN_DB);
            block_db.iter().map(|&db| db > threshold).collect()
        }
        None => vec![false; block_db.len()],
    };
    let noise = match floor_db {
        Some(floor) => noise_profile(
            &mut reader,
            &block_db,
            voice_frames,
            floor + NOISE_WINDOW_ABOVE_FLOOR_DB,
        )?,
        None => None,
    };
    let speech = speech_profile(&mut reader, &voice, &loudness, voice_frames)?;
    Ok(SegmentAnalysis {
        sample_rate: rate,
        voice,
        loudness,
        peaks,
        noise,
        speech,
    })
}

/// A take's speech: the loudness of its 100 ms blocks that are mostly speech, and the shape
/// of its spectrum over windows that lie entirely in speech.
fn speech_profile(
    reader: &mut PcmReader,
    voice: &[bool],
    loudness: &[f64],
    voice_frames: usize,
) -> Result<Option<SpeechProfile>, String> {
    let per_block = (LOUDNESS_BLOCK_US / VOICE_BLOCK_US) as usize;
    let spoken: Vec<f64> = loudness
        .iter()
        .enumerate()
        .filter(|(i, _)| {
            let flags = voice.iter().skip(i * per_block).take(per_block);
            flags.filter(|v| **v).count() * 2 > per_block
        })
        .map(|(_, e)| *e)
        .collect();
    // Under three seconds of speech says too little about a take.
    if spoken.len() < 30 {
        return Ok(None);
    }
    let Some(lufs) = integrated_lufs(&spoken) else {
        return Ok(None);
    };
    let info = reader.info().clone();
    let channels = info.channels as usize;
    let mut meter = BandMeter::new(info.sample_rate);
    let n = meter.size();
    let blocks_per_window = n.div_ceil(voice_frames);
    let mut starts = Vec::new();
    let mut run = 0;
    for (i, &v) in voice.iter().enumerate() {
        run = if v { run + 1 } else { 0 };
        if run == blocks_per_window {
            starts.push((i + 1 - blocks_per_window) as u64 * voice_frames as u64);
            run = 0;
        }
    }
    let step = starts.len().div_ceil(BandMeter::max_windows()).max(1);
    let mut buf = vec![0f32; n * channels];
    let mut mono = vec![0f32; n];
    for &start in starts.iter().step_by(step) {
        reader.seek_to_frame(start)?;
        if reader.read_frames(&mut buf, n)? < n {
            continue;
        }
        for (m, frame) in mono.iter_mut().zip(buf.chunks_exact(channels)) {
            let stereo = fold_stereo(frame);
            *m = (stereo[0] + stereo[1]) * 0.5;
        }
        meter.add(&mono);
    }
    Ok(meter.finish().map(|bands| SpeechProfile { lufs, bands }))
}

/// Averages the spectrum of FFT windows that lie entirely in near-floor 10 ms blocks.
fn noise_profile(
    reader: &mut PcmReader,
    block_db: &[f32],
    voice_frames: usize,
    max_db: f32,
) -> Result<Option<NoiseProfile>, String> {
    let info = reader.info().clone();
    let channels = info.channels as usize;
    let n = fft_size_for(info.sample_rate);
    let blocks_per_window = n.div_ceil(voice_frames);
    let quiet = |db: f32| db > SILENCE_DB && db <= max_db;
    let mut starts = Vec::new();
    let mut run = 0;
    for (i, &db) in block_db.iter().enumerate() {
        run = if quiet(db) { run + 1 } else { 0 };
        if run == blocks_per_window {
            starts.push((i + 1 - blocks_per_window) as u64 * voice_frames as u64);
            run = 0;
        }
    }
    if starts.len() < MIN_NOISE_WINDOWS {
        return Ok(None);
    }
    let step = starts.len().div_ceil(MAX_NOISE_WINDOWS);
    let mut builder = ProfileBuilder::new(n);
    let mut buf = vec![0f32; n * channels];
    let mut mono = vec![0f32; n];
    for &start in starts.iter().step_by(step) {
        reader.seek_to_frame(start)?;
        if reader.read_frames(&mut buf, n)? < n {
            continue;
        }
        for (m, frame) in mono.iter_mut().zip(buf.chunks_exact(channels)) {
            let stereo = fold_stereo(frame);
            *m = (stereo[0] + stereo[1]) * 0.5;
        }
        builder.add(&mono);
    }
    Ok(builder.finish())
}

/// Analyzes, side by side, the files the enabled effects will read: loudness reads every
/// lane, noise reduction the lanes that have it, ducking the speech lanes. One after another,
/// switching an effect on for a long recording held playback up for over a second. Retain
/// the results for the whole plan build: repeated clips need no more filesystem lookups,
/// and cache eviction while another file is analyzed cannot discard this plan's work.
fn prepare_analyses<'a>(
    root: &Path,
    settings: &crate::project::AudioSettings,
    lanes: &'a [Lane],
    clean: &super::declick::CleanFiles,
) -> HashMap<&'a str, Arc<SegmentAnalysis>> {
    let ducking = lanes
        .iter()
        .any(|lane| !lane.speech && settings.lane_duck_db(&lane.id, true).is_some());
    let mut seen = HashSet::new();
    let mut paths = Vec::new();
    for lane in lanes {
        let wanted = settings.normalize
            || settings.voice_on_top_db.is_some()
            || settings.lane_denoise_db(&lane.id, lane.speech).is_some()
            || (ducking && lane.speech)
            || (settings.music_under_speech_db.is_some() && (lane.speech || lane.music))
            || (settings.match_takes && lane.speech);
        if !wanted {
            continue;
        }
        for clip in &lane.clips {
            for segment in clip.segments.iter().filter(|s| {
                s.available && s.start_us < clip.in_us + clip.len && clip.in_us < s.end_us
            }) {
                // Deduplicate before safe_path: resolving a recording mount can touch the
                // filesystem, and thousands of cut clips commonly share the same file.
                let relative = segment.relative_path.as_str();
                if seen.insert(relative) {
                    paths.push(relative);
                }
            }
        }
    }
    // A cleaned copy is what plays, so it is what is measured.
    let analyze = |relative: &'a str| {
        clean
            .iter()
            .find(|((_, path), _)| path == relative)
            .map(|(_, file)| Ok(file.path().to_path_buf()))
            .unwrap_or_else(|| safe_path(root, relative))
            .and_then(|path| analyze_cached(&path))
            .ok()
            .map(|analysis| (relative, analysis))
    };
    if paths.len() < 2 {
        return paths.into_iter().filter_map(analyze).collect();
    }
    let workers = std::thread::available_parallelism()
        .map_or(4, |n| n.get())
        .min(paths.len())
        .min(8);
    let next = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|scope| {
        let jobs: Vec<_> = (0..workers)
            .map(|_| {
                scope.spawn(|| {
                    let mut found = Vec::new();
                    loop {
                        let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        let Some(&path) = paths.get(i) else { break };
                        if let Some(entry) = analyze(path) {
                            found.push(entry);
                        }
                    }
                    found
                })
            })
            .collect();
        jobs.into_iter()
            .flat_map(|job| job.join().unwrap())
            .collect()
    })
}

/// The speech takes the edit plays (every file on a speech lane with enough speech), matched
/// to each other: how long each plays sets its weight in the level and tone they meet at.
fn matched_takes(
    lanes: &[Lane],
    analyze: &dyn Fn(&SegmentSummary) -> Option<Arc<SegmentAnalysis>>,
) -> HashMap<(String, String), (Arc<TakeFilter>, f64)> {
    // Each file once, with how long the edit plays it and the lanes it plays on.
    let mut files: Vec<(String, Arc<SegmentAnalysis>, f64, Vec<String>)> = Vec::new();
    for lane in lanes.iter().filter(|l| l.speech) {
        for clip in &lane.clips {
            for segment in clip.segments.iter().filter(|s| s.available) {
                let (a, b) = (
                    clip.in_us.max(segment.start_us),
                    (clip.in_us + clip.len).min(segment.end_us),
                );
                if b <= a {
                    continue;
                }
                let used = (b - a) as f64 / 1e6;
                match files
                    .iter_mut()
                    .find(|(path, ..)| *path == segment.relative_path)
                {
                    Some((_, _, total, on)) => {
                        *total += used;
                        if !on.contains(&lane.id) {
                            on.push(lane.id.clone());
                        }
                    }
                    None => {
                        if let Some(analysis) = analyze(segment).filter(|a| a.speech.is_some()) {
                            files.push((
                                segment.relative_path.clone(),
                                analysis,
                                used,
                                vec![lane.id.clone()],
                            ));
                        }
                    }
                }
            }
        }
    }
    let profiles: Vec<(SpeechProfile, f64)> = files
        .iter()
        .map(|(_, analysis, used, _)| (analysis.speech.clone().expect("kept with speech"), *used))
        .collect();
    let matches: Vec<TakeMatch> = crate::dsp::takes::match_takes(&profiles);
    let mut out = HashMap::new();
    for ((path, analysis, _, on), take) in files.iter().zip(matches) {
        if take.is_noop() {
            continue;
        }
        let filter = Arc::new(TakeFilter::new(&take, analysis.sample_rate));
        let gain = 10f64.powf(take.gain_db as f64 / 20.0);
        for lane in on {
            out.insert((lane.clone(), path.clone()), (Arc::clone(&filter), gain));
        }
    }
    out
}

/// The integrated loudness of what `lanes` play (their 100 ms blocks pooled, gated as
/// loudness is), with their track and clip gain; none when nothing of them was analyzed.
fn lanes_loudness(
    lanes: &[&Lane],
    analyze: &dyn Fn(&SegmentSummary) -> Option<Arc<SegmentAnalysis>>,
) -> Option<f64> {
    let mut blocks = Vec::new();
    for lane in lanes {
        for clip in &lane.clips {
            let gain = lane.gain * clip.mix.gain();
            for segment in clip.segments.iter().filter(|s| s.available) {
                let (a, b) = (
                    clip.in_us.max(segment.start_us),
                    (clip.in_us + clip.len).min(segment.end_us),
                );
                if b <= a {
                    continue;
                }
                let Some(analysis) = analyze(segment) else {
                    continue;
                };
                let first = ((a - segment.start_us) / LOUDNESS_BLOCK_US) as usize;
                let last = ((b - segment.start_us) / LOUDNESS_BLOCK_US) as usize;
                blocks.extend(
                    analysis
                        .loudness
                        .iter()
                        .take(last)
                        .skip(first)
                        .map(|e| e * gain * gain),
                );
            }
        }
    }
    integrated_lufs(&blocks)
}

/// Polish derived for one edit: everything the mixer needs per sample.
pub struct PolishPlan {
    /// Linear output gain from loudness normalization (1.0 when it is off).
    gain: f64,
    limit: bool,
    /// The leveller's gain at each 100 ms block edge of the timeline, linear in between
    /// (empty when nothing needs turning down).
    level: Vec<f64>,
    /// The same for every lane that isn't speech: a loud effect is turned down by itself, so it
    /// neither holds the voice's level back nor ducks it (SND-18).
    under: Vec<f64>,
    speech_lanes: HashSet<String>,
    /// Noise reduction by lane and file (relative path): each audio track has its own
    /// setting, even where two play the same sound.
    denoisers: HashMap<(String, String), Arc<Denoiser>>,
    /// Gain per 10 ms of timeline time for each ducked lane, under speech on any speech lane.
    lane_ducks: HashMap<String, Arc<Vec<f32>>>,
    /// Gain per music lane that puts it the project's level under the speech.
    lane_gains: HashMap<String, f64>,
    /// Gain at 100 ms block edges that keeps a lane under the voice (`voice_on_top_db`).
    tops: HashMap<String, Vec<f64>>,
    /// Takes of speech matched to the rest (AUTO-2), by lane and file, with their gain.
    takes: HashMap<(String, String), (Arc<TakeFilter>, f64)>,
}

/// How far a music lane is turned up or down to reach its level under speech, at most.
const MUSIC_LEVEL_MAX_DB: f64 = 30.0;

impl PolishPlan {
    /// `None` when every effect is off. Files that cannot be analyzed are left unpolished.
    pub fn build(
        root: &Path,
        settings: &crate::project::AudioSettings,
        lanes: &[Lane],
        duration_us: u64,
    ) -> Option<Self> {
        Self::build_with(root, settings, lanes, duration_us, &Default::default())
    }

    /// [`Self::build`], measuring the `clean` copies where lanes play them.
    pub fn build_with(
        root: &Path,
        settings: &crate::project::AudioSettings,
        lanes: &[Lane],
        duration_us: u64,
        clean: &super::declick::CleanFiles,
    ) -> Option<Self> {
        if !settings.any_enabled() {
            return None;
        }
        let analyses = prepare_analyses(root, settings, lanes, clean);
        let analyze =
            |segment: &SegmentSummary| analyses.get(segment.relative_path.as_str()).cloned();
        // Noise reduction where a lane has it on (speech by default when switched on).
        let mut denoisers = HashMap::new();
        for lane in lanes {
            let Some(db) = settings.lane_denoise_db(&lane.id, lane.speech) else {
                continue;
            };
            // A noise model already cleaned the lane's copy.
            if settings.noise_model.is_model() {
                continue;
            }
            // Only the segments a clip plays: a short clip of a long recording does not
            // need the rest of it analyzed.
            for segment in lane.clips.iter().flat_map(|c| {
                c.segments.iter().filter(move |s| {
                    s.available && s.start_us < c.in_us + c.len && c.in_us < s.end_us
                })
            }) {
                let key = (lane.id.clone(), segment.relative_path.clone());
                if denoisers.contains_key(&key) {
                    continue;
                }
                if let Some(profile) = analyze(segment).and_then(|a| a.noise.clone()) {
                    denoisers.insert(key, Arc::new(Denoiser::new(&profile, db)));
                }
            }
        }
        let lane_ducks = lane_ducks(settings, lanes, duration_us, &analyze);
        let takes = if settings.match_takes {
            matched_takes(lanes, &analyze)
        } else {
            HashMap::new()
        };
        let mut plan = Self {
            gain: 1.0,
            limit: settings.normalize,
            level: Vec::new(),
            under: Vec::new(),
            speech_lanes: lanes
                .iter()
                .filter(|l| l.speech)
                .map(|l| l.id.clone())
                .collect(),
            denoisers,
            lane_ducks,
            lane_gains: HashMap::new(),
            tops: HashMap::new(),
            takes,
        };
        if let Some(under) = settings.voice_on_top_db {
            plan.voice_on_top(settings, under as f64, lanes, duration_us, &analyze);
        } else if let Some(under) = settings.music_under_speech_db {
            let speech: Vec<&Lane> = lanes.iter().filter(|l| l.speech).collect();
            if let Some(speech_lufs) = lanes_loudness(&speech, &analyze) {
                for lane in lanes.iter().filter(|l| l.music) {
                    if let Some(music_lufs) = lanes_loudness(&[lane], &analyze) {
                        let db = (speech_lufs - under as f64 - music_lufs)
                            .clamp(-MUSIC_LEVEL_MAX_DB, MUSIC_LEVEL_MAX_DB);
                        plan.lane_gains
                            .insert(lane.id.clone(), 10f64.powf(db / 20.0));
                    }
                }
            }
        }
        if settings.normalize {
            if let Some(edit) = plan.edit_loudness(lanes, duration_us, &analyze) {
                let most = match edit.peak > 0.0 {
                    true => 20.0 * (LIMIT_CEILING / edit.peak).log10() + LEVEL_MAX_DB,
                    false => MAX_NORMALIZE_DB,
                };
                let limited = |db: f64| db.clamp(-MAX_NORMALIZE_DB, MAX_NORMALIZE_DB).min(most);
                let target = settings.target_lufs as f64;
                let mut db = limited(target - edit.lufs);
                // The levellers take loudness off the loud blocks: measured on the same
                // blocks, that is made up, within the same limits.
                for _ in 0..LEVEL_ROUNDS {
                    let Some(levelled) = edit.levelled(db).2 else {
                        break;
                    };
                    let next = limited(target - levelled);
                    if (next - db).abs() < 0.05 {
                        break;
                    }
                    db = next;
                }
                plan.gain = 10f64.powf(db / 20.0);
                (plan.under, plan.level, _) = edit.levelled(db);
            }
        }
        Some(plan)
    }

    /// Sets every lane's gain against the measured voice ([`AudioSettings::voice_on_top_db`]).
    /// Only music is ever turned up; the rest is turned down where it would pass its place.
    ///
    /// [`AudioSettings::voice_on_top_db`]: crate::project::AudioSettings::voice_on_top_db
    fn voice_on_top(
        &mut self,
        settings: &crate::project::AudioSettings,
        under_db: f64,
        lanes: &[Lane],
        duration_us: u64,
        analyze: &dyn Fn(&SegmentSummary) -> Option<Arc<SegmentAnalysis>>,
    ) {
        let blocks = duration_us.div_ceil(LOUDNESS_BLOCK_US) as usize;
        let mut voice = vec![0f64; blocks];
        for lane in lanes.iter().filter(|l| l.speech) {
            self.lane_blocks(lane, analyze, |block, energy, _, muted| {
                if let Some(slot) = voice.get_mut(block).filter(|_| !muted) {
                    *slot += energy;
                }
            });
        }
        let Some(voice_lufs) = integrated_lufs(&voice) else {
            return;
        };
        let lufs = |energy: f64| 10.0 * energy.max(1e-12).log10() - 0.691;
        let mut talking = vec![false; blocks];
        for (i, &energy) in voice.iter().enumerate() {
            if lufs(energy) > voice_lufs - TALKING_UNDER_VOICE_DB {
                talking[i..(i + 1 + TALKING_HOLD_BLOCKS).min(blocks)].fill(true);
            }
        }
        for lane in lanes.iter().filter(|l| !l.speech && !l.clips.is_empty()) {
            let needed: Vec<f64> = if lane.music {
                let Some(music_lufs) = lanes_loudness(&[lane], analyze) else {
                    continue;
                };
                // One level throughout: music that comes up in the rests is heard as too loud
                // (George, 26 Dec).
                let under = settings.music_under_speech_db.map_or(under_db, f64::from);
                let db = (voice_lufs - under - music_lufs)
                    .clamp(-MUSIC_LEVEL_MAX_DB, MUSIC_LEVEL_MAX_DB);
                self.lane_gains
                    .insert(lane.id.clone(), 10f64.powf(db / 20.0));
                continue;
            } else {
                let mut energies = vec![0f64; blocks];
                self.lane_blocks(lane, analyze, |block, energy, _, _| {
                    if let Some(slot) = energies.get_mut(block) {
                        *slot += energy;
                    }
                });
                // A drop of its own (the track's setting) is the user's: it is only capped.
                let own = settings
                    .tracks
                    .get(&lane.id)
                    .is_some_and(|mix| mix.duck_db.is_some());
                let under = if lane.effects || own { 0.0 } else { under_db };
                let mut sums = vec![0f64; blocks + 1];
                for (i, &energy) in energies.iter().enumerate() {
                    sums[i + 1] = sums[i] + energy;
                }
                (0..blocks)
                    .map(|i| {
                        // A hit is over before a mean would hear it.
                        let level = if lane.effects {
                            lufs(energies[i])
                        } else {
                            let (a, b) = (
                                i.saturating_sub(RIDE_BLOCKS),
                                (i + RIDE_BLOCKS + 1).min(blocks),
                            );
                            let mean = lufs((sums[b] - sums[a]) / (b - a) as f64);
                            mean.max(lufs(energies[i]) - RIDE_BLOCK_OVER_DB)
                        };
                        let place = voice_lufs - if talking[i] { under } else { 0.0 };
                        (place - level).min(0.0)
                    })
                    .collect()
            };
            self.tops.insert(lane.id.clone(), envelope(needed));
        }
    }

    /// Every 100 ms timeline block `lane` plays in: its energy and peak at the lane's gains, and
    /// whether its sound is muted there.
    fn lane_blocks(
        &self,
        lane: &Lane,
        analyze: &dyn Fn(&SegmentSummary) -> Option<Arc<SegmentAnalysis>>,
        mut each: impl FnMut(usize, f64, f64, bool),
    ) {
        for clip in &lane.clips {
            for segment in clip.segments.iter().filter(|s| s.available) {
                let (a, b) = (
                    clip.in_us.max(segment.start_us),
                    (clip.in_us + clip.len).min(segment.end_us),
                );
                if b <= a {
                    continue;
                }
                let Some(analysis) = analyze(segment) else {
                    continue;
                };
                // Each timeline block takes the file's block under its middle.
                let first = clip.edited_at(a) / LOUDNESS_BLOCK_US;
                let last = clip.edited_at(b).div_ceil(LOUDNESS_BLOCK_US);
                for block in first..last {
                    let center = block * LOUDNESS_BLOCK_US + LOUDNESS_BLOCK_US / 2;
                    let Some(source) = clip.source_at(center) else {
                        continue;
                    };
                    if source < a || source >= b {
                        continue;
                    }
                    let index = ((source - segment.start_us) / LOUDNESS_BLOCK_US) as usize;
                    let Some(&e) = analysis.loudness.get(index) else {
                        continue;
                    };
                    let gain = lane.gain
                        * self.lane_gain(&lane.id)
                        * self.take_gain(&lane.id, &segment.relative_path)
                        * clip.mix.gain()
                        * self.lane_duck_gain(&lane.id, center as f64);
                    let peak = analysis.peaks.get(index).copied().unwrap_or(0.0) as f64;
                    let muted = clip.mutes.iter().any(|&(x, y)| x <= source && source < y);
                    each(block as usize, e * gain * gain, peak * gain, muted);
                }
            }
        }
    }

    /// How loud the edit is before normalization: every lane's clips, 100 ms blocks on the
    /// timeline, with ducking applied.
    fn edit_loudness(
        &self,
        lanes: &[Lane],
        duration_us: u64,
        analyze: &dyn Fn(&SegmentSummary) -> Option<Arc<SegmentAnalysis>>,
    ) -> Option<EditLoudness> {
        let blocks = duration_us.div_ceil(LOUDNESS_BLOCK_US) as usize;
        // Speech, then everything else. Lanes add: their peaks sum at worst.
        let mut energies = [vec![0f64; blocks], vec![0f64; blocks]];
        let mut all_peaks = [vec![0f64; blocks], vec![0f64; blocks]];
        for lane in lanes {
            let (energy, peaks) = (
                &mut energies[!lane.speech as usize],
                &mut all_peaks[!lane.speech as usize],
            );
            self.lane_blocks(lane, analyze, |block, e, p, _| {
                if let (Some(energy), Some(peak)) = (energy.get_mut(block), peaks.get_mut(block)) {
                    *energy += e;
                    *peak += p;
                }
            });
        }
        let total: Vec<f64> = energies[0]
            .iter()
            .zip(&energies[1])
            .map(|(a, b)| a + b)
            .collect();
        let lufs = integrated_lufs(&total)?;
        // What must not be squashed is the voice; an edit without one goes by all it plays.
        let voiced = integrated_lufs(&energies[0]).is_some();
        if !voiced {
            let [speech, other] = &mut all_peaks;
            speech
                .iter_mut()
                .zip(other)
                .for_each(|(a, b)| *a += std::mem::take(b));
            let [speech, other] = &mut energies;
            speech
                .iter_mut()
                .zip(other)
                .for_each(|(a, b)| *a += std::mem::take(b));
        }
        // Only blocks that count towards loudness: silence between takes says nothing.
        let gate = 10f64.powf((lufs - 20.0 + 0.691) / 10.0);
        let mut loud: Vec<f64> = energies[0]
            .iter()
            .zip(&all_peaks[0])
            .filter(|(&e, _)| e > gate)
            .map(|(_, &p)| p)
            .collect();
        loud.sort_by(f64::total_cmp);
        let count = loud.len() as f64;
        let spare =
            (count * (1.0 - PEAK_PERCENTILE)).max(PEAK_SPARE_BLOCKS.min(count * PEAK_SPARE_SHARE));
        let index = ((count - spare).max(0.0) as usize).min(loud.len().saturating_sub(1));
        Some(EditLoudness {
            lufs,
            peak: loud.get(index).copied().unwrap_or(0.0),
            energies,
            peaks: all_peaks,
        })
    }

    /// How the take in file `relative_path` is matched on lane `lane`, if it is.
    pub fn take(&self, lane: &str, relative_path: &str) -> Option<&TakeFilter> {
        self.takes
            .get(&(lane.to_string(), relative_path.to_string()))
            .map(|(filter, _)| filter.as_ref())
    }

    /// A matched take's gain (1 when it isn't matched).
    fn take_gain(&self, lane: &str, relative_path: &str) -> f64 {
        self.takes
            .get(&(lane.to_string(), relative_path.to_string()))
            .map_or(1.0, |(_, gain)| *gain)
    }

    /// The gain that keeps music lane `lane` at its level under speech (1 for other lanes).
    pub fn lane_gain(&self, lane: &str) -> f64 {
        self.lane_gains.get(lane).copied().unwrap_or(1.0)
    }

    /// Whether lane `lane` is lowered under speech.
    pub fn ducks(&self, lane: &str) -> bool {
        self.lane_ducks.contains_key(lane)
            || self.is_under(lane)
            || self.tops.get(lane).is_some_and(|edges| !edges.is_empty())
    }

    /// Whether the background's leveller works on lane `lane`.
    fn is_under(&self, lane: &str) -> bool {
        !self.under.is_empty() && !self.speech_lanes.contains(lane)
    }

    /// The gain of lane `lane` at timeline time `edited_us`: lowered under speech, and where it
    /// alone would reach the limiter (1 when it is neither).
    pub fn lane_duck_gain(&self, lane: &str, edited_us: f64) -> f64 {
        let under = match self.is_under(lane) {
            true => envelope_at(&self.under, edited_us),
            false => 1.0,
        };
        let top = self
            .tops
            .get(lane)
            .map_or(1.0, |edges| envelope_at(edges, edited_us));
        under * top * self.speech_duck_gain(lane, edited_us)
    }

    fn speech_duck_gain(&self, lane: &str, edited_us: f64) -> f64 {
        let Some(envelope) = self.lane_ducks.get(lane) else {
            return 1.0;
        };
        let pos = (edited_us / VOICE_BLOCK_US as f64 - 0.5).max(0.0);
        let i = pos.floor() as usize;
        let t = pos - i as f64;
        let a = envelope.get(i).copied().unwrap_or(1.0) as f64;
        let b = envelope.get(i + 1).copied().unwrap_or(1.0) as f64;
        a + (b - a) * t
    }

    /// The noise reduction for `relative_path` played on lane `lane`, if that lane has it on.
    pub fn denoiser(&self, lane: &str, relative_path: &str) -> Option<&Denoiser> {
        self.denoisers
            .get(&(lane.to_string(), relative_path.to_string()))
            .map(|d| d.as_ref())
    }

    /// The leveller's gain at timeline time `edited_us` (1 where nothing is turned down).
    fn level_gain(&self, edited_us: f64) -> f64 {
        envelope_at(&self.level, edited_us)
    }

    /// Applies normalization gain and the leveller at timeline time `edited_us` and, when
    /// normalizing, a soft limiter from -3 dBFS that never passes -1 dBFS.
    pub fn finish(&self, sample: f64, edited_us: f64) -> f64 {
        let x = sample * self.gain * self.level_gain(edited_us);
        if !self.limit || x.abs() <= LIMIT_KNEE {
            return x;
        }
        let headroom = LIMIT_CEILING - LIMIT_KNEE;
        x.signum() * (LIMIT_KNEE + headroom * ((x.abs() - LIMIT_KNEE) / headroom).tanh())
    }
}

/// Speech on the timeline, per 10 ms, from every speech lane, and from it the gain of every
/// ducked (background) lane.
fn lane_ducks(
    settings: &crate::project::AudioSettings,
    lanes: &[Lane],
    duration_us: u64,
    analyze: &dyn Fn(&SegmentSummary) -> Option<Arc<SegmentAnalysis>>,
) -> HashMap<String, Arc<Vec<f32>>> {
    let ducked: Vec<(String, f32)> = lanes
        .iter()
        .filter(|lane| !lane.speech)
        // With the voice on top the levels are measured; only a track's own drop is kept.
        .filter(|lane| {
            settings.voice_on_top_db.is_none()
                || !(lane.effects || lane.music)
                    && (settings.tracks.get(&lane.id)).is_some_and(|mix| mix.duck_db.is_some())
        })
        .filter_map(|lane| Some((lane.id.clone(), settings.lane_duck_db(&lane.id, true)?)))
        .collect();
    if ducked.is_empty() {
        return HashMap::new();
    }
    // Cover the whole timeline, so the hold and release after the last words still apply.
    let mut speech = vec![false; duration_us.div_ceil(VOICE_BLOCK_US) as usize + 1];
    for lane in lanes.iter().filter(|lane| lane.speech) {
        for clip in &lane.clips {
            for segment in clip.segments.iter().filter(|s| s.available) {
                let (a, b) = (
                    clip.in_us.max(segment.start_us),
                    (clip.in_us + clip.len).min(segment.end_us),
                );
                if b <= a {
                    continue;
                }
                let Some(analysis) = analyze(segment) else {
                    continue;
                };
                let edited_a = clip.edited_at(a);
                let edited_b = clip.edited_at(b);
                for block in edited_a / VOICE_BLOCK_US..edited_b.div_ceil(VOICE_BLOCK_US) {
                    let edited = (block * VOICE_BLOCK_US).max(edited_a);
                    let Some(source) = clip.source_at(edited) else {
                        continue;
                    };
                    let file = source.clamp(a, b) - segment.start_us;
                    if analysis.voice.get((file / VOICE_BLOCK_US) as usize) == Some(&true) {
                        if let Some(slot) = speech.get_mut(block as usize) {
                            *slot = true;
                        }
                    }
                }
            }
        }
    }
    // One envelope per depth, shared by the lanes that duck by it.
    let mut by_depth: HashMap<u32, Arc<Vec<f32>>> = HashMap::new();
    ducked
        .into_iter()
        .map(|(lane, db)| {
            let envelope = by_depth
                .entry(db.to_bits())
                .or_insert_with(|| {
                    Arc::new(duck_envelope(db, std::iter::once((0, speech.as_slice()))))
                })
                .clone();
            (lane, envelope)
        })
        .collect()
}

/// An edit's loudness before normalization, per 100 ms block of the timeline.
struct EditLoudness {
    /// Integrated, in LUFS.
    lufs: f64,
    /// The peak all but the loudest blocks stay under (`PEAK_PERCENTILE`).
    peak: f64,
    /// Each block's K-weighted energy and peak: speech's, then everything else's.
    energies: [Vec<f64>; 2],
    peaks: [Vec<f64>; 2],
}

impl EditLoudness {
    /// Played `db` louder: the background's leveller, the whole mix's, and the integrated
    /// loudness of what they leave before the gain.
    fn levelled(&self, db: f64) -> (Vec<f64>, Vec<f64>, Option<f64>) {
        let gain = 10f64.powf(db / 20.0);
        let edge = |level: &[f64], k: usize| level.get(k).copied().unwrap_or(1.0);
        // The background gets what the voice leaves of the ceiling, half of it at least.
        let needed: Vec<f64> = self.peaks[0]
            .iter()
            .zip(&self.peaks[1])
            .map(|(&voice, &other)| {
                let room = LIMIT_CEILING - (voice * gain).min(LIMIT_CEILING / 2.0);
                (20.0 * (room / (other * gain).max(1e-12)).log10()).min(0.0)
            })
            .collect();
        let under = envelope(needed);
        let peaks: Vec<f64> = self.peaks[0]
            .iter()
            .zip(&self.peaks[1])
            .enumerate()
            .map(|(i, (&voice, &other))| voice + other * edge(&under, i).max(edge(&under, i + 1)))
            .collect();
        let level = level_envelope(&peaks, gain);
        let energy: Vec<f64> = self.energies[0]
            .iter()
            .zip(&self.energies[1])
            .enumerate()
            .map(|(i, (&voice, &other))| {
                let g = (edge(&under, i) + edge(&under, i + 1)) / 2.0;
                voice + other * g * g
            })
            .collect();
        let lufs = levelled_lufs(&energy, &level);
        (under, level, lufs)
    }
}

/// A gain kept at 100 ms block edges, at timeline time `edited_us` (1 where there is none).
fn envelope_at(edges: &[f64], edited_us: f64) -> f64 {
    if edges.is_empty() {
        return 1.0;
    }
    let pos = (edited_us / LOUDNESS_BLOCK_US as f64).max(0.0);
    let i = pos.floor() as usize;
    let t = pos - i as f64;
    let a = edges.get(i).copied().unwrap_or(1.0);
    let b = edges.get(i + 1).copied().unwrap_or(1.0);
    a + (b - a) * t
}

/// Integrated loudness of blocks of `energy` played through the leveller `level` (its gain
/// at block edges; the mean of a block's two edges for the block).
fn levelled_lufs(energy: &[f64], level: &[f64]) -> Option<f64> {
    let levelled: Vec<f64> = energy
        .iter()
        .enumerate()
        .map(|(i, &e)| {
            let edge = |k: usize| level.get(k).copied().unwrap_or(1.0);
            let gain = (edge(i) + edge(i + 1)) / 2.0;
            e * gain * gain
        })
        .collect();
    integrated_lufs(&levelled)
}

/// The leveller's gain at each block edge for blocks peaking at `peaks` once boosted by
/// `gain`: low enough at both edges of a block that its peak stays at the limiter's ceiling,
/// turned down ahead of it by [`LEVEL_ATTACK_DB`] a block and back up by [`LEVEL_RELEASE_DB`].
/// Linear between the edges, so never above either edge inside a block. Empty when no block
/// needs it.
fn level_envelope(peaks: &[f64], gain: f64) -> Vec<f64> {
    envelope(
        peaks
            .iter()
            .map(|&p| (20.0 * (LIMIT_CEILING / (p * gain).max(1e-12)).log10()).min(0.0))
            .collect(),
    )
}

/// Block gains `needed` (dB, 0 at most) as gains at the block edges, ramped.
fn envelope(needed: Vec<f64>) -> Vec<f64> {
    if needed.iter().all(|&db| db >= 0.0) {
        return Vec::new();
    }
    let mut edges: Vec<f64> = (0..=needed.len())
        .map(|k| {
            let before = k.checked_sub(1).and_then(|i| needed.get(i)).copied();
            let after = needed.get(k).copied();
            before.unwrap_or(0.0).min(after.unwrap_or(0.0))
        })
        .collect();
    for k in 1..edges.len() {
        edges[k] = edges[k].min(edges[k - 1] + LEVEL_RELEASE_DB);
    }
    for k in (0..edges.len() - 1).rev() {
        edges[k] = edges[k].min(edges[k + 1] + LEVEL_ATTACK_DB);
    }
    edges.into_iter().map(|db| 10f64.powf(db / 20.0)).collect()
}

/// System-audio gain per 10 ms block of source time from microphone speech activity.
fn duck_envelope<'a>(duck_db: f32, voices: impl Iterator<Item = (u64, &'a [bool])>) -> Vec<f32> {
    let voices: Vec<(usize, &[bool])> = voices
        .map(|(start_us, v)| ((start_us / VOICE_BLOCK_US) as usize, v))
        .collect();
    let len = voices
        .iter()
        .map(|(offset, v)| offset + v.len())
        .max()
        .unwrap_or(0);
    if len == 0 {
        return Vec::new();
    }
    let mut active = vec![false; len];
    for (offset, v) in voices {
        for (i, &speaking) in v.iter().enumerate() {
            if speaking {
                let lo = (offset + i).saturating_sub(DUCK_LOOKAHEAD_BLOCKS);
                let hi = (offset + i + DUCK_HOLD_BLOCKS).min(len - 1);
                active[lo..=hi].fill(true);
            }
        }
    }
    // Attenuation in dB, ramped: slow release after speech, quick attack before it.
    let mut att: Vec<f32> = active
        .iter()
        .map(|&a| if a { duck_db } else { 0.0 })
        .collect();
    for i in 1..len {
        att[i] = att[i].max(att[i - 1] - duck_db / DUCK_RELEASE_BLOCKS);
    }
    for i in (0..len - 1).rev() {
        att[i] = att[i].max(att[i + 1] - duck_db / DUCK_ATTACK_BLOCKS);
    }
    att.into_iter().map(|db| 10f32.powf(-db / 20.0)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folding_matches_the_channel_averages() {
        assert_eq!(fold_stereo(&[0.5]), [0.5, 0.5]);
        assert_eq!(fold_stereo(&[0.25, -0.5]), [0.25, -0.5]);
        // Four channels: (0 + 2) / 2 left, (1 + 3) / 2 right.
        assert_eq!(fold_stereo(&[0.0, 1.0, 2.0, 3.0]), [1.0, 2.0]);
    }
    use crate::fixtures::generate_pcm16_wav;

    #[test]
    fn preparing_effects_keeps_only_unique_audible_files() {
        use super::super::audio::LaneClip;
        let dir = tempfile::tempdir().unwrap();
        let wav = generate_pcm16_wav(48_000, 1, &vec![1_000; 48_000]);
        for name in ["first.wav", "second.wav", "unused.wav"] {
            std::fs::write(dir.path().join(name), &wav).unwrap();
        }
        let segment = |name: &str, start_us| SegmentSummary {
            track_id: "mic".into(),
            relative_path: name.into(),
            start_us,
            end_us: start_us + 1_000_000,
            size_bytes: wav.len() as u64,
            media_timescale: 48_000,
            media_start_value: 0,
            host_anchor_us: 0,
            is_keyframe_start: None,
            available: true,
        };
        let segments = Arc::new(vec![
            segment("first.wav", 0),
            segment("second.wav", 1_000_000),
            segment("unused.wav", 2_000_000),
        ]);
        let mut lanes = vec![Lane {
            music: false,
            effects: false,
            id: "speech".into(),
            speech: true,
            gain: 1.0,
            clips: (0..20)
                .map(|i| LaneClip {
                    asset: String::new(),
                    mix: Default::default(),
                    edited_start: i * 100_000,
                    in_us: i * 100_000,
                    len: 100_000,
                    edited_len: 100_000,
                    speed: 1.0,
                    source_end: 3_000_000,
                    segments: segments.clone(),
                    mutes: Default::default(),
                    room: None,
                })
                .collect(),
        }];
        // Another lane uses the otherwise unused file, but has no enabled effect.
        lanes.push(Lane {
            music: false,
            effects: false,
            id: "background".into(),
            speech: false,
            gain: 1.0,
            clips: vec![LaneClip {
                asset: String::new(),
                mix: Default::default(),
                edited_start: 0,
                in_us: 2_000_000,
                len: 1_000_000,
                edited_len: 1_000_000,
                speed: 1.0,
                source_end: 3_000_000,
                segments,
                mutes: Default::default(),
                room: None,
            }],
        });
        let settings = crate::project::AudioSettings {
            noise_reduction: true,
            ..Default::default()
        };
        let analyses = prepare_analyses(dir.path(), &settings, &lanes, &Default::default());
        assert_eq!(analyses.len(), 2);
        assert!(analyses.contains_key("first.wav") && analyses.contains_key("second.wav"));
        // Results remain usable throughout the build without reopening their files.
        std::fs::remove_file(dir.path().join("first.wav")).unwrap();
        assert_eq!(analyses["first.wav"].voice.len(), 100);
        assert_eq!(analyses["second.wav"].loudness.len(), 10);
    }

    #[test]
    fn normalization_is_unchanged_when_a_file_is_split_into_many_clips() {
        use super::super::audio::LaneClip;
        let dir = tempfile::tempdir().unwrap();
        let samples: Vec<i16> = (0..96_000)
            .map(|i| (3_000.0 * (std::f32::consts::TAU * 220.0 * i as f32 / 48_000.0).sin()) as i16)
            .collect();
        let wav = generate_pcm16_wav(48_000, 1, &samples);
        std::fs::write(dir.path().join("speech.wav"), &wav).unwrap();
        let segments = Arc::new(vec![SegmentSummary {
            track_id: "mic".into(),
            relative_path: "speech.wav".into(),
            start_us: 0,
            end_us: 2_000_000,
            size_bytes: wav.len() as u64,
            media_timescale: 48_000,
            media_start_value: 0,
            host_anchor_us: 0,
            is_keyframe_start: None,
            available: true,
        }]);
        let lane = |count| Lane {
            music: false,
            effects: false,
            id: "speech".into(),
            speech: true,
            gain: 1.0,
            clips: (0..count)
                .map(|i| LaneClip {
                    asset: String::new(),
                    mix: Default::default(),
                    edited_start: i * (2_000_000 / count),
                    in_us: i * (2_000_000 / count),
                    len: 2_000_000 / count,
                    edited_len: 2_000_000 / count,
                    speed: 1.0,
                    source_end: 2_000_000,
                    segments: segments.clone(),
                    mutes: Default::default(),
                    room: None,
                })
                .collect(),
        };
        let settings = crate::project::AudioSettings {
            normalize: true,
            ..Default::default()
        };
        let whole = PolishPlan::build(dir.path(), &settings, &[lane(1)], 2_000_000).unwrap();
        let cuts = PolishPlan::build(dir.path(), &settings, &[lane(200)], 2_000_000).unwrap();
        assert!(whole.gain > 1.0);
        assert!((whole.gain - cuts.gain).abs() < 1e-12);
    }

    /// Speech-like bursts (on 400 ms, off 300 ms) over faint hiss: tones at `amps` of 200 Hz,
    /// 700 Hz, 2.5 kHz and 5 kHz.
    fn bursts(seconds: u32, amps: [f32; 4]) -> Vec<i16> {
        let rate = 48_000u32;
        let mut state = 7u64;
        (0..rate * seconds)
            .map(|i| {
                state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
                let hiss = ((state >> 40) as f32 / (1u64 << 24) as f32 - 0.5) * 200.0;
                let t = i as f32 / rate as f32;
                let on = (i % (rate * 7 / 10)) < rate * 4 / 10;
                let tone: f32 = [200.0f32, 700.0, 2500.0, 5000.0]
                    .iter()
                    .zip(amps)
                    .map(|(hz, a)| a * (std::f32::consts::TAU * hz * t).sin())
                    .sum();
                (hiss + if on { tone } else { 0.0 }) as i16
            })
            .collect()
    }

    #[test]
    fn the_voice_stays_on_top_of_the_game_music_and_effects() {
        use super::super::audio::LaneClip;
        let dir = tempfile::tempdir().unwrap();
        let rate = 48_000usize;
        let tone = |amp: f32, from: usize, to: usize| -> Vec<i16> {
            (0..20 * rate)
                .map(|i| {
                    let on = (from * rate..to * rate).contains(&i);
                    let t = i as f32 / rate as f32;
                    (if on { amp } else { 0.0 } * (std::f32::consts::TAU * 440.0 * t).sin()) as i16
                })
                .collect()
        };
        // The voice talks for 10 s, then rests for 10; the rest play all along.
        let lane = |id: &str, samples: Vec<i16>| {
            let wav = generate_pcm16_wav(rate as u32, 1, &samples);
            std::fs::write(dir.path().join(format!("{id}.wav")), &wav).unwrap();
            Lane {
                id: id.into(),
                speech: id == "voice",
                music: id == "music",
                effects: id == "effects",
                gain: 1.0,
                clips: vec![LaneClip {
                    asset: String::new(),
                    mix: Default::default(),
                    edited_start: 0,
                    in_us: 0,
                    len: 20_000_000,
                    edited_len: 20_000_000,
                    speed: 1.0,
                    source_end: 20_000_000,
                    segments: Arc::new(vec![SegmentSummary {
                        track_id: id.into(),
                        relative_path: format!("{id}.wav"),
                        start_us: 0,
                        end_us: 20_000_000,
                        size_bytes: wav.len() as u64,
                        media_timescale: rate as u32,
                        media_start_value: 0,
                        host_anchor_us: 0,
                        is_keyframe_start: None,
                        available: true,
                    }]),
                    mutes: Default::default(),
                    room: None,
                }],
            }
        };
        let voice = 3_000.0;
        let lanes = vec![
            lane("voice", tone(voice, 0, 10)),
            lane("loud", tone(12_000.0, 0, 20)),
            lane("quiet", tone(300.0, 0, 20)),
            lane("music", tone(500.0, 0, 20)),
            lane("effects", tone(9_000.0, 0, 20)),
        ];
        let settings = crate::project::AudioSettings {
            voice_on_top_db: Some(15.0),
            ..Default::default()
        };
        // Each lane's level against the voice's, in dB, at `s` seconds.
        let level = |lanes: &[Lane], settings: &crate::project::AudioSettings, id, amp: f64, s| {
            let plan = PolishPlan::build(dir.path(), settings, lanes, 20_000_000).unwrap();
            let gain = plan.lane_gain(id) * plan.lane_duck_gain(id, s * 1e6);
            20.0 * (amp * gain / voice as f64).log10()
        };
        let near = |what: &str, got: f64, want: f64| {
            assert!((got - want).abs() < 0.7, "{what}: {got} dB, not {want}");
        };
        let at = |id, amp, s| level(&lanes, &settings, id, amp, s);
        near("loud game under speech", at("loud", 12_000.0, 5.0), -15.0);
        near("loud game, voice resting", at("loud", 12_000.0, 16.0), 0.0);
        // Quieter than its place already: never turned up.
        near("quiet game under speech", at("quiet", 300.0, 5.0), -20.0);
        near("quiet game, voice resting", at("quiet", 300.0, 16.0), -20.0);
        near("effect under speech", at("effects", 9_000.0, 5.0), 0.0);
        near("effect, voice resting", at("effects", 9_000.0, 16.0), 0.0);
        near("music under speech", at("music", 500.0, 5.0), -15.0);
        near("music, voice resting", at("music", 500.0, 16.0), -15.0);
        let mut deeper = settings.clone();
        deeper.music_under_speech_db = Some(20.0);
        let music = level(&lanes, &deeper, "music", 500.0, 5.0);
        near("music at its own depth", music, -20.0);
        let music = level(&lanes, &deeper, "music", 500.0, 16.0);
        near("music at its own depth, voice resting", music, -20.0);
    }

    /// The game against the voice on a real project, as set and with the voice on top:
    /// `AEROEDITS_VOICE_TOP=<project folder>`.
    #[test]
    #[ignore]
    fn voice_on_top_probe() {
        let folder = std::path::PathBuf::from(std::env::var("AEROEDITS_VOICE_TOP").unwrap());
        let reader = crate::project::reader::ProjectReader::open(&folder).unwrap();
        let document = reader.document();
        let lanes = super::super::audio::lanes(&folder, document);
        let duration = document.duration_us();
        for on in [None, Some(crate::project::audio::DEFAULT_VOICE_ON_TOP_DB)] {
            let mut settings = document.audio.clone();
            settings.voice_on_top_db = on;
            settings.normalize = true;
            let began = std::time::Instant::now();
            let plan = PolishPlan::build(&folder, &settings, &lanes, duration).unwrap();
            let took = began.elapsed();
            let analyses = prepare_analyses(&folder, &settings, &lanes, &Default::default());
            let analyze =
                |segment: &SegmentSummary| analyses.get(segment.relative_path.as_str()).cloned();
            let blocks = duration.div_ceil(LOUDNESS_BLOCK_US) as usize;
            let mut levels = [vec![0f64; blocks], vec![0f64; blocks]];
            for lane in &lanes {
                let sum = &mut levels[!lane.speech as usize];
                plan.lane_blocks(lane, &analyze, |i, e, _, muted| {
                    if let Some(slot) = sum.get_mut(i).filter(|_| !muted) {
                        *slot += e;
                    }
                });
            }
            let db = |e: f64| 10.0 * e.max(1e-12).log10() - 0.691;
            let voice = integrated_lufs(&levels[0]).unwrap();
            let talks = |i: usize| db(levels[0][i]) > voice - TALKING_UNDER_VOICE_DB;
            let mut said = format!("on {on:?} ({took:.1?}): voice {voice:.1} LUFS");
            for (name, talking) in [("talking", true), ("resting", false)] {
                let mut game: Vec<f64> = (0..blocks)
                    .filter(|&i| match talking {
                        true => talks(i),
                        // Well into a rest: the way up is over.
                        false => {
                            (i.saturating_sub(20)..=(i + 4).min(blocks - 1)).all(|k| !talks(k))
                        }
                    })
                    .map(|i| db(levels[1][i]) - voice)
                    .collect();
                game.sort_by(f64::total_cmp);
                let at = |share: f64| {
                    game.get((game.len() as f64 * share) as usize)
                        .copied()
                        .unwrap_or(f64::NAN)
                };
                said += &format!(
                    "; {name} {:.0} s: game {:.1} median, {:.1} loud (95 %), {:.1} loudest",
                    game.len() as f64 / 10.0,
                    at(0.5),
                    at(0.95),
                    game.last().copied().unwrap_or(f64::NAN)
                );
            }
            println!("PROBE {said}");
            // The music alone, while talking and in the rests. `AEROEDITS_MUSIC_TRACK=<id>` for one
            // that plays under another role.
            let named = std::env::var("AEROEDITS_MUSIC_TRACK").unwrap_or_default();
            for lane in lanes.iter().filter(|l| l.music || l.id == named) {
                let level = lanes_loudness(&[lane], &analyze).unwrap_or(f64::NAN);
                println!("PROBE music {} as placed: {:.1} dB", lane.id, level - voice);
            }
            let mut music = vec![0f64; blocks];
            for lane in lanes.iter().filter(|l| l.music || l.id == named) {
                plan.lane_blocks(lane, &analyze, |i, e, _, _| {
                    if let Some(slot) = music.get_mut(i) {
                        *slot += e;
                    }
                });
            }
            for talking in [true, false] {
                let mut levels: Vec<f64> = (0..blocks)
                    .filter(|&i| music[i] > 0.0 && talks(i) == talking)
                    .map(|i| db(music[i]) - voice)
                    .collect();
                levels.sort_by(f64::total_cmp);
                let at = |share: f64| levels[(levels.len() as f64 * share) as usize];
                println!(
                    "PROBE music, talking {talking}, {:.0} s: {:.1} median, {:.1} loud (95 %)",
                    levels.len() as f64 / 10.0,
                    at(0.5),
                    at(0.95)
                );
            }
        }
    }

    #[test]
    fn a_quieter_duller_take_is_matched_to_the_rest() {
        use super::super::audio::LaneClip;
        let dir = tempfile::tempdir().unwrap();
        let file = |name: &str, samples: &[i16]| {
            let wav = generate_pcm16_wav(48_000, 1, samples);
            std::fs::write(dir.path().join(name), &wav).unwrap();
            Arc::new(vec![SegmentSummary {
                track_id: "mic".into(),
                relative_path: name.into(),
                start_us: 0,
                end_us: samples.len() as u64 * 1_000_000 / 48_000,
                size_bytes: wav.len() as u64,
                media_timescale: 48_000,
                media_start_value: 0,
                host_anchor_us: 0,
                is_keyframe_start: None,
                available: true,
            }])
        };
        let first = file("first.wav", &bursts(12, [3000.0; 4]));
        let pickup = file("pickup.wav", &bursts(6, [1400.0, 1400.0, 300.0, 300.0]));
        let clip = |segments: &Arc<Vec<SegmentSummary>>, at: u64, len: u64| LaneClip {
            asset: String::new(),
            mix: Default::default(),
            edited_start: at,
            in_us: 0,
            len,
            edited_len: len,
            speed: 1.0,
            source_end: len,
            segments: segments.clone(),
            mutes: Default::default(),
            room: None,
        };
        let lane = Lane {
            music: false,
            effects: false,
            id: "speech".into(),
            speech: true,
            gain: 1.0,
            clips: vec![
                clip(&first, 0, 12_000_000),
                clip(&pickup, 12_000_000, 6_000_000),
            ],
        };
        let analysis = analyze_cached(&dir.path().join("pickup.wav")).unwrap();
        let profile = analysis.speech.clone().expect("the bursts count as speech");
        assert!(profile.bands[5] < profile.bands[1], "{:?}", profile.bands);
        let settings = crate::project::AudioSettings {
            match_takes: true,
            ..Default::default()
        };
        let plan = PolishPlan::build(dir.path(), &settings, &[lane], 18_000_000).unwrap();
        let gain = plan.take_gain("speech", "pickup.wav");
        assert!(gain > 1.5, "the pickup is brought up: {gain}");
        assert!(
            plan.take_gain("speech", "first.wav") < 1.0,
            "and the first a little down"
        );
        let off = plan.take("speech", "pickup.wav").unwrap();
        // Brighter: a 5 kHz tone through its EQ comes out louder than a 200 Hz one.
        let level = |hz: f32| {
            let tone: Vec<f32> = (0..48_000)
                .map(|i| (std::f32::consts::TAU * hz * i as f32 / 48_000.0).sin() * 0.1)
                .collect();
            let out = off.process(&tone, 1, 0, 24_000);
            out.iter().map(|s| s * s).sum::<f32>() / out.len() as f32
        };
        assert!(level(5000.0) > level(200.0) * 1.5);
        let without = PolishPlan::build(
            dir.path(),
            &crate::project::AudioSettings {
                normalize: true,
                ..Default::default()
            },
            &[Lane {
                music: false,
                effects: false,
                id: "speech".into(),
                speech: true,
                gain: 1.0,
                clips: vec![clip(&first, 0, 12_000_000)],
            }],
            12_000_000,
        )
        .unwrap();
        assert!(
            without.take("speech", "first.wav").is_none(),
            "one take: nothing to match"
        );
    }

    #[test]
    fn the_leveller_keeps_peaks_under_the_limiter_and_normalization_stops_past_it() {
        use super::super::audio::LaneClip;
        let dir = tempfile::tempdir().unwrap();
        // Quiet talk (about -38 LUFS) with a sharp transient every 50 ms near -6 dBFS.
        let samples: Vec<i16> = (0..96_000)
            .map(|i| {
                if i % 2_400 == 0 {
                    16_000
                } else {
                    (600.0 * (std::f32::consts::TAU * 220.0 * i as f32 / 48_000.0).sin()) as i16
                }
            })
            .collect();
        let wav = generate_pcm16_wav(48_000, 1, &samples);
        std::fs::write(dir.path().join("speech.wav"), &wav).unwrap();
        let segments = Arc::new(vec![SegmentSummary {
            track_id: "mic".into(),
            relative_path: "speech.wav".into(),
            start_us: 0,
            end_us: 2_000_000,
            size_bytes: wav.len() as u64,
            media_timescale: 48_000,
            media_start_value: 0,
            host_anchor_us: 0,
            is_keyframe_start: None,
            available: true,
        }]);
        let lane = Lane {
            music: false,
            effects: false,
            id: "speech".into(),
            speech: true,
            gain: 1.0,
            clips: vec![LaneClip {
                asset: String::new(),
                mix: Default::default(),
                edited_start: 0,
                in_us: 0,
                len: 2_000_000,
                edited_len: 2_000_000,
                speed: 1.0,
                source_end: 2_000_000,
                segments,
                mutes: Default::default(),
                room: None,
            }],
        };
        let settings = crate::project::AudioSettings {
            normalize: true,
            ..Default::default()
        };
        let plan = PolishPlan::build(dir.path(), &settings, &[lane], 2_000_000).unwrap();
        let peak = 16_000.0 / 32_768.0;
        // The loudness target alone asks for the full 20 dB; the peaks allow about 5, and the
        // leveller [`LEVEL_MAX_DB`] more.
        let limit = LIMIT_CEILING * 10f64.powf(LEVEL_MAX_DB / 20.0);
        assert!(plan.gain * peak > LIMIT_CEILING * 1.5, "gain {}", plan.gain);
        assert!(plan.gain * peak <= limit + 1e-3, "gain {}", plan.gain);
        // Every block holds a transient: turned down all the way, it stays at the ceiling.
        for ms in (0..2_000).step_by(7) {
            let level = plan.level_gain(ms as f64 * 1_000.0);
            assert!(
                plan.gain * level * peak <= LIMIT_CEILING + 1e-3,
                "{ms} ms: {level}"
            );
        }
    }

    #[test]
    fn one_loud_effect_does_not_hold_a_clip_back() {
        // SND-18: 20 s of talk at -20 LUFS peaking at -8 dBFS, with a second of thunder near
        // full scale: the clip came out 4 dB short of the target.
        let blocks = 200;
        let talk = 10f64.powf((-20.0 + 0.691) / 10.0);
        let mut other = (vec![0.0; blocks], vec![0.0; blocks]);
        for i in 50..60 {
            (other.0[i], other.1[i]) = (talk * 10.0, 0.95);
        }
        let edit = EditLoudness {
            lufs: -19.0,
            peak: 0.4,
            energies: [vec![talk; blocks], other.0],
            peaks: [vec![0.4; blocks], other.1],
        };
        let db = 6.0;
        let (under, level, lufs) = edit.levelled(db);
        assert!((lufs.unwrap() + db + 14.0).abs() < 0.8, "{lufs:?}");
        let gain = 10f64.powf(db / 20.0);
        for i in 0..blocks {
            for k in [i, i + 1] {
                let heard = (edit.peaks[0][i] + edit.peaks[1][i] * under[k])
                    * gain
                    * level.get(k).copied().unwrap_or(1.0);
                assert!(heard <= LIMIT_CEILING + 1e-3, "block {i}: {heard}");
            }
        }
        // The voice keeps most of its level under the thunder, and all of it away from it.
        let under_thunder = level.get(55).copied().unwrap_or(1.0);
        assert!(under_thunder > 0.6, "{under_thunder}");
        assert_eq!(level.get(150).copied().unwrap_or(1.0), 1.0);
    }

    #[test]
    fn the_leveller_turns_down_one_loud_block_and_ramps_back() {
        // Blocks under the ceiling, one 5.6 dB over it at block 5.
        let mut peaks = vec![0.5; 20];
        peaks[5] = LIMIT_CEILING * 1.9;
        let level = level_envelope(&peaks, 1.0);
        assert_eq!(level.len(), 21);
        // Both edges of the loud block hold it at the ceiling.
        let held = 1.0 / 1.9;
        assert!((level[5] - held).abs() < 1e-9 && (level[6] - held).abs() < 1e-9);
        // Turned down one block ahead (6 dB a block), back up over four after.
        assert!((level[4] - 1.0).abs() < 1e-9);
        assert!(level[7] > held && level[7] < 1.0);
        assert!((level[10] - 1.0).abs() < 1e-9);
        assert!(level_envelope(&[0.5; 20], 1.0).is_empty());
    }

    #[test]
    fn duck_envelope_ramps_around_speech() {
        let mut voice = vec![false; 300];
        voice[100..150].fill(true);
        let env = duck_envelope(12.0, std::iter::once((0, voice.as_slice())));
        let full = 10f32.powf(-12.0 / 20.0);
        assert!((env[0] - 1.0).abs() < 1e-6);
        // Fully ducked during speech, including the lookahead and the hold.
        assert!(env[95..=179].iter().all(|g| (g - full).abs() < 1e-6));
        // Ramps down before speech and recovers slowly afterwards.
        assert!(env[90] < 1.0 && env[90] > full);
        assert!(env[200] > full && env[200] < 1.0);
        assert!((env[260] - 1.0).abs() < 1e-6);
    }

    #[test]
    fn analysis_finds_speech_and_a_noise_profile() {
        let rate = 48_000;
        // One second of faint hiss, one second of a loud tone over the hiss.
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
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("mic.wav");
        std::fs::write(&path, generate_pcm16_wav(rate as u32, 1, &values)).unwrap();
        let analysis = analyze_cached(&path).unwrap();
        assert_eq!(analysis.voice.len(), 200);
        assert!(analysis.voice[..100].iter().all(|v| !v));
        assert!(analysis.voice[100..].iter().all(|v| *v));
        assert_eq!(analysis.loudness.len(), 20);
        assert!(analysis.noise.is_some());
        assert!(Arc::ptr_eq(&analysis, &analyze_cached(&path).unwrap()));
    }

    #[test]
    fn limiter_is_transparent_below_threshold_and_bounded_above() {
        let plan = PolishPlan {
            lane_gains: HashMap::new(),
            tops: HashMap::new(),
            lane_ducks: HashMap::new(),
            gain: 2.0,
            limit: true,
            level: Vec::new(),
            under: Vec::new(),
            speech_lanes: HashSet::new(),
            denoisers: HashMap::new(),
            takes: HashMap::new(),
        };
        let finish = |s: f64| plan.finish(s, 0.0);
        assert!((finish(0.2) - 0.4).abs() < 1e-12);
        assert!((finish(0.35) - 0.7).abs() < 1e-12);
        assert!(finish(5.0) <= LIMIT_CEILING && finish(5.0) > 0.89);
        assert!(finish(0.5) < LIMIT_CEILING && finish(0.5) > LIMIT_KNEE);
        assert!(finish(-5.0) >= -LIMIT_CEILING && finish(-0.5) > -LIMIT_CEILING);
    }
}
