//! Visuals (FCL-6): the graphics on a production's timeline, checked as the explainer's
//! storyboard gate checked its parts. The agent places graphics with `graphic_add` at the
//! narration's words (`atWord`, `actionWord`); this reads what is there and says what fails:
//! a stretch with nothing on screen, too long without a visual change (1.5 times the genre's
//! longest shot, 12 s for the explainer, or twice the copied style's average shot, FCL-14), a
//! shot under half the genre's shortest, a shot by a maker the genre doesn't list, a card that
//! needs more time to read than it shows, the same kind twice in a row, a graphic that starts
//! between words, too few kinds in a long video. `fill` starts the first graphic at 0:00 and
//! stretches each to meet the next, so the picture never drops to the background.
use super::Format;
use serde::{Deserialize, Serialize};
use std::path::Path;

/// The shortest hold a style's pace may ask for.
const MIN_HOLD_US: u64 = 2_000_000;

/// How long a picture may hold (FCL-14): about twice the average shot of the video the preset's
/// graphics were read from (its playbook's research, RES-8), else the genre's pace ([`super::shots::hold_us`]:
/// 12 s for the explainer). With where it came from.
pub fn hold_for(preset: &crate::preset::Preset, genre: &super::genre::Genre) -> (u64, String) {
    let measured = preset.playbook.from.as_deref().and_then(|id| {
        let found = crate::video_research::load(&crate::video_research::root(), id).ok()?;
        Some((hold_from_spans(&found.shot_spans()?)?, found.title))
    });
    match measured {
        Some((hold, title)) => (
            hold,
            format!(
                "twice the average shot of \"{title}\", the preset {}'s reference",
                preset.name
            ),
        ),
        None => (
            super::shots::hold_us(genre),
            format!("1.5 times this genre's longest shot of {} s", genre.pace[1]),
        ),
    }
}

/// Twice the average shot of `spans`, at least [`MIN_HOLD_US`]; none without shots.
fn hold_from_spans(spans: &[(u64, u64)]) -> Option<u64> {
    if spans.is_empty() {
        return None;
    }
    let total: u64 = spans.iter().map(|(a, b)| b.saturating_sub(*a)).sum();
    Some((2 * total / spans.len() as u64).max(MIN_HOLD_US))
}
/// Reading speed: about three words a second.
pub const WORDS_PER_SECOND: f64 = 3.0;
/// A stretch shorter than this with nothing on screen is a seam, not a gap.
const SEAM_US: u64 = 400_000;
/// The video's first frame is its own: empty for longer than about a frame is a gap.
const OPENING_US: u64 = 40_000;
/// A graphic starts on a word when it starts this close to one.
const ON_WORD_US: u64 = 300_000;
/// A long video uses at least this many kinds.
const LONG_KINDS: usize = 6;
/// Variables that aren't read as words on screen.
const NOT_READ: [&str; 6] = [
    "emphasis",
    "highlight",
    "unit",
    "source",
    "picture",
    "depth",
];

/// A graphic on the timeline, as the check sees it.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Beat {
    pub asset_id: String,
    pub clip_id: String,
    pub name: String,
    /// The template it was made from; none for a graphic of the agent's own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub template: Option<String>,
    pub start_us: u64,
    pub end_us: u64,
    /// When its action lands, on the timeline.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cue_us: Option<u64>,
    /// Words it shows.
    pub words: usize,
    /// The narration under it, its first words.
    #[serde(default)]
    pub said: String,
    /// Its source tag is still the template's example, which credits someone else (GAP-039).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub example_source: bool,
    /// A picture part with no picture in it yet.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub no_picture: bool,
    /// The pictures brought in from outside the library, and where each came from (FCL-6).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pictures: Vec<String>,
}

/// `faceless/beats.json`: the visuals stage's file.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Visuals {
    pub beats: Vec<Beat>,
    pub duration_us: u64,
    /// What blocks the stage.
    pub errors: Vec<String>,
    /// What is worth a look.
    pub notes: Vec<String>,
    pub at: String,
}

pub fn path(root: &Path) -> std::path::PathBuf {
    root.join(super::DIR).join("beats.json")
}

