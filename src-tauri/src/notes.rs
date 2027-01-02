//! Timed notes for the agent (NOTE-1): the user pauses, writes what is wrong at that moment,
//! with a circle or a box on the frame when it is about a spot. Kept in the project folder
//! (`notes.json`), outside the edit's undo history: undoing a cut never loses a note.
//!
//! A note is held in the time of the recording (or other media) that played there, like
//! markers and shorts, so a cut before it moves it with the words; when its own moment is cut
//! it stays listed, as cut.
pub mod arrow;

use crate::project::revision::EditDocument;
use serde::{Deserialize, Serialize};
use std::path::Path;

pub const FILE: &str = "notes.json";
/// The most a note says.
pub const MAX_CHARS: usize = 1_000;
/// The most notes a project keeps.
pub const MAX_NOTES: usize = 500;
/// Less of a cut direction than this left over is not heard as words.
const HEARD_MIN_US: u64 = 150_000;
/// The smallest a mark can be, as a share of the frame.
const MIN_SIDE: f32 = 0.005;

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Shape {
    Circle,
    Box,
}

/// A circle or box on the frame, in shares of it (0 to 1, from the top left): the area it
/// spans, as the video looked when the note was made.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Mark {
    pub shape: Shape,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Mark {
    /// The mark kept inside the frame; an error when nothing of it is.
    pub fn checked(self) -> Result<Self, String> {
        if ![self.x, self.y, self.w, self.h]
            .iter()
            .all(|v| v.is_finite())
        {
            return Err("The mark's place isn't a number".into());
        }
        let (x0, y0) = (self.x.clamp(0.0, 1.0), self.y.clamp(0.0, 1.0));
        let (x1, y1) = (
            (self.x + self.w).clamp(0.0, 1.0),
            (self.y + self.h).clamp(0.0, 1.0),
        );
        if x1 - x0 < MIN_SIDE || y1 - y0 < MIN_SIDE {
            return Err("The mark is too small, or outside the frame".into());
        }
        Ok(Self {
            x: x0,
            y: y0,
            w: x1 - x0,
            h: y1 - y0,
            ..self
        })
    }
}

/// A moment of the media: what a note is held to, whatever is cut around it.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Anchor {
    /// The asset whose time `source_us` is in.
    pub media: String,
    pub source_us: u64,
}

/// How a note was closed.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Closed {
    /// The agent's name, or none when the user ticked it off.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by: Option<String>,
    /// What was done about it, in a line.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub did: Option<String>,
    pub at: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Note {
    pub id: String,
    pub text: String,
    #[serde(flatten)]
    pub at: Anchor,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mark: Option<Mark>,
    /// The mark as shares of the screen recording that showed under it when the note was made
    /// (the zoom and layout of then taken out): where a zoom or an effect on it goes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub screen: Option<Mark>,
    pub created_at: String,
    /// Set when the user said it while recording ([`crate::directions`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spoken: Option<Spoken>,
    /// Set once it is dealt with.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub closed: Option<Closed>,
}

/// The words of a spoken direction, from the note's moment to `end_us` of the same media.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Spoken {
    pub end_us: u64,
    /// The user deleted it: kept, so it is not found again, and never shown.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub ignored: bool,
}

/// A note with where it plays now.
#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct NoteView {
    #[serde(flatten)]
    pub note: Note,
    /// Its moment on the edited timeline; none when that was cut away. A spoken direction
    /// whose words were cut stays at the place they were.
    pub edited_us: Option<u64>,
    /// Where the words of a spoken direction are still heard in the edit.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub heard: Option<(u64, u64)>,
}

/// How far after a cut direction the next kept moment can be and still be its place.
const PLACE_MAX_US: u64 = 15_000_000;

/// Adds the directions said in the recordings that have no note yet; whether it added any.
pub fn add_spoken(root: &Path, document: &EditDocument, notes: &mut Vec<Note>) -> bool {
    let mut added = false;
    for d in crate::directions::find(root, document) {
        let known = notes.iter().any(|n| {
            n.at.media == d.media
                && n.spoken
                    .as_ref()
                    .is_some_and(|s| n.at.source_us < d.end_us && d.start_us < s.end_us)
        });
        if known || notes.len() >= MAX_NOTES {
            continue;
        }
        notes.push(Note {
            id: next_id(notes),
            text: d.text.chars().take(MAX_CHARS).collect(),
            at: Anchor {
                media: d.media,
                source_us: d.start_us,
            },
            mark: None,
            screen: None,
            created_at: chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
            spoken: Some(Spoken {
                end_us: d.end_us,
                ignored: false,
            }),
            closed: None,
        });
        added = true;
    }
    added
}

