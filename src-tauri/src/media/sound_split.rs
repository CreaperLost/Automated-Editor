//! A video's sound split into its sound effects and its music, for research (RES-12, RES-7):
//! BandIt v2 (see `assets/models/README.md`) reads 8 s of sound at a time and gives back the
//! effects alone, where a short sound shows as a jump that the voice and the music otherwise
//! hide, and the music alone, where a new song shows by its beat even when it is as loud as
//! the old one. The model is a one-time download. It is for studying finished videos: George's
//! own recordings already keep the voice and the game apart.
use crate::tied::Tied;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

const RATE: usize = 48_000;
/// The model reads this much at once, each stretch half over the one before.
const CHUNK: usize = 8 * RATE;
const HALF: usize = CHUNK / 2;
/// Frame length for the levels.
const FRAME: usize = RATE / 100;
const FRAME_US: u64 = 10_000;
/// Quieter than this reads as silence.
const QUIET_DB: f32 = -60.0;
/// An effect starts where the level jumps this far over the frames before it. Measured on 63
/// sounds placed in three videos: 53 found at full level and 38 at a lower one, 6 by chance.
const RISE_DB: f32 = 12.0;
/// And reaches this level.
const FLOOR_DB: f32 = -50.0;
/// The frames before it is measured against (0.3 s).
const BEFORE: usize = 30;
/// Two effects are at least this many frames apart.
const GAP: usize = 30;
/// The peak is looked for in the frames after the start.
const PEAK: usize = 8;
/// The longest an effect is followed.
const LONGEST: usize = 300;

/// The folder keeps its first name: it held the effects part alone until 27 Dec.
const MODEL_NAME: &str = "bandit-v2-effects";
#[cfg(any(test, feature = "parakeet"))]
const GRAPH: &[u8] = include_bytes!("../../assets/models/bandit-v2-split.onnx");
#[cfg(feature = "parakeet")]
const GRAPH_FILE: &str = "bandit-v2-split.onnx";
/// The weights of the shared part and the effects output, then the music output's. The graph
/// names each file.
const PARTS: [Part; 2] = [
    Part {
        file: "bandit-v2-effects.weights",
        ranges: include_bytes!("../../assets/models/bandit-v2-effects.ranges"),
        bytes: 78_977_744,
        sha: "dcc5b1a847cd762a0a71b2279d37020e93a55630bbdc4c9ae897cdf5598c751a",
    },
    Part {
        file: "bandit-v2-music.weights",
        ranges: include_bytes!("../../assets/models/bandit-v2-music.ranges"),
        bytes: 34_554_672,
        sha: "d6a0b0bac335016d653fad66af26caa2150b322bc2a5f7799e74a5cb0ede1648",
    },
];
/// The authors' file the weights are copied out of.
const SOURCE_URL: &str = "https://zenodo.org/records/12701995/files/checkpoint-multi.ckpt";
const SOURCE_BYTES: u64 = 446_680_129;
const SOURCE_SHA: &str = "abcfccf65446752a057f4a302c941479a54b7560ebf8d7bca039d2ea98e64cfc";
/// The download as people are told it, in MB.
pub const DOWNLOAD_MB: u64 = SOURCE_BYTES / 1_000_000;

/// A file of weights the graph reads: where its parts are in the authors' file (pairs of
/// little-endian u32 offset and length, in the graph's order), its size and its SHA-256.
struct Part {
    file: &'static str,
    ranges: &'static [u8],
    bytes: u64,
    sha: &'static str,
}

impl Part {
    fn ranges(&self) -> Vec<(u64, usize)> {
        let word = |b: &[u8]| u32::from_le_bytes([b[0], b[1], b[2], b[3]]);
        self.ranges
            .chunks_exact(8)
            .map(|r| (word(&r[..4]) as u64, word(&r[4..]) as usize))
            .collect()
    }
}

/// A sound effect: when it starts, its peak level (dBFS) and how long it lasts.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Effect {
    pub at_us: u64,
    pub peak_db: f32,
    pub length_us: u64,
}

/// Takes `CHUNK` samples of mono sound at 48 kHz and gives the effects in them and the music.
pub trait SplitModel {
    fn split(&mut self, sound: &[f32]) -> Result<(Vec<f32>, Vec<f32>), String>;
}

pub fn default_model_dir() -> PathBuf {
    crate::transcript::parakeet::sibling_model_dir(MODEL_NAME)
}

pub fn model_present(dir: &Path) -> bool {
    PARTS
        .iter()
        .all(|p| std::fs::metadata(dir.join(p.file)).is_ok_and(|m| m.len() == p.bytes))
}

/// The model runs with ONNX Runtime, which comes with the `parakeet` feature.
pub fn compiled_in() -> bool {
    cfg!(feature = "parakeet")
}