pub fn load(root: &Path) -> Option<Visuals> {
    crate::files::load_json(&path(root))
}

pub fn save(root: &Path, visuals: &Visuals) -> Result<(), String> {
    crate::files::save_json(&path(root), visuals)
}

fn clock(us: u64) -> String {
    let s = us / 1_000_000;
    format!("{}:{:02}.{}", s / 60, s % 60, (us % 1_000_000) / 100_000)
}

/// The graphics on the video's timeline, in order of start.
pub fn gather(document: &crate::project::revision::EditDocument, root: &Path) -> Vec<Beat> {
    let mut beats: Vec<Beat> = document
        .sequence
        .clips()
        .filter(|(track, _)| track.kind == crate::sequence::TrackKind::Video && !track.hidden)
        .filter_map(|(_, clip)| {
            let asset = document.asset(&clip.asset)?;
            if !asset.is_graphic() {
                return None;
            }
            let dir = crate::graphics::folder(root, &asset.id);
            let source = crate::graphics::read_source(&dir).ok();
            let declared = crate::graphics::declarations(&dir).unwrap_or_default();
            let value = |id: &str| {
                source
                    .as_ref()
                    .and_then(|s| s.variables.get(id).cloned())
                    .or_else(|| {
                        declared
                            .iter()
                            .find(|d| d.id == id)
                            .map(|d| d.default.clone())
                    })
            };
            let words = declared
                .iter()
                .filter(|d| d.kind == "string" && !NOT_READ.contains(&d.id.as_str()))
                .filter_map(|d| value(&d.id))
                .filter_map(|v| v.as_str().map(|s| s.replace('|', " ")))
                .map(|s| s.split_whitespace().count())
                .sum();
            let cue_us = declared
                .iter()
                .any(|d| d.id == "cue")
                .then(|| value("cue").and_then(|v| v.as_f64()))
                .flatten()
                .filter(|s| s.is_finite() && *s >= 0.0)
                .map(|s| clip.start_us + (s * 1e6) as u64)
                .filter(|&at| at < clip.end_us());
            let example_source = declared.iter().find(|d| d.id == "source").is_some_and(|d| {
                let shown = value("source");
                shown.as_ref() == Some(&d.default)
                    && shown
                        .as_ref()
                        .and_then(|v| v.as_str())
                        .is_some_and(|s| !s.trim().is_empty())
            });
            let no_picture = declared
                .iter()
                .any(|d| d.id == crate::graphics::pictures::VARIABLE)
                && value(crate::graphics::pictures::VARIABLE)
                    .and_then(|v| v.as_str().map(|s| s.trim().to_string()))
                    .is_none_or(|file| file.is_empty() || !dir.join(&file).is_file());
            let pictures = crate::graphics::pictures::recorded(&dir)
                .iter()
                .map(|p| p.line())
                .collect();
            Some(Beat {
                asset_id: asset.id.clone(),
                clip_id: clip.id.clone(),
                name: asset.name.clone(),
                template: source.and_then(|s| s.template),
                start_us: clip.start_us,
                end_us: clip.end_us(),
                cue_us,
                words,
                said: String::new(),
                example_source,
                no_picture,
                pictures,
            })
        })
        .collect();
    beats.sort_by_key(|b| (b.start_us, b.end_us));
    beats
}

/// The narration under each beat, its first words.
pub fn caption(beats: &mut [Beat], words: &[(u64, String)]) {
    for beat in beats {
        let said: Vec<&str> = words
            .iter()
            .filter(|(t, _)| (beat.start_us..beat.end_us).contains(t))
            .map(|(_, w)| w.as_str())
            .take(10)
            .collect();
        beat.said = said.join(" ");
    }
}

/// The first graphic when it starts after 0:00, so the video would open on an empty frame:
/// `(asset id, clip id, start)`. The narration's lead-in (an opening sound before the first
/// word) is where this comes from.
pub fn late_opening(beats: &[Beat]) -> Option<(String, String, u64)> {
    let first = beats.iter().min_by_key(|b| (b.start_us, b.end_us))?;
    (first.start_us > 0).then(|| {
        (
            first.asset_id.clone(),
            first.clip_id.clone(),
            first.start_us,
        )
    })
}

