//! The sound effects library (SND-3): a starter set of hand-picked CC0 sounds built into the
//! app (whooshes, risers, hits, clicks, pops, comic and storm sounds), and the user's own sounds beside them, each
//! tagged and carrying its licence. Placing one imports it into the project as an effects
//! sound (with its licence) and puts it on an effects track at a moment, never pushing
//! anything along.
//!
//! Built-in sounds are written once into the app's folder (`sounds/built-in`), since media
//! is used in place; the user's own are copied into `sounds/mine` with `mine.json`.
use crate::own_library;
use crate::project::revision::EditDocument;
use crate::sequence::{Asset, Licence, LicenceKind, Role, Track};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

/// What a sound is for (SND-12): the tags that group the library, in the order they are listed.
pub const JOBS: [&str; 8] = [
    "busted",
    "confirmed",
    "build-up",
    "transition",
    "fail",
    "win",
    "shock",
    "joke",
];
/// The name of the track sounds go on when no effects track is free.
pub const TRACK_NAME: &str = "Sound effects";
/// A sound effect's length at most: longer is music, not an effect.
const MAX_SOUND_US: u64 = 30_000_000;

struct Builtin {
    id: &'static str,
    name: &'static str,
    tags: &'static [&'static str],
    duration_ms: u32,
    source: &'static str,
    bytes: &'static [u8],
}

macro_rules! builtin {
    ($id:literal, $name:literal, [$($tag:literal),*], $ms:literal, $source:literal) => {
        Builtin {
            id: $id,
            name: $name,
            tags: &[$($tag),*],
            duration_ms: $ms,
            source: $source,
            bytes: include_bytes!(concat!("../assets/sounds/", $id, ".flac")),
        }
    };
}

