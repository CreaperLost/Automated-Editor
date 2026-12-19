//! The moment finder's AI pass (HYP-1): the kept transcript as numbered, time-stamped lines
//! (cut as CLIP-2 cuts them); the model names the lines with a punchline, a fail, a win, a
//! shock or a big reaction, and how strong each is. One request per run.
use super::client::JsonModel;
use crate::lively::SpokenLine;
use crate::moments::{Kind, Signal, Source};
use serde_json::Value;

/// Longer transcripts are merged into fewer, longer lines to keep the request a sane size.
const MAX_LINES: usize = 1_500;

pub const SYSTEM_PROMPT: &str = "You find the moments in a video's transcript that a \
high-energy editor hits with a sound effect, a snap zoom or a pop-up word. \
The transcript is numbered lines in the form [index] m:ss text, in playback order. \
Kinds: joke (a punchline or a funny line), fail (something goes wrong), win (a success, \
a clutch play), shock (surprise, disbelief), reaction (a big emotional reaction). \
Pick only clear moments, at most one per 20 seconds of video; most lines are none. \
Strength: 1 small, 2 clear, 3 big. \
Answer with a JSON object only: {\"moments\":[{\"line\":<index>,\"kind\":\"<kind>\",\"strength\":<1-3>}]}.";

fn format_time(us: u64) -> String {
    let total = us / 1_000_000;
    format!("{}:{:02}", total / 60, total % 60)
}

/// The lines as sent, merged in pairs until there are at most [`MAX_LINES`].
pub fn fit(mut lines: Vec<SpokenLine>) -> Vec<SpokenLine> {
    while lines.len() > MAX_LINES {
        lines = lines
            .chunks(2)
            .map(|pair| SpokenLine {
                edited_us: pair[0].edited_us,
                edited_end_us: pair[pair.len() - 1].edited_end_us,
                text: pair
                    .iter()
                    .map(|l| l.text.as_str())
                    .collect::<Vec<_>>()
                    .join(" "),
            })
            .collect();
    }
    lines
}

pub fn prompt(lines: &[SpokenLine]) -> String {
    lines
        .iter()
        .enumerate()
        .map(|(i, line)| format!("[{i}] {} {}", format_time(line.edited_us), line.text))
        .collect::<Vec<_>>()
        .join("\n")
}

/// The reply as signals: known lines and kinds only, one per line. A joke lands where its
/// line ends (the punchline), the others where it starts (the reaction).
pub fn parse(reply: &Value, lines: &[SpokenLine]) -> Vec<Signal> {
    let mut out: Vec<Signal> = Vec::new();
    for item in reply
        .get("moments")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let Some(line) = item
            .get("line")
            .and_then(Value::as_u64)
            .and_then(|i| lines.get(i as usize))
        else {
            continue;
        };
        let Some(kind) = item
            .get("kind")
            .and_then(Value::as_str)
            .and_then(Kind::parse)
        else {
            continue;
        };
        if out.iter().any(|s| s.line_us == Some(line.edited_us)) {
            continue;
        }
        let strength = match item.get("strength").and_then(Value::as_u64) {
            Some(3..) => 0.9,
            Some(2) => 0.7,
            _ => 0.5,
        };
        out.push(Signal {
            source: Source::Ai,
            at_us: if kind == Kind::Joke {
                line.edited_end_us
            } else {
                line.edited_us
            },
            from_us: line.edited_us,
            to_us: line.edited_end_us,
            line_us: Some(line.edited_us),
            kind: Some(kind),
            strength,
            why: format!("AI: {}", kind.label()),
            text: line.text.clone(),
        });
    }
    out
}

/// Asks `model` once for the moments of `lines` (from [`crate::lively::spoken_lines`]).
pub fn find(model: &mut dyn JsonModel, lines: Vec<SpokenLine>) -> Result<Vec<Signal>, String> {
    let lines = fit(lines);
    if lines.is_empty() {
        return Ok(Vec::new());
    }
    let reply = model.complete_json(SYSTEM_PROMPT, &prompt(&lines))?;
    Ok(parse(&reply, &lines))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn line(at_s: u64, text: &str) -> SpokenLine {
        SpokenLine {
            edited_us: at_s * 1_000_000,
            edited_end_us: at_s * 1_000_000 + 1_500_000,
            text: text.into(),
        }
    }

    #[test]
    fn picks_are_checked_and_a_joke_lands_at_its_end() {
        let lines = vec![line(0, "so here we go"), line(65, "that's why I'm single")];
        assert_eq!(
            prompt(&lines),
            "[0] 0:00 so here we go\n[1] 1:05 that's why I'm single"
        );
        let reply = json!({ "moments": [
            { "line": 1, "kind": "joke", "strength": 3 },
            { "line": 1, "kind": "win" },
            { "line": 0, "kind": "dance" },
            { "line": 7, "kind": "fail" },
        ]});
        let found = parse(&reply, &lines);
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].at_us, 66_500_000);
        assert_eq!(found[0].kind, Some(Kind::Joke));
        assert_eq!(found[0].strength, 0.9);
    }

    #[test]
    fn long_transcripts_are_merged_to_fit() {
        let lines: Vec<_> = (0..4000).map(|i| line(i, "word")).collect();
        let fitted = fit(lines);
        assert!(fitted.len() <= MAX_LINES);
        assert_eq!(fitted[1].edited_us, 4_000_000);
    }
}
