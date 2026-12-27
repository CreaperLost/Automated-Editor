//! The music library's commands (SND-3): browse, hear (downloading a built-in track the first
//! time), add the user's own (refused unless it needs no credit), and place one under the video
//! in the open project as one undo step.
use super::AppState;
use crate::music_library::{self as library, Bed, Track};
use crate::project::OpenedProject;
use crate::sequence::Licence;
use serde::Serialize;
use std::path::Path;

/// Biggest file the preview hands the window whole.
const MAX_PREVIEW_BYTES: u64 = 24 * 1024 * 1024;

pub fn music_library_list_impl(query: Option<String>) -> Result<Vec<Track>, String> {
    let tracks = library::list(&library::dir());
    Ok(library::search(tracks, query.as_deref().unwrap_or("")))
}

/// The track on disk, downloading a built-in one the first time.
pub fn music_library_fetch_impl(id: String) -> Result<Track, String> {
    let root = library::dir();
    let track = library::find(&root, &id)?;
    library::ensure(&root, &track)
}

/// A track as a data URL for the window to play.
pub fn music_library_preview_impl(id: String) -> Result<String, String> {
    let track = music_library_fetch_impl(id)?;
    super::sounds::audio_data_url(
        Path::new(&track.path),
        MAX_PREVIEW_BYTES,
        "The track is too big to preview here; add it to hear it",
    )
}

pub fn music_library_add_impl(
    path: String,
    name: Option<String>,
    tags: Vec<String>,
    licence: Licence,
) -> Result<Track, String> {
    library::add(&library::dir(), Path::new(&path), name, tags, licence)
}

pub fn music_library_update_impl(
    id: String,
    name: Option<String>,
    tags: Option<Vec<String>>,
    licence: Option<Licence>,
) -> Result<Track, String> {
    library::update(&library::dir(), &id, name, tags, licence)
}