/// Whether it runs by itself: it is here, and so is a GPU for it. On the processor it takes
/// longer than the sound itself, so only when asked.
pub fn ready() -> bool {
    compiled_in() && model_present(&default_model_dir()) && crate::cuda::load().is_ok()
}

/// Reads all of `source`, keeping only `ranges`, joined in their order. Gives them, how many
/// bytes there were and their SHA-256.
fn pick(
    source: &mut dyn Read,
    ranges: &[(u64, usize)],
    seen: &dyn Fn(u64) -> Result<(), String>,
) -> Result<(Vec<u8>, u64, String), String> {
    // (from in the source, to, where it goes), by place in the source.
    let mut parts = Vec::with_capacity(ranges.len());
    let mut size = 0usize;
    for &(from, len) in ranges {
        parts.push((from, from + len as u64, size));
        size += len;
    }
    parts.sort_unstable();
    let mut kept = vec![0u8; size];
    let mut hash = Sha256::new();
    let mut buf = vec![0u8; 256 * 1024];
    let (mut pos, mut first) = (0u64, 0usize);
    loop {
        let n = source
            .read(&mut buf)
            .map_err(|e| format!("The download of the sound split model was interrupted: {e}"))?;
        if n == 0 {
            break;
        }
        hash.update(&buf[..n]);
        let end = pos + n as u64;
        for &(from, to, goes) in &parts[first..] {
            if from >= end {
                break;
            }
            let (a, b) = (from.max(pos), to.min(end));
            if a < b {
                let at = goes + (a - from) as usize;
                kept[at..at + (b - a) as usize]
                    .copy_from_slice(&buf[(a - pos) as usize..(b - pos) as usize]);
            }
        }
        while parts.get(first).is_some_and(|p| p.1 <= end) {
            first += 1;
        }
        pos = end;
        seen(pos)?;
    }
    Ok((kept, pos, hex(&hash.finalize())))
}

fn hex(hash: &[u8]) -> String {
    hash.iter().map(|b| format!("{b:02x}")).collect()
}

/// Downloads the model into `dir` unless it is there: the authors' file is read once, checked,
/// and only the weights used here are kept (114 of 447 MB).
pub fn download(dir: &Path, progress: &dyn Fn(f64), stop: &dyn Fn() -> bool) -> Result<(), String> {
    if !compiled_in() {
        return Err("This build has no sound split model".into());
    }
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let held = crate::models::hold_dir(dir);
    let _held = held.lock().unwrap_or_else(|e| e.into_inner());
    if model_present(dir) {
        return Ok(());
    }
    let failed = |e: reqwest::Error| format!("Could not download the sound split model: {e}");
    let mut response = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(3600))
        .connect_timeout(std::time::Duration::from_secs(30))
        // Zenodo refuses a request that names no client.
        .user_agent("reqwest/0.12")
        .build()
        .and_then(|c| c.get(SOURCE_URL).send())
        .and_then(|r| r.error_for_status())
        .map_err(failed)?;
    let ranges: Vec<(u64, usize)> = PARTS.iter().flat_map(Part::ranges).collect();
    let (weights, bytes, hash) = pick(&mut response, &ranges, &|done| {
        if stop() {
            return Err("Stopped".into());
        }
        if done > SOURCE_BYTES {
            return Err("The sound split model is not the expected file".into());
        }
        progress(done as f64 / SOURCE_BYTES as f64);
        Ok(())
    })?;
    let wrong = || "The sound split model is not the expected file".to_string();
    if bytes != SOURCE_BYTES || hash != SOURCE_SHA {
        return Err(wrong());
    }
    let mut rest = &weights[..];
    for part in &PARTS {
        let (these, after) = rest.split_at(part.bytes as usize);
        if hex(&Sha256::digest(these)) != part.sha {
            return Err(wrong());
        }
        crate::files::write_durable(&dir.join(part.file), these)?;
        rest = after;
    }
    Ok(())
}

/// Loads the model from `dir`, on the GPU when this build and computer have one for it.
#[cfg(feature = "parakeet")]
pub fn load(dir: &Path) -> Result<Box<dyn SplitModel>, String> {
    if !model_present(dir) {
        return Err("The sound split model is not downloaded yet".into());
    }
    // The graph names its weights by file, so it sits beside them.
    let graph = dir.join(GRAPH_FILE);
    if std::fs::read(&graph).ok().as_deref() != Some(GRAPH) {
        crate::files::write_durable(&graph, GRAPH)?;
    }
    let session = config()
        .build_session(&graph)
        .map_err(|e| format!("Could not load the sound split model: {e}"))?;
    Ok(Box::new(Bandit { session }))
}

