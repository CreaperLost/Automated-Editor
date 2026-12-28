//! `video_research` `copy` (TRK-4): what it takes to make a video like a researched one. The app
//! splits the video into beats and lays out what each holds (time, shots, zooms, graphics, what
//! is said, pictures), the first 30 s in full, the RES-2 recipe and the title and thumbnail. The
//! agent names what to do in the game for each beat; the app keeps the list in beat order and
//! refuses one that leaves a beat out.
use super::{
    level, measures, most_first, recipe_text, rhythm_page, short_clock, transcript_page,
    VideoResearchArgs,
};
use crate::mcp::tools::Output;
use crate::media::transitions::{Kind, Move, MoveKind, Transition};
use crate::video_research::{self as research, Chapter, Line, Research};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::path::Path;

/// What `copy` keeps in the research folder.
const FILE: &str = "copy.json";
/// The video's thumbnail, fetched once from the link in yt-dlp's info file.
const THUMBNAIL: &str = "thumbnail.jpg";
/// The opening given in full.
const HOOK_US: u64 = 30_000_000;
/// An agent's beat start moves to a sentence's start this close.
const SNAP_US: u64 = 3_000_000;
/// Beats closer than this are one.
const MIN_BEAT_US: u64 = 2_000_000;
/// Frames on one board; two boards at most.
const BOARD_TILES: usize = 24;
/// Words shown from the start and the end of what a beat says.
const SAID_HEAD: usize = 28;
const SAID_TAIL: usize = 12;

