//! Non-destructive speech cleanup: mouth-click repair, the voice chain (SND-7: high-pass,
//! compressor, de-esser) and noise removal by model (SND-5 RNNoise, SND-9 DeepFilterNet3).
//! Original PCM remains the transcript source. Whole source files are cleaned once, so seeks,
//! cut order and read sizes cannot change the result. Temporary WAVs are owned by the cache and any mixers still
//! reading them; loudness and the other analyses read the cleaned copy. Each noise model's own
//! output is kept in the project (`cache/noise`, SND-5 9 Dec), so switching models, going back
//! to one, changing the amount or opening the project again only mixes it back.
use super::audio::Lane;
use crate::project::{audio::AudioSettings, pcm::PcmReader, reader::safe_path};
use crate::tied::Tied;
use parking_lot::Mutex;
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{Arc, OnceLock},
    time::SystemTime,
};

/// What is done to a speech file, in this order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Recipe {
    /// Mouth-click repair strength (1 to 100).
    pub clicks: Option<u8>,
    /// High-pass, compressor and de-esser.
    pub chain: bool,
    /// A noise model, pushing noise down by this many tenths of a dB at most.
    pub neural_tenth_db: Option<u32>,
    /// That model is DeepFilterNet3 rather than RNNoise.
    pub deep: bool,
}

impl Recipe {
    /// What `settings` does to `lane`, or `None` for nothing.
    pub fn for_lane(settings: &AudioSettings, lane: &Lane) -> Option<Self> {
        let neural = settings
            .noise_model
            .is_model()
            .then(|| settings.lane_denoise_db(&lane.id, lane.speech))
            .flatten()
            .map(|db| (db * 10.0).round() as u32);
        let recipe = Self {
            clicks: (lane.speech && settings.mouth_clicks).then_some(settings.mouth_click_strength),
            chain: lane.speech && settings.voice_chain,
            neural_tenth_db: neural,
            deep: neural.is_some()
                && settings.noise_model == crate::project::audio::NoiseModel::DeepFilter,
        };
        (recipe.clicks.is_some() || recipe.chain || recipe.neural_tenth_db.is_some())
            .then_some(recipe)
    }

    fn filters(&self) -> Vec<String> {
        let mut filters = Vec::new();
        if let Some(strength) = self.clicks {
            // Higher threshold is more conservative. Overlap-save leaves unrepaired samples
            // alone.
            let threshold = 12.0 - f64::from(strength) * 0.10;
            filters.push(format!("adeclick=t={threshold:.2}:m=s"));
        }
        if self.chain {
            filters.extend(VOICE_CHAIN.iter().map(|f| f.to_string()));
        }
        filters
    }
}

/// Rumble under 80 Hz goes; peaks over -20 dBFS are pressed 3:1 (the leveller and
/// loudness normalization still set the level afterwards); sibilance is softened.
const VOICE_CHAIN: [&str; 3] = [
    "highpass=f=80:poles=2",
    "acompressor=threshold=0.1:ratio=3:attack=8:release=120:knee=2.8",
    "deesser=i=0.4:m=0.5:f=0.5",
];
/// RNNoise works on 48 kHz audio in 10 ms frames and answers one frame late.
const NEURAL_RATE: u32 = 48_000;

type Key = (PathBuf, u64, Option<SystemTime>, Recipe);
/// Where each model's output is kept, under the project folder.
pub const MODEL_OUTPUT_DIR: &str = "cache/noise";
pub type CleanFiles = HashMap<(String, String), Arc<CleanFile>>;
pub struct CleanFile {
    path: tempfile::TempPath,
    bytes: u64,
}
impl CleanFile {
    pub fn path(&self) -> &Path {
        &self.path
    }
}

// Serializes preparation to avoid duplicate expensive jobs on playback/export threads.
// Eviction drops cache ownership only; active mixers retain their temporary files.
#[derive(Default)]
struct Cache {
    entries: Vec<(Key, Arc<CleanFile>)>,
}
const CACHE_BYTES: u64 = 2 * 1024 * 1024 * 1024;
static CACHE: OnceLock<Mutex<Cache>> = OnceLock::new();

/// Called only on application exit. Static caches are not dropped automatically by Rust.
pub fn shutdown() {
    if let Some(cache) = CACHE.get() {
        for (_, clean) in cache.lock().entries.drain(..) {
            let _ = std::fs::remove_file(clean.path());
        }
    }
}

/// One file with what is done to it, as it is on disk now.
fn key_of(path: &Path, recipe: Recipe) -> Result<Key, String> {
    let metadata = std::fs::metadata(path).map_err(|e| e.to_string())?;
    Ok((
        path.to_path_buf(),
        metadata.len(),
        metadata.modified().ok(),
        recipe,
    ))
}

/// What the cleaned voice files are called in the system's temporary folder.
const TEMP_PREFIX: &str = "aeroedits-voice-";
/// A cleaned voice file older than this is left over from a copy of the app that ended
/// without tidying up (`serve`, `render`, the tests, a forced close).
const LEFTOVER_AGE: std::time::Duration = std::time::Duration::from_secs(2 * 24 * 3600);

/// Deletes the cleaned voice files in `dir` older than [`LEFTOVER_AGE`]: 861 files, 3.8 GB, had
/// gathered in a week (25 Dec). Another copy of the app still running then makes again any it
/// finds gone ([`held`]). Returns how many went.
fn clear_leftovers(dir: &Path, now: std::time::SystemTime) -> usize {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    entries
        .flatten()
        .filter(|e| {
            e.file_name().to_string_lossy().starts_with(TEMP_PREFIX)
                && e.metadata().is_ok_and(|m| {
                    m.is_file()
                        && m.modified().is_ok_and(|at| {
                            now.duration_since(at).is_ok_and(|age| age > LEFTOVER_AGE)
                        })
                })
        })
        .filter(|e| std::fs::remove_file(e.path()).is_ok())
        .count()
}

