//! The user's script (SCR-1): the lines they meant to say, kept as `script.md` in the project.
//! Read against the words the edit keeps, it says which takes of a line to drop, which lines
//! were never said and what was said outside it. Nothing here changes the edit.
use crate::directions::plain;
use std::path::Path;

pub const FILE: &str = "script.md";
pub const MAX_CHARS: usize = 60_000;
/// The share of a line's words, in order, that makes a take of it complete.
const COMPLETE: f64 = 0.75;
/// The words from a line's start that make an unfinished take of it.
const STARTED_WORDS: usize = 3;
/// Lines under this many words count only when said word for word.
const SHORT_LINE: usize = 3;
/// The most other words between two takes of a line ("sorry, once more").
const RETAKE_GAP: usize = 8;
/// A line this short is said again only right beside the line before or after it.
const SHORT_REPEAT: usize = 4;
/// Fewer words than this outside the script are not worth naming.
const OFF_SCRIPT_WORDS: usize = 6;

/// One word the edit keeps, in the order it plays.
#[derive(Clone, Debug, PartialEq)]
pub struct Heard {
    pub id: String,
    pub text: String,
    pub start_us: u64,
    pub end_us: u64,
}

/// Words `from..=to` of what is heard.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Take {
    pub from: usize,
    pub to: usize,
    pub complete: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub text: String,
    /// The take to keep: the last complete one, else the last unfinished one.
    pub keep: Option<Take>,
    /// Its other takes, to cut.
    pub again: Vec<Take>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Report {
    pub lines: Vec<Line>,
    /// Stretches said that belong to no line.
    pub off_script: Vec<Take>,
}

pub fn load(root: &Path) -> Result<Option<String>, String> {
    match std::fs::read_to_string(root.join(FILE)) {
        Ok(text) => Ok(Some(text).filter(|t| !t.trim().is_empty())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("Could not read the script: {e}")),
    }
}

pub fn save(root: &Path, text: &str) -> Result<(), String> {
    if text.chars().count() > MAX_CHARS {
        return Err(format!("A script is at most {MAX_CHARS} characters"));
    }
    crate::files::write_atomic(&root.join(FILE), text.as_bytes())
}

/// The spoken sentences of a script: headings and [notes in brackets] are not said.
pub fn sentences(script: &str) -> Vec<String> {
    let mut out = Vec::new();
    for row in script.lines().map(str::trim) {
        if row.starts_with('#') {
            continue;
        }
        let mut depth = 0usize;
        let mut said = String::new();
        for c in row.chars() {
            match c {
                '[' => depth += 1,
                ']' => depth = depth.saturating_sub(1),
                _ if depth == 0 => said.push(c),
                _ => {}
            }
        }
        let mut sentence = String::new();
        let mut chars = said.chars().peekable();
        while let Some(c) = chars.next() {
            sentence.push(c);
            // "2.5" and "v1.2" are not two sentences.
            if matches!(c, '.' | '!' | '?' | ';' | '…')
                && chars.peek().is_none_or(|n| n.is_whitespace())
            {
                out.push(std::mem::take(&mut sentence));
            }
        }
        out.push(sentence);
    }
    out.into_iter()
        .map(|s| {
            s.trim()
                .trim_start_matches(['-', '*', '+', '>'])
                .trim()
                .to_string()
        })
        .filter(|s| !tokens(s).is_empty())
        .collect()
}

fn tokens(text: &str) -> Vec<String> {
    text.split_whitespace()
        .map(plain)
        .filter(|t| !t.is_empty())
        .collect()
}