/// The beats that are shots, in order: not inside an earlier one (an overlay on a layer above).
fn shots(beats: &[Beat]) -> Vec<&Beat> {
    beats
        .iter()
        .enumerate()
        .filter(|(i, b)| {
            !beats[..*i]
                .iter()
                .any(|o| o.start_us <= b.start_us && o.end_us >= b.end_us)
        })
        .map(|(_, b)| b)
        .collect()
}

/// Each graphic's new end so it meets the next one (and the last the end of the video):
/// `(clip id, end)` for those that fall short.
pub fn fills(beats: &[Beat], duration_us: u64) -> Vec<(String, u64)> {
    // A graphic inside another (on a layer above it) is left as it is.
    let main = shots(beats);
    let mut out = Vec::new();
    for (i, beat) in main.iter().enumerate() {
        let next = main.get(i + 1).map_or(duration_us, |b| b.start_us);
        if beat.end_us < next {
            out.push((beat.clip_id.clone(), next));
        }
    }
    out
}

/// How a new take of the narration lines up with the old one: `(old time, new time)` pairs,
/// both rising, from 0:00 through each word both takes say in the same order to each take's
/// end. `old`/`new`: each take's words with their start times; `*_len`: each take's length.
/// Words only one take says (a rewritten scene) are passed over and fall between their
/// neighbours.
pub fn narration_map(
    old: &[(u64, String)],
    old_len: u64,
    new: &[(u64, String)],
    new_len: u64,
) -> Vec<(u64, u64)> {
    let key = |w: &str| -> String {
        w.chars()
            .filter(|c| c.is_alphanumeric())
            .flat_map(char::to_lowercase)
            .collect()
    };
    let a: Vec<String> = old.iter().map(|(_, w)| key(w)).collect();
    let b: Vec<String> = new.iter().map(|(_, w)| key(w)).collect();
    // Longest common run of words, filled from the end so it reads forward.
    let (n, m) = (a.len(), b.len());
    let mut table = vec![0u32; (n + 1) * (m + 1)];
    let at = |i: usize, j: usize| i * (m + 1) + j;
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            table[at(i, j)] = if !a[i].is_empty() && a[i] == b[j] {
                table[at(i + 1, j + 1)] + 1
            } else {
                table[at(i + 1, j)].max(table[at(i, j + 1)])
            };
        }
    }
    let mut pairs = vec![(0, 0)];
    let (mut i, mut j) = (0, 0);
    while i < n && j < m {
        if !a[i].is_empty() && a[i] == b[j] {
            let (o, w) = (old[i].0, new[j].0);
            let last = *pairs.last().expect("starts with 0:00");
            if o > last.0 && w > last.1 {
                pairs.push((o, w));
            }
            i += 1;
            j += 1;
        } else if table[at(i + 1, j)] >= table[at(i, j + 1)] {
            i += 1;
        } else {
            j += 1;
        }
    }
    let last = *pairs.last().expect("starts with 0:00");
    if old_len > last.0 && new_len > last.1 {
        pairs.push((old_len, new_len));
    }
    pairs
}

/// Where a moment of the old take falls in the new one (`pairs` from [`narration_map`]):
/// between two matched words in proportion, after the last by the same distance.
pub fn map_time(pairs: &[(u64, u64)], at: u64) -> u64 {
    let after = pairs.partition_point(|&(o, _)| o <= at);
    match (after.checked_sub(1).map(|i| pairs[i]), pairs.get(after)) {
        (Some((o0, n0)), Some(&(o1, n1))) => {
            let f = (at - o0) as f64 / (o1 - o0) as f64;
            n0 + (f * (n1 - n0) as f64).round() as u64
        }
        (Some((o0, n0)), None) => n0 + (at - o0),
        _ => at,
    }
}

