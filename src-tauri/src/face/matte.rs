//! Camera mattes (FX-1): where the person is in each moment of a camera stream, so the
//! background behind them can be blurred, removed or replaced. MediaPipe's selfie
//! segmentation (Apache-2.0, 450 KB) runs through ONNX Runtime on the CPU, ten times a second
//! of the camera, once, in the background; the mattes are kept next to `project.json` as
//! `mattes/<asset>.<stream>.bin`, in the asset's own time like face tracks, so they hold through
//! any edit. Each matte is 256 × 256 over the whole picture (stretched, as the model sees it),
//! smoothed over time against flicker and stored deflated: about 30 MB for ten minutes.
//! Only the stretches a look shows the person cut out in are found (MAT-1, [`needed`]); a
//! track says which it holds, and more are added when the edit asks for them.
use crate::sequence::Asset;
use parking_lot::Mutex;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

pub const MODEL_NAME: &str = "mediapipe_selfie_segmentation";
const MODEL_URL: &str = "https://huggingface.co/onnx-community/mediapipe_selfie_segmentation/resolve/main/onnx/model.onnx";
const MODEL_FILE: &str = "selfie_segmentation.onnx";
const MODEL_BYTES: u64 = 462_352;
const MODEL_SHA256: &str = "3241ac4ad8aa35bdaf33946776db29f7c283a413aa0b0dacb9483594b4531aad";
/// The model's square input and output.
pub const SIZE: usize = 256;
/// Mattes a second of camera.
pub const FPS: u32 = 10;
pub const MATTES_DIR: &str = "mattes";
const MAGIC: &[u8; 8] = b"AEMATTE2";
/// Found this much either side of a stretch that needs the person, for moves and small edits.
pub const NEEDED_PAD_US: u64 = 500_000;
/// How much of the previous matte each one keeps, against flicker.
const SMOOTHING: f32 = 0.35;
const MAX_FILE_BYTES: u64 = 512 * 1024 * 1024;

pub fn default_model_dir() -> PathBuf {
    crate::transcript::parakeet::sibling_model_dir(MODEL_NAME)
}

pub fn model_path(dir: &Path) -> PathBuf {
    dir.join(MODEL_FILE)
}

pub fn model_present(dir: &Path) -> bool {
    std::fs::metadata(model_path(dir)).is_ok_and(|m| m.len() == MODEL_BYTES)
}

/// Segmentation runs with ONNX Runtime, which comes with the `parakeet` feature.
pub fn compiled_in() -> bool {
    cfg!(feature = "parakeet")
}

/// Downloads the model into `dir`, checked against its known hash.
pub fn download_model(dir: &Path, cancel: &AtomicBool) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let client = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(120))
        .connect_timeout(std::time::Duration::from_secs(30))
        .build()
        .map_err(|e| e.to_string())?;
    let mut response = client
        .get(MODEL_URL)
        .send()
        .and_then(|r| r.error_for_status())
        .map_err(|e| format!("Could not download the person matte model: {e}"))?;
    let mut bytes = Vec::with_capacity(MODEL_BYTES as usize);
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err("Download cancelled".into());
        }
        let n = response
            .read(&mut buf)
            .map_err(|e| format!("The matte model download was interrupted: {e}"))?;
        if n == 0 || bytes.len() as u64 > MODEL_BYTES {
            break;
        }
        bytes.extend_from_slice(&buf[..n]);
    }
    let hash: String = Sha256::digest(&bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    if bytes.len() as u64 != MODEL_BYTES || hash != MODEL_SHA256 {
        return Err("The matte model download is not the expected file".into());
    }
    crate::files::write_durable(&model_path(dir), &bytes)
}

/// A packed RGB picture of [`SIZE`] × [`SIZE`] as the model's NCHW input, 0 to 1.
pub fn input_tensor(rgb: &[u8]) -> Vec<f32> {
    let plane = SIZE * SIZE;
    let mut data = vec![0f32; 3 * plane];
    for (i, px) in rgb.chunks_exact(3).take(plane).enumerate() {
        for c in 0..3 {
            data[c * plane + i] = px[c] as f32 / 255.0;
        }
    }
    data
}

/// The model's 0-to-1 output as bytes.
pub fn to_bytes(alphas: &[f32]) -> Vec<u8> {
    alphas
        .iter()
        .map(|a| (a.clamp(0.0, 1.0) * 255.0).round() as u8)
        .collect()
}

/// `next` with [`SMOOTHING`] of `previous` kept.
pub fn smooth(previous: &[u8], next: &mut [u8]) {
    for (n, p) in next.iter_mut().zip(previous) {
        *n = (*n as f32 * (1.0 - SMOOTHING) + *p as f32 * SMOOTHING).round() as u8;
    }
}