/// The cleaned copy of `key`, when it is there already.
fn held(key: &Key) -> Option<Arc<CleanFile>> {
    static TIDIED: std::sync::Once = std::sync::Once::new();
    TIDIED.call_once(|| {
        clear_leftovers(&std::env::temp_dir(), std::time::SystemTime::now());
    });
    let mut cache = CACHE.get_or_init(Default::default).lock();
    // One deleted by another copy of the app is made again.
    cache.entries.retain(|(_, f)| f.path().exists());
    if let Some(index) = cache.entries.iter().position(|(k, _)| k == key) {
        let entry = cache.entries.remove(index);
        let result = entry.1.clone();
        cache.entries.push(entry);
        return Some(result);
    }
    drop(cache);
    let last = &background().lock().last;
    last.iter().find(|(k, _)| k == key).map(|(_, f)| f.clone())
}

/// Between two steps of cleaning a file, told how far it is: true to stop there.
type Step<'a> = &'a (dyn Fn(f32) -> bool + Sync);
const STOPPED: &str = "Cleaning up the voice was stopped";

fn cached(key: Key, store: Option<&Path>, step: Step) -> Result<Arc<CleanFile>, String> {
    // One at a time: a second one wanting the same file finds it made. What is made already is
    // had without waiting.
    static WORK: Mutex<()> = Mutex::new(());
    if let Some(clean) = held(&key) {
        return Ok(clean);
    }
    let _work = WORK.lock();
    if let Some(clean) = held(&key) {
        return Ok(clean);
    }
    let clean = Arc::new(clean(&key.0, key.3, store, step)?);
    let mut cache = CACHE.get_or_init(Default::default).lock();
    while !cache.entries.is_empty()
        && cache.entries.iter().map(|(_, f)| f.bytes).sum::<u64>() + clean.bytes > CACHE_BYTES
    {
        cache.entries.remove(0);
    }
    cache.entries.push((key, clean.clone()));
    Ok(clean)
}

fn temp_wav(prefix: &str) -> Result<tempfile::TempPath, String> {
    Ok(tempfile::Builder::new()
        .prefix(prefix)
        .suffix(".wav")
        .tempfile()
        .map_err(|e| e.to_string())?
        .into_temp_path())
}

/// FFmpeg writes `input`'s first sound stream to `output` as 32-bit float WAV, through
/// `filters`, at `rate` when given.
fn ffmpeg_wav(
    input: &Path,
    output: &Path,
    filters: &[String],
    rate: Option<u32>,
) -> Result<(), String> {
    let mut command = Command::new(super::ffmpeg::ffmpeg_path()?);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000);
    }
    command
        .args(["-hide_banner", "-loglevel", "error", "-nostdin", "-y", "-i"])
        .arg(input)
        .args(["-map", "0:a:0", "-filter_threads", "2"]);
    let mut chain = filters.to_vec();
    if let Some(rate) = rate {
        chain.push(format!("aresample={rate}"));
    }
    if !chain.is_empty() {
        command.args(["-af", &chain.join(",")]);
    }
    let result = command
        .args(["-c:a", "pcm_f32le", "-f", "wav"])
        .arg(output)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output_tied()
        .map_err(|e| format!("Voice cleanup could not start: {e}"))?;
    if !result.status.success() {
        return Err(format!(
            "Voice cleanup failed: {}",
            String::from_utf8_lossy(&result.stderr).trim()
        ));
    }
    Ok(())
}

/// Where the model's output for `path` under `recipe` is kept in `store`: one file per source
/// file (its size and time), clean-up steps before the model, and model. Not the amount.
fn model_output_path(store: &Path, path: &Path, recipe: Recipe) -> Result<PathBuf, String> {
    use sha2::{Digest, Sha256};
    let metadata = std::fs::metadata(path).map_err(|e| e.to_string())?;
    let modified = metadata
        .modified()
        .ok()
        .and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_nanos());
    let mut hasher = Sha256::new();
    hasher.update(
        format!(
            "{}|{}|{modified}|{:?}|{}|{}",
            path.display(),
            metadata.len(),
            recipe.clicks,
            recipe.chain,
            if recipe.deep { "deepFilter" } else { "neural" }
        )
        .as_bytes(),
    );
    let hash = hasher.finalize();
    let name: String = hash[..12].iter().map(|b| format!("{b:02x}")).collect();
    Ok(store.join(format!("{name}.wav")))
}

/// The model's output for the 48 kHz `staged` input: read back from `store` when it was kept
/// there with as many frames, else made and kept.
fn model_output(
    path: &Path,
    staged: &Path,
    recipe: Recipe,
    store: Option<&Path>,
    step: Step,
) -> Result<Vec<f32>, String> {
    let info = PcmReader::open(staged)?.info().clone();
    let kept = store
        .map(|store| model_output_path(store, path, recipe))
        .transpose()?;
    if let Some(kept) = &kept {
        if let Ok(mut reader) = PcmReader::open(kept) {
            let k = reader.info().clone();
            if (k.sample_rate, k.channels, k.frame_count)
                == (info.sample_rate, info.channels, info.frame_count)
            {
                let mut wet = vec![0f32; info.frame_count as usize * info.channels as usize];
                let got = reader.read_frames(&mut wet, info.frame_count as usize)?;
                if got == info.frame_count as usize {
                    return Ok(wet);
                }
            }
        }
    }
    let wet = if recipe.deep {
        deep_filter(staged, step)?
    } else {
        neural(staged, step)?
    };
    if let Some(kept) = kept {
        // Written beside, then moved in, so a stopped write never reads back as whole.
        let _ = std::fs::create_dir_all(kept.parent().expect("in the store"));
        let part = kept.with_extension("part");
        if write_f32_wav(&part, info.sample_rate, info.channels, &wet).is_ok() {
            let _ = std::fs::rename(&part, &kept);
        }
        let _ = std::fs::remove_file(&part);
    }
    Ok(wet)
}