/// Names the script writes with a capital, for the transcriber to spell the same way: runs of
/// up to three capitalised words. A sentence's first word counts only when it is written so
/// elsewhere too, or has a capital further in ("HyperFrames"). Words all in capitals are left
/// out: they are as often stressed words, which captions must not shout.
pub fn names(script: &str) -> Vec<String> {
    const MOST: usize = 60;
    let clean = |w: &str| {
        w.trim_matches(|c: char| !c.is_alphanumeric())
            .trim_end_matches("'s")
            .trim_end_matches("’s")
            .to_string()
    };
    let capital = |w: &str| w.chars().next().is_some_and(char::is_uppercase);
    let inner = |w: &str| w.chars().skip(1).any(char::is_uppercase);
    let shouted = |w: &str| {
        w.chars()
            .filter(|c| c.is_alphabetic())
            .all(char::is_uppercase)
    };
    let sentences = sentences(script);
    let rows: Vec<Vec<&str>> = sentences
        .iter()
        .map(|s| s.split_whitespace().collect())
        .collect();
    let later: std::collections::HashSet<String> = rows
        .iter()
        .flat_map(|r| r.iter().skip(1))
        .map(|w| clean(w))
        .collect();
    let mut out: Vec<String> = Vec::new();
    for row in &rows {
        let mut run: Vec<String> = Vec::new();
        for (i, raw) in row.iter().enumerate() {
            let word = clean(raw);
            let named = (capital(&word) || inner(&word))
                && !shouted(&word)
                && !word.contains(['\'', '’'])
                && !later.contains(&word.to_lowercase())
                && (i > 0 || inner(&word) || later.contains(&word));
            if named {
                run.push(word);
            }
            // A comma or full stop after a word ends its name.
            let ends = !raw.ends_with(|c: char| c.is_alphanumeric());
            if !named || ends || run.len() == 3 || i + 1 == row.len() {
                let name = std::mem::take(&mut run).join(" ");
                let fits = (3..=50).contains(&name.chars().count());
                if fits && out.len() < MOST && !out.contains(&name) {
                    out.push(name);
                }
            }
        }
    }
    out
}

/// How many of `line`'s words come in order in `said`, and the last word of `said` used.
fn in_order(line: &[String], said: &[String]) -> (usize, usize) {
    // best[j]: the longest match ending at or before said[j], for the line so far.
    let mut best = vec![0usize; said.len() + 1];
    for word in line {
        let mut before = 0;
        for j in 0..said.len() {
            let above = best[j + 1];
            best[j + 1] = if *word == said[j] {
                before + 1
            } else {
                above.max(best[j])
            };
            before = above;
        }
    }
    let most = best[said.len()];
    let last = best.iter().position(|&n| n == most).unwrap_or(0);
    (most, last.saturating_sub(1))
}

/// Whether the words (as `plain` writes them, so "don't" is "dont") say "not": such a line is
/// another line than the same without it.
fn negated(words: &[String]) -> bool {
    const NOT: [&str; 22] = [
        "δεν", "δε", "μη", "μην", "not", "never", "cannot", "dont", "doesnt", "didnt", "isnt",
        "arent", "wasnt", "werent", "cant", "couldnt", "wont", "wouldnt", "shouldnt", "havent",
        "hasnt", "hadnt",
    ];
    words.iter().any(|w| NOT.contains(&w.as_str()))
}

/// A complete take a line may have, with how well it matches (its words said, less a little
/// for every word that is not the line's).
#[derive(Clone, Copy)]
struct Match {
    take: Take,
    score: f64,
}

/// Every place `line` is said in full, best first.
fn complete_takes(line: &[String], said: &[String]) -> Vec<Match> {
    let mut found = Vec::new();
    let needed = if line.len() < SHORT_LINE {
        1.0
    } else {
        COMPLETE
    };
    let not = negated(line);
    for from in 0..said.len() {
        if !line.iter().take(2).any(|w| *w == said[from]) {
            continue;
        }
        let until = (from + line.len() + line.len() / 2 + 2).min(said.len());
        let (words, last) = in_order(line, &said[from..until]);
        if (words as f64) < needed * line.len() as f64 || negated(&said[from..=from + last]) != not
        {
            continue;
        }
        found.push(Match {
            take: Take {
                from,
                to: from + last,
                complete: true,
            },
            // Of equal matches the tightest wins: a take is not its false start and it.
            score: words as f64 - (last + 1 - words.min(last + 1)) as f64 * 0.01,
        });
    }
    found.sort_by(|a, b| {
        b.score
            .total_cmp(&a.score)
            .then(a.take.from.cmp(&b.take.from))
    });
    found
}

