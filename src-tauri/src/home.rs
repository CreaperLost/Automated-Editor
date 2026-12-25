//! Home (STU-2) and the recordings on the Record page (STU-4): what the window shows with no
//! project open. Everything is read from the folders as they are; nothing is opened, locked or
//! changed, and a video's stage is worked out from what its project holds, never typed in.
use crate::project::folder::{load_project_file, PROJECT_FILE};
use crate::sequence::AssetKind;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

/// The most videos Home lists.
const MAX_VIDEOS: usize = 300;
/// Pictures kept in the app's cache; the oldest go first.
const MAX_PICTURES: usize = 400;
const PICTURE_HEIGHT: u32 = 270;

/// How far a video is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Stage {
    /// No footage yet.
    Idea,
    /// Footage is in, and nothing is cut or added.
    Recorded,
    Editing,
    /// Exported, and the edit is still the one that was exported.
    Ready,
    /// Sent to YouTube (published, scheduled or on its way).
    Published,
}

/// One project, as Home lists it.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HomeVideo {
    pub path: String,
    pub name: String,
    pub stage: Stage,
    /// Its folder is gone (moved, or on a drive that is not connected).
    pub missing: bool,
    /// When the edit last changed, milliseconds since 1970.
    pub changed_at_ms: u64,
    /// How long the edit plays.
    pub duration_us: u64,
    /// The recording folders it uses.
    pub recordings: Vec<String>,
    /// Shorts made from a take, and clips cut from the video.
    pub shorts: usize,
    pub clips: usize,
    /// When the video was last exported, local time, and whether the edit changed since.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exported_at: Option<String>,
    pub changed_since_export: bool,
    /// Its latest upload: `published`, `scheduled`, `submitted` or `submitting`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub upload: Option<String>,
    /// `private`, `public` or `unlisted`, as YouTube last said.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub visibility: Option<String>,
    /// `long` or `short`, for a faceless video.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub faceless: Option<&'static str>,
}

/// The parts of `project.json` Home needs; the rest is skipped, so a list of projects reads
/// fast and one with a field this version does not know still shows.
#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Edit {
    revision: u64,
    assets: Vec<Footage>,
    sequence: Timeline,
    zooms: Vec<serde::de::IgnoredAny>,
    chapters: Vec<serde::de::IgnoredAny>,
    effects: Vec<serde::de::IgnoredAny>,
    shorts: Vec<ShortKind>,
}