/// Parakeet's settings, but in full precision on an NVIDIA GPU. ONNX Runtime multiplies there
/// in TF32 (10-bit fractions) unless told not to, and the model scales near-silent bands up, so
/// the error reached the result: 33 of the 63 quiet test sounds found instead of 38.
#[cfg(feature = "parakeet-cuda")]
fn config() -> parakeet_rs::ExecutionConfig {
    let _ = crate::cuda::load();
    parakeet_rs::ExecutionConfig::new().with_custom_configure(|builder| {
        Ok(
            builder
                .with_execution_providers([ort::ep::CUDA::default().with_tf32(false).build()])?,
        )
    })
}

#[cfg(all(feature = "parakeet", not(feature = "parakeet-cuda")))]
fn config() -> parakeet_rs::ExecutionConfig {
    crate::transcript::parakeet::execution_config()
}

#[cfg(not(feature = "parakeet"))]
pub fn load(_dir: &Path) -> Result<Box<dyn SplitModel>, String> {
    Err("This build has no sound split model".into())
}

#[cfg(feature = "parakeet")]
struct Bandit {
    session: ort::session::Session,
}

#[cfg(feature = "parakeet")]
impl SplitModel for Bandit {
    fn split(&mut self, sound: &[f32]) -> Result<(Vec<f32>, Vec<f32>), String> {
        let input = ort::value::Tensor::from_array(([1usize, sound.len()], sound.to_vec()))
            .map_err(|e| e.to_string())?;
        let outputs = self
            .session
            .run(ort::inputs!["audio" => input])
            .map_err(|e| format!("Splitting the sound failed: {e}"))?;
        let output = |name: &str| {
            outputs[name]
                .try_extract_tensor::<f32>()
                .map(|(_, v)| v.to_vec())
                .map_err(|e| e.to_string())
        };
        Ok((output("effects")?, output("music")?))
    }
}

/// What the split gives for a stretch of a video.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Split {
    pub effects: Vec<Effect>,
    pub music: Music,
}

/// The music alone.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Music {
    /// Its level (dBFS, to 0.1) every [`MUSIC_FRAME_US`] from the stretch's start.
    pub levels: Vec<f32>,
    /// Where a new song starts: its beat or its sound changes and stays changed.
    pub songs: Vec<u64>,
}

/// The music's level frames: as long as the frames [`super::sound_read`] reads.
pub const MUSIC_FRAME_US: u64 = 20_000;

