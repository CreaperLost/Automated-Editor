//! The sounds a transcriber tags between words ("[laughs]", "[βήχας]"): which kind each is, and
//! where it is really heard.
//!
//! Scribe writes the tag in the language spoken, and stretches it over the quiet next to it, up
//! to the next word: a cough can span two minutes. So a tag's own times protect nothing; the
//! microphone says where the sound is.
use super::edit::normalize;
use super::{Transcript, TranscriptWord, WordKind};

/// What a tag says was heard, as far as an edit cares.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SoundKind {
    Laugh,
    /// A scream, a shout, a gasp.
    Scream,
    /// Cheering, applause.
    Cheer,
    /// Coughs, sniffs, typing, knocks and everything else.
    Other,
}

impl SoundKind {
    /// A reaction is worth watching: the gap pass keeps it. Any other sound goes with its gap.
    pub fn is_reaction(self) -> bool {
        self != SoundKind::Other
    }
}

/// How the words for each kind begin, as `normalize` gives them, in English and Greek. Cheering
/// first: "ζητωκραυγές" are cheers, "κραυγή" is a scream.
const STEMS: &[(SoundKind, &[&str])] = &[
    (
        SoundKind::Cheer,
        &[
            "cheer",
            "applau",
            "clap",
            "ζητωκραυγ",
            "χειροκροτ",
            "παλαμακ",
            "επευφημ",
            "πανηγυρι",
        ],
    ),
    (
        SoundKind::Laugh,
        &[
            "laugh",
            "giggl",
            "chuckl",
            "snicker",
            "γελ",
            "χαχ",
            "χασκογελ",
            "κρυφογελ",
        ],
    ),
    (
        SoundKind::Scream,
        &[
            "scream",
            "gasp",
            "yell",
            "shout",
            "shriek",
            "ουρλια",
            "κραυγ",
            "φωναζ",
            "τσιριζ",
            "τσιριδ",
            "στριγκλ",
        ],
    ),
];

pub fn sound_kind(tag: &str) -> SoundKind {
    let words: Vec<String> = tag
        .split(|c: char| !c.is_alphanumeric())
        .map(normalize)
        .collect();
    STEMS
        .iter()
        .find(|(_, stems)| {
            words
                .iter()
                .any(|word| stems.iter().any(|stem| word.starts_with(stem)))
        })
        .map_or(SoundKind::Other, |&(kind, _)| kind)
}

/// Quiet shorter than this is inside a sound: the breaths of a laugh.
const BREATH_US: u64 = 500_000;
/// Of a tag heard in several places, those at least this share of the longest are the sound;
/// shorter ones are a knock or a breath in the quiet the tag was stretched over.
const HEARD_SHARE: f64 = 0.25;

/// `transcript` for a cutting pass: each tagged sound to keep (the reactions, or every one with
/// `keep_all`) stands where it is heard, as a word would, and the other tags are gone. `quiet`
/// and `covered` are the stretches of the microphone below the pass's level and with audio.
/// A tag with nothing heard in it is dropped. For the analysis only; ids can repeat.
pub(crate) fn with_heard_sounds(
    transcript: &Transcript,
    quiet: &[(u64, u64)],
    covered: &[(u64, u64)],
    keep_all: bool,
) -> Transcript {
    let words = transcript
        .words
        .iter()
        .flat_map(|word| {
            if word.kind == WordKind::Word {
                return vec![word.clone()];
            }
            if !keep_all && !sound_kind(&word.text).is_reaction() {
                return Vec::new();
            }
            heard(
                (word.source_start_us, word.source_end_us),
                quiet,
                covered,
                keep_all,
            )
            .into_iter()
            .map(|(source_start_us, source_end_us)| TranscriptWord {
                kind: WordKind::Word,
                source_start_us,
                source_end_us,
                confidence: None,
                ..word.clone()
            })
            .collect()
        })
        .collect();
    Transcript {
        words,
        ..transcript.clone()
    }
}

