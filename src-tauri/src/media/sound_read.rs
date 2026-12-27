//! Music and sound effects under a video's voice, measured for research (RES-7): how loud the
//! voice is, whether a bed (music or another steady sound) plays, how far under the voice it
//! sits, whether it ducks while someone speaks, and where short sounds hit. It splits nothing:
//! levels come from the sound as it is, in 20 ms frames, against when the transcript says
//! someone speaks. A bed is measured where nobody speaks and in the dips between words. When
//! the sound is split ([`super::sound_split`]), the music's own level and the effects alone
//! take over.
use crate::tied::Tied;
use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};

/// Frame length.
const FRAME_US: u64 = 20_000;
const RATE: u32 = 16_000;
const FRAME_SAMPLES: usize = (RATE as u64 * FRAME_US / 1_000_000) as usize;
/// The longest stretch read at once.
pub const MAX_US: u64 = 600_000_000;
/// A frame this far from any speech is in a pause.
const PAUSE_GAP_US: u64 = 400_000;
/// Under this level, in dBFS, is quiet: room tone, not a bed.
const BED_FLOOR_DB: f32 = -50.0;
/// The dips between words count when they sit this far under the voice.
const DIP_DB: f32 = 8.0;
/// A sound hits when a frame jumps this far over the frames just before it.
const HIT_DB: f32 = 8.0;
/// The frames before a hit it is measured against.
const HIT_BEFORE: usize = 15;
/// The window a bed is looked for in: it plays when even its quietest frame is above the floor.
const BED_WINDOW: usize = 50;
/// The music changes where its level in the pauses moves this far and stays there.
const CHANGE_DB: f32 = 6.0;
/// Frames in a step of the bed's level (0.5 s).
const STEP: usize = 25;
/// Steps on each side of a change it is measured over (3 s).
const CHANGE_SIDE: usize = 6;
/// A side needs this many measured steps (the rest fall in speech).
const CHANGE_SIDE_MEASURED: usize = 2;
/// Two changes are at least this far apart.
const CHANGE_GAP_US: u64 = 4_000_000;

/// What was measured. Levels are dBFS, differences dB.
#[derive(Clone, Debug, PartialEq)]
pub struct Reading {
    pub from_us: u64,
    pub to_us: u64,
    /// The voice's median level while someone speaks; None with no speech.
    pub voice_db: Option<f32>,
    /// The level where nobody speaks; None with no pauses.
    pub pause_db: Option<f32>,
    /// The level in the dips between words; None when the voice never dips far enough to show it.
    pub dip_db: Option<f32>,
    /// Where a bed plays, (from, to).
    pub bed: Vec<(u64, u64)>,
    /// Short sounds that hit: when, how loud against the voice (or the level before), how long.
    pub hits: Vec<Hit>,
    /// Whether the hits come from the sound effects alone, split from the voice and music
    /// ([`Reading::split`]), not from jumps in the whole sound.
    pub split: bool,
    /// Where the bed changes (a new song, a drop, a build). Read from its level away from
    /// speech only, so a duck is not a change; a new song as loud as the old one is found only
    /// in the split music.
    pub changes: Vec<Change>,
    /// The music alone, when the sound is split.
    pub music: Option<MusicLevels>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    pub at_us: u64,
    /// How far the level moved (dB, + louder).
    pub moved_db: f32,
    /// Whether the split music says a new song starts (its beat or its sound changes).
    pub new_song: bool,
}

/// The split music's median level while someone speaks and in the pauses (dBFS).
#[derive(Clone, Debug, PartialEq)]
pub struct MusicLevels {
    pub speech_db: Option<f32>,
    pub pause_db: Option<f32>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    pub at_us: u64,
    /// Its peak against the voice's level, else against the level before it.
    pub over_db: f32,
    pub length_us: u64,
    /// Whether it lands while someone speaks.
    pub in_speech: bool,
}

