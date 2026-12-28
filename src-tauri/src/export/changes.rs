//! What changed in the edit since the last video export (DLV-6), each change at its time in
//! the edited video as it is now, so the user checks only those spots instead of watching the
//! whole video again.
//!
//! A finished video export keeps the edit it was made from (`exported-edit.json.gz`, the
//! newest one only). The list compares that edit with the edit now, part by part: cuts and
//! what was put back (with the words they took out), graphics and other clips added, removed,
//! moved or changed, layout sections, zooms, screen effects, chapters, muted moments, caption
//! words corrected since (the export keeps the words its captions showed), then the settings
//! that change the whole video.
use crate::project::revision::EditDocument;
use crate::sequence::{AssetKind, Clip};
use crate::timeline::TimelineMapper;
use serde::{Deserialize, Serialize};
use std::io::{Read, Write};
use std::path::Path;

pub const FILE: &str = "exported-edit.json.gz";
/// A change shorter than this (rounding between clips) is not one.
const MIN_US: u64 = 40_000;
/// The longest list; the rest are counted.
const MAX_CHANGES: usize = 200;
/// Words quoted from a cut.
const MAX_WORDS: usize = 12;
/// More caption words changed than this in one sound: one line for all of them (it was
/// transcribed again), not one per word.
const MAX_WORD_FIXES: usize = 10;

/// The words captions showed, by sound key: each word's id and text.
pub type CaptionWords =
    std::collections::BTreeMap<String, std::collections::BTreeMap<String, String>>;

/// The words of `transcripts` (by sound key), as captions show them.
pub fn caption_words<'a>(
    transcripts: impl IntoIterator<Item = (&'a String, &'a crate::transcript::Transcript)>,
) -> CaptionWords {
    transcripts
        .into_iter()
        .map(|(key, transcript)| {
            let words = transcript
                .words
                .iter()
                .filter(|w| w.kind == crate::transcript::WordKind::Word)
                .map(|w| (w.id.clone(), w.text.trim().to_string()))
                .collect();
            (key.clone(), words)
        })
        .collect()
}

/// The edit a video export was made from.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Exported {
    pub job_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub finished_at: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_path: Option<String>,
    pub document: EditDocument,
    /// The words its captions showed (none when captions were off).
    #[serde(default, skip_serializing_if = "CaptionWords::is_empty")]
    pub caption_words: CaptionWords,
}

/// Keeps the edit of the video export that just finished, in place of the one before.
pub fn save(root: &Path, exported: &Exported) -> Result<(), String> {
    let json = serde_json::to_vec(exported).map_err(|e| e.to_string())?;
    let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    encoder.write_all(&json).map_err(|e| e.to_string())?;
    let packed = encoder.finish().map_err(|e| e.to_string())?;
    crate::files::write_atomic(&root.join(FILE), &packed)
}

/// The edit of the last video export, if one was kept.
pub fn load(root: &Path) -> Option<Exported> {
    let file = std::fs::File::open(root.join(FILE)).ok()?;
    let mut json = Vec::new();
    flate2::read::GzDecoder::new(file)
        .take(crate::project::revision::MAX_EDIT_BYTES * 2)
        .read_to_end(&mut json)
        .ok()?;
    serde_json::from_slice(&json).ok()
}

/// One change, at its time in the edited video now.
#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Change {
    /// Where to look; none for a setting that changes the whole video.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub at_us: Option<u64>,
    /// Where it ends, for a change that lasts (a clip, a section, a zoom).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub end_us: Option<u64>,
    /// `cut`, `restored`, `graphic`, `clip`, `layout`, `zoom`, `effect`, `chapter`, `mute`,
    /// `caption` or `setting`.
    pub kind: &'static str,
    pub text: String,
}

/// The list the Export page and the agent read.
#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ChangesView {
    /// No video export has kept its edit yet: nothing to compare with.
    pub none_yet: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub job_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub finished_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub output_path: Option<String>,
    /// In time order; the whole-video settings last.
    pub changes: Vec<Change>,
    /// Changes left off the list.
    pub more: usize,
}

impl ChangesView {
    pub fn none_yet() -> Self {
        Self {
            none_yet: true,
            job_id: None,
            finished_at: None,
            output_path: None,
            changes: Vec::new(),
            more: 0,
        }
    }

