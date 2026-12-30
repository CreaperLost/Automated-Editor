//! Research on a video from a link (RES-1): an agent studies someone else's video to understand
//! what it says and how it is made. yt-dlp downloads it into the app's data folder (never into
//! a project), up to 720p. The transcript comes from the site's own subtitles when it has them
//! (free and instant), else from Parakeet on this computer, else from Scribe online when the
//! agent asks. Cuts, dissolves and the picture's change come from one pass
//! ([`transitions`], RES-3); frames are read at exact times. The
//! agent's notes are kept beside the video, for the style work that reads them later.
//!
//! One folder per video, named by the site's id: `video.*`, `video.info.json` (yt-dlp's),
//! the subtitle file, `research.json` (what the tool knows), `transcript.json` and `notes.md`.
use crate::media::transition_looks;
pub use crate::media::transitions::CHANGE_STEP_US;
use crate::media::transitions::{self, Move, Transition};
use crate::project::reader::SegmentSummary;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Overrides where research is kept.
pub const ENV: &str = "AEROEDITS_RESEARCH_DIR";
/// Enough to read text on a screen recording, at a third of 1080p's bytes.
const MAX_HEIGHT: u32 = 720;
const META: &str = "research.json";
const TRANSCRIPT: &str = "transcript.json";
const NOTES: &str = "notes.md";
/// A pause this long starts a new transcript line.
const LINE_GAP_US: u64 = 1_500_000;
/// The most words on one transcript line.
const LINE_WORDS: usize = 25;
/// A line ending a sentence closes once it has this many words.
const SENTENCE_WORDS: usize = 6;

/// What is known about one researched video.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Research {
    pub id: String,
    /// The video's page.
    pub url: String,
    /// The links it was asked for by, so asking again finds it.
    #[serde(default)]
    pub asked: Vec<String>,
    pub title: String,
    #[serde(default)]
    pub channel: Option<String>,
    pub duration_us: u64,
    /// `YYYY-MM-DD`.
    #[serde(default)]
    pub uploaded: Option<String>,
    #[serde(default)]
    pub views: Option<u64>,
    #[serde(default)]
    pub description: String,
    /// The site's categories, e.g. `Gaming`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub categories: Vec<String>,
    #[serde(default)]
    pub chapters: Vec<Chapter>,
    /// The video file's name in the folder.
    pub video: String,
    /// Where the transcript came from, once there is one.
    #[serde(default)]
    pub transcript: Option<String>,
    /// Cuts and dissolves, once found ([`transitions::measure`]).
    #[serde(default)]
    pub transitions: Option<Vec<Transition>>,
    /// Zooms and pans inside shots, found with the transitions (RES-4).
    #[serde(default)]
    pub moves: Option<Vec<Move>>,
    /// How much the picture changes, one value every [`CHANGE_STEP_US`] (0 still to 255),
    /// found with the transitions.
    #[serde(default)]
    pub change: Option<Vec<u8>>,
    /// Each shot's type as the agent named it from the frames (RES-8), one of [`SHOT_TYPES`],
    /// in order; `None` for a shot not named yet. Dropped when the shots are found again.
    #[serde(default)]
    pub shot_types: Option<Vec<Option<String>>>,
    /// Which cut finder found them ([`CUT_FINDER`]).
    #[serde(default)]
    pub cut_finder: u32,
    /// Which namer named the fast transitions ([`LOOK_NAMER`]).
    #[serde(default)]
    pub look_namer: u32,
    /// When it was downloaded (RFC 3339).
    #[serde(default)]
    pub researched: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Chapter {
    pub start_us: u64,
    pub title: String,
}

/// One line of the transcript.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Line {
    pub start_us: u64,
    pub end_us: u64,
    pub text: String,
}

/// A timed piece of text, a word or a subtitle line, before pieces are grouped into lines.
#[derive(Clone, Debug, PartialEq)]
struct Piece {
    start_us: u64,
    end_us: u64,
    text: String,
}

/// Raised when cuts are found another way: a video researched before gets its cuts found again,
/// unless its shots are named already (the names belong to the shots found then).
pub const CUT_FINDER: u32 = 2;

/// Raised when fast transitions get new names: the ones left unnamed before are read again.
pub const LOOK_NAMER: u32 = 2;

/// Where research is kept.
pub fn root() -> PathBuf {
    if let Some(dir) = std::env::var_os(ENV).filter(|d| !d.is_empty()) {
        return PathBuf::from(dir);
    }
    dirs::data_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("AeroEdits")
        .join("research")
}

/// The folder of research `id`, which must be one of ours.
pub fn folder(root: &Path, id: &str) -> Result<PathBuf, String> {
    let fine = !id.is_empty()
        && id.len() <= 128
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'));
    let dir = root.join(id);
    if !fine || !dir.join(META).is_file() {
        return Err(format!(
            "No research {id}; `list` names the videos researched"
        ));
    }
    Ok(dir)
}

pub fn load(root: &Path, id: &str) -> Result<Research, String> {
    let dir = folder(root, id)?;
    crate::files::load_json::<Research>(&dir.join(META))
        .ok_or_else(|| format!("{}'s research.json could not be read", id))
}

fn save(dir: &Path, research: &Research) -> Result<(), String> {
    crate::files::save_json(&dir.join(META), research)
}

/// Every researched video, newest first.
pub fn list(root: &Path) -> Vec<Research> {
    let mut all: Vec<Research> = std::fs::read_dir(root)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| crate::files::load_json::<Research>(&entry.path().join(META)))
        .collect();
    all.sort_by(|a, b| b.researched.cmp(&a.researched));
    all
}

