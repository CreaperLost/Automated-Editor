//! A video's sound effects split from its voice and music, for research (RES-12): BandIt v2
//! (see `assets/models/README.md`) reads 8 s of sound at a time and gives back the effects
//! alone, where a short sound shows as a jump that the voice and the music otherwise hide.
//! The model is a one-time download. It is for studying finished videos: George's own
//! recordings already keep the voice and the game apart.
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

const MODEL_NAME: &str = "bandit-v2-effects";
#[cfg(any(test, feature = "parakeet"))]
const GRAPH: &[u8] = include_bytes!("../../assets/models/bandit-v2-effects.onnx");
const RANGES: &[u8] = include_bytes!("../../assets/models/bandit-v2-effects.ranges");
#[cfg(feature = "parakeet")]
const GRAPH_FILE: &str = "bandit-v2-effects.onnx";
/// The name the graph has for its weights.
const WEIGHTS_FILE: &str = "bandit-v2-effects.weights";
const WEIGHTS_BYTES: u64 = 78_977_744;
const WEIGHTS_SHA: &str = "dcc5b1a847cd762a0a71b2279d37020e93a55630bbdc4c9ae897cdf5598c751a";
/// The authors' file the weights are copied out of.
const SOURCE_URL: &str = "https://zenodo.org/records/12701995/files/checkpoint-multi.ckpt";
const SOURCE_BYTES: u64 = 446_680_129;
const SOURCE_SHA: &str = "abcfccf65446752a057f4a302c941479a54b7560ebf8d7bca039d2ea98e64cfc";
/// The download as people are told it, in MB.
pub const DOWNLOAD_MB: u64 = SOURCE_BYTES / 1_000_000;

/// A sound effect: when it starts, its peak level (dBFS) and how long it lasts.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Effect {
    pub at_us: u64,
    pub peak_db: f32,
    pub length_us: u64,
}

/// Takes `CHUNK` samples of mono sound at 48 kHz and gives the effects in them.
pub trait EffectsModel {
    fn effects(&mut self, sound: &[f32]) -> Result<Vec<f32>, String>;
}

pub fn default_model_dir() -> PathBuf {
    crate::transcript::parakeet::sibling_model_dir(MODEL_NAME)
}

