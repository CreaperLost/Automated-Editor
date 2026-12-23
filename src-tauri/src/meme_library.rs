//! The meme clips library: short silent reaction clips from public domain films, built into the
//! app, and the user's own beside them. Each is tagged by mood and carries its licence. Placing
//! one imports it as an overlay picture and lays it over the whole frame at a moment, on a video
//! track of its own; captions and graphics stay above it and nothing else moves.
//!
//! What each clip shows and when to use it is in `assets/memes/catalog.json`; where it came from
//! is in `LICENSES.md` there. Built-in clips are written once into the app's folder
//! (`memes/built-in`), since media is used in place; the user's own go in `memes/mine`.
use crate::own_library;
use crate::project::revision::EditDocument;
use crate::sequence::{Asset, Fit, Licence, LicenceKind, Role, StreamKind};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

/// The name of the track clips go on.
pub const TRACK_NAME: &str = "Meme clips";
/// A clip's length at most: longer is footage, not a reaction.
const MAX_CLIP_US: u64 = 15_000_000;
/// The shortest a clip can be placed for: less can't be seen.
const MIN_PLACED_US: u64 = 200_000;

const CATALOG: &str = include_str!("../assets/memes/catalog.json");

macro_rules! clip {
    ($id:literal) => {
        (
            $id,
            include_bytes!(concat!("../assets/memes/", $id, ".mp4")).as_slice(),
        )
    };
}

/// The built-in files; the catalogue describes them.
static BUILTIN: [(&str, &[u8]); 25] = [
    clip!("belly-laugh"),
    clip!("spring-laugh"),
    clip!("double-take"),
    clip!("panic-face"),
    clip!("facepalm"),
    clip!("oh-no"),
    clip!("grossed-out"),
    clip!("dramatic-stare"),
    clip!("swallowed-whole"),
    clip!("shell-eyes"),
    clip!("smug-ape"),
    clip!("turtle-shrug"),
    clip!("turtle-hides"),
    clip!("running-late"),
    clip!("burrow-peek"),
    clip!("desk-leap"),
    clip!("crash-boom"),
    clip!("comic-boom"),
    clip!("house-blown-up"),
    clip!("boxing-cats"),
    clip!("big-yawn"),
    clip!("fireworks"),
    clip!("feet-up-win"),
    clip!("good-work"),
    clip!("money-hook"),
];

/// A built-in clip as the catalogue lists it.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Entry {
    id: String,
    title: String,
    tags: Vec<String>,
    duration_ms: u64,
    shows: String,
    when_to_use: String,
    source: String,
    url: String,
    licence: LicenceKind,
}

/// A clip in the library.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Meme {
    pub id: String,
    pub name: String,
    /// Moods first: `laugh`, `shock`, `facepalm`, `suspicious`...
    pub tags: Vec<String>,
    pub duration_us: u64,
    /// What is seen; empty for the user's own.
    pub shows: String,
    /// The kind of line it goes on; empty for the user's own.
    pub when_to_use: String,
    pub path: String,
    pub built_in: bool,
    pub licence: Licence,
}

/// The library's folder: the app's, or a test run's own.
pub fn dir() -> PathBuf {
    crate::style::store::config().join("memes")
}

fn catalog() -> Result<Vec<Entry>, String> {
    serde_json::from_str(CATALOG).map_err(|e| format!("The meme catalogue can't be read: {e}"))
}

fn is_built_in(id: &str) -> bool {
    BUILTIN.iter().any(|(b, _)| *b == id)
}

/// Writes the built-in clips that are missing or changed, and answers the folder.
fn built_in_dir(root: &Path) -> Result<PathBuf, String> {
    let dir = root.join("built-in");
    fs::create_dir_all(&dir).map_err(|e| format!("Could not create {}: {e}", dir.display()))?;
    for (id, bytes) in &BUILTIN {
        let path = dir.join(format!("{id}.mp4"));
        let current = fs::metadata(&path).map(|m| m.len()).ok();
        if current != Some(bytes.len() as u64) {
            fs::write(&path, bytes)
                .map_err(|e| format!("Could not write {}: {e}", path.display()))?;
        }
    }
    Ok(dir)
}

/// Every clip: the built-in set first, then the user's own, in the order they were added.
pub fn list(root: &Path) -> Result<Vec<Meme>, String> {
    let dir = built_in_dir(root)?;
    let built_in: Vec<Meme> = catalog()?
        .into_iter()
        .map(|e| Meme {
            path: dir
                .join(format!("{}.mp4", e.id))
                .to_string_lossy()
                .into_owned(),
            id: e.id,
            name: e.title,
            tags: e.tags,
            duration_us: e.duration_ms * 1_000,
            shows: e.shows,
            when_to_use: e.when_to_use,
            built_in: true,
            licence: Licence {
                kind: e.licence,
                source: Some(format!("{}, {}", e.source, e.url)),
            },
        })
        .collect();
    // The user's own come first (MEM-1), the latest added at the top.
    let mine = own_library::load(root).into_iter().rev().map(|m| Meme {
        path: own_library::mine_path(root, &m.file)
            .to_string_lossy()
            .into_owned(),
        id: m.id,
        name: m.name,
        tags: m.tags,
        duration_us: m.duration_us,
        shows: String::new(),
        when_to_use: String::new(),
        built_in: false,
        licence: m.licence,
    });
    Ok(mine.chain(built_in).collect())
}

