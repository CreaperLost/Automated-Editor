//! Where real viewers left (VIEW-1): YouTube's audience retention of a posted video, read
//! through Zernio (the same key that uploads, no Google sign-in), turned into the few places
//! where many viewers left at once and marked on the edit's timeline. Beside them are the
//! places the retention review (RET-2) guessed, so the user sees which guesses were right.
//!
//! The rules with numbers live here: what counts as a drop, how many are shown, how near a
//! guess must be to count as the same place. The curve is kept in the project's `publish`
//! folder, so the marks show without asking YouTube again.
use super::zernio;
use crate::ai::retention::LeavePoint;
use crate::project::revision::EditDocument;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::Path;

const CURVES: &str = "viewers.json";
const GUESSES: &str = "retention-guess.json";
/// Fewer points than this is no curve to read drops from.
const MIN_POINTS: usize = 10;
/// The last part of a video, where everyone leaves (the end screen), is never a drop.
const END_RATIO: f64 = 0.95;
/// A drop is measured over about this much of the video.
const WINDOW_US: u64 = 5_000_000;
/// The most points a window spans (a long video's points are far apart).
const MAX_WINDOW_POINTS: usize = 5;
/// A drop loses at least this share of the viewers.
const MIN_FALL: f64 = 0.03;
/// ...and falls this many times faster than the video's usual pace.
const FASTER: f64 = 2.5;
pub const MAX_DROPS: usize = 5;
/// A guess this near a real drop is the same place.
const MATCH_PAD_US: u64 = 5_000_000;
/// A curve read this recently is used again rather than asking YouTube.
const FRESH_SECS: i64 = 3600;
const WORDS: usize = 12;

/// One point of YouTube's curve.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Point {
    /// How far into the video, 0 to 1.
    pub at: f64,
    /// The share of views still watching (above 1 where people watch again).
    pub watching: f64,
    /// Against videos of the same length: 0 worst, 0.5 the middle, 1 best.
    pub relative: f64,
}

/// A posted video's retention, as YouTube gave it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Curve {
    pub youtube_id: String,
    pub account: String,
    #[serde(default)]
    pub title: String,
    pub duration_us: u64,
    pub fetched_at: DateTime<Utc>,
    #[serde(default)]
    pub points: Vec<Point>,
    /// The upload's file, when it went out from here.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    /// YouTube's own words when it gave no curve.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// Zernio's answer as a curve.
pub fn parse(reply: &Value, account: &str, now: DateTime<Utc>) -> Result<Curve, String> {
    let youtube_id = reply["videoId"]
        .as_str()
        .ok_or("Zernio answered without the video")?
        .to_string();
    let mut points: Vec<Point> = reply["retentionCurve"]
        .as_array()
        .map(|all| {
            all.iter()
                .filter_map(|p| {
                    Some(Point {
                        at: p["elapsedVideoTimeRatio"].as_f64()?,
                        watching: p["audienceWatchRatio"].as_f64()?,
                        relative: p["relativeRetentionPerformance"].as_f64().unwrap_or(0.5),
                    })
                })
                .filter(|p| p.at.is_finite() && p.watching.is_finite() && p.at <= 1.0)
                .collect()
        })
        .unwrap_or_default();
    points.sort_by(|a, b| a.at.total_cmp(&b.at));
    let note = points.is_empty().then(|| {
        "YouTube has no retention for it yet: it needs more views, and it comes 2 or 3 days \
             after posting"
            .to_string()
    });
    Ok(Curve {
        youtube_id,
        account: account.into(),
        title: reply["title"].as_str().unwrap_or_default().into(),
        duration_us: reply["durationSeconds"].as_u64().unwrap_or(0) * 1_000_000,
        fetched_at: now,
        points,
        file: None,
        note,
    })
}

/// A place where many viewers left at once, in the posted video's own time.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Drop {
    pub start_us: u64,
    pub end_us: u64,
    /// The share still watching before and after.
    pub from: f64,
    pub to: f64,
}

impl Drop {
    pub fn left(&self) -> f64 {
        self.from - self.to
    }
}