/// The starter set; where each came from is in `assets/sounds/LICENSES.md`.
static BUILTIN: [Builtin; 64] = [
    builtin!(
        "whoosh-soft",
        "Soft whoosh",
        ["whoosh", "transition", "soft", "air"],
        2250,
        "Freesound 423799 (ch_ase)"
    ),
    builtin!(
        "whoosh-short",
        "Short whoosh",
        ["whoosh", "transition", "zoom"],
        1300,
        "Freesound 449996 (DJT4NN3R)"
    ),
    builtin!(
        "whoosh-fast",
        "Fast whoosh",
        ["whoosh", "transition", "fast", "swipe"],
        450,
        "Freesound 733905 (velcronator)"
    ),
    builtin!(
        "whoosh-whip",
        "Whip whoosh",
        ["whoosh", "transition", "whip", "zoom", "fast"],
        380,
        "Freesound 486234 (BennettFilmTeacher)"
    ),
    builtin!(
        "riser-short",
        "Short riser",
        ["riser", "build", "reveal", "tension", "build-up"],
        2697,
        "Freesound 685256 (syntheffects)"
    ),
    builtin!(
        "riser-hit",
        "Riser into a hit",
        ["riser", "hit", "reveal", "build", "impact", "build-up"],
        4100,
        "Freesound 511871 (AudioPapkin)"
    ),
    builtin!(
        "hit-punch",
        "Punch hit",
        ["hit", "impact", "punch", "emphasis"],
        649,
        "Kenney Impact Sounds"
    ),
    builtin!(
        "hit-soft",
        "Soft hit",
        ["hit", "impact", "soft", "thud"],
        527,
        "Kenney Impact Sounds"
    ),
    builtin!(
        "hit-boom",
        "Low boom",
        ["hit", "impact", "boom", "bass", "reveal"],
        1000,
        "Kenney Sci-fi Sounds"
    ),
    builtin!(
        "click-mouse",
        "Mouse click",
        ["click", "ui", "mouse"],
        56,
        "Kenney UI Audio"
    ),
    builtin!(
        "click-soft",
        "Soft click",
        ["click", "ui", "soft"],
        97,
        "Kenney Interface Sounds"
    ),
    builtin!(
        "tick",
        "Tick",
        ["click", "tick", "ui", "count"],
        55,
        "Kenney Interface Sounds"
    ),
    builtin!(
        "pop",
        "Pop",
        ["pop", "appear", "ui"],
        188,
        "Kenney Interface Sounds"
    ),
    builtin!(
        "pop-pluck",
        "Pluck pop",
        ["pop", "pluck", "appear", "ui"],
        100,
        "Kenney Interface Sounds"
    ),
    builtin!(
        "pop-up",
        "Pop up",
        ["pop", "appear", "open", "ui"],
        258,
        "Kenney Interface Sounds"
    ),
    builtin!(
        "ding",
        "Ding",
        ["ding", "success", "done", "notification", "confirmed"],
        539,
        "Kenney Interface Sounds"
    ),
    builtin!(
        "toggle",
        "Toggle",
        ["click", "switch", "toggle", "ui"],
        136,
        "Kenney Interface Sounds"
    ),
    builtin!(
        "buzzer-wrong",
        "Wrong buzzer",
        ["buzzer", "wrong", "fail", "busted", "verdict"],
        1100,
        "Made for AeroEdits, with Kenney impacts"
    ),
    builtin!(
        "chime-right",
        "Right chime",
        ["chime", "right", "win", "confirmed", "verdict"],
        1300,
        "Made for AeroEdits, with a Kenney impact"
    ),
    builtin!(
        "buzzer-falling",
        "Falling buzzer",
        ["buzzer", "wrong", "fail", "busted", "verdict"],
        650,
        "Made for AeroEdits"
    ),
    builtin!(
        "chime-rising",
        "Rising chime",
        ["chime", "right", "win", "confirmed", "verdict"],
        800,
        "Made for AeroEdits"
    ),
    builtin!(
        "wrong-answer",
        "Wrong answer",
        ["buzzer", "wrong", "busted", "verdict", "quiz"],
        1048,
        "-Andreas (Freesound 648462)"
    ),
    builtin!(
        "wrong-blip",
        "Wrong blip",
        ["wrong", "busted", "verdict", "short"],
        279,
        "-Andreas (Freesound 650842)"
    ),
    builtin!(
        "wrong-soft",
        "Soft wrong",
        ["wrong", "busted", "verdict", "soft"],
        588,
        "Beetlemuse (Freesound 528956)"
    ),
    builtin!(
        "buzzer-long",
        "Rough buzzer",
        ["buzzer", "wrong", "busted", "verdict"],
        580,
        "Breviceps (Freesound 493163)"
    ),
    builtin!(
        "buzzer-short",
        "Short buzzer",
        ["buzzer", "wrong", "busted", "verdict", "short"],
        494,
        "KevinVG207 (Freesound 331912)"
    ),
    builtin!(
        "buzzer-deep",
        "Deep buzzer",
        ["buzzer", "wrong", "busted", "verdict"],
        1919,
        "guitarguy1985 (Freesound 54047)"
    ),
    builtin!(
        "right-answer",
        "Right answer",
        ["chime", "right", "confirmed", "verdict", "quiz"],
        470,
        "Beetlemuse (Freesound 528957)"
    ),
    builtin!(
        "right-bell",
        "Right bell",
        ["bell", "right", "confirmed", "verdict"],
        1547,
        "Fupicat (Freesound 538147)"
    ),
    builtin!(
        "right-success",
        "Success chime",
        ["chime", "right", "confirmed", "verdict", "success"],
        1200,
        "HenryRichard (Freesound 448274)"
    ),
    builtin!(
        "right-ding",
        "Ding",
        ["ding", "right", "confirmed", "verdict"],
        593,
        "JulesV4 (Freesound 615949)"
    ),
    builtin!(
        "right-gameshow",
        "Game show ding",
        ["ding", "right", "confirmed", "verdict", "quiz"],
        1231,
        "craigscottuk (Freesound 644949)"
    ),
    builtin!(
        "right-blip",
        "Right blip",
        ["right", "confirmed", "verdict", "short"],
        308,
        "ertfelda (Freesound 243701)"
    ),
    builtin!(
        "fail-jingle",
        "Failed jingle",
        ["fail", "lose", "jingle", "game"],
        2581,
        "Rolly-SFX (Freesound 626260)"
    ),
    builtin!(
        "shock-orchestra",
        "Orchestra hit",
        ["shock", "hit", "orchestra", "drama"],
        3857,
        "Rizzard (Freesound 559391)"
    ),
    builtin!(
        "win-jingle",
        "Success jingle",
        ["win", "success", "jingle", "game"],
        3724,
        "Rolly-SFX (Freesound 626259)"
    ),
    builtin!(
        "win-fanfare",
        "Fanfare",
        ["win", "success", "fanfare", "game"],
        2141,
        "el_boss (Freesound 677858)"
    ),
    builtin!(
        "win-tada",
        "Ta-da",
        ["win", "success", "tada", "fanfare"],
        3828,
        "jimhancock (Freesound 376318)"
    ),
    builtin!(
        "win-tada-short",
        "Short ta-da",
        ["win", "success", "tada", "short"],
        1413,
        "plasterbrain (Freesound 397355)"
    ),
    builtin!(
        "riser-long",
        "Long riser",
        ["riser", "build", "tension", "verdict", "build-up"],
        2200,
        "Made for AeroEdits"
    ),
    builtin!(
        "glitch",
        "Glitch",
        ["glitch", "hit", "impact", "digital"],
        360,
        "Made for AeroEdits"
    ),
    builtin!(
        "boom-meme",
        "Meme boom",
        ["joke", "comic", "deep", "bass", "shock", "reveal"],
        2300,
        "Freesound 802074 (modusmogulus)"
    ),
    builtin!(
        "record-scratch",
        "Record scratch",
        ["joke", "comic", "scratch", "stop", "wait"],
        570,
        "Freesound 431779 (musicvision31)"
    ),
    builtin!(
        "boing",
        "Boing",
        ["joke", "comic", "cartoon", "spring", "bounce"],
        1100,
        "Freesound 540790 (magnuswaker)"
    ),
    builtin!(
        "slide-whistle-down",
        "Slide whistle down",
        ["joke", "comic", "cartoon", "fall", "whistle", "fail"],
        1170,
        "Freesound 497093 (v0idation)"
    ),
    builtin!(
        "sad-trombone",
        "Sad trombone",
        ["joke", "comic", "fail", "sad", "lose", "trombone"],
        4700,
        "Freesound 175409 (kirbydx)"
    ),
    builtin!(
        "crowd-laugh",
        "Crowd laugh",
        ["joke", "comic", "crowd", "laugh", "audience"],
        3300,
        "Freesound 371562 (Kinoton)"
    ),
    builtin!(
        "crowd-gasp",
        "Crowd gasp",
        ["crowd", "gasp", "shock", "audience", "surprise"],
        1640,
        "Freesound 324898 (deleted_user_2104797)"
    ),
    builtin!(
        "applause",
        "Applause",
        ["crowd", "applause", "clap", "audience", "win"],
        3800,
        "Freesound 277022 (Sandermotions)"
    ),
    builtin!(
        "crickets",
        "Crickets",
        ["joke", "comic", "crickets", "silence", "awkward"],
        2040,
        "Freesound 543965 (Lunevix)"
    ),
    builtin!(
        "camera-shutter",
        "Camera shutter",
        ["camera", "shutter", "photo", "snap"],
        240,
        "Freesound 170229 (roachpowder)"
    ),
    builtin!(
        "cash-register",
        "Cash register",
        ["cash", "money", "register", "sale", "win"],
        1450,
        "Freesound 184438 (CapsLok)"
    ),
    builtin!(
        "suspense-sting",
        "Dun dun dun",
        [
            "joke",
            "comic",
            "suspense",
            "sting",
            "drama",
            "orchestra",
            "build-up"
        ],
        3600,
        "Freesound 668130 (notKlaatu)"
    ),
    builtin!(
        "piano-sting",
        "Piano sting",
        ["suspense", "sting", "drama", "piano", "reveal", "shock"],
        3200,
        "Freesound 879280 (Qvantor)"
    ),
    builtin!(
        "bass-drop",
        "Bass drop",
        ["bass", "drop", "shock", "transition"],
        2000,
        "Freesound 165320 (ani_music)"
    ),
    builtin!(
        "whoosh-punchy",
        "Punchy whoosh",
        ["whoosh", "transition", "zoom", "fast"],
        560,
        "Freesound 332003 (LloydEvans09)"
    ),
    builtin!(
        "whoosh-heavy",
        "Heavy whoosh",
        ["whoosh", "transition", "zoom", "deep", "heavy"],
        750,
        "Freesound 475135 (bolkmar)"
    ),
    builtin!(
        "thunder-crack",
        "Thunder crack",
        ["thunder", "lightning", "storm", "strike", "shock"],
        2650,
        "Freesound 840628 (loganzsound)"
    ),
    builtin!(
        "thunder-rumble",
        "Thunder rumble",
        ["thunder", "lightning", "storm", "rumble"],
        5500,
        "Freesound 712017 (AudioPapkin)"
    ),
    builtin!(
        "electric-zap",
        "Electric zap",
        ["electric", "zap", "lightning", "shock"],
        750,
        "Freesound 136542 (JoelAudio)"
    ),
    builtin!(
        "fire-whoosh",
        "Fire whoosh",
        ["fire", "whoosh", "flame", "ignite"],
        980,
        "Freesound 267887 (wjl)"
    ),
    builtin!(
        "glass-break",
        "Glass break",
        ["glass", "break", "smash", "shatter", "shock"],
        1330,
        "Freesound 244238 (chewiesmissus)"
    ),
    builtin!(
        "metal-clang",
        "Metal clang",
        ["joke", "comic", "metal", "clang", "pipe"],
        950,
        "Freesound 244983 (ani_music)"
    ),
    builtin!(
        "car-crash",
        "Car crash",
        ["car", "crash", "metal", "glass", "smash"],
        2100,
        "Freesound 592388 (magnuswaker)"
    ),
];

