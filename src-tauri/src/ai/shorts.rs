//! AI clip suggestions: the model reads the time-stamped transcript lines and picks ideas
//! that work on their own as vertical clips, each from one stretch or a few gathered pieces.
use super::chapters::{prompt, Line};
use super::client::JsonModel;
use serde_json::Value;

const MIN_US: u64 = 15_000_000;
const MAX_US: u64 = 90_000_000;
const MAX_PICKS: usize = 10;
const MAX_PIECES: usize = 4;

pub const SYSTEM_PROMPT: &str = "You pick ideas from a long video to post as vertical clips (TikTok, YouTube Shorts, Reels). \
The transcript is numbered lines in the form [index] m:ss text, in playback order. \
Pick up to 5 ideas that make sense on their own without the rest of the video: a clear tip, a funny or surprising moment, a strong result. \
Start from the idea, a premise a viewer gets in one sentence, then take the lines that serve it: usually one stretch, or up to 4 pieces from anywhere in the video when the idea is spread out, in the order that tells it best, the hook first. \
Each clip should be 20 to 60 seconds long in all, every piece start and end on whole sentences, the last on the payoff, and no line be used twice. \
Answer with a JSON object only: {\"shorts\":[{\"idea\":\"<the premise, one sentence>\",\"pieces\":[{\"from\":<first line>,\"to\":<last line>}],\"title\":\"<catchy title, under 60 characters>\",\"why\":\"<one short sentence>\"}]}. \
Use {\"shorts\":[]} when nothing stands on its own.";

/// One idea the model picked: its pieces in play order, each a recording and a stretch of its
/// own time.
#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub title: String,
    pub idea: String,
    pub reason: String,
    pub pieces: Vec<(String, u64, u64)>,
}

/// The stretch lines `from..=to` play, a piece for each recording it runs over. A line said
/// over another recording's is heard with it, so it makes no piece of its own.
fn pieces(lines: &[Line]) -> Vec<(String, u64, u64)> {
    let mut out: Vec<(String, u64, u64)> = Vec::new();
    let mut until = 0;
    for line in lines {
        match out.last_mut() {
            Some(last) if last.0 == line.media && line.source_end_us > last.1 => {
                last.2 = last.2.max(line.source_end_us)
            }
            Some(_) if line.edited_us < until => continue,
            _ => out.push((line.media.clone(), line.source_us, line.source_end_us)),
        }
        until = until.max(line.edited_end_us);
    }
    out
}

/// The valid picks: known lines in order within each piece, 15 to 90 s in all, no line used
/// twice in a pick or by an earlier pick. A pick may also give one `from`/`to`.
pub fn parse_shorts(reply: &Value, lines: &[Line]) -> Vec<Found> {
    let Some(items) = reply.get("shorts").and_then(Value::as_array) else {
        return Vec::new();
    };
    let line = |v: Option<&Value>| v?.as_u64().and_then(|n| usize::try_from(n).ok());
    let mut taken: Vec<(usize, usize)> = Vec::new();
    let mut out = Vec::new();
    for item in items {
        let pick = (|| {
            let clean = |key: &str, limit: usize| -> String {
                item.get(key)
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ")
                    .chars()
                    .filter(|c| !c.is_control())
                    .take(limit)
                    .collect()
            };
            let title = clean("title", 100);
            let ranges: Vec<(usize, usize)> = match item.get("pieces").and_then(Value::as_array) {
                Some(pieces) => pieces
                    .iter()
                    .map(|p| Some((line(p.get("from"))?, line(p.get("to"))?)))
                    .collect::<Option<_>>()?,
                None => vec![(line(item.get("from"))?, line(item.get("to"))?)],
            };
            if title.is_empty() || ranges.is_empty() || ranges.len() > MAX_PIECES {
                return None;
            }
            let mut length = 0;
            for (n, &(from, to)) in ranges.iter().enumerate() {
                let overlaps = |&(a, b): &(usize, usize)| from <= b && a <= to;
                if from > to
                    || to >= lines.len()
                    || lines[to].edited_end_us <= lines[from].edited_us
                    || ranges[..n].iter().any(overlaps)
                    || taken.iter().any(overlaps)
                {
                    return None;
                }
                length += lines[to]
                    .edited_end_us
                    .saturating_sub(lines[from].edited_us);
            }
            if !(MIN_US..=MAX_US).contains(&length) {
                return None;
            }
            Some((ranges, title, clean("idea", 300), clean("why", 300)))
        })();
        let Some((ranges, title, idea, reason)) = pick else {
            continue;
        };
        taken.extend(&ranges);
        out.push(Found {
            title,
            idea,
            reason,
            pieces: ranges
                .iter()
                .flat_map(|&(from, to)| pieces(&lines[from..=to]))
                .collect(),
        });
        if out.len() == MAX_PICKS {
            break;
        }
    }
    out
}

