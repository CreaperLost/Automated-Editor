//! The meme clips library: the user's own short silent reaction clips and B-roll, tagged by mood,
//! each with its licence. None is built in: the first set was taken out at George's word (26 Dec)
//! until a better one is made. Placing one imports it as an overlay picture and lays it over the
//! whole frame at a moment, on a video track of its own; captions and graphics stay above it and
//! nothing else moves. The files are in the app's folder (`memes/mine`), used in place.
use crate::own_library;
use crate::project::revision::EditDocument;
use crate::sequence::{Asset, Fit, Licence, Role, StreamKind};
use serde::Serialize;
use std::path::{Path, PathBuf};

/// The name of the track clips go on.
pub const TRACK_NAME: &str = "Meme clips";
/// A clip's length at most: longer is footage, not a reaction.
const MAX_CLIP_US: u64 = 15_000_000;
/// The shortest a clip can be placed for: less can't be seen.
const MIN_PLACED_US: u64 = 200_000;

/// A clip in the library.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Meme {
    pub id: String,
    pub name: String,
    /// Moods first: `laugh`, `shock`, `facepalm`, `suspicious`...
    pub tags: Vec<String>,
    pub duration_us: u64,
    pub path: String,
    pub licence: Licence,
}

/// The library's folder: the app's, or a test run's own.
pub fn dir() -> PathBuf {
    crate::style::store::config().join("memes")
}

/// Every clip, the latest added first (MEM-1).
pub fn list(root: &Path) -> Vec<Meme> {
    own_library::load(root)
        .into_iter()
        .rev()
        .map(|m| Meme {
            path: own_library::mine_path(root, &m.file)
                .to_string_lossy()
                .into_owned(),
            id: m.id,
            name: m.name,
            tags: m.tags,
            duration_us: m.duration_us,
            licence: m.licence,
        })
        .collect()
}

/// The clips matching `query` (every word in its id, title or tags), all of them when empty.
pub fn search(memes: Vec<Meme>, query: &str) -> Vec<Meme> {
    own_library::search(memes, query, |m| {
        format!("{} {} {}", m.id, m.name, m.tags.join(" "))
    })
}

pub fn find(root: &Path, id: &str) -> Result<Meme, String> {
    list(root)
        .into_iter()
        .find(|m| m.id == id)
        .ok_or_else(|| format!("No meme clip {id} in the library"))
}

/// Copies a video file of the user's into the library with its tags and licence.
pub fn add(
    root: &Path,
    file: &Path,
    title: Option<String>,
    tags: Vec<String>,
    licence: Licence,
) -> Result<Meme, String> {
    if crate::media_bin::kind_for(file) != Some(crate::sequence::AssetKind::Video) {
        return Err(format!("{} is not a video file", file.display()));
    }
    let duration_us = crate::media::ffmpeg::duration_us(file)?;
    if duration_us == 0 || duration_us > MAX_CLIP_US {
        return Err("A meme clip runs between a moment and 15 seconds".into());
    }
    let mut mine = own_library::load(root);
    let id = own_library::copy_in(
        root,
        &mut mine,
        file,
        "clip",
        "mp4",
        title,
        tags,
        duration_us,
        licence,
        |_| false,
    )?;
    own_library::save(root, &mine)?;
    find(root, &id)
}

/// Takes a clip of the user's out of the library (projects that used it lose the file, since
/// media is used in place).
pub fn remove(root: &Path, id: &str) -> Result<(), String> {
    own_library::remove(root, id, "clip")
}

/// The project's media for `meme`: the asset already holding its file, or a new one imported
/// from it. Its picture is an overlay (an imported video is a screen otherwise, and would take
/// over from the recording's) and any sound an effect. The second value says whether it is new.
pub fn asset_for(
    document: &EditDocument,
    project_root: &Path,
    meme: &Meme,
) -> Result<(Asset, bool), String> {
    let (mut asset, new) = own_library::asset_for(
        document,
        project_root,
        Path::new(&meme.path),
        &meme.name,
        &meme.licence,
        Role::Overlay,
    )?;
    if new {
        for stream in &mut asset.streams {
            if stream.kind == StreamKind::Sound {
                stream.role = Role::Effects;
            }
        }
    }
    Ok((asset, new))
}