/// The research already made for `url`.
pub fn find_by_url(root: &Path, url: &str) -> Option<Research> {
    let url = url.trim();
    list(root)
        .into_iter()
        .find(|r| r.url == url || r.asked.iter().any(|a| a == url))
}

pub fn transcript(root: &Path, id: &str) -> Result<Option<Vec<Line>>, String> {
    let dir = folder(root, id)?;
    Ok(crate::files::load_json::<Vec<Line>>(&dir.join(TRANSCRIPT)))
}

pub fn notes(root: &Path, id: &str) -> Result<Option<String>, String> {
    let dir = folder(root, id)?;
    Ok(std::fs::read_to_string(dir.join(NOTES))
        .ok()
        .filter(|n| !n.trim().is_empty()))
}

pub fn save_notes(root: &Path, id: &str, text: &str) -> Result<PathBuf, String> {
    let path = folder(root, id)?.join(NOTES);
    std::fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(path)
}

/// What `get` did besides downloading.
#[derive(Debug, Default)]
pub struct Got {
    pub research: Research,
    pub folder: PathBuf,
    /// It was researched before and nothing was downloaded.
    pub reused: bool,
    /// Why there is no transcript, or what went wrong with the shots.
    pub problems: Vec<String>,
}

/// Researches `url`: downloads it (unless it was researched before), then fills in what is
/// missing: the transcript (subtitles, Parakeet, then Scribe online when `online`) and, for
/// videos up to `shots_up_to_us` long, the shots.
pub fn get(
    root: &Path,
    url: &str,
    online: bool,
    shots_up_to_us: u64,
    progress: &dyn Fn(f64, &str),
    stop: &dyn Fn() -> bool,
    cancel: &std::sync::atomic::AtomicBool,
) -> Result<Got, String> {
    crate::web_video::check_link(url.trim())?;
    let (mut research, dir, reused) = match find_by_url(root, url) {
        Some(found) => {
            let dir = folder(root, &found.id)?;
            (found, dir, true)
        }
        None => {
            let (research, dir) = download(root, url.trim(), progress, stop)?;
            (research, dir, false)
        }
    };
    let mut problems = Vec::new();
    if !dir.join(TRANSCRIPT).is_file() || research.transcript.is_none() {
        if stop() {
            return Err("Stopped".into());
        }
        match transcribe(&dir, &research, online, progress, cancel) {
            Ok((lines, source)) => {
                crate::files::save_json(&dir.join(TRANSCRIPT), &lines)?;
                research.transcript = Some(source);
            }
            Err(error) => problems.push(error),
        }
    }
    let shots = shots(
        &mut research,
        &dir,
        shots_up_to_us,
        &mut problems,
        progress,
        stop,
    );
    // Saved after a stop too: else the transcript's source is lost and the next `get` transcribes
    // again (Scribe is paid), and the cuts found and transitions named so far go with it.
    save(&dir, &research)?;
    shots?;
    Ok(Got {
        research,
        folder: dir,
        reused,
        problems,
    })
}

/// Finds the shots of a video up to `up_to_us` long, and names its fast transitions. A stop
/// leaves what was found in `research`.
fn shots(
    research: &mut Research,
    dir: &Path,
    up_to_us: u64,
    problems: &mut Vec<String>,
    progress: &dyn Fn(f64, &str),
    stop: &dyn Fn() -> bool,
) -> Result<(), String> {
    if research.duration_us > up_to_us {
        return Ok(());
    }
    if !is_measured(research) {
        progress(0.9, "Finding cuts, dissolves and camera moves");
        match transitions::measure(&dir.join(&research.video), stop) {
            Ok(found) => keep(research, found),
            Err(error) if stop() => return Err(error),
            Err(error) => problems.push(error),
        }
    }
    name_looks(research, dir, stop).map(|_| ())
}

/// Research `id` with its cuts, dissolves, camera moves and change curve, finding and keeping them when
/// missing.
pub fn measured(root: &Path, id: &str, stop: &dyn Fn() -> bool) -> Result<Research, String> {
    let mut research = load(root, id)?;
    let dir = folder(root, id)?;
    let known = is_measured(&research);
    if !known {
        let found = transitions::measure(&dir.join(&research.video), stop)?;
        keep(&mut research, found);
    }
    let named = name_looks(&mut research, &dir, stop);
    // Saved after a stop too: the cuts just found and the transitions named so far are kept.
    if !matches!(named, Ok(false)) || !known {
        save(&dir, &research)?;
    }
    named?;
    Ok(research)
}

/// Names the fast transitions not read yet; whether there were any.
fn name_looks(
    research: &mut Research,
    dir: &Path,
    stop: &dyn Fn() -> bool,
) -> Result<bool, String> {
    let video = dir.join(&research.video);
    let all = research.transitions.as_deref_mut().unwrap_or_default();
    if research.look_namer != LOOK_NAMER {
        research.look_namer = LOOK_NAMER;
        all.iter_mut()
            .filter(|t| t.look == Some(transition_looks::Look::Unnamed))
            .for_each(|t| t.look = None);
    }
    let unread = |t: &Transition| t.kind == transitions::Kind::Fast && t.look.is_none();
    if !all.iter().any(unread) {
        return Ok(false);
    }
    transition_looks::name(&video, all, stop)?;
    Ok(true)
}

fn is_measured(research: &Research) -> bool {
    research.transitions.is_some()
        && research.change.is_some()
        && research.moves.is_some()
        && (research.cut_finder == CUT_FINDER || research.shot_types.is_some())
}