/// Something that finds the person in a picture; tests use a stand-in.
pub trait MatteModel: Send {
    /// A [`SIZE`]² packed RGB picture → [`SIZE`]² bytes, 255 the person.
    fn matte(&mut self, rgb: &[u8]) -> Result<Vec<u8>, String>;
}

#[cfg(feature = "parakeet")]
mod engine {
    use super::{input_tensor, to_bytes, MatteModel, SIZE};
    use std::path::Path;

    pub struct Selfie {
        session: ort::session::Session,
    }

    impl Selfie {
        pub fn new(dir: &Path) -> Result<Self, String> {
            if !super::model_present(dir) {
                return Err("The person matte model is not downloaded yet".into());
            }
            // The CPU only, on two threads: it runs in the background beside playback.
            let session = parakeet_rs::ExecutionConfig::new()
                .with_intra_threads(2)
                .with_inter_threads(1)
                .build_session(&super::model_path(dir))
                .map_err(|e| format!("Could not load the person matte model: {e}"))?;
            Ok(Self { session })
        }
    }

    impl MatteModel for Selfie {
        fn matte(&mut self, rgb: &[u8]) -> Result<Vec<u8>, String> {
            let tensor =
                ort::value::Tensor::from_array(([1usize, 3, SIZE, SIZE], input_tensor(rgb)))
                    .map_err(|e| e.to_string())?;
            let outputs = self
                .session
                .run(ort::inputs!["pixel_values" => tensor])
                .map_err(|e| format!("Finding the person failed: {e}"))?;
            let (_, alphas) = outputs["alphas"]
                .try_extract_tensor::<f32>()
                .map_err(|e| e.to_string())?;
            Ok(to_bytes(alphas))
        }
    }
}

/// The model in `dir`, ready to run.
pub fn load(dir: &Path) -> Result<Box<dyn MatteModel>, String> {
    #[cfg(feature = "parakeet")]
    {
        Ok(Box::new(engine::Selfie::new(dir)?))
    }
    #[cfg(not(feature = "parakeet"))]
    {
        let _ = dir;
        Err("This build of Aero Studio does not include person mattes".into())
    }
}

/// A camera stream's mattes, deflated, by time on the asset's clock.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MatteTrack {
    pub asset: String,
    pub stream: String,
    /// What it was made from (the asset's path and length).
    pub source: String,
    /// The stretches of the asset's time it was found for, merged.
    pub covered: Vec<(u64, u64)>,
    /// (time, deflated [`SIZE`]² bytes), by time.
    pub frames: Vec<(u64, Vec<u8>)>,
}

fn deflate(bytes: &[u8]) -> Vec<u8> {
    let mut e = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::fast());
    e.write_all(bytes).expect("writing to memory");
    e.finish().expect("writing to memory")
}

fn inflate(bytes: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(SIZE * SIZE);
    flate2::read::DeflateDecoder::new(bytes)
        .take((SIZE * SIZE) as u64 + 1)
        .read_to_end(&mut out)
        .ok()?;
    (out.len() == SIZE * SIZE).then_some(out)
}

impl MatteTrack {
    pub fn push(&mut self, t_us: u64, matte: &[u8]) {
        self.frames.push((t_us, deflate(matte)));
    }

    /// The matte for `t_us`: the nearest one within a frame's time, else none (time the
    /// camera did not record).
    pub fn at(&self, t_us: u64) -> Option<Vec<u8>> {
        let i = self.frames.partition_point(|(t, _)| *t <= t_us);
        let near = [i.checked_sub(1), (i < self.frames.len()).then_some(i)]
            .into_iter()
            .flatten()
            .min_by_key(|&j| self.frames[j].0.abs_diff(t_us))?;
        let (t, bytes) = &self.frames[near];
        (t.abs_diff(t_us) <= 1_000_000 / FPS as u64).then(|| inflate(bytes))?
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = MAGIC.to_vec();
        let text = |out: &mut Vec<u8>, s: &str| {
            out.extend((s.len() as u32).to_le_bytes());
            out.extend(s.as_bytes());
        };
        text(&mut out, &self.asset);
        text(&mut out, &self.stream);
        text(&mut out, &self.source);
        out.extend((self.covered.len() as u32).to_le_bytes());
        for (a, b) in &self.covered {
            out.extend(a.to_le_bytes());
            out.extend(b.to_le_bytes());
        }
        out.extend((self.frames.len() as u32).to_le_bytes());
        for (t, bytes) in &self.frames {
            out.extend(t.to_le_bytes());
            out.extend((bytes.len() as u32).to_le_bytes());
            out.extend(bytes);
        }
        out
    }