impl Reading {
    /// Takes the hits from the video's sound effects alone and the bed's levels and changes from
    /// its music alone ([`super::sound_split`]).
    pub fn split(&mut self, split: &super::sound_split::Split, speech: &[(u64, u64)]) {
        self.hits = split
            .effects
            .iter()
            .map(|e| Hit {
                at_us: e.at_us,
                over_db: e.peak_db - self.voice_db.or(self.pause_db).unwrap_or(0.0),
                length_us: e.length_us,
                in_speech: speech.iter().any(|&(a, b)| e.at_us >= a && e.at_us < b),
            })
            .collect();
        self.split = true;
        let levels = &split.music.levels;
        let at = |i: usize| self.from_us + i as u64 * FRAME_US;
        let (voiced, paused) = by_speech(levels, self.from_us, speech);
        let median = |v: &Vec<f32>| enough(v).then(|| percentile(v, 0.5));
        self.music = Some(MusicLevels {
            speech_db: median(&voiced),
            pause_db: median(&paused),
        });
        let near = |t: u64| near_speech(t, speech);
        self.changes = bed_changes(levels, self.from_us, &self.bed, &near);
        for &song in &split.music.songs {
            match self
                .changes
                .iter_mut()
                .find(|c| c.at_us.abs_diff(song) < CHANGE_GAP_US)
            {
                Some(change) => change.new_song = true,
                None => {
                    // How far the level moved across it, away from speech.
                    let side = |from: u64, to: u64| {
                        let clear: Vec<f32> = (0..levels.len())
                            .filter(|&i| (from..to).contains(&at(i)) && !near(at(i)))
                            .map(|i| levels[i])
                            .collect();
                        (!clear.is_empty()).then(|| percentile(&clear, 0.5))
                    };
                    let span = CHANGE_SIDE as u64 * STEP as u64 * FRAME_US;
                    let moved = side(song, song + span)
                        .zip(side(song.saturating_sub(span), song))
                        .map_or(0.0, |(after, before)| after - before);
                    self.changes.push(Change {
                        at_us: song,
                        moved_db: moved,
                        new_song: true,
                    });
                }
            }
        }
        self.changes.sort_by_key(|c| c.at_us);
    }

    /// How far under the voice the bed sits: in the dips between words if they show it, else
    /// in the pauses.
    /// With the music split, its own level while someone speaks.
    pub fn bed_under_voice_db(&self) -> Option<f32> {
        let voice = self.voice_db?;
        let bed = match &self.music {
            Some(music) => music.speech_db?,
            None => self.dip_db.or(self.pause_db)?,
        };
        (bed > BED_FLOOR_DB).then_some(voice - bed)
    }

    /// How much the bed is lowered while someone speaks: the pauses against the dips, or the
    /// split music's pauses against its level under speech.
    pub fn ducks_db(&self) -> Option<f32> {
        let (pause, dip) = match &self.music {
            Some(music) => (music.pause_db?, music.speech_db?),
            None => (self.pause_db?, self.dip_db?),
        };
        (pause > BED_FLOOR_DB).then_some(pause - dip)
    }
}