/// One sound of the library, as the app and agents see it.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Sound {
    pub id: String,
    pub name: String,
    pub tags: Vec<String>,
    pub duration_us: u64,
    /// The file on disk, played in place.
    pub path: String,
    pub built_in: bool,
    pub licence: Licence,
    /// Where its loudest point is, from its start (SND-10: it is placed so that point lands
    /// on the moment). Measured once per file and kept in [`PEAKS`].
    #[serde(default)]
    pub peak_us: u64,
}

/// Each sound file's measured peak, by id, with the file's size it was measured on.
const PEAKS: &str = "peaks.json";

/// Fills each sound's `peak_us` from [`PEAKS`], measuring the files not in it (or changed
/// since) once and keeping what was measured. A file that can't be read keeps 0.
fn with_peaks(root: &Path, sounds: &mut [Sound]) {
    use std::collections::BTreeMap;
    let path = root.join(PEAKS);
    let mut known: BTreeMap<String, (u64, u64)> =
        crate::files::load_json(&path).unwrap_or_default();
    let mut changed = false;
    for sound in sounds.iter_mut() {
        let Ok(size) = fs::metadata(&sound.path).map(|m| m.len()) else {
            continue;
        };
        match known.get(&sound.id) {
            Some(&(measured, peak)) if measured == size => sound.peak_us = peak,
            _ => {
                // Any format the library holds (the built-in set is FLAC).
                let Ok(mono) =
                    crate::media::ffmpeg::decode_mono(Path::new(&sound.path), 48_000, 31)
                else {
                    continue;
                };
                sound.peak_us = crate::graphic_cues::peak_offset_us(&mono, 1, 48_000);
                known.insert(sound.id.clone(), (size, sound.peak_us));
                changed = true;
            }
        }
    }
    if changed {
        let _ = crate::files::save_json(&path, &known);
    }
}