/// One take a line at most, in the script's order, matching the most words in all; of equal
/// ones, the take right after the line before it.
fn follow_order(matches: &[Vec<Match>], words: usize) -> Vec<Option<Take>> {
    /// A chain of takes: its score, and its last link.
    type Chain = (f64, Option<usize>);
    let better = |a: Chain, b: Chain| if b.0 > a.0 { b } else { a };
    // Links: the line, its take, and the link before it.
    let mut links: Vec<(usize, Take, Option<usize>)> = Vec::new();
    // The best chain ending right at a word, and (a Fenwick tree) at or before it.
    let mut at: Vec<Chain> = vec![(0.0, None); words + 1];
    let mut tree: Vec<Chain> = vec![(0.0, None); words + 2];
    for (line, takes) in matches.iter().enumerate() {
        let mut added = Vec::with_capacity(takes.len());
        for m in takes {
            let from = m.take.from;
            let mut before: Chain = (0.0, None);
            let mut i = from + 1;
            while i > 0 {
                before = better(before, tree[i]);
                i &= i - 1;
            }
            for near in &at[from.saturating_sub(RETAKE_GAP)..=from] {
                if near.1.is_some() {
                    before = better(before, (near.0 + 0.1, near.1));
                }
            }
            links.push((line, m.take, before.1));
            added.push((m.take.to + 1, (before.0 + m.score, Some(links.len() - 1))));
        }
        // Only after the whole line: its takes never follow each other.
        for (end, chain) in added {
            at[end] = better(at[end], chain);
            let mut i = end + 1;
            while i < tree.len() {
                tree[i] = better(tree[i], chain);
                i += i & i.wrapping_neg();
            }
        }
    }
    let mut kept = vec![None; matches.len()];
    let best = at.iter().copied().fold((0.0, None), better);
    let mut link = best.1;
    while let Some(i) = link {
        let (line, take, before) = links[i];
        kept[line] = Some(take);
        link = before;
    }
    kept
}

/// The line's first words, then something else, in `from..to` where nothing is taken yet.
fn started_takes(
    line: &[String],
    said: &[String],
    taken: &[bool],
    from: usize,
    to: usize,
) -> Vec<Take> {
    let mut found = Vec::new();
    if line.len() <= STARTED_WORDS {
        return found;
    }
    let mut at = from;
    while at + STARTED_WORDS <= to {
        let same = line
            .iter()
            .zip(&said[at..to])
            .zip(&taken[at..to])
            .take_while(|((a, b), taken)| a == b && !**taken)
            .count();
        if same >= STARTED_WORDS {
            found.push(Take {
                from: at,
                to: at + same - 1,
                complete: false,
            });
        }
        at += if same >= STARTED_WORDS { same } else { 1 };
    }
    found
}