/// The sound of `path` from `from_us` to `to_us`, split.
pub fn find(
    path: &Path,
    from_us: u64,
    to_us: u64,
    model: &mut dyn SplitModel,
    stop: &dyn Fn() -> bool,
) -> Result<Split, String> {
    let mut child = Command::new(super::ffmpeg::ffmpeg_path()?)
        .args(["-v", "error", "-ss"])
        .arg(format!("{:.3}", from_us as f64 / 1e6))
        .arg("-t")
        .arg(format!("{:.3}", to_us.saturating_sub(from_us) as f64 / 1e6))
        .arg("-i")
        .arg(path)
        .args(["-vn", "-ac", "1", "-ar"])
        .arg(RATE.to_string())
        .args(["-f", "f32le", "-"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn_tied()
        .map_err(|e| format!("Couldn't start FFmpeg: {e}"))?;
    let mut out = child.stdout.take().ok_or("FFmpeg gave no output")?;
    let stems = split_stems(&mut out, model, stop);
    let _ = child.kill();
    let _ = child.wait();
    let stems = stems?;
    if stems.effects.is_empty() {
        return Err("No sound there: the video may have none.".into());
    }
    Ok(Split {
        effects: starts(&stems.effects, from_us),
        music: Music {
            levels: stems
                .music
                .chunks(2)
                .map(|p| {
                    let power =
                        p.iter().map(|l| 10f32.powf(l / 10.0)).sum::<f32>() / p.len() as f32;
                    (100.0 * power.max(1e-12).log10()).round() / 10.0
                })
                .map(|l| l.max(QUIET_DB))
                .collect(),
            songs: songs(&stems)
                .into_iter()
                .map(|frame| from_us + frame as u64 * FRAME_US)
                .collect(),
        },
    })
}

/// Every 10 ms of the split sound: the effects' level and the music's (dBFS), and the music's
/// energy in [`BANDS`] bands.
struct Stems {
    effects: Vec<f32>,
    music: Vec<f32>,
    bands: Vec<[f32; BANDS]>,
}

/// The music's spectrum is read in this many bands, spaced evenly in pitch from 60 Hz to 16 kHz.
const BANDS: usize = 24;
const BAND_FFT: usize = 2048;

/// Band energies every [`FRAME`] samples of a stream, each over the [`BAND_FFT`] samples that
/// end there (the first ones padded with silence).
struct BandReader {
    fft: crate::dsp::fft::Fft,
    window: Vec<f32>,
    /// FFT bin each band starts at, and one past the last band.
    edges: [usize; BANDS + 1],
    held: Vec<f32>,
    frames: Vec<[f32; BANDS]>,
}

impl BandReader {
    fn new() -> Self {
        let edges = std::array::from_fn(|k| {
            let hz = 60.0 * (16_000f64 / 60.0).powf(k as f64 / BANDS as f64);
            (hz * BAND_FFT as f64 / RATE as f64).ceil() as usize
        });
        let window = (0..BAND_FFT)
            .map(|i| {
                (std::f32::consts::PI * i as f32 / BAND_FFT as f32)
                    .sin()
                    .powi(2)
            })
            .collect();
        BandReader {
            fft: crate::dsp::fft::Fft::new(BAND_FFT),
            window,
            edges,
            held: vec![0.0; BAND_FFT - FRAME],
            frames: Vec::new(),
        }
    }

    fn push(&mut self, sound: &[f32]) {
        use crate::dsp::fft::Complex;
        self.held.extend_from_slice(sound);
        let mut data = vec![Complex::default(); BAND_FFT];
        while self.held.len() >= BAND_FFT {
            for (d, (s, w)) in data.iter_mut().zip(self.held.iter().zip(&self.window)) {
                *d = Complex { re: s * w, im: 0.0 };
            }
            self.fft.process(&mut data, false);
            self.frames.push(std::array::from_fn(|k| {
                data[self.edges[k]..self.edges[k + 1].max(self.edges[k] + 1)]
                    .iter()
                    .map(|c| c.norm_sqr())
                    .sum()
            }));
            self.held.drain(..FRAME);
        }
    }
}

/// The level of each [`FRAME`] of `sound`, in dBFS.
fn levels_of(sound: &[f32]) -> impl Iterator<Item = f32> + '_ {
    sound.chunks_exact(FRAME).map(|frame| {
        let power = frame.iter().map(|s| s * s).sum::<f32>() / FRAME as f32;
        (10.0 * power.max(1e-12).log10()).max(QUIET_DB)
    })
}

/// Splits `sound` (f32 mono at 48 kHz). Each stretch the model reads fades into the next over
/// their shared half.
fn split_stems(
    sound: &mut dyn Read,
    model: &mut dyn SplitModel,
    stop: &dyn Fn() -> bool,
) -> Result<Stems, String> {
    let mut half = |into: &mut Vec<f32>| -> Result<usize, String> {
        let mut bytes = Vec::with_capacity(HALF * 4);
        sound
            .take(HALF as u64 * 4)
            .read_to_end(&mut bytes)
            .map_err(|e| format!("Couldn't read the sound: {e}"))?;
        into.extend(
            bytes
                .chunks_exact(4)
                .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])),
        );
        Ok(bytes.len() / 4)
    };
    let mut stems = Stems {
        effects: Vec::new(),
        music: Vec::new(),
        bands: Vec::new(),
    };
    let mut bands = BandReader::new();
    let mut input = Vec::with_capacity(CHUNK);
    let mut held = half(&mut input)?;
    let mut before: Option<(Vec<f32>, Vec<f32>)> = None;
    while held > 0 {
        if stop() {
            return Err("Stopped".into());
        }
        let next = half(&mut input)?;
        input.resize(CHUNK, 0.0);
        let (mut effects, mut music) = model.split(&input)?;
        if effects.len() != CHUNK || music.len() != CHUNK {
            return Err("The sound split model gave another length than it was given".into());
        }
        let after = (effects.split_off(HALF), music.split_off(HALF));
        if let Some((effects_before, music_before)) = &before {
            for (now, was) in [(&mut effects, effects_before), (&mut music, music_before)] {
                for (i, (now, was)) in now.iter_mut().zip(was).enumerate() {
                    let rise = (i as f32 / HALF as f32 * std::f32::consts::FRAC_PI_2)
                        .sin()
                        .powi(2);
                    *now = *now * rise + was * (1.0 - rise);
                }
            }
        }
        stems.effects.extend(levels_of(&effects[..held]));
        stems.music.extend(levels_of(&music[..held]));
        bands.push(&music[..held - held % FRAME]);
        before = Some(after);
        input.drain(..HALF);
        input.truncate(next);
        held = next;
    }
    stems.bands = bands.frames;
    Ok(stems)
}