/// Whether `track` is one the app added for sound effects: its own name and role, unchanged.
pub(crate) fn is_app_track(track: &Track) -> bool {
    track.role == Some(Role::Effects)
        && [
            TRACK_NAME,
            crate::graphic_cues::TRACK_NAME,
            crate::hype::TRACK_NAME,
        ]
        .contains(&track.name.as_str())
}

/// Puts the sounds on the app's own effects tracks on as few of them as hold them all (SND-15)
/// and drops the tracks left empty. A sound keeps its start, length and level: only tracks with
/// the same name, settings and mix (`mixes`, by track id) share, two sounds meet on a track only
/// where they already did, and a locked or muted track stays as it is. Answers whether anything
/// moved; with no track to save nothing does, so a sound put on another track by hand stays.
pub fn repack(
    sequence: &mut crate::sequence::Sequence,
    mixes: &std::collections::BTreeMap<String, crate::project::audio::TrackMix>,
) -> bool {
    let mix = |id: &str| mixes.get(id).cloned().unwrap_or_default();
    let open: Vec<usize> = (0..sequence.tracks.len())
        .filter(|&i| {
            let t = &sequence.tracks[i];
            is_app_track(t) && !t.locked && !t.muted && !t.clips.is_empty()
        })
        .collect();
    let mut groups: Vec<Vec<usize>> = Vec::new();
    for i in open {
        let track = &sequence.tracks[i];
        let same = |g: &&mut Vec<usize>| {
            let first = &sequence.tracks[g[0]];
            first.name == track.name && mix(&first.id) == mix(&track.id)
        };
        match groups.iter_mut().find(same) {
            Some(group) => group.push(i),
            None => groups.push(vec![i]),
        }
    }
    let mut emptied: Vec<String> = Vec::new();
    for group in groups.into_iter().filter(|g| g.len() > 1) {
        // Each sound with the track it is on and whether it carries on from the one before.
        let mut sounds: Vec<(crate::sequence::Clip, usize, bool)> = Vec::new();
        for (n, &i) in group.iter().enumerate() {
            let clips = &sequence.tracks[i].clips;
            for (k, clip) in clips.iter().enumerate() {
                let meets = k > 0 && clips[k - 1].end_us() == clip.start_us;
                sounds.push((clip.clone(), n, meets));
            }
        }
        // By start; of two starting together the one that carries on first, so its place is free.
        sounds.sort_by_key(|(c, n, meets)| (c.start_us, !meets, *n));
        // The new tracks: which old one each takes the place of, and its sounds.
        let mut packed: Vec<(usize, Vec<(crate::sequence::Clip, usize)>)> = Vec::new();
        for (clip, home, meets) in sounds {
            let free = |(_, on): &(usize, Vec<(crate::sequence::Clip, usize)>)| {
                on.last().is_none_or(|(last, from)| {
                    last.end_us() < clip.start_us
                        || (meets && last.end_us() == clip.start_us && *from == home)
                })
            };
            let carries_on = |(_, on): &(usize, Vec<(crate::sequence::Clip, usize)>)| {
                on.last()
                    .is_some_and(|(last, from)| last.end_us() == clip.start_us && *from == home)
            };
            let place = meets
                .then(|| packed.iter().position(carries_on))
                .flatten()
                .or_else(|| packed.iter().position(|p| p.0 == home && free(p)))
                .or_else(|| packed.iter().position(free));
            match place {
                Some(p) => packed[p].1.push((clip, home)),
                None => {
                    let used = |n: usize| packed.iter().any(|p| p.0 == n);
                    let slot = if used(home) {
                        (0..group.len()).find(|&n| !used(n))
                    } else {
                        Some(home)
                    };
                    match slot {
                        Some(slot) => packed.push((slot, vec![(clip, home)])),
                        // Can't be: the sounds fit the tracks they came from.
                        None => return false,
                    }
                }
            }
        }
        if packed.len() >= group.len() {
            continue;
        }
        for (n, &i) in group.iter().enumerate() {
            let clips = packed.iter().find(|p| p.0 == n).map(|p| &p.1);
            let track = &mut sequence.tracks[i];
            track.clips = clips
                .map(|on| on.iter().map(|(c, _)| c.clone()).collect())
                .unwrap_or_default();
            if track.clips.is_empty() {
                emptied.push(track.id.clone());
            }
        }
    }
    sequence.tracks.retain(|t| !emptied.contains(&t.id));
    !emptied.is_empty()
}

