//! The sound effects library's commands (SND-3): browse, hear, add the user's own, and place
//! one in the open project as one undo step.
use super::{require_handle, AppState};
use crate::project::revision::EditDocument;
use crate::project::OpenedProject;
use crate::sequence::{Asset, Licence};
use crate::sound_library::{self as library, Sound};
use serde::Serialize;
use std::path::Path;
use std::sync::atomic::Ordering;

/// Biggest file the preview hands the window whole.
const MAX_PREVIEW_BYTES: u64 = 16 * 1024 * 1024;

pub fn sound_library_list_impl(query: Option<String>) -> Result<Vec<Sound>, String> {
    let sounds = library::list(&library::dir())?;
    Ok(library::search(sounds, query.as_deref().unwrap_or("")))
}

/// A sound as a data URL for the window to play.
pub fn sound_library_preview_impl(id: String) -> Result<String, String> {
    let sound = library::find(&library::dir(), &id)?;
    audio_data_url(
        Path::new(&sound.path),
        MAX_PREVIEW_BYTES,
        "The sound file is too big to preview",
    )
}

/// A sound file as a data URL for the window to play.
pub(crate) fn audio_data_url(path: &Path, max_bytes: u64, too_big: &str) -> Result<String, String> {
    use base64::Engine;
    let size = std::fs::metadata(path).map_err(|e| e.to_string())?.len();
    if size > max_bytes {
        return Err(too_big.into());
    }
    let mime = match path
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .as_deref()
    {
        Some("flac") => "audio/flac",
        Some("mp3") => "audio/mpeg",
        Some("ogg") | Some("opus") => "audio/ogg",
        Some("m4a") | Some("aac") => "audio/mp4",
        _ => "audio/wav",
    };
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    Ok(format!(
        "data:{mime};base64,{}",
        base64::engine::general_purpose::STANDARD.encode(bytes)
    ))
}

pub fn sound_library_add_impl(
    path: String,
    name: Option<String>,
    tags: Vec<String>,
    licence: Licence,
) -> Result<Sound, String> {
    library::add(&library::dir(), Path::new(&path), name, tags, licence)
}

pub fn sound_library_remove_impl(id: String) -> Result<(), String> {
    library::remove(&library::dir(), &id)
}

/// Runs `change` on the timeline shown: the video's, or short `short_id`'s own, which then keeps
/// the result as its own edit (as any edit made on it does). `change` gets the track ids already
/// in use anywhere in the project. Answers the whole next document.
pub(crate) fn on_shown<T>(
    document: &EditDocument,
    short_id: Option<&str>,
    change: impl FnOnce(&EditDocument, &[String]) -> Result<(EditDocument, T), String>,
) -> Result<(EditDocument, T), String> {
    let taken: Vec<String> = document.track_ids_in_use().map(String::from).collect();
    let Some(id) = short_id else {
        return change(document, &taken);
    };
    let short = document
        .shorts
        .iter()
        .find(|s| s.id == id)
        .ok_or("That short no longer exists")?;
    let timeline = crate::shorts::short_timeline(document, short)?;
    let (changed, out) = change(&timeline, &taken)?;
    let mut next = document.clone();
    next.assets = changed.assets;
    next.audio = changed.audio;
    let own = next
        .shorts
        .iter_mut()
        .find(|s| s.id == id)
        .ok_or("That short no longer exists")?;
    let noise_mutes = own.edit.take().map(|e| e.noise_mutes).unwrap_or_default();
    own.edit = Some(crate::shorts::ShortEdit {
        sequence: changed.sequence,
        noise_mutes,
    });
    Ok((next, out))
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SoundPlaced {
    pub project: OpenedProject,
    pub asset_id: String,
    pub clip_id: String,
}

/// Puts library sound `sound_id` with its loudest point at `at_us` (SND-10) on the timeline shown (the video's, or short
/// `short_id`'s), on an effects track: one undo step, importing it into the project (with its
/// licence) the first time.
pub fn project_sound_place_impl(
    state: &AppState,
    project_handle: String,
    expected_revision: u64,
    sound_id: String,
    at_us: u64,
    short_id: Option<String>,
) -> Result<SoundPlaced, String> {
    let sound = library::find(&library::dir(), &sound_id)?;
    let (project, asset_id, clip_id) = place_on_shown(
        state,
        &project_handle,
        expected_revision,
        short_id.as_deref(),
        |document, root| library::asset_for(document, root, &sound),
        |shown, asset, taken| {
            library::place(shown, asset, at_us.saturating_sub(sound.peak_us), taken)
        },
    )?;
    Ok(SoundPlaced {
        project,
        asset_id,
        clip_id,
    })
}

/// What giving the video's graphics their sounds placed, and the project when it changed.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GraphicSoundsPlaced {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub project: Option<OpenedProject>,
    /// Where, the sound's name and the graphic's.
    pub placed: Vec<(u64, String, String)>,
}

