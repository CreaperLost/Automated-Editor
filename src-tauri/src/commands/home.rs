//! Home and the recordings list (STU-2, STU-4): thin calls over [`crate::home`], and putting a
//! recording in the open video.
use super::{require_handle, AppState};
use crate::home::{self, HomeVideo, Recording};
use crate::project::OpenedProject;
use crate::sequence::edit::SequenceEdit;
use crate::sequence::{Role, TrackKind};
use std::path::{Path, PathBuf};

fn picture_cache() -> PathBuf {
    crate::transcript::settings::config_dir().join("cache/pictures")
}

/// Every project in the usual folders, with the `recent` ones kept elsewhere.
pub fn home_videos_impl(recent: Vec<String>) -> Vec<HomeVideo> {
    home::videos(
        &[super::default_projects_dir(), crate::faceless::home()],
        &recent,
    )
}

pub fn recordings_list_impl() -> Vec<Recording> {
    home::recordings(&home::recordings_dir())
}

/// Where the 10-second check records, emptied, and how long it records (TRY-1).
pub fn recording_try_plan_impl() -> Result<crate::try_take::TryPlan, String> {
    crate::try_take::plan()
}

/// What is wrong with the 10-second check's recording at `path`; the recording is deleted.
pub fn recording_try_check_impl(path: &str) -> Result<crate::try_take::TryReport, String> {
    crate::try_take::check_and_remove(Path::new(path))
}

/// A project's or a recording's picture as a data URL.
pub fn home_picture_impl(path: &str) -> Result<Option<String>, String> {
    use base64::Engine;
    let jpeg = home::picture(&picture_cache(), Path::new(path))?;
    Ok(jpeg.map(|bytes| {
        format!(
            "data:image/jpeg;base64,{}",
            base64::engine::general_purpose::STANDARD.encode(bytes)
        )
    }))
}

/// Puts the recording in `path` at the end of the open video, in line with the parts before it.
/// One already imported and not on the timeline is placed; one that plays already is refused.
pub fn project_recording_add_impl(
    state: &AppState,
    project_handle: String,
    path: String,
) -> Result<OpenedProject, String> {
    let wanted = dunce::canonicalize(&path).map_err(|_| "That recording is no longer there")?;
    // (its asset, whether it plays), once it is in the project.
    let find = || -> Result<(u64, Option<(String, bool)>), String> {
        let opened = state.opened_project.lock();
        let reader = opened.as_ref().ok_or("No opened project")?;
        require_handle(reader, &project_handle)?;
        let document = reader.document();
        let asset = document
            .assets
            .iter()
            .find(|a| a.is_recording() && dunce::canonicalize(&a.path).is_ok_and(|p| p == wanted));
        let plays = |id: &str| document.sequence.clips().any(|(_, c)| c.asset == id);
        Ok((
            document.revision,
            asset.map(|a| (a.id.clone(), plays(&a.id))),
        ))
    };
    let (revision, known) = find()?;
    match known {
        Some((_, true)) => return Err("This recording is already in the video".into()),
        Some((_, false)) => {}
        None => {
            super::project_media_import_impl(state, project_handle.clone(), revision, vec![path])?;
        }
    }
    let asset_id = find()?.1.ok_or("The recording did not import")?.0;
    place_at_end(state, &project_handle, asset_id)
        .map_err(|e| format!("The recording is in Media, but not on the timeline: {e}"))
}