/// One step of what to do, as the agent gives it.
#[derive(Deserialize, JsonSchema, Clone, Debug)]
pub struct StepArg {
    /// The beat (numbers from `copy`) or beats it covers.
    #[serde(deserialize_with = "super::one_or_many")]
    #[schemars(with = "Vec<usize>")]
    pub beat: Vec<usize>,
    /// What to do or record in the game, in a line.
    #[serde(rename = "do")]
    pub what: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
struct Kept {
    /// Each beat's start; the first is 0.
    starts: Vec<u64>,
    /// The agent set the beats (`atS`).
    #[serde(default)]
    by_agent: bool,
    /// When each passing graphic shows, read once with the recipe.
    #[serde(default)]
    graphics: Vec<(u64, u64)>,
    /// The RES-2 recipe's text, made once.
    #[serde(default)]
    recipe: Option<String>,
    /// What to do, in beat order.
    #[serde(default)]
    steps: Vec<Step>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
struct Step {
    /// Beats it covers, from 1.
    beats: Vec<usize>,
    what: String,
}

/// Runs `copy`: the sheet, with beats from `atS` when given, or the steps checked and kept.
pub(super) fn copy(
    root: &Path,
    id: &str,
    args: &VideoResearchArgs,
    say: &dyn Fn(f64, &str),
    stop: &dyn Fn() -> bool,
) -> Result<Vec<Output>, String> {
    let found = research::measured(root, id, stop)?;
    let dir = research::folder(root, id)?;
    let path = dir.join(FILE);
    let lines = research::transcript(root, id)?.unwrap_or_default();
    let cuts = found.shot_starts().unwrap_or_default();
    let mut kept: Kept = crate::files::read_json(&path)?.unwrap_or_default();
    let mut changed = false;
    if !args.at_s.is_empty() {
        let asked: Vec<u64> = args
            .at_s
            .iter()
            .filter(|s| s.is_finite() && **s >= 0.0)
            .map(|s| (s * 1e6) as u64)
            .collect();
        let starts = snapped(&asked, &lines, found.duration_us);
        if starts != kept.starts || !kept.by_agent {
            kept.starts = starts;
            kept.by_agent = true;
            kept.steps.clear();
            changed = true;
        }
    } else if kept.starts.is_empty() {
        kept.starts = auto_starts(found.duration_us, &lines, &cuts, &found.chapters);
        changed = true;
    }
    if !args.steps.is_empty() {
        kept.steps = checked_steps(&args.steps, &kept.starts, found.duration_us, &lines)?;
        crate::files::save_json(&path, &kept)?;
        let list = record_list(&kept, found.duration_us);
        let notes = research::notes(root, id)?.unwrap_or_default();
        research::save_notes(root, id, &research::set_section(&notes, "copy", &list))?;
        return Ok(vec![Output::Text(format!(
            "Kept: every beat of \"{}\" has a step, in beat order (also the notes' `copy` \
             section). To make it, keep it as an idea (`idea` with `record`).\n{list}",
            found.title
        ))]);
    }
    if kept.recipe.is_none() {
        let m = measures(root, id, args, &|share, what| say(share * 0.9, what), stop)?;
        kept.graphics = m.graphics.as_ref().map(|g| g.shown()).unwrap_or_default();
        kept.recipe = Some(recipe_text(std::slice::from_ref(&m)));
        changed = true;
    }
    if changed {
        crate::files::save_json(&path, &kept)?;
    }
    say(0.92, "Taking a picture of each beat");
    let mut out = vec![Output::Text(sheet(root, &found, &kept, &lines))];
    out.extend(
        boards(root, &found, &kept.starts)?
            .into_iter()
            .map(Output::Jpeg),
    );
    if let Some(jpeg) = thumbnail(&dir) {
        out.push(Output::Jpeg(jpeg));
    }
    Ok(out)
}

/// How long a beat runs when the app splits the video: a sixteenth of it, 15 to 60 s; shorts in
/// about six.
fn beat_length(duration_us: u64) -> u64 {
    if duration_us < 90_000_000 {
        (duration_us / 6).clamp(3_000_000, 15_000_000)
    } else {
        (duration_us / 16).clamp(15_000_000, 60_000_000)
    }
}

/// Where the beats start when the agent gave none: the chapters when there are three or more
/// (long ones split), else the strongest breaks near every beat length. A break is a pause
/// between lines (up to 3 s), the end of a sentence before it and a cut with it.
fn auto_starts(duration_us: u64, lines: &[Line], cuts: &[u64], chapters: &[Chapter]) -> Vec<u64> {
    let target = beat_length(duration_us);
    let mut breaks: Vec<(u64, f64)> = lines
        .windows(2)
        .map(|w| {
            let gap = w[1].start_us.saturating_sub(w[0].end_us) as f64 / 1e6;
            let ends = w[0].text.trim_end().ends_with(['.', '?', '!', '…', '"']);
            let cut = cuts.iter().any(|&c| c.abs_diff(w[1].start_us) <= 600_000);
            (
                w[1].start_us,
                gap.min(3.0) + f64::from(u8::from(ends)) + f64::from(u8::from(cut)),
            )
        })
        .collect();
    if lines.len() < 2 {
        breaks = cuts.iter().map(|&c| (c, 1.0)).collect();
    }
    let mut marks: Vec<u64> = chapters
        .iter()
        .map(|c| c.start_us)
        .filter(|&s| s < duration_us)
        .collect();
    marks.sort_unstable();
    marks.dedup();
    if marks.len() < 3 {
        marks.clear();
    }
    if marks.first() != Some(&0) {
        marks.insert(0, 0);
    }
    marks.push(duration_us);
    let mut starts = Vec::new();
    for part in marks.windows(2) {
        starts.extend(split(part[0], part[1], target, &breaks));
    }
    starts
}

/// The starts of beats from `from` to `to`, about `target` long, at the best break near each.
fn split(from: u64, to: u64, target: u64, breaks: &[(u64, f64)]) -> Vec<u64> {
    let mut starts = vec![from];
    let mut at = from;
    while to.saturating_sub(at) > target * 3 / 2 {
        let (lo, hi) = (
            at + target * 3 / 5,
            (at + target * 8 / 5).min(to - target / 2),
        );
        let best = breaks
            .iter()
            .filter(|(t, _)| *t >= lo && *t <= hi)
            .map(|&(t, score)| {
                let off = t.abs_diff(at + target) as f64 / target as f64;
                (t, score - off)
            })
            .max_by(|a, b| a.1.total_cmp(&b.1));
        at = best.map_or(at + target, |(t, _)| t);
        starts.push(at);
    }
    starts
}

/// The agent's starts, in order, each moved to a line's start within [`SNAP_US`], beats under
/// [`MIN_BEAT_US`] joined, the first at 0.
fn snapped(asked: &[u64], lines: &[Line], duration_us: u64) -> Vec<u64> {
    let mut starts: Vec<u64> = asked
        .iter()
        .filter(|&&t| t < duration_us)
        .map(|&t| {
            lines
                .iter()
                .map(|l| l.start_us)
                .filter(|s| s.abs_diff(t) <= SNAP_US)
                .min_by_key(|s| s.abs_diff(t))
                .unwrap_or(t)
        })
        .collect();
    starts.push(0);
    starts.sort_unstable();
    let mut out: Vec<u64> = Vec::new();
    for s in starts {
        if out.last().is_none_or(|&l| s >= l + MIN_BEAT_US) {
            out.push(s);
        }
    }
    if out.len() > 1 && duration_us.saturating_sub(*out.last().unwrap()) < MIN_BEAT_US {
        out.pop();
    }
    out
}

/// Beat `i`'s span.
fn span(starts: &[u64], i: usize, duration_us: u64) -> (u64, u64) {
    (starts[i], starts.get(i + 1).copied().unwrap_or(duration_us))
}

/// The steps, each beat known, every beat covered, in beat order (by their first beat; ties in
/// the order given).
fn checked_steps(
    steps: &[StepArg],
    starts: &[u64],
    duration_us: u64,
    lines: &[Line],
) -> Result<Vec<Step>, String> {
    let n = starts.len();
    let mut out = Vec::new();
    for (i, s) in steps.iter().enumerate() {
        let what = s.what.trim();
        if what.is_empty() {
            return Err(format!("Step {} says nothing: give `do`.", i + 1));
        }
        let mut beats = s.beat.clone();
        beats.sort_unstable();
        beats.dedup();
        if beats.is_empty() {
            return Err(format!("Step {} has no `beat`.", i + 1));
        }
        if let Some(bad) = beats.iter().find(|&&b| b == 0 || b > n) {
            return Err(format!(
                "Step {} names beat {bad}; the beats are 1 to {n}.",
                i + 1
            ));
        }
        out.push(Step {
            beats,
            what: what.to_string(),
        });
    }
    let missing: Vec<usize> = (1..=n)
        .filter(|b| !out.iter().any(|s| s.beats.contains(b)))
        .collect();
    // The first few with what is said, the rest by number.
    let mut named: Vec<String> = missing
        .iter()
        .take(4)
        .map(|&b| {
            let (from, to) = span(starts, b - 1, duration_us);
            format!(
                "beat {b} ({}–{}: {})",
                short_clock(from),
                short_clock(to),
                said(lines, from, to, 10, 0)
            )
        })
        .collect();
    if missing.len() > 4 {
        named.push(format!(
            "beats {}",
            missing[4..]
                .iter()
                .map(|b| b.to_string())
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    if !missing.is_empty() {
        return Err(format!(
            "Not kept: every beat needs a step. Missing {}. A step can cover several beats \
             (`beat: [3, 4]`).",
            named.join("; ")
        ));
    }
    out.sort_by_key(|s| s.beats[0]);
    Ok(out)
}

/// The kept steps as a numbered list with each one's beats and times.
fn record_list(kept: &Kept, duration_us: u64) -> String {
    kept.steps
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let from = span(&kept.starts, s.beats[0] - 1, duration_us).0;
            let to = span(&kept.starts, *s.beats.last().unwrap() - 1, duration_us).1;
            let beats = s
                .beats
                .iter()
                .map(|b| b.to_string())
                .collect::<Vec<_>>()
                .join(", ");
            format!(
                "{}. {} (beat {beats}, {}–{})",
                i + 1,
                s.what,
                short_clock(from),
                short_clock(to)
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// What is said in `from..to`: the first `head` words, and the last `tail` after an ellipsis
/// when there are more.
fn said(lines: &[Line], from: u64, to: u64, head: usize, tail: usize) -> String {
    let words: Vec<&str> = lines
        .iter()
        .filter(|l| l.start_us >= from && l.start_us < to)
        .flat_map(|l| l.text.split_whitespace())
        .collect();
    if words.is_empty() {
        return "(nothing said)".into();
    }
    if words.len() <= head + tail {
        return format!("\"{}\"", words.join(" "));
    }
    let mut text = format!("\"{} …", words[..head].join(" "));
    if tail > 0 {
        text.push_str(&format!(" {}", words[words.len() - tail..].join(" ")));
    }
    text.push('"');
    text
}

/// The sheet: what the video is, the beats, the opening in full, the title, the recipe and how
/// to keep the steps.
fn sheet(root: &Path, found: &Research, kept: &Kept, lines: &[Line]) -> String {
    let d = found.duration_us;
    let transitions = found.transitions.as_deref().unwrap_or_default();
    let moves = found.moves.as_deref().unwrap_or_default();
    let change = found.change.as_deref().unwrap_or_default();
    let n = kept.starts.len();
    let mut out = vec![format!(
        "Copy \"{}\"{} ({}): {n} beats{}. Read the beats, the opening and the boards, then give \
         `steps` (what to do in the game, each with the `beat` or beats it covers): every beat \
         needs one. `atS` [start of each beat, s] redraws the beats if they fall wrong.",
        found.title,
        found
            .channel
            .as_deref()
            .map(|c| format!(" by {c}"))
            .unwrap_or_default(),
        short_clock(d),
        if kept.by_agent {
            ", as you set them"
        } else if found.chapters.len() >= 3 {
            " from its chapters"
        } else {
            ", split at pauses, sentence ends and cuts (a guess)"
        },
    )];
    let all: Vec<f64> = change.iter().map(|&v| f64::from(v)).collect();
    let scale = level(&all, 0.98).max(1.0);
    out.push("\nBeats:".into());
    for i in 0..n {
        let (from, to) = span(&kept.starts, i, d);
        out.push(beat_line(
            i + 1,
            from,
            to,
            transitions,
            moves,
            &kept.graphics,
            change,
            scale,
            lines,
        ));
        if let Some(c) = found.chapters.iter().find(|c| c.start_us == from) {
            out.push(format!("   Chapter: {}", c.title));
        }
        if let Some(step) = kept.steps.iter().find(|s| s.beats.contains(&(i + 1))) {
            out.push(format!("   Step: {}", step.what));
        }
    }
    let hook = HOOK_US.min(d);
    out.push(format!(
        "\nThe first {} in full. Said:\n{}\nPicture:\n{}",
        short_clock(hook),
        transcript_page(lines, 0, hook, 4_000),
        rhythm_page(transitions, moves, change, 0, hook)
    ));
    out.push(format!(
        "\nTitle and thumbnail:\n{}",
        title_lines(root, found)
    ));
    if let Some(recipe) = &kept.recipe {
        out.push(format!("\nEdit it like this (RES-2 recipe):\n{recipe}"));
    }
    if !kept.steps.is_empty() {
        out.push(format!(
            "\nWhat to do, kept:\n{}",
            record_list(kept, found.duration_us)
        ));
    }
    out.join("\n")
}

/// One beat: number, times, shots, transitions, zooms, graphics, how busy, what is said.
#[allow(clippy::too_many_arguments)]
fn beat_line(
    n: usize,
    from: u64,
    to: u64,
    transitions: &[Transition],
    moves: &[Move],
    graphics: &[(u64, u64)],
    change: &[u8],
    scale: f64,
    lines: &[Line],
) -> String {
    let inside = |t: u64| t > from && t < to;
    let shots = 1 + transitions
        .iter()
        .filter(|t| inside(t.shot_start()))
        .count();
    let mut parts = vec![format!(
        "{} shot{}",
        shots,
        if shots == 1 { "" } else { "s" }
    )];
    let fast = most_first(
        transitions
            .iter()
            .filter(|t| t.kind == Kind::Fast && inside(t.start_us))
            .filter_map(|t| t.look.and_then(|l| l.words())),
    );
    if !fast.is_empty() {
        parts.push(fast.join(", "));
    }
    let dissolves = transitions
        .iter()
        .filter(|t| t.kind == Kind::Dissolve && inside(t.start_us))
        .count();
    if dissolves > 0 {
        parts.push(format!("{dissolves} dissolve(s)"));
    }
    let zooms = moves
        .iter()
        .filter(|m| m.kind != MoveKind::Pan && m.start_us >= from && m.start_us < to)
        .count();
    if zooms > 0 {
        parts.push(format!("{zooms} zoom(s)"));
    }
    let shown = graphics
        .iter()
        .filter(|(a, _)| *a >= from && *a < to)
        .count();
    if shown > 0 {
        parts.push(format!("{shown} graphic(s)"));
    }
    let step = research::CHANGE_STEP_US;
    let (a, b) = (
        (from / step) as usize,
        (to.div_ceil(step) as usize).min(change.len()),
    );
    if a < b {
        let mean = change[a..b].iter().map(|&v| f64::from(v)).sum::<f64>() / (b - a) as f64;
        parts.push(format!(
            "busy {:.0}/9",
            (mean / scale * 9.0).clamp(0.0, 9.0)
        ));
    }
    format!(
        "{n}. {}–{} ({} s): {}. {}",
        short_clock(from),
        short_clock(to),
        (to - from) / 1_000_000,
        parts.join(", "),
        said(lines, from, to, SAID_HEAD, SAID_TAIL)
    )
}

/// Up to two boards of 24: one to three frames per beat (as many as fit), labelled
/// `beat · time`.
fn boards(root: &Path, found: &Research, starts: &[u64]) -> Result<Vec<Vec<u8>>, String> {
    let n = starts.len();
    let transitions = found.transitions.as_deref().unwrap_or_default();
    let each = (BOARD_TILES * 2 / n.max(1)).clamp(1, 3);
    let (width, height, columns) = match each {
        3 => (400, 225, 3),
        2 => (400, 225, 4),
        _ => (400, 225, 4),
    };
    let mut tiles = Vec::new();
    for i in 0..n.min(BOARD_TILES * 2 / each) {
        let (from, to) = span(starts, i, found.duration_us);
        for j in 0..each {
            let mut at = from + (to - from) * (2 * j as u64 + 1) / (2 * each as u64);
            // Not in the middle of a dissolve, flash or dip.
            if let Some(t) = transitions.iter().find(|t| {
                t.kind != Kind::Cut && at + 300_000 >= t.start_us && at <= t.end_us + 300_000
            }) {
                at = (t.end_us + 500_000)
                    .min(to.saturating_sub(100_000))
                    .max(from);
            }
            let jpeg = research::frame(root, found, at, width)?;
            let mut picture = image::load_from_memory(&jpeg)
                .map_err(|e| format!("Could not read a frame: {e}"))?
                .to_rgba8();
            if picture.height() > height {
                let w = (picture.width() as u64 * height as u64 / picture.height() as u64) as u32;
                picture = image::imageops::resize(
                    &picture,
                    w.max(1),
                    height,
                    image::imageops::FilterType::Triangle,
                );
            }
            tiles.push((format!("{} · {}", i + 1, short_clock(at)), picture));
        }
    }
    tiles
        .chunks(BOARD_TILES)
        .map(|chunk| crate::mcp::search::board_sized(chunk, height, columns))
        .collect()
}

/// The title's pattern against the channel's other titles (from a profile's latest refresh).
fn title_lines(root: &Path, found: &Research) -> String {
    let others = channel_titles(root, found);
    let marks = title_marks(&found.title);
    let mut out = vec![format!(
        "\"{}\": {}.",
        found.title,
        marks
            .iter()
            .map(|(_, shown)| shown.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    )];
    if others.len() >= 3 {
        let theirs: Vec<Vec<String>> = others
            .iter()
            .map(|(t, _)| title_marks(t).into_iter().map(|(key, _)| key).collect())
            .collect();
        let shared: Vec<String> = marks
            .iter()
            .map(|(key, _)| {
                let n = theirs.iter().filter(|keys| keys.contains(key)).count();
                format!("{key} {n}")
            })
            .collect();
        out.push(format!(
            "Of the channel's last {} titles, how many share each: {}.",
            others.len(),
            shared.join(", ")
        ));
        let mut best = others.clone();
        best.sort_by_key(|(_, v)| std::cmp::Reverse(v.unwrap_or(0)));
        out.push(format!(
            "Its most watched: {}.",
            best.iter()
                .take(5)
                .map(|(t, v)| match v {
                    Some(v) => format!("\"{t}\" ({v})"),
                    None => format!("\"{t}\""),
                })
                .collect::<Vec<_>>()
                .join("; ")
        ));
    }
    out.push(
        "The thumbnail is the last picture: say what is on it (face, words, arrows, colours) and \
         how it matches the title."
            .into(),
    );
    out.join("\n")
}

/// What a title is made of, in words the agent can copy, each as (what other titles are
/// compared by, what is shown): length, opener and ending, words in capitals, a count, quotes,
/// a trailing ellipsis, question or exclamation, first person.
fn title_marks(title: &str) -> Vec<(String, String)> {
    let mark = |key: &str| (key.to_string(), key.to_string());
    let words: Vec<&str> = title.split_whitespace().collect();
    let letters = |w: &str| -> Vec<char> { w.chars().filter(|c| c.is_alphabetic()).collect() };
    let shouted = |w: &str| {
        let l = letters(w);
        l.len() >= 2 && l.iter().all(|c| c.is_uppercase())
    };
    let mut marks = vec![(
        format!(
            "{} to {} words",
            words.len() / 3 * 3,
            words.len() / 3 * 3 + 2
        ),
        format!("{} words", words.len()),
    )];
    let caps: Vec<&str> = words.iter().copied().filter(|w| shouted(w)).collect();
    if !caps.is_empty() {
        marks.push((
            "a word in capitals".into(),
            format!("a word in capitals ({})", caps.join(", ")),
        ));
    }
    if words
        .first()
        .is_some_and(|w| *w == "I" || w.starts_with("I'") || w.starts_with("I’"))
    {
        marks.push(mark("first person"));
    }
    // A count ("33 MYTHS"), not a game's number ("GTA 6").
    let count = words.iter().enumerate().any(|(i, w)| {
        w.chars().next().is_some_and(|c| c.is_ascii_digit()) && !(i > 0 && shouted(words[i - 1]))
    });
    if count {
        marks.push(mark("a count"));
    }
    // Words in quotes, not the apostrophes of "Didn't" or "GTA 6's".
    let opens = words
        .iter()
        .position(|w| w.starts_with(['\'', '‘']) && w.chars().count() > 1);
    let single = opens.is_some_and(|i| {
        let closes = |w: &&str| {
            w.trim_end_matches(['.', '!', '?', '…', ',', ':'])
                .ends_with(['\'', '’'])
        };
        let rest: String = words[i].chars().skip(1).collect();
        closes(&rest.as_str()) || words[i + 1..].iter().any(closes)
    });
    if single || title.contains(['"', '“', '”']) {
        marks.push(mark("a quote"));
    }
    let end = title.trim_end();
    if end.ends_with("..") || end.ends_with('…') {
        marks.push(mark("ends with ..."));
    } else if end.ends_with('?') {
        marks.push(mark("a question"));
    } else if end.ends_with('!') {
        marks.push(mark("ends with !"));
    }
    let plain = |w: &[&str]| {
        w.iter()
            .map(|w| w.trim_end_matches(['.', '!', '?', '…']).to_lowercase())
            .collect::<Vec<_>>()
            .join(" ")
    };
    if words.len() >= 3 {
        marks.push(mark(&format!("opens \"{}\"", plain(&words[..2]))));
        marks.push(mark(&format!(
            "ends \"{}\"",
            plain(&words[words.len() - 3..])
        )));
    }
    marks
}

/// The channel's titles and views from the latest refresh of any profile that follows it.
fn channel_titles(root: &Path, found: &Research) -> Vec<(String, Option<u64>)> {
    let Some(name) = found.channel.as_deref() else {
        return Vec::new();
    };
    for profile in crate::tracking::list(root) {
        let (latest, _) = crate::tracking::latest_two(root, &profile.slug);
        let Some(snap) = latest else { continue };
        if let Some(c) = snap
            .channels
            .iter()
            .find(|c| c.name.eq_ignore_ascii_case(name))
        {
            return c
                .videos
                .iter()
                .filter(|v| v.id != found.id && !v.short)
                .map(|v| (v.title.clone(), v.views))
                .collect();
        }
    }
    Vec::new()
}

/// The thumbnail as a JPEG: kept in the folder, else fetched from the link in yt-dlp's info file
/// (and kept). None when there is none or it can't be fetched.
fn thumbnail(dir: &Path) -> Option<Vec<u8>> {
    let path = dir.join(THUMBNAIL);
    if let Ok(bytes) = std::fs::read(&path) {
        return Some(bytes);
    }
    let info: serde_json::Value = crate::files::load_json(&dir.join("video.info.json"))?;
    let url = info.get("thumbnail")?.as_str()?;
    if !url.starts_with("https://") {
        return None;
    }
    let bytes = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(15))
        .build()
        .ok()?
        .get(url)
        .send()
        .ok()?
        .error_for_status()
        .ok()?
        .bytes()
        .ok()?;
    let picture = image::load_from_memory(&bytes).ok()?.to_rgb8();
    let picture = if picture.width() > 1280 {
        let h = picture.height() * 1280 / picture.width();
        image::imageops::resize(&picture, 1280, h, image::imageops::FilterType::Triangle)
    } else {
        picture
    };
    let mut jpeg = Vec::new();
    picture
        .write_to(
            &mut std::io::Cursor::new(&mut jpeg),
            image::ImageFormat::Jpeg,
        )
        .ok()?;
    std::fs::write(&path, &jpeg).ok()?;
    Some(jpeg)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(from_s: f64, to_s: f64, text: &str) -> Line {
        Line {
            start_us: (from_s * 1e6) as u64,
            end_us: (to_s * 1e6) as u64,
            text: text.into(),
        }
    }

    /// A 10-minute talk: a sentence every 5 s with a short pause, and a long pause with a cut
    /// every 40 s.
    fn talk() -> (Vec<Line>, Vec<u64>) {
        let mut lines = Vec::new();
        let mut cuts = Vec::new();
        let mut t = 0.0;
        while t < 600.0 {
            let long = (t as u64) % 40 == 35;
            lines.push(line(t, t + 4.6, "Then he walks over and opens the door."));
            if long {
                cuts.push(((t + 5.0) * 1e6) as u64);
            }
            t += 5.0;
        }
        // Long pauses: end those lines early.
        for l in lines.iter_mut() {
            if (l.start_us / 1_000_000) % 40 == 35 {
                l.end_us = l.start_us + 2_000_000;
            }
        }
        (lines, cuts)
    }

    #[test]
    fn beats_fall_on_long_pauses_with_cuts() {
        let (lines, cuts) = talk();
        let starts = auto_starts(600_000_000, &lines, &cuts, &[]);
        assert_eq!(starts[0], 0);
        // 600 s / 16 = 37.5 s a beat: each start is one of the 40 s breaks.
        assert!(starts.len() >= 10 && starts.len() <= 16, "{starts:?}");
        for s in &starts[1..] {
            assert_eq!(s / 1_000_000 % 40, 0, "{s} is not on a break: {starts:?}");
        }
        // Every beat between 15 s and 90 s.
        for w in starts.windows(2) {
            let len = w[1] - w[0];
            assert!((15_000_000..=90_000_000).contains(&len), "{starts:?}");
        }
    }

    #[test]
    fn chapters_make_the_beats_and_long_ones_split() {
        let chapters: Vec<Chapter> = [0, 30, 60, 400]
            .iter()
            .map(|&s| Chapter {
                start_us: s * 1_000_000,
                title: format!("at {s}"),
            })
            .collect();
        let starts = auto_starts(600_000_000, &[], &[], &chapters);
        for c in [0, 30, 60, 400] {
            assert!(starts.contains(&(c * 1_000_000)), "{starts:?}");
        }
        // 60..400 (340 s) is split into beats of about 37.5 s.
        let inside = starts
            .iter()
            .filter(|&&s| s > 60_000_000 && s < 400_000_000)
            .count();
        assert!((6..=10).contains(&inside), "{starts:?}");
    }

    #[test]
    fn a_short_gets_beats_of_a_few_seconds() {
        let lines: Vec<Line> = (0..12)
            .map(|i| line(i as f64 * 4.0, i as f64 * 4.0 + 3.5, "Look at this."))
            .collect();
        let starts = auto_starts(48_000_000, &lines, &[], &[]);
        assert!((4..=9).contains(&starts.len()), "{starts:?}");
    }

    #[test]
    fn agent_starts_snap_to_sentences_and_join_when_close() {
        let lines = vec![
            line(0.0, 4.0, "Hi."),
            line(10.2, 14.0, "First."),
            line(31.0, 33.0, "Second."),
        ];
        let starts = snapped(
            &[9_000_000, 10_500_000, 25_000_000, 99_000_000],
            &lines,
            60_000_000,
        );
        // 9 and 10.5 both go to 10.2; 25 has no line within 3 s; 99 is past the end.
        assert_eq!(starts, vec![0, 10_200_000, 25_000_000]);
    }

    fn step(beat: &[usize], what: &str) -> StepArg {
        StepArg {
            beat: beat.to_vec(),
            what: what.into(),
        }
    }

    #[test]
    fn steps_must_cover_every_beat_and_come_back_in_beat_order() {
        let starts = vec![0, 20_000_000, 50_000_000, 80_000_000];
        let lines = vec![line(52.0, 55.0, "Now the hard part, the roof.")];
        let err = checked_steps(
            &[step(&[1], "Open"), step(&[2], "Drive")],
            &starts,
            100_000_000,
            &lines,
        )
        .unwrap_err();
        assert!(
            err.contains("beat 3 (0:50–1:20: \"Now the hard part, the roof.\")"),
            "{err}"
        );
        assert!(err.contains("beat 4"), "{err}");
        assert!(
            checked_steps(&[step(&[5], "x")], &starts, 100_000_000, &lines)
                .unwrap_err()
                .contains("1 to 4")
        );
        let ok = checked_steps(
            &[
                step(&[3, 4], "Climb to the roof and leave unseen"),
                step(&[1], "Show the base from the road"),
                step(&[2], "Drive round the back"),
            ],
            &starts,
            100_000_000,
            &lines,
        )
        .unwrap();
        let kept = Kept {
            starts,
            steps: ok,
            ..Kept::default()
        };
        assert_eq!(
            record_list(&kept, 100_000_000),
            "1. Show the base from the road (beat 1, 0:00–0:20)\n\
             2. Drive round the back (beat 2, 0:20–0:50)\n\
             3. Climb to the roof and leave unseen (beat 3, 4, 0:50–1:40)"
        );
    }

    #[test]
    fn a_title_is_read_into_marks() {
        let shown = |t: &str| -> Vec<String> { title_marks(t).into_iter().map(|m| m.1).collect() };
        let keys = |t: &str| -> Vec<String> { title_marks(t).into_iter().map(|m| m.0).collect() };
        let marks = shown("I Took Out The Secret Service Base UNDETECTED in GTA 6...");
        for m in [
            "11 words",
            "a word in capitals (UNDETECTED, GTA)",
            "first person",
            "ends with ...",
            "opens \"i took\"",
            "ends \"in gta 6\"",
        ] {
            assert!(marks.contains(&m.to_string()), "{m}: {marks:?}");
        }
        // GTA 6 is the game, not a count.
        assert!(!marks.contains(&"a count".to_string()), "{marks:?}");
        let marks = shown("Busting 33 MYTHS In GTA 6!");
        assert!(marks.contains(&"ends with !".to_string()), "{marks:?}");
        assert!(marks.contains(&"a count".to_string()), "{marks:?}");
        assert!(!marks.contains(&"first person".to_string()));
        // Apostrophes are not quotes; words in quotes are, straight or curly.
        let marks = shown("I Didn't Know GTA 6's Map Was This Big");
        assert!(!marks.contains(&"a quote".to_string()), "{marks:?}");
        assert!(marks.contains(&"first person".to_string()), "{marks:?}");
        assert!(shown("I’m Done").contains(&"first person".to_string()));
        for quoted in [
            "The 'Perfect' Heist in GTA 6",
            "The ‘Perfect’ Heist",
            "Why Is It 'So Hard'?",
            "The “Perfect” Heist",
            "The \"Perfect\" Heist",
        ] {
            assert!(shown(quoted).contains(&"a quote".to_string()), "{quoted}");
        }
        // Two dots and three, and other words in capitals, compare the same.
        let a = keys("Robbing The RICHEST NPCs in GTA 6..");
        let b = keys("I Broke EVERY LAW In GTA 6...");
        for k in ["a word in capitals", "ends with ...", "ends \"in gta 6\""] {
            assert!(
                a.contains(&k.to_string()) && b.contains(&k.to_string()),
                "{k}: {a:?} {b:?}"
            );
        }
    }

    #[test]
    fn said_shows_the_start_and_end_of_a_long_beat() {
        let lines: Vec<Line> = (0..10)
            .map(|i| {
                line(
                    i as f64,
                    i as f64 + 1.0,
                    &format!("w{i}a w{i}b w{i}c w{i}d w{i}e"),
                )
            })
            .collect();
        let s = said(&lines, 0, 10_000_000, 3, 2);
        assert_eq!(s, "\"w0a w0b w0c … w9d w9e\"");
        assert_eq!(said(&lines, 20_000_000, 30_000_000, 3, 2), "(nothing said)");
    }

    /// A 60 s video of three coloured shots (cuts at 20 s and 40 s) with a line said every
    /// 5 s, as research `three`.
    fn three_shots(root: &Path) -> Research {
        let dir = root.join("three");
        std::fs::create_dir_all(&dir).unwrap();
        let status = std::process::Command::new(crate::media::ffmpeg::ffmpeg_path().unwrap())
            .args([
                "-y",
                "-loglevel",
                "error",
                "-f",
                "lavfi",
                "-i",
                "color=c=red:s=320x180:d=20:r=10",
                "-f",
                "lavfi",
                "-i",
                "color=c=blue:s=320x180:d=20:r=10",
                "-f",
                "lavfi",
                "-i",
                "color=c=green:s=320x180:d=20:r=10",
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=440:duration=60",
                "-filter_complex",
                "[0:v][1:v][2:v]concat=n=3:v=1:a=0[v]",
                "-map",
                "[v]",
                "-map",
                "3:a",
                "-pix_fmt",
                "yuv420p",
                "-c:a",
                "aac",
            ])
            .arg(dir.join("video.mp4"))
            .status()
            .unwrap();
        assert!(status.success());
        let lines: Vec<Line> = (0..12)
            .map(|i| {
                let t = i as f64 * 5.0;
                // A long pause before each shot change.
                let end = if i % 4 == 3 { t + 2.0 } else { t + 4.6 };
                line(t, end, &format!("Line {i} is said here."))
            })
            .collect();
        crate::files::save_json(&dir.join("transcript.json"), &lines).unwrap();
        let research = Research {
            id: "three".into(),
            title: "I Broke Into The THREE Rooms in GTA 6...".into(),
            duration_us: 60_000_000,
            video: "video.mp4".into(),
            transcript: Some("test".into()),
            ..Default::default()
        };
        crate::files::save_json(&dir.join("research.json"), &research).unwrap();
        research
    }

    fn args(json: serde_json::Value) -> VideoResearchArgs {
        serde_json::from_value(json).unwrap()
    }

    #[test]
    fn copy_lays_out_the_beats_and_keeps_a_list_that_covers_them() {
        let root = tempfile::tempdir().unwrap();
        three_shots(root.path());
        let stop = || false;
        let run = |a: serde_json::Value| copy(root.path(), "three", &args(a), &|_, _| {}, &stop);
        // Beats where the agent says: the three rooms.
        let out =
            run(serde_json::json!({ "op": "copy", "id": "three", "atS": [19.5, 40.5] })).unwrap();
        let Output::Text(sheet) = &out[0] else {
            panic!()
        };
        assert!(sheet.contains("3 beats, as you set them"), "{sheet}");
        assert!(sheet.contains("1. 0:00–0:20 (20 s): 1 shot"), "{sheet}");
        assert!(sheet.contains("2. 0:20–0:40 (20 s): 1 shot"), "{sheet}");
        assert!(sheet.contains("\"Line 4 is said here."), "{sheet}");
        assert!(sheet.contains("The first 0:30 in full"), "{sheet}");
        assert!(sheet.contains("[0:25] Line 5 is said here."), "{sheet}");
        assert!(sheet.contains("Cuts at 0:20.0"), "{sheet}");
        assert!(sheet.contains("a word in capitals (THREE, GTA)"), "{sheet}");
        assert!(sheet.contains("RES-2 recipe"), "{sheet}");
        // One board, three frames a beat; no thumbnail without an info file.
        assert_eq!(out.len(), 2);
        let Output::Jpeg(board) = &out[1] else {
            panic!()
        };
        let board = image::load_from_memory(board).unwrap();
        // Three 400×225 tiles a row, a row a beat.
        assert!(
            board.width() > 3 * 390 && board.height() == 3 * 225,
            "{}×{}",
            board.width(),
            board.height()
        );
        // A list that leaves the last room out is refused, then one that covers it is kept.
        let err = run(serde_json::json!({ "op": "copy", "id": "three",
            "steps": [{ "beat": 1, "do": "Enter the red room" }, { "beat": 2, "do": "Cross the blue room" }] }))
        .unwrap_err();
        assert!(err.contains("Missing beat 3 (0:40–1:00"), "{err}");
        let out = run(serde_json::json!({ "op": "copy", "id": "three",
            "steps": [{ "beat": [2, 3], "do": "Cross the blue and green rooms" }, { "beat": 1, "do": "Enter the red room" }] }))
        .unwrap();
        let Output::Text(kept) = &out[0] else {
            panic!()
        };
        assert!(
            kept.ends_with("1. Enter the red room (beat 1, 0:00–0:20)\n2. Cross the blue and green rooms (beat 2, 3, 0:20–1:00)"),
            "{kept}"
        );
        let notes = research::notes(root.path(), "three").unwrap().unwrap();
        assert!(notes.contains("Enter the red room"), "{notes}");
        // The sheet shows each beat's step; the same beats again keep them.
        let out =
            run(serde_json::json!({ "op": "copy", "id": "three", "atS": [19.5, 40.5] })).unwrap();
        let Output::Text(sheet) = &out[0] else {
            panic!()
        };
        assert!(
            sheet.contains("   Step: Cross the blue and green rooms"),
            "{sheet}"
        );
        // Without `atS`, the kept beats stay.
        let out = run(serde_json::json!({ "op": "copy", "id": "three" })).unwrap();
        let Output::Text(sheet) = &out[0] else {
            panic!()
        };
        assert!(sheet.contains("3 beats, as you set them"), "{sheet}");
    }
}