fn clean(
    path: &Path,
    recipe: Recipe,
    store: Option<&Path>,
    step: Step,
) -> Result<CleanFile, String> {
    if step(0.0) {
        return Err(STOPPED.into());
    }
    let original = PcmReader::open(path)?.info().clone();
    let output = temp_wav(TEMP_PREFIX)?;
    match recipe.neural_tenth_db {
        None => ffmpeg_wav(path, &output, &recipe.filters(), None)?,
        Some(tenths) => {
            let staged = temp_wav(&format!("{TEMP_PREFIX}in-"))?;
            ffmpeg_wav(path, &staged, &recipe.filters(), Some(NEURAL_RATE))?;
            let denoised = if original.sample_rate == NEURAL_RATE {
                output.to_path_buf()
            } else {
                temp_wav(&format!("{TEMP_PREFIX}48k-"))?
                    .keep()
                    .map_err(|e| e.to_string())?
            };
            let reduction_db = tenths as f32 / 10.0;
            let removed = model_output(path, &staged, recipe, store, step)
                .and_then(|wet| mix_back(&staged, &wet, &denoised, reduction_db));
            let result = removed.and_then(|()| {
                if original.sample_rate == NEURAL_RATE {
                    return Ok(());
                }
                // Back at the recording's own rate, frame for frame.
                let frames = original.frame_count;
                ffmpeg_wav(
                    &denoised,
                    &output,
                    &[
                        format!("aresample={}", original.sample_rate),
                        format!("apad=whole_len={frames}"),
                        format!("atrim=end_sample={frames}"),
                    ],
                    None,
                )
            });
            if denoised != output.to_path_buf() {
                let _ = std::fs::remove_file(&denoised);
            }
            result?;
        }
    }
    let cleaned = PcmReader::open(&output)?.info().clone();
    if original.sample_rate != cleaned.sample_rate
        || original.channels != cleaned.channels
        || original.frame_count != cleaned.frame_count
    {
        return Err(
            "Voice cleanup changed audio timing or channels; the original was preserved".into(),
        );
    }
    let bytes = std::fs::metadata(&output).map_err(|e| e.to_string())?.len();
    Ok(CleanFile {
        path: output,
        bytes,
    })
}

/// The model's output mixed back with the 48 kHz `input`, so noise falls by `reduction_db` at
/// most, written to `output`.
fn mix_back(input: &Path, wet: &[f32], output: &Path, reduction_db: f32) -> Result<(), String> {
    let mut reader = PcmReader::open(input)?;
    let info = reader.info().clone();
    let mut dry = vec![0f32; wet.len()];
    let got = reader.read_frames(&mut dry, info.frame_count as usize)?;
    dry.truncate(got * info.channels as usize);
    if dry.len() != wet.len() {
        return Err("Noise removal lost frames; the original was preserved".into());
    }
    let keep = 10f32.powf(-reduction_db / 20.0);
    let out: Vec<f32> = wet
        .iter()
        .zip(&dry)
        .map(|(wet, dry)| wet + (dry - wet) * keep)
        .collect();
    write_f32_wav(output, info.sample_rate, info.channels, &out)
}

/// RNNoise on each channel of 48 kHz `input`: its output, frame for frame.
fn neural(input: &Path, step: Step) -> Result<Vec<f32>, String> {
    use nnnoiseless::DenoiseState;
    const FRAME: usize = DenoiseState::FRAME_SIZE;
    let mut reader = PcmReader::open(input)?;
    let info = reader.info().clone();
    let channels = info.channels as usize;
    let frames = info.frame_count as usize;
    let mut samples = vec![0f32; frames * channels];
    let got = reader.read_frames(&mut samples, frames)?;
    samples.truncate(got * channels);
    let mut out = vec![0f32; samples.len()];
    for c in 0..channels {
        // One frame of silence after the end, so the last real frame comes out too.
        let mut mono: Vec<f32> = samples
            .iter()
            .skip(c)
            .step_by(channels)
            .map(|s| s * 32_768.0)
            .collect();
        mono.resize((got.div_ceil(FRAME) + 1) * FRAME, 0.0);
        let mut state = DenoiseState::new();
        let mut denoised = vec![0f32; mono.len()];
        let count = mono.len() / FRAME;
        for (i, (from, to)) in mono
            .chunks_exact(FRAME)
            .zip(denoised.chunks_exact_mut(FRAME))
            .enumerate()
        {
            // Every second of sound.
            if i % 100 == 0 && step((c as f32 + i as f32 / count as f32) / channels as f32) {
                return Err(STOPPED.into());
            }
            state.process_frame(to, from);
        }
        for i in 0..got {
            out[i * channels + c] = denoised[i + FRAME] / 32_768.0;
        }
    }
    Ok(out)
}

/// DeepFilterNet3 frames take this long to read the whole room again: each piece starts this
/// far before what it keeps.
const DEEP_WARM_UP_S: usize = 2;