/// Puts media `asset_id` at the end of the open video, on the track the parts before it show
/// their screen on, so the parts follow each other.
fn place_at_end(
    state: &AppState,
    project_handle: &str,
    asset_id: String,
) -> Result<OpenedProject, String> {
    let _guard = state.command_lock.lock();
    let mut opened = state.opened_project.lock();
    let reader = opened.as_mut().ok_or("No opened project")?;
    require_handle(reader, project_handle)?;
    let document = reader.document();
    // The track the parts before it show their screen on, so the parts follow each other.
    let screens = |asset: &str, stream: &str| {
        document.asset(asset).is_some_and(|a| {
            a.is_recording()
                && a.streams
                    .iter()
                    .any(|s| s.id == stream && s.role == Role::Screen)
        })
    };
    let track_id = document
        .sequence
        .tracks
        .iter()
        .find(|t| {
            t.kind == TrackKind::Video && t.clips.iter().any(|c| screens(&c.asset, &c.stream))
        })
        .map(|t| t.id.clone());
    let edit = SequenceEdit::PlaceAsset {
        asset_id,
        at_us: document.sequence.duration_us(),
        track_id,
        streams: Vec::new(),
        range: None,
    };
    let revision = document.revision;
    super::edit_sequence_locked(state, reader, revision, &edit, None)
}

/// A new stream (STU-11): its project in the projects folder, holding its plan. Nothing opens.
pub fn live_plan_create_impl(
    title: &str,
    plan: crate::live::Plan,
    channel: Option<&str>,
) -> Result<HomeVideo, String> {
    let folder = crate::live::create(&super::default_projects_dir(), title, plan, channel)?;
    home::video(&folder).ok_or_else(|| "The stream's project did not save".into())
}

/// Keeps the plan of the stream in `path`.
pub fn live_plan_save_impl(path: &str, plan: crate::live::Plan) -> Result<HomeVideo, String> {
    let folder = Path::new(path);
    crate::live::save(folder, plan)?;
    home::video(folder).ok_or_else(|| "That folder is not a video's project".into())
}

/// Downloads the finished stream at `request`'s link into the open video and puts it at the
/// end of its timeline.
pub fn project_stream_from_link_impl(
    state: &AppState,
    project_handle: String,
    request: &crate::web_video::Request,
    progress: &dyn Fn(f64, &str),
    stop: &dyn Fn() -> bool,
) -> Result<OpenedProject, String> {
    let (_, _, id) = super::project_media_from_link_impl(
        state,
        project_handle.clone(),
        request,
        progress,
        stop,
    )?;
    let id = id.ok_or("The stream was downloaded already: it is in Media")?;
    progress(0.97, "Putting it on the timeline");
    place_at_end(state, &project_handle, id)
        .map_err(|e| format!("The stream is in Media, but not on the timeline: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::{create_project_impl, open_project_impl};

    /// The parts of a video land one after the other, each once, and the recording is only read.
    #[test]
    fn recordings_added_from_the_record_page_follow_each_other() {
        let dir = tempfile::tempdir().unwrap();
        let first = crate::smoke::recording(&dir.path().join("a"));
        let second = crate::smoke::recording(&dir.path().join("b"));
        let state = AppState::new();
        let home = dir.path().join("projects").to_string_lossy().into_owned();
        let made = create_project_impl(&state, "Parts", Some(&home), None, None).unwrap();
        let handle = made.project_handle.clone();
        let add = |path: &Path| {
            project_recording_add_impl(&state, handle.clone(), path.to_string_lossy().into_owned())
        };
        assert_eq!(add(&first).unwrap().duration_us, 6_000_000);
        let both = add(&second).unwrap();
        assert_eq!(both.duration_us, 12_000_000);
        assert_eq!(both.assets.len(), 2);
        // Both screens on one track, one after the other.
        let screens = both
            .sequence
            .tracks
            .iter()
            .find(|t| t.kind == TrackKind::Video)
            .unwrap();
        let starts: Vec<u64> = screens.clips.iter().map(|c| c.start_us).collect();
        assert_eq!(starts, [0, 6_000_000]);
        assert!(add(&second).unwrap_err().contains("already in the video"));

        let path = made.project_path.unwrap();
        assert_eq!(
            home::video(Path::new(&path)).unwrap().stage,
            home::Stage::Recorded
        );
        *state.opened_project.lock() = None;
        assert_eq!(open_project_impl(&state, path).unwrap().assets.len(), 2);
    }
}
