//! Spoken directions (DIR-1): while recording, the user says a trigger word and then what the
//! editor should do ("editor, zoom in here"). Only a sentence that starts with the word counts.
//! Each one becomes a note ([`crate::notes`]) at its moment, which the agent cuts and does.
use crate::project::revision::EditDocument;
use crate::transcript::{store, Transcript, TranscriptWord, WordKind};
use std::path::Path;

/// The preset choice holding the user's own word or words ("hey editor"); "" turns directions
/// off.
pub const CHOICE: &str = "directionWord";
/// What starts a direction when the preset names no word: English, Greek, and how Greek
/// transcripts write the English one.
const WORDS: [&str; 3] = ["editor", "μοντέρ", "έντιτορ"];
/// A pause this long starts a new sentence where the transcript has no full stop.
const PAUSE_US: u64 = 700_000;
/// The most words of one direction.
const MAX_WORDS: usize = 40;

#[derive(Clone, Debug, PartialEq)]
pub struct Direction {
    /// The asset whose time the moments are in.
    pub media: String,
    pub start_us: u64,
    pub end_us: u64,
    /// What to do, without the trigger word.
    pub text: String,
}

impl Direction {
    /// Whether a word of `media` said over `start_us..end_us` is part of this direction.
    pub fn holds(&self, media: &str, start_us: u64, end_us: u64) -> bool {
        self.media == media && start_us < self.end_us && self.start_us < end_us
    }
}

/// Lower case letters and digits only, Greek accents dropped.
pub(crate) fn plain(text: &str) -> String {
    text.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'ά' => 'α',
            'έ' => 'ε',
            'ή' => 'η',
            'ί' | 'ϊ' | 'ΐ' => 'ι',
            'ό' => 'ο',
            'ύ' | 'ϋ' | 'ΰ' => 'υ',
            'ώ' => 'ω',
            'ς' => 'σ',
            c => c,
        })
        .collect()
}

fn ends_sentence(word: &TranscriptWord) -> bool {
    word.text.trim_end().ends_with(['.', '!', '?', ';', '…'])
}

/// A trigger as the words it is said in: "Hey, editor" is `["hey", "editor"]`.
fn trigger(text: &str) -> Vec<String> {
    text.split_whitespace()
        .map(plain)
        .filter(|w| !w.is_empty())
        .collect()
}

/// What starts a direction in `document`'s preset, each as its words.
fn triggers(document: &EditDocument) -> Vec<Vec<String>> {
    let own = crate::preset::of(document)
        .choices
        .get(CHOICE)
        .and_then(|v| v.as_str().map(trigger));
    match own {
        Some(words) if words.is_empty() => Vec::new(),
        Some(words) => vec![words],
        None => WORDS.iter().map(|w| trigger(w)).collect(),
    }
}

/// The directions said in one transcript, in order.
fn said(media: &str, transcript: &Transcript, triggers: &[Vec<String>]) -> Vec<Direction> {
    let words: Vec<&TranscriptWord> = transcript
        .words
        .iter()
        .filter(|w| w.kind == WordKind::Word && !plain(&w.text).is_empty())
        .collect();
    let breaks = |i: usize| {
        ends_sentence(words[i])
            || words.get(i + 1).is_none_or(|next| {
                next.source_start_us.saturating_sub(words[i].source_end_us) >= PAUSE_US
            })
    };
    let plain_words: Vec<String> = words.iter().map(|w| plain(&w.text)).collect();
    // How many words the trigger said at `i` takes ("hey editor" is two), if one is.
    let called = |i: usize| {
        triggers
            .iter()
            .filter(|t| plain_words[i..].starts_with(t))
            // "Hey, editor": a comma inside the trigger is fine, a sentence's end is not.
            .filter(|t| (i..i + t.len() - 1).all(|j| !breaks(j)))
            .map(Vec::len)
            .max()
    };
    let mut found = Vec::new();
    let mut i = 0;
    while i < words.len() {
        let length = called(i).filter(|_| i == 0 || breaks(i - 1));
        let Some(length) = length else {
            i += 1;
            continue;
        };
        // "Editor. Zoom in here.": a stop right after the word is part of calling it.
        let first = i + length;
        let mut last = first;
        while last < words.len() && last + 1 - first < MAX_WORDS && !breaks(last) {
            last += 1;
        }
        let last = last.min(words.len() - 1);
        if first > last {
            break;
        }
        found.push(Direction {
            media: media.into(),
            start_us: words[i].source_start_us,
            end_us: words[last].source_end_us,
            text: words[first..=last]
                .iter()
                .map(|w| w.text.trim())
                .collect::<Vec<_>>()
                .join(" "),
        });
        i = last + 1;
    }
    found
}

