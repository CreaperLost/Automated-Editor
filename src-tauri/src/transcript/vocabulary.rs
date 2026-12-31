//! The user's vocabulary (LNG-5): product names and jargon written the way the user writes
//! them. Scribe is biased towards them while it listens (`keyterms`); after any transcriber,
//! the words that spell a term with other spacing or case ("claude code", "chat gpt") take
//! the term's spelling. Parakeet takes no hints, so for it a run of two or more words that
//! sounds like a term ("cloud code") becomes the term too. A single word that only sounds like
//! one ("codecs" for Codex) takes it only where the speaker is plainly talking about it: the
//! term itself, spelled right, within [`NEAR_WORDS`] words, and never an everyday word that
//! happens to sound alike ("cloud" near Claude is a real cloud).
use super::{TranscriptWord, WordKind};

/// Most words a heard run may span beyond the term's own.
const EXTRA_WORDS: usize = 2;
/// How near (in words either way) the term must be said right for a single sound-alike word
/// to take it.
const NEAR_WORDS: usize = 30;
/// Everyday words that sound like product names; a single one is never respelled.
const EVERYDAY: &[&str] = &[
    "cloud",
    "clouds",
    "could",
    "code",
    "codes",
    "coded",
    "coding",
    "called",
    "cold",
    "close",
    "clause",
    "claws",
    "card",
    "cards",
    "cord",
    "course",
    "cursor",
    "cursors",
    "git",
    "get",
    "got",
    "chat",
    "jam",
    "gem",
    "germ",
    "lama",
    "llama",
    "mid",
    "journey",
    "notion",
    "slack",
    "zoom",
    "teams",
    "word",
    "excel",
    "copilot",
    "pilot",
    "bard",
    "grok",
    "rock",
    "perplexity",
];

/// Gives terms their spelling in `words`, returning what changed (`"cloud code" -> "Claude
/// Code" (2)`). `sound_alike` also takes runs that sound like a term. A run merged into one
/// word keeps its first word's id; every other word keeps its own.
pub fn apply(words: &mut Vec<TranscriptWord>, terms: &[String], sound_alike: bool) -> Vec<String> {
    respell(words, terms, sound_alike, true)
}

/// Only words that spell a term with other case, accents or spacing take its spelling: nothing
/// that merely sounds alike. For a transcript already made, where nobody listens again.
pub fn apply_exact(words: &mut Vec<TranscriptWord>, terms: &[String]) -> Vec<String> {
    respell(words, terms, false, false)
}

/// [`apply_exact`] on a saved transcript. A run merged into one word keeps its first word's
/// id, so caption marks and AI suggestions stay on their own words; a merged word's other
/// marks go, and a suggestion that ended or started inside it takes the whole word.
pub fn apply_exact_saved(transcript: &mut super::Transcript, terms: &[String]) -> Vec<String> {
    let before: Vec<String> = transcript.words.iter().map(|w| w.id.clone()).collect();
    let changes = apply_exact(&mut transcript.words, terms);
    if transcript.words.len() == before.len() {
        return changes;
    }
    let kept: std::collections::HashSet<&str> =
        transcript.words.iter().map(|w| w.id.as_str()).collect();
    // Each id that went, with the word it went into: the last kept id before it.
    let mut into: std::collections::HashMap<String, String> = Default::default();
    let mut last_kept: Option<&String> = None;
    for id in &before {
        if kept.contains(id.as_str()) {
            last_kept = Some(id);
        } else if let Some(kept) = last_kept {
            into.insert(id.clone(), kept.clone());
        }
    }
    transcript
        .caption_marks
        .retain(|id, _| !into.contains_key(id));
    for span in &mut transcript.ai_suggestions {
        for id in [&mut span.first_word_id, &mut span.last_word_id] {
            if let Some(kept) = into.get(id.as_str()) {
                *id = kept.clone();
            }
        }
    }
    changes
}