/// The places where the curve falls much faster than the video's usual pace, worst first: at
/// most [`MAX_DROPS`], never at the very end.
pub fn drops(curve: &Curve) -> Vec<Drop> {
    let points: Vec<Point> = curve
        .points
        .iter()
        .copied()
        .filter(|p| p.at <= END_RATIO)
        .collect();
    if points.len() < MIN_POINTS || curve.duration_us == 0 {
        return Vec::new();
    }
    let time = |p: &Point| (p.at * curve.duration_us as f64).round() as u64;
    let span_us = time(&points[points.len() - 1]).saturating_sub(time(&points[0]));
    let step_us = (span_us / (points.len() as u64 - 1)).max(1);
    let k = (WINDOW_US.div_ceil(step_us) as usize).clamp(1, MAX_WINDOW_POINTS);
    let mut falls: Vec<f64> = points
        .windows(2)
        .map(|w| w[0].watching - w[1].watching)
        .collect();
    falls.sort_by(f64::total_cmp);
    let usual = falls[falls.len() / 2].max(0.0);
    let least = MIN_FALL.max(FASTER * usual * k as f64);
    let mut found: Vec<(usize, usize, f64)> = (0..points.len().saturating_sub(k))
        .map(|i| (i, i + k, points[i].watching - points[i + k].watching))
        .filter(|(_, _, fall)| *fall >= least)
        .collect();
    found.sort_by(|a, b| b.2.total_cmp(&a.2).then(a.0.cmp(&b.0)));
    let mut kept: Vec<(usize, usize)> = Vec::new();
    let step = |i: usize| points[i].watching - points[i + 1].watching;
    let steep = least / k as f64;
    for (mut from, mut to, _) in found {
        if kept.len() == MAX_DROPS {
            break;
        }
        // Only the steep part of the window: the mark is where they left.
        while to - from > 1 && step(from) < steep {
            from += 1;
        }
        while to - from > 1 && step(to - 1) < steep {
            to -= 1;
        }
        if kept.iter().any(|&(a, b)| from < b && a < to) {
            continue;
        }
        kept.push((from, to));
    }
    kept.into_iter()
        .map(|(a, b)| Drop {
            start_us: time(&points[a]),
            end_us: time(&points[b]),
            from: points[a].watching,
            to: points[b].watching,
        })
        .collect()
}

/// How the whole video held viewers against videos of its length, in a few words.
pub fn against_similar(curve: &Curve) -> Option<&'static str> {
    if curve.points.is_empty() {
        return None;
    }
    let mean = curve.points.iter().map(|p| p.relative).sum::<f64>() / curve.points.len() as f64;
    Some(if mean >= 0.6 {
        "better than most videos of its length"
    } else if mean <= 0.4 {
        "worse than most videos of its length"
    } else {
        "about as well as videos of its length"
    })
}

/// The kept curves, by YouTube id.
pub fn curves(root: &Path) -> BTreeMap<String, Curve> {
    crate::files::read_json(&super::dir(root).join(CURVES))
        .ok()
        .flatten()
        .unwrap_or_default()
}

pub fn save_curve(root: &Path, curve: &Curve) -> Result<(), String> {
    let mut all = curves(root);
    all.insert(curve.youtube_id.clone(), curve.clone());
    crate::files::save_json(&super::dir(root).join(CURVES), &all)
}

/// The newest curve read.
pub fn latest(root: &Path) -> Option<Curve> {
    curves(root).into_values().max_by_key(|c| c.fetched_at)
}

/// A place the retention review guessed, anchored in its recording's time so it can be found
/// again after the edit changes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Guess {
    pub kind: String,
    pub why: String,
    pub words: String,
    /// In the edit it was made on.
    pub start_us: u64,
    pub end_us: u64,
    pub revision: u64,
    /// The recording its words are from, and their time there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub media: Option<String>,
    #[serde(default)]
    pub source_us: u64,
    #[serde(default)]
    pub source_end_us: u64,
}

/// The review's places as guesses, each anchored to the line it starts and ends on.
pub fn guesses_of(
    points: &[LeavePoint],
    lines: &[crate::ai::chapters::Line],
    revision: u64,
) -> Vec<Guess> {
    points
        .iter()
        .map(|p| {
            let first = lines.iter().find(|l| l.edited_end_us > p.start_us);
            let last = lines
                .iter()
                .rev()
                .find(|l| l.edited_us < p.end_us && Some(&l.media) == first.map(|f| &f.media));
            Guess {
                kind: p.kind.label().into(),
                why: p.why.clone(),
                words: p.words.clone(),
                start_us: p.start_us,
                end_us: p.end_us,
                revision,
                media: first.map(|l| l.media.clone()),
                source_us: first
                    .map_or(0, |l| l.source_us + p.start_us.saturating_sub(l.edited_us)),
                source_end_us: last.map_or(0, |l| l.source_end_us),
            }
        })
        .collect()
}

/// The last review's guesses; a new review replaces them.
pub fn save_guesses(root: &Path, guesses: &[Guess]) -> Result<(), String> {
    crate::files::save_json(&super::dir(root).join(GUESSES), &guesses)
}