#[derive(Deserialize)]
struct Footage {
    kind: AssetKind,
    #[serde(default)]
    path: String,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Timeline {
    tracks: Vec<Row>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Row {
    clips: Vec<Piece>,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Piece {
    asset: String,
    stream: String,
    start_us: u64,
    duration_us: u64,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct ShortKind {
    take: Option<serde::de::IgnoredAny>,
}

impl Edit {
    fn duration_us(&self) -> u64 {
        let clips = self.sequence.tracks.iter().flat_map(|t| &t.clips);
        clips
            .map(|c| c.start_us.saturating_add(c.duration_us))
            .max()
            .unwrap_or(0)
    }

    fn has_footage(&self) -> bool {
        self.assets
            .iter()
            .any(|a| matches!(a.kind, AssetKind::Recording | AssetKind::Video))
    }

    /// Whether anything was cut or added: footage that only lies there whole is not an edit.
    fn worked_on(&self) -> bool {
        let mut seen = HashSet::new();
        let cut = self
            .sequence
            .tracks
            .iter()
            .flat_map(|t| &t.clips)
            .any(|c| !seen.insert((&c.asset, &c.stream)));
        let graphics = self.assets.iter().any(|a| a.kind == AssetKind::Graphic);
        cut || graphics
            || !self.zooms.is_empty()
            || !self.chapters.is_empty()
            || !self.effects.is_empty()
            || !self.shorts.is_empty()
    }
}

/// An ended export, as `exports.json` keeps it.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Export {
    request: ExportOf,
    state: String,
    #[serde(default)]
    revision: u64,
    #[serde(default)]
    finished_at: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ExportOf {
    #[serde(default)]
    short_id: Option<serde::de::IgnoredAny>,
    /// Subtitles, a transcript or sound beside the video: not the video.
    #[serde(default)]
    file: Option<serde::de::IgnoredAny>,
}

fn modified_ms(path: &Path) -> Option<u64> {
    let at = std::fs::metadata(path).ok()?.modified().ok()?;
    Some(at.duration_since(UNIX_EPOCH).ok()?.as_millis() as u64)
}

fn folder_label(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.to_string_lossy().into_owned())
}

/// The project in `root` as Home shows it; `None` when the folder holds no project.
pub fn video(root: &Path) -> Option<HomeVideo> {
    let file = load_project_file(root).ok().flatten()?;
    // Never edited: there is no project.json, and the recording it starts from is named here.
    let edit: Edit = crate::files::load_json(&root.join("project.json")).unwrap_or_default();
    let mut recordings: Vec<String> = edit
        .assets
        .iter()
        .filter(|a| a.kind == AssetKind::Recording)
        .map(|a| a.path.clone())
        .collect();
    if edit.assets.is_empty() {
        recordings.extend(file.recording.clone());
    }
    let exports: Vec<Export> =
        crate::files::load_json(&root.join(crate::export::deliveries::FILE)).unwrap_or_default();
    let exported = exports
        .iter()
        .filter(|e| {
            e.state == "completed" && e.request.short_id.is_none() && e.request.file.is_none()
        })
        .max_by_key(|e| e.revision);
    let upload = crate::publish::uploads(root)
        .into_iter()
        .rfind(|u| u.target == "video" && !matches!(u.status.as_str(), "failed" | "draft"));
    let changed_since_export = exported.is_some_and(|e| e.revision < edit.revision);
    let production = crate::faceless::load(root);
    let stage = if upload.is_some() {
        Stage::Published
    } else if exported.is_some() && !changed_since_export {
        Stage::Ready
    } else if edit.worked_on() || (edit.duration_us() > 0 && !edit.has_footage()) {
        Stage::Editing
    } else if edit.has_footage() || !recordings.is_empty() {
        Stage::Recorded
    } else {
        Stage::Idea
    };
    let shorts = edit.shorts.iter().filter(|s| s.take.is_some()).count();
    Some(HomeVideo {
        path: root.to_string_lossy().into_owned(),
        name: file.name,
        stage,
        missing: false,
        changed_at_ms: modified_ms(&root.join("project.json"))
            .or_else(|| modified_ms(&root.join(PROJECT_FILE)))
            .unwrap_or(0),
        duration_us: edit.duration_us(),
        recordings,
        shorts,
        clips: edit.shorts.len() - shorts,
        exported_at: exported.and_then(|e| e.finished_at.clone()),
        changed_since_export,
        visibility: upload.as_ref().and_then(|u| u.visibility.clone()),
        upload: upload.map(|u| u.status),
        faceless: production.map(|p| p.format.label()),
    })
}

/// The same folder written two ways (`C:/a` and `c:\A\`) is one.
fn key(path: &Path) -> String {
    let text = path.to_string_lossy().replace('\\', "/");
    let text = text.trim_end_matches('/');
    if cfg!(windows) {
        text.to_lowercase()
    } else {
        text.to_string()
    }
}

fn folders_in(parent: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(parent) else {
        return Vec::new();
    };
    entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
        .collect()
}

/// Every project one folder deep in `parents`, and the `recent` ones kept elsewhere: the one
/// changed last first, those whose folder is gone at the end.
pub fn videos(parents: &[PathBuf], recent: &[String]) -> Vec<HomeVideo> {
    let mut seen = HashSet::new();
    let mut found: Vec<HomeVideo> = Vec::new();
    for folder in parents.iter().flat_map(|parent| folders_in(parent)) {
        if seen.insert(key(&folder)) {
            found.extend(video(&folder));
        }
    }
    for path in recent.iter().map(PathBuf::from) {
        if !seen.insert(key(&path)) {
            continue;
        }
        found.push(video(&path).unwrap_or_else(|| HomeVideo {
            path: path.to_string_lossy().into_owned(),
            name: folder_label(&path),
            stage: Stage::Idea,
            missing: true,
            changed_at_ms: 0,
            duration_us: 0,
            recordings: Vec::new(),
            shorts: 0,
            clips: 0,
            exported_at: None,
            changed_since_export: false,
            upload: None,
            visibility: None,
            faceless: None,
        }));
    }
    found.sort_by_key(|v| (v.missing, std::cmp::Reverse(v.changed_at_ms)));
    found.truncate(MAX_VIDEOS);
    found
}

/// A recording made with AeroShoot.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Recording {
    pub path: String,
    /// The folder's name, which is what the user renames.
    pub name: String,
    pub created_at_ms: u64,
    /// Without its pauses.
    pub duration_us: u64,
    /// It ended as it should; not while it is being made, or when the computer went off.
    pub finished: bool,
    pub screen: bool,
    pub camera: bool,
    pub microphone: bool,
    pub computer_sound: bool,
}

/// Where AeroShoot saves: `Documents/AeroShootRec`.
pub fn recordings_dir() -> PathBuf {
    dirs::document_dir()
        .or_else(|| dirs::home_dir().map(|h| h.join("Documents")))
        .unwrap_or_else(std::env::temp_dir)
        .join("AeroShootRec")
}

/// The recording in `root`; `None` for any other folder.
pub fn recording(root: &Path) -> Option<Recording> {
    use crate::project::TrackType;
    if root.join(PROJECT_FILE).exists() {
        return None;
    }
    let manifest = manifest(root)?;
    let has = |kind: TrackType| manifest.tracks.iter().any(|t| t.track_type == kind);
    let created = chrono::DateTime::parse_from_rfc3339(&manifest.created_at)
        .map(|at| at.timestamp_millis().max(0) as u64)
        .ok()
        .or_else(|| modified_ms(&root.join("manifest.json")));
    Some(Recording {
        path: root.to_string_lossy().into_owned(),
        name: folder_label(root).trim_end_matches(".aero").to_string(),
        created_at_ms: created.unwrap_or(0),
        duration_us: match manifest.active_duration_us {
            0 => manifest.duration_us,
            active => active,
        },
        finished: manifest.duration_us > 0,
        screen: has(TrackType::Screen),
        camera: has(TrackType::Webcam),
        microphone: has(TrackType::MicAudio),
        computer_sound: has(TrackType::SystemAudio),
    })
}

fn manifest(root: &Path) -> Option<crate::project::ProjectManifest> {
    crate::files::load_json(&root.join("manifest.json"))
}

/// The recordings in `parent`, newest first.
pub fn recordings(parent: &Path) -> Vec<Recording> {
    let mut found: Vec<Recording> = folders_in(parent)
        .iter()
        .filter_map(|folder| recording(folder))
        .collect();
    found.sort_by_key(|r| std::cmp::Reverse(r.created_at_ms));
    found
}

/// The first free "<video> - Part N" in `parent`, as George names the parts of a video.
pub fn next_part(parent: &Path, video: &str) -> String {
    let taken: HashSet<String> = folders_in(parent)
        .iter()
        .map(|f| folder_label(f).trim_end_matches(".aero").to_lowercase())
        .collect();
    (1..)
        .map(|n| format!("{video} - Part {n}"))
        .find(|name| !taken.contains(&name.to_lowercase()))
        .unwrap_or_default()
}

/// Where a folder's picture comes from: an image, or a video and the time in it.
enum Picture {
    Image(PathBuf),
    Frame(PathBuf, u64),
}

/// The first file of a recording's `kind` picture (`screen` or `webcam`), a little way in.
fn recording_picture(root: &Path) -> Option<Picture> {
    let one_file_us = |files: &[PathBuf]| match files.len() {
        1 => manifest(root).map_or(2_000_000, |m| m.duration_us / 3),
        _ => 2_000_000,
    };
    ["screen", "webcam"].iter().find_map(|kind| {
        let mut files: Vec<PathBuf> = std::fs::read_dir(root.join("media").join(kind))
            .ok()?
            .filter_map(Result::ok)
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("mp4")))
            .collect();
        files.sort();
        let at = one_file_us(&files);
        Some(Picture::Frame(files.into_iter().next()?, at))
    })
}