pub fn model_present(dir: &Path) -> bool {
    std::fs::metadata(dir.join(WEIGHTS_FILE)).is_ok_and(|m| m.len() == WEIGHTS_BYTES)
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

/// Where the weights are in the authors' file, in the graph's order.
fn ranges() -> Vec<(u64, usize)> {
    let word = |b: &[u8]| u32::from_le_bytes([b[0], b[1], b[2], b[3]]);
    RANGES
        .chunks_exact(8)
        .map(|r| (word(&r[..4]) as u64, word(&r[4..]) as usize))
        .collect()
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
            .map_err(|e| format!("The download of the sound effects model was interrupted: {e}"))?;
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
/// and only the weights used here are kept (79 of 447 MB).
pub fn download(dir: &Path, progress: &dyn Fn(f64), stop: &dyn Fn() -> bool) -> Result<(), String> {
    if !compiled_in() {
        return Err("This build has no sound effects model".into());
    }
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let held = crate::models::hold_dir(dir);
    let _held = held.lock().unwrap_or_else(|e| e.into_inner());
    if model_present(dir) {
        return Ok(());
    }
    let failed = |e: reqwest::Error| format!("Could not download the sound effects model: {e}");
    let mut response = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(3600))
        .connect_timeout(std::time::Duration::from_secs(30))
        // Zenodo refuses a request that names no client.
        .user_agent("reqwest/0.12")
        .build()
        .and_then(|c| c.get(SOURCE_URL).send())
        .and_then(|r| r.error_for_status())
        .map_err(failed)?;
    let (weights, bytes, hash) = pick(&mut response, &ranges(), &|done| {
        if stop() {
            return Err("Stopped".into());
        }
        if done > SOURCE_BYTES {
            return Err("The sound effects model is not the expected file".into());
        }
        progress(done as f64 / SOURCE_BYTES as f64);
        Ok(())
    })?;
    if bytes != SOURCE_BYTES || hash != SOURCE_SHA || hex(&Sha256::digest(&weights)) != WEIGHTS_SHA
    {
        return Err("The sound effects model is not the expected file".into());
    }
    crate::files::write_durable(&dir.join(WEIGHTS_FILE), &weights)
}

/// Loads the model from `dir`, on the GPU when this build and computer have one for it.
#[cfg(feature = "parakeet")]
pub fn load(dir: &Path) -> Result<Box<dyn EffectsModel>, String> {
    if !model_present(dir) {
        return Err("The sound effects model is not downloaded yet".into());
    }
    // The graph names its weights by file, so it sits beside them.
    let graph = dir.join(GRAPH_FILE);
    if std::fs::read(&graph).ok().as_deref() != Some(GRAPH) {
        crate::files::write_durable(&graph, GRAPH)?;
    }
    let session = config()
        .build_session(&graph)
        .map_err(|e| format!("Could not load the sound effects model: {e}"))?;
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
pub fn load(_dir: &Path) -> Result<Box<dyn EffectsModel>, String> {
    Err("This build has no sound effects model".into())
}

#[cfg(feature = "parakeet")]
struct Bandit {
    session: ort::session::Session,
}

#[cfg(feature = "parakeet")]
impl EffectsModel for Bandit {
    fn effects(&mut self, sound: &[f32]) -> Result<Vec<f32>, String> {
        let input = ort::value::Tensor::from_array(([1usize, sound.len()], sound.to_vec()))
            .map_err(|e| e.to_string())?;
        let outputs = self
            .session
            .run(ort::inputs!["audio" => input])
            .map_err(|e| format!("Splitting the sound effects failed: {e}"))?;
        let (_, effects) = outputs["effects"]
            .try_extract_tensor::<f32>()
            .map_err(|e| e.to_string())?;
        Ok(effects.to_vec())
    }
}

/// The sound effects of `path` from `from_us` to `to_us`.
pub fn find(
    path: &Path,
    from_us: u64,
    to_us: u64,
    model: &mut dyn EffectsModel,
    stop: &dyn Fn() -> bool,
) -> Result<Vec<Effect>, String> {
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
    let levels = split_levels(&mut out, model, stop);
    let _ = child.kill();
    let _ = child.wait();
    let levels = levels?;
    if levels.is_empty() {
        return Err("No sound there: the video may have none.".into());
    }
    Ok(starts(&levels, from_us))
}

/// The effects' level (dBFS) every 10 ms of `sound` (f32 mono at 48 kHz). Each stretch the
/// model reads fades into the next over their shared half.
fn split_levels(
    sound: &mut dyn Read,
    model: &mut dyn EffectsModel,
    stop: &dyn Fn() -> bool,
) -> Result<Vec<f32>, String> {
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
    let mut levels = Vec::new();
    let mut input = Vec::with_capacity(CHUNK);
    let mut held = half(&mut input)?;
    let mut before: Option<Vec<f32>> = None;
    while held > 0 {
        if stop() {
            return Err("Stopped".into());
        }
        let next = half(&mut input)?;
        input.resize(CHUNK, 0.0);
        let mut effects = model.effects(&input)?;
        if effects.len() != CHUNK {
            return Err("The sound effects model gave another length than it was given".into());
        }
        let after = effects.split_off(HALF);
        if let Some(before) = &before {
            for (i, (now, was)) in effects.iter_mut().zip(before).enumerate() {
                let rise = (i as f32 / HALF as f32 * std::f32::consts::FRAC_PI_2)
                    .sin()
                    .powi(2);
                *now = *now * rise + was * (1.0 - rise);
            }
        }
        for frame in effects[..held].chunks_exact(FRAME) {
            let power = frame.iter().map(|s| s * s).sum::<f32>() / FRAME as f32;
            levels.push((10.0 * power.max(1e-12).log10()).max(QUIET_DB));
        }
        before = Some(after);
        input.drain(..HALF);
        input.truncate(next);
        held = next;
    }
    Ok(levels)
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

/// What [`kept`] saves beside a researched video.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Kept {
    from_us: u64,
    to_us: u64,
    effects: Vec<Effect>,
}

/// The effects of `video` from `from_us` to `to_us`, kept in `file` so the same part is not
/// split twice.
pub fn kept(
    file: &Path,
    video: &Path,
    from_us: u64,
    to_us: u64,
    model: &dyn Fn() -> Result<Box<dyn EffectsModel>, String>,
    stop: &dyn Fn() -> bool,
) -> Result<Vec<Effect>, String> {
    let had: Option<Kept> = std::fs::read(file)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok());
    if let Some(had) = had.filter(|k| k.from_us <= from_us && to_us <= k.to_us) {
        return Ok(had
            .effects
            .into_iter()
            .filter(|e| e.at_us >= from_us && e.at_us < to_us)
            .collect());
    }
    let effects = find(video, from_us, to_us, model()?.as_mut(), stop)?;
    let keep = Kept {
        from_us,
        to_us,
        effects,
    };
    let json = serde_json::to_vec(&keep).map_err(|e| e.to_string())?;
    crate::files::write_durable(file, &json)?;
    Ok(keep.effects)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Gives back what it gets, or silence where the sound is under half scale.
    struct Loud;
    impl EffectsModel for Loud {
        fn effects(&mut self, sound: &[f32]) -> Result<Vec<f32>, String> {
            Ok(sound
                .iter()
                .map(|s| if s.abs() < 0.5 { 0.0 } else { *s })
                .collect())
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
        let levels = split_levels(&mut &bytes[..], &mut Loud, &|| false).unwrap();
        assert_eq!(levels.len(), 1370);
        let found = starts(&levels, 2_000_000);
        let at: Vec<u64> = found.iter().map(|e| e.at_us).collect();
        assert_eq!(at, [3_000_000, 5_950_000, 11_000_000, 15_200_000]);
        assert!(found.iter().all(|e| e.length_us == 200_000), "{found:?}");
        assert!((found[1].peak_db - 20.0 * 0.8f32.log10()).abs() < 0.1);
        assert!(split_levels(&mut &bytes[..], &mut Loud, &|| true).is_err());
        assert!(split_levels(&mut &[][..], &mut Loud, &|| false)
            .unwrap()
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
        let ranges = ranges();
        assert_eq!(
            ranges.iter().map(|r| r.1 as u64).sum::<u64>(),
            WEIGHTS_BYTES
        );
        assert!(ranges.iter().all(|r| r.0 + r.1 as u64 <= SOURCE_BYTES));
        let name = WEIGHTS_FILE.as_bytes();
        assert!(GRAPH.windows(name.len()).any(|w| w == name));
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
        let kept_before = Kept {
            from_us: 0,
            to_us: 10_000_000,
            effects: vec![effect(1_000_000), effect(6_000_000)],
        };
        std::fs::write(&file, serde_json::to_vec(&kept_before).unwrap()).unwrap();
        let none = || Err("asked for the model".to_string());
        let read = |from, to| kept(&file, Path::new("none"), from, to, &none, &|| false);
        assert_eq!(read(5_000_000, 10_000_000).unwrap(), [effect(6_000_000)]);
        assert_eq!(
            read(5_000_000, 11_000_000).unwrap_err(),
            "asked for the model"
        );
    }

    /// `AEROEDITS_SPLIT_WAVS` (files, `;` between them): each one's effects, as
    /// `<file>.effects.json`. `AEROEDITS_SPLIT_DOWNLOAD=1` downloads the model first.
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
                "{file}: {} in {:.1} s",
                found.len(),
                started.elapsed().as_secs_f64()
            );
            std::fs::write(
                format!("{file}.effects.json"),
                serde_json::to_vec(&found).unwrap(),
            )
            .unwrap();
        }
    }
}
