//! Neighbouring sentences that may say the same thing in other words (TAKE-1): "let's hear the
//! sound" and a second later "let's hear how the car sounds outside". The retake flags
//! (`ai/candidates.rs`) look for the same words said again, so a reworded take passes them.
//!
//! This compares the words that carry the meaning, on the edited timeline and across
//! recordings, by how they begin (Greek and English endings change). It only offers pairs, each
//! with both texts: whether two sentences mean the same, and which goes, is for the reader to
//! decide, so nothing here cuts.
use crate::script::Heard;
use crate::transcript::edit::normalize;

/// The second sentence starts this soon after the first ends.
const NEAR_US: u64 = 4_000_000;
/// How many sentences on one is compared with: the next, and the one after it.
const AHEAD: usize = 2;
/// Fewer words than this ("Let's see.") say nothing to compare.
const MIN_WORDS: usize = 3;
/// The share of the shorter sentence's meaning words the other has too.
const SHARED: f64 = 0.5;
/// Letters two words begin with alike to be one word with other endings, and the share of the
/// longer word that is.
const STEM_CHARS: usize = 4;
const STEM_SHARE: f64 = 0.4;

/// Words that carry no meaning of their own here, as [`normalize`] writes them (Greek without
/// accents).
const PLAIN: &str = "και να το τα τον την τη οι ο η του της των τους τις στο στα στον στην στη \
    στους στις σε με για απο αν οτι πως που θα δε δεν μη μην μας μου σου μια ενα ενας εναν μιας \
    ενος αυτο αυτος αυτη αυτον αυτα αυτην αυτους εδω εκει περα τωρα πιο πολυ ειναι ειμαστε ειμαι \
    ησουν ηταν ητανε εχει εχουμε εχω εχεις εχουν παμε παω δουμε ακομη ακομα επισης υπαρχει λοιπον \
    ωραια οποτε αλλα ουτε ναι οχι καθε τι ποσο λιγο κατι καποιο καποια καποιος αλλο αλλη αλλος \
    αλλοι αλλες οντως παιδια κατσε οπα περιμενε μπορω μπορεις μπορουμε μπορει κανω κανει κανουμε \
    κανεις λεει λες λενε λεμε νομιζω ισως γιατι οταν τοτε ειτε ενω αρα επειδη δηλαδη επομενος \
    επομενη επομενο πρωτος δευτερος \
    the a an to of on in at for with by from into and or but so if when then this that these \
    those it its is are was were be been i you we he she they me us my your our their do does did \
    can could will would let's lets go going now here there what how not no yes just very one \
    another next also have has had get got see say says";

/// A verdict ("the myth is false", "ο μύθος δεν ισχύει") is said, and said again in a recap, on
/// purpose: a sentence with one is never offered.
const VERDICT: &str = "ισχυει ισχυουν αληθεια ψεμα true false confirmed busted";

/// A sentence as words `from..=to` of what is heard.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sentence {
    pub from: usize,
    pub to: usize,
}

struct Read {
    at: Sentence,
    words: usize,
    /// The words that carry its meaning, each once.
    meaning: Vec<String>,
    verdict: bool,
}

fn among(list: &str, word: &str) -> bool {
    list.split_whitespace().any(|w| w == word)
}

fn same(a: &str, b: &str) -> bool {
    if a == b {
        return true;
    }
    let alike = a.chars().zip(b.chars()).take_while(|(a, b)| a == b).count();
    let longer = a.chars().count().max(b.chars().count());
    alike >= STEM_CHARS && alike as f64 >= STEM_SHARE * longer as f64
}

fn read(heard: &[Heard], at: Sentence) -> Read {
    let words: Vec<String> = heard[at.from..=at.to]
        .iter()
        .map(|w| normalize(&w.text))
        .filter(|w| !w.is_empty())
        .collect();
    let mut meaning: Vec<String> = Vec::new();
    for word in &words {
        if word.chars().count() > 2 && !among(PLAIN, word) && !meaning.iter().any(|m| same(m, word))
        {
            meaning.push(word.clone());
        }
    }
    Read {
        at,
        words: words.len(),
        meaning,
        verdict: words.iter().any(|w| among(VERDICT, w)),
    }
}

/// `heard` in sentences, by the punctuation that ends them.
fn sentences(heard: &[Heard]) -> Vec<Sentence> {
    let mut out = Vec::new();
    let mut from = 0;
    for (to, word) in heard.iter().enumerate() {
        // Greek asks with ";".
        let ends = word
            .text
            .trim_end()
            .ends_with(['.', '?', '!', ';', '\u{2026}', '\u{037e}']);
        if ends || to + 1 == heard.len() {
            out.push(Sentence { from, to });
            from = to + 1;
        }
    }
    out
}