/// `script` against the words `heard`, in the script's order: the takes of a line sit next to
/// each other, before the next line is said. The same words elsewhere are not a take of it.
pub fn compare(script: &str, heard: &[Heard]) -> Report {
    let said: Vec<String> = heard.iter().map(|w| plain(&w.text)).collect();
    let lines: Vec<(String, Vec<String>)> = sentences(script)
        .into_iter()
        .map(|s| {
            let words = tokens(&s);
            (s, words)
        })
        .filter(|(_, words)| !words.is_empty())
        .collect();
    let matches: Vec<Vec<Match>> = lines
        .iter()
        .map(|(_, line)| complete_takes(line, &said))
        .collect();
    let mut kept = follow_order(&matches, said.len());
    let mut taken = vec![false; said.len()];
    for take in kept.iter().flatten() {
        taken[take.from..=take.to].fill(true);
    }
    // The room of each line: from the line kept before it to the one kept after it.
    let mut rooms = vec![(0, said.len()); lines.len()];
    let mut edge = 0;
    for (l, take) in kept.iter().enumerate() {
        rooms[l].0 = edge;
        edge = take.map_or(edge, |t| t.to + 1);
    }
    edge = said.len();
    for (l, take) in kept.iter().enumerate().rev() {
        rooms[l].1 = edge;
        edge = take.map_or(edge, |t| t.from);
    }
    // A line said out of its order was said all the same (a short one could be any other).
    for l in 0..lines.len() {
        if kept[l].is_none() && lines[l].1.len() > SHORT_REPEAT {
            let free = |t: &Take| taken[t.from..=t.to].iter().all(|t| !t);
            if let Some(m) = matches[l].iter().find(|m| free(&m.take)) {
                taken[m.take.from..=m.take.to].fill(true);
                kept[l] = Some(m.take);
            }
        }
    }

    let mut report = Report::default();
    for (l, (text, line)) in lines.iter().enumerate() {
        let (from, to) = rooms[l];
        // Everything in its room that is a take of it, complete or not.
        let mut mine = taken.clone();
        let mut all: Vec<Take> = kept[l].into_iter().collect();
        for m in &matches[l] {
            let t = m.take;
            if t.from >= from && t.to < to && mine[t.from..=t.to].iter().all(|t| !t) {
                mine[t.from..=t.to].fill(true);
                all.push(t);
            }
        }
        all.extend(started_takes(line, &said, &mine, from, to));
        all.sort_by_key(|t| t.from);
        // Next to the one kept (with none, next to the last start), a few words apart at most.
        let anchor = match kept[l] {
            Some(take) => all.iter().position(|t| *t == take),
            None => all.len().checked_sub(1),
        };
        let Some(anchor) = anchor else {
            report.lines.push(Line {
                text: text.clone(),
                keep: None,
                again: Vec::new(),
            });
            continue;
        };
        // A longer line said again between the lines kept either side of it is a retake
        // however much was said between the two (an aside of nine words left the first take
        // "outside the script", where it stays).
        let inside = |t: &Take| t.from >= from && t.to < to;
        let near = |a: &Take, b: &Take| {
            b.from - a.to - 1 <= RETAKE_GAP || (line.len() > SHORT_REPEAT && inside(a) && inside(b))
        };
        let mut first = anchor;
        while first > 0 && near(&all[first - 1], &all[first]) {
            first -= 1;
        }
        let mut last = anchor;
        while last + 1 < all.len() && near(&all[last], &all[last + 1]) {
            last += 1;
        }
        let mut group = all[first..=last].to_vec();
        // A few words are said again for many reasons: a take only beside a line next to it.
        if line.len() <= SHORT_REPEAT && lines.len() > 1 {
            let before = l > 0
                && kept[l - 1].is_some_and(|t| {
                    t.to < group[0].from && group[0].from - t.to - 1 <= RETAKE_GAP
                });
            let end = group[group.len() - 1].to;
            let after = kept
                .get(l + 1)
                .copied()
                .flatten()
                .is_some_and(|t| t.from > end && t.from - end - 1 <= RETAKE_GAP);
            if !before && !after {
                group = vec![all[anchor]];
            }
        }
        for t in &group {
            taken[t.from..=t.to].fill(true);
        }
        let keep = group
            .iter()
            .rev()
            .find(|t| t.complete)
            .or(group.last())
            .copied();
        report.lines.push(Line {
            text: text.clone(),
            keep,
            again: group.into_iter().filter(|t| Some(*t) != keep).collect(),
        });
    }
    let mut from = 0;
    while from < taken.len() {
        let run = taken[from..].iter().take_while(|t| !**t).count();
        if run >= OFF_SCRIPT_WORDS {
            report.off_script.push(Take {
                from,
                to: from + run - 1,
                complete: false,
            });
        }
        from += run.max(1);
    }
    report
}

#[cfg(test)]
mod tests {
    use super::*;