    /// The list as one line per change, for the agent.
    pub fn as_text(&self) -> String {
        if self.none_yet {
            return "No video export has been made since this list started: nothing to \
                compare with."
                .into();
        }
        let when = self
            .finished_at
            .as_deref()
            .map(|t| format!(" ({t})"))
            .unwrap_or_default();
        if self.changes.is_empty() {
            return format!("Nothing changed in the edit since the last video export{when}.");
        }
        let mut out =
            format!("Changed since the last video export{when}, at times in the edit now:");
        for change in &self.changes {
            out.push_str("\n- ");
            match (change.at_us, change.end_us) {
                (Some(a), Some(b)) => out.push_str(&format!("{}-{} ", clock(a), clock(b))),
                (Some(a), None) => out.push_str(&format!("{} ", clock(a))),
                _ => out.push_str("whole video: "),
            }
            out.push_str(&change.text);
        }
        if self.more > 0 {
            out.push_str(&format!("\n- and {} more", self.more));
        }
        out
    }
}

/// `1:05.3`, or `1:02:05.3` past an hour.
pub fn clock(us: u64) -> String {
    let tenths = (us + 50_000) / 100_000;
    let (h, m, s) = (tenths / 36_000, tenths / 600 % 60, tenths % 600);
    if h > 0 {
        format!("{h}:{m:02}:{:02}.{}", s / 10, s % 10)
    } else {
        format!("{m}:{:02}.{}", s / 10, s % 10)
    }
}

fn seconds(us: u64) -> String {
    format!("{:.1} s", us as f64 / 1e6)
}

/// The list for `exported` against the edit `now`. `words(asset, a, b)` gives the words spoken
/// in that stretch of the asset's own time, for quoting cuts; `transcripts` (by sound key) are
/// the words captions show now.
pub fn view(
    exported: Exported,
    now: &EditDocument,
    words: &dyn Fn(&str, u64, u64) -> Vec<String>,
    transcripts: &[(String, crate::transcript::Transcript)],
) -> ChangesView {
    let mut changes = between(&exported.document, now, words);
    if exported.document.captions.enabled && now.captions.enabled {
        changes.extend(caption_fixes(&exported.caption_words, transcripts, now));
        // Stable: the whole-video settings stay last, in their order.
        changes.sort_by_key(|c| (c.at_us.is_none(), c.at_us.unwrap_or(0)));
    }
    let more = changes.len().saturating_sub(MAX_CHANGES);
    changes.truncate(MAX_CHANGES);
    ChangesView {
        none_yet: false,
        job_id: Some(exported.job_id),
        finished_at: exported.finished_at,
        output_path: exported.output_path,
        changes,
        more,
    }
}

/// Caption words whose text changed since `was` (a transcript fix), each where it plays now;
/// words cut out since are left to the cut. Many in one sound (transcribed again) are one
/// whole-video line.
fn caption_fixes(
    was: &CaptionWords,
    now: &[(String, crate::transcript::Transcript)],
    document: &EditDocument,
) -> Vec<Change> {
    let mut out = Vec::new();
    for (key, transcript) in now {
        let Some(old) = was.get(key) else { continue };
        let Ok(clock) = document.transcript_clock(key) else {
            continue;
        };
        let fixes: Vec<Change> = transcript
            .words
            .iter()
            .filter(|w| w.kind == crate::transcript::WordKind::Word)
            .filter_map(|w| {
                let text = w.text.trim();
                let before = old.get(&w.id).map(String::as_str);
                if before == Some(text) {
                    return None;
                }
                let at = clock.source_to_edited_us(w.source_start_us)?;
                let text = match before {
                    Some(before) => {
                        format!("Caption \u{201c}{before}\u{201d} \u{2192} \u{201c}{text}\u{201d}")
                    }
                    None => format!("Caption word \u{201c}{text}\u{201d} added"),
                };
                Some(Change {
                    at_us: Some(at),
                    end_us: None,
                    kind: "caption",
                    text,
                })
            })
            .collect();
        if fixes.len() > MAX_WORD_FIXES {
            out.push(Change {
                at_us: None,
                end_us: None,
                kind: "setting",
                text: format!("Captions: {} words read differently", fixes.len()),
            });
        } else {
            out.extend(fixes);
        }
    }
    out
}