/// The pairs of neighbouring sentences of `heard` (in the order they play) that may say the
/// same thing.
pub fn find(heard: &[Heard]) -> Vec<(Sentence, Sentence)> {
    let read: Vec<Read> = sentences(heard)
        .into_iter()
        .map(|at| read(heard, at))
        .collect();
    let comparable = |s: &Read| s.words >= MIN_WORDS && !s.meaning.is_empty() && !s.verdict;
    let mut out = Vec::new();
    for (i, first) in read.iter().enumerate() {
        if !comparable(first) {
            continue;
        }
        let again = read[i + 1..]
            .iter()
            .take(AHEAD)
            .enumerate()
            .find(|(between, second)| {
                let gap = heard[second.at.from]
                    .start_us
                    .saturating_sub(heard[first.at.to].end_us);
                let shared = first
                    .meaning
                    .iter()
                    .filter(|w| second.meaning.iter().any(|v| same(w, v)))
                    .count();
                let fewest = first.meaning.len().min(second.meaning.len());
                comparable(second)
                    && gap <= NEAR_US
                    && shared as f64 >= SHARED * fewest as f64
                    // One shared word is enough only right after.
                    && (shared >= 2 || (shared == 1 && *between == 0))
            });
        if let Some((_, second)) = again {
            out.push((first.at, second.at));
        }
    }
    out
}

/// What a sentence says, at most 100 characters of it.
pub fn text(heard: &[Heard], at: Sentence) -> String {
    let said = heard[at.from..=at.to]
        .iter()
        .map(|w| w.text.as_str())
        .collect::<Vec<_>>()
        .join(" ");
    match said.char_indices().nth(100) {
        Some((cut, _)) => format!("{}…", said[..cut].trim_end()),
        None => said,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Sentences at their second, their words 200 ms apart.
    fn heard(lines: &[(f64, &str)]) -> Vec<Heard> {
        lines
            .iter()
            .flat_map(|(at, line)| {
                let at = (at * 1e6) as u64;
                line.split_whitespace().enumerate().map(move |(i, word)| {
                    let start_us = at + i as u64 * 200_000;
                    Heard {
                        id: format!("{at}-{i}"),
                        text: word.into(),
                        start_us,
                        end_us: start_us + 180_000,
                    }
                })
            })
            .collect()
    }

    fn starts(heard: &[Heard]) -> Vec<(u64, u64)> {
        find(heard)
            .iter()
            .map(|(a, b)| {
                let tenth = |s: &Sentence| heard[s.from].start_us / 100_000;
                (tenth(a), tenth(b))
            })
            .collect()
    }

    /// The four pairs George's first GTA 6 edit kept, as they were said (23 Dec).
    #[test]
    fn reworded_takes_are_paired() {
        for (first, second) in [
            (
                (21.2, "πάμε να ακούσουμε τον ήχο."),
                (
                    22.5,
                    "Πάμε να ακούσουμε πώς ακούγεται το όχημα έξω από ένα γκαράζ.",
                ),
            ),
            (
                (
                    210.1,
                    "ένα σκουρόχρωμο κτίριο που βρίσκω είναι αυτό εδώ πέρα απέναντι.",
                ),
                (213.3, "Είναι ένα σκουρόχρωμο κτίριο."),
            ),
            (
                (285.1, "υπάρχει επίσης ένας ακόμη μύθος."),
                (
                    286.7,
                    "ο επόμενος μύθος λέει ότι αν πέσεις από ένα πάρα πολύ ψηλό κτίριο",
                ),
            ),
            (
                (10.0, "Now we'll open the export settings."),
                (12.5, "In the exporting settings you choose a size."),
            ),
        ] {
            assert_eq!(find(&heard(&[first, second])).len(), 1, "{}", first.1);
        }
        // With a sentence between them.
        let market = heard(&[
            (59.3, "για να δοκιμάσουμε στο σούπερ μάρκετ."),
            (61.3, "Ίσως εδώ έχουμε μία καλύτερη ευκαιρία."),
            (63.2, "είμαστε στο σούπερ μάρκετ."),
        ]);
        assert_eq!(starts(&market), vec![(593, 632)]);
    }

    /// Verdicts, and a verdict with its recap, are said again on purpose.
    #[test]
    fn verdicts_and_other_sentences_stay() {
        let verdicts = heard(&[
            (7.1, "Δε μου έδωσε κανένα απολύτως φράγκο."),
            (9.5, "Ο μύθος δεν ισχύει."),
            (
                10.7,
                "Και αυτός ήτανε μόνο ένας από τους είκοσι μύθους που θα σπάσουμε.",
            ),
            (151.3, "Αλλά ναι παιδιά, ούτε αυτός ο μύθος ισχύει."),
            (
                156.7,
                "Παιδιά δεν βλέπω να βουλιάζει, οπότε αυτός ο μύθος δεν ισχύει.",
            ),
            (312.1, "Οπότε ο μύθος ισχύει."),
            (314.0, "Δεν είμαι σίγουρος, αλλά θα πω ότι ο μύθος ισχύει."),
            (330.0, "So this myth is busted."),
            (332.0, "That myth is busted too."),
        ]);
        assert!(find(&verdicts).is_empty());
        // The same subject far apart, and neighbours about different things.
        let apart = heard(&[
            (1.0, "Open the export settings first."),
            (30.0, "The export settings are here again."),
            (33.0, "Pick a bigger canvas for shorts."),
        ]);
        assert!(find(&apart).is_empty());
        assert!(find(&[]).is_empty());
    }
}
