//! AI clip suggestions: the model reads the time-stamped transcript lines and picks ideas
//! that work on their own as vertical clips, each from one stretch or a few gathered pieces.
use super::chapters::{format_time, prompt, Line};
use super::client::JsonModel;
use serde_json::Value;

const MIN_US: u64 = 15_000_000;
const MAX_US: u64 = 90_000_000;
const MAX_PICKS: usize = 10;
const MAX_PIECES: usize = 4;
/// A video longer than this (a stream, STU-11) is read a part at a time, so a two-hour stream
/// gets as many clips from its last hour as from its first.
const LONG_US: u64 = 30 * 60_000_000;
/// The length of one part of a long video.
const PART_US: u64 = 20 * 60_000_000;
/// A part ends at the longest pause in its last this long, not mid-sentence.
const PART_SLACK_US: u64 = 2 * 60_000_000;
/// Ideas asked of one part of a long video, and of a whole short one.
const PART_PICKS: usize = 3;
const WHOLE_PICKS: usize = 5;

/// The prompt asking for up to `picks` ideas.
pub fn system_prompt(picks: usize) -> String {
    SYSTEM_PROMPT.replace("Pick up to 5 ideas", &format!("Pick up to {picks} ideas"))
}

const SYSTEM_PROMPT: &str = "You pick ideas from a long video to post as vertical clips (TikTok, YouTube Shorts, Reels). \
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

/// Where `lines` split into parts of about [`PART_US`]: the index each part starts at. One part
/// when the video is not long.
pub fn parts(lines: &[Line]) -> Vec<usize> {
    let span = match (lines.first(), lines.last()) {
        (Some(a), Some(b)) => b.edited_end_us.saturating_sub(a.edited_us),
        _ => 0,
    };
    let mut starts = vec![0];
    if span <= LONG_US {
        return starts;
    }
    let mut from = lines[0].edited_us;
    loop {
        let boundary = from + PART_US;
        // The line after the longest pause in the last stretch before the boundary.
        let split = (1..lines.len())
            .filter(|&i| {
                (boundary.saturating_sub(PART_SLACK_US)..=boundary).contains(&lines[i].edited_us)
            })
            .max_by_key(|&i| {
                lines[i]
                    .edited_us
                    .saturating_sub(lines[i - 1].edited_end_us)
            })
            .or_else(|| (1..lines.len()).find(|&i| lines[i].edited_us > boundary));
        let Some(split) = split.filter(|&i| i > *starts.last().unwrap()) else {
            break;
        };
        // What is left is too short to stand as its own part: it joins this one.
        let last = lines.last().unwrap().edited_end_us;
        if last.saturating_sub(lines[split].edited_us) < PART_US / 2 {
            break;
        }
        starts.push(split);
        from = lines[split].edited_us;
    }
    starts
}

/// What the clip pass found, and the parts of a long video it could not read.
#[derive(Debug, Default)]
pub struct Suggested {
    pub found: Vec<Found>,
    /// Said to the user when some parts failed, and the clips from the others were kept.
    pub unread: Option<String>,
}