/// DeepFilterNet3 on each channel of 48 kHz `input`: its output, frame for frame. The file is
/// cut into one piece per core; each piece warms up on the audio before it, so the joins are
/// not heard.
fn deep_filter(input: &Path, step: Step) -> Result<Vec<f32>, String> {
    use df::tract::{DfParams, DfTract, RuntimeParams};
    use ndarray_df::Array2;
    let mut reader = PcmReader::open(input)?;
    let info = reader.info().clone();
    let channels = info.channels as usize;
    let frames = info.frame_count as usize;
    let mut samples = vec![0f32; frames * channels];
    let got = reader.read_frames(&mut samples, frames)?;
    samples.truncate(got * channels);
    // A mono microphone saved as stereo: its channels differ by little more than the codec,
    // so the mid is cleaned once and both channels take it.
    let (models, source) = if channels == 2 && same_both_sides(&samples) {
        let mid = samples
            .chunks_exact(2)
            .map(|f| (f[0] + f[1]) / 2.0)
            .collect();
        (1, mid)
    } else {
        (channels, samples.clone())
    };
    let rate = NEURAL_RATE as usize;
    let cores = std::thread::available_parallelism().map_or(4, |n| n.get());
    // Pieces of at least 20 s: a model takes about a quarter of a second to load.
    let piece = got.div_ceil(cores.max(1)).max(20 * rate);
    let pieces: Vec<(usize, usize, usize)> = (0..models)
        .flat_map(|c| {
            (0..got)
                .step_by(piece.max(1))
                .map(move |start| (c, start, (start + piece).min(got)))
        })
        .collect();
    // Not all of the computer: the window and the preview go on beside it.
    let workers = (cores * 3 / 4).max(1);
    let next = std::sync::atomic::AtomicUsize::new(0);
    let whole = (got * models).max(1);
    let worked = std::sync::atomic::AtomicUsize::new(0);
    let done: Mutex<Vec<(usize, usize, Vec<f32>)>> = Mutex::new(Vec::new());
    let failed: Mutex<Option<String>> = Mutex::new(None);
    std::thread::scope(|scope| {
        for _ in 0..workers.min(pieces.len()) {
            scope.spawn(|| loop {
                let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let Some(&(c, start, end)) = pieces.get(i) else {
                    return;
                };
                if failed.lock().is_some() {
                    return;
                }
                // A new model per piece: its state cannot be reset.
                let mut model = match DfTract::new(DfParams::default(), &RuntimeParams::default()) {
                    Ok(model) => model,
                    Err(e) => {
                        *failed.lock() = Some(format!("DeepFilterNet could not start: {e}"));
                        return;
                    }
                };
                let hop = model.hop_size;
                // The STFT and the model's look-ahead: output sample i is input i - delay.
                let delay = model.fft_size - hop + model.lookahead * hop;
                let from = start.saturating_sub(DEEP_WARM_UP_S * rate);
                let mut mono: Vec<f32> = (from..(end + delay).min(got))
                    .map(|f| source[f * models + c])
                    .collect();
                mono.resize((end - from + delay).div_ceil(hop) * hop, 0.0);
                let mut wet = vec![0f32; mono.len()];
                for (i, (noisy, enhanced)) in mono
                    .chunks_exact(hop)
                    .zip(wet.chunks_exact_mut(hop))
                    .enumerate()
                {
                    // Every half second of sound.
                    if i % 50 == 0 {
                        let so_far =
                            worked.fetch_add(50 * hop, std::sync::atomic::Ordering::Relaxed);
                        if step((so_far as f32 / whole as f32).min(1.0)) {
                            *failed.lock() = Some(STOPPED.into());
                            return;
                        }
                    }
                    let noisy = Array2::from_shape_vec((1, hop), noisy.to_vec())
                        .expect("one hop of one channel");
                    let mut clean = Array2::<f32>::zeros((1, hop));
                    if let Err(e) = model.process(noisy.view(), clean.view_mut()) {
                        *failed.lock() = Some(format!("DeepFilterNet failed: {e}"));
                        return;
                    }
                    enhanced.copy_from_slice(clean.as_slice().expect("contiguous"));
                }
                let kept = wet[start - from + delay..end - from + delay].to_vec();
                done.lock().push((c, start, kept));
            });
        }
    });
    if let Some(error) = failed.into_inner() {
        return Err(error);
    }
    let mut out = vec![0f32; samples.len()];
    for (c, start, wet) in done.into_inner() {
        // Each channel the model's output stands for: one, or both for a shared mid.
        let sides = if models == channels {
            c..c + 1
        } else {
            0..channels
        };
        for (k, wet) in wet.into_iter().enumerate() {
            for side in sides.clone() {
                out[(start + k) * channels + side] = wet;
            }
        }
    }
    Ok(out)
}

/// The two channels of interleaved stereo `samples` differ by less than 30 dB under their
/// mid.
fn same_both_sides(samples: &[f32]) -> bool {
    let (mut mid, mut side) = (0f64, 0f64);
    for f in samples.chunks_exact(2) {
        mid += f64::from((f[0] + f[1]) / 2.0).powi(2);
        side += f64::from((f[0] - f[1]) / 2.0).powi(2);
    }
    mid > 0.0 && side < mid * 0.001
}

fn write_f32_wav(path: &Path, rate: u32, channels: u16, samples: &[f32]) -> Result<(), String> {
    use std::io::Write;
    let data = (samples.len() * 4) as u32;
    let mut bytes = Vec::with_capacity(44 + data as usize);
    bytes.extend_from_slice(b"RIFF");
    bytes.extend_from_slice(&(36 + data).to_le_bytes());
    bytes.extend_from_slice(b"WAVEfmt ");
    bytes.extend_from_slice(&16u32.to_le_bytes());
    bytes.extend_from_slice(&3u16.to_le_bytes()); // IEEE float
    bytes.extend_from_slice(&channels.to_le_bytes());
    bytes.extend_from_slice(&rate.to_le_bytes());
    bytes.extend_from_slice(&(rate * channels as u32 * 4).to_le_bytes());
    bytes.extend_from_slice(&(channels * 4).to_le_bytes());
    bytes.extend_from_slice(&32u16.to_le_bytes());
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&data.to_le_bytes());
    for s in samples {
        bytes.extend_from_slice(&s.to_le_bytes());
    }
    std::fs::File::create(path)
        .and_then(|mut f| f.write_all(&bytes))
        .map_err(|e| format!("{}: {e}", path.display()))
}

/// Every sound file `settings` cleans on `lanes`, with what is done to it.
fn needed(
    root: &Path,
    settings: &AudioSettings,
    lanes: &[Lane],
) -> Result<Vec<((String, String), Key)>, String> {
    settings.validate()?;
    let mut files: Vec<((String, String), Key)> = Vec::new();
    for lane in lanes {
        let Some(recipe) = Recipe::for_lane(settings, lane) else {
            continue;
        };
        for clip in &lane.clips {
            for segment in clip.segments.iter().filter(|s| {
                s.available && s.start_us < clip.in_us + clip.len && clip.in_us < s.end_us
            }) {
                let id = (lane.id.clone(), segment.relative_path.clone());
                if files.iter().any(|(other, _)| *other == id) {
                    continue;
                }
                let path = safe_path(root, &segment.relative_path)?;
                files.push((id, key_of(&path, recipe)?));
            }
        }
    }
    Ok(files)
}

