//! Where the speaker gets loud or excited (CLIP-2), Clipper's idea without a chat: lines of
//! the edit whose speech runs well over the speaker's usual level around them, and lines with
//! reaction phrases. A hint for picking clips; it never makes one.
use crate::transcript::edit::TranscriptViewWord;
use crate::transcript::WordKind;

/// A line this far over the median of the lines around it is loud.
pub const LOUD_DB: f64 = 4.0;
/// The lines a line is compared with: those within this much of it (edited time).
const AROUND_US: u64 = 5 * 60 * 1_000_000;
/// A pause this long, or a sentence end after a few words, starts a new line.
const PAUSE_US: u64 = 700_000;
const MAX_LINE_US: u64 = 12_000_000;
/// Reactions, English then Greek; lower case, Greek with no accents (see [`plain`]).
const PHRASES: &[&str] = &[
    "no way",
    "oh my god",
    "let's go",
    "lets go",
    "wow",
    "what the hell",
    "what the heck",
    "insane",
    "crazy",
    "unbelievable",
    "finally",
    "we did it",
    "i did it",
    "holy",
    "oh no",
    "look at this",
    "check this out",
    "ουαου",
    "πω πω",
    "απιστευτο",
    "δεν το πιστευω",
    "παναγια μου",
    "θεε μου",
    "χριστε μου",
    "ακραιο",
    "τρελο",
    "τι φαση",
    "οχι ρε",
    "ναι ρε",
    "τα καταφερα",
    "τα καταφεραμε",
    "ωχ",
    "αμαν",
    "πεθανα",
    "κοιτα εδω",
    "δειτε εδω",
];

#[derive(Clone, Debug, PartialEq)]
pub struct Moment {
    pub from_word: String,
    pub to_word: String,
    pub edited_us: u64,
    pub edited_end_us: u64,
    pub text: String,
    /// dB over the lines around it; `None` when it wasn't measured.
    pub over_db: Option<f64>,
    /// The reaction phrase it has, if any.
    pub phrase: Option<&'static str>,
    /// Where that phrase starts (edited time): often well after its line does.
    pub phrase_us: Option<u64>,
}

struct Line {
    words: Vec<usize>,
    text: String,
}

fn lines(words: &[TranscriptViewWord]) -> Vec<Line> {
    let mut out: Vec<Line> = Vec::new();
    let mut last: Option<usize> = None;
    for (i, w) in words.iter().enumerate() {
        let (Some(start), Some(_)) = (w.edited_start_us, w.edited_end_us) else {
            continue;
        };
        if w.word.kind != WordKind::Word {
            continue;
        }
        let new = match (out.last(), last) {
            (Some(line), Some(prev)) => {
                let prev_end = words[prev].edited_end_us.unwrap_or(start);
                let line_start = words[line.words[0]].edited_start_us.unwrap_or(start);
                start.saturating_sub(prev_end) >= PAUSE_US
                    || start.saturating_sub(line_start) > MAX_LINE_US
                    || (line.words.len() >= 4 && words[prev].word.text.ends_with(['.', '?', '!']))
            }
            _ => true,
        };
        if new {
            out.push(Line {
                words: Vec::new(),
                text: String::new(),
            });
        }
        let line = out.last_mut().unwrap();
        if !line.text.is_empty() {
            line.text.push(' ');
        }
        line.text.push_str(&w.word.text);
        line.words.push(i);
        last = Some(i);
    }
    out
}

/// A line of speech as the moment passes see it: where it starts and ends (edited time) and its
/// words.
#[derive(Clone, Debug, PartialEq)]
pub struct SpokenLine {
    pub edited_us: u64,
    pub edited_end_us: u64,
    pub text: String,
}

/// The kept words cut into lines the way [`moments`] does, so a moment found on one line by
/// another pass (HYP-1's AI pass) lands on the same span.
pub fn spoken_lines(words: &[TranscriptViewWord]) -> Vec<SpokenLine> {
    lines(words)
        .into_iter()
        .map(|line| {
            let first = &words[line.words[0]];
            let last = &words[*line.words.last().unwrap()];
            let at = first.edited_start_us.unwrap_or(0);
            SpokenLine {
                edited_us: at,
                edited_end_us: last.edited_end_us.unwrap_or(at),
                text: line.text,
            }
        })
        .collect()
}