/// `document` with `asset` (added when new) covering the frame from `at_us`, for `length_us` or
/// its own length (never longer), on an unlocked track named [`TRACK_NAME`] free there, or a new
/// one on top (an id not in `taken`). Answers the document and the clip's id.
pub fn place(
    document: &EditDocument,
    asset: Asset,
    at_us: u64,
    length_us: Option<u64>,
    taken: &[String],
) -> Result<(EditDocument, String), String> {
    use crate::sequence::edit::{apply_reserving, SequenceEdit};
    use crate::sequence::{SourceRange, TrackKind};
    let whole = asset.duration_us.max(1);
    let length = length_us.map_or(whole, |l| l.max(MIN_PLACED_US).min(whole));
    let total = document.duration_us();
    if at_us.saturating_add(length) > total {
        return Err("The clip would run past the end of the video".into());
    }
    let mut next = document.clone();
    let asset_id = asset.id.clone();
    if next.asset(&asset_id).is_none() {
        next.assets.push(asset);
    }
    let reserved = || taken.iter().map(String::as_str);
    let free = next
        .sequence
        .video_tracks()
        .rev()
        .find(|t| !t.locked && t.name == TRACK_NAME && t.is_free(at_us, at_us + length))
        .map(|t| t.id.clone());
    let track_id = match free {
        Some(id) => id,
        None => {
            let (added, _) = apply_reserving(
                &next.sequence,
                &next.assets,
                &SequenceEdit::AddTrack {
                    track_kind: TrackKind::Video,
                },
                reserved(),
            )?;
            let id = added
                .video_tracks()
                .find(|t| next.sequence.track(&t.id).is_none())
                .map(|t| t.id.clone())
                .ok_or("Could not add a track for the clip")?;
            let (named, _) = apply_reserving(
                &added,
                &next.assets,
                &SequenceEdit::SetTrack {
                    track_id: id.clone(),
                    name: Some(TRACK_NAME.into()),
                    hidden: Some(false),
                    muted: Some(false),
                    locked: Some(false),
                    role: Some(None),
                },
                reserved(),
            )?;
            next.sequence = named;
            id
        }
    };
    let before: Vec<String> = next.sequence.clips().map(|(_, c)| c.id.clone()).collect();
    let (mut placed, _) = apply_reserving(
        &next.sequence,
        &next.assets,
        &SequenceEdit::PlaceAsset {
            asset_id: asset_id.clone(),
            at_us,
            track_id: Some(track_id.clone()),
            streams: Vec::new(),
            range: Some(SourceRange {
                start_us: 0,
                end_us: length,
            }),
        },
        reserved(),
    )?;
    if placed.duration_us() > total {
        return Err("Placing the clip would have moved the video".into());
    }
    let clip = placed
        .tracks
        .iter_mut()
        .filter(|t| t.id == track_id)
        .flat_map(|t| t.clips.iter_mut())
        .find(|c| c.asset == asset_id && !before.contains(&c.id))
        .ok_or("The clip was not placed")?;
    // The whole frame at any shape: a 9:16 video crops its sides.
    clip.fit = Fit::Cover;
    let clip_id = clip.id.clone();
    next.sequence = placed;
    Ok((next, clip_id))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A short video from the test media.
    pub(crate) fn fixture() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../test/fixtures/clip.mp4")
    }

    #[test]
    fn the_latest_clip_comes_first_and_is_found_by_its_tags() {
        let dir = tempfile::tempdir().unwrap();
        assert!(list(dir.path()).is_empty());
        let mine = ["old", "new"].map(|id| own_library::Mine {
            id: id.into(),
            name: id.into(),
            tags: vec!["b-roll".into()],
            duration_us: 1_000_000,
            file: format!("{id}.mp4"),
            licence: Licence {
                kind: crate::sequence::LicenceKind::NoCredit,
                source: None,
            },
        });
        std::fs::create_dir_all(dir.path().join("mine")).unwrap();
        own_library::save(dir.path(), &mine).unwrap();
        let memes = list(dir.path());
        let ids: Vec<&str> = memes.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(ids, ["new", "old"]);
        assert_eq!(search(memes.clone(), "b-roll old").len(), 1);
        assert!(search(memes, "facepalm").is_empty());
        assert!(find(dir.path(), "nope").is_err());
    }

    #[test]
    fn a_clip_covers_the_frame_for_its_length_and_moves_nothing() {
        if !crate::media::ffmpeg::available() {
            return;
        }
        use crate::sequence::edit::{apply_reserving, SequenceEdit};
        let dir = tempfile::tempdir().unwrap();
        // A 4 s sound as the video under it.
        let wav = dir.path().join("voice.wav");
        let samples = vec![0i16; 48_000 * 4];
        std::fs::write(
            &wav,
            crate::fixtures::generate_pcm16_wav(48_000, 1, &samples),
        )
        .unwrap();
        let voice = crate::media_bin::import(dir.path(), &wav).unwrap();
        let mut document = EditDocument::default();
        document.assets.push(voice.clone());
        let (sequence, _) = apply_reserving(
            &document.sequence,
            &document.assets,
            &SequenceEdit::PlaceAsset {
                asset_id: voice.id,
                at_us: 0,
                track_id: None,
                streams: Vec::new(),
                range: None,
            },
            std::iter::empty(),
        )
        .unwrap();
        document.sequence = sequence;
        let total = document.duration_us();

        let licence = Licence {
            kind: crate::sequence::LicenceKind::NoCredit,
            source: None,
        };
        let meme = add(dir.path(), &fixture(), None, Vec::new(), licence).unwrap();
        let (asset, _) = asset_for(&document, dir.path(), &meme).unwrap();
        let (once, first) = place(&document, asset.clone(), 500_000, Some(1_000_000), &[]).unwrap();
        // The same file is one asset, and a second clip shares the track.
        let (again, new) = asset_for(&once, dir.path(), &meme).unwrap();
        assert!(!new);
        let (twice, second) = place(&once, again, 2_000_000, Some(1_500_000), &[]).unwrap();
        assert_eq!(twice.assets.len(), 2);
        assert_eq!(twice.duration_us(), total);
        let track = twice
            .sequence
            .video_tracks()
            .find(|t| t.name == TRACK_NAME)
            .unwrap();
        assert_eq!(track.clips.len(), 2);
        assert_eq!(
            (
                track.clips[0].id.as_str(),
                track.clips[0].start_us,
                track.clips[0].duration_us
            ),
            (first.as_str(), 500_000, 1_000_000)
        );
        assert_eq!(track.clips[1].id, second);
        assert!(track.clips.iter().all(|c| c.fit == Fit::Cover));
        assert!(place(&twice, asset, total - 100_000, None, &[]).is_err());
    }
}
