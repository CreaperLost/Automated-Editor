//! A faceless video's voice pace (PACE-1): words a second on each voiced line, against the
//! rest of the narration. A line much faster (a rushed hook) or much slower (a dragging end)
//! than the others is flagged with its time. Free: it reads the script and the voice's own
//! timings, no transcript or model.
use super::{clock, said_shown::shorten, Builder, Kind, Severity};
use crate::faceless::{self, script::Script, voice::Voice};
use crate::project::revision::EditDocument;
use std::path::Path;

/// A line this many times the narration's usual pace sounds rushed.
const FAST: f64 = 1.3;
/// A line at this share of the usual pace or less drags.
const SLOW: f64 = 0.7;
/// Lines with fewer words than this are too short to measure: one long word moves them a lot.
const MIN_WORDS: usize = 4;
/// Lines shorter than this, likewise.
const MIN_LINE_US: u64 = 1_000_000;
/// With fewer measured lines than this there is no "rest" to compare against.
const MIN_LINES: usize = 3;

/// One voiced line, in the narration's time.
struct Measured {
    text: String,
    start_us: u64,
    end_us: u64,
    words_per_s: f64,
}

pub(super) fn find(out: &mut Builder, root: &Path, document: &EditDocument) {
    let (Some(script), Some(voice)) = (
        faceless::script::load_script(root),
        faceless::voice::load(root),
    ) else {
        return;
    };
    // A voice made from an earlier script says nothing about this one's words.
    if let Some(production) = faceless::load(root) {
        let done = faceless::stage_states(root, &production)
            .iter()
            .any(|s| s.id == "voice" && s.state == faceless::StageState::Done);
        if !done {
            return;
        }
    }
    let Some(clock_of) = voice
        .sound
        .as_deref()
        .and_then(|key| document.transcript_clock(key).ok())
    else {
        return;
    };
    let lines = measure(&script, &voice);
    let Some(usual) = usual_pace(&lines) else {
        return;
    };
    for line in &lines {
        let ratio = line.words_per_s / usual;
        let (title, why) = if ratio >= FAST {
            (
                "A line of the voice is rushed",
                "it sounds rushed. Cut words from the line, or split it in two",
            )
        } else if ratio <= SLOW {
            (
                "A line of the voice drags",
                "it sounds slow. Listen to it: say more in it, or voice it again",
            )
        } else {
            continue;
        };
        let Some((start, end)) = clock_of.edited_span_of(line.start_us, line.end_us) else {
            continue;
        };
        out.push(
            Kind::VoicePace,
            Severity::Warning,
            title.into(),
            format!(
                "\"{}\" at {} reads at {:.1} words a second, against {:.1} for the rest of the \
                 narration: {why}.",
                shorten(&line.text),
                clock(start),
                line.words_per_s,
                usual
            ),
        )
        .at(start, end);
    }
}

/// Every line long enough to measure, with no emotion asked for (a whispered or shouted line
/// is meant to sound other than the rest). A voice that no longer matches the script's lines
/// gives none.
fn measure(script: &Script, voice: &Voice) -> Vec<Measured> {
    if script.scenes.len() != voice.scenes.len() {
        return Vec::new();
    }
    let mut out = Vec::new();
    for (scene, span) in script.scenes.iter().zip(&voice.scenes) {
        let lines = scene.all_lines();
        let spans: Vec<(u64, u64)> = if lines.len() == 1 {
            vec![(span.start_us, span.end_us)]
        } else if span.lines.len() == lines.len() {
            span.lines.iter().map(|l| (l.start_us, l.end_us)).collect()
        } else {
            return Vec::new();
        };
        for (line, (start_us, end_us)) in lines.iter().zip(spans) {
            let words = word_count(line.text.trim());
            let length = end_us.saturating_sub(start_us);
            if !line.emotion.trim().is_empty() || words < MIN_WORDS || length < MIN_LINE_US {
                continue;
            }
            out.push(Measured {
                text: line.text.clone(),
                start_us,
                end_us,
                words_per_s: words as f64 / (length as f64 / 1e6),
            });
        }
    }
    out
}

/// Words as the voice says them: "In 1969, 400,000 people" is eleven, not four, so a line full
/// of numbers is not taken for one that drags. Hyphenated words count as their parts, as said.
fn word_count(text: &str) -> usize {
    faceless::kokoro::spoken(&faceless::voice::spoken_text(text))
        .split(|c: char| c.is_whitespace() || c == '-')
        .filter(|w| w.chars().any(char::is_alphanumeric))
        .count()
}

/// The narration's usual pace: the middle line's, so the odd lines don't move it.
fn usual_pace(lines: &[Measured]) -> Option<f64> {
    if lines.len() < MIN_LINES {
        return None;
    }
    let mut rates: Vec<f64> = lines.iter().map(|l| l.words_per_s).collect();
    rates.sort_by(f64::total_cmp);
    let mid = rates.len() / 2;
    Some(if rates.len().is_multiple_of(2) {
        (rates[mid - 1] + rates[mid]) / 2.0
    } else {
        rates[mid]
    })
}

