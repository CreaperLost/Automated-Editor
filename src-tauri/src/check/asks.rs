//! A spoken ask with nothing on screen (CHK-7): "πάτα like", "γράψτε στα σχόλια", "subscribe"
//! said where no like, comment or subscribe overlay plays. The GTA 6 myths edit was called
//! finished with four such asks and no overlay (26 Dec); the rule is in the graphics text too,
//! but a check doesn't depend on the agent reading it.
use super::said_shown::{said_words, Said};
use super::{clock, Builder, Kind, Severity};
use crate::project::revision::EditDocument;
use crate::timeline::TimelineMapper;
use crate::transcript::Transcript;
use std::path::Path;

/// An overlay this long before the ask starts, or after it ends, still answers it.
const BEFORE_US: u64 = 3_000_000;
const AFTER_US: u64 = 5_000_000;
/// Asks of one kind closer than this are one ask said again: one note.
const SAME_ASK_US: u64 = 10_000_000;

/// One kind of ask: what it is called, the words that make it (accents off, lower case, each
/// a phrase of whole words), the templates that answer it and the words in a graphic's own name
/// that do (whole words, so "Unlikely" or "Likely" never answer a like ask). A named word ending
/// in `-` is the start of a word, for Greek's many endings ("σχολίων", "εγγραφής").
struct Ask {
    name: &'static str,
    phrases: &'static [&'static [&'static str]],
    templates: &'static [&'static str],
    named: &'static [&'static str],
}

const ASKS: [Ask; 3] = [
    Ask {
        name: "like",
        phrases: &[
            &["hit", "like"],
            &["hit", "the", "like"],
            &["hit", "that", "like"],
            &["smash", "like"],
            &["smash", "the", "like"],
            &["smash", "that", "like"],
            &["leave", "a", "like"],
            &["drop", "a", "like"],
            &["give", "it", "a", "like"],
            &["like", "the", "video"],
            &["like", "this", "video"],
            &["like", "button"],
            &["like", "and", "subscribe"],
            &["like", "comment"],
            &["like", "and", "comment"],
            &["πατα", "like"],
            &["πατηστε", "like"],
            &["πατα", "το", "like"],
            &["πατηστε", "το", "like"],
            &["πατα", "το", "λαικ"],
            &["πατηστε", "το", "λαικ"],
            &["κανε", "like"],
            &["κανετε", "like"],
            &["καντε", "like"],
            &["ενα", "like"],
            &["πατα", "λαικ"],
            &["πατηστε", "λαικ"],
            &["κανε", "λαικ"],
            &["κανετε", "λαικ"],
            &["καντε", "λαικ"],
            &["ενα", "λαικ"],
        ],
        templates: &["like", "video-page"],
        named: &["like", "likes", "λαικ"],
    },
    Ask {
        name: "comment",
        phrases: &[
            &["in", "the", "comments"],
            &["leave", "a", "comment"],
            &["drop", "a", "comment"],
            &["comment", "below"],
            &["comment", "down", "below"],
            &["comment", "and", "subscribe"],
            &["στα", "σχολια"],
            &["σχολιαστε"],
            &["ενα", "σχολιο"],
        ],
        templates: &["comment"],
        named: &["comment", "comments", "σχολιο-", "σχολια-", "σχολιω-"],
    },
    Ask {
        name: "subscribe",
        phrases: &[
            &["subscribe"],
            &["εγγραφειτε"],
            &["γραφτειτε"],
            &["κανε", "εγγραφη"],
            &["κανετε", "εγγραφη"],
            &["καντε", "εγγραφη"],
            &["κανεις", "εγγραφη"],
        ],
        templates: &["subscribe", "video-page", "follow"],
        named: &[
            "subscribe",
            "subscribed",
            "εγγραφη-",
            "εγγραφει-",
            "εγγραφες",
            "εγγραψου",
            "follow",
        ],
    },
];