    pub fn from_bytes(bytes: &[u8]) -> Option<Self> {
        if bytes.get(..8)? != MAGIC {
            return None;
        }
        let mut pos = 8usize;
        let read = |pos: &mut usize, n: usize| -> Option<&[u8]> {
            let part = bytes.get(*pos..pos.checked_add(n)?)?;
            *pos += n;
            Some(part)
        };
        let read_u32 = |pos: &mut usize| -> Option<u32> {
            Some(u32::from_le_bytes(read(pos, 4)?.try_into().ok()?))
        };
        let read_text = |pos: &mut usize| -> Option<String> {
            let n = read_u32(pos)? as usize;
            String::from_utf8(read(pos, n)?.to_vec()).ok()
        };
        let asset = read_text(&mut pos)?;
        let stream = read_text(&mut pos)?;
        let source = read_text(&mut pos)?;
        let read_u64 = |pos: &mut usize| -> Option<u64> {
            Some(u64::from_le_bytes(read(pos, 8)?.try_into().ok()?))
        };
        let stretches = read_u32(&mut pos)? as usize;
        let mut covered = Vec::with_capacity(stretches.min(1 << 16));
        for _ in 0..stretches {
            covered.push((read_u64(&mut pos)?, read_u64(&mut pos)?));
        }
        let count = read_u32(&mut pos)? as usize;
        let mut frames = Vec::with_capacity(count.min(1 << 20));
        for _ in 0..count {
            let t = u64::from_le_bytes(read(&mut pos, 8)?.try_into().ok()?);
            let n = read_u32(&mut pos)? as usize;
            frames.push((t, read(&mut pos, n)?.to_vec()));
        }
        (pos == bytes.len()).then_some(Self {
            asset,
            stream,
            source,
            covered,
            frames,
        })
    }
}

pub fn track_path(root: &Path, asset: &str, stream: &str) -> Result<PathBuf, String> {
    if !crate::ids::is_plain_id(asset) || !crate::ids::is_plain_id(stream) {
        return Err("Invalid camera stream for a matte".into());
    }
    crate::project::reader::safe_path(root, &format!("{MATTES_DIR}/{asset}.{stream}.bin"))
}