/// Where effects start in their own levels.
fn starts(levels: &[f32], from_us: u64) -> Vec<Effect> {
    let mut found = Vec::new();
    let mut i = 5;
    while i < levels.len() {
        let mut before = levels[i.saturating_sub(BEFORE)..i].to_vec();
        before.sort_by(f32::total_cmp);
        let before = before[before.len() / 2];
        if levels[i] < before + RISE_DB || levels[i] < FLOOR_DB {
            i += 1;
            continue;
        }
        let ahead = &levels[i..(i + PEAK).min(levels.len())];
        let peak = (0..ahead.len())
            .max_by(|&a, &b| ahead[a].total_cmp(&ahead[b]))
            .unwrap_or(0);
        let lasts = levels[i..(i + LONGEST).min(levels.len())]
            .iter()
            .skip(peak)
            .take_while(|&&l| l > before + 3.0)
            .count();
        found.push(Effect {
            at_us: from_us + i as u64 * FRAME_US,
            peak_db: ahead[peak],
            length_us: (peak + lasts) as u64 * FRAME_US,
        });
        i += peak + GAP;
    }
    found
}

/// A song is compared over this many frames on each side of a moment (6 s).
const SONG_SIDE: usize = 600;
/// Moments are looked at this many frames apart (0.5 s).
const SONG_STEP: usize = 50;
/// The beat is looked for between these lags, in frames (200 down to 60 beats a minute).
const BEAT_LAGS: std::ops::RangeInclusive<usize> = 30..=100;
/// A side has a beat when its onsets repeat at the beat this strongly (autocorrelation, 0..1).
const BEAT_STRENGTH: f32 = 0.25;
/// Two beats differ when their lengths are this far apart, also as halves, thirds and doubles.
const BEAT_DIFFER: f32 = 0.05;
/// The music's sound (its spectrum's shape) changes this much (dB, mean over the bands) where
/// one song ends and another starts; inside three songs tried it reached 11.6 dB.
const SOUND_CHANGE_DB: f32 = 13.0;
/// The spectrum's shape is compared over this many moments on each side (3 s).
const SOUND_SIDE: usize = 6;
/// The music plays on both sides at least this loud (dBFS, median).
const MUSIC_FLOOR_DB: f32 = -50.0;
/// Two new songs are at least this many frames apart (4 s).
const SONG_GAP: usize = 400;
/// A change holds for this many moments in a row (1.5 s).
const SONG_HOLD: usize = 3;

/// The frames where a new song starts: on each side of a moment, the beat's length (the lag at
/// which the music's onsets repeat most) and the spectrum's shape. A new song has another beat,
/// or sounds very different, for [`SONG_HOLD`] moments in a row; the middle one is kept. Tried
/// on Kevin MacLeod and NCS songs: 12 of 20 joins of two songs at the same loudness found by
/// the beat, none inside the songs; split from under a voice, a join at 40 s was found at 41 s
/// (the middle of the run; the run's clearest moment is taken now).
fn songs(stems: &Stems) -> Vec<usize> {
    let n = stems.bands.len().min(stems.music.len());
    let onsets: Vec<f32> = (0..n)
        .map(|i| {
            if i == 0 {
                return 0.0;
            }
            let (now, was) = (&stems.bands[i], &stems.bands[i - 1]);
            now.iter()
                .zip(was)
                .map(|(a, b)| ((a + 1e-10).log10() - (b + 1e-10).log10()).max(0.0))
                .sum()
        })
        .collect();
    let shapes: Vec<[f32; BANDS]> = stems.bands[..n]
        .chunks_exact(SONG_STEP)
        .map(|frames| {
            let mut shape: [f32; BANDS] = std::array::from_fn(|k| {
                let power = frames.iter().map(|f| f[k]).sum::<f32>() / SONG_STEP as f32;
                10.0 * (power + 1e-10).log10()
            });
            let mean = shape.iter().sum::<f32>() / BANDS as f32;
            shape.iter_mut().for_each(|v| *v -= mean);
            shape
        })
        .collect();
    let side_steps = SOUND_SIDE;
    // Each moment, whether a new song starts there and, when the beats tell, how clearly: the
    // weaker side's beat strength, highest where neither side holds some of the other song.
    let mut flagged: Vec<(usize, bool, f32)> = Vec::new();
    let mut at = SONG_SIDE;
    while at + SONG_SIDE <= n {
        let (before, after) = (at - SONG_SIDE..at, at..at + SONG_SIDE);
        let playing = |r: std::ops::Range<usize>| {
            let mut l = stems.music[r].to_vec();
            l.sort_by(f32::total_cmp);
            l[l.len() / 2] >= MUSIC_FLOOR_DB
        };
        let mut clearly = 0.0;
        let new = playing(before.clone()) && playing(after.clone()) && {
            let (a, b) = (beat(&onsets[before]), beat(&onsets[after]));
            let beats_differ = match (a, b) {
                (Some(a), Some(b)) if differ(a.0, b.0) => {
                    clearly = a.1.min(b.1);
                    true
                }
                _ => false,
            };
            let step = at / SONG_STEP;
            beats_differ
                || (step >= side_steps
                    && step + side_steps <= shapes.len()
                    && sound_change(
                        &shapes[step - side_steps..step],
                        &shapes[step..step + side_steps],
                    ) >= SOUND_CHANGE_DB)
        };
        flagged.push((at, new, clearly));
        at += SONG_STEP;
    }
    let mut found = Vec::new();
    let mut run: Vec<(usize, f32)> = Vec::new();
    for (at, new, clearly) in flagged.into_iter().chain(std::iter::once((0, false, 0.0))) {
        if new {
            run.push((at, clearly));
        } else {
            if run.len() >= SONG_HOLD {
                let best = run.iter().max_by(|a, b| a.1.total_cmp(&b.1)).unwrap();
                let at = if best.1 > 0.0 {
                    best.0
                } else {
                    run[run.len() / 2].0
                };
                // One change heard twice, a moment apart, is one new song.
                if found
                    .last()
                    .is_none_or(|&last: &usize| at - last >= SONG_GAP)
                {
                    found.push(at);
                }
            }
            run.clear();
        }
    }
    found
}

