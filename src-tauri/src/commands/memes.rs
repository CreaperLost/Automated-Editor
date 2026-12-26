//! The meme clips library's commands: browse, preview, add the user's own, and place one over
//! the open project's picture as one undo step.
use super::sounds::{place_on_shown, SoundPlaced};
use super::AppState;
use crate::meme_library::{self as library, Meme};
use crate::sequence::Licence;
use std::path::Path;

/// Biggest file the preview hands the window whole.
const MAX_PREVIEW_BYTES: u64 = 24 * 1024 * 1024;

pub fn meme_library_list_impl(query: Option<String>) -> Result<Vec<Meme>, String> {
    let memes = library::list(&library::dir());
    Ok(library::search(memes, query.as_deref().unwrap_or("")))
}

/// A clip as a data URL for the window to play.
pub fn meme_library_preview_impl(id: String) -> Result<String, String> {
    use base64::Engine;
    let meme = library::find(&library::dir(), &id)?;
    let size = std::fs::metadata(&meme.path)
        .map_err(|e| e.to_string())?
        .len();
    if size > MAX_PREVIEW_BYTES {
        return Err("The clip is too big to preview".into());
    }
    let mime = match Path::new(&meme.path)
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .as_deref()
    {
        Some("webm") => "video/webm",
        Some("mov") => "video/quicktime",
        _ => "video/mp4",
    };
    let bytes = std::fs::read(&meme.path).map_err(|e| e.to_string())?;
    Ok(format!(
        "data:{mime};base64,{}",
        base64::engine::general_purpose::STANDARD.encode(bytes)
    ))
}

pub fn meme_library_add_impl(
    path: String,
    name: Option<String>,
    tags: Vec<String>,
    licence: Licence,
) -> Result<Meme, String> {
    library::add(&library::dir(), Path::new(&path), name, tags, licence)
}

pub fn meme_library_remove_impl(id: String) -> Result<(), String> {
    library::remove(&library::dir(), &id)
}

/// Lays clip `meme_id` over the whole frame from `at_us` (for `length_us`, or its own length)
/// on the timeline shown: one undo step, importing it with its licence the first time.
pub fn project_meme_place_impl(
    state: &AppState,
    project_handle: String,
    expected_revision: u64,
    meme_id: String,
    at_us: u64,
    length_us: Option<u64>,
    short_id: Option<String>,
) -> Result<SoundPlaced, String> {
    let meme = library::find(&library::dir(), &meme_id)?;
    let (project, asset_id, clip_id) = place_on_shown(
        state,
        &project_handle,
        expected_revision,
        short_id.as_deref(),
        |document, root| library::asset_for(document, root, &meme),
        |shown, asset, taken| library::place(shown, asset, at_us, length_us, taken),
    )?;
    Ok(SoundPlaced {
        project,
        asset_id,
        clip_id,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_clip_is_placed_over_the_picture_for_the_length_asked_and_nothing_moves() {
        if !crate::media::ffmpeg::available() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let (host, _) = crate::mcp::tests_support::lesson(dir.path());
        let state = &host.state;
        let (handle, revision, before) = {
            let opened = state.opened_project.lock();
            let reader = opened.as_ref().unwrap();
            (
                reader.summary.project_handle.clone(),
                reader.summary.revision,
                reader.document().duration_us(),
            )
        };
        let meme = meme_library_add_impl(
            library::tests::fixture().to_string_lossy().into_owned(),
            None,
            vec!["laugh".into()],
            Licence {
                kind: crate::sequence::LicenceKind::NoCredit,
                source: None,
            },
        )
        .unwrap();
        let placed = project_meme_place_impl(
            state,
            handle,
            revision,
            meme.id.clone(),
            500_000,
            Some(900_000),
            None,
        )
        .unwrap();
        let opened = state.opened_project.lock();
        let document = opened.as_ref().unwrap().document();
        assert_eq!(document.duration_us(), before);
        let (track, clip) = document.sequence.clip(&placed.clip_id).unwrap();
        assert_eq!(track.name, library::TRACK_NAME);
        assert_eq!((clip.start_us, clip.duration_us), (500_000, 900_000));
        assert!(meme_library_preview_impl(meme.id.clone())
            .unwrap()
            .starts_with("data:video/mp4;base64,"));
        meme_library_remove_impl(meme.id.clone()).unwrap();
        assert!(meme_library_preview_impl(meme.id).is_err());
    }
}