pub fn guesses(root: &Path) -> Vec<Guess> {
    crate::files::read_json(&super::dir(root).join(GUESSES))
        .ok()
        .flatten()
        .unwrap_or_default()
}

/// Where a guess is in the edit now, if its words still play.
pub fn guess_now(guess: &Guess, now: &EditDocument) -> Option<(u64, u64)> {
    if guess.revision == now.revision {
        return Some((guess.start_us, guess.end_us));
    }
    let media = guess.media.as_deref()?;
    now.asset(media)?;
    let clock = now.asset_clock(media);
    let start = clock.source_to_edited_us(guess.source_us)?;
    let end = clock
        .source_to_edited_us(guess.source_end_us)
        .unwrap_or(start)
        .max(start);
    Some((start, end))
}

/// A real drop where it plays in the edit now.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Mark {
    pub start_us: u64,
    pub end_us: u64,
    /// In the posted video.
    pub video_start_us: u64,
    pub video_end_us: u64,
    /// Of every viewer: how many left here, and how many watched before and after.
    pub left_percent: u32,
    pub from_percent: u32,
    pub to_percent: u32,
    pub words: String,
    /// The review's guess at the same place, when it made one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub guessed: Option<String>,
}

/// A guess where it is in the edit now.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GuessMark {
    pub start_us: u64,
    pub end_us: u64,
    pub kind: String,
    pub why: String,
    pub words: String,
    /// Whether real viewers left there; none before a curve is read.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub right: Option<bool>,
}

/// The posted video's drops and the guesses, for the timeline and the agent.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ViewersView {
    /// The video that is read, or would be: its YouTube id and title.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub youtube_id: Option<String>,
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fetched_at: Option<String>,
    pub marks: Vec<Mark>,
    pub guesses: Vec<GuessMark>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub against_similar: Option<String>,
    /// Why there are no marks, or why they may be off.
    pub notes: Vec<String>,
}

fn percent(share: f64) -> u32 {
    (share * 100.0).round().max(0.0) as u32
}

fn near(a: (u64, u64), b: (u64, u64)) -> bool {
    a.0 < b.1 + MATCH_PAD_US && b.0 < a.1 + MATCH_PAD_US
}

/// The view of `curve` on the edit now: `to_now` moves a time of the posted video to the edit
/// now, `words` gives what is said in a stretch of the edit now, and `guesses` are where the
/// review's guesses are now.
pub fn view(
    curve: Option<&Curve>,
    to_now: &dyn Fn(u64) -> u64,
    words: &dyn Fn(u64, u64) -> String,
    guesses: Vec<GuessMark>,
) -> ViewersView {
    let mut out = ViewersView {
        guesses,
        ..Default::default()
    };
    let Some(curve) = curve else {
        return out;
    };
    out.youtube_id = Some(curve.youtube_id.clone());
    out.title = curve.title.clone();
    out.fetched_at = Some(curve.fetched_at.format("%Y-%m-%d %H:%M UTC").to_string());
    out.against_similar = against_similar(curve).map(str::to_string);
    out.notes.extend(curve.note.clone());
    let found = drops(curve);
    if found.is_empty() && curve.note.is_none() {
        out.notes
            .push("No place stands out: viewers left at an even pace".into());
    }
    for d in &found {
        let (start, end) = (to_now(d.start_us), to_now(d.end_us));
        let (start, end) = (start.min(end), start.max(end));
        let guessed = out
            .guesses
            .iter()
            .find(|g| near((g.start_us, g.end_us), (start, end)))
            .map(|g| g.kind.clone());
        out.marks.push(Mark {
            start_us: start,
            end_us: end,
            video_start_us: d.start_us,
            video_end_us: d.end_us,
            left_percent: percent(d.left()),
            from_percent: percent(d.from),
            to_percent: percent(d.to),
            words: words(start, end),
            guessed,
        });
    }
    // Only where the curve reaches: past its end nobody can say.
    let reach = curve
        .points
        .iter()
        .map(|p| p.at)
        .fold(0.0, f64::max)
        .min(END_RATIO);
    let reach_us = to_now((reach * curve.duration_us as f64) as u64);
    if !found.is_empty() || curve.note.is_none() {
        for g in &mut out.guesses {
            if g.start_us <= reach_us {
                g.right = Some(
                    out.marks
                        .iter()
                        .any(|m| near((g.start_us, g.end_us), (m.start_us, m.end_us))),
                );
            }
        }
    }
    out
}