fn picture_of(root: &Path) -> Option<Picture> {
    if load_project_file(root).ok().flatten().is_none() {
        return recording_picture(root);
    }
    let package = crate::publish::package(root, "video");
    if let Some(drawn) = crate::publish::thumbnail_path(root, &package) {
        return Some(Picture::Image(drawn));
    }
    let video = video(root)?;
    if let Some(found) = video
        .recordings
        .iter()
        .find_map(|folder| recording_picture(Path::new(folder)))
    {
        return Some(found);
    }
    let edit: Edit = crate::files::load_json(&root.join("project.json"))?;
    edit.assets.into_iter().find_map(|a| {
        let path = root.join(&a.path);
        match a.kind {
            AssetKind::Video if path.is_file() => Some(Picture::Frame(path, 2_000_000)),
            AssetKind::Image if path.is_file() => Some(Picture::Image(path)),
            _ => None,
        }
    })
}

/// A small JPEG of a project (its thumbnail, else its footage) or a recording, kept in `cache`
/// (never in the project or the recording). `None` when there is nothing to show.
pub fn picture(cache: &Path, folder: &Path) -> Result<Option<Vec<u8>>, String> {
    let Some(source) = picture_of(folder) else {
        return Ok(None);
    };
    let (file, at_us) = match &source {
        Picture::Image(file) => (file, 0),
        Picture::Frame(file, at) => (file, *at),
    };
    let size = std::fs::metadata(file).map_err(|e| e.to_string())?.len();
    let stamp = format!(
        "v1\n{}\n{size}\n{:?}\n{at_us}",
        file.display(),
        modified_ms(file)
    );
    let name: String = Sha256::digest(stamp.as_bytes())[..12]
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    let kept = cache.join(format!("{name}.jpg"));
    if let Ok(bytes) = std::fs::read(&kept) {
        if !bytes.is_empty() {
            return Ok(Some(bytes));
        }
    }
    let jpeg = match &source {
        Picture::Image(file) => crate::media::ffmpeg::still_jpeg(file, PICTURE_HEIGHT * 16 / 9)?,
        Picture::Frame(file, at) => crate::media::ffmpeg::thumbnail_jpeg(file, *at, PICTURE_HEIGHT)
            .or_else(|_| crate::media::ffmpeg::thumbnail_jpeg(file, 0, PICTURE_HEIGHT))?,
    };
    // Not kept is only slower next time.
    if std::fs::create_dir_all(cache).is_ok() && crate::files::write_atomic(&kept, &jpeg).is_ok() {
        drop_oldest(cache);
    }
    Ok(Some(jpeg))
}