/// Every direction said into the microphones of `document`, cut or not.
pub fn find(root: &Path, document: &EditDocument) -> Vec<Direction> {
    let triggers = triggers(document);
    if triggers.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    for asset in &document.assets {
        for stream in &asset.streams {
            if stream.role != crate::sequence::Role::Mic {
                continue;
            }
            let key = format!("{}.{}", asset.id, stream.id);
            if let Ok(Some(transcript)) = store::load_transcript(root, &key) {
                out.extend(said(&asset.id, &transcript, &triggers));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transcript::{test_word, ProviderKind};

    /// Half a second a word, with a pause of `|` seconds.
    fn transcript(text: &str) -> Transcript {
        let mut at = 1_000_000;
        let mut words = Vec::new();
        for part in text.split_whitespace() {
            if part == "|" {
                at += 1_000_000;
                continue;
            }
            words.push(test_word(part, at / 1000, (at + 400_000) / 1000));
            at += 500_000;
        }
        Transcript::new(
            "rec.mic".into(),
            ProviderKind::Parakeet,
            "test".into(),
            None,
            words,
        )
    }

    fn texts(text: &str) -> Vec<String> {
        let triggers: Vec<Vec<String>> = WORDS.iter().map(|w| trigger(w)).collect();
        said("rec", &transcript(text), &triggers)
            .into_iter()
            .map(|d| d.text)
            .collect()
    }

    #[test]
    fn only_sentences_that_start_with_the_word_are_directions() {
        assert_eq!(
            texts(
                "This is the menu. Editor, zoom in here. Open the editor and press save. \
                 Editor. Cut that last part. Now we go on."
            ),
            vec!["zoom in here.", "Cut that last part."]
        );
        // No full stops: pauses part the sentences.
        assert_eq!(
            texts("we go left | editor add a boom here | and he falls"),
            vec!["add a boom here"]
        );
        assert!(texts("Editor").is_empty());
        assert!(texts("Editors are great. My editor zoom in.").is_empty());
    }

    #[test]
    fn greek_directions_are_found_with_or_without_accents() {
        assert_eq!(
            texts(
                "Πάμε στον μύθο. Μοντέρ, κάνε ζουμ εδώ. Ο μοντέρ μου είναι καλός. \
                 Έντιτορ, βάλε έναν ήχο."
            ),
            vec!["κάνε ζουμ εδώ.", "βάλε έναν ήχο."]
        );
        assert_eq!(texts("ΜΟΝΤΕΡ κόψε το"), vec!["κόψε το"]);
    }

    #[test]
    fn a_direction_spans_its_trigger_word_too() {
        let triggers = vec![trigger("editor")];
        let found = said("rec", &transcript("Hi. Editor, zoom in. Bye."), &triggers);
        assert_eq!((found[0].start_us, found[0].end_us), (1_500_000, 2_900_000));
    }

    /// 2 Jan dogfood: a trigger of two words ("hey editor") was one squashed word that no
    /// transcript word could ever be, so no direction was found.
    #[test]
    fn a_trigger_of_several_words_is_found_said_in_a_row() {
        let triggers = vec![trigger("Hey, editor")];
        assert_eq!(
            triggers,
            vec![vec!["hey".to_string(), "editor".to_string()]]
        );
        let found: Vec<String> = said(
            "rec",
            &transcript(
                "Hey, editor, zoom in here. Hey there, editor fans. Hey. Editor, cut this. \
                 Editor, add a boom.",
            ),
            &triggers,
        )
        .into_iter()
        .map(|d| d.text)
        .collect();
        // A stop between its words parts them; the last word alone is not the trigger.
        assert_eq!(found, vec!["zoom in here."]);
        let found = said(
            "rec",
            &transcript("So. Hey editor | add a boom here"),
            &triggers,
        );
        assert_eq!(found[0].text, "add a boom here");
        assert_eq!(found[0].start_us, 1_500_000);
    }
}
