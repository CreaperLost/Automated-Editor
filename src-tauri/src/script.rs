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

/// `script` against the words `heard`.
pub fn compare(script: &str, heard: &[Heard]) -> Report {
    let said: Vec<String> = heard.iter().map(|w| plain(&w.text)).collect();
    let lines: Vec<(String, Vec<String>)> = sentences(script)
        .into_iter()
        .map(|s| {
            let words = tokens(&s);
            (s, words)
        })
        .collect();
    let mut taken = vec![false; said.len()];
    let mut takes: Vec<Vec<Take>> = vec![Vec::new(); lines.len()];

    // Complete takes, the closest matches first, each word in one take only.
    let mut found: Vec<(f64, usize, Take)> = Vec::new();
    for (l, (_, line)) in lines.iter().enumerate() {
        // The same line again in the script is found once, for its first copy.
        if lines[..l].iter().any(|(_, other)| other == line) {
            continue;
        }
        for from in 0..said.len() {
            if !line.iter().take(2).any(|w| *w == said[from]) {
                continue;
            }
            let until = (from + line.len() + line.len() / 2 + 2).min(said.len());
            let (words, last) = in_order(line, &said[from..until]);
            let share = words as f64 / line.len() as f64;
            let needed = if line.len() < SHORT_LINE {
                1.0
            } else {
                COMPLETE
            };
            if share >= needed {
                // Of equal matches the tightest wins: a take is not its false start and it.
                let score = share - (last + 1) as f64 / (line.len() as f64 * 1000.0);
                let take = Take {
                    from,
                    to: from + last,
                    complete: true,
                };
                found.push((score, l, take));
            }
        }
    }
    found.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.2.from.cmp(&b.2.from)));
    for (_, l, take) in found {
        if taken[take.from..=take.to].iter().all(|t| !t) {
            taken[take.from..=take.to].fill(true);
            takes[l].push(take);
        }
    }

    // Unfinished ones in what is left: the line's first words, then something else.
    for (l, (_, line)) in lines.iter().enumerate() {
        if line.len() < STARTED_WORDS + 1 {
            continue;
        }
        let mut from = 0;
        while from + STARTED_WORDS <= said.len() {
            let same = line
                .iter()
                .zip(&said[from..])
                .zip(&taken[from..])
                .take_while(|((a, b), taken)| a == b && !**taken)
                .count();
            if same >= STARTED_WORDS {
                taken[from..from + same].fill(true);
                takes[l].push(Take {
                    from,
                    to: from + same - 1,
                    complete: false,
                });
                from += same;
            } else {
                from += 1;
            }
        }
    }

    let mut report = Report::default();
    for (l, (text, line)) in lines.iter().enumerate() {
        let first = lines.iter().position(|(_, other)| other == line) == Some(l);
        let copies = lines.iter().filter(|(_, other)| other == line).count();
        if !first {
            continue;
        }
        let mut all = std::mem::take(&mut takes[l]);
        all.sort_by_key(|t| t.from);
        let kept: Vec<Take> = {
            let complete: Vec<Take> = all.iter().filter(|t| t.complete).copied().collect();
            let from = if complete.is_empty() { &all } else { &complete };
            from.iter().rev().take(copies).copied().collect()
        };
        report.lines.push(Line {
            text: text.clone(),
            keep: kept.first().copied(),
            again: all.into_iter().filter(|t| !kept.contains(t)).collect(),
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
        assert_eq!(report.lines.len(), 2);
        assert!(report.lines.iter().all(|l| l.again.is_empty()));
        // Said three times, one goes.
        let said = heard(
            "Press the big red button. Press the big red button. Wait a second for it. \
             Press the big red button.",
        );
        assert_eq!(compare(script, &said).lines[0].again.len(), 1);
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