/// Each graphic on the video gets the sound its template names, at its level, where none plays
/// yet ([`crate::graphic_sounds::fill`]), in any preset; one undo step. The sounds follow their
/// graphics.
pub fn project_graphic_sounds_impl(
    state: &AppState,
    project_handle: &str,
    expected_revision: u64,
) -> Result<GraphicSoundsPlaced, String> {
    let _guard = state.command_lock.lock();
    let mut opened = state.opened_project.lock();
    let reader = opened.as_mut().ok_or("No opened project")?;
    require_handle(reader, project_handle)?;
    let root = reader.root().to_path_buf();
    let document = reader.document().clone();
    let (next, placed) = crate::graphic_sounds::fill(&document, &root, &library::dir(), |asset| {
        super::graphics::graphic_sound_source(&root, asset)
    })?;
    if placed.is_empty() {
        return Ok(GraphicSoundsPlaced {
            project: None,
            placed,
        });
    }
    let project = reader.commit_document(expected_revision, next)?;
    state
        .playback
        .lock()
        .apply_document(&reader.history().current)?;
    state.waveform_epoch.fetch_add(1, Ordering::SeqCst);
    Ok(GraphicSoundsPlaced {
        project: Some(project),
        placed,
    })
}

/// Puts a library file on the timeline shown as one undo step, importing it into the project
/// the first time (and taking an import away again when placing fails). `asset_for` finds or
/// imports it. Answers the project, the asset's id and what `place` says.
pub(crate) fn place_on_shown<T>(
    state: &AppState,
    project_handle: &str,
    expected_revision: u64,
    short_id: Option<&str>,
    asset_for: impl FnOnce(&EditDocument, &Path) -> Result<(Asset, bool), String>,
    place: impl FnOnce(&EditDocument, Asset, &[String]) -> Result<(EditDocument, T), String>,
) -> Result<(OpenedProject, String, T), String> {
    let _guard = state.command_lock.lock();
    let mut opened = state.opened_project.lock();
    let reader = opened.as_mut().ok_or("No opened project")?;
    require_handle(reader, project_handle)?;
    let root = reader.root().to_path_buf();
    let (asset, new) = asset_for(reader.document(), &root)?;
    let asset_id = asset.id.clone();
    let placed = on_shown(reader.document(), short_id, |shown, taken| {
        place(shown, asset.clone(), taken)
    })
    .and_then(|(next, out)| {
        let project = reader.commit_document(expected_revision, next)?;
        let project = match short_id {
            Some(id) => reader.short_view(id)?,
            None => project,
        };
        Ok((project, out))
    });
    let (project, out) = match placed {
        Ok(done) => done,
        Err(error) => {
            if new {
                crate::media_bin::remove_files(&root, &asset);
            }
            return Err(error);
        }
    };
    state
        .playback
        .lock()
        .apply_document(&reader.history().current)?;
    state.waveform_epoch.fetch_add(1, Ordering::SeqCst);
    Ok((project, asset_id, out))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sound_lands_on_an_effects_track_and_is_imported_once() {
        if !crate::media::ffmpeg::available() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let (host, _) = crate::mcp::tests_support::lesson(dir.path());
        let state = &host.state;
        let (handle, revision) = {
            let opened = state.opened_project.lock();
            let reader = opened.as_ref().unwrap();
            (
                reader.summary.project_handle.clone(),
                reader.summary.revision,
            )
        };
        let length = |state: &AppState| {
            state
                .opened_project
                .lock()
                .as_ref()
                .unwrap()
                .document()
                .duration_us()
        };
        let before = length(state);
        let first =
            project_sound_place_impl(state, handle.clone(), revision, "pop".into(), 500_000, None)
                .unwrap();
        let second = project_sound_place_impl(
            state,
            handle,
            first.project.revision,
            "pop".into(),
            1_000_000,
            None,
        )
        .unwrap();
        assert_eq!(first.asset_id, second.asset_id, "imported once");
        assert_eq!(length(state), before, "nothing moved");
        let opened = state.opened_project.lock();
        let document = opened.as_ref().unwrap().document();
        let asset = document.asset(&first.asset_id).unwrap();
        assert_eq!(
            asset.licence.as_ref().map(|l| l.kind),
            Some(crate::sequence::LicenceKind::Cc0)
        );
        assert!(asset
            .streams
            .iter()
            .all(|s| s.role == crate::sequence::Role::Effects));
        let (track, clip) = document.sequence.clip(&second.clip_id).unwrap();
        // Placed so its loudest point lands at 1 s (SND-10).
        let peak = library::find(&library::dir(), "pop").unwrap().peak_us;
        assert_eq!(clip.start_us, 1_000_000 - peak);
        assert_eq!(track.name, library::TRACK_NAME);
        assert_eq!(track.role, Some(crate::sequence::Role::Effects));
        // Both on the one track: the pop is short, so the second fits after the first.
        assert_eq!(track.clips.len(), 2);
    }

    /// SND-10 acceptance: a sound whose loudest point is 180 ms in starts 180 ms before its
    /// word, and in the mix its peak falls within a frame of the word.
    #[test]
    fn a_sound_s_peak_lands_on_its_word() {
        if !crate::media::ffmpeg::available() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let (host, _) = crate::mcp::tests_support::lesson(dir.path());
        let state = &host.state;
        // 0.4 s of a quiet hum with one loud spike 180 ms in.
        let rate = 48_000usize;
        let samples: Vec<i16> = (0..rate * 2 / 5)
            .map(|i| {
                if i == rate * 180 / 1000 {
                    29_000
                } else {
                    ((i as f64 * 330.0 * std::f64::consts::TAU / rate as f64).sin() * 1_500.0)
                        as i16
                }
            })
            .collect();
        let file = dir.path().join("thud.wav");
        std::fs::write(
            &file,
            crate::fixtures::generate_pcm16_wav(rate as u32, 1, &samples),
        )
        .unwrap();
        let lib = library::dir();
        let sound = library::add(
            &lib,
            &file,
            Some("Peak test thud".into()),
            vec!["test".into()],
            crate::sequence::Licence {
                kind: crate::sequence::LicenceKind::NoCredit,
                source: None,
            },
        )
        .unwrap();
        assert!(
            sound.peak_us.abs_diff(180_000) <= 1_000,
            "{}",
            sound.peak_us
        );
        let (handle, revision) = {
            let opened = state.opened_project.lock();
            let reader = opened.as_ref().unwrap();
            (
                reader.summary.project_handle.clone(),
                reader.summary.revision,
            )
        };
        // The word: 2.6 s, in the pause between the second and third phrases.
        let word_us = 2_600_000;
        let placed =
            project_sound_place_impl(state, handle, revision, sound.id.clone(), word_us, None);
        library::remove(&lib, &sound.id).unwrap();
        let placed = placed.unwrap();
        let opened = state.opened_project.lock();
        let reader = opened.as_ref().unwrap();
        let mut document = reader.document().clone();
        let (_, clip) = document.sequence.clip(&placed.clip_id).unwrap();
        assert!(
            clip.start_us.abs_diff(word_us - 180_000) <= 1_000,
            "{}",
            clip.start_us
        );
        // Only the sound, mixed.
        for track in document.sequence.tracks.iter_mut() {
            if !track.clips.iter().any(|c| c.id == placed.clip_id) {
                track.muted = true;
            }
        }
        let mixer = crate::media::audio::AudioMixer::new(reader.root(), &document).unwrap();
        let from = 2_000_000u64 * 48 / 1_000;
        let mut pcm = Vec::new();
        for chunk in 0..12u64 {
            pcm.extend(mixer.read_frames(from + chunk * 4_000, 4_000).unwrap());
        }
        let loudest = pcm
            .iter()
            .enumerate()
            .max_by_key(|(_, s)| s.unsigned_abs())
            .map(|(i, _)| i / 2)
            .unwrap();
        let peak_us = (from + loudest as u64) * 1_000 / 48;
        assert!(
            peak_us.abs_diff(word_us) <= 1_000_000 / 30,
            "the mixed peak is at {peak_us} µs, the word at {word_us}"
        );
    }

    #[test]
    fn a_sound_placed_while_a_short_shows_goes_into_the_short() {
        if !crate::media::ffmpeg::available() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let (host, _) = crate::mcp::tests_support::lesson(dir.path());
        let state = &host.state;
        let (handle, revision, recording) = {
            let opened = state.opened_project.lock();
            let reader = opened.as_ref().unwrap();
            let recording = reader
                .document()
                .sequence
                .clips()
                .next()
                .unwrap()
                .1
                .asset
                .clone();
            (
                reader.summary.project_handle.clone(),
                reader.summary.revision,
                recording,
            )
        };
        let short = crate::shorts::Short {
            id: "s1".into(),
            title: "Best bit".into(),
            source_start_us: 0,
            source_end_us: 2_000_000,
            reason: String::new(),
            layout: Default::default(),
            layouts: crate::layouts::LayoutTrack::for_short(),
            media: Some(recording),
            edit: None,
            take: None,
            caption_marks: Default::default(),
            idea: String::new(),
            pieces: Vec::new(),
            length_us: None,
            edited_start_us: None,
            edited_end_us: None,
            versions: Vec::new(),
            palette: None,
        };
        let project =
            super::super::project_shorts_set_impl(state, handle.clone(), revision, vec![short])
                .unwrap();
        let video_clips = |state: &AppState| {
            let opened = state.opened_project.lock();
            opened.as_ref().unwrap().document().sequence.clips().count()
        };
        let before = video_clips(state);
        let placed = project_sound_place_impl(
            state,
            handle,
            project.revision,
            "pop".into(),
            500_000,
            Some("s1".into()),
        )
        .unwrap();
        assert_eq!(placed.project.short_view.as_deref(), Some("s1"));
        assert!(placed.project.sequence.clip(&placed.clip_id).is_some());
        assert_eq!(video_clips(state), before, "the video is as it was");
        let opened = state.opened_project.lock();
        let document = opened.as_ref().unwrap().document();
        let own = document.shorts[0]
            .edit
            .as_ref()
            .expect("the short keeps its own edit");
        assert!(own.sequence.clip(&placed.clip_id).is_some());
        assert!(document.asset(&placed.asset_id).is_some());
    }

    /// AUTO-4: asked for sounds in a tutorial, each graphic gets its template's own, at its
    /// level and tied to it; asked again, nothing doubles.
    #[test]
    fn each_graphic_gets_its_templates_own_sound_once() {
        if !crate::media::ffmpeg::available() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let (host, _) = crate::mcp::tests_support::lesson(dir.path());
        let state = &host.state;
        let (handle, revision) = {
            let opened = state.opened_project.lock();
            let reader = opened.as_ref().unwrap();
            (
                reader.summary.project_handle.clone(),
                reader.summary.revision,
            )
        };
        let created = crate::commands::graphics::project_graphic_create_impl(
            state,
            handle.clone(),
            revision,
            "key-point".into(),
            Some("Card".into()),
            serde_json::Map::new(),
            0,
            Some(3_000_000),
        )
        .unwrap();
        let length_before = state
            .opened_project
            .lock()
            .as_ref()
            .unwrap()
            .document()
            .duration_us();
        let placed = project_graphic_sounds_impl(state, &handle, created.project.revision).unwrap();
        let names: Vec<&str> = placed.placed.iter().map(|p| p.1.as_str()).collect();
        assert_eq!(placed.placed.len(), 1, "{names:?}");
        let revision = placed.project.unwrap().revision;
        let again = project_graphic_sounds_impl(state, &handle, revision).unwrap();
        assert!(again.project.is_none() && again.placed.is_empty());
        let opened = state.opened_project.lock();
        let document = opened.as_ref().unwrap().document();
        assert_eq!(document.duration_us(), length_before, "nothing moved");
        let sound = document
            .sequence
            .clips()
            .map(|(_, c)| c)
            .find(|c| c.follows.is_some())
            .expect("the sound follows its graphic");
        assert_eq!(sound.mix.gain_db, crate::graphics::templates::SOUND_DB);
        let asset = document.asset(&sound.asset).unwrap();
        let wanted =
            crate::sound_library::find(&crate::sound_library::dir(), "whoosh-soft").unwrap();
        assert_eq!(asset.name, wanted.name, "key-point's own sound");
    }
}