/// `text` in lower case, words only, one space between them; Greek without accents and with
/// one sigma, so "Ουάου!" and "ουαου" are the same word; "let’s" as "let's".
fn plain(text: &str) -> String {
    let plain: String = text
        .to_lowercase()
        .chars()
        .map(crate::transcript::language::fold_apostrophe)
        .map(|c| match c {
            'ά' => 'α',
            'έ' => 'ε',
            'ή' => 'η',
            'ί' | 'ϊ' | 'ΐ' => 'ι',
            'ό' => 'ο',
            'ύ' | 'ϋ' | 'ΰ' => 'υ',
            'ώ' => 'ω',
            'ς' => 'σ',
            c if c.is_alphanumeric() || c == '\'' => c,
            _ => ' ',
        })
        .collect();
    plain.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The reaction phrase of `line` and the index in `words` it starts at.
fn phrase_at(words: &[TranscriptViewWord], line: &Line) -> Option<(&'static str, usize)> {
    // Picked from the whole line: "oh no way" is "no way", not "oh no".
    let phrase = phrase_in(&line.text)?;
    let mut said = String::new();
    let last = line.words.iter().position(|&i| {
        said.push(' ');
        said.push_str(&words[i].word.text);
        format!(" {} ", plain(&said)).contains(&format!(" {phrase} "))
    })?;
    let from = (last + 1).saturating_sub(phrase.split(' ').count());
    Some((phrase, line.words[from]))
}

/// The reaction phrase in `text`, if any.
pub fn phrase_in(text: &str) -> Option<&'static str> {
    let plain = format!(" {} ", plain(text));
    PHRASES
        .iter()
        .find(|p| plain.contains(&format!(" {p} ")))
        .copied()
        // "What the—" broken off ends the line; "what the button does" is plain talk.
        .or_else(|| plain.ends_with(" what the ").then_some("what the"))
}

/// The moments of `words` (kept words, in play order), loudest first, then the phrases.
/// `level` gives the mean square of the speech over a word's source time, if known.
pub fn moments(
    words: &[TranscriptViewWord],
    level: impl Fn(u64, u64) -> Option<f64>,
    at_most: usize,
) -> Vec<Moment> {
    let lines = lines(words);
    // Each line's level: its words' mean squares, weighted by length, in dB.
    let db: Vec<Option<f64>> = lines
        .iter()
        .map(|line| {
            let (mut energy, mut time) = (0.0, 0.0);
            for &i in &line.words {
                let w = &words[i].word;
                let len = w.source_end_us.saturating_sub(w.source_start_us) as f64;
                if let Some(ms) = level(w.source_start_us, w.source_end_us) {
                    energy += ms * len;
                    time += len;
                }
            }
            (time > 0.0 && energy > 0.0).then(|| 10.0 * (energy / time).log10())
        })
        .collect();
    let start = |line: &Line| words[line.words[0]].edited_start_us.unwrap_or(0);
    let mut out = Vec::new();
    for (k, line) in lines.iter().enumerate() {
        let at = start(line);
        let mut around: Vec<f64> = lines
            .iter()
            .zip(&db)
            .filter(|(l, _)| start(l).abs_diff(at) <= AROUND_US)
            .filter_map(|(_, d)| *d)
            .collect();
        let over = match db[k] {
            Some(d) if around.len() >= 5 => {
                around.sort_by(f64::total_cmp);
                Some(d - around[around.len() / 2])
            }
            _ => None,
        };
        let (phrase, phrase_word) = phrase_at(words, line).unzip();
        if over.is_some_and(|o| o >= LOUD_DB) || phrase.is_some() {
            let last = *line.words.last().unwrap();
            out.push(Moment {
                from_word: words[line.words[0]].word.id.clone(),
                to_word: words[last].word.id.clone(),
                edited_us: at,
                edited_end_us: words[last].edited_end_us.unwrap_or(at),
                text: line.text.clone(),
                over_db: over,
                phrase,
                phrase_us: phrase_word.and_then(|i| words[i].edited_start_us),
            });
        }
    }
    loudest_first(&mut out);
    out.truncate(at_most);
    out
}

/// Loudest first, then the reaction phrases in the order they play.
pub fn loudest_first(moments: &mut [Moment]) {
    moments.sort_by(|a, b| {
        let loud = |m: &Moment| m.over_db.filter(|o| *o >= LOUD_DB).unwrap_or(f64::MIN);
        loud(b)
            .total_cmp(&loud(a))
            .then(a.edited_us.cmp(&b.edited_us))
    });
}