fn keep(research: &mut Research, found: transitions::Measured) {
    // Named for the shots found before: they may not line up with these.
    research.shot_types = None;
    research.cut_finder = CUT_FINDER;
    research.transitions = Some(found.transitions);
    research.moves = Some(found.moves);
    research.change = Some(found.change);
}

impl Research {
    /// Where shots start (µs), first shot not included, once the transitions are found.
    pub fn shot_starts(&self) -> Option<Vec<u64>> {
        self.transitions
            .as_ref()
            .map(|all| all.iter().map(Transition::shot_start).collect())
    }

    /// Every shot as `[start, end)` (µs), in order, once the transitions are found.
    pub fn shot_spans(&self) -> Option<Vec<(u64, u64)>> {
        let end = self.duration_us.max(1);
        let mut edges = vec![0];
        edges.extend(
            self.shot_starts()?
                .into_iter()
                .filter(|&s| s > 0 && s < end),
        );
        edges.push(end);
        Some(edges.windows(2).map(|w| (w[0], w[1])).collect())
    }
}

/// The types a shot is named as (RES-8): a few, so videos compare.
pub const SHOT_TYPES: [&str; 9] = [
    "talking head",
    "screen",
    "card",
    "word card",
    "map",
    "picture",
    "diagram",
    "b-roll",
    "other",
];

/// `name` as one of [`SHOT_TYPES`].
pub fn shot_type(name: &str) -> Result<&'static str, String> {
    let name = name.trim().to_lowercase().replace(['_', '-'], " ");
    SHOT_TYPES
        .iter()
        .find(|t| t.replace('-', " ") == name)
        .copied()
        .ok_or_else(|| {
            format!(
                "\"{name}\" is not a shot type; use one of: {}",
                SHOT_TYPES.join(", ")
            )
        })
}

/// One shot type's count, share of the running time and average length.
#[derive(Clone, Debug, PartialEq)]
pub struct ShotMix {
    pub kind: &'static str,
    pub shots: usize,
    /// Of the whole video's running time.
    pub share: f64,
    pub average_us: u64,
}

/// The mix of shot types in `spans` named `types` (in order), most time first, and the
/// average shot length over every shot.
pub fn shot_mix(spans: &[(u64, u64)], types: &[Option<String>]) -> (Vec<ShotMix>, u64) {
    let total: u64 = spans.iter().map(|(a, b)| b - a).sum::<u64>().max(1);
    let mut mix: Vec<ShotMix> = SHOT_TYPES
        .iter()
        .filter_map(|&kind| {
            let lengths: Vec<u64> = spans
                .iter()
                .zip(types)
                .filter(|(_, t)| t.as_deref() == Some(kind))
                .map(|((a, b), _)| b - a)
                .collect();
            let time: u64 = lengths.iter().sum();
            (!lengths.is_empty()).then(|| ShotMix {
                kind,
                shots: lengths.len(),
                share: time as f64 / total as f64,
                average_us: time / lengths.len() as u64,
            })
        })
        .collect();
    mix.sort_by(|a, b| b.share.total_cmp(&a.share));
    (mix, total / spans.len().max(1) as u64)
}

/// Names the shots of research `id` starting at `first` (an index) as `types`, in order.
pub fn name_shots(root: &Path, id: &str, first: usize, types: &[&str]) -> Result<Research, String> {
    let dir = folder(root, id)?;
    let mut research = load(root, id)?;
    let count = research
        .shot_spans()
        .ok_or("Its shots are not found yet")?
        .len();
    if first + types.len() > count {
        return Err(format!("It has {count} shots"));
    }
    let named = research.shot_types.get_or_insert_with(|| vec![None; count]);
    named.resize(count, None);
    for (n, kind) in types.iter().enumerate() {
        named[first + n] = Some(kind.to_string());
    }
    save(&dir, &research)?;
    Ok(research)
}

/// Downloads `url` into its own folder under `root`, with yt-dlp's info file.
fn download(
    root: &Path,
    url: &str,
    progress: &dyn Fn(f64, &str),
    stop: &dyn Fn() -> bool,
) -> Result<(Research, PathBuf), String> {
    std::fs::create_dir_all(root).map_err(|e| format!("{}: {e}", root.display()))?;
    let scaled = |f: f64, m: &str| progress(f * 0.6, m);
    let ffmpeg = crate::media::ffmpeg::ffmpeg_path().ok();
    let saved = crate::web_video::with_ytdlp(&scaled, |program, node| {
        crate::web_video::run(
            program,
            &download_args(url, root, ffmpeg, node),
            &scaled,
            stop,
        )
    })?;
    let video = PathBuf::from(&saved.filepath);
    let dir = video
        .parent()
        .filter(|d| video.is_file() && d.parent() == Some(root))
        .ok_or_else(|| {
            format!(
                "yt-dlp said it saved {}, but it isn't in the research folder",
                saved.filepath
            )
        })?
        .to_path_buf();
    let info: Value = std::fs::read_to_string(dir.join("video.info.json"))
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or(Value::Null);
    let mut research = from_info(&info, url);
    research.id = dir
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    research.video = video
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    if research.duration_us == 0 {
        research.duration_us = crate::media::ffmpeg::duration_us(&video).unwrap_or(0);
    }
    if research.title.is_empty() {
        research.title = saved.title.unwrap_or_else(|| research.id.clone());
    }
    research.researched = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
    save(&dir, &research)?;
    Ok((research, dir))
}