/// The beat's length in frames: the lag in [`BEAT_LAGS`] where `onsets` repeat most, and how
/// strongly, when that is [`BEAT_STRENGTH`] or more of their own energy.
fn beat(onsets: &[f32]) -> Option<(usize, f32)> {
    let mean = onsets.iter().sum::<f32>() / onsets.len().max(1) as f32;
    let o: Vec<f32> = onsets.iter().map(|v| v - mean).collect();
    let energy: f32 = o.iter().map(|v| v * v).sum();
    if energy <= 0.0 {
        return None;
    }
    let (lag, strength) = BEAT_LAGS
        .filter(|&lag| lag < o.len())
        .map(|lag| {
            let c: f32 = o[lag..].iter().zip(&o).map(|(a, b)| a * b).sum();
            (lag, c / energy)
        })
        .max_by(|a, b| a.1.total_cmp(&b.1))?;
    (strength >= BEAT_STRENGTH).then_some((lag, strength))
}

/// Whether two beat lengths belong to different songs: apart, also as a half, third, two
/// thirds or double of each other (the same beat counted another way).
fn differ(a: usize, b: usize) -> bool {
    let ratio = a.max(b) as f32 / a.min(b) as f32;
    [1.0, 1.5, 2.0, 3.0]
        .iter()
        .all(|k| (ratio - k).abs() / k > BEAT_DIFFER)
}

/// How far the spectrum's shape moved: the mean over the bands of the two sides' means.
fn sound_change(before: &[[f32; BANDS]], after: &[[f32; BANDS]]) -> f32 {
    let mean = |side: &[[f32; BANDS]], k: usize| {
        side.iter().map(|s| s[k]).sum::<f32>() / side.len() as f32
    };
    (0..BANDS)
        .map(|k| (mean(before, k) - mean(after, k)).abs())
        .sum::<f32>()
        / BANDS as f32
}

/// What [`kept`] saves beside a researched video.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Kept {
    from_us: u64,
    to_us: u64,
    split: Split,
}