/// Keeps the newest [`MAX_PICTURES`] of the app's own pictures.
fn drop_oldest(cache: &Path) {
    let Ok(entries) = std::fs::read_dir(cache) else {
        return;
    };
    let mut files: Vec<(u64, PathBuf)> = entries
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "jpg"))
        .map(|p| (modified_ms(&p).unwrap_or(0), p))
        .collect();
    if files.len() <= MAX_PICTURES {
        return;
    }
    files.sort();
    for (_, path) in &files[..files.len() - MAX_PICTURES] {
        let _ = std::fs::remove_file(path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::folder::create_project_folder;
    use serde_json::json;

    fn write(root: &Path, name: &str, value: serde_json::Value) {
        crate::files::save_json(&root.join(name), &value).unwrap();
    }

    fn footage(revision: u64, clips: serde_json::Value) -> serde_json::Value {
        json!({
            "revision": revision,
            "assets": [{ "id": "rec-1", "kind": "recording", "path": "/rec/one" }],
            "sequence": { "tracks": [{ "clips": clips }] },
        })
    }

    fn stage(root: &Path) -> Stage {
        video(root).unwrap().stage
    }

    /// The stage follows what the project holds, from an empty folder to an upload.
    #[test]
    fn a_videos_stage_is_worked_out_from_its_project() {
        let dir = tempfile::tempdir().unwrap();
        let root = create_project_folder(dir.path(), "Myths", None).unwrap();
        assert_eq!(stage(&root), Stage::Idea);

        let whole = json!([{ "asset": "rec-1", "stream": "screen", "startUs": 0, "durationUs": 9_000_000 }]);
        write(&root, "project.json", footage(2, whole));
        let shown = video(&root).unwrap();
        assert_eq!(shown.stage, Stage::Recorded, "whole footage is not an edit");
        assert_eq!(shown.duration_us, 9_000_000);
        assert_eq!(shown.recordings, ["/rec/one"]);

        let cut = json!([
            { "asset": "rec-1", "stream": "screen", "startUs": 0, "durationUs": 2_000_000 },
            { "asset": "rec-1", "stream": "screen", "startUs": 2_000_000, "durationUs": 3_000_000 }
        ]);
        write(&root, "project.json", footage(5, cut.clone()));
        assert_eq!(stage(&root), Stage::Editing);

        // A cancelled export, a clip's and a subtitle file don't make the video ready.
        let export = |state: &str, revision: u64, request: serde_json::Value| json!({ "state": state, "revision": revision, "request": request, "finishedAt": "2026-12-24 01:03" });
        let mut exports = vec![
            export("cancelled", 5, json!({})),
            export("completed", 5, json!({ "shortId": "clip-1" })),
            export("completed", 5, json!({ "file": "srt" })),
        ];
        write(&root, "exports.json", json!(exports));
        assert_eq!(stage(&root), Stage::Editing);
        exports.push(export("completed", 5, json!({})));
        write(&root, "exports.json", json!(exports));
        assert_eq!(stage(&root), Stage::Ready);

        // Edited since: back to editing, and it says why.
        write(&root, "project.json", footage(6, cut));
        let shown = video(&root).unwrap();
        assert_eq!(shown.stage, Stage::Editing);
        assert!(shown.changed_since_export);

        // A clip's upload is not the video's.
        let upload = |target: &str, status: &str| {
            json!({ "id": "u", "target": target, "file": "", "title": "", "channel": "",
                "release": { "kind": "private" }, "key": "", "attemptedAt": "2026-12-23T12:45:20Z",
                "status": status, "visibility": "private" })
        };
        write(
            &root,
            "publish/uploads.json",
            json!([
                upload("clip-1", "published"),
                upload("video", "failed"),
                upload("video", "draft")
            ]),
        );
        assert_eq!(stage(&root), Stage::Editing);
        write(
            &root,
            "publish/uploads.json",
            json!([upload("video", "published")]),
        );
        let shown = video(&root).unwrap();
        assert_eq!(shown.stage, Stage::Published);
        assert_eq!(shown.visibility.as_deref(), Some("private"));
    }

    /// A project made from a recording and never edited has no project.json yet.
    #[test]
    fn a_new_project_with_a_recording_is_recorded() {
        let dir = tempfile::tempdir().unwrap();
        let take = crate::smoke::recording(dir.path());
        let root = create_project_folder(dir.path(), "New", Some(&take)).unwrap();
        let shown = video(&root).unwrap();
        assert_eq!(shown.stage, Stage::Recorded);
        assert_eq!(shown.recordings.len(), 1);
    }

    #[test]
    fn home_lists_each_project_once_and_keeps_a_recent_one_that_is_gone() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("AeroEdits");
        let one = create_project_folder(&home, "One", None).unwrap();
        let away = create_project_folder(&dir.path().join("Else"), "Away", None).unwrap();
        std::fs::create_dir_all(home.join("Not a project")).unwrap();
        let recent = [
            one.to_string_lossy().replace('\\', "/"),
            away.to_string_lossy().into_owned(),
            dir.path().join("Gone").to_string_lossy().into_owned(),
        ];
        let listed = videos(&[home], &recent);
        let mut names: Vec<_> = listed.iter().map(|v| v.name.as_str()).collect();
        assert_eq!(names.pop(), Some("Gone"), "missing ones come last");
        assert!(listed[2].missing);
        names.sort();
        assert_eq!(names, ["Away", "One"]);
    }

    #[test]
    fn recordings_are_listed_with_what_they_hold() {
        let dir = tempfile::tempdir().unwrap();
        let take = crate::smoke::recording(dir.path());
        create_project_folder(dir.path(), "A project", None).unwrap();
        let before = std::fs::read_dir(&take).unwrap().count();
        let listed = recordings(dir.path());
        assert_eq!(listed.len(), 1, "a project is not a recording");
        let shown = &listed[0];
        assert!(shown.finished && shown.screen && shown.microphone);
        assert!(!shown.camera && !shown.computer_sound);
        assert_eq!(shown.duration_us, 6_000_000);
        assert_eq!(std::fs::read_dir(&take).unwrap().count(), before);
    }

    #[test]
    fn the_next_part_is_the_first_free_number() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(next_part(dir.path(), "GTA 6"), "GTA 6 - Part 1");
        std::fs::create_dir(dir.path().join("GTA 6 - Part 1")).unwrap();
        std::fs::create_dir(dir.path().join("gta 6 - part 2.aero")).unwrap();
        assert_eq!(next_part(dir.path(), "GTA 6"), "GTA 6 - Part 3");
    }

    /// The picture comes from the footage, and is kept in the app's cache, not beside it.
    #[test]
    fn a_picture_is_made_once_and_kept_away_from_the_recording() {
        if crate::media::ffmpeg::ffmpeg_path().is_err() {
            eprintln!("SKIPPED: FFmpeg not found");
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let take = crate::smoke::recording(dir.path());
        let root = create_project_folder(dir.path(), "New", Some(&take)).unwrap();
        let cache = dir.path().join("cache");
        let first = picture(&cache, &root).unwrap().unwrap();
        assert_eq!(first[..2], [0xff, 0xd8], "a JPEG");
        assert_eq!(picture(&cache, &take).unwrap().unwrap(), first);
        assert_eq!(std::fs::read_dir(&cache).unwrap().count(), 1);
        assert!(!take.join("cache/thumbs").exists());
        let empty = create_project_folder(dir.path(), "Empty", None).unwrap();
        assert!(picture(&cache, &empty).unwrap().is_none());
    }
}