/// What blocks the visuals (errors) and what is worth a look (notes). `words`: the narration's
/// words with their times on the timeline.
pub fn judge(
    beats: &[Beat],
    words: &[(u64, String)],
    duration_us: u64,
    format: Format,
    hold: (u64, &str),
    genre: &super::genre::Genre,
) -> (Vec<String>, Vec<String>) {
    let mut errors = Vec::new();
    let mut notes = Vec::new();
    if beats.is_empty() {
        errors.push("No graphics on the timeline yet: place them with `graphic_add` at the narration's words.".into());
        return (errors, notes);
    }
    // Nothing on screen.
    let mut cursor = 0;
    let mut gaps = Vec::new();
    for beat in beats {
        let seam = if cursor == 0 { OPENING_US } else { SEAM_US };
        if beat.start_us > cursor + seam {
            gaps.push((cursor, beat.start_us));
        }
        cursor = cursor.max(beat.end_us);
    }
    if duration_us > cursor + SEAM_US {
        gaps.push((cursor, duration_us));
    }
    for (a, b) in &gaps {
        if *a == 0 {
            errors.push(format!(
                "The video opens on an empty frame until {} ({:.2} s): start the first graphic at 0:00 (`fill: true` does, keeping its action on its word).",
                clock(*b),
                *b as f64 / 1e6
            ));
            continue;
        }
        errors.push(format!(
            "Nothing on screen from {} to {} ({:.1} s): start a graphic there or stretch the one before (`fill: true`).",
            clock(*a),
            clock(*b),
            (b - a) as f64 / 1e6
        ));
    }
    // Visual changes: each start and each action.
    let mut changes: Vec<u64> = beats
        .iter()
        .flat_map(|b| std::iter::once(b.start_us).chain(b.cue_us))
        .collect();
    changes.push(duration_us);
    changes.sort_unstable();
    changes.dedup();
    let mut last = 0;
    for &at in &changes {
        if at > last + hold.0 {
            notes.push(format!(
                "No visual change for {:.0} s from {} to {} (at most {:.0} s: {}): add a beat, or an action word (`actionWord`) inside.",
                (at - last) as f64 / 1e6,
                clock(last),
                clock(at),
                hold.0 as f64 / 1e6,
                hold.1
            ));
        }
        last = at;
    }
    for beat in beats.iter().filter(|b| b.example_source) {
        errors.push(format!(
            "\"{}\" at {} still shows its template's example source tag: set `source` to where this comes from, or \"\" for none.",
            beat.name,
            clock(beat.start_us)
        ));
    }
    for beat in beats.iter().filter(|b| b.no_picture) {
        errors.push(format!(
            "\"{}\" at {} has no picture yet: `library` `kind: image` `use` (a library picture or a `file`) or `draw` into it.",
            beat.name,
            clock(beat.start_us)
        ));
    }
    for beat in beats {
        let shown = (beat.end_us - beat.start_us) as f64 / 1e6;
        let needed = beat.words as f64 / WORDS_PER_SECOND;
        if needed > shown + 0.5 {
            notes.push(format!(
                "\"{}\" at {} shows {} words for {shown:.1} s; reading them takes about {needed:.0} s: cut words or hold it longer.",
                beat.name,
                clock(beat.start_us),
                beat.words
            ));
        }
        let on_word = beat.start_us < ON_WORD_US
            || words
                .iter()
                .any(|(t, _)| t.abs_diff(beat.start_us) <= ON_WORD_US);
        // A shot maker's shot that follows the one before is a cut inside its scene (`op: shots`
        // places them back to back): it needs no word of its own.
        let cut = super::shots::maker_of(beat.template.as_deref()) != "graphics"
            && beats.iter().any(|o| {
                o.end_us.abs_diff(beat.start_us) <= ON_WORD_US && o.start_us < beat.start_us
            });
        if !on_word && !cut {
            notes.push(format!(
                "\"{}\" starts at {} between words: anchor it on the word it shows (`atWord`).",
                beat.name,
                clock(beat.start_us)
            ));
        }
    }
    // The genre's shots: long enough, by its makers. A graphic inside another is an overlay.
    let shortest = super::shots::shortest_us(genre);
    for (i, beat) in beats.iter().enumerate() {
        if beats[..i]
            .iter()
            .any(|o| o.start_us <= beat.start_us && o.end_us >= beat.end_us)
        {
            continue;
        }
        if beat.end_us - beat.start_us < shortest {
            notes.push(format!(
                "\"{}\" at {} holds {:.1} s; this genre's shots run {} to {} s.",
                beat.name,
                clock(beat.start_us),
                (beat.end_us - beat.start_us) as f64 / 1e6,
                genre.pace[0],
                genre.pace[1]
            ));
        }
        let maker = super::shots::maker_of(beat.template.as_deref());
        if !genre.shot_makers.iter().any(|m| m == maker) {
            notes.push(format!(
                "\"{}\" at {} is a {maker} shot; this genre's shots are made by {}.",
                beat.name,
                clock(beat.start_us),
                genre.shot_makers.join(", ")
            ));
        }
    }
    // The same kind in a row: once a run of shots (an overlay is not one).
    let main = shots(beats);
    let mut i = 0;
    while i < main.len() {
        let kind = main[i].template.as_deref();
        let run = main[i..]
            .iter()
            .take_while(|b| b.template.as_deref() == kind)
            .count();
        // Another kind is only worth asking for where the genre has one: the graphics have many
        // templates, a stickman genre only its figures.
        let maker = super::shots::maker_of(kind);
        let other = maker == "graphics" || genre.shot_makers.iter().any(|m| m != maker);
        if let Some(a) = kind.filter(|a| *a != "blank" && run > 1 && other) {
            let count = match run {
                2 => "Two".to_string(),
                3 => "Three".to_string(),
                n => n.to_string(),
            };
            notes.push(format!(
                "{count} {a} graphics in a row at {}: use another kind unless the same one explains better.",
                clock(main[i + 1].start_us)
            ));
        }
        i += run;
    }
    let mut kinds: Vec<&str> = beats
        .iter()
        .map(|b| b.template.as_deref().unwrap_or(b.name.as_str()))
        .collect();
    kinds.sort_unstable();
    kinds.dedup();
    if format == Format::Long
        && kinds.len() < LONG_KINDS
        && genre.shot_makers.iter().any(|m| m == "graphics")
    {
        notes.push(format!(
            "A long video uses at least {LONG_KINDS} kinds of graphic; this one has {}.",
            kinds.len()
        ));
    }
    (errors, notes)
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::faceless::genre::Genre;

    const RULE: (u64, &str) = (12_000_000, "12 s");

    /// FCL-14's acceptance: a style copied from a video of 4 s shots flags a 10 s still; the
    /// App style (no reference) does not.
    #[test]
    fn a_fast_style_flags_a_still_the_app_style_keeps() {
        let shots: Vec<(u64, u64)> = (0..10)
            .map(|i| (i * 4_000_000, (i + 1) * 4_000_000))
            .collect();
        assert_eq!(hold_from_spans(&shots), Some(8_000_000));
        assert_eq!(hold_from_spans(&[(0, 500_000)]), Some(MIN_HOLD_US));
        assert_eq!(hold_from_spans(&[]), None);
        let app = hold_for(&crate::preset::Preset::default(), &Genre::default());
        assert_eq!(app.0, 12_000_000, "{}", app.1);
        // One 10 s still, then a second graphic to the end.
        let beats = vec![
            Beat {
                start_us: 0,
                end_us: 10_000_000,
                ..Default::default()
            },
            Beat {
                start_us: 10_000_000,
                end_us: 14_000_000,
                ..Default::default()
            },
        ];
        let words = words(&[0, 10]);
        let fast = judge(
            &beats,
            &words,
            14_000_000,
            Format::Short,
            (8_000_000, "the copied style"),
            &Genre::default(),
        );
        assert!(
            fast.1
                .iter()
                .any(|n| n.starts_with("No visual change for 10 s from 0:00")
                    && n.contains("at most 8 s: the copied style")),
            "{:?}",
            fast.1
        );
        let (_, notes) = judge(
            &beats,
            &words,
            14_000_000,
            Format::Short,
            (app.0, &app.1),
            &Genre::default(),
        );
        assert!(
            !notes.iter().any(|n| n.starts_with("No visual change")),
            "{notes:?}"
        );
    }

    fn beat(id: &str, template: &str, start: u64, end: u64) -> Beat {
        Beat {
            asset_id: id.into(),
            clip_id: format!("c-{id}"),
            name: id.into(),
            template: Some(template.into()),
            start_us: start * 1_000_000,
            end_us: end * 1_000_000,
            ..Default::default()
        }
    }

    fn words(at: &[u64]) -> Vec<(u64, String)> {
        at.iter()
            .map(|&s| (s * 1_000_000, "word".to_string()))
            .collect()
    }

    fn said(text: &str, from_s: f64, gap_s: f64) -> Vec<(u64, String)> {
        text.split_whitespace()
            .enumerate()
            .map(|(i, w)| (((from_s + i as f64 * gap_s) * 1e6) as u64, w.to_string()))
            .collect()
    }

    #[test]
    fn a_new_take_lines_up_on_the_words_both_say() {
        // The second sentence is rewritten; the first and last are read again more slowly.
        let mut old = said("One robot. Then it walked.", 0.5, 0.5);
        old.extend(said("It works.", 5.0, 0.5));
        let mut new = said("one robot, then it walked", 0.5, 0.6);
        new.extend(said("Nothing else changed here at all.", 4.0, 0.5));
        new.extend(said("It works.", 8.0, 0.5));
        let pairs = narration_map(&old, 6_000_000, &new, 9_000_000);
        let s = |x: f64| (x * 1e6) as u64;
        assert_eq!(
            pairs,
            vec![
                (0, 0),
                (s(0.5), s(0.5)),
                (s(1.0), s(1.1)),
                (s(1.5), s(1.7)),
                (s(2.0), s(2.3)),
                (s(2.5), s(2.9)),
                (s(5.0), s(8.0)),
                (s(5.5), s(8.5)),
                (s(6.0), s(9.0)),
            ]
        );
        // On a word, between words, after the end.
        assert_eq!(map_time(&pairs, s(2.0)), s(2.3));
        assert_eq!(map_time(&pairs, s(3.75)), s(5.45));
        assert_eq!(map_time(&pairs, s(7.0)), s(10.0));
        assert_eq!(map_time(&pairs, 0), 0, "a graphic at 0:00 stays there");
        // Nothing in common: only the ends line up.
        let none = narration_map(
            &said("a b", 0.0, 1.0),
            4_000_000,
            &said("c d", 0.0, 1.0),
            2_000_000,
        );
        assert_eq!(none, vec![(0, 0), (4_000_000, 2_000_000)]);
        assert_eq!(map_time(&none, 2_000_000), 1_000_000);
    }

    #[test]
    fn gaps_block_and_long_holds_repeats_and_reading_are_noted() {
        let mut beats = vec![
            beat("a", "headline", 0, 5),
            beat("b", "quote", 8, 30),
            beat("c", "quote", 30, 40),
        ];
        beats[1].words = 90;
        let (errors, notes) = judge(
            &beats,
            &words(&[0, 8, 30]),
            44_000_000,
            Format::Long,
            RULE,
            &Genre::default(),
        );
        assert_eq!(errors.len(), 2, "{errors:?}");
        assert!(errors[0].contains("0:05.0 to 0:08.0"), "{errors:?}");
        assert!(errors[1].contains("0:40.0 to 0:44.0"), "{errors:?}");
        let all = notes.join("\n");
        assert!(all.contains("No visual change for 22 s"), "{all}");
        assert!(all.contains("90 words"), "{all}");
        assert!(all.contains("Two quote graphics in a row"), "{all}");
        assert!(all.contains("at least 6 kinds"), "{all}");
        // An action inside the long hold is a change; a short needs fewer kinds.
        beats[1].cue_us = Some(19_000_000);
        let (_, notes) = judge(
            &beats,
            &words(&[0, 8, 30]),
            44_000_000,
            Format::Short,
            RULE,
            &Genre::default(),
        );
        assert!(!notes.join("\n").contains("for 22 s"), "{notes:?}");
        assert!(!notes.join("\n").contains("kinds"));
    }

    /// A run of one kind is said once, in a dialogue genre as in any; an overlay between two
    /// shots doesn't break the run or make one.
    #[test]
    fn the_same_kind_in_a_row_is_noted_once_a_run() {
        use crate::faceless::genre::{ScriptKind, Story, Voices};
        let dialogue = Genre {
            story: Story::Fiction,
            script: ScriptKind::Lines,
            voices: Voices::Cast,
            ..Genre::default()
        };
        let in_a_row = |beats: &[Beat]| -> Vec<String> {
            let end = beats.iter().map(|b| b.end_us).max().unwrap();
            let (_, notes) = judge(
                beats,
                &words(&[0, 6, 12, 18]),
                end,
                Format::Short,
                RULE,
                &dialogue,
            );
            notes
                .into_iter()
                .filter(|n| n.contains("in a row"))
                .collect()
        };
        let two = in_a_row(&[beat("a", "key-point", 0, 6), beat("b", "key-point", 6, 12)]);
        assert_eq!(
            two,
            ["Two key-point graphics in a row at 0:06.0: use another kind unless the same one explains better."]
        );
        let three = in_a_row(&[
            beat("a", "key-point", 0, 6),
            beat("b", "key-point", 6, 12),
            beat("c", "key-point", 12, 18),
            beat("d", "quote", 18, 24),
        ]);
        assert_eq!(three.len(), 1, "{three:?}");
        assert!(three[0].starts_with("Three key-point graphics in a row at 0:06.0"));
        // A key-point over the first is an overlay: still one note, for the two shots.
        let over = in_a_row(&[
            beat("a", "key-point", 0, 6),
            beat("o", "key-point", 2, 4),
            beat("b", "key-point", 6, 12),
        ]);
        assert_eq!(over.len(), 1, "{over:?}");
        assert!(over[0].starts_with("Two key-point graphics in a row at 0:06.0"));
    }

    /// GEN-5 dogfood: a stickman genre's figures in a row are its shots, not a lack of variety;
    /// a cut between two of them needs no word; a long one isn't asked for six kinds.
    #[test]
    fn a_stickman_genres_shots_in_a_row_are_not_noted() {
        let stickman = crate::faceless::stickman::TEMPLATE;
        let genre = Genre {
            shot_makers: vec!["stickman".into()],
            pace: [2.0, 4.0],
            ..Genre::default()
        };
        let beats = vec![
            beat("a", stickman, 0, 3),
            beat("b", stickman, 3, 6),
            beat("c", stickman, 6, 9),
        ];
        let at = words(&[0, 6]);
        for format in [Format::Short, Format::Long] {
            let (_, notes) = judge(&beats, &at, 9_000_000, format, RULE, &genre);
            let all = notes.join("\n");
            assert!(!all.contains("in a row"), "{all}");
            assert!(!all.contains("between words"), "{all}");
            assert!(!all.contains("kinds of graphic"), "{all}");
        }
        // Where the genre has another maker, the run is still noted, and a lone shot off its
        // word still is.
        let both = Genre {
            shot_makers: vec!["stickman".into(), "still".into()],
            ..genre.clone()
        };
        let gap = vec![beat("a", stickman, 0, 3), beat("b", stickman, 4, 6)];
        let (_, notes) = judge(&gap, &at, 6_000_000, Format::Short, RULE, &both);
        let all = notes.join("\n");
        assert!(all.contains("Two stickman graphics in a row"), "{all}");
        assert!(
            all.contains("\"b\" starts at 0:04.0 between words"),
            "{all}"
        );
    }

    /// GEN-3: the hold, the shortest shot and the makers come from the genre.
    #[test]
    fn the_genres_pace_and_makers_are_checked() {
        let beats = vec![
            beat("a", "bars", 0, 7),
            beat("b", "picture", 7, 8),
            beat("c", "picture", 8, 12),
        ];
        let quick = Genre {
            shot_makers: vec!["still".into()],
            pace: [3.0, 4.0],
            ..Genre::default()
        };
        let hold = hold_for(&crate::preset::Preset::default(), &quick);
        assert_eq!(hold.0, 6_000_000);
        let at = words(&[0, 7, 8]);
        let (_, notes) = judge(
            &beats,
            &at,
            12_000_000,
            Format::Short,
            (hold.0, &hold.1),
            &quick,
        );
        let all = notes.join("\n");
        assert!(
            all.contains("No visual change for 7 s") && all.contains("longest shot of 4 s"),
            "{all}"
        );
        assert!(
            all.contains("\"b\" at 0:07.0 holds 1.0 s; this genre's shots run 3 to 4 s"),
            "{all}"
        );
        assert!(
            all.contains(
                "\"a\" at 0:00.0 is a graphics shot; this genre's shots are made by still"
            ),
            "{all}"
        );
        // The explainer: 12 s, 2.5 s, both makers.
        let (_, notes) = judge(
            &beats,
            &at,
            12_000_000,
            Format::Short,
            RULE,
            &Genre::default(),
        );
        let all = notes.join("\n");
        assert!(
            !all.contains("No visual change") && !all.contains("made by"),
            "{all}"
        );
        assert!(
            all.contains("holds 1.0 s; this genre's shots run 5 to 8 s"),
            "{all}"
        );
    }

    #[test]
    fn an_example_source_tag_blocks() {
        let mut beats = vec![beat("a", "quote", 0, 6)];
        beats[0].example_source = true;
        let (errors, _) = judge(
            &beats,
            &words(&[0]),
            6_000_000,
            Format::Short,
            RULE,
            &Genre::default(),
        );
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert!(errors[0].contains("example source tag"), "{errors:?}");
    }

    #[test]
    fn a_picture_part_with_no_picture_blocks() {
        let mut beats = vec![beat("a", "picture", 0, 6)];
        beats[0].no_picture = true;
        let (errors, _) = judge(
            &beats,
            &words(&[0]),
            6_000_000,
            Format::Short,
            RULE,
            &Genre::default(),
        );
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert!(errors[0].contains("no picture yet"), "{errors:?}");
    }

    #[test]
    fn a_graphic_between_words_is_noted() {
        let beats = vec![beat("a", "headline", 0, 6), beat("b", "bars", 6, 12)];
        let (errors, notes) = judge(
            &beats,
            &words(&[0, 2]),
            12_000_000,
            Format::Short,
            RULE,
            &Genre::default(),
        );
        assert!(errors.is_empty());
        assert!(
            notes.iter().any(|n| n.contains("between words")),
            "{notes:?}"
        );
    }

    #[test]
    fn an_opening_before_the_first_graphic_blocks_even_when_short() {
        // The narration's lead-in: the first word, and the first graphic, at 0.34 s.
        let mut beats = vec![beat("a", "headline", 0, 6), beat("b", "bars", 6, 12)];
        beats[0].start_us = 340_000;
        let (errors, _) = judge(
            &beats,
            &words(&[0, 6]),
            12_000_000,
            Format::Short,
            RULE,
            &Genre::default(),
        );
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert!(
            errors[0].contains("opens on an empty frame until 0:00.3"),
            "{errors:?}"
        );
        assert_eq!(
            late_opening(&beats),
            Some(("a".to_string(), "c-a".to_string(), 340_000))
        );
        beats[0].start_us = 0;
        assert_eq!(late_opening(&beats), None);
        let (errors, _) = judge(
            &beats,
            &words(&[0, 6]),
            12_000_000,
            Format::Short,
            RULE,
            &Genre::default(),
        );
        assert!(errors.is_empty(), "{errors:?}");
    }

    #[test]
    fn fill_stretches_each_graphic_to_the_next() {
        let beats = vec![
            beat("a", "headline", 0, 5),
            beat("b", "quote", 8, 20),
            // On a layer above, inside b: left alone, and b still meets c.
            beat("tag", "blank", 10, 12),
            beat("c", "bars", 24, 30),
        ];
        let fills = fills(&beats, 40_000_000);
        assert_eq!(
            fills,
            [
                ("c-a".to_string(), 8_000_000),
                ("c-b".to_string(), 24_000_000),
                ("c-c".to_string(), 40_000_000),
            ]
        );
    }
}