/// Gives terms their spelling in written text (a title, a description), as [`apply_exact`]
/// does, and returns the text and what changed. Line breaks and punctuation stay; hashtags,
/// @names and words in capitals are left as written.
pub fn respell_text(text: &str, terms: &[String]) -> (String, Vec<String>) {
    // Each piece: what goes before its word (spaces, opening punctuation), and the word.
    let mut pieces: Vec<(&str, &str)> = Vec::new();
    let mut words = Vec::new();
    let mut at = 0;
    while at < text.len() {
        let rest = &text[at..];
        let start = rest
            .char_indices()
            .find(|(_, c)| !c.is_whitespace())
            .map_or(rest.len(), |(i, _)| i);
        if start == rest.len() {
            break;
        }
        let len = rest[start..]
            .char_indices()
            .find(|(_, c)| c.is_whitespace())
            .map_or(rest.len() - start, |(i, _)| i);
        let token = &rest[start..start + len];
        let lead = token
            .char_indices()
            .find(|(_, c)| c.is_alphanumeric())
            .map_or(token.len(), |(i, _)| i);
        let (opening, word) = token.split_at(lead);
        let letters_only: Vec<char> = word.chars().filter(|c| c.is_alphabetic()).collect();
        let shouted = letters_only.len() > 1 && letters_only.iter().all(|c| c.is_uppercase());
        let frozen = word.is_empty() || opening.contains(['#', '@']) || shouted;
        let n = words.len() as u64;
        words.push(TranscriptWord {
            id: format!("w-{n}"),
            text: word.to_string(),
            kind: if frozen {
                WordKind::AudioEvent
            } else {
                WordKind::Word
            },
            source_start_us: n,
            source_end_us: n,
            confidence: None,
            speaker: None,
        });
        pieces.push((&rest[..start + lead], word));
        at += start + len;
    }
    let changes = respell(&mut words, terms, false, false);
    if changes.is_empty() {
        return (text.to_string(), changes);
    }
    let mut out = String::with_capacity(text.len());
    for word in &words {
        // A merged word stands where its first piece stood.
        out.push_str(pieces[word.source_start_us as usize].0);
        out.push_str(&word.text);
    }
    out.push_str(&text[at..]);
    (out, changes)
}

fn respell(
    words: &mut Vec<TranscriptWord>,
    terms: &[String],
    sound_alike: bool,
    near: bool,
) -> Vec<String> {
    let mut terms: Vec<(&str, Vec<&str>, String)> = terms
        .iter()
        .map(|t| t.trim())
        .filter(|t| !t.is_empty())
        .map(|t| (t, t.split_whitespace().collect(), letters(t)))
        .filter(|(_, _, key)| key.chars().count() >= 3)
        .collect();
    // Longer terms first, so "Claude Code" wins over "Claude".
    terms.sort_by_key(|(_, tokens, key)| std::cmp::Reverse((tokens.len(), key.len())));
    let mut changes: Vec<(String, String, usize)> = Vec::new();
    let mut i = 0;
    while i < words.len() {
        let found = terms.iter().find_map(|(term, tokens, key)| {
            let most = (tokens.len() + EXTRA_WORDS).min(words.len() - i);
            (1..=most).rev().find_map(|span| {
                let run = &words[i..i + span];
                if run.iter().any(|w| w.kind != WordKind::Word) {
                    return None;
                }
                let heard: String = run.iter().map(|w| letters(&w.text)).collect();
                let same = heard == *key;
                let sounds =
                    sound_alike && (span > 1 || tokens.len() > 1) && sounds_like(&heard, key);
                (same || sounds).then_some((span, *term, tokens))
            })
        });
        let Some((span, term, tokens)) = found else {
            i += 1;
            continue;
        };
        let heard: Vec<String> = words[i..i + span].iter().map(|w| w.text.clone()).collect();
        let tail = trailing(heard.last().map_or("", String::as_str)).to_string();
        if span == tokens.len() {
            for (k, token) in tokens.iter().enumerate() {
                let own_tail = trailing(&heard[k]).to_string();
                words[i + k].text = format!("{token}{own_tail}");
            }
        } else {
            let end = words[i + span - 1].source_end_us;
            words[i].text = format!("{term}{tail}");
            words[i].source_end_us = end;
            words.drain(i + 1..i + span);
        }
        let before = heard
            .iter()
            .map(|w| w.trim_end_matches(|c: char| !c.is_alphanumeric()))
            .collect::<Vec<_>>()
            .join(" ");
        if before != term {
            match changes.iter_mut().find(|c| c.0 == before && c.1 == term) {
                Some(change) => change.2 += 1,
                None => changes.push((before, term.to_string(), 1)),
            }
        }
        i += if span == tokens.len() { span } else { 1 };
    }
    if near {
        near_sound_alikes(words, &terms, &mut changes);
    }
    changes
        .into_iter()
        .map(|(from, to, n)| match n {
            1 => format!("\"{from}\" -> \"{to}\""),
            n => format!("\"{from}\" -> \"{to}\" ({n})"),
        })
        .collect()
}