/// Whether the sounds on the app's own effects tracks differ between `a` and `b`.
pub fn effects_changed(a: &crate::sequence::Sequence, b: &crate::sequence::Sequence) -> bool {
    let of = |s: &crate::sequence::Sequence| -> Vec<Track> {
        s.tracks
            .iter()
            .filter(|t| is_app_track(t))
            .cloned()
            .collect()
    };
    of(a) != of(b)
}

/// The library's folder: the app's, or a test run's own.
pub fn dir() -> PathBuf {
    crate::style::store::config().join("sounds")
}

/// Writes the built-in sounds that are missing or changed, and answers the folder.
fn built_in_dir(root: &Path) -> Result<PathBuf, String> {
    let dir = root.join("built-in");
    fs::create_dir_all(&dir).map_err(|e| format!("Could not create {}: {e}", dir.display()))?;
    for sound in &BUILTIN {
        let path = dir.join(format!("{}.flac", sound.id));
        let current = fs::metadata(&path).map(|m| m.len()).ok();
        if current != Some(sound.bytes.len() as u64) {
            fs::write(&path, sound.bytes)
                .map_err(|e| format!("Could not write {}: {e}", path.display()))?;
        }
    }
    Ok(dir)
}

/// Every sound: the built-in set first, then the user's own, in the order they were added.
pub fn list(root: &Path) -> Result<Vec<Sound>, String> {
    let built_in = built_in_dir(root)?;
    let mut sounds: Vec<Sound> = BUILTIN
        .iter()
        .map(|b| Sound {
            id: b.id.into(),
            name: b.name.into(),
            tags: b.tags.iter().map(|t| t.to_string()).collect(),
            duration_us: b.duration_ms as u64 * 1_000,
            path: built_in
                .join(format!("{}.flac", b.id))
                .to_string_lossy()
                .into_owned(),
            built_in: true,
            licence: Licence {
                kind: LicenceKind::Cc0,
                source: Some(b.source.into()),
            },
            peak_us: 0,
        })
        .collect();
    let mine_dir = root.join("mine");
    sounds.extend(own_library::load(root).into_iter().map(|m| Sound {
        path: mine_dir.join(&m.file).to_string_lossy().into_owned(),
        id: m.id,
        name: m.name,
        tags: m.tags,
        duration_us: m.duration_us,
        built_in: false,
        licence: m.licence,
        peak_us: 0,
    }));
    with_peaks(root, &mut sounds);
    Ok(sounds)
}

/// The sounds matching `query` (every word in its name, id or tags), all of them when empty.
pub fn search(sounds: Vec<Sound>, query: &str) -> Vec<Sound> {
    own_library::search(sounds, query, |s| {
        format!("{} {} {}", s.id, s.name, s.tags.join(" "))
    })
}

/// The ids of the sounds for each of [`JOBS`], the user's own first; a sound can have several.
pub fn by_job(sounds: &[Sound]) -> Vec<(&'static str, Vec<&str>)> {
    JOBS.iter()
        .map(|job| {
            let mut found: Vec<&Sound> = sounds
                .iter()
                .filter(|s| s.tags.iter().any(|t| t.eq_ignore_ascii_case(job)))
                .collect();
            found.sort_by_key(|s| s.built_in);
            (*job, found.into_iter().map(|s| s.id.as_str()).collect())
        })
        .collect()
}

pub fn find(root: &Path, id: &str) -> Result<Sound, String> {
    list(root)?
        .into_iter()
        .find(|s| s.id == id)
        .ok_or_else(|| format!("No sound {id} in the library"))
}

/// Copies a sound file of the user's into the library with its tags and licence.
pub fn add(
    root: &Path,
    file: &Path,
    name: Option<String>,
    tags: Vec<String>,
    licence: Licence,
) -> Result<Sound, String> {
    if crate::media_bin::kind_for(file) != Some(crate::sequence::AssetKind::Audio) {
        return Err(format!("{} is not a sound file", file.display()));
    }
    let duration_us = crate::media::ffmpeg::duration_us(file)?;
    if duration_us == 0 || duration_us > MAX_SOUND_US {
        return Err("A sound effect runs between a moment and 30 seconds; longer is music".into());
    }
    let mut mine = own_library::load(root);
    let id = own_library::copy_in(
        root,
        &mut mine,
        file,
        "sound",
        "wav",
        name,
        tags,
        duration_us,
        licence,
        |id| BUILTIN.iter().any(|b| b.id == id),
    )?;
    own_library::save(root, &mine)?;
    find(root, &id)
}

/// Changes a sound of the user's own: its name, tags or licence.
pub fn update(
    root: &Path,
    id: &str,
    name: Option<String>,
    tags: Option<Vec<String>>,
    licence: Option<Licence>,
) -> Result<Sound, String> {
    let mut mine = own_library::load(root);
    let Some(entry) = mine.iter_mut().find(|m| m.id == id) else {
        return Err(if BUILTIN.iter().any(|b| b.id == id) {
            "Built-in sounds can't be changed".into()
        } else {
            format!("No sound {id} of your own")
        });
    };
    own_library::change(entry, name, tags, licence);
    own_library::save(root, &mine)?;
    find(root, id)
}