/// The ideas in `lines`. A long video is asked a part at a time, `progress` told after each
/// (parts done, parts in all); a part that finds nothing is no failure. A part whose call fails
/// is left out and named, so the parts already paid for are kept; Stop ends it at once.
pub fn suggest(
    model: &mut dyn JsonModel,
    lines: &[Line],
    progress: &mut dyn FnMut(usize, usize),
) -> Result<Suggested, String> {
    if lines.len() < 2 {
        return Err("The transcript is too short to pick clips from".into());
    }
    let starts = parts(lines);
    let mut found = Vec::new();
    let mut failed: Vec<(u64, u64, String)> = Vec::new();
    if starts.len() == 1 {
        let reply = model.complete_json(&system_prompt(WHOLE_PICKS), &prompt(lines))?;
        found = parse_shorts(&reply, lines);
    } else {
        let picks = system_prompt(PART_PICKS);
        for (n, &start) in starts.iter().enumerate() {
            let end = starts.get(n + 1).copied().unwrap_or(lines.len());
            let part = &lines[start..end];
            match model.complete_json(&picks, &prompt(part)) {
                Ok(reply) => found.extend(parse_shorts(&reply, part).into_iter().take(PART_PICKS)),
                Err(why) if why == "Cancelled" => return Err(why),
                Err(why) => {
                    failed.push((part[0].edited_us, part[part.len() - 1].edited_end_us, why))
                }
            }
            progress(n + 1, starts.len());
        }
    }
    let unread = (!failed.is_empty()).then(|| {
        let stretches: Vec<String> = failed
            .iter()
            .map(|(a, b, _)| format!("{}-{}", format_time(*a), format_time(*b)))
            .collect();
        format!(
            "{} of {} parts could not be read ({}): {}",
            failed.len(),
            starts.len(),
            stretches.join(", "),
            failed[0].2
        )
    });
    if found.is_empty() {
        // Every part failed: the reason as the provider gave it.
        if failed.len() == starts.len() {
            return Err(failed.swap_remove(0).2);
        }
        return Err(unread
            .unwrap_or_else(|| "The AI found no moment that works as a clip on its own".into()));
    }
    Ok(Suggested { found, unread })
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

    /// A line every 20 s for `minutes`, with a 9 s pause before each whole minute.
    fn stream(minutes: u64) -> Vec<Line> {
        (0..minutes * 3)
            .map(|i| {
                let at = i * 20 * S;
                let end = at + if i % 3 == 2 { 11 * S } else { 19 * S };
                Line {
                    edited_us: at,
                    source_us: at,
                    edited_end_us: end,
                    source_end_us: end,
                    text: format!("line {i}"),
                    media: "rec".into(),
                }
            })
            .collect()
    }

    /// Answers each part with picks of its own first two lines and two of its next ones.
    struct PerPart(Vec<String>);

    impl JsonModel for PerPart {
        fn describe(&self) -> String {
            "test/per-part".into()
        }
        fn complete_json(&mut self, system: &str, user: &str) -> Result<Value, String> {
            self.0.push(system.to_string());
            let last = user.lines().count() as u64 - 1;
            Ok(json!({ "shorts": [
                { "title": "First", "from": 0, "to": 1 },
                { "title": "Second", "from": 3, "to": 4 },
                { "title": "Third", "from": 6, "to": 7 },
                { "title": "Fourth", "from": 9, "to": 10 },
                { "title": "Out of the part", "from": last, "to": last + 3 },
            ]}))
        }
    }

    #[test]
    fn a_short_video_is_read_whole() {
        let lines = stream(29);
        assert_eq!(parts(&lines), vec![0]);
        let mut model = PerPart(Vec::new());
        let found = suggest(&mut model, &lines, &mut |_, _| panic!("one part"))
            .unwrap()
            .found;
        assert_eq!(model.0.len(), 1);
        assert!(model.0[0].contains("Pick up to 5 ideas"));
        assert_eq!(found.len(), 4);
    }

    #[test]
    fn a_two_hour_stream_is_read_in_parts_at_pauses() {
        let lines = stream(120);
        let starts = parts(&lines);
        // Six parts of about 20 minutes, each starting after a pause (on a whole minute).
        assert_eq!(starts.len(), 6, "{starts:?}");
        for pair in starts.windows(2) {
            let length = lines[pair[1]].edited_us - lines[pair[0]].edited_us;
            assert!((18 * 60 * S..=20 * 60 * S).contains(&length), "{length}");
            assert_eq!(lines[pair[1]].edited_us % (60 * S), 0);
        }
        // The rest past the last split is a part of its own, not a few minutes.
        let tail = lines.last().unwrap().edited_end_us - lines[*starts.last().unwrap()].edited_us;
        assert!(tail >= 10 * 60 * S, "{tail}");

        let mut model = PerPart(Vec::new());
        let mut told = Vec::new();
        let found = suggest(&mut model, &lines, &mut |done, all| told.push((done, all)))
            .unwrap()
            .found;
        assert_eq!(told, (1..=6).map(|n| (n, 6)).collect::<Vec<_>>());
        assert!(model.0.iter().all(|p| p.contains("Pick up to 3 ideas")));
        // Three from each part, at the part's own lines, in the stream's time.
        assert_eq!(found.len(), 18);
        let last_part = lines[starts[5]].edited_us;
        assert_eq!(
            found[15].pieces,
            vec![("rec".into(), last_part, last_part + 39 * S)]
        );
    }

    #[test]
    fn a_stream_with_a_short_end_keeps_it_in_the_last_part() {
        // 45 minutes: 20, then 25 (the 5 left over is no part of its own).
        let starts = parts(&stream(45));
        assert_eq!(starts.len(), 2, "{starts:?}");
    }

    /// [`PerPart`], with the calls in `fail` (counted from 0) answering `why`.
    struct Failing {
        calls: usize,
        fail: Vec<usize>,
        why: &'static str,
    }

    impl JsonModel for Failing {
        fn describe(&self) -> String {
            "test/failing".into()
        }
        fn complete_json(&mut self, system: &str, user: &str) -> Result<Value, String> {
            let call = self.calls;
            self.calls += 1;
            if self.fail.contains(&call) {
                return Err(self.why.into());
            }
            PerPart(Vec::new()).complete_json(system, user)
        }
    }

    #[test]
    fn a_failed_part_keeps_the_clips_of_the_others() {
        let lines = stream(120);
        let starts = parts(&lines);
        let mut model = Failing {
            calls: 0,
            fail: vec![2, 4],
            why: "OpenRouter: key limit reached",
        };
        let mut told = Vec::new();
        let got = suggest(&mut model, &lines, &mut |done, all| told.push((done, all))).unwrap();
        // Every part was asked; the four that answered keep their three clips each.
        assert_eq!(model.calls, 6);
        assert_eq!(told.len(), 6);
        assert_eq!(got.found.len(), 12);
        let unread = got.unread.unwrap();
        let third = format_time(lines[starts[2]].edited_us);
        assert!(
            unread.starts_with("2 of 6 parts could not be read ("),
            "{unread}"
        );
        assert!(unread.contains(&third), "{unread}");
        assert!(
            unread.ends_with("OpenRouter: key limit reached"),
            "{unread}"
        );
    }

    #[test]
    fn stop_and_a_stream_with_no_part_read_fail() {
        let lines = stream(120);
        let mut every = Failing {
            calls: 0,
            fail: (0..6).collect(),
            why: "Could not reach OpenRouter",
        };
        let err = suggest(&mut every, &lines, &mut |_, _| {}).unwrap_err();
        assert_eq!(err, "Could not reach OpenRouter");
        // Stop ends at once, with nothing kept.
        let mut stopped = Failing {
            calls: 0,
            fail: vec![1],
            why: "Cancelled",
        };
        assert_eq!(
            suggest(&mut stopped, &lines, &mut |_, _| {}).unwrap_err(),
            "Cancelled"
        );
        assert_eq!(stopped.calls, 2);
        // A short video read whole fails as before.
        let mut once = Failing {
            calls: 0,
            fail: vec![0],
            why: "Could not reach OpenRouter",
        };
        assert!(suggest(&mut once, &stream(10), &mut |_, _| {}).is_err());
    }
}