/// Every change from `was` to `now`: timed ones in time order, then the whole-video settings.
pub fn between(
    was: &EditDocument,
    now: &EditDocument,
    words: &dyn Fn(&str, u64, u64) -> Vec<String>,
) -> Vec<Change> {
    let mut out = Vec::new();
    cuts(was, now, words, &mut out);
    clips(was, now, &mut out);
    anchored(was, now, &mut out);
    out.sort_by_key(|c| (c.at_us.is_none(), c.at_us.unwrap_or(0)));
    out.extend(settings(was, now));
    out
}

/// The non-gap parts of a clock, merged, in source order.
fn kept(clock: &TimelineMapper) -> Vec<(u64, u64)> {
    let mut ranges: Vec<(u64, u64)> = clock
        .intervals()
        .iter()
        .filter(|i| i.is_recording() && i.end_us > i.start_us)
        .map(|i| (i.start_us, i.end_us))
        .collect();
    ranges.sort();
    let mut merged: Vec<(u64, u64)> = Vec::new();
    for (a, b) in ranges {
        match merged.last_mut() {
            Some(last) if a <= last.1 => last.1 = last.1.max(b),
            _ => merged.push((a, b)),
        }
    }
    merged
}

/// `a` without `b`; both merged and in order.
fn minus(a: &[(u64, u64)], b: &[(u64, u64)]) -> Vec<(u64, u64)> {
    let mut out = Vec::new();
    for &(mut start, end) in a {
        for &(x, y) in b {
            if y <= start || x >= end {
                continue;
            }
            if x > start {
                out.push((start, x));
            }
            start = start.max(y);
            if start >= end {
                break;
            }
        }
        if start < end {
            out.push((start, end));
        }
    }
    out.retain(|(a, b)| b - a >= MIN_US);
    out
}

/// Where source time `source_us` plays on `clock`, or where it would have been: the next
/// moment that still plays, else the end.
fn landing(clock: &TimelineMapper, source_us: u64) -> u64 {
    if let Some(at) = clock.source_to_edited_us(source_us) {
        return at;
    }
    let mut acc = 0u64;
    let mut best: Option<(u64, u64)> = None;
    for interval in clock.intervals() {
        if interval.is_recording()
            && interval.start_us >= source_us
            && best.is_none_or(|(start, _)| interval.start_us < start)
        {
            best = Some((interval.start_us, acc));
        }
        acc += interval.duration_us();
    }
    best.map_or(acc, |(_, at)| at)
}

/// Where time `old_us` of the exported video plays now: through the recording or video
/// playing there, else as it was (capped at the end).
pub(crate) fn old_to_now(was: &EditDocument, now: &EditDocument, old_us: u64) -> u64 {
    for asset in was.assets.iter().filter(|a| plays_through(a.kind)) {
        if let Some(source) = was.asset_clock(&asset.id).edited_to_source_us(old_us) {
            if now.asset(&asset.id).is_some() {
                return landing(&now.asset_clock(&asset.id), source);
            }
        }
    }
    old_us.min(now.duration_us())
}

/// Media whose own time plays through its clips, so cuts take time out of it: recordings,
/// videos and sounds. Graphics and images are clips placed on the timeline.
fn plays_through(kind: AssetKind) -> bool {
    matches!(
        kind,
        AssetKind::Recording | AssetKind::Video | AssetKind::Audio
    )
}