/// Cleans every file of `keys`, saying how far it is on `job`, until it is stopped or `gone`.
fn make(
    root: &Path,
    keys: &[Key],
    job: &crate::jobs::Job,
    gone: &std::sync::atomic::AtomicBool,
) -> Result<Held, String> {
    let store = root.join(MODEL_OUTPUT_DIR);
    let count = keys.len() as f32;
    keys.iter()
        .enumerate()
        .map(|(i, key)| {
            let step = |share: f32| {
                job.progress((i as f32 + share) / count, None);
                job.stop_point_or(gone)
            };
            Ok((key.clone(), cached(key.clone(), Some(&store), &step)?))
        })
        .collect()
}

fn task() -> crate::jobs::Task {
    crate::jobs::Task::new(
        "voice",
        "Cleaning up your voice",
        "For the noise, voice and mouth-click settings under Audio. Until it is done you hear \
         the sound as recorded.",
    )
    .pausable()
}

/// The cleaned copies `lanes` play, made now where they are missing: for an export, and
/// whatever else must have them.
pub fn prepare(
    root: &Path,
    settings: &AudioSettings,
    lanes: &[Lane],
) -> Result<CleanFiles, String> {
    let needed = needed(root, settings, lanes)?;
    let missing: Vec<Key> = needed
        .iter()
        .filter(|(_, key)| held(key).is_none())
        .map(|(_, key)| key.clone())
        .collect();
    let mut made = Held::new();
    if !missing.is_empty() {
        // Paused by the user, but needed now.
        crate::jobs::resume("voice");
        let job = crate::jobs::start(task());
        let result = make(root, &missing, &job, &Default::default());
        made = result?;
    }
    let none: Step = &|_| false;
    needed
        .into_iter()
        .map(|(id, key)| {
            let clean = match made.iter().find(|(k, _)| *k == key) {
                Some((_, clean)) => clean.clone(),
                None => cached(key, Some(&root.join(MODEL_OUTPUT_DIR)), none)?,
            };
            Ok((id, clean))
        })
        .collect()
}

type Held = Vec<(Key, Arc<CleanFile>)>;

/// Cleaning for the preview (SND-16): a switch shows at once, the sound plays as recorded, and
/// the cleaned copies are made here, one set of files at a time; the newest wish counts.
#[derive(Default)]
struct Background {
    /// What to clean next.
    wanted: Option<(PathBuf, Vec<Key>)>,
    /// What is being cleaned, and the flag that ends it when it is no longer wanted.
    working: Option<(Vec<Key>, Arc<std::sync::atomic::AtomicBool>)>,
    /// What failed or was stopped: not tried again until the user says so or wants another.
    given_up: Option<Vec<Key>>,
    /// The copies made last, kept while they are wanted however large they are.
    last: Held,
}

fn background() -> &'static Mutex<Background> {
    static BACKGROUND: OnceLock<Mutex<Background>> = OnceLock::new();
    BACKGROUND.get_or_init(Default::default)
}

type Listener = Arc<dyn Fn() + Send + Sync>;
static LISTENER: Mutex<Option<Listener>> = Mutex::new(None);

/// Called when cleaned copies are ready to play, or the user wants them tried again.
pub fn set_listener(listener: Listener) {
    *LISTENER.lock() = Some(listener);
}

fn tell() {
    let listener = LISTENER.lock().clone();
    if let Some(listener) = listener {
        listener();
    }
}

/// The cleaned copies that are ready; the others are made in the background, and play as
/// recorded until then.
pub fn ready(root: &Path, settings: &AudioSettings, lanes: &[Lane]) -> Result<CleanFiles, String> {
    let mut files = CleanFiles::new();
    let mut missing = Vec::new();
    for (id, key) in needed(root, settings, lanes)? {
        match held(&key) {
            Some(clean) => {
                files.insert(id, clean);
            }
            None => missing.push(key),
        }
    }
    want(root, missing);
    Ok(files)
}

/// Has `keys` cleaned in the background, in place of what was wanted before.
fn want(root: &Path, keys: Vec<Key>) {
    use std::sync::atomic::Ordering;
    let mut state = background().lock();
    if state.given_up.as_ref() == Some(&keys) {
        return;
    }
    if let Some((working, stop)) = &state.working {
        if *working == keys {
            state.wanted = None;
            return;
        }
        // Another click since: what runs is for a setting that is gone.
        stop.store(true, Ordering::SeqCst);
    }
    state.given_up = None;
    state.wanted = (!keys.is_empty()).then(|| (root.to_path_buf(), keys));
    if state.wanted.is_none() || state.working.is_some() {
        return;
    }
    state.working = Some(Default::default());
    drop(state);
    let started = std::thread::Builder::new()
        .name("voice-clean-up".into())
        .spawn(work_in_background);
    if started.is_err() {
        background().lock().working = None;
    }
}