/// Takes a sound of the user's out of the library (projects that used it keep their media).
pub fn remove(root: &Path, id: &str) -> Result<(), String> {
    own_library::remove(root, id, "sound")
}

/// The project's media for `sound`: the asset already holding its file, or a new one imported
/// from it (its sounds as effects, with the sound's licence). The second value says whether
/// it is new.
pub fn asset_for(
    document: &EditDocument,
    project_root: &Path,
    sound: &Sound,
) -> Result<(Asset, bool), String> {
    own_library::asset_for(
        document,
        project_root,
        Path::new(&sound.path),
        &sound.name,
        &sound.licence,
        Role::Effects,
    )
}

/// The document's sequence with an unlocked audio track for `role` free over `[from, to)`: one
/// with that role, named `name`, or holding only media of that role; else a new one named
/// `name`. Answers the sequence (with the new track, if one was added) and the track's id.
pub(crate) fn free_track<'t>(
    document: &EditDocument,
    role: Role,
    name: &str,
    from: u64,
    to: u64,
    taken: impl IntoIterator<Item = &'t str> + Clone,
) -> Result<(crate::sequence::Sequence, String), String> {
    let only = |id: &str| {
        document
            .asset(id)
            .is_some_and(|a| a.streams.iter().all(|s| s.role == role))
    };
    let free = document
        .sequence
        .audio_tracks()
        .find(|t| {
            !t.locked
                && (t.role == Some(role)
                    || t.name == name
                    || (!t.clips.is_empty() && t.clips.iter().all(|c| only(&c.asset))))
                && t.is_free(from, to)
        })
        .map(|t| t.id.clone());
    if let Some(id) = free {
        return Ok((document.sequence.clone(), id));
    }
    add_track(document, role, name, taken)
}

/// The document's sequence with a new audio track named `name` for `role` (an id not in
/// `taken`), and its id.
pub(crate) fn add_track<'t>(
    document: &EditDocument,
    role: Role,
    name: &str,
    taken: impl IntoIterator<Item = &'t str> + Clone,
) -> Result<(crate::sequence::Sequence, String), String> {
    use crate::sequence::edit::{apply_reserving, SequenceEdit};
    use crate::sequence::TrackKind;
    let sequence = document.sequence.clone();
    let (added, _) = apply_reserving(
        &sequence,
        &document.assets,
        &SequenceEdit::AddTrack {
            track_kind: TrackKind::Audio,
        },
        taken.clone(),
    )?;
    let id = added
        .audio_tracks()
        .find(|t| sequence.track(&t.id).is_none())
        .map(|t| t.id.clone())
        .ok_or("Could not add a track")?;
    let (named, _) = apply_reserving(
        &added,
        &document.assets,
        &SequenceEdit::SetTrack {
            track_id: id.clone(),
            name: name.into(),
            hidden: false,
            muted: false,
            locked: false,
            role: Some(role),
        },
        taken,
    )?;
    Ok((named, id))
}

/// `document` with `asset` (added when new) placed whole at `at_us` on an effects track free
/// there, or a new one named [`TRACK_NAME`] (an id not in `taken`). Answers the document and
/// the clip's id.
pub fn place(
    document: &EditDocument,
    asset: Asset,
    at_us: u64,
    taken: &[String],
) -> Result<(EditDocument, String), String> {
    use crate::sequence::edit::{apply_reserving, SequenceEdit};
    use crate::sequence::SourceRange;
    let mut next = document.clone();
    let asset_id = asset.id.clone();
    let length = asset.duration_us.max(1);
    if next.asset(&asset_id).is_none() {
        next.assets.push(asset);
    }
    let at = at_us.min(next.duration_us());
    let (sequence, track_id) = free_track(
        &next,
        Role::Effects,
        TRACK_NAME,
        at,
        at + length,
        taken.iter().map(String::as_str),
    )?;
    let before: Vec<String> = sequence.clips().map(|(_, c)| c.id.clone()).collect();
    let (placed, _) = apply_reserving(
        &sequence,
        &next.assets,
        &SequenceEdit::PlaceAsset {
            asset_id: asset_id.clone(),
            at_us: at,
            track_id: Some(track_id),
            streams: Vec::new(),
            range: Some(SourceRange {
                start_us: 0,
                end_us: length,
            }),
        },
        taken.iter().map(String::as_str),
    )?;
    if placed.duration_us() > sequence.duration_us().max(at + length) {
        return Err("Placing the sound would have moved the video".into());
    }
    let clip_id = placed
        .clips()
        .find(|(_, c)| c.asset == asset_id && !before.contains(&c.id))
        .map(|(_, c)| c.id.clone())
        .ok_or("The sound was not placed")?;
    next.sequence = placed;
    Ok((next, clip_id))
}