/// The project's notes, oldest first. A file that can't be read is an error, never an empty
/// list: the next save would wipe it.
pub fn load(root: &Path) -> Result<Vec<Note>, String> {
    match std::fs::read(root.join(FILE)) {
        Ok(bytes) => {
            serde_json::from_slice(&bytes).map_err(|e| format!("Could not read {FILE}: {e}"))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(format!("Could not read {FILE}: {e}")),
    }
}

pub fn save(root: &Path, notes: &[Note]) -> Result<(), String> {
    crate::files::save_json(&root.join(FILE), &notes)
}

/// The media and its moment playing at `edited_us`: the recording where one plays, else the
/// longest media there (a video, a voice-over, a graphic). The very end counts as its last
/// moment. `None` where the timeline is empty.
pub fn anchor(document: &EditDocument, edited_us: u64) -> Option<Anchor> {
    let at = edited_us.min(document.duration_us().checked_sub(1)?);
    let mut here: Vec<&crate::sequence::Asset> = document
        .sequence
        .clips()
        .filter(|(_, c)| (c.start_us..c.end_us()).contains(&at))
        .filter_map(|(_, c)| document.asset(&c.asset))
        .collect();
    here.sort_by_key(|a| (!a.is_recording(), std::cmp::Reverse(a.duration_us)));
    here.iter().find_map(|a| {
        let source = document.asset_clock(&a.id).edited_to_source_us(at)?;
        Some(Anchor {
            media: a.id.clone(),
            source_us: source,
        })
    })
}

/// `mark`, drawn on the finished frame at `edited_us`, as shares of the screen recording
/// showing under it then (its crop, zoom and layout taken out); only the part over the screen.
/// `None` when the mark is not over the screen, or no screen shows.
pub fn on_screen(
    root: &Path,
    document: &EditDocument,
    edited_us: u64,
    mark: &Mark,
) -> Option<Mark> {
    let evaluator =
        crate::export::SceneEvaluator::for_places(root.to_path_buf(), document.clone()).ok()?;
    let (width, height) = document.layout.preview_dimensions().ok()?;
    let (_, rect, (ux, uy, uw, uh)) = evaluator.screen_place_at(edited_us)?;
    if rect.w <= 0.0 || rect.h <= 0.0 || uw <= 0.0 || uh <= 0.0 {
        return None;
    }
    let (w, h) = (width as f32, height as f32);
    // The part of the mark over the screen, in canvas pixels.
    let x0 = (mark.x * w).max(rect.x);
    let y0 = (mark.y * h).max(rect.y);
    let x1 = ((mark.x + mark.w) * w).min(rect.x + rect.w);
    let y1 = ((mark.y + mark.h) * h).min(rect.y + rect.h);
    if x1 <= x0 || y1 <= y0 {
        return None;
    }
    let across = |px: f32| ux + (px - rect.x) / rect.w * uw;
    let down = |py: f32| uy + (py - rect.y) / rect.h * uh;
    Mark {
        shape: mark.shape,
        x: across(x0),
        y: down(y0),
        w: across(x1) - across(x0),
        h: down(y1) - down(y0),
    }
    .checked()
    .ok()
}

/// `notes` with where each plays in `document`.
pub fn placed(notes: Vec<Note>, document: &EditDocument) -> Vec<NoteView> {
    notes
        .into_iter()
        .filter(|note| !note.spoken.as_ref().is_some_and(|s| s.ignored))
        .map(|note| {
            let clock = document.asset_clock(&note.at.media);
            let from = note.at.source_us;
            let mut edited_us = clock.source_to_edited_us(from);
            let mut heard = None;
            if let Some(spoken) = &note.spoken {
                heard = clock
                    .source_range_to_edited(from, spoken.end_us)
                    .into_iter()
                    .filter(|(a, b)| b - a >= HEARD_MIN_US)
                    .reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)));
                edited_us = edited_us.or_else(|| {
                    clock
                        .intervals()
                        .iter()
                        .map(|i| i.start_us.max(from))
                        .filter(|&at| at - from <= PLACE_MAX_US)
                        .filter_map(|at| Some((at, clock.source_to_edited_us(at)?)))
                        .min()
                        .map(|(_, edited)| edited)
                });
            }
            NoteView {
                edited_us,
                heard,
                note,
            }
        })
        .collect()
}

/// A note's words as kept: trimmed, not empty, not too long.
pub fn cleaned(text: &str) -> Result<String, String> {
    let text = text.trim();
    if text.is_empty() {
        return Err("Write what the note is about".into());
    }
    if text.chars().count() > MAX_CHARS {
        return Err(format!("A note is at most {MAX_CHARS} characters"));
    }
    Ok(text.into())
}

/// An id no note has: `n1`, `n2`, ...
pub fn next_id(notes: &[Note]) -> String {
    let last = notes
        .iter()
        .filter_map(|n| n.id.strip_prefix('n')?.parse::<u64>().ok())
        .max()
        .unwrap_or(0);
    format!("n{}", last + 1)
}