/// Recordings, videos and sounds: what was cut and what was put back. A cut through the
/// screen and the voice at once is one cut.
fn cuts(
    was: &EditDocument,
    now: &EditDocument,
    words: &dyn Fn(&str, u64, u64) -> Vec<String>,
    out: &mut Vec<Change>,
) {
    let mut found: Vec<(Change, u64, bool)> = Vec::new();
    let mut keep = |change: Change, len: u64, spoken: bool| {
        let same = found.iter_mut().find(|(c, l, _)| {
            c.kind == change.kind
                && c.at_us.unwrap_or(0).abs_diff(change.at_us.unwrap_or(0)) <= MIN_US
                && l.abs_diff(len) <= MIN_US
        });
        match same {
            // The one with the words says more.
            Some(entry) if spoken && !entry.2 => *entry = (change, len, spoken),
            Some(_) => {}
            None => found.push((change, len, spoken)),
        }
    };
    for asset in now
        .assets
        .iter()
        .chain(was.assets.iter().filter(|a| now.asset(&a.id).is_none()))
        .filter(|a| plays_through(a.kind))
    {
        let old_clock = was.asset_clock(&asset.id);
        let new_clock = now.asset_clock(&asset.id);
        let (old, new) = (kept(&old_clock), kept(&new_clock));
        let in_both = !old.is_empty() && !new.is_empty();
        for (a, b) in minus(&old, &new) {
            let spoken = words(&asset.id, a, b);
            let mut text = format!("Cut {}", seconds(b - a));
            if !in_both {
                text.push_str(&format!(" of {}", asset.name));
            }
            if !spoken.is_empty() {
                let quoted = spoken.iter().take(MAX_WORDS).cloned().collect::<Vec<_>>();
                let tail = if spoken.len() > MAX_WORDS { " …" } else { "" };
                text.push_str(&format!(": \u{201c}{}{tail}\u{201d}", quoted.join(" ")));
            }
            let at = if new.is_empty() {
                let old_at = old_clock.source_to_edited_us(a).unwrap_or(0);
                old_to_now(was, now, old_at)
            } else {
                landing(&new_clock, a)
            };
            let spoke = !spoken.is_empty();
            let change = Change {
                at_us: Some(at),
                end_us: None,
                kind: "cut",
                text,
            };
            keep(change, b - a, spoke);
        }
        for (a, b) in minus(&new, &old) {
            let spans = new_clock.source_range_to_edited(a, b);
            let Some(&(start, _)) = spans.first() else {
                continue;
            };
            let end = spans.iter().map(|s| s.1).max().unwrap_or(start);
            let text = if in_both {
                format!("Put back {}", seconds(b - a))
            } else {
                format!("Added {}, {}", asset.name, seconds(b - a))
            };
            let change = Change {
                at_us: Some(start),
                end_us: Some(end),
                kind: "restored",
                text,
            };
            keep(change, b - a, false);
        }
    }
    out.extend(found.into_iter().map(|(change, _, _)| change));
}

/// Graphics and images: clips added, removed, moved or resized, and graphics whose
/// files changed.
fn clips(was: &EditDocument, now: &EditDocument, out: &mut Vec<Change>) {
    let items = |doc: &EditDocument| -> Vec<Clip> {
        doc.sequence
            .clips()
            .map(|(_, c)| c)
            .filter(|c| doc.asset(&c.asset).is_some_and(|a| !plays_through(a.kind)))
            .cloned()
            .collect()
    };
    let (old, new) = (items(was), items(now));
    let name = |doc: &EditDocument, clip: &Clip| {
        let asset = doc.asset(&clip.asset);
        let what = match asset.map(|a| a.kind) {
            Some(AssetKind::Graphic) => "graphic",
            Some(AssetKind::Image) => "image",
            _ => "sound",
        };
        let named = asset.map(|a| a.name.as_str()).unwrap_or(&clip.asset);
        (
            format!("{what} \u{201c}{named}\u{201d}"),
            asset.is_some_and(|a| a.is_graphic()),
        )
    };
    let kind = |graphic: bool| if graphic { "graphic" } else { "clip" };
    for clip in &new {
        let (named, graphic) = name(now, clip);
        let span = (Some(clip.start_us), Some(clip.end_us()));
        let text = match old.iter().find(|o| o.id == clip.id) {
            None => format!("Added {named}"),
            Some(o) if o.duration_us != clip.duration_us || o.in_us != clip.in_us => {
                format!("Resized {named}")
            }
            // A clip later than a cut moves with it: that is not a move.
            Some(o) if old_to_now(was, now, o.start_us).abs_diff(clip.start_us) > MIN_US => {
                format!("Moved {named}")
            }
            Some(o) if o.mix != clip.mix || o.speed != clip.speed || o.fit != clip.fit => {
                format!("Changed {named}")
            }
            Some(_) if graphic && graphic_changed(was, now, &clip.asset) => {
                format!("Changed {named}")
            }
            Some(_) => continue,
        };
        out.push(Change {
            at_us: span.0,
            end_us: span.1,
            kind: kind(graphic),
            text,
        });
    }
    for clip in old.iter().filter(|o| !new.iter().any(|n| n.id == o.id)) {
        let (named, graphic) = name(was, clip);
        out.push(Change {
            at_us: Some(old_to_now(was, now, clip.start_us)),
            end_us: None,
            kind: kind(graphic),
            text: format!("Removed {named}"),
        });
    }
}