    fn heard(text: &str) -> Vec<Heard> {
        text.split_whitespace()
            .enumerate()
            .map(|(i, w)| Heard {
                id: format!("w-{i}"),
                text: w.into(),
                start_us: i as u64 * 500_000,
                end_us: i as u64 * 500_000 + 400_000,
            })
            .collect()
    }

    fn words(said: &[Heard], take: Take) -> String {
        said[take.from..=take.to]
            .iter()
            .map(|w| w.text.as_str())
            .collect::<Vec<_>>()
            .join(" ")
    }

    const SCRIPT: &str = "# Intro\nToday we build an agent that books meetings. [show the app]\n\
        First you open the settings page. Then paste your key there.";

    #[test]
    fn three_takes_keep_the_last_and_a_line_never_said_is_missing() {
        let said = heard(
            "Today we build an agent that books meetings. First you open the sorry \
             First you open the settings paint page. First, you open the settings page.",
        );
        let report = compare(SCRIPT, &said);
        assert_eq!(report.lines.len(), 3);
        assert!(report.lines[0].again.is_empty() && report.lines[0].keep.is_some());
        let settings = &report.lines[1];
        assert_eq!(
            words(&said, settings.keep.unwrap()),
            "First, you open the settings page."
        );
        let again: Vec<String> = settings.again.iter().map(|&t| words(&said, t)).collect();
        assert_eq!(
            again,
            vec![
                "First you open the",
                "First you open the settings paint page."
            ]
        );
        assert!(!settings.again[0].complete && settings.again[1].complete);
        assert_eq!(report.lines[2].text, "Then paste your key there.");
        assert!(report.lines[2].keep.is_none());
    }

    /// 2 Jan dogfood: a long aside between two takes of a line left the first take "outside
    /// the script", which the agent keeps, so the line played twice.
    #[test]
    fn a_retake_after_a_long_aside_is_still_cut() {
        let said = heard(
            "Today we build an agent that books meetings. First you open the settings page. \
             Sorry, my cat just jumped on the desk again, one second. \
             First you open the settings page. Then paste your key there.",
        );
        let report = compare(SCRIPT, &said);
        let settings = &report.lines[1];
        assert_eq!(settings.again.len(), 1);
        assert_eq!(
            words(&said, settings.again[0]),
            "First you open the settings page."
        );
        assert!(settings.keep.unwrap().from > settings.again[0].to);
        assert_eq!(report.off_script.len(), 1);
        assert_eq!(
            words(&said, report.off_script[0]),
            "Sorry, my cat just jumped on the desk again, one second."
        );
    }

    #[test]
    fn a_line_said_a_little_differently_counts_and_asides_are_named() {
        let said = heard(
            "Today we will build an agent that books your meetings. By the way this took me two \
             whole weeks. First you open the settings page. Then paste your key there.",
        );
        let report = compare(SCRIPT, &said);
        assert!(report
            .lines
            .iter()
            .all(|l| l.keep.is_some_and(|t| t.complete) && l.again.is_empty()));
        assert_eq!(report.off_script.len(), 1);
        assert_eq!(
            words(&said, report.off_script[0]),
            "By the way this took me two whole weeks."
        );
    }

    #[test]
    fn a_line_written_twice_is_meant_twice() {
        let script = "Press the big red button. Wait a second for it. Press the big red button.";
        let said =
            heard("Press the big red button. Wait a second for it. Press the big red button.");
        let report = compare(script, &said);
        assert_eq!(report.lines.len(), 3);
        assert!(report
            .lines
            .iter()
            .all(|l| l.keep.is_some() && l.again.is_empty()));
        // Said three times, one goes.
        let said = heard(
            "Press the big red button. Press the big red button. Wait a second for it. \
             Press the big red button.",
        );
        assert_eq!(compare(script, &said).lines[0].again.len(), 1);
    }