pub fn load_track(root: &Path, asset: &str, stream: &str) -> Result<Option<MatteTrack>, String> {
    let path = track_path(root, asset, stream)?;
    if !path.is_file() {
        return Ok(None);
    }
    let file = crate::project::reader::open_regular(&path)?;
    let mut bytes = Vec::new();
    file.take(MAX_FILE_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > MAX_FILE_BYTES {
        return Err("The camera matte file is too large".into());
    }
    Ok(MatteTrack::from_bytes(&bytes))
}

pub fn save_track(root: &Path, track: &MatteTrack) -> Result<(), String> {
    let path = track_path(root, &track.asset, &track.stream)?;
    let dir = path.parent().ok_or("No folder for mattes")?;
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    crate::files::write_atomic(&path, &track.to_bytes())
}

type Stamp = (u64, Option<std::time::SystemTime>);
static TRACKS: Mutex<Option<HashMap<PathBuf, (Stamp, Option<Arc<MatteTrack>>)>>> = Mutex::new(None);

/// A camera stream's mattes, read once while the file stays the same.
pub fn cached_track(root: &Path, asset: &str, stream: &str) -> Option<Arc<MatteTrack>> {
    let path = track_path(root, asset, stream).ok()?;
    let meta = std::fs::metadata(&path).ok()?;
    let stamp = (meta.len(), meta.modified().ok());
    let mut cache = TRACKS.lock();
    let cache = cache.get_or_insert_with(Default::default);
    if let Some((seen, built)) = cache.get(&path) {
        if *seen == stamp {
            return built.clone();
        }
    }
    let built = load_track(root, asset, stream).ok().flatten().map(Arc::new);
    // Only the open project's few cameras are kept.
    cache.retain(|other, _| other.parent() == path.parent());
    cache.insert(path, (stamp, built.clone()));
    built
}

fn source_of(asset: &Asset) -> String {
    format!("{}|{}", asset.path, asset.duration_us)
}

/// Whether `track` was made from `asset` as it is.
pub fn is_current(track: &MatteTrack, asset: &Asset) -> bool {
    track.source == source_of(asset)
}

/// Finds the person [`FPS`] times a second through `stretches` of a camera stream (its asset's
/// time).
pub fn compute(
    root: &Path,
    asset: &Asset,
    stream: &str,
    stretches: &[(u64, u64)],
    model: &mut dyn MatteModel,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(f32),
) -> Result<MatteTrack, String> {
    let step = 1_000_000 / FPS as u64;
    let stretches = crate::ranges::merge(stretches.to_vec());
    // Each piece's share of each stretch, starting on the matte clock.
    let mut work: Vec<(PathBuf, u64, u64, u64)> = Vec::new();
    for (path, start_us, end_us) in super::pieces(root, asset, stream)? {
        for &(a, b) in &stretches {
            let from = a.max(start_us);
            let from = (from - from % step).max(start_us);
            let to = b.min(end_us);
            if to > from {
                work.push((path.clone(), start_us, from, to));
            }
        }
    }
    let total: u64 = work.iter().map(|w| w.3 - w.2).sum::<u64>().max(1);
    let mut track = MatteTrack {
        asset: asset.id.clone(),
        stream: stream.into(),
        source: source_of(asset),
        covered: stretches,
        frames: Vec::new(),
    };
    let mut done = 0u64;
    for (path, piece_start, from, to) in &work {
        let mut previous: Option<Vec<u8>> = None;
        let mut failure = None;
        crate::media::ffmpeg::sample_rgb_fps(
            path,
            Some((from - piece_start, to - from)),
            FPS,
            SIZE as u32,
            SIZE as u32,
            &mut |index, rgb| {
                let t_us = from + index as u64 * step;
                if t_us >= *to || cancel.load(Ordering::Relaxed) {
                    return false;
                }
                match model.matte(rgb) {
                    Ok(mut matte) => {
                        if let Some(p) = &previous {
                            smooth(p, &mut matte);
                        }
                        track.push(t_us, &matte);
                        previous = Some(matte);
                    }
                    Err(e) => {
                        failure = Some(e);
                        return false;
                    }
                }
                progress(((done + (t_us - from)) as f32 / total as f32).min(1.0));
                true
            },
        )?;
        if let Some(e) = failure {
            return Err(e);
        }
        if cancel.load(Ordering::Relaxed) {
            return Err("Finding the person was cancelled".into());
        }
        done += to - from;
    }
    track.frames.sort_by_key(|(t, _)| *t);
    Ok(track)
}

impl MatteTrack {
    /// What of `need` it does not hold.
    pub fn missing(&self, need: &[(u64, u64)]) -> Vec<(u64, u64)> {
        crate::ranges::subtract(need, &self.covered)
    }

    /// `more` added: its stretches and mattes, its own where both have one.
    pub fn add(&mut self, more: MatteTrack) {
        let mut covered = std::mem::take(&mut self.covered);
        covered.extend(more.covered.iter().copied());
        self.covered = crate::ranges::merge(covered);
        let new = more.covered;
        self.frames
            .retain(|(t, _)| !new.iter().any(|&(a, b)| (a..b).contains(t)));
        self.frames.extend(more.frames);
        self.frames.sort_by_key(|(t, _)| *t);
    }
}

/// The stretches of `asset`'s time in which the edit shows the person in camera `stream` cut
/// out: all of it under a style's camera background or a presenter base layout, else where a
/// presenter section, a graphic behind the person or a background flash plays; each with
/// [`NEEDED_PAD_US`] either side.
pub fn needed(
    document: &crate::project::revision::EditDocument,
    layouts: &crate::layouts::Resolved,
    asset: &str,
    stream: &str,
) -> Vec<(u64, u64)> {
    use crate::effects::EffectKind;
    let everywhere = document.layout.webcam_backdrop != crate::style::CameraBackdrop::None
        || matches!(layouts.base, crate::layouts::Layout::Presenter(_));
    // Where on the timeline.
    let mut on: Vec<(u64, u64)> = Vec::new();
    if everywhere {
        on.push((0, u64::MAX));
    } else {
        for piece in &layouts.pieces {
            if matches!(piece.layout, crate::layouts::Layout::Presenter(_)) {
                on.push((piece.start_us, piece.end_us));
            } else if matches!(piece.from, crate::layouts::Layout::Presenter(_)) {
                on.push((piece.start_us, piece.start_us + piece.rise_us));
            }
        }
        for effect in &document.effects {
            match effect.kind {
                EffectKind::BehindPerson => {
                    on.extend(crate::effects::edited_span(document, effect));
                }
                // On its media's clock, wherever that plays.
                EffectKind::BackdropFlash => on.extend(
                    document
                        .sequence
                        .video_tracks()
                        .flat_map(|t| &t.clips)
                        .filter(|c| Some(c.asset.as_str()) == effect.asset.as_deref())
                        .filter_map(|c| c.timeline_range(effect.start_us, effect.end_us)),
                ),
                _ => {}
            }
        }
    }
    let on = crate::ranges::merge(on);
    let mut need = Vec::new();
    for (_, clip) in document.sequence.clips_of(asset, stream) {
        let (start, end) = (clip.start_us, clip.end_us());
        for &(a, b) in on.iter().filter(|(a, b)| *a < end && *b > start) {
            let (a, b) = (a.max(start), b.min(end));
            let from = clip.in_us + clip.source_offset(a - start);
            let to = (clip.in_us + clip.source_offset(b - start)).min(clip.out_us());
            need.push((from.saturating_sub(NEEDED_PAD_US), to + NEEDED_PAD_US));
        }
    }
    crate::ranges::merge(need)
}

/// Where a camera's mattes stand: `ready`, `working` (with progress), `missing`, `failed` or
/// `unavailable` (a build without ONNX Runtime).
#[derive(Clone, Debug, PartialEq)]
pub struct MatteStatus {
    pub state: &'static str,
    pub progress: f32,
    pub error: Option<String>,
}

#[derive(Clone, Debug, Default)]
struct Job {
    progress: f32,
    running: bool,
    error: Option<String>,
}

static JOBS: Mutex<Option<HashMap<PathBuf, Job>>> = Mutex::new(None);

fn with_jobs<T>(f: impl FnOnce(&mut HashMap<PathBuf, Job>) -> T) -> T {
    f(JOBS.lock().get_or_insert_with(Default::default))
}

/// Where `asset`'s `stream` mattes stand for the stretches `need` (its time).
pub fn status(root: &Path, asset: &Asset, stream: &str, need: &[(u64, u64)]) -> MatteStatus {
    let Ok(path) = track_path(root, &asset.id, stream) else {
        return MatteStatus {
            state: "failed",
            progress: 0.0,
            error: Some("Invalid camera stream".into()),
        };
    };
    let job = with_jobs(|jobs| jobs.get(&path).cloned());
    let ready = need.is_empty()
        || cached_track(root, &asset.id, stream)
            .is_some_and(|t| is_current(&t, asset) && t.missing(need).is_empty());
    let (state, error) = match &job {
        Some(j) if j.running => ("working", None),
        _ if ready => ("ready", None),
        Some(Job { error: Some(e), .. }) => ("failed", Some(e.clone())),
        _ if !compiled_in() => ("unavailable", None),
        _ => ("missing", None),
    };
    MatteStatus {
        state,
        progress: job.filter(|j| j.running).map_or(0.0, |j| j.progress),
        error,
    }
}

/// Starts finding the person in `asset`'s `stream` over the stretches `need` on a background
/// thread, unless their mattes are ready or being found (or failed this session, unless
/// `retry`). Those found before are kept.
pub fn ensure(root: &Path, asset: &Asset, stream: &str, need: &[(u64, u64)], retry: bool) {
    let now = status(root, asset, stream, need);
    if !(now.state == "missing" || (retry && now.state == "failed")) {
        return;
    }
    let Ok(path) = track_path(root, &asset.id, stream) else {
        return;
    };
    let claimed = with_jobs(|jobs| {
        if jobs.get(&path).is_some_and(|j| j.running) {
            return false;
        }
        jobs.insert(
            path.clone(),
            Job {
                running: true,
                ..Job::default()
            },
        );
        true
    });
    if !claimed {
        return;
    }
    let (root, asset, stream) = (root.to_path_buf(), asset.clone(), stream.to_string());
    let need = need.to_vec();
    let task = {
        let (root, asset, stream, need) =
            (root.clone(), asset.clone(), stream.clone(), need.clone());
        crate::jobs::Task::new(
            task_key(&path),
            format!("Cutting you out of the background in {}", asset.name),
            "For the looks that put something behind you. Done once a recording, then kept.",
        )
        .pausable()
        .again(move || ensure(&root, &asset, &stream, &need, true))
    };
    std::thread::Builder::new()
        .name("camera-matte".into())
        .spawn(move || {
            let task = crate::jobs::start(task);
            let cancel = task.cancel_flag().clone();
            let result = (|| {
                let dir = default_model_dir();
                if !model_present(&dir) {
                    download_model(&dir, &cancel)?;
                }
                let mut model = load(&dir)?;
                let before = load_track(&root, &asset.id, &stream)
                    .ok()
                    .flatten()
                    .filter(|t| is_current(t, &asset));
                let missing = before
                    .as_ref()
                    .map_or_else(|| need.clone(), |t| t.missing(&need));
                let found = compute(
                    &root,
                    &asset,
                    &stream,
                    &missing,
                    model.as_mut(),
                    &cancel,
                    &mut |p| {
                        with_jobs(|jobs| {
                            if let Some(job) = jobs.get_mut(&path) {
                                job.progress = p;
                            }
                        });
                        task.progress(p, None);
                        task.stop_point();
                    },
                )?;
                let track = match before {
                    Some(mut track) => {
                        track.add(found);
                        track
                    }
                    None => found,
                };
                save_track(&root, &track)
            })();
            with_jobs(|jobs| {
                jobs.insert(
                    path,
                    Job {
                        progress: 1.0,
                        running: false,
                        error: result.clone().err(),
                    },
                )
            });
            task.end(&result);
        })
        .ok();
}

fn task_key(track: &Path) -> String {
    format!("matte {}", track.display())
}

/// The longest an export waits for mattes.
const MAX_WAIT: std::time::Duration = std::time::Duration::from_secs(1200);

/// Waits until every camera of `document` has its mattes for the stretches the edit shows
/// the person cut out in ([`needed`]), finding the missing ones; `progress` gets the share
/// found. Gives up when `cancel` is set or after twenty minutes. True when it had to wait.
pub fn wait_for_mattes(
    root: &Path,
    document: &crate::project::revision::EditDocument,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(f32),
) -> bool {
    if !compiled_in() {
        return false;
    }
    let layouts = crate::layouts::resolve::of_document(document);
    let cameras: Vec<(Asset, String, Vec<(u64, u64)>)> = super::camera_streams(document)
        .into_iter()
        .filter_map(|(asset, stream)| {
            let need = needed(document, &layouts, &asset, &stream);
            (!need.is_empty()).then(|| Some((document.asset(&asset)?.clone(), stream, need)))?
        })
        .collect();
    for (asset, stream, need) in &cameras {
        // Needed now: one that was paused goes on, one stopped or failed starts again.
        ensure(root, asset, stream, need, true);
        if let Ok(path) = track_path(root, &asset.id, stream) {
            crate::jobs::resume(&task_key(&path));
        }
    }
    let started = std::time::Instant::now();
    let mut waited = false;
    loop {
        // A job started for less (by the preview) ends short: the rest starts then.
        for (asset, stream, need) in &cameras {
            ensure(root, asset, stream, need, false);
        }
        let working: Vec<f32> = cameras
            .iter()
            .map(|(asset, stream, need)| status(root, asset, stream, need))
            .filter(|s| s.state == "working")
            .map(|s| s.progress)
            .collect();
        if working.is_empty() || cancel.load(Ordering::SeqCst) || started.elapsed() > MAX_WAIT {
            return waited;
        }
        waited = true;
        progress(working.iter().sum::<f32>() / working.len() as f32);
        std::thread::sleep(std::time::Duration::from_millis(250));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A matte at `u`, `v` (0 to 1), bilinear as the compositor samples it.
    fn alpha_at(matte: &[u8], u: f32, v: f32) -> f32 {
        let x = u * SIZE as f32 - 0.5;
        let y = v * SIZE as f32 - 0.5;
        let (x0, y0) = (x.floor(), y.floor());
        let (fx, fy) = (x - x0, y - y0);
        let c = |n: f32| (n as i64).clamp(0, SIZE as i64 - 1) as usize;
        let at = |sx: usize, sy: usize| matte[sy * SIZE + sx] as f32 / 255.0;
        let top = at(c(x0), c(y0)) * (1.0 - fx) + at(c(x0 + 1.0), c(y0)) * fx;
        let bottom = at(c(x0), c(y0 + 1.0)) * (1.0 - fx) + at(c(x0 + 1.0), c(y0 + 1.0)) * fx;
        top * (1.0 - fy) + bottom * fy
    }

    /// Looks at a camera's saved mattes on a real recording: each frame beside its cut-out
    /// over magenta, as `matte-sheet.png`. `AEROEDITS_MATTE_PROBE="<camera piece .mp4>;<mattes
    /// .bin>;<out dir>"` (the piece that starts the stream), `AEROEDITS_MATTE_TIMES=5,15,30`.
    #[test]
    #[ignore]
    fn matte_probe() {
        let Ok(spec) = std::env::var("AEROEDITS_MATTE_PROBE") else {
            return;
        };
        let parts: Vec<&str> = spec.split(';').collect();
        let (video, bin, out) = (
            Path::new(parts[0]),
            Path::new(parts[1]),
            Path::new(parts[2]),
        );
        let track = MatteTrack::from_bytes(&std::fs::read(bin).unwrap()).unwrap();
        let times: Vec<f64> = std::env::var("AEROEDITS_MATTE_TIMES")
            .unwrap_or_else(|_| "5,15,30,45".into())
            .split(',')
            .map(|t| t.trim().parse().unwrap())
            .collect();
        let (w, h) = (640u32, 360u32);
        let mut sheet = image::RgbImage::new(w * 2, h * times.len() as u32);
        for (row, t) in times.iter().enumerate() {
            let t_us = (t * 1e6) as u64;
            let jpg = crate::media::ffmpeg::frame_jpeg(video, t_us, w).unwrap();
            let cam = image::load_from_memory(&jpg).unwrap().to_rgb8();
            let matte = track.at(t_us).expect("a matte at that time");
            for y in 0..h.min(cam.height()) {
                for x in 0..w {
                    let p = *cam.get_pixel(x, y);
                    let a = alpha_at(
                        &matte,
                        (x as f32 + 0.5) / w as f32,
                        (y as f32 + 0.5) / h as f32,
                    );
                    let mix = |c: u8, m: f32| (c as f32 * a + m * (1.0 - a)).round() as u8;
                    sheet.put_pixel(x, row as u32 * h + y, p);
                    sheet.put_pixel(
                        w + x,
                        row as u32 * h + y,
                        image::Rgb([mix(p[0], 255.0), mix(p[1], 0.0), mix(p[2], 255.0)]),
                    );
                }
            }
        }
        std::fs::create_dir_all(out).unwrap();
        sheet.save(out.join("matte-sheet.png")).unwrap();
        eprintln!("{}", out.join("matte-sheet.png").display());
    }

    /// Says the left half of every picture is the person.
    struct LeftHalf;

    impl MatteModel for LeftHalf {
        fn matte(&mut self, rgb: &[u8]) -> Result<Vec<u8>, String> {
            assert_eq!(rgb.len(), SIZE * SIZE * 3);
            Ok((0..SIZE * SIZE)
                .map(|i| if i % SIZE < SIZE / 2 { 255 } else { 0 })
                .collect())
        }
    }

    #[test]
    fn mattes_round_trip_and_are_found_by_the_nearest_time() {
        let mut track = MatteTrack {
            asset: "rec".into(),
            stream: "webcam".into(),
            source: "a|1".into(),
            covered: vec![(0, 200_000)],
            frames: Vec::new(),
        };
        let full = vec![255u8; SIZE * SIZE];
        let empty = vec![0u8; SIZE * SIZE];
        track.push(0, &full);
        track.push(100_000, &empty);
        let back = MatteTrack::from_bytes(&track.to_bytes()).unwrap();
        assert_eq!(back, track);
        assert_eq!(back.at(40_000).unwrap(), full);
        assert_eq!(back.at(60_000).unwrap(), empty);
        assert!(back.at(5_000_000).is_none(), "far from any matte");
        assert!(MatteTrack::from_bytes(b"AEMATTE2\x01").is_none());
        let mut cut = track.to_bytes();
        cut.pop();
        assert!(MatteTrack::from_bytes(&cut).is_none());
    }

    #[test]
    fn inputs_scale_to_one_and_mattes_smooth_over_time() {
        let rgb: Vec<u8> = (0..SIZE * SIZE).flat_map(|_| [255u8, 0, 51]).collect();
        let input = input_tensor(&rgb);
        let plane = SIZE * SIZE;
        assert_eq!((input[0], input[plane], input[2 * plane]), (1.0, 0.0, 0.2));
        assert_eq!(to_bytes(&[0.0, 0.5, 1.2]), vec![0, 128, 255]);
        let mut next = vec![255u8; 4];
        smooth(&[0u8; 4], &mut next);
        assert_eq!(next[0], 166);
    }

    #[test]
    fn a_camera_gets_ten_mattes_a_second() {
        if !crate::media::ffmpeg::available() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let clip = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../test/fixtures/clip.mp4")
            .canonicalize()
            .unwrap();
        let asset = crate::media_bin::import(dir.path(), &clip).unwrap();
        let stream = asset
            .streams
            .iter()
            .find(|s| s.kind == crate::sequence::StreamKind::Picture)
            .unwrap()
            .id
            .clone();
        let cancel = AtomicBool::new(false);
        // Only the second the edit needs.
        let need = [(1_000_000, 2_000_000)];
        let track = compute(
            dir.path(),
            &asset,
            &stream,
            &need,
            &mut LeftHalf,
            &cancel,
            &mut |_| {},
        )
        .unwrap();
        assert!(
            (track.frames.len() as i64 - FPS as i64).abs() <= 1,
            "{} mattes for a second",
            track.frames.len()
        );
        assert!(track
            .frames
            .iter()
            .all(|(t, _)| (1_000_000..2_000_000).contains(t)));
        save_track(dir.path(), &track).unwrap();
        let cached = cached_track(dir.path(), &asset.id, &stream).unwrap();
        assert!(is_current(&cached, &asset));
        let matte = cached.at(1_500_000).unwrap();
        assert_eq!((matte[0], matte[SIZE - 1]), (255, 0));
        assert!(cached.at(4_000_000).is_none(), "not needed, not found");
        assert_eq!(status(dir.path(), &asset, &stream, &need).state, "ready");
        let more = [(1_000_000, 4_000_000)];
        assert_ne!(status(dir.path(), &asset, &stream, &more).state, "ready");
        // More of it later: added, the first kept.
        let mut whole = (*cached).clone();
        let rest = whole.missing(&more);
        assert_eq!(rest, vec![(2_000_000, 4_000_000)]);
        let found = compute(
            dir.path(),
            &asset,
            &stream,
            &rest,
            &mut LeftHalf,
            &cancel,
            &mut |_| {},
        )
        .unwrap();
        whole.add(found);
        assert_eq!(whole.covered, vec![(1_000_000, 4_000_000)]);
        assert!(whole.at(3_500_000).is_some() && whole.at(1_200_000).is_some());
        assert!((whole.frames.len() as i64 - 3 * FPS as i64).abs() <= 2);
    }

    #[test]
    fn the_person_is_needed_only_where_a_look_cuts_them_out() {
        use crate::effects::{Area, EffectKind, ScreenEffect};
        let rec = crate::sequence::tests::recording("rec", 60_000_000, &[]);
        let mut document = crate::project::revision::EditDocument::from_recording(rec).unwrap();
        let need = |document: &crate::project::revision::EditDocument| {
            let layouts = crate::layouts::resolve::of_document(document);
            needed(document, &layouts, "rec", "webcam")
        };
        assert!(need(&document).is_empty(), "no look cuts the person out");
        document.effects.push(ScreenEffect {
            id: "fx1".into(),
            kind: EffectKind::BackdropFlash,
            asset: Some("rec".into()),
            start_us: 10_000_000,
            end_us: 11_500_000,
            area: Area {
                x: 0.0,
                y: 0.0,
                w: 1.0,
                h: 1.0,
            },
            amount: None,
            graphic: None,
            hype: None,
        });
        assert_eq!(
            need(&document),
            vec![(10_000_000 - NEEDED_PAD_US, 11_500_000 + NEEDED_PAD_US)]
        );
        // A style's camera background shows the person cut out all the way through.
        document.layout.webcam_backdrop = crate::style::CameraBackdrop::Blur;
        let all = need(&document);
        assert_eq!(all.len(), 1);
        assert!(all[0].0 == 0 && all[0].1 >= 60_000_000, "{all:?}");
    }

    /// The real model on a picture of a person, run by hand:
    /// `AEROEDITS_MATTE_PROBE=<video> cargo test --lib --features parakeet matte_model_probe -- --ignored --nocapture`
    /// (downloads the model on first use). Writes the middle matte beside the video as a PGM.
    #[cfg(feature = "parakeet")]
    #[test]
    #[ignore]
    fn matte_model_probe() {
        let video = PathBuf::from(std::env::var("AEROEDITS_MATTE_PROBE").unwrap());
        let dir = tempfile::tempdir().unwrap();
        let asset = crate::media_bin::import(dir.path(), &video).unwrap();
        let stream = asset.streams[0].id.clone();
        let cancel = AtomicBool::new(false);
        let models = default_model_dir();
        if !model_present(&models) {
            download_model(&models, &cancel).unwrap();
        }
        let mut model = load(&models).unwrap();
        let started = std::time::Instant::now();
        let track = compute(
            dir.path(),
            &asset,
            &stream,
            &[(0, u64::MAX)],
            model.as_mut(),
            &cancel,
            &mut |_| {},
        )
        .unwrap();
        let bytes = track.to_bytes().len();
        println!(
            "{} mattes in {:?}, {bytes} bytes",
            track.frames.len(),
            started.elapsed()
        );
        let middle = track.at(asset.duration_us / 2).unwrap();
        let share = middle.iter().filter(|&&a| a > 127).count() as f32 / middle.len() as f32;
        println!("person covers {:.0}% of the middle frame", share * 100.0);
        let mut pgm = format!("P5 {SIZE} {SIZE} 255\n").into_bytes();
        pgm.extend(&middle);
        std::fs::write(video.with_extension("matte.pgm"), pgm).unwrap();
    }
}