/// Library sounds `hits` (beat, sound id) on `document`'s own unlocked audio track named
/// `track_name` (cleared first, or added), each placed so its loudest moment lands on its beat
/// and cut short (with a quick fade) where the next one starts; the track ducks `duck_db`
/// under speech. Sounds imported into the project are added to `imported`.
pub fn place_hits(
    document: &mut EditDocument,
    root: &Path,
    track_name: &str,
    hits: &[(u64, String)],
    duck_db: f32,
    imported: &mut Vec<Asset>,
) -> Result<(), String> {
    use crate::sequence::edit::{apply_reserving, SequenceEdit};
    use crate::sequence::SourceRange;
    let taken: Vec<String> = document.track_ids_in_use().map(String::from).collect();
    let existing = document
        .sequence
        .audio_tracks()
        .find(|t| t.name == track_name && !t.locked)
        .map(|t| t.id.clone());
    let track_id = match existing {
        Some(id) => {
            if let Some(track) = document.sequence.tracks.iter_mut().find(|t| t.id == id) {
                track.clips.clear();
            }
            id
        }
        None => {
            let (sequence, id) = add_track(
                document,
                Role::Effects,
                track_name,
                taken.iter().map(String::as_str),
            )?;
            document.sequence = sequence;
            id
        }
    };
    // Each sound once: its media in the project and where its loudest moment is.
    let lib = dir();
    let mut sounds: std::collections::BTreeMap<String, (String, u64, u64)> = Default::default();
    for (_, id) in hits {
        if sounds.contains_key(id) {
            continue;
        }
        let sound = find(&lib, id)?;
        let (asset, new) = asset_for(document, root, &sound)?;
        sounds.insert(
            id.clone(),
            (asset.id.clone(), asset.duration_us.max(1), sound.peak_us),
        );
        if new {
            imported.push(asset.clone());
        }
        if document.asset(&asset.id).is_none() {
            document.assets.push(asset);
        }
    }
    let mut starts: Vec<(u64, &str)> = hits
        .iter()
        .map(|(at, id)| (at.saturating_sub(sounds[id].2), id.as_str()))
        .collect();
    starts.sort_unstable();
    let length_before = document.sequence.duration_us();
    for (i, &(at, id)) in starts.iter().enumerate() {
        let (asset_id, length, _) = sounds[id].clone();
        let room = starts
            .get(i + 1)
            .map_or(u64::MAX, |n| n.0.saturating_sub(at));
        let length = length.min(room).min(length_before.saturating_sub(at));
        if length == 0 {
            continue;
        }
        let before: Vec<String> = document
            .sequence
            .clips()
            .map(|(_, c)| c.id.clone())
            .collect();
        let (placed, _) = apply_reserving(
            &document.sequence,
            &document.assets,
            &SequenceEdit::PlaceAsset {
                asset_id: asset_id.clone(),
                at_us: at,
                track_id: Some(track_id.clone()),
                streams: Vec::new(),
                range: Some(SourceRange {
                    start_us: 0,
                    end_us: length,
                }),
            },
            taken.iter().map(String::as_str),
        )?;
        if placed.duration_us() > length_before.max(at + length) {
            return Err("Placing the sounds would have moved the video".into());
        }
        document.sequence = placed;
        if length < sounds[id].1 {
            let fresh = document
                .sequence
                .tracks
                .iter_mut()
                .flat_map(|t| t.clips.iter_mut())
                .find(|c| c.asset == asset_id && !before.contains(&c.id));
            if let Some(clip) = fresh {
                clip.mix.fade_out_us = crate::graphic_cues::TAIL_FADE_US.min(length / 2);
            }
        }
    }
    // Nothing placed: no empty track stays behind.
    document
        .sequence
        .tracks
        .retain(|t| t.id != track_id || !t.clips.is_empty());
    if document.sequence.track(&track_id).is_none() {
        return Ok(());
    }
    document
        .audio
        .tracks
        .entry(track_id)
        .or_default()
        .duck_db
        .get_or_insert(duck_db);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_starter_set_is_written_once_and_listed_with_its_licence() {
        let dir = tempfile::tempdir().unwrap();
        let sounds = list(dir.path()).unwrap();
        assert_eq!(sounds.len(), BUILTIN.len());
        assert!((60..=70).contains(&sounds.len()));
        for sound in &sounds {
            assert!(Path::new(&sound.path).is_file(), "{}", sound.path);
            assert_eq!(sound.licence.kind, LicenceKind::Cc0);
            assert!(sound.licence.kind.needs_no_credit());
            assert!(!sound.tags.is_empty());
        }
        // Every kind the plan named is there.
        for tag in ["whoosh", "riser", "hit", "click", "pop"] {
            assert!(!search(sounds.clone(), tag).is_empty(), "no {tag}");
        }
        assert_eq!(search(sounds.clone(), "riser hit").len(), 1);
        assert_eq!(search(sounds, "").len(), BUILTIN.len());
    }

    #[test]
    fn sounds_are_grouped_by_job() {
        let dir = tempfile::tempdir().unwrap();
        let mut sounds = list(dir.path()).unwrap();
        for (job, ids) in by_job(&sounds) {
            let least = if matches!(job, "busted" | "confirmed") {
                5
            } else {
                2
            };
            assert!(ids.len() >= least, "{job}: {ids:?}");
        }
        let mut mine = sounds[0].clone();
        mine.id = "my-buzzer".into();
        mine.built_in = false;
        mine.tags = vec!["Busted".into()];
        sounds.push(mine);
        let groups = by_job(&sounds);
        assert_eq!(groups[0].0, "busted");
        assert_eq!(groups[0].1[..2], ["my-buzzer", "buzzer-wrong"]);
    }

    #[test]
    fn built_in_lengths_match_their_files() {
        if !crate::media::ffmpeg::available() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        for sound in list(dir.path()).unwrap() {
            let real = crate::media::ffmpeg::duration_us(Path::new(&sound.path)).unwrap();
            let diff = real.abs_diff(sound.duration_us);
            assert!(
                diff < 30_000,
                "{}: {real} vs {}",
                sound.id,
                sound.duration_us
            );
        }
    }

    #[test]
    fn own_sounds_are_copied_tagged_changed_and_removed() {
        if !crate::media::ffmpeg::available() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let source = list(dir.path()).unwrap()[0].path.clone();
        let file = dir.path().join("My Swoosh!.flac");
        fs::copy(&source, &file).unwrap();
        let licence = Licence {
            kind: LicenceKind::CreditRequired,
            source: Some("a pack".into()),
        };
        let added = add(
            dir.path(),
            &file,
            None,
            vec!["Whoosh".into(), "whoosh".into(), " ".into()],
            licence,
        )
        .unwrap();
        assert_eq!(added.id, "my-my-swoosh");
        assert_eq!(added.name, "My Swoosh!");
        assert_eq!(added.tags, ["whoosh"]);
        assert!(!added.built_in);
        let again = add(dir.path(), &file, None, vec![], added.licence.clone()).unwrap();
        assert_eq!(again.id, "my-my-swoosh-2");
        let changed = update(
            dir.path(),
            &added.id,
            Some("Swoosh".into()),
            Some(vec!["air".into()]),
            None,
        )
        .unwrap();
        assert_eq!(
            (changed.name.as_str(), changed.tags.clone()),
            ("Swoosh", vec!["air".to_string()])
        );
        assert!(update(dir.path(), "pop", None, None, None).is_err());
        remove(dir.path(), &added.id).unwrap();
        assert!(find(dir.path(), &added.id).is_err());
        assert!(!Path::new(&added.path).exists());
        assert!(add(
            dir.path(),
            &dir.path().join("x.txt"),
            None,
            vec![],
            again.licence
        )
        .is_err());
    }

    #[test]
    fn effects_are_packed_on_the_fewest_tracks_unchanged() {
        use crate::project::audio::TrackMix;
        use crate::sequence::{Clip, Sequence, TrackKind};
        const S: u64 = 1_000_000;
        let clip = |id: &str, start: u64, length: u64| Clip {
            id: id.into(),
            asset: "a-1".into(),
            start_us: start,
            duration_us: length,
            stream: "audio".into(),
            in_us: 0,
            link: None,
            follows: None,
            fit: Default::default(),
            speed: 1.0,
            mix: Default::default(),
        };
        let track = |id: &str, name: &str, clips: Vec<Clip>| {
            let mut t = Track::new(id.into(), TrackKind::Audio);
            t.name = name.into();
            t.role = Some(Role::Effects);
            t.clips = clips;
            t
        };
        let mut loud = clip("c4", 9 * S, S);
        loud.mix.gain_db = -6.0;
        let before = Sequence {
            tracks: vec![
                track(
                    "t1",
                    TRACK_NAME,
                    vec![clip("c1", 0, 2 * S), clip("c2", 2 * S, S)],
                ),
                track("t2", TRACK_NAME, vec![clip("c3", S, S)]),
                track("t3", TRACK_NAME, vec![loud]),
                // Meets c4's end: on one track the mixer would fade them into each other.
                track("t4", TRACK_NAME, vec![clip("c5", 10 * S, S)]),
                track("t5", "My hits", vec![clip("c6", 20 * S, S)]),
            ],
            ..Sequence::default()
        };
        let sounds = |s: &Sequence| {
            let mut all: Vec<Clip> = s.clips().map(|(_, c)| c.clone()).collect();
            all.sort_by(|a, b| a.id.cmp(&b.id));
            all
        };
        let mut packed = before.clone();
        assert!(repack(&mut packed, &Default::default()));
        let ids: Vec<&str> = packed.tracks.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(ids, ["t1", "t2", "t5"]);
        assert_eq!(sounds(&packed), sounds(&before));
        for t in &packed.tracks {
            assert!(t.clips.windows(2).all(|w| w[0].end_us() <= w[1].start_us));
            let of = |id: &str| t.clips.iter().any(|c| c.id == id);
            assert!(!(of("c4") && of("c5")));
            assert_eq!(of("c1"), of("c2"), "a cut in one sound stays on its track");
        }
        // Nothing left to save: nothing moves.
        assert!(!repack(&mut packed.clone(), &Default::default()));
        // A track with a volume of its own, a locked and a muted one keep their sounds.
        let mut mixes = std::collections::BTreeMap::new();
        mixes.insert(
            "t3".to_string(),
            TrackMix {
                volume_db: -3.0,
                ..TrackMix::default()
            },
        );
        let mut kept = before.clone();
        kept.tracks[1].locked = true;
        kept.tracks[3].muted = true;
        assert!(!repack(&mut kept, &mixes));
    }
}