/// The view in words, one line a place, for the agent.
pub fn text(view: &ViewersView) -> String {
    use crate::export::changes::clock;
    let mut out = Vec::new();
    match &view.youtube_id {
        Some(id) => out.push(format!(
            "\"{}\" ({id}), read {}{}.",
            view.title,
            view.fetched_at.as_deref().unwrap_or("never"),
            view.against_similar
                .as_deref()
                .map_or(String::new(), |s| format!("; it held viewers {s}"))
        )),
        None => out.push("No posted video read yet.".into()),
    }
    for m in &view.marks {
        out.push(format!(
            "- {}% left at {}-{} ({}% to {}% still watching){}{}. {}",
            m.left_percent,
            clock(m.start_us),
            clock(m.end_us),
            m.from_percent,
            m.to_percent,
            if (m.video_start_us, m.video_end_us) != (m.start_us, m.end_us) {
                format!(", {} in the posted video", clock(m.video_start_us))
            } else {
                String::new()
            },
            if m.words.is_empty() {
                String::new()
            } else {
                format!(": \"{}\"", m.words)
            },
            match &m.guessed {
                Some(kind) => format!("The review guessed it ({kind})."),
                None => "The review did not guess it.".into(),
            }
        ));
    }
    for g in view.guesses.iter().filter(|g| g.right == Some(false)) {
        out.push(format!(
            "- The review guessed {}-{} ({}), but viewers stayed.",
            clock(g.start_us),
            clock(g.end_us),
            g.kind
        ));
    }
    if view.youtube_id.is_none() && !view.guesses.is_empty() {
        out.push(format!(
            "{} guess{} from the retention review on the timeline.",
            view.guesses.len(),
            if view.guesses.len() == 1 { "" } else { "es" }
        ));
    }
    for note in &view.notes {
        out.push(format!("{note}."));
    }
    out.join("\n")
}

/// Whether `curve` was read so recently that YouTube needn't be asked again.
pub fn fresh(curve: &Curve, now: DateTime<Utc>) -> bool {
    (now - curve.fetched_at).num_seconds() < FRESH_SECS
}

/// Asks Zernio for the video's retention.
pub fn fetch(
    client: &zernio::Client,
    account: &str,
    youtube_id: &str,
    now: DateTime<Utc>,
) -> Result<Curve, String> {
    let reply = client.retention(account, youtube_id)?;
    parse(&reply, account, now)
}