/// Single words that sound like a one-word term take it where the term is said right nearby
/// (any transcriber: Scribe's hints miss some too).
fn near_sound_alikes(
    words: &mut [TranscriptWord],
    terms: &[(&str, Vec<&str>, String)],
    changes: &mut Vec<(String, String, usize)>,
) {
    for (term, tokens, key) in terms.iter().filter(|(_, tokens, _)| tokens.len() == 1) {
        let said: Vec<usize> = words
            .iter()
            .enumerate()
            .filter(|(_, w)| w.kind == WordKind::Word && letters(&w.text) == *key)
            .map(|(i, _)| i)
            .collect();
        if said.is_empty() {
            continue;
        }
        for i in 0..words.len() {
            let heard = letters(&words[i].text);
            let alike = words[i].kind == WordKind::Word
                && heard != *key
                && !EVERYDAY.contains(&heard.as_str())
                && sounds_like(&heard, key);
            if !alike || !said.iter().any(|&j| j.abs_diff(i) <= NEAR_WORDS) {
                continue;
            }
            let before = words[i]
                .text
                .trim_end_matches(|c: char| !c.is_alphanumeric())
                .to_string();
            let tail = trailing(&words[i].text).to_string();
            words[i].text = format!("{}{tail}", tokens[0]);
            match changes.iter_mut().find(|c| c.0 == before && c.1 == *term) {
                Some(change) => change.2 += 1,
                None => changes.push((before, term.to_string(), 1)),
            }
        }
    }
}

/// Letters and digits, lower case, without accents: what a word spells whatever its spacing,
/// punctuation and accents ("Σαντος" spells Σάντος, "lucía" Lucia).
pub(crate) fn letters(text: &str) -> String {
    text.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .map(plain)
        .collect()
}

/// A lower-case letter without its accent; the Greek final sigma as σ.
fn plain(c: char) -> char {
    match c {
        'ά' => 'α',
        'έ' => 'ε',
        'ή' => 'η',
        'ί' | 'ϊ' | 'ΐ' => 'ι',
        'ό' => 'ο',
        'ύ' | 'ϋ' | 'ΰ' => 'υ',
        'ώ' => 'ω',
        'ς' => 'σ',
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' => 'a',
        'ç' => 'c',
        'è' | 'é' | 'ê' | 'ë' => 'e',
        'ì' | 'í' | 'î' | 'ï' => 'i',
        'ñ' => 'n',
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' => 'o',
        'ù' | 'ú' | 'û' | 'ü' => 'u',
        'ý' | 'ÿ' => 'y',
        c => c,
    }
}

/// Punctuation after a word's last letter, kept when the word is respelled.
fn trailing(text: &str) -> &str {
    let end = text
        .char_indices()
        .rev()
        .find(|(_, c)| c.is_alphanumeric())
        .map_or(0, |(i, c)| i + c.len_utf8());
    &text[end..]
}

/// Two spellings sound alike: the same consonants, in order, after spelling sounds one way,
/// and few letters apart.
fn sounds_like(heard: &str, term: &str) -> bool {
    let room = (term.chars().count() / 4).max(2);
    skeleton(heard) == skeleton(term) && distance(heard, term) <= room
}