/// The asks said in `words` (in edited time): the ask's index, its start and end.
fn said_asks(words: &[Said]) -> Vec<(usize, u64, u64)> {
    let plain: Vec<String> = words
        .iter()
        .map(|w| crate::transcript::edit::normalize(&w.text))
        .collect();
    let mut found = Vec::new();
    for i in 0..plain.len() {
        for (kind, ask) in ASKS.iter().enumerate() {
            let hit = ask.phrases.iter().find(|phrase| {
                plain.len() - i >= phrase.len()
                    && phrase.iter().zip(&plain[i..]).all(|(p, w)| p == w)
            });
            if let Some(phrase) = hit {
                found.push((kind, words[i].start_us, words[i + phrase.len() - 1].end_us));
            }
        }
    }
    found
}

/// Whether a graphic called by `words` (from [`name_words`]) answers `ask`.
fn named(ask: &Ask, words: &[String]) -> bool {
    words.iter().any(|w| {
        ask.named.iter().any(|n| match n.strip_suffix('-') {
            Some(start) => w.starts_with(start),
            None => w == n,
        })
    })
}

/// The words of a graphic's name, accents off and lower case.
fn name_words(name: &str) -> Vec<String> {
    name.split(|c: char| !c.is_alphanumeric())
        .map(crate::transcript::edit::normalize)
        .filter(|w| !w.is_empty())
        .collect()
}