pub fn suggest(model: &mut dyn JsonModel, lines: &[Line]) -> Result<Vec<Found>, String> {
    if lines.len() < 2 {
        return Err("The transcript is too short to pick clips from".into());
    }
    let reply = model.complete_json(SYSTEM_PROMPT, &prompt(lines))?;
    let found = parse_shorts(&reply, lines);
    if found.is_empty() {
        return Err("The AI found no moment that works as a clip on its own".into());
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const S: u64 = 1_000_000;

    fn rec(from_s: u64, to_s: u64) -> (String, u64, u64) {
        ("rec".into(), from_s * S, to_s * S)
    }

    #[test]
    fn a_pick_over_several_recordings_has_a_piece_of_each() {
        // Six recordings one after another, two lines each, all from 0 s of their own time.
        let line = |media: usize, n: u64, edited: u64| Line {
            edited_us: edited * S,
            source_us: n * 5 * S,
            edited_end_us: (edited + 4) * S,
            source_end_us: (n * 5 + 4) * S,
            text: "line".into(),
            media: format!("rec-{media}"),
        };
        let mut lines: Vec<Line> = (0..6)
            .flat_map(|m| (0..2).map(move |n| (m, n)))
            .map(|(m, n)| line(m, n, m as u64 * 10 + n * 5))
            .collect();
        let reply = json!({ "shorts": [{ "title": "Across", "from": 3, "to": 8 }] });
        let piece = |m: usize, a: u64, b: u64| (format!("rec-{m}"), a * S, b * S);
        assert_eq!(
            parse_shorts(&reply, &lines)[0].pieces,
            [
                piece(1, 5, 9),
                piece(2, 0, 9),
                piece(3, 0, 9),
                piece(4, 0, 4)
            ]
        );
        // Said over another recording's line: heard with it, so no piece of its own.
        lines.insert(4, line(5, 0, 16));
        lines[4].edited_end_us = 18 * S;
        assert_eq!(parse_shorts(&reply, &lines)[0].pieces.len(), 3);
    }

    fn ten_lines() -> Vec<Line> {
        // Ten lines of 10 s each.
        (0..10)
            .map(|i| Line {
                edited_us: i * 10 * S,
                source_us: 500 * S + i * 10 * S,
                edited_end_us: i * 10 * S + 9 * S,
                source_end_us: 500 * S + i * 10 * S + 9 * S,
                text: format!("line {i}"),
                media: "rec".into(),
            })
            .collect()
    }

    #[test]
    fn picks_are_checked_for_length_order_and_overlap() {
        let lines = ten_lines();
        let reply = json!({ "shorts": [
            { "from": 1, "to": 3, "title": "  The   trick ", "why": "clear tip" },
            { "from": 2, "to": 4, "title": "Overlaps" },
            { "from": 5, "to": 5, "title": "Too short" },
            { "from": 0, "to": 9, "title": "Too long" },
            { "from": 6, "to": 8, "title": "" },
            { "from": 7, "to": 12, "title": "Out of range" },
            { "from": 6, "to": 7, "title": "Ending" },
        ]});
        let found = parse_shorts(&reply, &lines);
        let summary: Vec<(&str, Vec<(String, u64, u64)>)> = found
            .iter()
            .map(|f| (f.title.as_str(), f.pieces.clone()))
            .collect();
        assert_eq!(
            summary,
            vec![
                ("The trick", vec![rec(510, 539)]),
                ("Ending", vec![rec(560, 579)])
            ]
        );
        assert_eq!(found[0].reason, "clear tip");
    }

    #[test]
    fn a_pick_gathers_pieces_in_its_own_order() {
        let lines = ten_lines();
        let reply = json!({ "shorts": [
            { "idea": "It pays off", "title": "Payoff first",
              "pieces": [{ "from": 8, "to": 8 }, { "from": 1, "to": 2 }] },
            { "title": "Reuses a line", "pieces": [{ "from": 4, "to": 5 }, { "from": 5, "to": 6 }] },
            { "title": "Takes another's", "pieces": [{ "from": 2, "to": 3 }, { "from": 5, "to": 5 }] },
            { "title": "Bad piece", "pieces": [{ "from": 4, "to": 5 }, { "from": 7 }] },
            { "title": "Too many", "pieces": [{ "from": 3, "to": 3 }, { "from": 4, "to": 4 },
              { "from": 5, "to": 5 }, { "from": 6, "to": 6 }, { "from": 7, "to": 7 }] },
            { "title": "Spread out", "pieces": [{ "from": 6, "to": 6 }, { "from": 4, "to": 4 }] },
        ]});
        let found = parse_shorts(&reply, &lines);
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].idea, "It pays off");
        assert_eq!(found[0].pieces, vec![rec(580, 589), rec(510, 529)]);
        assert_eq!(found[1].title, "Spread out");
        assert_eq!(found[1].pieces, vec![rec(560, 569), rec(540, 549)]);
    }
}
