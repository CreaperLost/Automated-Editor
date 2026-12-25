//! The retention review (RET-2): after cleanup and before export, one cheap AI pass over the
//! edited transcript and the edit's pace (pauses, changes on screen a minute, still stretches)
//! lists at most five places a viewer is likely to leave, each with its words and a fix. The
//! fixes become one batch the user accepts: cuts, the result copied to the start as a hook,
//! and zooms over still stretches.
use super::chapters::{prompt, Line};
use super::client::JsonModel;
use crate::project::revision::EditDocument;
use crate::proposals::apply_edits;
use crate::sequence::edit::SequenceEdit;
use crate::sequence::TrackKind;
use crate::zoom::{EditedRange, ZoomKeyframe};
use serde_json::Value;
use std::collections::HashSet;

pub const MAX_POINTS: usize = 5;
/// A pause the pace lists.
const PAUSE_US: u64 = 2_000_000;
/// A stretch with nothing changing on screen the pace lists.
const STILL_US: u64 = 20_000_000;
const HOOK_MIN_US: u64 = 2_000_000;
pub(crate) const HOOK_MAX_US: u64 = 15_000_000;
/// A fix zoom: gentle, following the mouse.
const ZOOM_SCALE: f64 = 1.3;
const WORDS_CHARS: usize = 160;

pub const SYSTEM_PROMPT: &str = "You are a video editor whose goal is that viewers watch to the end. \
The input is an edited video: its pace, then its transcript as numbered lines in the form [index] m:ss text, in playback order. \
List at most 5 places a viewer is likely to leave, worst first: a slow opening, no hook in the first 15 seconds (the viewer is not shown what they will get), a long stretch with nothing changing on screen, a tangent, a repeat. \
Never pick a step the viewer needs to follow or the result. \
Give each a fix: \"cut\" (lines from..to go), \"hook\" (lines hookFrom..hookTo, 2 to 15 seconds that show the result, are copied to the start) or \"zoom\" (a zoom over lines from..to). \
Answer with a JSON object only: {\"leavePoints\":[{\"kind\":\"slowOpening|noHook|still|tangent|repeat\",\"from\":<line>,\"to\":<line>,\"why\":\"<one short sentence>\",\"fix\":\"cut|hook|zoom\",\"hookFrom\":<line>,\"hookTo\":<line>}]}. \
Use {\"leavePoints\":[]} when nothing stands out.";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    SlowOpening,
    NoHook,
    Still,
    Tangent,
    Repeat,
}