/// Every note for `document`'s timeline.
pub(super) fn find(
    out: &mut Builder,
    root: &Path,
    document: &EditDocument,
    speech: &[(Transcript, TimelineMapper)],
) {
    if speech.is_empty() {
        return;
    }
    let asks = said_asks(&said_words(speech));
    if asks.is_empty() {
        return;
    }
    // Each graphic that plays: when, its template and its name.
    let graphics: Vec<(u64, u64, Option<String>, Vec<String>)> = document
        .sequence
        .video_tracks()
        .filter(|t| !t.hidden)
        .flat_map(|t| &t.clips)
        .filter_map(|c| {
            let asset = document.asset(&c.asset).filter(|a| a.is_graphic())?;
            let template = crate::graphics::read_source(&crate::graphics::folder(root, &asset.id))
                .ok()
                .and_then(|s| s.template);
            Some((c.start_us, c.end_us(), template, name_words(&asset.name)))
        })
        .collect();
    let mut told: Vec<(usize, u64)> = Vec::new();
    for (kind, start, end) in asks {
        let ask = &ASKS[kind];
        let answered = graphics.iter().any(|(from, to, template, name)| {
            let fits = template
                .as_deref()
                .is_some_and(|t| ask.templates.contains(&t))
                || named(ask, name);
            fits && *from < end + AFTER_US && *to + BEFORE_US > start
        });
        if answered
            || told
                .iter()
                .any(|&(k, at)| k == kind && start < at + SAME_ASK_US)
        {
            continue;
        }
        told.push((kind, start));
        out.push(
            Kind::AskNotShown,
            Severity::Warning,
            format!("A {} ask with nothing on screen", ask.name),
            format!(
                "At {} the voice asks for a {} and no {} overlay plays near it. Add one \
                 there (graphic_add, template `{}`).",
                clock(start),
                ask.name,
                ask.name,
                ask.templates[0]
            ),
        )
        .at(start, end);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(text: &str) -> Vec<Said> {
        text.split_whitespace()
            .enumerate()
            .map(|(i, w)| Said {
                start_us: i as u64 * 400_000,
                end_us: i as u64 * 400_000 + 300_000,
                text: w.to_string(),
            })
            .collect()
    }

    fn kinds(text: &str) -> Vec<&'static str> {
        said_asks(&words(text))
            .into_iter()
            .map(|(k, _, _)| ASKS[k].name)
            .collect()
    }

    #[test]
    fn asks_are_heard_in_greek_and_english_and_other_words_are_not() {
        assert_eq!(kinds("Πάτα like αν σου άρεσε"), ["like"]);
        assert_eq!(
            kinds("και γράψτε στα σχόλια τον δικό σας μύθο"),
            ["comment"]
        );
        assert_eq!(kinds("Κάντε εγγραφή στο κανάλι"), ["subscribe"]);
        assert_eq!(kinds("so smash that like button"), ["like", "like"]);
        assert_eq!(
            kinds("let me know in the comments, and subscribe!"),
            ["comment", "subscribe"]
        );
        // The way they are said most (30 Dec).
        assert_eq!(kinds("Πατήστε το like στο βίντεο"), ["like"]);
        assert_eq!(kinds("please like and subscribe"), ["like", "subscribe"]);
        assert_eq!(
            kinds("like, comment and subscribe"),
            ["like", "comment", "subscribe"]
        );
        // Not asks.
        assert!(kinds("it looks like the comment in the code").is_empty());
        assert!(kinds("τι σου αρέσει, το like ή όχι").is_empty());
        assert!(kinds("we have 1000 subscribers, I like that").is_empty());
    }

    /// The ask notes `run` gives for `said` (word, start ms), with a `template` graphic from
    /// 10 s to 16 s when one is given.
    fn notes(said: &[(&str, u64)], template: Option<&str>) -> Vec<String> {
        use super::super::tests::{document, save_words, S};
        use crate::sequence::edit::SequenceEdit;
        let dir = tempfile::tempdir().unwrap();
        let words: Vec<_> = said.iter().map(|&(t, at)| (t, at, at + 280)).collect();
        save_words(dir.path(), &words);
        let mut doc = document(60);
        if let Some(template) = template {
            let asset =
                crate::graphics::create(dir.path(), template, None, &serde_json::Map::new())
                    .unwrap();
            doc.assets.push(asset.clone());
            let edit = SequenceEdit::OnNewTrack {
                track_kind: crate::sequence::TrackKind::Video,
                edit: Box::new(SequenceEdit::PlaceAsset {
                    asset_id: asset.id.clone(),
                    at_us: 10 * S,
                    track_id: None,
                    streams: Vec::new(),
                    range: Some(crate::sequence::SourceRange {
                        start_us: 0,
                        end_us: 6 * S,
                    }),
                }),
            };
            doc.sequence = crate::sequence::edit::apply(&doc.sequence, &doc.assets, &edit)
                .unwrap()
                .0;
        }
        super::super::run(dir.path(), &doc, &[])
            .findings
            .into_iter()
            .filter(|f| f.kind == Kind::AskNotShown)
            .map(|f| f.title)
            .collect()
    }

    #[test]
    fn a_graphic_answers_an_ask_by_a_whole_word_of_its_name() {
        let answers = |name: &str, kind: usize| named(&ASKS[kind], &name_words(name));
        assert!(answers("Like button", 0));
        assert!(answers("Κάνε λάικ!", 0));
        assert!(answers("Γράψτε στα Σχόλια", 1));
        assert!(answers("Εγγραφείτε", 2));
        assert!(!answers("Unlikely fact", 0));
        assert!(!answers("Likely outcome", 0));
        assert!(!answers("Commentary card", 1));
        // Greek endings (30 Dec): every form of the word, not words that only start alike.
        assert!(answers("Κουτί σχολίων", 1));
        assert!(answers("Σχολιάστε!", 1));
        assert!(answers("Κάνε εγγραφή", 2));
        assert!(answers("Κουμπί εγγραφής", 2));
        assert!(!answers("Σχολικό βιβλίο", 1));
        assert!(!answers("Έγγραφο", 2));
    }

    #[test]
    fn an_ask_with_no_overlay_near_it_gives_one_line() {
        let ask = [("Πάτα", 12_000), ("like", 12_300), ("φίλε", 12_600)];
        assert_eq!(notes(&ask, None), ["A like ask with nothing on screen"]);
        assert!(notes(&ask, Some("like")).is_empty());
        assert!(notes(&ask, Some("video-page")).is_empty());
        // Another overlay does not answer it.
        assert_eq!(notes(&ask, Some("subscribe")).len(), 1);
        // Too far from the overlay.
        let late = [("hit", 40_000), ("like", 40_300)];
        assert_eq!(notes(&late, Some("like")).len(), 1);
        // Said again a few seconds later: still one line.
        let twice = [
            ("γράψτε", 30_000),
            ("στα", 30_300),
            ("σχόλια", 30_600),
            ("στα", 33_000),
            ("σχόλια", 33_300),
        ];
        assert_eq!(
            notes(&twice, None),
            ["A comment ask with nothing on screen"]
        );
    }
}