#[cfg(test)]
mod tests {
    use super::super::tests::{document, S};
    use super::super::{run, Kind};
    use crate::faceless::script::{Line, Scene, Script};
    use crate::faceless::voice::{Voice, VoicedLine, VoicedScene};
    use std::path::Path;

    fn narration(text: &str) -> Scene {
        Scene {
            narration: text.into(),
            ..Default::default()
        }
    }

    fn save(root: &Path, scenes: Vec<Scene>, spans: Vec<VoicedScene>) {
        let script = Script {
            title: "Test".into(),
            scenes,
            ..Default::default()
        };
        crate::files::save_json(&crate::faceless::script::script_path(root), &script).unwrap();
        let voice = Voice {
            sound: Some("rec.mic".into()),
            scenes: spans,
            ..Default::default()
        };
        crate::faceless::voice::save(root, &voice).unwrap();
    }

    fn span(start: u64, end: u64) -> VoicedScene {
        VoicedScene {
            start_us: start,
            end_us: end,
            lines: Vec::new(),
        }
    }

    fn paced(root: &Path) -> Vec<super::super::Finding> {
        run(root, &document(60), &[])
            .findings
            .into_iter()
            .filter(|f| f.kind == Kind::VoicePace)
            .collect()
    }

    // Eight words each.
    const EIGHT: &str = "This robot can fold your laundry in minutes.";

    #[test]
    fn a_rushed_hook_and_a_dragging_end_are_flagged_with_their_times() {
        let dir = tempfile::tempdir().unwrap();
        save(
            dir.path(),
            vec![
                narration(EIGHT),
                narration(EIGHT),
                narration(EIGHT),
                narration(EIGHT),
                narration(EIGHT),
            ],
            vec![
                // 4 words a second: rushed.
                span(0, 2 * S),
                // 2.7 words a second, the usual.
                span(3 * S, 6 * S),
                span(7 * S, 10 * S),
                span(11 * S, 14 * S),
                // 1.6 words a second: drags.
                span(15 * S, 20 * S),
            ],
        );
        let found = paced(dir.path());
        assert_eq!(found.len(), 2, "{found:#?}");
        assert_eq!(found[0].title, "A line of the voice is rushed");
        assert_eq!((found[0].start_us, found[0].end_us), (Some(0), Some(2 * S)));
        assert!(found[0].detail.contains("4.0 words a second, against 2.7"));
        assert_eq!(found[1].title, "A line of the voice drags");
        assert_eq!(found[1].start_us, Some(15 * S));
        assert!(found[1].detail.contains("at 0:15.0"), "{}", found[1].detail);
    }

    #[test]
    fn an_even_voice_and_short_or_emotional_lines_pass() {
        let dir = tempfile::tempdir().unwrap();
        save(
            dir.path(),
            vec![
                narration(EIGHT),
                narration(EIGHT),
                narration(EIGHT),
                // Two words: too short to measure.
                narration("Wait. What?"),
                Scene {
                    lines: vec![
                        Line {
                            speaker: "narrator".into(),
                            text: EIGHT.into(),
                            emotion: String::new(),
                        },
                        // Whispered on purpose, slowly.
                        Line {
                            speaker: "Will".into(),
                            text: EIGHT.into(),
                            emotion: "whispered".into(),
                        },
                    ],
                    ..Default::default()
                },
            ],
            vec![
                span(0, 3 * S),
                span(4 * S, 7 * S),
                span(8 * S, 11 * S),
                span(12 * S, 12 * S + 300_000),
                VoicedScene {
                    start_us: 13 * S,
                    end_us: 24 * S,
                    lines: vec![
                        VoicedLine {
                            speaker: "narrator".into(),
                            start_us: 13 * S,
                            end_us: 16 * S,
                        },
                        VoicedLine {
                            speaker: "Will".into(),
                            start_us: 16 * S,
                            end_us: 24 * S,
                        },
                    ],
                },
            ],
        );
        assert!(paced(dir.path()).is_empty());
    }

    #[test]
    fn numbers_count_as_the_words_said() {
        let dir = tempfile::tempdir().unwrap();
        save(
            dir.path(),
            vec![
                narration(EIGHT),
                narration(EIGHT),
                narration(EIGHT),
                // Seven words written, eleven said ("nineteen sixty-nine", "four hundred
                // thousand"), at the usual pace.
                narration("In 1969, 400,000 people worked on Apollo."),
            ],
            vec![
                span(0, 3 * S),
                span(4 * S, 7 * S),
                span(8 * S, 11 * S),
                span(12 * S, 12 * S + 4_125_000),
            ],
        );
        assert!(paced(dir.path()).is_empty(), "{:#?}", paced(dir.path()));
        assert_eq!(
            super::word_count("In 1969, 400,000 people worked on Apollo."),
            11
        );
        assert_eq!(super::word_count("It cost $0.05, a well-known trick."), 8);
    }

    #[test]
    fn a_voice_that_no_longer_matches_the_script_says_nothing() {
        let dir = tempfile::tempdir().unwrap();
        save(
            dir.path(),
            vec![narration(EIGHT), narration(EIGHT), narration(EIGHT)],
            vec![span(0, 2 * S), span(3 * S, 6 * S)],
        );
        assert!(paced(dir.path()).is_empty());
    }
}