pub fn music_library_remove_impl(id: String) -> Result<(), String> {
    library::remove(&library::dir(), &id)
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MusicPlaced {
    pub project: OpenedProject,
    pub asset_id: String,
    #[serde(flatten)]
    pub bed: Bed,
}

/// Plays library track `track_id` under `[at_us, until_us)` of the timeline shown (the video's,
/// or short `short_id`'s; to its end when not given) on a music track: one undo step, importing it into the project (with its licence)
/// the first time, and downloading a built-in track the first time it is used.
pub fn project_music_place_impl(
    state: &AppState,
    project_handle: String,
    expected_revision: u64,
    track_id: String,
    at_us: u64,
    until_us: Option<u64>,
    hard: bool,
    to_next: bool,
    short_id: Option<String>,
) -> Result<MusicPlaced, String> {
    // Downloaded before taking the project's locks: it can take a few seconds.
    let track = music_library_fetch_impl(track_id)?;
    let beats = library::beats_of(&track);
    let (project, asset_id, bed) = super::sounds::place_on_shown(
        state,
        &project_handle,
        expected_revision,
        short_id.as_deref(),
        |document, root| library::asset_for(document, root, &track),
        |shown, asset, taken| {
            library::place(
                shown,
                &track,
                asset,
                beats.as_ref(),
                at_us,
                until_us,
                hard,
                to_next,
                taken,
            )
        },
    )?;
    Ok(MusicPlaced {
        project,
        asset_id,
        bed,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A track of the user's own placed under the whole video: on a music track, repeated to
    /// fill it, faded, and the music set under the speech.
    #[test]
    fn a_track_fills_the_video_on_a_music_track() {
        if !crate::media::ffmpeg::available() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let (host, _) = crate::mcp::tests_support::lesson(dir.path());
        let state = &host.state;
        let song = dir.path().join("song.wav");
        let status = std::process::Command::new(crate::media::ffmpeg::ffmpeg_path().unwrap())
            .args([
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=330:duration=12",
            ])
            .arg(&song)
            .status()
            .unwrap();
        assert!(status.success());
        // The music library is the app's own folder, shared with other tests: one at a time.
        let _library = library::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let library_dir = library::dir();
        let mine = library::add(
            &library_dir,
            &song,
            Some("Test bed".into()),
            vec!["calm".into()],
            Licence {
                kind: crate::sequence::LicenceKind::NoCredit,
                source: None,
            },
        )
        .unwrap();
        let (handle, revision, length) = {
            let opened = state.opened_project.lock();
            let reader = opened.as_ref().unwrap();
            (
                reader.summary.project_handle.clone(),
                reader.summary.revision,
                reader.document().duration_us(),
            )
        };
        let placed = project_music_place_impl(
            state,
            handle,
            revision,
            mine.id.clone(),
            0,
            None,
            false,
            false,
            None,
        )
        .unwrap();
        library::remove(&library_dir, &mine.id).unwrap();
        assert_eq!(placed.bed.start_us, 0);
        assert!(placed.bed.end_us <= length);
        let opened = state.opened_project.lock();
        let document = opened.as_ref().unwrap().document();
        assert_eq!(document.duration_us(), length, "nothing moved");
        assert_eq!(
            document.audio.music_under_speech_db,
            Some(library::DEFAULT_UNDER_SPEECH_DB)
        );
        let (track, first) = document.sequence.clip(&placed.bed.clip_ids[0]).unwrap();
        assert_eq!(track.name, library::TRACK_NAME);
        assert_eq!(track.role, Some(crate::sequence::Role::Music));
        assert!(first.mix.fade_in_us > 0);
        let expected = length.div_ceil(12_000_000) as usize;
        assert!(
            placed.bed.clip_ids.len() >= expected.saturating_sub(1)
                && placed.bed.clip_ids.len() <= expected,
            "{} clips for {length}",
            placed.bed.clip_ids.len()
        );
    }

    /// A project with `seconds` of a voice (a tone, two seconds on, one off) on its timeline.
    fn long_voice(dir: &std::path::Path, seconds: u64) -> crate::mcp::tests_support::BareHost {
        let rate = 48_000u64;
        let samples: Vec<i16> = (0..rate * seconds)
            .map(|i| {
                if (i / rate) % 3 < 2 {
                    ((i as f64 * 220.0 * std::f64::consts::TAU / rate as f64).sin() * 9000.0) as i16
                } else {
                    0
                }
            })
            .collect();
        let wav = dir.join("voice.wav");
        std::fs::write(
            &wav,
            crate::fixtures::generate_pcm16_wav(rate as u32, 1, &samples),
        )
        .unwrap();
        let folder = crate::project::folder::create_project_folder(dir, "Long", None).unwrap();
        let host = crate::mcp::tests_support::BareHost::default();
        let state = &host.state;
        let opened =
            crate::commands::open_project_impl(state, folder.to_string_lossy().into()).unwrap();
        let opened = crate::commands::project_media_import_impl(
            state,
            opened.project_handle.clone(),
            opened.revision,
            vec![wav.to_string_lossy().into()],
        )
        .unwrap();
        let asset = opened.assets[0].clone();
        let opened = crate::commands::project_media_roles_impl(
            state,
            opened.project_handle.clone(),
            opened.revision,
            asset.id.clone(),
            vec![crate::commands::StreamRoleInput {
                stream: asset.streams[0].id.clone(),
                role: crate::sequence::Role::Mic,
            }],
        )
        .unwrap();
        crate::commands::project_sequence_edit_impl(
            state,
            opened.project_handle.clone(),
            opened.revision,
            serde_json::from_value(serde_json::json!({
                "kind": "placeAsset", "assetId": asset.id, "atUs": 0
            }))
            .unwrap(),
            None,
        )
        .unwrap();
        host
    }

    /// SND-8 (George, 9 Dec: adding music stopped playback for good): the preview's mixer for
    /// a video with a bed on the bar builds and plays to the end.
    #[test]
    fn playback_plays_through_a_bed_on_the_bar() {
        if !crate::media::ffmpeg::available() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let host = long_voice(dir.path(), 90);
        let state = &host.state;
        let song = dir.path().join("beat.wav");
        // A kick every half second (120 bpm) over a quiet tone, 12 s.
        let status = std::process::Command::new(crate::media::ffmpeg::ffmpeg_path().unwrap())
            .args([
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "aevalsrc='0.1*sin(2*PI*220*t)+0.9*sin(2*PI*60*t)*exp(-30*mod(t\\,0.5))*(1+0.5*eq(mod(floor(t*2)\\,4)\\,0))':s=44100:d=12",
            ])
            .arg(&song)
            .status()
            .unwrap();
        assert!(status.success());
        // A real song when asked: `AEROEDITS_PROBE_SONG=<mp3>`.
        let song = match std::env::var_os("AEROEDITS_PROBE_SONG") {
            Some(real) => {
                let to = dir.path().join("real.mp3");
                std::fs::copy(real, &to).unwrap();
                to
            }
            None => song,
        };
        // The music library is the app's own folder, shared with other tests: one at a time.
        let _library = library::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let library_dir = library::dir();
        let mine = library::add(
            &library_dir,
            &song,
            Some("Beat bed".into()),
            vec!["calm".into()],
            Licence {
                kind: crate::sequence::LicenceKind::NoCredit,
                source: None,
            },
        )
        .unwrap();
        let (handle, revision) = {
            let opened = state.opened_project.lock();
            let reader = opened.as_ref().unwrap();
            (
                reader.summary.project_handle.clone(),
                reader.summary.revision,
            )
        };
        let placed = project_music_place_impl(
            state,
            handle,
            revision,
            mine.id.clone(),
            0,
            None,
            false,
            false,
            None,
        );
        library::remove(&library_dir, &mine.id).unwrap();
        let placed = placed.unwrap();
        eprintln!("bed {:?}", placed.bed);
        let (root, document) = {
            let opened = state.opened_project.lock();
            let reader = opened.as_ref().unwrap();
            (reader.root().to_path_buf(), reader.document().clone())
        };
        let started = std::time::Instant::now();
        let mixer = crate::media::audio::AudioMixer::new(&root, &document).unwrap();
        eprintln!("mixer in {:?}", started.elapsed());
        assert!(mixer.has_audio());
        let mut at = 0;
        while at < mixer.total_frames {
            let chunk = mixer
                .read_frames(at, crate::media::audio::CHUNK_FRAMES)
                .unwrap();
            assert!(!chunk.is_empty(), "stopped at frame {at}");
            at += (chunk.len() / 2) as u64;
        }
        eprintln!("played in {:?}", started.elapsed());
        // The picture side rebuilds too: every moment still makes a scene.
        let evaluator =
            crate::export::SceneEvaluator::new(root.clone(), document.clone(), 640, 360).unwrap();
        let mut at = 0;
        while at < document.duration_us() {
            evaluator
                .scene_at(at)
                .unwrap_or_else(|e| panic!("no scene at {at}: {e}"));
            at += 7_000_000;
        }
        eprintln!("scenes in {:?}", started.elapsed());
    }
}