/// The split of `video` from `from_us` to `to_us`, kept in `file` so the same part is not
/// split twice.
pub fn kept(
    file: &Path,
    video: &Path,
    from_us: u64,
    to_us: u64,
    model: &dyn Fn() -> Result<Box<dyn SplitModel>, String>,
    stop: &dyn Fn() -> bool,
) -> Result<Split, String> {
    let had: Option<Kept> = std::fs::read(file)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok());
    if let Some(had) = had.filter(|k| k.from_us <= from_us && to_us <= k.to_us) {
        let skip = ((from_us - had.from_us) / MUSIC_FRAME_US) as usize;
        let take = (to_us - from_us).div_ceil(MUSIC_FRAME_US) as usize;
        let within = |t: &u64| *t >= from_us && *t < to_us;
        return Ok(Split {
            effects: had
                .split
                .effects
                .into_iter()
                .filter(|e| within(&e.at_us))
                .collect(),
            music: Music {
                levels: had
                    .split
                    .music
                    .levels
                    .into_iter()
                    .skip(skip)
                    .take(take)
                    .collect(),
                songs: had.split.music.songs.into_iter().filter(within).collect(),
            },
        });
    }
    let split = find(video, from_us, to_us, model()?.as_mut(), stop)?;
    let keep = Kept {
        from_us,
        to_us,
        split,
    };
    let json = serde_json::to_vec(&keep).map_err(|e| e.to_string())?;
    crate::files::write_durable(file, &json)?;
    Ok(keep.split)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Gives back what it gets as effects, or silence where the sound is under half scale, and
    /// all of it as music.
    struct Loud;
    impl SplitModel for Loud {
        fn split(&mut self, sound: &[f32]) -> Result<(Vec<f32>, Vec<f32>), String> {
            let effects = sound
                .iter()
                .map(|s| if s.abs() < 0.5 { 0.0 } else { *s })
                .collect();
            Ok((effects, sound.to_vec()))
        }
    }

    fn sound(secs: f64, at: impl Fn(f64) -> f32) -> Vec<u8> {
        (0..(secs * RATE as f64) as usize)
            .flat_map(|i| at(i as f64 / RATE as f64).to_le_bytes())
            .collect()
    }

    #[test]
    fn effects_are_found_across_the_stretches_the_model_reads() {
        // A quiet steady sound with loud bursts, one of them where two stretches meet, and an
        // end that fills no stretch.
        let bursts = [1.0, 3.95, 9.0, 13.2];
        let bytes = sound(13.7, |t| {
            if bursts.iter().any(|b| (*b..b + 0.2).contains(&t)) {
                0.8
            } else {
                0.1
            }
        });
        let stems = split_stems(&mut &bytes[..], &mut Loud, &|| false).unwrap();
        let levels = stems.effects;
        assert_eq!(levels.len(), 1370);
        assert_eq!((stems.music.len(), stems.bands.len()), (1370, 1370));
        let found = starts(&levels, 2_000_000);
        let at: Vec<u64> = found.iter().map(|e| e.at_us).collect();
        assert_eq!(at, [3_000_000, 5_950_000, 11_000_000, 15_200_000]);
        assert!(found.iter().all(|e| e.length_us == 200_000), "{found:?}");
        assert!((found[1].peak_db - 20.0 * 0.8f32.log10()).abs() < 0.1);
        assert!(split_stems(&mut &bytes[..], &mut Loud, &|| true).is_err());
        assert!(split_stems(&mut &[][..], &mut Loud, &|| false)
            .unwrap()
            .effects
            .is_empty());
    }

    #[test]
    fn a_steady_or_slowly_rising_sound_starts_nothing() {
        let steady = vec![-20.0; 300];
        assert_eq!(starts(&steady, 0), []);
        let rising: Vec<f32> = (0..300).map(|i| -60.0 + i as f32 * 0.15).collect();
        assert_eq!(starts(&rising, 0), []);
        assert_eq!(starts(&[-20.0; 3], 0), []);
    }

    /// Reads a few bytes at a time, so parts cross the reads.
    struct Slow<'a>(&'a [u8]);
    impl Read for Slow<'_> {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            let n = self.0.len().min(7).min(buf.len());
            buf[..n].copy_from_slice(&self.0[..n]);
            self.0 = &self.0[n..];
            Ok(n)
        }
    }

    #[test]
    fn the_wanted_parts_are_kept_in_their_order() {
        let source: Vec<u8> = (0..100).collect();
        let parts = [(60, 20), (5, 3), (5, 3), (0, 1), (90, 10)];
        let (kept, bytes, hash) = pick(&mut Slow(&source), &parts, &|_| Ok(())).unwrap();
        let want: Vec<u8> = parts
            .iter()
            .flat_map(|&(a, n)| source[a as usize..a as usize + n].to_vec())
            .collect();
        assert_eq!((kept, bytes), (want, 100));
        assert_eq!(hash, hex(&Sha256::digest(&source)));
        assert!(pick(&mut Slow(&source), &parts, &|_| Err("Stopped".into())).is_err());
    }

    #[test]
    fn the_ranges_are_the_weights_the_graph_names() {
        for part in &PARTS {
            let ranges = part.ranges();
            assert_eq!(ranges.iter().map(|r| r.1 as u64).sum::<u64>(), part.bytes);
            assert!(ranges.iter().all(|r| r.0 + r.1 as u64 <= SOURCE_BYTES));
            let name = part.file.as_bytes();
            assert!(
                GRAPH.windows(name.len()).any(|w| w == name),
                "{}",
                part.file
            );
        }
        for output in ["effects", "music"] {
            assert!(GRAPH.windows(output.len()).any(|w| w == output.as_bytes()));
        }
    }

    #[test]
    fn a_part_split_before_is_not_split_again() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("effects.json");
        let effect = |at_us| Effect {
            at_us,
            peak_db: -10.0,
            length_us: 100_000,
        };
        // The music's level every 20 ms: its index in tenths of a dB.
        let kept_before = Kept {
            from_us: 0,
            to_us: 10_000_000,
            split: Split {
                effects: vec![effect(1_000_000), effect(6_000_000)],
                music: Music {
                    levels: (0..500).map(|i| -(i as f32) / 10.0).collect(),
                    songs: vec![2_000_000, 7_000_000],
                },
            },
        };
        std::fs::write(&file, serde_json::to_vec(&kept_before).unwrap()).unwrap();
        let none = || Err("asked for the model".to_string());
        let read = |from, to| kept(&file, Path::new("none"), from, to, &none, &|| false);
        let part = read(5_000_000, 10_000_000).unwrap();
        assert_eq!(part.effects, [effect(6_000_000)]);
        assert_eq!(part.music.songs, [7_000_000]);
        assert_eq!(part.music.levels.len(), 250);
        assert_eq!(part.music.levels[0], -25.0);
        assert_eq!(
            read(5_000_000, 11_000_000).unwrap_err(),
            "asked for the model"
        );
    }

    /// A beat of clicks over a steady tone, `beat_s` apart, from `from` to `to` seconds.
    fn beat_track(secs: f64, parts: &[(f64, f64, f64)]) -> Vec<u8> {
        sound(secs, |t| {
            let pad = 0.05 * (2.0 * std::f64::consts::PI * 220.0 * t).sin();
            let click = parts
                .iter()
                .find(|(from, to, _)| (*from..*to).contains(&t))
                .map_or(0.0, |(from, _, beat)| {
                    let since = (t - from) % beat;
                    if since < 0.03 {
                        0.3 * (2.0 * std::f64::consts::PI * 1000.0 * t).sin() * (1.0 - since / 0.03)
                    } else {
                        0.0
                    }
                });
            (pad + click) as f32
        })
    }

    #[test]
    fn a_new_song_as_loud_as_the_old_one_is_found_by_its_beat() {
        // 120 beats a minute for 15 s, then 90 at the same level for 15 s.
        let bytes = beat_track(30.0, &[(0.0, 15.0, 0.5), (15.0, 30.0, 2.0 / 3.0)]);
        let stems = split_stems(&mut &bytes[..], &mut Loud, &|| false).unwrap();
        let found = songs(&stems);
        assert_eq!(found.len(), 1, "{found:?}");
        assert!((1_400..=1_600).contains(&found[0]), "{found:?}");
        // One beat all through, or the same beat counted at twice the speed: no new song.
        let same = beat_track(30.0, &[(0.0, 30.0, 0.5)]);
        let stems = split_stems(&mut &same[..], &mut Loud, &|| false).unwrap();
        assert_eq!(songs(&stems), Vec::<usize>::new());
        let doubled = beat_track(30.0, &[(0.0, 15.0, 0.5), (15.0, 30.0, 0.25)]);
        let stems = split_stems(&mut &doubled[..], &mut Loud, &|| false).unwrap();
        assert_eq!(songs(&stems), Vec::<usize>::new());
    }

    #[test]
    fn beats_differ_unless_one_counts_the_other_another_way() {
        assert!(differ(50, 67));
        assert!(!differ(50, 51));
        assert!(!differ(50, 100));
        assert!(!differ(40, 60));
        assert!(!differ(30, 91));
        let clicks: Vec<f32> = (0..600)
            .map(|i| if i % 50 == 0 { 1.0 } else { 0.0 })
            .collect();
        assert_eq!(beat(&clicks).map(|b| b.0), Some(50));
        assert_eq!(beat(&[0.0; 600]), None);
    }

    #[test]
    fn the_music_level_is_kept_every_20_ms() {
        let bytes = sound(9.0, |t| if t < 4.5 { 0.1 } else { 0.01 });
        let mut model = Loud;
        let stems = split_stems(&mut &bytes[..], &mut model, &|| false).unwrap();
        assert_eq!(stems.music.len(), 900);
        assert!((stems.music[10] - 20.0 * 0.1f32.log10()).abs() < 0.1);
    }

    /// `AEROEDITS_SPLIT_WAVS` (files, `;` between them): each one's effects and music, as
    /// `<file>.split.json`. `AEROEDITS_SPLIT_DOWNLOAD=1` downloads the model first.
    #[test]
    #[ignore]
    fn split_probe() {
        let Ok(files) = std::env::var("AEROEDITS_SPLIT_WAVS") else {
            return;
        };
        let dir = default_model_dir();
        if std::env::var("AEROEDITS_SPLIT_DOWNLOAD").is_ok() {
            let started = std::time::Instant::now();
            download(&dir, &|_| {}, &|| false).unwrap();
            eprintln!("downloaded in {:.0} s", started.elapsed().as_secs_f64());
        }
        eprintln!("GPU: {:?}", crate::cuda::load());
        let mut model = load(&dir).unwrap();
        for file in files.split(';') {
            let started = std::time::Instant::now();
            let path = Path::new(file);
            let found = find(path, 0, 600_000_000, model.as_mut(), &|| false).unwrap();
            eprintln!(
                "{file}: {} effects, new songs at {:?}, in {:.1} s",
                found.effects.len(),
                found.music.songs,
                started.elapsed().as_secs_f64()
            );
            std::fs::write(
                format!("{file}.split.json"),
                serde_json::to_vec(&found).unwrap(),
            )
            .unwrap();
        }
    }
}