/// yt-dlp's arguments: the video up to [`MAX_HEIGHT`] and its info file into `<root>/<id>/`.
fn download_args(
    url: &str,
    root: &Path,
    ffmpeg: Option<&Path>,
    node: Option<&Path>,
) -> Vec<String> {
    let mut args: Vec<String> = [
        "--no-playlist",
        "--newline",
        "--progress",
        "--no-mtime",
        "--windows-filenames",
        "--write-info-json",
        "--merge-output-format",
        "mp4",
    ]
    .map(String::from)
    .to_vec();
    args.push("-S".into());
    args.push(format!("res:{MAX_HEIGHT},vcodec:h264,acodec:aac"));
    args.extend(crate::web_video::print_saved());
    args.push("-P".into());
    args.push(root.display().to_string());
    args.push("-o".into());
    args.push("%(id)s/video.%(ext)s".into());
    if let Some(ffmpeg) = ffmpeg {
        args.push("--ffmpeg-location".into());
        args.push(ffmpeg.display().to_string());
    }
    if let Some(node) = node {
        args.push("--js-runtimes".into());
        args.push(format!("node:{}", node.display()));
    }
    args.push("--".into());
    args.push(url.into());
    args
}

/// What yt-dlp's info file says about the video.
fn from_info(info: &Value, asked: &str) -> Research {
    let text = |key: &str| info.get(key).and_then(Value::as_str).map(str::to_string);
    let us = |v: &Value| v.as_f64().filter(|s| *s >= 0.0).map(|s| (s * 1e6) as u64);
    let url = text("webpage_url").unwrap_or_else(|| asked.to_string());
    Research {
        url: url.clone(),
        asked: if url == asked {
            Vec::new()
        } else {
            vec![asked.to_string()]
        },
        title: text("title").unwrap_or_default(),
        channel: text("channel").or_else(|| text("uploader")),
        duration_us: info.get("duration").and_then(us).unwrap_or(0),
        uploaded: text("upload_date")
            .filter(|d| d.len() == 8 && d.chars().all(|c| c.is_ascii_digit()))
            .map(|d| format!("{}-{}-{}", &d[..4], &d[4..6], &d[6..])),
        views: info.get("view_count").and_then(Value::as_u64),
        description: text("description").unwrap_or_default(),
        categories: info
            .get("categories")
            .and_then(Value::as_array)
            .map(|c| {
                c.iter()
                    .filter_map(Value::as_str)
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default(),
        chapters: info
            .get("chapters")
            .and_then(Value::as_array)
            .map(|chapters| {
                chapters
                    .iter()
                    .filter_map(|c| {
                        Some(Chapter {
                            start_us: c.get("start_time").and_then(us)?,
                            title: c.get("title")?.as_str()?.to_string(),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default(),
        ..Default::default()
    }
}

/// The subtitles to read, and whether they are the site's automatic ones: the uploader's own
/// in the video's language, English or Greek first; else the automatic ones in the language
/// spoken (YouTube's `-orig` of that language: a video dubbed by YouTube lists an `-orig` for
/// every dub), then English.
fn pick_subtitles(info: &Value) -> Option<(String, bool)> {
    let keys = |field: &str| -> Vec<String> {
        info.get(field)
            .and_then(Value::as_object)
            .map(|m| {
                m.keys()
                    .filter(|k| !k.starts_with("live_chat"))
                    .cloned()
                    .collect()
            })
            .unwrap_or_default()
    };
    let spoken = info
        .get("language")
        .and_then(Value::as_str)
        .map(|l| l.split('-').next().unwrap_or(l).to_string());
    let base = |k: &str| k.split('-').next().unwrap_or(k).to_string();
    let manual = keys("subtitles");
    let by_language = |list: &[String], lang: &str| list.iter().find(|k| base(k) == lang).cloned();
    let mut wanted: Vec<String> = spoken.iter().cloned().collect();
    wanted.extend(["en".to_string(), "el".to_string()]);
    if let Some(found) = wanted
        .iter()
        .find_map(|lang| by_language(&manual, lang))
        .or_else(|| manual.first().cloned())
    {
        return Some((found, false));
    }
    let auto = keys("automatic_captions");
    let orig = |lang: &str| auto.iter().find(|k| **k == format!("{lang}-orig")).cloned();
    spoken
        .as_deref()
        .and_then(orig)
        .or_else(|| {
            let origs: Vec<&String> = auto.iter().filter(|k| k.ends_with("-orig")).collect();
            match origs.as_slice() {
                [only] => Some((*only).clone()),
                _ => None,
            }
        })
        .or_else(|| spoken.as_deref().and_then(|l| by_language(&auto, l)))
        .or_else(|| auto.iter().find(|k| *k == "en").cloned())
        .map(|k| (k, true))
}

/// Downloads the chosen subtitles from the saved info file (no second page fetch). Their
/// failure (YouTube limits subtitle requests) only means there are none.
fn fetch_subtitles(dir: &Path, lang: &str, auto: bool) -> Option<PathBuf> {
    let (program, node) = crate::web_video::with_ytdlp(&|_, _| {}, |program, node| {
        Ok((program.to_path_buf(), node.map(Path::to_path_buf)))
    })
    .ok()?;
    let mut command = Command::new(program);
    command
        .args(["--skip-download", "--no-mtime", "--load-info-json"])
        .arg(dir.join("video.info.json"))
        .arg(if auto {
            "--write-auto-subs"
        } else {
            "--write-subs"
        })
        .args(["--sub-langs", lang, "--sub-format", "json3/vtt/srt/best"])
        .arg("-o")
        .arg(dir.join("video.%(ext)s"));
    if let Some(node) = node {
        command
            .arg("--js-runtimes")
            .arg(format!("node:{}", node.display()));
    }
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    crate::graphics::runtime::hide_window(&mut command);
    let _ = command.status();
    ["json3", "vtt", "srt"]
        .iter()
        .map(|ext| dir.join(format!("video.{lang}.{ext}")))
        .find(|p| p.is_file())
}

/// The transcript's lines and where they came from.
fn transcribe(
    dir: &Path,
    research: &Research,
    online: bool,
    progress: &dyn Fn(f64, &str),
    cancel: &std::sync::atomic::AtomicBool,
) -> Result<(Vec<Line>, String), String> {
    progress(0.62, "Looking for subtitles");
    let info: Value = std::fs::read_to_string(dir.join("video.info.json"))
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or(Value::Null);
    if let Some((lang, auto)) = pick_subtitles(&info) {
        if let Some(path) = fetch_subtitles(dir, &lang, auto) {
            let text = std::fs::read_to_string(&path).unwrap_or_default();
            let pieces = if path.extension().is_some_and(|e| e == "json3") {
                parse_json3(&text)
            } else {
                parse_cues(&text)
            };
            if !pieces.is_empty() {
                let who = if auto {
                    "the site's automatic ones"
                } else {
                    "made by the uploader"
                };
                return Ok((lines(pieces), format!("subtitles ({lang}, {who})")));
            }
        }
    }
    speech_to_text(dir, research, online, progress, cancel)
}

/// Transcribes the sound with Parakeet here, or with Scribe through OpenRouter when Parakeet
/// can't and `online`.
fn speech_to_text(
    dir: &Path,
    research: &Research,
    online: bool,
    progress: &dyn Fn(f64, &str),
    cancel: &std::sync::atomic::AtomicBool,
) -> Result<(Vec<Line>, String), String> {
    use crate::transcript::parakeet::{self, ParakeetTranscriber};
    use crate::transcript::provider::{transcribe_segments, ChunkTranscriber};
    use crate::transcript::settings;
    let config_dir = settings::config_dir();
    let config = settings::load_settings(&config_dir);
    let local = parakeet::compiled_in() && config.parakeet_model.present(&config.parakeet_dir());
    let mut transcriber: Box<dyn ChunkTranscriber> = if local {
        progress(0.65, "Loading the Parakeet model");
        Box::new(ParakeetTranscriber::new(
            config.parakeet_model,
            &config.parakeet_dir(),
        )?)
    } else if online {
        let (key, _) = settings::openrouter_key(&config_dir).ok_or(
            "No subtitles, no Parakeet model here and no OpenRouter key: add one in \
             transcription settings",
        )?;
        Box::new(
            crate::transcript::elevenlabs::ScribeTranscriber::via_openrouter(
                key,
                None,
                Vec::new(),
            )?,
        )
    } else {
        return Err(
            "The video has no subtitles and Parakeet isn't installed here, so there is no \
             transcript. Call `get` again with `online: true` to transcribe it with Scribe \
             (about $0.20 an hour of sound, on the OpenRouter key), after the user says yes."
                .into(),
        );
    };
    progress(0.66, "Reading the sound");
    let wav = dir.join("audio.wav");
    crate::media::ffmpeg::extract_audio_wav(&dir.join(&research.video), 0, &wav)?;
    let segment = SegmentSummary {
        track_id: "audio".into(),
        relative_path: "audio.wav".into(),
        start_us: 0,
        end_us: research.duration_us,
        size_bytes: std::fs::metadata(&wav).map(|m| m.len()).unwrap_or(0),
        media_timescale: 48_000,
        media_start_value: 0,
        host_anchor_us: 0,
        is_keyframe_start: None,
        available: true,
    };
    let label = transcriber.kind().label();
    let output = transcribe_segments(
        transcriber.as_mut(),
        dir,
        "audio",
        &[segment],
        cancel,
        &mut |p| progress(0.66 + 0.22 * p.fraction, &p.message),
    );
    let _ = std::fs::remove_file(&wav);
    let output = output?;
    let mut source = label.to_string();
    if let Some(cost) = output.cost_usd {
        source.push_str(&format!(", ${cost:.2}"));
    }
    let pieces = output
        .transcript
        .words
        .into_iter()
        .map(|w| Piece {
            start_us: w.source_start_us,
            end_us: w.source_end_us,
            text: w.text,
        })
        .collect();
    Ok((lines(pieces), source))
}

/// YouTube's `json3` subtitles: events of segments, each timed from its event's start.
fn parse_json3(text: &str) -> Vec<Piece> {
    let Ok(doc) = serde_json::from_str::<Value>(text) else {
        return Vec::new();
    };
    let mut pieces: Vec<Piece> = Vec::new();
    // Styled subtitles (word by word, with an outline layer) send each event twice.
    let mut seen: std::collections::HashSet<(u64, String)> = std::collections::HashSet::new();
    for event in doc
        .get("events")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let start = event.get("tStartMs").and_then(Value::as_u64).unwrap_or(0);
        // The same words at the same time, whichever pen draws them.
        let said: String = event
            .get("segs")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|seg| seg.get("utf8").and_then(Value::as_str))
            .collect();
        if !seen.insert((start, said)) {
            continue;
        }
        let end = start
            + event
                .get("dDurationMs")
                .and_then(Value::as_u64)
                .unwrap_or(0);
        for seg in event
            .get("segs")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let words = seg
                .get("utf8")
                .and_then(Value::as_str)
                .unwrap_or("")
                .replace('\n', " ")
                .replace(
                    ['\u{200b}', '\u{200c}', '\u{200d}', '\u{2060}', '\u{feff}'],
                    "",
                );
            let words = words.trim();
            if words.is_empty() {
                continue;
            }
            let at = start + seg.get("tOffsetMs").and_then(Value::as_u64).unwrap_or(0);
            pieces.push(Piece {
                start_us: at * 1000,
                end_us: end.max(at) * 1000,
                text: words.to_string(),
            });
        }
    }
    pieces.sort_by_key(|p| p.start_us);
    // A piece ends where the next one starts, when that is sooner.
    for i in 1..pieces.len() {
        let next = pieces[i].start_us;
        let piece = &mut pieces[i - 1];
        if next >= piece.start_us && next < piece.end_us {
            piece.end_us = next;
        }
    }
    pieces
}

/// WebVTT or SRT cues. YouTube's automatic WebVTT repeats the previous line in each cue, so a
/// line said just before is left out.
fn parse_cues(text: &str) -> Vec<Piece> {
    let mut pieces: Vec<Piece> = Vec::new();
    let mut times: Option<(u64, u64)> = None;
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() {
            times = None;
            continue;
        }
        if let Some((from, to)) = line.split_once("-->") {
            let to = to.split_whitespace().next().unwrap_or("");
            times = cue_time(from.trim()).zip(cue_time(to));
            continue;
        }
        let Some((start_us, end_us)) = times else {
            continue;
        };
        let words = unescape(&strip_tags(line));
        let words = words.trim();
        if words.is_empty() || pieces.last().is_some_and(|p| p.text == words) {
            continue;
        }
        pieces.push(Piece {
            start_us,
            end_us,
            text: words.to_string(),
        });
    }
    pieces
}

/// `hh:mm:ss.mmm`, `mm:ss.mmm` or SRT's `hh:mm:ss,mmm` in µs.
fn cue_time(text: &str) -> Option<u64> {
    let text = text.replace(',', ".");
    let mut seconds = 0.0;
    for part in text.split(':') {
        seconds = seconds * 60.0 + part.trim().parse::<f64>().ok()?;
    }
    (seconds >= 0.0).then(|| (seconds * 1e6).round() as u64)
}

fn strip_tags(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut inside = false;
    for c in text.chars() {
        match c {
            '<' => inside = true,
            '>' if inside => inside = false,
            c if !inside => out.push(c),
            _ => {}
        }
    }
    out
}

fn unescape(text: &str) -> String {
    text.replace("&nbsp;", " ")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&amp;", "&")
}

/// Pieces grouped into lines: a new line after a pause, a finished sentence or
/// [`LINE_WORDS`] words.
fn lines(pieces: Vec<Piece>) -> Vec<Line> {
    let mut out: Vec<Line> = Vec::new();
    let mut words = 0;
    for piece in pieces {
        let count = piece.text.split_whitespace().count();
        let new_line = match out.last() {
            None => true,
            Some(line) => {
                let ends_sentence = line.text.ends_with(['.', '?', '!']);
                piece.start_us.saturating_sub(line.end_us) > LINE_GAP_US
                    || words + count > LINE_WORDS
                    || (ends_sentence && words >= SENTENCE_WORDS)
            }
        };
        if new_line {
            out.push(Line {
                start_us: piece.start_us,
                end_us: piece.end_us,
                text: piece.text,
            });
            words = count;
        } else if let Some(line) = out.last_mut() {
            line.text.push(' ');
            line.text.push_str(&piece.text);
            line.end_us = line.end_us.max(piece.end_us);
            words += count;
        }
    }
    out
}

/// Where to show `count` frames between `from_us` and `to_us`: spread evenly, or one in the
/// middle of each shot (the longest ones when there are more shots than frames).
pub fn frame_times(from_us: u64, to_us: u64, count: usize, shots: Option<&[u64]>) -> Vec<u64> {
    let span = to_us.saturating_sub(from_us);
    if span == 0 || count == 0 {
        return vec![from_us];
    }
    match shots {
        Some(starts) => {
            let inside: Vec<u64> = starts
                .iter()
                .filter(|&&s| s > from_us && s < to_us)
                .map(|s| s - from_us)
                .collect();
            crate::media::shots::board_times(&inside, span, count)
                .into_iter()
                .map(|t| t + from_us)
                .collect()
        }
        None => (0..count as u64)
            .map(|i| from_us + span * (2 * i + 1) / (2 * count as u64))
            .collect(),
    }
}

/// Notes split at `## ` headings into (name, body), names in lower case; text before the
/// first heading has the name "".
pub fn sections(notes: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    let mut name = String::new();
    let mut body = String::new();
    for line in notes.lines() {
        if let Some(heading) = line.strip_prefix("## ") {
            if !name.is_empty() || !body.trim().is_empty() {
                out.push((name, body.trim().to_string()));
            }
            name = heading.trim().to_lowercase();
            body = String::new();
        } else {
            body.push_str(line);
            body.push('\n');
        }
    }
    if !name.is_empty() || !body.trim().is_empty() {
        out.push((name, body.trim().to_string()));
    }
    out
}

/// `notes` with section `name` replaced by `body` (added when missing; `card` goes first,
/// after any untitled lead).
pub fn set_section(notes: &str, name: &str, body: &str) -> String {
    let name = name.trim().trim_start_matches('#').trim().to_lowercase();
    let mut all = sections(notes);
    match all.iter_mut().find(|(n, _)| *n == name) {
        Some(found) => found.1 = body.trim().to_string(),
        // After an untitled lead, which would otherwise read as the card's.
        None if name == "card" => {
            let at = usize::from(all.first().is_some_and(|(n, _)| n.is_empty()));
            all.insert(at, (name, body.trim().to_string()))
        }
        None => all.push((name, body.trim().to_string())),
    }
    all.iter()
        .map(|(n, b)| {
            if n.is_empty() {
                format!("{b}\n")
            } else {
                format!("## {n}\n{b}\n")
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// The frame of research `id` at `at_us`, `width` pixels wide.
pub fn frame(root: &Path, research: &Research, at_us: u64, width: u32) -> Result<Vec<u8>, String> {
    let dir = folder(root, &research.id)?;
    crate::media::ffmpeg::frame_jpeg(&dir.join(&research.video), at_us, width)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn json3_segments_are_timed_from_their_event() {
        let doc = json!({ "events": [
            { "tStartMs": 1000, "dDurationMs": 3000, "segs": [
                { "utf8": "hello" }, { "utf8": " world", "tOffsetMs": 500 } ] },
            { "tStartMs": 2000, "dDurationMs": 10, "aAppend": 1, "segs": [{ "utf8": "\n" }] },
            { "tStartMs": 4000, "dDurationMs": 1000, "segs": [{ "utf8": "again." }] }
        ]});
        let pieces = parse_json3(&doc.to_string());
        let texts: Vec<_> = pieces.iter().map(|p| p.text.as_str()).collect();
        assert_eq!(texts, ["hello", "world", "again."]);
        assert_eq!(
            (pieces[0].start_us, pieces[0].end_us),
            (1_000_000, 1_500_000)
        );
        assert_eq!(
            (pieces[1].start_us, pieces[1].end_us),
            (1_500_000, 4_000_000)
        );
    }

    #[test]
    fn styled_json3_says_each_word_once_without_zero_width_spaces() {
        let segs = r#"[{"utf8":"\u200b"},{"utf8":"\u200b \u200bAll "},{"utf8":"right, "},{"utf8":"cops."},{"utf8":"\u200b \u200b"}]"#;
        // The second copy is the outline layer: another pen, the same words.
        let outlined = segs.replace(r#""utf8""#, r#""pPenId":2,"utf8""#);
        let doc = format!(
            r#"{{"events":[{{"tStartMs":1000,"dDurationMs":900,"segs":{segs}}},
                {{"tStartMs":1000,"dDurationMs":900,"segs":{outlined}}}]}}"#
        );
        let text: Vec<String> = parse_json3(&doc).into_iter().map(|p| p.text).collect();
        assert_eq!(text, ["All", "right,", "cops."]);
    }

    #[test]
    fn automatic_webvtt_says_each_line_once_without_tags() {
        let vtt = "WEBVTT\nKind: captions\n\n\
            00:00:01.000 --> 00:00:03.000 align:start position:0%\n\
            so<00:00:01.500><c> today</c> &amp; then\n\n\
            00:00:03.000 --> 00:00:05.000 align:start position:0%\n\
            so today &amp; then\n\
            we<c> build</c>\n\n\
            1\n00:01:02,500 --> 00:01:04,000\nAn SRT cue\n";
        let pieces = parse_cues(vtt);
        let texts: Vec<_> = pieces.iter().map(|p| p.text.as_str()).collect();
        assert_eq!(texts, ["so today & then", "we build", "An SRT cue"]);
        assert_eq!(pieces[1].start_us, 3_000_000);
        assert_eq!(pieces[2].start_us, 62_500_000);
    }

    #[test]
    fn lines_break_at_pauses_sentences_and_length() {
        let piece = |s: f64, text: &str| Piece {
            start_us: (s * 1e6) as u64,
            end_us: (s * 1e6) as u64 + 300_000,
            text: text.into(),
        };
        let mut pieces = vec![
            piece(0.0, "one two three"),
            piece(0.4, "four five six."),
            piece(0.8, "next"),
            piece(5.0, "after a pause"),
        ];
        pieces.extend((0..30).map(|i| piece(6.0 + i as f64 * 0.2, "w")));
        let lines = lines(pieces);
        assert_eq!(lines[0].text, "one two three four five six.");
        assert_eq!(lines[1].text, "next");
        assert_eq!(lines[2].text.split_whitespace().count(), LINE_WORDS);
        assert!(lines[2].text.starts_with("after a pause w"));
    }

    #[test]
    fn the_uploaders_subtitles_win_then_the_spoken_languages_automatic_ones() {
        let info = json!({
            "language": "en",
            "subtitles": { "live_chat": [], "de": [], "en-GB": [] },
            "automatic_captions": { "en-orig": [], "en": [] }
        });
        assert_eq!(pick_subtitles(&info), Some(("en-GB".into(), false)));
        let auto = json!({ "automatic_captions": { "fr": [], "el-orig": [], "en": [] } });
        assert_eq!(pick_subtitles(&auto), Some(("el-orig".into(), true)));
        // Dubbed by YouTube: an `-orig` for every dub; the spoken language's is the one.
        let dubbed = json!({ "language": "en-US", "automatic_captions":
            { "ar-orig": [], "bn-orig": [], "en-orig": [], "fr-orig": [], "en": [] } });
        assert_eq!(pick_subtitles(&dubbed), Some(("en-orig".into(), true)));
        let english = json!({ "automatic_captions": { "fr": [], "en": [] } });
        assert_eq!(pick_subtitles(&english), Some(("en".into(), true)));
        assert_eq!(pick_subtitles(&json!({})), None);
    }

    #[test]
    fn the_info_file_gives_title_chapters_and_date() {
        let info = json!({
            "id": "abc", "title": "T", "uploader": "U", "duration": 61.5,
            "upload_date": "20250301", "view_count": 12, "categories": ["Gaming"],
            "webpage_url": "https://www.youtube.com/watch?v=abc",
            "chapters": [{ "start_time": 0.0, "title": "Intro" },
                         { "start_time": 20.25, "title": "Build" }]
        });
        let r = from_info(&info, "https://youtu.be/abc");
        assert_eq!(r.channel.as_deref(), Some("U"));
        assert_eq!(r.duration_us, 61_500_000);
        assert_eq!(r.uploaded.as_deref(), Some("2025-03-01"));
        assert_eq!(r.chapters[1].start_us, 20_250_000);
        assert_eq!(r.asked, ["https://youtu.be/abc"]);
        assert_eq!(r.categories, ["Gaming"]);
    }

    #[test]
    fn research_is_found_again_by_either_link_and_ids_stay_inside() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("abc");
        std::fs::create_dir_all(&dir).unwrap();
        let research = Research {
            id: "abc".into(),
            url: "https://www.youtube.com/watch?v=abc".into(),
            asked: vec!["https://youtu.be/abc".into()],
            ..Default::default()
        };
        save(&dir, &research).unwrap();
        assert!(find_by_url(root.path(), "https://youtu.be/abc").is_some());
        assert!(find_by_url(root.path(), " https://www.youtube.com/watch?v=abc").is_some());
        assert!(find_by_url(root.path(), "https://youtu.be/other").is_none());
        assert!(folder(root.path(), "../abc").is_err());
        assert!(folder(root.path(), "nope").is_err());
        save_notes(root.path(), "abc", "fast cuts").unwrap();
        assert_eq!(
            notes(root.path(), "abc").unwrap().as_deref(),
            Some("fast cuts")
        );
    }

    #[test]
    fn a_stop_while_naming_transitions_keeps_the_ones_named() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("abc");
        std::fs::create_dir_all(&dir).unwrap();
        let clip = Path::new(env!("CARGO_MANIFEST_DIR")).join("../test/fixtures/clip.mp4");
        std::fs::copy(clip, dir.join("video.mp4")).unwrap();
        crate::files::save_json(&dir.join(TRANSCRIPT), &Vec::<Line>::new()).unwrap();
        let fast = |i: u64| Transition {
            kind: transitions::Kind::Fast,
            start_us: 500_000 + i * 200_000,
            end_us: 600_000 + i * 200_000,
            look: None,
        };
        let research = Research {
            id: "abc".into(),
            url: "https://www.youtube.com/watch?v=dQw4w9WgXcQ".into(),
            video: "video.mp4".into(),
            duration_us: 6_000_000,
            transcript: Some("subtitles (en, made by the uploader)".into()),
            transitions: Some((0..20).map(fast).collect()),
            moves: Some(Vec::new()),
            change: Some(Vec::new()),
            cut_finder: CUT_FINDER,
            ..Default::default()
        };
        save(&dir, &research).unwrap();
        // The first batch is read, then the user stops.
        let asked = std::cell::Cell::new(0);
        let stop = || {
            asked.set(asked.get() + 1);
            asked.get() > 1
        };
        let cancel = std::sync::atomic::AtomicBool::new(false);
        let got = get(
            root.path(),
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
            false,
            u64::MAX,
            &|_, _| {},
            &stop,
            &cancel,
        );
        assert_eq!(got.unwrap_err(), "Stopped");
        let kept = load(root.path(), "abc").unwrap();
        let named = kept
            .transitions
            .unwrap()
            .iter()
            .filter(|t| t.look.is_some())
            .count();
        assert_eq!(named, 16, "the first batch's names are kept");
        assert_eq!(kept.look_namer, LOOK_NAMER);
    }

    #[test]
    fn frames_spread_evenly_or_one_per_shot_in_the_range() {
        assert_eq!(frame_times(0, 4_000_000, 2, None), [1_000_000, 3_000_000]);
        let shots = [2_000_000, 5_000_000, 9_000_000];
        assert_eq!(
            frame_times(1_000_000, 8_000_000, 10, Some(&shots)),
            [1_500_000, 3_500_000, 6_500_000]
        );
    }

    #[test]
    fn notes_sections_are_replaced_in_place_and_the_card_comes_first() {
        let notes = "Lead line.

## Shots
0:00 face

## palette
blue
";
        assert_eq!(
            sections(notes),
            vec![
                ("".into(), "Lead line.".into()),
                ("shots".into(), "0:00 face".into()),
                ("palette".into(), "blue".into()),
            ]
        );
        let with_card = set_section(
            notes,
            "## Card",
            "A tutorial.
",
        );
        assert_eq!(
            with_card,
            "Lead line.

## card
A tutorial.

## shots
0:00 face

## palette
blue
"
        );
        let shots = set_section(
            &with_card,
            "shots",
            "0:00 face
0:04 screen",
        );
        assert_eq!(
            sections(&shots)[2],
            (
                "shots".into(),
                "0:00 face
0:04 screen"
                    .into()
            )
        );
        assert_eq!(sections(&shots).len(), 4);
        assert_eq!(
            set_section("", "music", "quiet"),
            "## music
quiet
"
        );
    }
}