/// Where the tag at `span` sounds. With `every`, its short sounds too (typing is all of them).
fn heard(
    span: (u64, u64),
    quiet: &[(u64, u64)],
    covered: &[(u64, u64)],
    every: bool,
) -> Vec<(u64, u64)> {
    let audio: Vec<(u64, u64)> = covered
        .iter()
        .map(|&(a, b)| (a.max(span.0), b.min(span.1)))
        .filter(|(a, b)| b > a)
        .collect();
    let sounds = crate::ranges::merge_near(crate::ranges::subtract(&audio, quiet), BREATH_US);
    let longest = sounds.iter().map(|(a, b)| b - a).max().unwrap_or(0);
    sounds
        .into_iter()
        .filter(|(a, b)| every || (b - a) as f64 >= longest as f64 * HEARD_SHARE)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transcript::{test_word, ProviderKind};

    #[test]
    fn tags_are_sorted_in_english_and_greek() {
        for tag in [
            "[laughs]",
            "(laughter)",
            "[γελάει]",
            "[γελά]",
            "[ΓΕΛΙΑ]",
            "[χαχανίζει]",
        ] {
            assert_eq!(sound_kind(tag), SoundKind::Laugh, "{tag}");
        }
        for tag in [
            "[screams]",
            "[gasps]",
            "[ουρλιάζει]",
            "[κραυγή]",
            "[φωνάζει]",
        ] {
            assert_eq!(sound_kind(tag), SoundKind::Scream, "{tag}");
        }
        for tag in [
            "[crowd cheering]",
            "[applause]",
            "[ζητωκραυγές]",
            "[χειροκρότημα]",
        ] {
            assert_eq!(sound_kind(tag), SoundKind::Cheer, "{tag}");
        }
        // The other tags of George's GTA 6 recordings, 25 Dec, and two near misses.
        for tag in [
            "[βήχας]",
            "[βήχει]",
            "[μύτη που φυσάει]",
            "[ήχος μύτης]",
            "[ήχος πληκτρολογίου]",
            "[καθάρισμα λαιμού]",
            "[ήχος χτυπήματος]",
            "[ήχος από τα χείλη]",
            "[keyboard clacking]",
            "[thunderclap]",
        ] {
            assert_eq!(sound_kind(tag), SoundKind::Other, "{tag}");
        }
    }

    fn tagged(tag: &str, start_ms: u64, end_ms: u64) -> Transcript {
        let mut sound = test_word(tag, start_ms, end_ms);
        sound.kind = WordKind::AudioEvent;
        Transcript::new(
            "mic".into(),
            ProviderKind::OpenRouter,
            "test".into(),
            None,
            vec![
                test_word("πριν", 0, 1000),
                sound,
                test_word("μετά", 20_000, 21_000),
            ],
        )
    }

    fn sounds(t: &Transcript) -> Vec<(u64, u64)> {
        t.words[1..t.words.len() - 1]
            .iter()
            .map(|w| (w.source_start_us, w.source_end_us))
            .collect()
    }

    #[test]
    fn a_laugh_stays_where_it_is_heard_and_a_cough_goes() {
        let covered = [(0, 21_000_000)];
        // Heard at 2.0-2.6 and 2.8-3.5 s (one laugh with a breath in it), then a knock at 9 s.
        let quiet = [
            (1_000_000, 2_000_000),
            (2_600_000, 2_800_000),
            (3_500_000, 9_000_000),
            (9_050_000, 20_000_000),
        ];
        let laugh = tagged("[γελάει]", 1010, 19_900);
        assert_eq!(
            sounds(&with_heard_sounds(&laugh, &quiet, &covered, false)),
            vec![(2_000_000, 3_500_000)]
        );
        let cough = tagged("[βήχας]", 1010, 19_900);
        assert!(sounds(&with_heard_sounds(&cough, &quiet, &covered, false)).is_empty());
        // Every sound asked for: the knock too, still not the quiet between.
        assert_eq!(
            sounds(&with_heard_sounds(&cough, &quiet, &covered, true)),
            vec![(2_000_000, 3_500_000), (9_000_000, 9_050_000)]
        );
        // Nothing heard in it, or no audio there.
        let silent = [(1_000_000, 20_000_000)];
        assert!(sounds(&with_heard_sounds(&laugh, &silent, &covered, true)).is_empty());
        assert!(sounds(&with_heard_sounds(&laugh, &[], &[(0, 1_000_000)], true)).is_empty());
    }
}