/// A graphic's composition or files differ.
fn graphic_changed(was: &EditDocument, now: &EditDocument, id: &str) -> bool {
    was.graphic_files.get(id) != now.graphic_files.get(id) || was.asset(id) != now.asset(id)
}

/// Where a stretch of `media`'s time plays now: its first and last edited moments, or where
/// it would be when none of it plays.
fn span(now: &EditDocument, media: Option<&str>, a: u64, b: u64) -> (u64, Option<u64>) {
    let Some(clock) = now.anchor_clock(media) else {
        return (0, None);
    };
    let spans = clock.source_range_to_edited(a, b.max(a + 1));
    match spans.first() {
        Some(&(start, _)) => (
            start,
            spans.iter().map(|s| s.1).max().filter(|&e| e > start),
        ),
        None => (landing(&clock, a), None),
    }
}

/// Things anchored in a recording's time: layout sections, zooms, screen effects, chapters,
/// muted moments.
fn anchored(was: &EditDocument, now: &EditDocument, out: &mut Vec<Change>) {
    let mut push = |kind: &'static str, (at, end): (u64, Option<u64>), text: String| {
        out.push(Change {
            at_us: Some(at),
            end_us: end,
            kind,
            text,
        });
    };
    // Layout sections.
    let section_name = |s: &crate::layouts::LayoutSection| {
        s.name
            .clone()
            .map(|n| format!(" \u{201c}{n}\u{201d}"))
            .unwrap_or_default()
    };
    for s in &now.layouts.sections {
        let at = span(now, s.media.as_deref(), s.source_start_us, s.source_end_us);
        match was.layouts.sections.iter().find(|o| o.id == s.id) {
            None => push(
                "layout",
                at,
                format!("Layout section{} added", section_name(s)),
            ),
            Some(o) if o != s => push(
                "layout",
                at,
                format!("Layout section{} changed", section_name(s)),
            ),
            _ => {}
        }
    }
    for s in was
        .layouts
        .sections
        .iter()
        .filter(|o| !now.layouts.sections.iter().any(|s| s.id == o.id))
    {
        let at = span(
            now,
            s.media.as_deref(),
            s.source_start_us,
            s.source_start_us,
        );
        push(
            "layout",
            (at.0, None),
            format!("Layout section{} removed", section_name(s)),
        );
    }
    // Zooms: their edited ranges move with every cut, so those are left out.
    let zoom_at = |z: &crate::zoom::ZoomKeyframe| {
        let ranges = now.zoom_edited(z);
        match ranges.first() {
            Some(&(a, _)) => (a, ranges.iter().map(|r| r.1).max()),
            None => span(
                now,
                z.media.as_deref(),
                z.source_start_us,
                z.source_start_us,
            ),
        }
    };
    let bare = |z: &crate::zoom::ZoomKeyframe| crate::zoom::ZoomKeyframe {
        edited_ranges: Vec::new(),
        ..z.clone()
    };
    for z in &now.zooms {
        match was.zooms.iter().find(|o| o.id == z.id) {
            None => push("zoom", zoom_at(z), format!("Zoom added ({:.1}×)", z.scale)),
            Some(o) if bare(o) != bare(z) => push(
                "zoom",
                zoom_at(z),
                format!("Zoom changed ({:.1}×)", z.scale),
            ),
            _ => {}
        }
    }
    for z in was
        .zooms
        .iter()
        .filter(|o| !now.zooms.iter().any(|z| z.id == o.id))
    {
        let (at, _) = span(
            now,
            z.media.as_deref(),
            z.source_start_us,
            z.source_start_us,
        );
        push("zoom", (at, None), "Zoom removed".into());
    }
    // Screen effects.
    let effect_at = |e: &crate::effects::ScreenEffect| match (&e.asset, &e.graphic) {
        (Some(asset), _) => span(now, Some(asset), e.start_us, e.end_us),
        (None, Some(graphic)) => now
            .sequence
            .clip(graphic)
            .map(|(_, c)| (c.start_us, Some(c.end_us())))
            .unwrap_or((0, None)),
        _ => (0, None),
    };
    let effect_name = |e: &crate::effects::ScreenEffect| {
        serde_json::to_value(e.kind)
            .ok()
            .and_then(|v| v.as_str().map(|s| s.replace('_', " ")))
            .unwrap_or_else(|| "effect".into())
    };
    for e in &now.effects {
        match was.effects.iter().find(|o| o.id == e.id) {
            None => push(
                "effect",
                effect_at(e),
                format!("Screen effect added ({})", effect_name(e)),
            ),
            Some(o) if o != e => push(
                "effect",
                effect_at(e),
                format!("Screen effect changed ({})", effect_name(e)),
            ),
            _ => {}
        }
    }
    for e in was
        .effects
        .iter()
        .filter(|o| !now.effects.iter().any(|e| e.id == o.id))
    {
        let (at, _) = match &e.asset {
            Some(asset) => span(now, Some(asset), e.start_us, e.start_us),
            None => (0, None),
        };
        push(
            "effect",
            (at, None),
            format!("Screen effect removed ({})", effect_name(e)),
        );
    }
    // Chapters.
    for c in &now.chapters {
        let at = span(now, c.media.as_deref(), c.source_us, c.source_us);
        match was.chapters.iter().find(|o| o.id == c.id) {
            None => push(
                "chapter",
                (at.0, None),
                format!("Chapter \u{201c}{}\u{201d} added", c.title),
            ),
            Some(o) if o.title != c.title || o.source_us != c.source_us || o.media != c.media => {
                push(
                    "chapter",
                    (at.0, None),
                    format!("Chapter \u{201c}{}\u{201d} changed", c.title),
                )
            }
            _ => {}
        }
    }
    for c in was
        .chapters
        .iter()
        .filter(|o| !now.chapters.iter().any(|c| c.id == o.id))
    {
        let at = span(now, c.media.as_deref(), c.source_us, c.source_us);
        push(
            "chapter",
            (at.0, None),
            format!("Chapter \u{201c}{}\u{201d} removed", c.title),
        );
    }
    // Muted moments: one line per sound and direction, at the first one that plays.
    let keys: std::collections::BTreeSet<&String> = was
        .noise_mutes
        .keys()
        .chain(now.noise_mutes.keys())
        .collect();
    for key in keys {
        let to_pairs = |doc: &EditDocument| -> Vec<(u64, u64)> {
            doc.noise_mutes
                .get(key)
                .map(|v| v.iter().map(|r| (r.start_us, r.end_us)).collect())
                .unwrap_or_default()
        };
        let (old, new) = (to_pairs(was), to_pairs(now));
        let Ok(stream) = now.stream_ref(key) else {
            continue;
        };
        let clock = now.stream_clock(&stream);
        for (ranges, verb) in [
            (minus_exact(&new, &old), "Muted"),
            (minus_exact(&old, &new), "Unmuted"),
        ] {
            let playing: Vec<u64> = ranges
                .iter()
                .filter_map(|&(a, b)| clock.source_range_to_edited(a, b).first().map(|s| s.0))
                .collect();
            let Some(&first) = playing.iter().min() else {
                continue;
            };
            let text = match playing.len() {
                1 => format!("{verb} a noise"),
                n => format!("{verb} {n} noises (first here)"),
            };
            push("mute", (first, None), text);
        }
    }
}