/// The clips matching `query` (every word in its id, title or tags), all of them when empty.
pub fn search(memes: Vec<Meme>, query: &str) -> Vec<Meme> {
    own_library::search(memes, query, |m| {
        format!("{} {} {}", m.id, m.name, m.tags.join(" "))
    })
}

pub fn find(root: &Path, id: &str) -> Result<Meme, String> {
    list(root)?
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
        is_built_in,
    )?;
    own_library::save(root, &mine)?;
    find(root, &id)
}

/// Takes a clip of the user's out of the library (projects that used it lose the file, since
/// media is used in place).
pub fn remove(root: &Path, id: &str) -> Result<(), String> {
    if is_built_in(id) {
        return Err("Built-in clips can't be removed".into());
    }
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
                    name: TRACK_NAME.into(),
                    hidden: false,
                    muted: false,
                    locked: false,
                    role: None,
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
mod tests {
    use super::*;

    #[test]
    fn the_catalogue_and_the_files_match() {
        let entries = catalog().unwrap();
        assert_eq!(entries.len(), BUILTIN.len());
        for entry in &entries {
            assert!(is_built_in(&entry.id), "{} has no file", entry.id);
            assert!(!entry.shows.is_empty() && !entry.when_to_use.is_empty());
            assert!(entry.url.starts_with("https://"), "{}", entry.id);
        }
        for (id, bytes) in &BUILTIN {
            assert_eq!(entries.iter().filter(|e| e.id == *id).count(), 1, "{id}");
            assert!(bytes.len() < 1_048_576, "{id} is over 1 MB");
        }
        let all: usize = BUILTIN.iter().map(|(_, b)| b.len()).sum();
        assert!(all < 20 * 1_048_576, "{all} bytes in all");
    }

    #[test]
    fn the_set_is_written_once_and_found_by_mood() {
        let dir = tempfile::tempdir().unwrap();
        let memes = list(dir.path()).unwrap();
        assert_eq!(memes.len(), BUILTIN.len());
        for meme in &memes {
            assert!(Path::new(&meme.path).is_file(), "{}", meme.path);
            assert!(meme.licence.kind.needs_no_credit(), "{}", meme.id);
            assert!((1_000_000..=4_000_000).contains(&meme.duration_us));
        }
        for mood in [
            "laugh",
            "shock",
            "facepalm",
            "crying",
            "explosion",
            "confused",
            "win",
            "suspicious",
            "running-away",
            "dramatic-zoom",
            "bored",
            "thumbs-up",
            "thumbs-down",
        ] {
            assert!(!search(memes.clone(), mood).is_empty(), "no {mood}");
        }
        assert_eq!(search(memes.clone(), "facepalm sad").len(), 1);
        assert_eq!(search(memes, "").len(), BUILTIN.len());
        assert!(find(dir.path(), "nope").is_err());
        assert!(remove(dir.path(), "facepalm").is_err());
    }

    #[test]
    fn the_users_own_clips_come_first() {
        let dir = tempfile::tempdir().unwrap();
        list(dir.path()).unwrap();
        let mine = ["old", "new"].map(|id| own_library::Mine {
            id: id.into(),
            name: id.into(),
            tags: vec!["b-roll".into()],
            duration_us: 1_000_000,
            file: format!("{id}.mp4"),
            licence: Licence {
                kind: LicenceKind::NoCredit,
                source: None,
            },
        });
        fs::create_dir_all(dir.path().join("mine")).unwrap();
        own_library::save(dir.path(), &mine).unwrap();
        let ids: Vec<String> = list(dir.path())
            .unwrap()
            .into_iter()
            .map(|m| m.id)
            .collect();
        assert_eq!(ids[..2], ["new", "old"]);
        assert_eq!(ids.len(), 2 + BUILTIN.len());
    }

    #[test]
    fn lengths_match_the_files_and_none_has_sound() {
        if !crate::media::ffmpeg::available() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let document = EditDocument::default();
        for meme in list(dir.path()).unwrap() {
            let (asset, new) = asset_for(&document, dir.path(), &meme).unwrap();
            assert!(new);
            let diff = asset.duration_us.abs_diff(meme.duration_us);
            assert!(diff < 50_000, "{}: {}", meme.id, asset.duration_us);
            assert_eq!(asset.streams.len(), 1, "{}", meme.id);
            assert_eq!(asset.streams[0].role, Role::Overlay);
        }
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
        fs::write(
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

        let meme = find(dir.path(), "facepalm").unwrap();
        let (asset, _) = asset_for(&document, dir.path(), &meme).unwrap();
        let (once, first) = place(&document, asset.clone(), 500_000, Some(1_000_000), &[]).unwrap();
        // The same file is one asset, and a second clip shares the track.
        let (again, new) = asset_for(&once, dir.path(), &meme).unwrap();
        assert!(!new);
        let (twice, second) = place(&once, again, 2_000_000, None, &[]).unwrap();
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