fn work_in_background() {
    use std::sync::atomic::Ordering;
    loop {
        let gone = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let (root, keys) = {
            let mut state = background().lock();
            let Some(next) = state.wanted.take() else {
                state.working = None;
                return;
            };
            state.working = Some((next.1.clone(), gone.clone()));
            next
        };
        let job = crate::jobs::start(task().again(|| {
            background().lock().given_up = None;
            tell();
        }));
        let result = make(&root, &keys, &job, &gone);
        if gone.load(Ordering::SeqCst) {
            // Not failed: something else is wanted now. What was made in full is kept.
            continue;
        }
        {
            let mut state = background().lock();
            match &result {
                Ok(made) => state.last = made.clone(),
                Err(_) => state.given_up = Some(keys),
            }
        }
        job.end(&result);
        if result.is_ok() {
            tell();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// SND-16: five quick clicks clean once, for the last of them; what can't be cleaned says so
    /// and is not tried over and over.
    #[test]
    fn leftover_voice_files_go_and_new_ones_and_others_stay() {
        let dir = tempfile::tempdir().unwrap();
        for name in [
            "aeroedits-voice-abc.wav",
            "aeroedits-voice-48k-def.wav",
            "other.wav",
        ] {
            std::fs::write(dir.path().join(name), b"x").unwrap();
        }
        let now = std::time::SystemTime::now();
        assert_eq!(clear_leftovers(dir.path(), now), 0);
        let later = now + LEFTOVER_AGE + std::time::Duration::from_secs(60);
        assert_eq!(clear_leftovers(dir.path(), later), 2);
        assert!(dir.path().join("other.wav").exists());
    }

    #[test]
    fn quick_clicks_clean_once_and_a_failure_waits_for_the_user() {
        use std::time::{Duration, Instant};
        if super::super::ffmpeg::ffmpeg_path().is_err() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("long.wav");
        noisy(&path, 48_000, 1, 48_000 * 40);
        let with = |tenths: u32, deep: bool| {
            let recipe = Recipe {
                clicks: None,
                chain: false,
                neural_tenth_db: Some(tenths),
                deep,
            };
            key_of(&path, recipe).unwrap()
        };
        let done = || {
            let started = Instant::now();
            while background().lock().working.is_some() {
                assert!(started.elapsed() < Duration::from_secs(120));
                std::thread::sleep(Duration::from_millis(20));
            }
        };
        let row = || crate::jobs::list().into_iter().find(|j| j.kind == "voice");
        let asked = Instant::now();
        for tenths in [100, 110, 120, 130] {
            want(dir.path(), vec![with(tenths, true)]);
        }
        let last = with(200, false);
        want(dir.path(), vec![last.clone()]);
        want(dir.path(), vec![last.clone()]);
        assert!(
            asked.elapsed() < Duration::from_millis(200),
            "asking never waits"
        );
        done();
        assert!(held(&last).is_some());
        for tenths in [100, 110, 120, 130] {
            assert!(
                held(&with(tenths, true)).is_none(),
                "{tenths} was left behind"
            );
        }
        // A file that is no sound.
        let broken = dir.path().join("broken.wav");
        std::fs::write(&broken, b"not a sound").unwrap();
        let key = key_of(&broken, last.3).unwrap();
        want(dir.path(), vec![key.clone()]);
        done();
        let seen = row().unwrap();
        assert_eq!(seen.state, crate::jobs::State::Failed);
        assert!(seen.detail.is_some() && seen.can_retry);
        want(dir.path(), vec![key.clone()]);
        assert!(
            background().lock().working.is_none(),
            "not tried again by itself"
        );
        crate::jobs::ask(seen.id, crate::jobs::Ask::Again).unwrap();
        assert!(background().lock().given_up.is_none());
    }

    /// SND-5: each model's output is kept in the project, so a second model, the first again
    /// and another amount never run a model twice; a changed source file runs it again.
    #[test]
    fn each_models_output_is_kept_and_mixed_back_without_running_it_again() {
        if super::super::ffmpeg::ffmpeg_path().is_err() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let store = dir.path().join(MODEL_OUTPUT_DIR);
        let path = dir.path().join("hiss.wav");
        noisy(&path, 44_100, 1, 44_100);
        let at = |deep: bool, tenths: u32| Recipe {
            clicks: None,
            chain: false,
            neural_tenth_db: Some(tenths),
            deep,
        };
        let kept = |recipe| model_output_path(&store, &path, recipe).unwrap();
        let light = clean(&path, at(false, 300), Some(&store), &|_| false).unwrap();
        assert!(kept(at(false, 300)).is_file());
        // The amount is not part of the key: one file for every amount of one model.
        assert_eq!(kept(at(false, 300)), kept(at(false, 120)));
        let deep = clean(&path, at(true, 300), Some(&store), &|_| false).unwrap();
        assert_ne!(kept(at(true, 300)), kept(at(false, 300)));
        assert_eq!(std::fs::read_dir(&store).unwrap().count(), 2);
        // Back to the first model, from its kept output: the same sound.
        let wet_before = std::fs::metadata(kept(at(false, 300)))
            .unwrap()
            .modified()
            .unwrap();
        let again = clean(&path, at(false, 300), Some(&store), &|_| false).unwrap();
        assert_eq!(
            std::fs::read(again.path()).unwrap(),
            std::fs::read(light.path()).unwrap()
        );
        assert_eq!(
            std::fs::metadata(kept(at(false, 300)))
                .unwrap()
                .modified()
                .unwrap(),
            wet_before,
            "the model ran again"
        );
        // Another amount mixes the kept output back at that amount: more noise left in.
        let less = clean(&path, at(false, 60), Some(&store), &|_| false).unwrap();
        assert!(rms(less.path(), 0.15, 0.35) > rms(light.path(), 0.15, 0.35));
        assert_eq!(std::fs::read_dir(&store).unwrap().count(), 2);
        drop(deep);
        // A changed recording is a new file in the store.
        std::thread::sleep(std::time::Duration::from_millis(20));
        noisy(&path, 44_100, 1, 44_000);
        assert_ne!(kept(at(false, 300)), kept(at(true, 300)));
        clean(&path, at(false, 300), Some(&store), &|_| false).unwrap();
        assert_eq!(std::fs::read_dir(&store).unwrap().count(), 3);
    }

    #[test]
    fn mouth_click_repair_preserves_stereo_and_partial_tail() {
        if super::super::ffmpeg::ffmpeg_path().is_err() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("stereo.wav");
        // Non-window-aligned length, an impulse on the left, clean silence on the right.
        let mut samples = vec![0i16; 48_123 * 2];
        samples[24_000 * 2] = 25_000;
        std::fs::write(
            &path,
            crate::fixtures::generate_pcm16_wav(48_000, 2, &samples),
        )
        .unwrap();
        let clicks = Recipe {
            clicks: Some(75),
            chain: false,
            neural_tenth_db: None,
            deep: false,
        };
        let clean = cached(key_of(&path, clicks).unwrap(), None, &|_| false).unwrap();
        assert!(Arc::ptr_eq(
            &clean,
            &cached(key_of(&path, clicks).unwrap(), None, &|_| false).unwrap()
        ));
        let mut reader = PcmReader::open(clean.path()).unwrap();
        assert_eq!(reader.info().frame_count, 48_123);
        assert_eq!(reader.info().channels, 2);
        let mut output = vec![0f32; samples.len()];
        assert_eq!(reader.read_frames(&mut output, 48_123).unwrap(), 48_123);
        assert!(output.chunks_exact(2).all(|frame| frame[1] == 0.0));
        assert!(output[48_000].abs() < 0.1);
        // Tiny files cannot fill the filter's analysis window; they still keep every frame.
        std::fs::write(
            &path,
            crate::fixtures::generate_pcm16_wav(48_000, 2, &samples[..74]),
        )
        .unwrap();
        let short = cached(key_of(&path, clicks).unwrap(), None, &|_| false).unwrap();
        assert!(!Arc::ptr_eq(&clean, &short));
        assert_eq!(
            PcmReader::open(short.path()).unwrap().info().frame_count,
            37
        );
    }

    /// Hiss everywhere, a tone burst in the middle, at `rate`.
    fn noisy(path: &Path, rate: u32, channels: u16, frames: usize) {
        let mut seed = 12345u32;
        let mut samples = Vec::with_capacity(frames * channels as usize);
        for i in 0..frames {
            let t = i as f32 / rate as f32;
            let tone = if (0.4..0.7).contains(&t) {
                (t * 2.0 * std::f32::consts::PI * 220.0).sin() * 8_000.0
            } else {
                0.0
            };
            for _ in 0..channels {
                seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
                let hiss = ((seed >> 16) as f32 / 32_768.0 - 1.0) * 1_500.0;
                samples.push((tone + hiss) as i16);
            }
        }
        std::fs::write(
            path,
            crate::fixtures::generate_pcm16_wav(rate, channels, &samples),
        )
        .unwrap();
    }

    fn first_channel(path: &Path) -> Vec<f32> {
        let mut reader = PcmReader::open(path).unwrap();
        let info = reader.info().clone();
        let c = info.channels as usize;
        let mut all = vec![0f32; info.frame_count as usize * c];
        let got = reader
            .read_frames(&mut all, info.frame_count as usize)
            .unwrap();
        all.iter().take(got * c).step_by(c).copied().collect()
    }

    fn rms(path: &Path, from: f32, to: f32) -> f32 {
        let mut reader = PcmReader::open(path).unwrap();
        let info = reader.info().clone();
        let mut all = vec![0f32; info.frame_count as usize * info.channels as usize];
        let got = reader
            .read_frames(&mut all, info.frame_count as usize)
            .unwrap();
        let c = info.channels as usize;
        let (a, b) = (
            (from * info.sample_rate as f32) as usize * c,
            ((to * info.sample_rate as f32) as usize * c).min(got * c),
        );
        (all[a..b].iter().map(|s| s * s).sum::<f32>() / (b - a) as f32).sqrt()
    }

    #[test]
    fn neural_noise_removal_takes_hiss_out_and_keeps_every_frame() {
        if super::super::ffmpeg::ffmpeg_path().is_err() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        for (rate, channels, frames) in [(48_000, 2, 48_123), (44_100, 1, 44_100)] {
            let path = dir.path().join(format!("hiss-{rate}.wav"));
            noisy(&path, rate, channels, frames);
            let recipe = Recipe {
                clicks: None,
                chain: false,
                neural_tenth_db: Some(300),
                deep: false,
            };
            let clean = cached(key_of(&path, recipe).unwrap(), None, &|_| false).unwrap();
            let info = PcmReader::open(clean.path()).unwrap().info().clone();
            assert_eq!(
                (info.sample_rate, info.channels, info.frame_count),
                (rate, channels, frames as u64)
            );
            let hiss_before = rms(&path, 0.15, 0.35);
            let hiss_after = rms(clean.path(), 0.15, 0.35);
            assert!(
                hiss_after < hiss_before * 0.5,
                "{rate}: hiss {hiss_before} -> {hiss_after}"
            );
            // The tone stays, in place (RNNoise's frame of delay is taken back).
            let tone_before = rms(&path, 0.45, 0.65);
            let tone_after = rms(clean.path(), 0.45, 0.65);
            assert!(
                tone_after > tone_before * 0.5,
                "{rate}: tone {tone_before} -> {tone_after}"
            );
            assert!(
                rms(clean.path(), 0.39, 0.4) < tone_after * 0.5,
                "{rate}: tone came early"
            );
        }
    }

    /// Speech from FFmpeg's flite under white noise, where that build has flite: a tone is
    /// not speech, and DeepFilterNet3 may take a steady one out as noise.
    #[test]
    fn deep_filter_takes_hiss_out_keeps_speech_and_joins_its_pieces() {
        let Ok(ffmpeg) = super::super::ffmpeg::ffmpeg_path() else {
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        // 50 s is cut into pieces of at least 20 s, so the second file has joins.
        for (rate, channels, seconds) in [(48_000, 2, 4), (44_100, 1, 50)] {
            let path = dir.path().join(format!("noisy-{rate}.wav"));
            let voice = dir.path().join(format!("voice-{rate}.wav"));
            // The same speech with and without the noise.
            for (out, noise) in [(&path, 0.03), (&voice, 0.0)] {
                let made = Command::new(&ffmpeg)
                    .args(["-v", "error", "-y", "-f", "lavfi", "-i"])
                    .arg("flite=text='Noise removal keeps every word of this sentence.':voice=slt")
                    .args(["-f", "lavfi", "-i"])
                    .arg(format!("anoisesrc=c=white:a={noise}:d={seconds}:r={rate}"))
                    .arg("-filter_complex")
                    .arg(format!(
                        "[0]aresample={rate},adelay=500,apad[s];[s][1]amix=inputs=2:duration=shortest:normalize=0"
                    ))
                    .args(["-ac", &channels.to_string(), "-c:a", "pcm_s16le"])
                    .arg(out)
                    .output();
                if !made.is_ok_and(|o| o.status.success()) {
                    return; // No flite in this FFmpeg.
                }
            }
            let frames = PcmReader::open(&path).unwrap().info().frame_count;
            let recipe = Recipe {
                clicks: None,
                chain: false,
                neural_tenth_db: Some(300),
                deep: true,
            };
            let clean = cached(key_of(&path, recipe).unwrap(), None, &|_| false).unwrap();
            let info = PcmReader::open(clean.path()).unwrap().info().clone();
            assert_eq!(
                (info.sample_rate, info.channels as u32, info.frame_count),
                (rate, channels, frames)
            );
            let hiss_before = rms(&path, 0.05, 0.45);
            let hiss_after = rms(clean.path(), 0.05, 0.45);
            assert!(
                hiss_after < hiss_before * 0.3,
                "{rate}: hiss {hiss_before} -> {hiss_after}"
            );
            // The words keep their shape and their place: the model's delay is taken back.
            // (Their level may fall a few dB; loudness is set after.)
            let (said, cleaned) = (first_channel(&voice), first_channel(clean.path()));
            let span = (rate as usize * 6 / 10)..(rate as usize * 26 / 10);
            let (a, b) = (&said[span.clone()], &cleaned[span]);
            let dot: f32 = a.iter().zip(b).map(|(x, y)| x * y).sum();
            let energy = |v: &[f32]| v.iter().map(|x| x * x).sum::<f32>().sqrt();
            let likeness = dot / (energy(a) * energy(b));
            assert!(likeness > 0.9, "{rate}: speech likeness {likeness}");
            assert!(energy(b) > energy(a) * 0.3, "{rate}: speech mostly gone");
            if seconds > 40 {
                // At the joins no burst of hiss comes back.
                for (from, to) in [(19.9, 20.1), (39.9, 40.1)] {
                    let after = rms(clean.path(), from, to);
                    assert!(after < hiss_before * 0.3, "join at {from}: {after}");
                }
            }
        }
    }

    #[test]
    fn a_mono_mic_saved_as_stereo_is_cleaned_once() {
        let tone = |i: usize| (i as f32 * 0.05).sin() * 0.3;
        let same: Vec<f32> = (0..4_800).flat_map(|i| [tone(i), tone(i) + 1e-4]).collect();
        let apart: Vec<f32> = (0..4_800).flat_map(|i| [tone(i), tone(i + 40)]).collect();
        assert!(same_both_sides(&same));
        assert!(!same_both_sides(&apart));
        assert!(!same_both_sides(&[0.0; 8]), "silence");
    }

    #[test]
    fn deep_filter_is_the_model_unless_another_is_chosen() {
        use crate::project::audio::NoiseModel;
        let lane = Lane {
            id: "a1".into(),
            speech: true,
            music: false,
            effects: false,
            gain: 1.0,
            clips: Vec::new(),
        };
        let on = |noise_model| AudioSettings {
            noise_reduction: true,
            noise_model,
            ..Default::default()
        };
        let recipe = |settings: &AudioSettings| Recipe::for_lane(settings, &lane);
        assert_eq!(AudioSettings::default().noise_model, NoiseModel::DeepFilter);
        assert!(recipe(&on(NoiseModel::DeepFilter)).is_some_and(|r| r.deep));
        assert!(recipe(&on(NoiseModel::Neural)).is_some_and(|r| !r.deep));
        assert_eq!(recipe(&on(NoiseModel::Spectral)), None, "done in the mix");
        assert_eq!(recipe(&AudioSettings::default()), None, "off");
    }

    /// Times DeepFilterNet3 and RNNoise on a real recording and writes both for listening:
    /// `NOISE_PROBE=<recording> NOISE_PROBE_OUT=<folder> cargo test --release --lib
    /// noise_models_on_a_real_recording -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn noise_models_on_a_real_recording() {
        let source = PathBuf::from(std::env::var("NOISE_PROBE").expect("NOISE_PROBE"));
        let out = PathBuf::from(std::env::var("NOISE_PROBE_OUT").expect("NOISE_PROBE_OUT"));
        std::fs::create_dir_all(&out).unwrap();
        let wav = out.join("original.wav");
        ffmpeg_wav(&source, &wav, &[], None).unwrap();
        let info = PcmReader::open(&wav).unwrap().info().clone();
        let seconds = info.frame_count as f64 / info.sample_rate as f64;
        for (name, deep) in [("deepfilternet3", true), ("rnnoise", false)] {
            let started = std::time::Instant::now();
            let clean = clean(
                &wav,
                Recipe {
                    clicks: None,
                    chain: false,
                    neural_tenth_db: Some(300),
                    deep,
                },
                None,
                &|_| false,
            )
            .unwrap();
            let took = started.elapsed().as_secs_f64();
            std::fs::copy(clean.path(), out.join(format!("{name}.wav"))).unwrap();
            eprintln!(
                "{name}: {seconds:.0} s in {took:.1} s ({:.0}x real time)",
                seconds / took
            );
        }
    }

    #[test]
    fn the_voice_chain_takes_out_rumble_and_keeps_the_voice() {
        if super::super::ffmpeg::ffmpeg_path().is_err() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("rumble.wav");
        let samples: Vec<i16> = (0..48_000)
            .map(|i| {
                ((i as f32 / 48_000.0 * 2.0 * std::f32::consts::PI * 30.0).sin() * 8_000.0) as i16
            })
            .collect();
        std::fs::write(
            &path,
            crate::fixtures::generate_pcm16_wav(48_000, 1, &samples),
        )
        .unwrap();
        let chain = Recipe {
            clicks: None,
            chain: true,
            neural_tenth_db: None,
            deep: false,
        };
        let clean = cached(key_of(&path, chain).unwrap(), None, &|_| false).unwrap();
        assert_eq!(
            PcmReader::open(clean.path()).unwrap().info().frame_count,
            48_000
        );
        assert!(rms(clean.path(), 0.2, 0.9) < rms(&path, 0.2, 0.9) * 0.3);
        let settings = AudioSettings {
            voice_chain: true,
            ..Default::default()
        };
        let lane = |speech| Lane {
            id: "a1".into(),
            speech,
            music: false,
            effects: false,
            gain: 1.0,
            clips: Vec::new(),
        };
        assert_eq!(Recipe::for_lane(&settings, &lane(true)), Some(chain));
        assert_eq!(
            Recipe::for_lane(&settings, &lane(false)),
            None,
            "speech only"
        );
    }
}