/// Reads the sound of `path` from `from_us` to `to_us`; `speech` holds when someone speaks
/// (seconds from the video's start, as the transcript has it).
pub fn read(
    path: &Path,
    from_us: u64,
    to_us: u64,
    speech: &[(u64, u64)],
    stop: &dyn Fn() -> bool,
) -> Result<Reading, String> {
    let to_us = to_us.min(from_us + MAX_US);
    let mut child = Command::new(super::ffmpeg::ffmpeg_path()?)
        .args(["-v", "error", "-ss"])
        .arg(format!("{:.3}", from_us as f64 / 1e6))
        .arg("-t")
        .arg(format!("{:.3}", to_us.saturating_sub(from_us) as f64 / 1e6))
        .arg("-i")
        .arg(path)
        .args(["-vn", "-ac", "1", "-ar"])
        .arg(RATE.to_string())
        .args(["-f", "f32le", "-"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn_tied()
        .map_err(|e| format!("Couldn't start FFmpeg: {e}"))?;
    let mut out = child.stdout.take().ok_or("FFmpeg gave no output")?;
    let mut levels = Vec::new();
    let mut buf = vec![0u8; FRAME_SAMPLES * 4];
    loop {
        if stop() {
            let _ = child.kill();
            return Err("Stopped".into());
        }
        if out.read_exact(&mut buf).is_err() {
            break;
        }
        let power = buf
            .chunks_exact(4)
            .map(|b| {
                let s = f32::from_le_bytes([b[0], b[1], b[2], b[3]]);
                s * s
            })
            .sum::<f32>()
            / FRAME_SAMPLES as f32;
        levels.push(10.0 * power.max(1e-12).log10());
    }
    let _ = child.wait();
    if levels.is_empty() {
        return Err("No sound there: the video may have none.".into());
    }
    Ok(analyse(&levels, from_us, speech))
}

/// The reading from frame levels (dBFS, one per 20 ms from `from_us`).
pub fn analyse(levels: &[f32], from_us: u64, speech: &[(u64, u64)]) -> Reading {
    let at = |i: usize| from_us + i as u64 * FRAME_US;
    let speaking = |t: u64| speech.iter().any(|&(a, b)| t >= a && t < b);
    let (voiced, paused) = by_speech(levels, from_us, speech);
    let voice_db = enough(&voiced).then(|| percentile(&voiced, 0.5));
    let pause_db = enough(&paused).then(|| percentile(&paused, 0.5));
    let dip_db = voice_db.and_then(|voice| {
        let dip = percentile(&voiced, 0.1);
        (voice - dip >= DIP_DB).then_some(dip)
    });

    // A bed plays where a window's quietest frames stay over the floor.
    let mut bed: Vec<(u64, u64)> = Vec::new();
    for start in (0..levels.len()).step_by(BED_WINDOW / 2) {
        let end = (start + BED_WINDOW).min(levels.len());
        if end - start < BED_WINDOW / 2 {
            break;
        }
        if percentile(&levels[start..end], 0.05) > BED_FLOOR_DB {
            let (a, b) = (at(start), at(end));
            match bed.last_mut() {
                Some(last) if last.1 >= a => last.1 = b,
                _ => bed.push((a, b)),
            }
        }
    }

    // Hits: a jump over the frames before, outside speech or louder than the voice.
    let mut hits: Vec<Hit> = Vec::new();
    let mut i = HIT_BEFORE;
    while i < levels.len() {
        let before = percentile(&levels[i - HIT_BEFORE..i], 0.5);
        let level = levels[i];
        let in_speech = speaking(at(i));
        let loud_enough = !in_speech || voice_db.is_some_and(|v| level >= v + 3.0);
        if level - before >= HIT_DB && level > BED_FLOOR_DB && loud_enough {
            // Not a word starting: speech starting within 100 ms is the voice.
            let starts_speech = speech
                .iter()
                .any(|&(a, _)| at(i) + 100_000 >= a && at(i) < a + 100_000);
            let mut end = i;
            let mut peak = level;
            while end + 1 < levels.len() && levels[end + 1] > before + 3.0 && end - i < 150 {
                end += 1;
                peak = peak.max(levels[end]);
            }
            if !starts_speech {
                hits.push(Hit {
                    at_us: at(i),
                    over_db: peak - voice_db.unwrap_or(before),
                    length_us: (end + 1 - i) as u64 * FRAME_US,
                    in_speech,
                });
            }
            i = end + 1;
            continue;
        }
        i += 1;
    }
    let changes = bed_changes(levels, from_us, &bed, &|t| near_speech(t, speech));
    Reading {
        from_us,
        to_us: at(levels.len()),
        voice_db,
        pause_db,
        dip_db,
        bed,
        hits,
        split: false,
        changes,
        music: None,
    }
}

/// The frames of `levels` while someone speaks, and those in pauses (clear of speech by
/// [`PAUSE_GAP_US`]).
fn by_speech(levels: &[f32], from_us: u64, speech: &[(u64, u64)]) -> (Vec<f32>, Vec<f32>) {
    let mut voiced = Vec::new();
    let mut paused = Vec::new();
    for (i, &level) in levels.iter().enumerate() {
        let t = from_us + i as u64 * FRAME_US;
        if speech.iter().any(|&(a, b)| t >= a && t < b) {
            voiced.push(level);
        } else if !near_speech(t, speech) {
            paused.push(level);
        }
    }
    (voiced, paused)
}

fn near_speech(t: u64, speech: &[(u64, u64)]) -> bool {
    speech
        .iter()
        .any(|&(a, b)| t + PAUSE_GAP_US >= a && t < b + PAUSE_GAP_US)
}

/// At least a quarter second of frames to say anything.
fn enough(v: &[f32]) -> bool {
    v.len() * FRAME_US as usize >= 250_000
}

/// Where the bed's level away from speech moves by `CHANGE_DB` or more and stays: each half
/// second's quiet floor (10th percentile of its frames clear of speech), the 3 s after against
/// the 3 s before, inside one stretch of bed, the biggest move of each run kept.
fn bed_changes(
    levels: &[f32],
    from_us: u64,
    bed: &[(u64, u64)],
    near_speech: &dyn Fn(u64) -> bool,
) -> Vec<Change> {
    let at = |i: usize| from_us + i as u64 * FRAME_US;
    let floors: Vec<Option<f32>> = (0..levels.len() / STEP)
        .map(|step| {
            let clear: Vec<f32> = (step * STEP..(step + 1) * STEP)
                .filter(|&i| !near_speech(at(i)))
                .map(|i| levels[i])
                .collect();
            (clear.len() >= STEP / 2).then(|| percentile(&clear, 0.1))
        })
        .collect();
    let side = |range: std::ops::Range<usize>| {
        let measured: Vec<f32> = floors[range].iter().flatten().copied().collect();
        (measured.len() >= CHANGE_SIDE_MEASURED).then(|| percentile(&measured, 0.5))
    };
    let mut found: Vec<Change> = Vec::new();
    for step in CHANGE_SIDE..floors.len().saturating_sub(CHANGE_SIDE - 1) {
        let (a, b) = (
            at((step - CHANGE_SIDE) * STEP),
            at((step + CHANGE_SIDE) * STEP),
        );
        if !bed.iter().any(|&(x, y)| x <= a && b <= y) {
            continue;
        }
        let (Some(before), Some(after)) = (
            side(step - CHANGE_SIDE..step),
            side(step..step + CHANGE_SIDE),
        ) else {
            continue;
        };
        let moved = after - before;
        if moved.abs() < CHANGE_DB {
            continue;
        }
        let t = at(step * STEP);
        let change = Change {
            at_us: t,
            moved_db: moved,
            new_song: false,
        };
        match found.last_mut() {
            Some(last) if t - last.at_us < CHANGE_GAP_US => {
                if moved.abs() > last.moved_db.abs() {
                    *last = change;
                }
            }
            _ => found.push(change),
        }
    }
    found
}

fn percentile(values: &[f32], share: f32) -> f32 {
    let mut sorted = values.to_vec();
    sorted.sort_by(f32::total_cmp);
    sorted[((sorted.len() - 1) as f32 * share).round() as usize]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Frames for `secs` seconds where `level(t)` gives each frame's level.
    fn frames(secs: f64, level: impl Fn(f64, usize) -> f32) -> Vec<f32> {
        (0..(secs * 50.0) as usize)
            .map(|i| level(i as f64 * 0.02, i))
            .collect()
    }

    #[test]
    fn a_ducked_bed_and_a_hit_in_the_pause_are_found() {
        // Speech 0-3 s and 5-8 s at -20 with dips every 5th frame down to the bed, a bed at
        // -44 under speech and -32 in the pause, a hit at 4 s.
        let speech = [(0, 3_000_000), (5_000_000, 8_000_000)];
        let levels = frames(8.0, |t, i| {
            let talking = t < 3.0 || t >= 5.0;
            if talking {
                if i % 5 == 0 {
                    -44.0
                } else {
                    -20.0
                }
            } else if (4.0..4.2).contains(&t) {
                -10.0
            } else {
                -32.0
            }
        });
        let read = analyse(&levels, 0, &speech);
        assert_eq!(read.voice_db, Some(-20.0));
        assert_eq!(read.dip_db, Some(-44.0));
        assert_eq!(read.bed_under_voice_db(), Some(24.0));
        assert_eq!(read.ducks_db(), Some(12.0));
        assert_eq!(read.bed, vec![(0, 8_000_000)]);
        assert_eq!(read.hits.len(), 1, "{:?}", read.hits);
        let hit = &read.hits[0];
        assert_eq!(hit.at_us, 4_000_000);
        assert_eq!(hit.length_us, 200_000);
        assert!(!hit.in_speech);
        assert_eq!(hit.over_db, 10.0);
    }

    #[test]
    fn quiet_pauses_are_no_bed_and_speech_starting_is_no_hit() {
        let speech = [(1_000_000, 3_000_000), (5_000_000, 7_000_000)];
        let levels = frames(8.0, |t, i| {
            let talking = (1.0..3.0).contains(&t) || (5.0..7.0).contains(&t);
            match (talking, i % 6) {
                (true, 0) => -70.0,
                (true, _) => -18.0,
                _ => -70.0,
            }
        });
        let read = analyse(&levels, 0, &speech);
        assert!(read.bed.is_empty(), "{:?}", read.bed);
        assert_eq!(read.bed_under_voice_db(), None);
        assert_eq!(read.ducks_db(), None);
        assert!(read.hits.is_empty(), "{:?}", read.hits);
    }

    /// RES-7's leftover: a bed that drops 10 dB at 12 s (a new, quieter song) is one change,
    /// found in the pauses; the same bed ducking 12 dB under every line is no change.
    #[test]
    fn the_music_changing_is_found_and_a_duck_is_not() {
        // Lines of 2 s with 2 s pauses from 1 s; the bed at -24 in the pauses, -36 under
        // speech, then -34 in the pauses (-46 under speech) from 12 s.
        let speech: Vec<(u64, u64)> = (0..6)
            .map(|n| (1_000_000 + n * 4_000_000, 3_000_000 + n * 4_000_000))
            .collect();
        let levels = frames(24.0, |t, _| {
            let talking = speech
                .iter()
                .any(|&(a, b)| t >= a as f64 / 1e6 && t < b as f64 / 1e6);
            let bed = if t < 12.0 { -24.0 } else { -34.0 };
            if talking {
                -18.0
            } else {
                bed
            }
        });
        let read = analyse(&levels, 0, &speech);
        assert_eq!(read.bed, vec![(0, 24_000_000)]);
        assert_eq!(read.changes.len(), 1, "{:?}", read.changes);
        let Change {
            at_us: at,
            moved_db: moved,
            new_song,
        } = read.changes[0];
        assert!((10_000_000..=14_000_000).contains(&at), "{at}");
        assert_eq!((moved, new_song), (-10.0, false));
        // A steady bed ducked under speech: no change.
        let steady = frames(24.0, |t, _| {
            let talking = speech
                .iter()
                .any(|&(a, b)| t >= a as f64 / 1e6 && t < b as f64 / 1e6);
            if talking {
                -18.0
            } else {
                -24.0
            }
        });
        assert!(analyse(&steady, 0, &speech).changes.is_empty());
    }
    /// With the music split, the bed is measured on it: its level under speech gives how far
    /// under the voice it sits and its pauses the ducking, a level change it makes is marked a
    /// new song when the split music says so, and a new song as loud as the old one is found.
    #[test]
    fn the_split_music_gives_the_bed_and_its_new_songs() {
        use super::super::sound_split::{Effect, Music, Split};
        let speech: Vec<(u64, u64)> = (0..10)
            .map(|n| (1_000_000 + n * 4_000_000, 3_000_000 + n * 4_000_000))
            .collect();
        let talking = |t: f64| {
            speech
                .iter()
                .any(|&(a, b)| t >= a as f64 / 1e6 && t < b as f64 / 1e6)
        };
        // The mix: a voice at -18 and the bed at -24 in the pauses.
        let mix = frames(40.0, |t, _| if talking(t) { -18.0 } else { -24.0 });
        let mut read = analyse(&mix, 0, &speech);
        // The music alone: -24 in the pauses, ducked to -34 under speech, 10 dB quieter from
        // 20 s; the split also heard a new song at 12 s, as loud as the first, and one at 20.2 s.
        let music = frames(40.0, |t, _| {
            let level = if t < 20.0 { -24.0 } else { -34.0 };
            if talking(t) {
                level - 10.0
            } else {
                level
            }
        });
        let split = Split {
            effects: vec![Effect {
                at_us: 5_000_000,
                peak_db: -12.0,
                length_us: 200_000,
            }],
            music: Music {
                levels: music,
                songs: vec![12_000_000, 20_200_000],
            },
        };
        read.split(&split, &speech);
        assert!(read.split);
        assert_eq!(read.hits.len(), 1);
        let levels = read.music.clone().unwrap();
        assert_eq!(levels.speech_db, Some(-34.0));
        assert_eq!(levels.pause_db, Some(-24.0));
        assert_eq!(read.bed_under_voice_db(), Some(16.0));
        assert_eq!(read.ducks_db(), Some(10.0));
        let found: Vec<(u64, f32, bool)> = read
            .changes
            .iter()
            .map(|c| (c.at_us, c.moved_db, c.new_song))
            .collect();
        assert_eq!(found.len(), 2, "{found:?}");
        assert_eq!(
            (found[0].0, found[0].1, found[0].2),
            (12_000_000, 0.0, true)
        );
        assert!((18_000_000..=22_000_000).contains(&found[1].0), "{found:?}");
        assert_eq!((found[1].1, found[1].2), (-10.0, true));
    }
}