/// The ranges of `a` that are not in `b`, compared whole (muted moments are added and taken
/// out whole).
fn minus_exact(a: &[(u64, u64)], b: &[(u64, u64)]) -> Vec<(u64, u64)> {
    a.iter().filter(|r| !b.contains(r)).copied().collect()
}

/// The settings that change the whole video.
fn settings(was: &EditDocument, now: &EditDocument) -> Vec<Change> {
    let named: [(bool, &str); 8] = [
        (
            was.layout != now.layout
                || was.layouts.base != now.layouts.base
                || was.layouts.transition_ms != now.layouts.transition_ms,
            "Layout",
        ),
        (
            was.audio != now.audio,
            "Sound settings (loudness, noise, ducking)",
        ),
        (was.captions != now.captions, "Captions"),
        (was.style != now.style, "Style"),
        (was.zoom_settings != now.zoom_settings, "Zoom settings"),
        (was.preset != now.preset, "Preset"),
        (was.markers != now.markers, "Markers (not in the video)"),
        (
            was.sequence.tracks.len() != now.sequence.tracks.len()
                || was
                    .sequence
                    .tracks
                    .iter()
                    .zip(&now.sequence.tracks)
                    .any(|(a, b)| track_mix(a) != track_mix(b)),
            "Track levels or order",
        ),
    ];
    named
        .iter()
        .filter(|(changed, _)| *changed)
        .map(|(_, text)| Change {
            at_us: None,
            end_us: None,
            kind: "setting",
            text: text.to_string(),
        })
        .collect()
}