/// Words of `lines` that play in edited `[a, b)`, at most a few.
pub fn words_in(lines: &[crate::ai::chapters::Line], a: u64, b: u64) -> String {
    let words: Vec<&str> = lines
        .iter()
        .filter(|l| l.edited_us < b.max(a + 1) && l.edited_end_us > a)
        .flat_map(|l| l.text.split_whitespace())
        .collect();
    let mut out = words
        .iter()
        .take(WORDS)
        .copied()
        .collect::<Vec<_>>()
        .join(" ");
    if words.len() > WORDS {
        out.push_str(" …");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn at() -> DateTime<Utc> {
        "2026-12-28T12:00:00Z".parse().unwrap()
    }

    /// A 100 s video: an even fall, a big drop at 40-42 s and a smaller one at 70 s.
    fn reply() -> Value {
        let points: Vec<Value> = (1..=100)
            .map(|i| {
                let t = i as f64 / 100.0;
                let mut w = 1.0 - 0.002 * i as f64;
                if i > 40 {
                    w -= 0.15;
                }
                if i > 70 {
                    w -= 0.06;
                }
                json!({
                    "elapsedVideoTimeRatio": t,
                    "audienceWatchRatio": w,
                    "relativeRetentionPerformance": 0.3,
                    "startedWatching": 0, "stoppedWatching": 0, "totalSegmentImpressions": 0
                })
            })
            .collect();
        json!({
            "success": true, "videoId": "abcdefghijk", "title": "Install guide",
            "durationSeconds": 100, "retentionCurve": points,
            "segmentMetricsAvailable": false
        })
    }

    #[test]
    fn the_two_planted_drops_are_found_worst_first() {
        let curve = parse(&reply(), "acc", at()).unwrap();
        let found = drops(&curve);
        assert_eq!(found.len(), 2, "{found:?}");
        assert!(found[0].start_us <= 41_000_000 && found[0].end_us >= 41_000_000);
        assert!((found[0].left() - 0.15).abs() < 0.03, "{found:?}");
        assert!(found[1].start_us <= 71_000_000 && found[1].end_us >= 71_000_000);
        assert_eq!(
            against_similar(&curve),
            Some("worse than most videos of its length")
        );
    }

    #[test]
    fn an_even_fall_and_the_end_screen_are_no_drop() {
        let mut r = reply();
        let points: Vec<Value> = (1..=100)
            .map(|i| {
                let t = i as f64 / 100.0;
                // Everyone leaves at the end screen.
                let w = if i > 96 { 0.1 } else { 1.0 - 0.004 * i as f64 };
                json!({ "elapsedVideoTimeRatio": t, "audienceWatchRatio": w,
                        "relativeRetentionPerformance": 0.5 })
            })
            .collect();
        r["retentionCurve"] = json!(points);
        let curve = parse(&r, "acc", at()).unwrap();
        assert!(drops(&curve).is_empty());
        let shown = view(Some(&curve), &|t| t, &|_, _| String::new(), vec![]);
        assert!(shown.notes[0].contains("even pace"), "{:?}", shown.notes);
    }

    #[test]
    fn an_empty_curve_says_why_and_judges_no_guess() {
        let r = json!({ "videoId": "abcdefghijk", "durationSeconds": 55, "retentionCurve": [] });
        let curve = parse(&r, "acc", at()).unwrap();
        assert!(curve.note.as_deref().unwrap().contains("more views"));
        let guess = GuessMark {
            start_us: 0,
            end_us: 5_000_000,
            kind: "slow opening".into(),
            why: String::new(),
            words: String::new(),
            right: None,
        };
        let shown = view(Some(&curve), &|t| t, &|_, _| String::new(), vec![guess]);
        assert!(shown.marks.is_empty());
        assert_eq!(shown.guesses[0].right, None);
        assert!(text(&shown).contains("more views"));
    }

    #[test]
    fn a_guess_near_a_drop_was_right_and_one_far_away_was_not() {
        let curve = parse(&reply(), "acc", at()).unwrap();
        let guess = |a: u64, kind: &str| GuessMark {
            start_us: a,
            end_us: a + 4_000_000,
            kind: kind.into(),
            why: String::new(),
            words: String::new(),
            right: None,
        };
        // The edit now plays the posted video 2 s later (something was put in at the start).
        let shown = view(
            Some(&curve),
            &|t| t + 2_000_000,
            &|_, _| "the long install step".into(),
            vec![guess(38_000_000, "still"), guess(10_000_000, "tangent")],
        );
        assert_eq!(shown.marks[0].guessed.as_deref(), Some("still"));
        assert_eq!(
            shown.marks[0].video_start_us + 2_000_000,
            shown.marks[0].start_us
        );
        assert_eq!(shown.marks[1].guessed, None);
        assert_eq!(shown.guesses[0].right, Some(true));
        assert_eq!(shown.guesses[1].right, Some(false));
        let said = text(&shown);
        assert!(said.contains("% left at 0:4"), "{said}");
        assert!(said.contains("\"the long install step\""), "{said}");
        assert!(said.contains("The review guessed it (still)"), "{said}");
        assert!(said.contains("but viewers stayed"), "{said}");
    }

    #[test]
    fn curves_are_kept_by_video_and_the_newest_is_shown() {
        let dir = tempfile::tempdir().unwrap();
        let mut a = parse(&reply(), "acc", at()).unwrap();
        save_curve(dir.path(), &a).unwrap();
        a.youtube_id = "zzzzzzzzzzz".into();
        a.fetched_at = at() + chrono::Duration::hours(1);
        save_curve(dir.path(), &a).unwrap();
        assert_eq!(curves(dir.path()).len(), 2);
        assert_eq!(latest(dir.path()).unwrap().youtube_id, "zzzzzzzzzzz");
        assert!(fresh(&a, at() + chrono::Duration::minutes(90)));
        assert!(!fresh(&a, at() + chrono::Duration::hours(3)));
    }

    /// Live: `VIEW_ACCOUNT=<zernio account> VIEW_VIDEO=<youtube id> cargo test --lib
    /// viewers_live -- --ignored --nocapture` (free; needs ZERNIO_API_KEY).
    #[test]
    #[ignore]
    fn viewers_live() {
        let key = std::env::var("ZERNIO_API_KEY").unwrap();
        let web = zernio::Web::new(key).unwrap();
        let client = zernio::Client { http: &web };
        let curve = fetch(
            &client,
            &std::env::var("VIEW_ACCOUNT").unwrap(),
            &std::env::var("VIEW_VIDEO").unwrap(),
            Utc::now(),
        )
        .unwrap();
        let shown = view(Some(&curve), &|t| t, &|_, _| String::new(), vec![]);
        println!("{} points\n{}", curve.points.len(), text(&shown));
    }
}