/// The consonant outline of a spelling: "ph" as f, c, q and ck as k, x as ks, z as s; vowels
/// (and h, w, y) after the first letter dropped; doubled letters once.
fn skeleton(text: &str) -> String {
    let spelled = text
        .replace("ph", "f")
        .replace("ck", "k")
        .replace('x', "ks")
        .replace(['c', 'q'], "k")
        .replace('z', "s");
    let mut out = String::new();
    for (i, c) in spelled.chars().enumerate() {
        if i > 0 && "aeiouhwy".contains(c) {
            continue;
        }
        if out.ends_with(c) {
            continue;
        }
        out.push(c);
    }
    out
}

/// Edit distance between two spellings.
fn distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.chars().enumerate() {
        let mut previous = row[0];
        row[0] = i + 1;
        for (j, &cb) in b.iter().enumerate() {
            let next = (previous + usize::from(ca != cb))
                .min(row[j] + 1)
                .min(row[j + 1] + 1);
            previous = row[j + 1];
            row[j + 1] = next;
        }
    }
    row[b.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(text: &str) -> Vec<TranscriptWord> {
        text.split_whitespace()
            .enumerate()
            .map(|(i, w)| TranscriptWord {
                id: format!("w-{i}"),
                text: w.into(),
                kind: WordKind::Word,
                source_start_us: i as u64 * 1_000,
                source_end_us: i as u64 * 1_000 + 900,
                confidence: None,
                speaker: None,
            })
            .collect()
    }

    fn text(words: &[TranscriptWord]) -> String {
        words
            .iter()
            .map(|w| w.text.as_str())
            .collect::<Vec<_>>()
            .join(" ")
    }

    fn terms(list: &[&str]) -> Vec<String> {
        list.iter().map(|t| t.to_string()).collect()
    }

    #[test]
    fn spelling_and_spacing_take_the_term_for_every_transcriber() {
        let mut w = words("open claude code, then ask chat gpt about github.");
        let changes = apply(&mut w, &terms(&["Claude Code", "ChatGPT", "GitHub"]), false);
        assert_eq!(text(&w), "open Claude Code, then ask ChatGPT about GitHub.");
        assert_eq!(changes.len(), 3, "{changes:?}");
        // "chat gpt" merged into one word spanning both, with the first one's id; the words
        // after it keep theirs.
        let chat = w.iter().find(|w| w.text == "ChatGPT").unwrap();
        assert_eq!((chat.source_start_us, chat.source_end_us), (5_000, 6_900));
        assert_eq!(chat.id, "w-5");
        assert_eq!(w.last().unwrap().id, "w-8");
    }

    /// 31 Dec review: the names list's fix on a saved transcript numbered every word again
    /// after a merge, so caption marks and AI suggestions moved onto the next word.
    #[test]
    fn a_merge_in_a_saved_transcript_leaves_other_words_their_marks() {
        let mut t = crate::transcript::Transcript::new(
            "rec.mic".into(),
            crate::transcript::ProviderKind::Imported,
            "words.json".into(),
            None,
            words("so aero edits cuts um the pauses fast"),
        );
        let hide = |m: &mut crate::transcript::CaptionMark| m.hidden = true;
        t.set_caption_mark("w-4", hide).unwrap(); // "um"
        t.set_caption_mark("w-2", hide).unwrap(); // "edits", inside the merge
        t.ai_suggestions = vec![
            crate::transcript::AiSpan {
                kind: crate::transcript::edit::TranscriptSuggestionKind::Filler,
                first_word_id: "w-4".into(),
                last_word_id: "w-4".into(),
                reason: String::new(),
            },
            crate::transcript::AiSpan {
                kind: crate::transcript::edit::TranscriptSuggestionKind::Cut,
                first_word_id: "w-0".into(),
                last_word_id: "w-2".into(),
                reason: String::new(),
            },
        ];
        let changes = apply_exact_saved(&mut t, &terms(&["AeroEdits"]));
        assert_eq!(changes, ["\"aero edits\" -> \"AeroEdits\""]);
        assert_eq!(text(&t.words), "so AeroEdits cuts um the pauses fast");
        let um = t.words.iter().find(|w| w.text == "um").unwrap();
        assert_eq!(um.id, "w-4");
        assert!(t.caption_mark("w-4").hidden);
        // The merged word's own marks went with its second word.
        assert_eq!(t.caption_marks.len(), 1);
        assert_eq!(
            (
                t.ai_suggestions[0].first_word_id.as_str(),
                t.ai_suggestions[0].last_word_id.as_str()
            ),
            ("w-4", "w-4")
        );
        // A suggestion that ended inside the merged word now ends on it.
        assert_eq!(t.ai_suggestions[1].last_word_id, "w-1");
        t.validate().unwrap();
    }

    #[test]
    fn parakeet_runs_that_sound_like_a_term_take_it() {
        let mut w = words("I use cloud code and code x daily");
        apply(&mut w, &terms(&["Claude Code", "Codex"]), true);
        assert_eq!(text(&w), "I use Claude Code and Codex daily");
    }

    #[test]
    fn a_single_sound_alike_takes_the_term_where_the_term_is_said_nearby() {
        let list = terms(&["Codex", "Claude"]);
        // Codex said right a few words before: "codecs" is Codex too, for any transcriber.
        let mut w = words("open Codex and then codecs writes the plan");
        let changes = apply(&mut w, &list, false);
        assert_eq!(text(&w), "open Codex and then Codex writes the plan");
        assert_eq!(changes, ["\"codecs\" -> \"Codex\""]);
        // An everyday word stays, even next to the term.
        let mut w = words("Claude saves it to the cloud.");
        assert!(apply(&mut w, &list, false).is_empty());
        assert_eq!(text(&w), "Claude saves it to the cloud.");
        // Too far from where the term is said: left as heard.
        let far = format!("Codex {} codecs", "word ".repeat(40));
        let mut w = words(&far);
        assert!(apply(&mut w, &list, false).is_empty());
    }

    #[test]
    fn a_single_word_that_only_sounds_alike_is_left() {
        let list = terms(&["Claude", "Codex"]);
        let mut w = words("the cloud stores codecs");
        assert!(apply(&mut w, &list, true).is_empty());
        assert_eq!(text(&w), "the cloud stores codecs");
        // Without sound-alikes, "cloud code" stays too.
        let mut w = words("cloud code");
        assert!(apply(&mut w, &terms(&["Claude Code"]), false).is_empty());
        // Words already right are not reported.
        let mut w = words("Claude Code");
        assert!(apply(&mut w, &terms(&["Claude Code"]), true).is_empty());
    }

    #[test]
    fn accents_and_the_final_sigma_spell_the_same_name() {
        let list = terms(&["Λος Σάντος", "Lucia"]);
        let mut w = words("πάμε στο λος σαντος με τη lucía.");
        let changes = apply(&mut w, &list, false);
        assert_eq!(text(&w), "πάμε στο Λος Σάντος με τη Lucia.");
        assert_eq!(changes.len(), 2, "{changes:?}");
        assert_eq!(letters("ΛΟΣ"), letters("λος"));
    }

    #[test]
    fn written_text_keeps_its_lines_hashtags_and_capitals() {
        let list = terms(&["Vice City", "ChatGPT", "Jason"]);
        let (out, changes) = respell_text(
            "jason in vice  city!\n\n(ask chat gpt) #vicecity JASON @jason",
            &list,
        );
        assert_eq!(
            out,
            "Jason in Vice  City!\n\n(ask ChatGPT) #vicecity JASON @jason"
        );
        assert_eq!(changes.len(), 3, "{changes:?}");
        let (same, none) = respell_text("Nothing here.  ", &list);
        assert_eq!((same.as_str(), none.len()), ("Nothing here.  ", 0));
        // Nothing that only sounds like a name: "Jasen" stays.
        assert_eq!(respell_text("Jason and Jasen", &list).0, "Jason and Jasen");
    }

    #[test]
    fn skeletons_hear_spellings_alike() {
        assert_eq!(skeleton("cloudcode"), skeleton("claudecode"));
        assert_eq!(skeleton("codex"), skeleton("codecs"));
        assert_ne!(skeleton("codex"), skeleton("code"));
        assert_eq!(distance("kitten", "sitting"), 3);
        assert_eq!(trailing("code,"), ",");
        assert_eq!(trailing("end?!"), "?!");
    }
}