/// A track without its clips: its kind, level, mute and so on.
fn track_mix(track: &crate::sequence::Track) -> serde_json::Value {
    let mut value = serde_json::to_value(track).unwrap_or_default();
    if let Some(map) = value.as_object_mut() {
        map.remove("clips");
    }
    value
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sequence::edit::{apply, SequenceEdit};

    const S: u64 = 1_000_000;

    fn document() -> EditDocument {
        let rec = crate::sequence::tests::recording("rec", 60 * S, &[]);
        EditDocument::from_recording(rec).unwrap()
    }

    fn cut(document: &EditDocument, a: u64, b: u64) -> EditDocument {
        let edit = SequenceEdit::DeleteRange {
            ranges: vec![crate::zoom::EditedRange {
                start_us: a,
                end_us: b,
            }],
            ripple: Some(true),
        };
        let mut next = document.clone();
        next.sequence = apply(&document.sequence, &document.assets, &edit)
            .unwrap()
            .0;
        next
    }

    fn no_words(_: &str, _: u64, _: u64) -> Vec<String> {
        Vec::new()
    }

    #[test]
    fn the_same_edit_has_no_changes() {
        let was = document();
        assert!(between(&was, &was.clone(), &no_words).is_empty());
    }

    #[test]
    fn a_cut_is_where_it_closed_up_with_the_words_it_took() {
        let was = cut(&document(), 40 * S, 41 * S);
        let now = cut(&was, 10 * S, 13 * S);
        let words = |asset: &str, a: u64, b: u64| {
            assert_eq!((asset, a, b), ("rec", 10 * S, 13 * S));
            vec!["so".to_string(), "um".into(), "basically".into()]
        };
        let changes = between(&was, &now, &words);
        assert_eq!(
            changes,
            vec![Change {
                at_us: Some(10 * S),
                end_us: None,
                kind: "cut",
                text: "Cut 3.0 s: \u{201c}so um basically\u{201d}".into(),
            }]
        );
        // Put back, it plays from 10 s to 13 s again.
        let back = between(&now, &was, &no_words);
        assert_eq!(back.len(), 1);
        assert_eq!(
            (back[0].kind, back[0].at_us, back[0].end_us),
            ("restored", Some(10 * S), Some(13 * S))
        );
        assert_eq!(back[0].text, "Put back 3.0 s");
    }

    #[test]
    fn things_after_a_cut_are_at_their_time_now() {
        let was = document();
        let mut now = cut(&was, 10 * S, 13 * S);
        now.chapters.push(crate::chapters::Chapter {
            id: "c1".into(),
            source_us: 30 * S,
            title: "Setup".into(),
            media: None,
            edited_us: None,
        });
        let changes = between(&was, &now, &no_words);
        assert_eq!(changes.len(), 2);
        assert_eq!(changes[1].at_us, Some(27 * S));
        assert_eq!(changes[1].text, "Chapter \u{201c}Setup\u{201d} added");
        // Settings for the whole video come last, without a time.
        let mut styled = now.clone();
        styled.style = "other".into();
        let changes = between(&now, &styled, &no_words);
        assert_eq!(changes.len(), 1);
        assert_eq!((changes[0].at_us, changes[0].kind), (None, "setting"));
    }

    fn transcript(texts: &[&str]) -> crate::transcript::Transcript {
        let words = texts
            .iter()
            .enumerate()
            .map(|(i, text)| crate::transcript::TranscriptWord {
                id: String::new(),
                text: (*text).into(),
                kind: crate::transcript::WordKind::Word,
                source_start_us: (i as u64 + 1) * 4 * S,
                source_end_us: (i as u64 + 1) * 4 * S + S / 2,
                confidence: None,
                speaker: None,
            })
            .collect();
        crate::transcript::Transcript::new(
            "rec.mic".into(),
            crate::transcript::ProviderKind::Parakeet,
            "test".into(),
            None,
            words,
        )
    }

    fn exported(document: EditDocument, words: CaptionWords) -> Exported {
        Exported {
            job_id: "j1".into(),
            finished_at: None,
            output_path: None,
            document,
            caption_words: words,
        }
    }

    /// A transcript fix changes the captions the video shows: the word is listed where it
    /// plays now, after a cut before it.
    #[test]
    fn a_corrected_caption_word_is_listed_where_it_plays_now() {
        let mut was = document();
        was.captions.enabled = true;
        let old = transcript(&["one", "too", "three", "four"]);
        let shown = caption_words([(&"rec.mic".to_string(), &old)]);
        let now = cut(&was, 5 * S, 7 * S);
        let fixed = transcript(&["one", "two", "three", "for"]);
        let fixed = vec![("rec.mic".to_string(), fixed)];
        let view = view(
            exported(was.clone(), shown.clone()),
            &now,
            &no_words,
            &fixed,
        );
        let captions: Vec<_> = view
            .changes
            .iter()
            .filter(|c| c.kind == "caption")
            .map(|c| (c.at_us, c.text.as_str()))
            .collect();
        assert_eq!(
            captions,
            vec![
                (
                    Some(6 * S),
                    "Caption \u{201c}too\u{201d} \u{2192} \u{201c}two\u{201d}"
                ),
                (
                    Some(14 * S),
                    "Caption \u{201c}four\u{201d} \u{2192} \u{201c}for\u{201d}"
                ),
            ]
        );
        // In time order: the cut at 5 s first.
        assert_eq!(view.changes[0].kind, "cut");
        assert_eq!(view.changes.len(), 3);

        // Captions off: the words don't show, so nothing to check.
        let mut off = was.clone();
        off.captions.enabled = false;
        let view_off = view_of(exported(off.clone(), shown.clone()), &off, &fixed);
        assert!(view_off.changes.is_empty(), "{:?}", view_off.changes);

        // Transcribed again: one whole-video line, not a word each.
        let many: Vec<String> = (0..12).map(|i| format!("w{i}")).collect();
        let many_old = transcript(&many.iter().map(String::as_str).collect::<Vec<_>>());
        let again: Vec<String> = (0..12).map(|i| format!("x{i}")).collect();
        let again = transcript(&again.iter().map(String::as_str).collect::<Vec<_>>());
        let view_again = view_of(
            exported(
                was.clone(),
                caption_words([(&"rec.mic".to_string(), &many_old)]),
            ),
            &was,
            &[("rec.mic".to_string(), again)],
        );
        let texts: Vec<_> = view_again.changes.iter().map(|c| c.text.as_str()).collect();
        assert_eq!(texts, vec!["Captions: 12 words read differently"]);
    }

    fn view_of(
        exported: Exported,
        now: &EditDocument,
        transcripts: &[(String, crate::transcript::Transcript)],
    ) -> ChangesView {
        view(exported, now, &no_words, transcripts)
    }

    #[test]
    fn the_exported_edit_is_kept_and_read_back() {
        let dir = tempfile::tempdir().unwrap();
        assert!(load(dir.path()).is_none());
        let exported = Exported {
            job_id: "j1".into(),
            finished_at: Some("2026-11-28 15:00".into()),
            output_path: None,
            document: document(),
            caption_words: Default::default(),
        };
        save(dir.path(), &exported).unwrap();
        let back = load(dir.path()).unwrap();
        assert_eq!(back.document, exported.document);
        let view = view(back, &cut(&document(), 0, S), &no_words, &[]);
        assert!(!view.none_yet);
        assert!(
            view.as_text().contains("0:00.0 Cut 1.0 s"),
            "{}",
            view.as_text()
        );
    }

    #[test]
    fn clock_reads_like_the_timeline() {
        assert_eq!(clock(0), "0:00.0");
        assert_eq!(clock(65_340_000), "1:05.3");
        assert_eq!(clock(59_960_000), "1:00.0");
        assert_eq!(clock(3_725_000_000), "1:02:05.0");
    }

    #[test]
    fn minus_leaves_what_only_the_first_has() {
        let a = [(0, 10_000_000)];
        let b = [(0, 2_000_000), (5_000_000, 6_000_000)];
        assert_eq!(
            minus(&a, &b),
            vec![(2_000_000, 5_000_000), (6_000_000, 10_000_000)]
        );
        // A sliver from rounding is not a change.
        assert!(minus(&[(0, 1_010_000)], &[(0, 1_000_000)]).is_empty());
    }
}