impl Kind {
    fn parse(text: &str) -> Option<Self> {
        Some(match text {
            "slowOpening" => Self::SlowOpening,
            "noHook" => Self::NoHook,
            "still" => Self::Still,
            "tangent" => Self::Tangent,
            "repeat" => Self::Repeat,
            _ => return None,
        })
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::SlowOpening => "slow opening",
            Self::NoHook => "no hook in 15 s",
            Self::Still => "nothing changes",
            Self::Tangent => "tangent",
            Self::Repeat => "repeat",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Fix {
    /// The place itself is cut out.
    Cut,
    /// Edited `[start_us, end_us)`, the result, is copied to the start.
    Hook {
        start_us: u64,
        end_us: u64,
        words: String,
    },
    /// A zoom over the place.
    Zoom,
}

/// A place a viewer is likely to leave, in edited time.
#[derive(Clone, Debug, PartialEq)]
pub struct LeavePoint {
    pub kind: Kind,
    pub start_us: u64,
    pub end_us: u64,
    pub words: String,
    pub why: String,
    pub fix: Fix,
}

/// The edit's pace, as the model reads it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pace {
    pub length_us: u64,
    pub words: usize,
    /// Where the picture changes: a new shot or graphic, a zoom starting.
    pub changes: Vec<u64>,
    /// Pauses between lines of 2 s or more.
    pub pauses: Vec<(u64, u64)>,
    /// Stretches of 20 s or more with no change.
    pub still: Vec<(u64, u64)>,
}

/// The pace of `document` with its transcript `lines` (edited time).
pub fn pace(document: &EditDocument, lines: &[Line]) -> Pace {
    let length_us = document
        .duration_us()
        .max(lines.last().map_or(0, |l| l.edited_end_us));
    let mut changes: Vec<u64> = document
        .sequence
        .tracks
        .iter()
        .filter(|t| t.kind == TrackKind::Video && !t.hidden)
        .flat_map(|t| t.clips.iter().map(|c| c.start_us))
        .chain(
            document
                .zooms
                .iter()
                .flat_map(|z| document.zoom_edited(z).into_iter().map(|(a, _)| a)),
        )
        .filter(|&at| at > 0 && at < length_us)
        .collect();
    changes.sort_unstable();
    changes.dedup_by(|b, a| *b < *a + 200_000);
    let mut still = Vec::new();
    let mut last = 0;
    for &at in changes.iter().chain(std::iter::once(&length_us)) {
        if at >= last + STILL_US {
            still.push((last, at));
        }
        last = at;
    }
    let pauses = lines
        .windows(2)
        .filter(|w| w[1].edited_us >= w[0].edited_end_us + PAUSE_US)
        .map(|w| (w[0].edited_end_us, w[1].edited_us))
        .collect();
    Pace {
        length_us,
        words: lines
            .iter()
            .map(|l| l.text.split_whitespace().count())
            .sum(),
        changes,
        pauses,
        still,
    }
}

/// m:ss (h:mm:ss past an hour), as the transcript lines show times.
fn clock(us: u64) -> String {
    let total = us / 1_000_000;
    let (h, m, s) = (total / 3600, (total / 60) % 60, total % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

fn per_minute(count: usize, length_us: u64) -> f64 {
    count as f64 * 60e6 / length_us.max(1) as f64
}

pub fn pace_text(pace: &Pace) -> String {
    let stretches = |list: &[(u64, u64)]| {
        if list.is_empty() {
            return "none".to_string();
        }
        list.iter()
            .take(20)
            .map(|&(a, b)| format!("{}-{}", clock(a), clock(b)))
            .collect::<Vec<_>>()
            .join(", ")
    };
    format!(
        "Pace: {} long, {:.0} words a minute, {} changes on screen (shots, graphics, zooms), \
         {:.1} a minute.\nPauses of 2 s or more: {}.\nNothing changes on screen for 20 s or \
         more: {}.",
        clock(pace.length_us),
        per_minute(pace.words, pace.length_us),
        pace.changes.len(),
        per_minute(pace.changes.len(), pace.length_us),
        stretches(&pace.pauses),
        stretches(&pace.still),
    )
}

fn clean(text: &str, limit: usize) -> String {
    let joined = text
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .filter(|c| !c.is_control())
        .collect::<String>();
    if joined.chars().count() <= limit {
        return joined;
    }
    let cut: String = joined.chars().take(limit).collect();
    format!("{}…", cut.trim_end())
}

fn words_of(lines: &[Line], from: usize, to: usize) -> String {
    let text: Vec<&str> = lines[from..=to].iter().map(|l| l.text.as_str()).collect();
    clean(&text.join(" "), WORDS_CHARS)
}

/// The time lines `from..=to` take, up to where the next line starts (the pause after
/// goes with them), from 0 when they open the video.
fn span(lines: &[Line], from: usize, to: usize, length_us: u64) -> (u64, u64) {
    let start = if from == 0 { 0 } else { lines[from].edited_us };
    let end = lines
        .get(to + 1)
        .map_or(length_us.max(lines[to].edited_end_us), |next| {
            next.edited_us
        });
    (start, end)
}

/// The usable places in a reply: known kinds, fixes and lines, at most five, no two
/// overlapping, one hook (2-15 s, not inside a cut), and cuts that leave most of the video.
pub fn parse(reply: &Value, lines: &[Line], length_us: u64) -> Vec<LeavePoint> {
    let Some(items) = reply.get("leavePoints").and_then(Value::as_array) else {
        return Vec::new();
    };
    let line = |item: &Value, key: &str| {
        item.get(key)
            .and_then(Value::as_u64)
            .and_then(|n| usize::try_from(n).ok())
            .filter(|&n| n < lines.len())
    };
    let mut out: Vec<LeavePoint> = Vec::new();
    let mut cut_us = 0;
    for item in items {
        if out.len() == MAX_POINTS {
            break;
        }
        let (Some(kind), Some(from), Some(to)) = (
            item.get("kind")
                .and_then(Value::as_str)
                .and_then(Kind::parse),
            line(item, "from"),
            line(item, "to"),
        ) else {
            continue;
        };
        if from > to {
            continue;
        }
        let (start_us, end_us) = span(lines, from, to, length_us);
        let overlaps = |&(a, b): &(u64, u64)| a < end_us && start_us < b;
        if out.iter().any(|p| overlaps(&(p.start_us, p.end_us))) {
            continue;
        }
        let fix = match item.get("fix").and_then(Value::as_str) {
            Some("cut") => {
                // Never more than half the video in cuts.
                if (cut_us + end_us - start_us) * 2 > length_us {
                    continue;
                }
                Fix::Cut
            }
            Some("zoom") => Fix::Zoom,
            Some("hook") => {
                let (Some(a), Some(b)) = (line(item, "hookFrom"), line(item, "hookTo")) else {
                    continue;
                };
                let (hook_start, hook_end) = (lines[a].edited_us, lines[b].edited_end_us);
                let long = hook_end.saturating_sub(hook_start);
                let taken = out.iter().any(|p| {
                    matches!(p.fix, Fix::Hook { .. })
                        || (p.fix == Fix::Cut && p.start_us < hook_end && hook_start < p.end_us)
                });
                if a > b || !(HOOK_MIN_US..=HOOK_MAX_US).contains(&long) || taken {
                    continue;
                }
                Fix::Hook {
                    start_us: hook_start,
                    end_us: hook_end,
                    words: words_of(lines, a, b),
                }
            }
            _ => continue,
        };
        if fix == Fix::Cut {
            // A cut may not take the hook's words.
            let hook = out.iter().find_map(|p| match p.fix {
                Fix::Hook {
                    start_us: a,
                    end_us: b,
                    ..
                } => Some((a, b)),
                _ => None,
            });
            if hook.is_some_and(|h| overlaps(&h)) {
                continue;
            }
            cut_us += end_us - start_us;
        }
        out.push(LeavePoint {
            kind,
            start_us,
            end_us,
            words: words_of(lines, from, to),
            why: clean(item.get("why").and_then(Value::as_str).unwrap_or(""), 200),
            fix,
        });
    }
    out
}

/// Asks the model where viewers may leave. Errors when the transcript is too short to judge.
pub fn review(
    model: &mut dyn JsonModel,
    lines: &[Line],
    pace: &Pace,
) -> Result<Vec<LeavePoint>, String> {
    if lines.len() < 3 {
        return Err("The transcript is too short for a retention review".into());
    }
    let user = format!("{}\n\n{}", pace_text(pace), prompt(lines));
    let reply = model.complete_json(SYSTEM_PROMPT, &user)?;
    Ok(parse(&reply, lines, pace.length_us))
}

/// The places, one line each with its words and fix, for the agent and the user.
pub fn text(points: &[LeavePoint]) -> String {
    let mut out = vec![format!(
        "{} place{} a viewer may leave:",
        points.len(),
        if points.len() == 1 { "" } else { "s" }
    )];
    for (n, p) in points.iter().enumerate() {
        let fix = match &p.fix {
            Fix::Cut => "cut it".to_string(),
            Fix::Zoom => "a zoom over it".to_string(),
            Fix::Hook {
                start_us,
                end_us,
                words,
            } => format!(
                "copy the result at {}-{} (\"{words}\") to the start as a hook",
                clock(*start_us),
                clock(*end_us)
            ),
        };
        out.push(format!(
            "{}. {}-{} {}: \"{}\" {} Fix: {fix}.",
            n + 1,
            clock(p.start_us),
            clock(p.end_us),
            p.kind.label(),
            p.words,
            p.why,
        ));
    }
    out.join("\n")
}

/// The batch the fixes make on `document`: timeline edits (the hook copy first, then the cuts
/// in one ripple delete), zooms, and a note for each fix that could not be made.
#[derive(Debug, Default)]
pub struct Fixes {
    pub edits: Vec<SequenceEdit>,
    pub zooms: Vec<ZoomKeyframe>,
    pub notes: Vec<String>,
}

pub fn fixes(document: &EditDocument, points: &[LeavePoint]) -> Fixes {
    let mut out = Fixes::default();
    let mut work = document.clone();
    let mut shift = 0;
    for p in points {
        if let Fix::Hook {
            start_us, end_us, ..
        } = p.fix
        {
            match hook_edits(&work, start_us, end_us) {
                Ok((edits, next)) => {
                    out.edits.extend(edits);
                    shift = next.duration_us().saturating_sub(work.duration_us());
                    work = next;
                }
                Err(e) => out
                    .notes
                    .push(format!("No hook from {}: {e}", clock(start_us))),
            }
        }
    }
    let ranges: Vec<EditedRange> = points
        .iter()
        .filter(|p| p.fix == Fix::Cut)
        .map(|p| EditedRange {
            start_us: p.start_us + shift,
            end_us: p.end_us + shift,
        })
        .collect();
    if !ranges.is_empty() {
        let cut = SequenceEdit::DeleteRange {
            ranges,
            ripple: Some(true),
        };
        match apply_edits(&work, std::slice::from_ref(&cut)) {
            Ok(_) => out.edits.push(cut),
            Err(e) => out.notes.push(format!("No cuts: {e}")),
        }
    }
    // Zooms are on source time: made on the edit as it is, they stay put through the edits.
    let mut zoomed = document.clone();
    for p in points.iter().filter(|p| p.fix == Fix::Zoom) {
        match zoomed.manual_zoom(p.start_us, p.end_us, 0.5, 0.5, ZOOM_SCALE) {
            Ok(zoom) => {
                out.notes.push(format!(
                    "+ zoom {:.1}x {}-{}",
                    ZOOM_SCALE,
                    clock(p.start_us),
                    clock(p.end_us)
                ));
                zoomed.zooms.push(zoom.clone());
                out.zooms.push(zoom);
            }
            Err(e) => out
                .notes
                .push(format!("No zoom at {}: {e}", clock(p.start_us))),
        }
    }
    out
}

/// Copies edited `[start, end)` of every unlocked track to the start: split there, duplicate,
/// and move the copies to 0 (the magnetic timeline makes room).
fn hook_edits(
    document: &EditDocument,
    start: u64,
    end: u64,
) -> Result<(Vec<SequenceEdit>, EditDocument), String> {
    let mut work = document.clone();
    let mut edits = Vec::new();
    let mut push = |work: &mut EditDocument, edit: SequenceEdit| -> Result<(), String> {
        *work = apply_edits(work, std::slice::from_ref(&edit))?;
        edits.push(edit);
        Ok(())
    };
    for at in [start, end] {
        // A split where clips already end changes nothing and is left out.
        let _ = push(
            &mut work,
            SequenceEdit::Split {
                at_us: at,
                clip_ids: Vec::new(),
            },
        );
    }
    let ids = |doc: &EditDocument| -> HashSet<String> {
        doc.sequence.clips().map(|(_, c)| c.id.clone()).collect()
    };
    let inside: Vec<String> = work
        .sequence
        .tracks
        .iter()
        .filter(|t| !t.locked)
        .flat_map(|t| t.clips.iter())
        .filter(|c| c.start_us >= start && c.end_us() <= end)
        .map(|c| c.id.clone())
        .collect();
    if inside.is_empty() {
        return Err("nothing plays there".into());
    }
    let before = ids(&work);
    push(
        &mut work,
        SequenceEdit::Duplicate {
            clip_ids: inside,
            at_us: None,
        },
    )?;
    let copies: Vec<String> = ids(&work).difference(&before).cloned().collect();
    let at = work
        .sequence
        .clips()
        .filter(|(_, c)| copies.contains(&c.id))
        .map(|(_, c)| c.start_us)
        .min()
        .ok_or("the copy is missing")?;
    push(
        &mut work,
        SequenceEdit::MoveClips {
            clip_ids: copies,
            delta_us: -(at as i64),
            track_id: None,
            anchor_id: None,
        },
    )?;
    Ok((edits, work))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai::client::tests::fake_server;
    use crate::ai::client::ChatClient;
    use crate::ai::AiProvider;
    use serde_json::json;

    const S: u64 = 1_000_000;

    /// A made-up take, one line every 5 s: a slow intro (0-2), the topic (3-6), a tangent
    /// about the weather (7-8), a repeat of line 4 (9) and the result (10-11).
    fn take() -> Vec<Line> {
        let texts = [
            "Hi everyone, welcome back to the channel.",
            "So, um, before we start, let me tell you a bit about myself.",
            "I have been making videos for a long time now.",
            "Today we build a login page in React.",
            "First, make a form with an email field and a password field.",
            "Then add a submit button that calls the login function.",
            "Store the token the server returns.",
            "By the way, the weather here has been awful all week.",
            "It rained every single day, I could not go out at all.",
            "So first, make a form with an email field and a password field.",
            "And here it is: the login page works and shows your name.",
            "That is the result, a working login in ten minutes.",
        ];
        texts
            .iter()
            .enumerate()
            .map(|(i, text)| Line {
                edited_us: i as u64 * 5 * S,
                source_us: i as u64 * 5 * S,
                edited_end_us: i as u64 * 5 * S + 4 * S,
                source_end_us: i as u64 * 5 * S + 4 * S,
                text: text.to_string(),
                media: "rec".into(),
            })
            .collect()
    }

    fn reply(content: Value) -> String {
        json!({
            "choices": [{ "message": { "content": content.to_string() } }],
            "usage": { "prompt_tokens": 1200, "completion_tokens": 160, "cost": 0.00031 }
        })
        .to_string()
    }

    #[test]
    fn a_planted_slow_intro_tangent_and_repeat_are_listed_with_their_fixes() {
        let lines = take();
        let pace = Pace {
            length_us: 60 * S,
            words: 120,
            changes: vec![30 * S],
            pauses: Vec::new(),
            still: vec![(0, 30 * S)],
        };
        let answer = json!({ "leavePoints": [
            { "kind": "slowOpening", "from": 0, "to": 2, "why": "Twelve seconds before the topic.",
              "fix": "hook", "hookFrom": 10, "hookTo": 11 },
            { "kind": "tangent", "from": 7, "to": 8, "why": "The weather has nothing to do with it.",
              "fix": "cut" },
            { "kind": "repeat", "from": 9, "to": 9, "why": "Says line 4 again.", "fix": "cut" },
            // Overlaps the tangent: left out.
            { "kind": "still", "from": 8, "to": 8, "why": "x", "fix": "zoom" },
            { "kind": "boring", "from": 3, "to": 3, "why": "x", "fix": "cut" },
        ]});
        let (url, server) = fake_server(vec![(200, reply(answer))]);
        let mut client = ChatClient::with_base_url(
            AiProvider::OpenRouter,
            url,
            "sk-test".into(),
            "openai/gpt-4.1-mini".into(),
        )
        .unwrap();
        let points = review(&mut client, &lines, &pace).unwrap();
        let request = &server.join().unwrap()[0];
        assert!(request.contains("Pace: 1:00 long"), "{request}");
        assert!(request.contains("[7] 0:35 By the way"), "{request}");

        let kinds: Vec<Kind> = points.iter().map(|p| p.kind).collect();
        assert_eq!(kinds, [Kind::SlowOpening, Kind::Tangent, Kind::Repeat]);
        assert_eq!(
            points[0].fix,
            Fix::Hook {
                start_us: 50 * S,
                end_us: 59 * S,
                words: "And here it is: the login page works and shows your name. That is \
                        the result, a working login in ten minutes."
                    .into()
            }
        );
        // The tangent goes with the pause after it, up to the repeat.
        assert_eq!((points[1].start_us, points[1].end_us), (35 * S, 45 * S));
        assert_eq!(points[1].fix, Fix::Cut);
        assert!(points[1].words.starts_with("By the way"));
        assert_eq!((points[2].start_us, points[2].end_us), (45 * S, 50 * S));
        assert_eq!(points[2].fix, Fix::Cut);
        let listing = text(&points);
        assert!(
            listing.starts_with("3 places a viewer may leave:"),
            "{listing}"
        );
        assert!(
            listing.contains("0:00-0:15 slow opening: \"Hi everyone"),
            "{listing}"
        );
        assert!(listing.contains("to the start as a hook"), "{listing}");
        assert!(listing.contains("0:35-0:45 tangent"), "{listing}");

        // Spent as every AI pass is.
        let dir = tempfile::tempdir().unwrap();
        crate::spend::record_pass(
            dir.path(),
            "Retention review",
            "OpenRouter",
            client.spent(),
            "",
        );
        let spent = crate::spend::load(dir.path());
        assert_eq!(spent.len(), 1);
        assert_eq!(spent[0].cost_usd, Some(0.00031));
    }

    #[test]
    fn a_hook_inside_a_cut_and_cuts_over_half_the_video_are_dropped() {
        let lines = take();
        let answer = json!({ "leavePoints": [
            { "kind": "repeat", "from": 10, "to": 10, "why": "x", "fix": "cut" },
            { "kind": "noHook", "from": 0, "to": 0, "why": "x", "fix": "hook",
              "hookFrom": 10, "hookTo": 10 },
            { "kind": "tangent", "from": 1, "to": 9, "why": "x", "fix": "cut" },
            { "kind": "still", "from": 3, "to": 3, "why": "x", "fix": "zoom" },
        ]});
        let points = parse(&answer, &lines, 60 * S);
        let summary: Vec<(Kind, Fix)> = points.iter().map(|p| (p.kind, p.fix.clone())).collect();
        assert_eq!(
            summary,
            [(Kind::Repeat, Fix::Cut), (Kind::Still, Fix::Zoom)]
        );
    }

    #[test]
    fn the_pace_lists_pauses_and_still_stretches() {
        let mut lines = take();
        lines[5].edited_us = 28 * S;
        let pace = pace(&EditDocument::default(), &lines);
        assert_eq!(pace.pauses, [(24 * S, 28 * S)]);
        let text = pace_text(&pace);
        assert!(text.contains("Pauses of 2 s or more: 0:24-0:28."), "{text}");
    }

    #[test]
    fn the_fixes_copy_the_hook_to_the_start_then_cut() {
        let dir = tempfile::tempdir().unwrap();
        let (host, _) = crate::mcp::tests_support::lesson(dir.path());
        let opened = host.state.opened_project.lock();
        let document = opened.as_ref().unwrap().document().clone();
        drop(opened);
        let length = document.duration_us();
        let points = vec![
            LeavePoint {
                kind: Kind::NoHook,
                start_us: 0,
                end_us: S,
                words: String::new(),
                why: String::new(),
                fix: Fix::Hook {
                    start_us: 3 * S,
                    end_us: 4 * S,
                    words: String::new(),
                },
            },
            LeavePoint {
                kind: Kind::Tangent,
                start_us: 1_600_000,
                end_us: 2_400_000,
                words: String::new(),
                why: String::new(),
                fix: Fix::Cut,
            },
            LeavePoint {
                kind: Kind::Still,
                start_us: 0,
                end_us: S,
                words: String::new(),
                why: String::new(),
                fix: Fix::Zoom,
            },
        ];
        let fixes = fixes(&document, &points);
        let next = crate::proposals::apply_change(&document, &fixes.edits, &fixes.zooms).unwrap();
        // One second copied to the start, 0.8 s cut.
        assert_eq!(next.duration_us(), length + S - 800_000);
        let first = next
            .sequence
            .clips()
            .find(|(_, c)| c.start_us == 0)
            .unwrap()
            .1;
        assert_eq!(first.in_us, 3 * S);
        // A sound alone has no screen to zoom.
        assert!(fixes.zooms.is_empty());
        assert!(
            fixes.notes.iter().any(|n| n.starts_with("No zoom at 0:00")),
            "{:?}",
            fixes.notes
        );
    }
}