    #[test]
    fn an_edit_read_against_its_own_words_offers_nothing() {
        // Four verdicts, two of them the same, and a hook that comes back.
        let script = "Σήμερα σπάμε μύθους στο GTA. Ο μύθος ισχύει. Πάμε στον επόμενο μύθο. \
             Ο μύθος δεν ισχύει. Πάμε στον επόμενο μύθο. Λένε ότι το αμάξι πετάει πάνω από τη \
             γέφυρα. Ο μύθος δεν ισχύει. Όχι. Ο μύθος ισχύει. Σήμερα σπάμε μύθους στο GTA.";
        let report = compare(script, &heard(script));
        assert_eq!(report.lines.len(), 10);
        for line in &report.lines {
            assert!(
                line.keep.is_some_and(|t| t.complete),
                "{} is missing",
                line.text
            );
            assert!(line.again.is_empty(), "{} is offered as a cut", line.text);
        }
        assert!(report.off_script.is_empty());
    }

    #[test]
    fn a_short_line_is_not_its_opposite_nor_every_place_it_is_said() {
        let script = "Σήμερα σπάμε μύθους στο GTA. Ο μύθος δεν ισχύει. Γράψτε μου στα σχόλια.";
        let filler = "και μετά πήγαμε με το αμάξι πάνω από τη μεγάλη γέφυρα στην πόλη.";
        let said = heard(&format!(
            "Σήμερα σπάμε μύθους στο GTA. {filler} Ο μύθος ισχύει. {filler} Ο μύθος δεν ισχύει. \
             {filler} Ο μύθος δεν ισχύει. {filler} Γράψτε μου στα σχόλια."
        ));
        let report = compare(script, &said);
        assert!(report.lines.iter().all(|l| l.again.is_empty()));
        let verdict = words(&said, report.lines[1].keep.unwrap());
        assert_eq!(verdict, "Ο μύθος δεν ισχύει.");
        let only = heard("Σήμερα σπάμε μύθους στο GTA. Ο μύθος ισχύει. Γράψτε μου στα σχόλια.");
        assert!(compare(script, &only).lines[1].keep.is_none());
        let english = compare(
            "It does work here now.",
            &heard("It doesn't work here now."),
        );
        assert!(english.lines[0].keep.is_none());
    }

    #[test]
    fn a_greek_line_said_twice_in_a_row_and_one_left_out_are_found() {
        let script = "Σήμερα σπάμε πέντε μύθους. Ο μύθος ισχύει. Πάμε στο επόμενο σπίτι τώρα.";
        let said = heard(
            "Σήμερα σπάμε πέντε, σόρι, Σήμερα σπάμε πέντε μύθους. Ο μύθος ισχύει. Ο μύθος ισχύει.",
        );
        let report = compare(script, &said);
        assert_eq!(report.lines[0].again.len(), 1);
        assert_eq!(report.lines[1].again.len(), 1);
        assert_eq!(report.lines[1].keep.unwrap().to, said.len() - 1);
        assert!(report.lines[2].keep.is_none());
    }

    #[test]
    fn names_are_spelled_as_the_script_writes_them() {
        let script = "Today we open Claude Code, then HyperFrames. Then NEVER press Escape's key. \
             Claude Code is quick. Settings are here, and the settings stay. I'm done with GPT-4.\n\
             Σήμερα πάμε στο Λος Σάντος.";
        assert_eq!(
            names(script),
            vec!["Claude Code", "HyperFrames", "Escape", "Λος Σάντος"]
        );
        assert!(names("").is_empty());
    }

    #[test]
    fn greek_lines_match_without_accents_and_notes_are_not_lines() {
        let script = "## Αρχή\n- Σήμερα σπάμε πέντε μύθους. [ζουμ]\n[μουσική]\nΈκδοση 2.5 τώρα";
        assert_eq!(
            sentences(script),
            vec!["Σήμερα σπάμε πέντε μύθους.", "Έκδοση 2.5 τώρα"]
        );
        let report = compare(script, &heard("σημερα σπαμε πεντε μυθους έκδοση 2.5 τώρα"));
        assert!(report.lines.iter().all(|l| l.keep.is_some()));
    }
}