/// A hook opens on this much of the loudest speech.
pub const HOOK_US: u64 = 3_000_000;
/// A line up to this long is the hook whole, so neither it nor the rest of its line plays
/// as half a sentence.
pub const HOOK_LINE_US: u64 = 6_000_000;

/// The loudest stretch of about [`HOOK_US`] in a clip's `pieces` (the kept words of each, in
/// play order; one recording each) that sits inside one line, widened to the whole line when
/// that is at most [`HOOK_LINE_US`]: its piece and its first and last word ids. `level` gives
/// the mean square over a stretch of a piece's source time. `None` when nothing was measured or
/// the hook is already where the clip starts.
pub fn hook(
    pieces: &[Vec<TranscriptViewWord>],
    level: impl Fn(usize, u64, u64) -> Option<f64>,
) -> Option<(usize, String, String)> {
    let mut best: Option<(f64, usize, usize, usize)> = None;
    let mut first_word = None;
    for (piece, words) in pieces.iter().enumerate() {
        for line in lines(words) {
            first_word.get_or_insert((piece, line.words[0]));
            for (a, &start) in line.words.iter().enumerate() {
                let from = words[start].word.source_start_us;
                let (mut energy, mut time, mut end) = (0.0, 0.0, None);
                for &i in &line.words[a..] {
                    let w = &words[i].word;
                    if w.source_end_us.saturating_sub(from) > HOOK_US && end.is_some() {
                        break;
                    }
                    let len = w.source_end_us.saturating_sub(w.source_start_us) as f64;
                    if let Some(ms) = level(piece, w.source_start_us, w.source_end_us) {
                        energy += ms * len;
                        time += len;
                    }
                    end = Some(i);
                }
                let (Some(end), true) = (end, time > 0.0) else {
                    continue;
                };
                let mean = energy / time;
                if best.is_none_or(|(b, ..)| mean > b) {
                    let (first, last) = (line.words[0], *line.words.last().unwrap());
                    let whole = words[last]
                        .word
                        .source_end_us
                        .saturating_sub(words[first].word.source_start_us);
                    best = Some(if whole <= HOOK_LINE_US {
                        (mean, piece, first, last)
                    } else {
                        (mean, piece, start, end)
                    });
                }
            }
        }
    }
    let (_, piece, start, end) = best?;
    (Some((piece, start)) != first_word).then(|| {
        let id = |i: usize| pieces[piece][i].word.id.clone();
        (piece, id(start), id(end))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transcript::TranscriptWord;

    fn word(i: usize, text: &str, at_s: f64) -> TranscriptViewWord {
        let us = (at_s * 1e6) as u64;
        TranscriptViewWord {
            word: TranscriptWord {
                id: format!("w-{i}"),
                text: text.into(),
                kind: WordKind::Word,
                source_start_us: us,
                source_end_us: us + 300_000,
                confidence: None,
                speaker: None,
            },
            edited_start_us: Some(us),
            edited_end_us: Some(us + 300_000),
            caption_hidden: false,
            caption_break: false,
            caption_join: false,
        }
    }

    #[test]
    fn a_loud_line_and_a_reaction_are_found_and_the_rest_left() {
        // Ten lines of four words, one a second apart, each line 5 s apart.
        let mut words = Vec::new();
        for line in 0..10 {
            let text = match line {
                7 => ["oh", "no", "way,", "look."],
                _ => ["this", "is", "a", "line."],
            };
            for (k, t) in text.iter().enumerate() {
                words.push(word(words.len(), t, line as f64 * 5.0 + k as f64 * 0.4));
            }
        }
        // Line 3 is 10 dB louder than the rest.
        let level = |from: u64, _| {
            Some(if (15_000_000..20_000_000).contains(&from) {
                10.0
            } else {
                1.0
            })
        };
        let found = moments(&words, level, 10);
        assert_eq!(found.len(), 2, "{found:?}");
        assert_eq!(found[0].from_word, "w-12");
        assert!((found[0].over_db.unwrap() - 10.0).abs() < 0.01);
        assert_eq!(found[1].phrase, Some("no way"));
        assert_eq!(
            (found[1].from_word.as_str(), found[1].to_word.as_str()),
            ("w-28", "w-31")
        );
    }

    #[test]
    fn greek_reactions_are_found_where_they_are_said() {
        assert_eq!(phrase_in("Ουάου! Έχει όντως εσωτερικό."), Some("ουαου"));
        assert_eq!(phrase_in("ΑΚΡΑΊΟ."), Some("ακραιο"));
        assert_eq!(phrase_in("Πω, πω!"), Some("πω πω"));
        assert_eq!(phrase_in("Ο ήχος δεν είναι πολύ διαφορετικός."), None);
        // Parakeet and imported files write "let’s" with a typographic apostrophe.
        assert_eq!(phrase_in("Let’s go, I finally made it!"), Some("let's go"));
        assert_eq!(phrase_in("We did it, the boss is down!"), Some("we did it"));
        // "What the" is a reaction broken off, not in the middle of a tutorial's sentence.
        assert_eq!(phrase_in("Wait, what the—"), Some("what the"));
        assert_eq!(phrase_in("What the heck is that?"), Some("what the heck"));
        assert_eq!(phrase_in("This is what the button does."), None);
        // Part of a longer word is not the phrase.
        assert_eq!(phrase_in("ωχρός"), None);
        let words: Vec<_> = ["Πόσο", "μέσα", "μπορώ", "να", "μπω;", "Ουάου!"]
            .iter()
            .enumerate()
            .map(|(i, t)| word(i, t, 10.0 + i as f64 * 0.4))
            .collect();
        let found = moments(&words, |_, _| None, 10);
        let last = found.last().unwrap();
        assert_eq!(last.phrase, Some("ουαου"));
        assert_eq!(last.phrase_us, Some(12_000_000));
    }

    #[test]
    fn the_hook_is_the_loudest_three_seconds_and_none_when_it_already_opens_there() {
        // One word every 0.4 s for 20 s, as lines of four.
        let words: Vec<_> = (0..50)
            .map(|i| {
                let t = if i % 4 == 3 { "end." } else { "word" };
                word(i, t, i as f64 * 0.4)
            })
            .collect();
        let loud_from = |start_us: u64| {
            move |_, from: u64, _| {
                Some(if from >= start_us && from < start_us + 1_600_000 {
                    10.0
                } else {
                    1.0
                })
            }
        };
        // Words 24..27 (9.6 s to 11.2 s) are loud.
        assert_eq!(
            hook(std::slice::from_ref(&words), loud_from(9_600_000)),
            Some((0, "w-24".into(), "w-27".into()))
        );
        // Loudest at the start: no hook.
        assert_eq!(hook(std::slice::from_ref(&words), loud_from(0)), None);
        assert_eq!(hook(std::slice::from_ref(&words), |_, _, _| None), None);
        // The same words from six recordings, the fourth's loud: the hook is that piece's.
        let pieces = vec![words.clone(); 6];
        let loud = |piece: usize, _, _| Some(if piece == 3 { 10.0 } else { 1.0 });
        assert_eq!(hook(&pieces, loud).unwrap().0, 3);
    }

    #[test]
    fn a_short_line_is_the_hook_whole_and_a_long_one_gives_three_seconds() {
        // An opening line, then a 4.4 s line with its loud words in the middle.
        let mut words: Vec<_> = (0..4)
            .map(|i| word(i, if i == 3 { "end." } else { "word" }, i as f64 * 0.4))
            .collect();
        words.extend(
            (4..15).map(|i| word(i, if i == 14 { "end." } else { "word" }, i as f64 * 0.4)),
        );
        let loud = |_, from: u64, _| {
            Some(if (3_200_000..4_400_000).contains(&from) {
                10.0
            } else {
                1.0
            })
        };
        assert_eq!(
            hook(std::slice::from_ref(&words), loud),
            Some((0, "w-4".into(), "w-14".into()))
        );
        // One 20 s line: the loudest 3 s only.
        let mut long: Vec<_> = (0..50).map(|i| word(i, "word", i as f64 * 0.4)).collect();
        long[49].word.text = "end.".into();
        let loud = |_, from: u64, _| {
            Some(if (9_600_000..11_200_000).contains(&from) {
                10.0
            } else {
                1.0
            })
        };
        let (_, from, to) = hook(&[long], loud).unwrap();
        let n = |id: &str| id[2..].parse::<usize>().unwrap();
        // About 3 s (eight words) around the loud ones, not the whole line.
        assert!(
            n(&from) <= 24 && n(&to) >= 27 && n(&to) - n(&from) <= 8,
            "{from}..{to}"
        );
    }
}
