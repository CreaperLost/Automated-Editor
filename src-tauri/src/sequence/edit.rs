//! Edits to a sequence, each one undoable step.
//!
//! With **magnetic** on (the default), editing ripples like Premiere with every track
//! sync-locked: time cut out closes up on every unlocked track, a deleted or shortened clip
//! closes its gap when nothing else plays there, and a clip that is moved, placed or lengthened
//! where something already plays makes room by pushing everything after it along. Off, clips
//! leave gaps where they were and overwrite what they land on.
//!
//! Linked clips (one moment of an asset: a recording's screen, camera and sound) move, trim
//! and get deleted together; clips on locked tracks never change.
//!
//! Graphics are never cut into: time cut out skips the stretches a graphic plays over (a cut
//! wholly inside one is refused), splits pass them by, and an edit that would still shorten,
//! split or drop one it was not about is refused. Cuts before a graphic move it along. A short
//! sound effect that began before a cut plays out: the cut starts after it.
use super::{
    source_len, timeline_len, validate_sequence, Asset, Clip, Fit, Role, Sequence, SourceRange,
    StreamKind, Track, TrackKind, IMAGE_CLIP_US, MAX_SPEED, MAX_TRACKS, MIN_PIECE_US, MIN_SPEED,
};
use crate::ranges::merge;
use crate::zoom::EditedRange;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashMap, HashSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum Edge {
    Start,
    End,
}

/// Which side of the playhead a ripple trim removes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum TrimSide {
    /// Premiere's Q: from the previous edit point up to the playhead.
    Previous,
    /// Premiere's E: from the playhead up to the next edit point.
    Next,
}

/// A field that was given, `null` included: `Some(None)` for `null`, `None` (by `default`) when
/// left out.
fn given<'de, D, T>(deserializer: D) -> Result<Option<Option<T>>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::<T>::deserialize(deserializer).map(Some)
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum SequenceEdit {
    /// A new empty video track above the others, or audio track below the others.
    AddTrack {
        track_kind: TrackKind,
    },
    /// Removes a track with its clips.
    RemoveTrack {
        track_id: String,
    },
    /// Changes a track's name, visibility, mute, lock and role. A field left out stays as it
    /// is; `"role": null` takes the role off.
    SetTrack {
        track_id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        name: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        hidden: Option<bool>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        muted: Option<bool>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        locked: Option<bool>,
        /// Left out: kept. `null`: no role.
        #[serde(
            default,
            deserialize_with = "given",
            skip_serializing_if = "Option::is_none"
        )]
        #[schemars(with = "Option<Role>")]
        role: Option<Option<Role>>,
    },
    /// Gives a video track its own screen framing, or (`None`) puts it back on the project's.
    SetTrackLook {
        track_id: String,
        #[serde(default)]
        look: Option<super::ScreenLook>,
    },
    /// One place up or down among the tracks of its kind.
    MoveTrack {
        track_id: String,
        up: bool,
    },
    /// Puts an asset on the timeline at `at_us`: linked clips, one per stream (or per chosen
    /// stream), the first on `track_id` and the rest on free tracks of their kind.
    PlaceAsset {
        asset_id: String,
        at_us: u64,
        #[serde(default)]
        track_id: Option<String>,
        /// Only these streams; empty places them all.
        #[serde(default)]
        streams: Vec<String>,
        /// Only this part of the asset; `None` its default length.
        #[serde(default)]
        range: Option<SourceRange>,
    },
    /// Moves clips (with their linked partners) by `delta_us`; with `track_id`, the clip
    /// `anchor_id` lands on that track and the others of its kind shift tracks with it.
    MoveClips {
        clip_ids: Vec<String>,
        delta_us: i64,
        #[serde(default)]
        track_id: Option<String>,
        #[serde(default)]
        anchor_id: Option<String>,
    },
    /// Moves one edge of a clip (and its linked partners) to timeline position `to_us`.
    /// `ripple` overrides magnetic for this edit.
    TrimClip {
        clip_id: String,
        edge: Edge,
        to_us: u64,
        #[serde(default)]
        ripple: Option<bool>,
    },
    /// Splits the listed clips (and partners) at `at_us`; none listed: every unlocked track.
    Split {
        at_us: u64,
        #[serde(default)]
        clip_ids: Vec<String>,
    },
    /// Copies clips with their partners (sound, look and speed too) to right after them, or
    /// from `at_us` (paste), on the same tracks; what is there moves along when the timeline is
    /// magnetic (a clip under `at_us` is split), else is covered.
    Duplicate {
        clip_ids: Vec<String>,
        #[serde(default)]
        at_us: Option<u64>,
    },
    /// Removes clips with their partners.
    Delete {
        clip_ids: Vec<String>,
        #[serde(default)]
        ripple: Option<bool>,
    },
    /// Cuts time out of every unlocked track: closed up (ripple) or left empty.
    DeleteRange {
        ranges: Vec<EditedRange>,
        #[serde(default)]
        ripple: Option<bool>,
    },
    /// Premiere's Q and E: ripple-deletes from the playhead to the previous or next edit point.
    RippleTrim {
        at_us: u64,
        side: TrimSide,
    },
    /// Links clips so they move, trim and get deleted together.
    Link {
        clip_ids: Vec<String>,
    },
    /// Unlinks clips so each moves and trims on its own.
    Unlink {
        clip_ids: Vec<String>,
    },
    /// Turns magnetic (ripple) editing on or off for later edits.
    SetMagnetic {
        magnetic: bool,
    },
    SetClip {
        clip_id: String,
        fit: Fit,
    },
    /// Sets the sound of clips: their gain in dB (-60 to +12), fades at their ends and mute
    /// (keeps the gain), each left as it is when not given. Linked partners are not changed
    /// with them.
    SetSound {
        clip_ids: Vec<String>,
        #[serde(default)]
        gain_db: Option<f32>,
        #[serde(default)]
        fade_in_us: Option<u64>,
        #[serde(default)]
        fade_out_us: Option<u64>,
        #[serde(default)]
        muted: Option<bool>,
    },
    /// Gives picture clips their own colour instead of the style's; `None` puts them back on it.
    SetColour {
        clip_ids: Vec<String>,
        #[serde(default)]
        grade: Option<crate::style::Grade>,
    },
    /// Plays clips (with their linked partners) at `speed`: each keeps the media it plays and
    /// gets shorter or longer. With `range` instead of clips, every unlocked track is split at
    /// its ends and what plays inside it changes. `ripple` overrides magnetic for this edit.
    SetSpeed {
        #[serde(default)]
        clip_ids: Vec<String>,
        speed: f64,
        #[serde(default)]
        range: Option<EditedRange>,
        #[serde(default)]
        ripple: Option<bool>,
    },
    /// Puts back the time cut between clips that were one stretch of their source: each listed
    /// clip grows to meet the next clip of its sound or picture, pushing the rest along. None
    /// listed: every cut on the timeline.
    RestoreCuts {
        #[serde(default)]
        clip_ids: Vec<String>,
    },
    /// Closes empty time, where nothing plays on any unlocked track: the gap at `at_us`, or
    /// every gap, the one before the first clip too. What comes after moves back together.
    CloseGaps {
        #[serde(default)]
        at_us: Option<u64>,
    },
    /// Adds a track of `track_kind`, then runs `edit` (placing an asset or moving clips) onto
    /// it: one undo step. The timeline's drop row for a new track; agents name a track.
    #[schemars(skip)]
    OnNewTrack {
        track_kind: TrackKind,
        edit: Box<SequenceEdit>,
    },
}

/// What an edit changed, besides the sequence itself.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EditOutcome {
    /// Time removed by a ripple, `(start, end)` before the edit, for the caller's playhead.
    pub removed: Option<(u64, u64)>,
}

/// Applies one edit, returning the new sequence. Nothing changes on error.
pub fn apply(
    sequence: &Sequence,
    assets: &[Asset],
    edit: &SequenceEdit,
) -> Result<(Sequence, EditOutcome), String> {
    apply_reserving(sequence, assets, edit, std::iter::empty())
}

/// [`apply`], numbering new tracks past every id in `taken` as well. A track's id names its
/// mix settings, so a new track must not take the id of one deleted (still in the settings)
/// or of a track in another sequence of the document (a short's).
pub fn apply_reserving<'t>(
    sequence: &Sequence,
    assets: &[Asset],
    edit: &SequenceEdit,
    taken: impl IntoIterator<Item = &'t str>,
) -> Result<(Sequence, EditOutcome), String> {
    if let SequenceEdit::OnNewTrack { track_kind, edit } = edit {
        let taken: Vec<&str> = taken.into_iter().collect();
        let add = SequenceEdit::AddTrack {
            track_kind: *track_kind,
        };
        let (with_track, _) = apply_reserving(sequence, assets, &add, taken.iter().copied())?;
        let new_id = with_track
            .tracks
            .iter()
            .find(|t| !sequence.tracks.iter().any(|old| old.id == t.id))
            .map(|t| t.id.clone())
            .ok_or("The new track was not added")?;
        let id = Some(new_id.clone());
        let edit = match edit.as_ref() {
            SequenceEdit::PlaceAsset { .. } | SequenceEdit::MoveClips { .. } => {
                let mut edit = edit.as_ref().clone();
                match &mut edit {
                    SequenceEdit::PlaceAsset { track_id, .. }
                    | SequenceEdit::MoveClips { track_id, .. } => *track_id = id,
                    _ => {}
                }
                edit
            }
            _ => return Err("Only placing or moving clips can go on a new track".into()),
        };
        let (next, outcome) = apply_reserving(&with_track, assets, &edit, taken)?;
        // Something that went to other tracks (a picture on a new audio track) leaves none.
        if !next
            .tracks
            .iter()
            .any(|t| t.id == new_id && !t.clips.is_empty())
        {
            return Err(match track_kind {
                TrackKind::Audio => "Only sound goes on an audio track".into(),
                TrackKind::Video => "Only pictures go on a video track".into(),
            });
        }
        return Ok((next, outcome));
    }
    check_times(edit)?;
    let protected = around_graphics(sequence, assets, edit)?;
    let edit = protected.as_ref().unwrap_or(edit);
    let mut editor = Editor::new(sequence.clone(), assets);
    for id in taken {
        editor.next_track = editor.next_track.max(number_after('t', id) + 1);
    }
    let outcome = editor.apply(edit)?;
    let mut next = editor.seq;
    tidy(&mut next);
    drop_emptied_effects_tracks(sequence, &mut next);
    validate_sequence(&next, assets)?;
    if next == *sequence {
        return Err(unchanged(edit).into());
    }
    graphics_kept(sequence, &next, assets, edit)?;
    Ok((next, outcome))
}

pub const GRAPHIC_IN_THE_WAY: &str = "A graphic plays here: move or remove it first";
pub const EFFECT_IN_THE_WAY: &str =
    "A sound effect that starts before the cut plays here: move or remove it first";

/// Where graphics play on the timeline, merged.
pub fn graphic_spans(sequence: &Sequence, assets: &[Asset]) -> Vec<(u64, u64)> {
    let graphic = |id: &str| assets.iter().any(|a| a.id == id && a.is_graphic());
    merge(
        sequence
            .clips()
            .filter(|(_, c)| graphic(&c.asset))
            .map(|(_, c)| (c.start_us, c.end_us()))
            .collect(),
    )
}

/// A sound effect this long or shorter is a hit, played whole; a longer one (a riser, a
/// drone) is cut like any sound.
pub const SHORT_EFFECT_US: u64 = 3_000_000;

/// Where short sound effects that began before a cut play on into it: the cut starts after
/// them, as it goes round a graphic (CUT-2: a late cut chopped a 1.1 s hit to 0.2 s, 26 Dec).
/// One that starts inside the cut goes with it.
fn effects_played_out(
    sequence: &Sequence,
    assets: &[Asset],
    ranges: &[(u64, u64)],
) -> Vec<(u64, u64)> {
    let hits: Vec<(u64, u64)> = sequence
        .clips()
        .filter(|(t, c)| {
            !t.muted
                && c.duration_us <= SHORT_EFFECT_US
                && super::clip_role(assets, t, c) == Some(Role::Effects)
        })
        .map(|(_, c)| (c.start_us, c.end_us()))
        .collect();
    ranges
        .iter()
        .map(|&(start, end)| {
            let mut start = start;
            // A hit can run into another that began under it.
            while let Some(&(_, out)) = hits
                .iter()
                .filter(|&&(a, b)| a < start && b > start)
                .max_by_key(|&&(_, b)| b)
            {
                start = out;
            }
            (start.min(end), end)
        })
        .filter(|(a, b)| a < b)
        .collect()
}

/// What cutting `ranges` really takes out: a cut never goes through a graphic, and lets a
/// short sound effect that began before it play out.
pub fn cut_outside_graphics(
    sequence: &Sequence,
    assets: &[Asset],
    ranges: &[(u64, u64)],
) -> Vec<(u64, u64)> {
    let spans = graphic_spans(sequence, assets);
    let mut kept = crate::ranges::subtract(ranges, &spans);
    kept = effects_played_out(sequence, assets, &kept);
    if kept != ranges {
        kept.retain(|(a, b)| b - a >= super::MIN_PIECE_US);
    }
    kept
}

/// A cut that reaches into a graphic keeps only what lies outside every graphic.
fn around_graphics(
    sequence: &Sequence,
    assets: &[Asset],
    edit: &SequenceEdit,
) -> Result<Option<SequenceEdit>, String> {
    let SequenceEdit::DeleteRange { ranges, ripple } = edit else {
        return Ok(None);
    };
    let asked: Vec<(u64, u64)> = ranges.iter().map(|r| (r.start_us, r.end_us)).collect();
    let kept = cut_outside_graphics(sequence, assets, &asked);
    if kept == asked {
        return Ok(None);
    }
    let kept: Vec<EditedRange> = kept
        .into_iter()
        .map(|(start_us, end_us)| EditedRange { start_us, end_us })
        .collect();
    if kept.is_empty() {
        let graphics = crate::ranges::subtract(&asked, &graphic_spans(sequence, assets));
        return Err(if graphics.is_empty() {
            GRAPHIC_IN_THE_WAY
        } else {
            EFFECT_IN_THE_WAY
        }
        .into());
    }
    Ok(Some(SequenceEdit::DeleteRange {
        ranges: kept,
        ripple: *ripple,
    }))
}

/// Refuses an edit that split, shortened, lengthened or dropped a graphic it was not about.
fn graphics_kept(
    before: &Sequence,
    after: &Sequence,
    assets: &[Asset],
    edit: &SequenceEdit,
) -> Result<(), String> {
    let graphic = |id: &str| assets.iter().any(|a| a.id == id && a.is_graphic());
    let named = |id: &str| match edit {
        SequenceEdit::TrimClip { clip_id, .. } => clip_id == id,
        SequenceEdit::Delete { clip_ids, .. } => clip_ids.iter().any(|c| c == id),
        SequenceEdit::RemoveTrack { track_id } => before
            .track(track_id)
            .is_some_and(|t| t.clips.iter().any(|c| c.id == id)),
        _ => false,
    };
    for (_, clip) in before.clips().filter(|(_, c)| graphic(&c.asset)) {
        if named(&clip.id) {
            continue;
        }
        let same = after
            .clip(&clip.id)
            .is_some_and(|(_, c)| c.duration_us == clip.duration_us && c.in_us == clip.in_us);
        if !same {
            return Err(GRAPHIC_IN_THE_WAY.into());
        }
    }
    Ok(())
}

/// Rejects times past the longest timeline before the editor adds them to anything: the sums
/// then cannot overflow, and the result is checked against the limit afterwards anyway.
fn check_times(edit: &SequenceEdit) -> Result<(), String> {
    use super::MAX_TIMELINE_US as MAX;
    let fits = match edit {
        SequenceEdit::PlaceAsset { at_us, range, .. } => {
            *at_us <= MAX
                && range.as_ref().is_none_or(|r| {
                    r.start_us <= super::MAX_SAFE_US && r.end_us <= super::MAX_SAFE_US
                })
        }
        SequenceEdit::MoveClips { delta_us, .. } => delta_us.unsigned_abs() <= MAX,
        SequenceEdit::TrimClip { to_us, .. } => *to_us <= MAX,
        SequenceEdit::Split { at_us, .. } | SequenceEdit::RippleTrim { at_us, .. } => *at_us <= MAX,
        SequenceEdit::DeleteRange { ranges, .. } => {
            ranges.iter().all(|r| r.start_us <= MAX && r.end_us <= MAX)
        }
        _ => true,
    };
    if fits {
        Ok(())
    } else {
        Err("The timeline can be at most 48 hours long".into())
    }
}

/// The opening sequence for a project made from a recording: its streams on V1, V2, A1, A2.
pub fn starting_sequence(assets: &[Asset], asset_id: &str) -> Result<Sequence, String> {
    let (sequence, _) = apply(
        &Sequence::default(),
        assets,
        &SequenceEdit::PlaceAsset {
            asset_id: asset_id.into(),
            at_us: 0,
            track_id: None,
            streams: Vec::new(),
            range: None,
        },
    )?;
    Ok(sequence)
}

fn unchanged(edit: &SequenceEdit) -> &'static str {
    match edit {
        SequenceEdit::MoveClips { .. } => "The clips are already there",
        SequenceEdit::DeleteRange { .. } => "There is nothing to cut there",
        SequenceEdit::Split { .. } => "There is already a clip edge here",
        SequenceEdit::CloseGaps { at_us: None } => "There are no gaps to close",
        SequenceEdit::CloseGaps { .. } => "There is no gap here",
        _ => "Nothing changed",
    }
}

/// Sorts clips and drops links that no longer join two clips.
fn tidy(sequence: &mut Sequence) {
    let mut counts: HashMap<String, usize> = HashMap::new();
    for track in &mut sequence.tracks {
        track.clips.sort_by_key(|c| c.start_us);
        for clip in &track.clips {
            if let Some(link) = &clip.link {
                *counts.entry(link.clone()).or_default() += 1;
            }
        }
    }
    let ids: HashSet<String> = sequence.clips().map(|(_, c)| c.id.clone()).collect();
    for track in &mut sequence.tracks {
        for clip in &mut track.clips {
            if clip.link.as_ref().is_some_and(|l| counts[l] < 2) {
                clip.link = None;
            }
            if clip.follows.as_ref().is_some_and(|f| !ids.contains(f)) {
                clip.follows = None;
            }
        }
    }
}

/// Takes away the sound effects tracks the app added (UI-21) that this edit left empty, so an
/// edit doesn't gather tracks. One the user renamed, locked or added stays.
fn drop_emptied_effects_tracks(before: &Sequence, after: &mut Sequence) {
    after.tracks.retain(|track| {
        !track.clips.is_empty()
            || track.locked
            || !crate::sound_library::is_app_track(track)
            || before.track(&track.id).is_none_or(|t| t.clips.is_empty())
    });
}

/// The links given to right pieces while splitting: by old link and where it was split.
type SplitLinks = HashMap<(String, u64), String>;

struct Editor<'a> {
    seq: Sequence,
    assets: &'a [Asset],
    next_clip: u64,
    next_link: u64,
    next_track: u64,
}

fn number_after(prefix: char, id: &str) -> u64 {
    id.strip_prefix(prefix)
        .and_then(|n| n.parse::<u64>().ok())
        .unwrap_or(0)
}

impl<'a> Editor<'a> {
    fn new(seq: Sequence, assets: &'a [Asset]) -> Self {
        let next_clip = seq
            .clips()
            .map(|(_, c)| number_after('c', &c.id))
            .max()
            .unwrap_or(0)
            + 1;
        let next_link = seq
            .clips()
            .filter_map(|(_, c)| c.link.as_deref())
            .map(|l| number_after('l', l))
            .max()
            .unwrap_or(0)
            + 1;
        let next_track = seq
            .tracks
            .iter()
            .map(|t| number_after('t', &t.id))
            .max()
            .unwrap_or(0)
            + 1;
        Self {
            seq,
            assets,
            next_clip,
            next_link,
            next_track,
        }
    }

    fn clip_id(&mut self) -> String {
        self.next_clip += 1;
        format!("c{}", self.next_clip - 1)
    }

    fn link_id(&mut self) -> String {
        self.next_link += 1;
        format!("l{}", self.next_link - 1)
    }

    fn asset(&self, id: &str) -> Result<&'a Asset, String> {
        self.assets
            .iter()
            .find(|a| a.id == id)
            .ok_or_else(|| "That media is not in the project".to_string())
    }

    fn is_still(&self, asset: &str) -> bool {
        self.assets.iter().any(|a| a.id == asset && a.is_still())
    }

    fn is_graphic(&self, asset: &str) -> bool {
        self.assets.iter().any(|a| a.id == asset && a.is_graphic())
    }

    fn track_index(&self, id: &str) -> Result<usize, String> {
        self.seq
            .tracks
            .iter()
            .position(|t| t.id == id)
            .ok_or_else(|| "That track no longer exists".to_string())
    }

    /// Where clip `id` is: (track index, clip index).
    fn find(&self, id: &str) -> Result<(usize, usize), String> {
        self.seq
            .tracks
            .iter()
            .enumerate()
            .find_map(|(t, track)| track.clips.iter().position(|c| c.id == id).map(|c| (t, c)))
            .ok_or_else(|| "That clip no longer exists".to_string())
    }

    fn unlocked(&self) -> Vec<usize> {
        (0..self.seq.tracks.len())
            .filter(|&i| !self.seq.tracks[i].locked)
            .collect()
    }

    /// `ids` with every clip linked to one of them, leaving out locked tracks' clips. Asking for
    /// a clip on a locked track is an error.
    fn with_partners(&self, ids: &[String]) -> Result<BTreeSet<String>, String> {
        let mut links = BTreeSet::new();
        let mut out = BTreeSet::new();
        for id in ids {
            let (t, c) = self.find(id)?;
            if self.seq.tracks[t].locked {
                return Err("That track is locked".into());
            }
            let clip = &self.seq.tracks[t].clips[c];
            out.insert(clip.id.clone());
            if let Some(link) = &clip.link {
                links.insert(link.clone());
            }
        }
        for (track, clip) in self.seq.clips() {
            if !track.locked && clip.link.as_ref().is_some_and(|l| links.contains(l)) {
                out.insert(clip.id.clone());
            }
        }
        Ok(out)
    }

    /// Every sound that came with a graphic: its clip, the graphic's, and how long after the
    /// graphic it starts.
    fn followers(&self) -> Vec<(String, String, i64)> {
        self.seq
            .clips()
            .filter_map(|(_, sound)| {
                let graphic = self.seq.clip(sound.follows.as_deref()?)?.1;
                let after = sound.start_us as i64 - graphic.start_us as i64;
                Some((sound.id.clone(), graphic.id.clone(), after))
            })
            .collect()
    }

    /// Puts the sounds of graphics that moved where they were beside them, leaving out those
    /// `chosen` themselves. A sound never moves anything else: with no room on its own track it
    /// goes on another of its kind, and with none there it stays.
    fn bring_along(&mut self, sounds: &[(String, String, i64)], chosen: impl Fn(&String) -> bool) {
        let end = self.seq.duration_us();
        for (sound, graphic, after) in sounds {
            let Some(to) = self
                .seq
                .clip(graphic)
                .and_then(|(_, g)| (g.start_us as i64 + after).try_into().ok())
            else {
                continue;
            };
            let Ok((from, at)) = self.find(sound) else {
                continue;
            };
            let clip = self.seq.tracks[from].clips[at].clone();
            let stop: u64 = to + clip.duration_us;
            if clip.start_us == to || chosen(sound) || self.seq.tracks[from].locked || stop > end {
                continue;
            }
            let role = self.seq.tracks[from].role;
            let free = |t: usize| {
                let track = &self.seq.tracks[t];
                track.kind == TrackKind::Audio
                    && track.role == role
                    && !track.locked
                    && !track.muted
                    && track
                        .clips
                        .iter()
                        .all(|c| c.id == *sound || c.end_us() <= to || c.start_us >= stop)
            };
            let Some(dest) = std::iter::once(from)
                .chain(0..self.seq.tracks.len())
                .find(|&t| free(t))
            else {
                continue;
            };
            let mut clip = self.seq.tracks[from].clips.remove(at);
            clip.start_us = to;
            self.seq.tracks[dest].clips.push(clip);
            self.seq.tracks[dest].clips.sort_by_key(|c| c.start_us);
        }
    }

    /// The part of `clip` from timeline time `at` on.
    fn right_piece(&self, clip: &Clip, at: u64) -> Clip {
        let skip = at - clip.start_us;
        Clip {
            start_us: at,
            in_us: if self.is_still(&clip.asset) {
                0
            } else {
                clip.in_us + clip.source_offset(skip)
            },
            duration_us: clip.end_us() - at,
            ..clip.clone()
        }
    }

    /// Splits the clip on track `t` that spans `at`. The right piece gets a new id, and a link
    /// of its own shared with the right pieces of its partners (through `links`).
    fn split_track(&mut self, t: usize, at: u64, links: &mut SplitLinks) -> bool {
        let Some(index) = self.seq.tracks[t]
            .clips
            .iter()
            .position(|c| c.start_us < at && at < c.end_us())
        else {
            return false;
        };
        let clip = self.seq.tracks[t].clips[index].clone();
        let mut right = self.right_piece(&clip, at);
        right.id = self.clip_id();
        // Partners split at the same point share the right pieces' new link; a split elsewhere
        // (another cut of the same edit) gets one of its own.
        right.link = clip
            .link
            .as_ref()
            .map(|link| match links.get(&(link.clone(), at)) {
                Some(new) => new.clone(),
                None => {
                    let new = self.link_id();
                    links.insert((link.clone(), at), new.clone());
                    new
                }
            });
        // Fades stay at the outer ends.
        right.mix.fade_in_us = 0;
        self.seq.tracks[t].clips[index].duration_us = at - clip.start_us;
        self.seq.tracks[t].clips[index].mix.fade_out_us = 0;
        self.seq.tracks[t].clips.insert(index + 1, right);
        true
    }

    /// Empties `[a, b)` on track `t`: clips across it lose that part, slivers go.
    fn clear(&mut self, t: usize, a: u64, b: u64, links: &mut SplitLinks) {
        self.split_track(t, a, links);
        self.split_track(t, b, links);
        self.seq.tracks[t].clips.retain(|c| {
            let inside = c.start_us >= a && c.end_us() <= b;
            let sliver = c.duration_us < MIN_PIECE_US && (c.end_us() == a || c.start_us == b);
            !inside && !sliver
        });
    }

    /// Moves the clips of track `t` that start at or after `from` by `delta`.
    fn shift(&mut self, t: usize, from: u64, delta: i64) {
        for clip in &mut self.seq.tracks[t].clips {
            if clip.start_us >= from {
                clip.start_us = clip.start_us.saturating_add_signed(delta);
            }
        }
    }

    /// Opens `len` of empty time at `at` on every unlocked track.
    fn insert_time(&mut self, at: u64, len: u64, links: &mut SplitLinks) {
        for t in self.unlocked() {
            self.split_track(t, at, links);
            self.shift(t, at, len as i64);
        }
    }

    /// Cuts `[a, b)` out of every unlocked track and closes it up.
    fn ripple_delete(&mut self, a: u64, b: u64, links: &mut SplitLinks) {
        for t in self.unlocked() {
            self.clear(t, a, b, links);
            self.shift(t, b, -((b - a) as i64));
        }
    }

    /// The parts of `ranges` where nothing plays on any unlocked track, up to the last clip.
    fn empty_parts(&self, ranges: &[(u64, u64)]) -> Vec<(u64, u64)> {
        let mut free = merge(ranges.to_vec());
        for t in self.unlocked() {
            for clip in &self.seq.tracks[t].clips {
                free = crate::ranges::subtract(&free, &[(clip.start_us, clip.end_us())]);
            }
        }
        // Nothing after the last clip needs closing.
        let end = self.seq.duration_us();
        free.retain(|&(a, _)| a < end);
        free
    }

    /// Closes the parts of `ranges` where nothing plays on any unlocked track. Returns the
    /// closed ranges, in the coordinates from before.
    fn close_empty(&mut self, ranges: &[(u64, u64)]) -> Vec<(u64, u64)> {
        let free = self.empty_parts(ranges);
        let mut links = HashMap::new();
        for &(a, b) in free.iter().rev() {
            self.ripple_delete(a, b, &mut links);
        }
        free
    }

    fn apply(&mut self, edit: &SequenceEdit) -> Result<EditOutcome, String> {
        let magnetic = self.seq.magnetic;
        match edit {
            SequenceEdit::AddTrack { track_kind } => self.add_track(*track_kind).map(|_| ()),
            // Split up by `apply_reserving` before it gets here.
            SequenceEdit::OnNewTrack { .. } => Err("A new track's edit runs on its own".into()),
            SequenceEdit::RemoveTrack { track_id } => {
                let t = self.track_index(track_id)?;
                if self.seq.tracks[t].locked {
                    return Err("Unlock the track to remove it".into());
                }
                self.seq.tracks.remove(t);
                Ok(())
            }
            SequenceEdit::SetTrack {
                track_id,
                name,
                hidden,
                muted,
                locked,
                role,
            } => {
                let t = self.track_index(track_id)?;
                let track = &mut self.seq.tracks[t];
                if let Some(name) = name {
                    track.name = name.trim().to_string();
                }
                if let Some(hidden) = hidden {
                    track.hidden = *hidden;
                }
                if let Some(muted) = muted {
                    track.muted = *muted;
                }
                if let Some(locked) = locked {
                    track.locked = *locked;
                }
                if let Some(role) = role {
                    track.role = *role;
                }
                Ok(())
            }
            SequenceEdit::SetTrackLook { track_id, look } => {
                let t = self.track_index(track_id)?;
                if let Some(look) = look {
                    look.validate()?;
                }
                let track = &mut self.seq.tracks[t];
                if track.kind != TrackKind::Video {
                    return Err("Only a video track has a screen look".into());
                }
                track.look = *look;
                Ok(())
            }
            SequenceEdit::MoveTrack { track_id, up } => self.move_track(track_id, *up),
            SequenceEdit::PlaceAsset {
                asset_id,
                at_us,
                track_id,
                streams,
                range,
            } => self.place(asset_id, *at_us, track_id.as_deref(), streams, *range),
            SequenceEdit::MoveClips {
                clip_ids,
                delta_us,
                track_id,
                anchor_id,
            } => {
                let sounds = self.followers();
                self.move_clips(
                    clip_ids,
                    *delta_us,
                    track_id.as_deref(),
                    anchor_id.as_deref(),
                )?;
                let chosen: BTreeSet<&String> = clip_ids.iter().collect();
                self.bring_along(&sounds, |id| chosen.contains(id));
                Ok(())
            }
            SequenceEdit::TrimClip {
                clip_id,
                edge,
                to_us,
                ripple,
            } => self.trim(clip_id, *edge, *to_us, ripple.unwrap_or(magnetic)),
            SequenceEdit::Split { at_us, clip_ids } => self.split(*at_us, clip_ids),
            SequenceEdit::Duplicate { clip_ids, at_us } => self.duplicate(clip_ids, *at_us),
            SequenceEdit::Delete { clip_ids, ripple } => {
                let mut ids = self.with_partners(clip_ids)?;
                // A graphic's sound goes with it.
                let sounds: Vec<String> = self
                    .seq
                    .tracks
                    .iter()
                    .filter(|t| !t.locked)
                    .flat_map(|t| &t.clips)
                    .filter(|c| c.follows.as_ref().is_some_and(|f| ids.contains(f)))
                    .map(|c| c.id.clone())
                    .collect();
                ids.extend(sounds);
                let mut gone = Vec::new();
                for track in &mut self.seq.tracks {
                    track.clips.retain(|c| {
                        let delete = ids.contains(&c.id);
                        if delete {
                            gone.push((c.start_us, c.end_us()));
                        }
                        !delete
                    });
                }
                if ripple.unwrap_or(magnetic) {
                    let closed = self.close_empty(&gone);
                    return Ok(EditOutcome {
                        removed: closed.first().copied(),
                    });
                }
                Ok(())
            }
            SequenceEdit::DeleteRange { ranges, ripple } => {
                let mut ordered: Vec<(u64, u64)> =
                    ranges.iter().map(|r| (r.start_us, r.end_us)).collect();
                if ordered.is_empty() {
                    return Err("Choose what to cut".into());
                }
                if ordered.iter().any(|(a, b)| a >= b) {
                    return Err("A cut must have a length".into());
                }
                ordered = merge(ordered);
                let mut links = HashMap::new();
                let ripple = ripple.unwrap_or(magnetic);
                for &(a, b) in ordered.iter().rev() {
                    if ripple {
                        self.ripple_delete(a, b, &mut links);
                    } else {
                        for t in self.unlocked() {
                            self.clear(t, a, b, &mut links);
                        }
                    }
                }
                return Ok(EditOutcome {
                    removed: ripple.then(|| ordered[0]),
                });
            }
            SequenceEdit::RippleTrim { at_us, side } => {
                let edges = self.edges();
                let end = self.seq.duration_us();
                let at = (*at_us).min(end);
                let (a, b) = match side {
                    TrimSide::Previous => edges
                        .iter()
                        .rev()
                        .find(|&&e| e < at)
                        .map(|&e| (e, at))
                        .ok_or("No edit point before the playhead")?,
                    TrimSide::Next => edges
                        .iter()
                        .find(|&&e| e > at)
                        .map(|&e| (at, e))
                        .ok_or("No edit point after the playhead")?,
                };
                if a == 0 && b >= end {
                    return Err("That would remove the whole timeline".into());
                }
                let mut links = HashMap::new();
                self.ripple_delete(a, b, &mut links);
                return Ok(EditOutcome {
                    removed: Some((a, b)),
                });
            }
            SequenceEdit::Link { clip_ids } => {
                let ids: BTreeSet<&String> = clip_ids.iter().collect();
                if ids.len() < 2 {
                    return Err("Choose two or more clips to link".into());
                }
                for id in &ids {
                    let (t, _) = self.find(id)?;
                    if self.seq.tracks[t].locked {
                        return Err("That track is locked".into());
                    }
                }
                let link = self.link_id();
                for track in &mut self.seq.tracks {
                    for clip in &mut track.clips {
                        if ids.contains(&clip.id) {
                            clip.link = Some(link.clone());
                        }
                    }
                }
                Ok(())
            }
            SequenceEdit::Unlink { clip_ids } => {
                let mut links = BTreeSet::new();
                for id in clip_ids {
                    let (t, c) = self.find(id)?;
                    if self.seq.tracks[t].locked {
                        return Err("That track is locked".into());
                    }
                    if let Some(link) = &self.seq.tracks[t].clips[c].link {
                        links.insert(link.clone());
                    }
                }
                if links.is_empty() {
                    return Err("Those clips are not linked".into());
                }
                // Partners on locked tracks keep theirs (it goes once nothing shares it).
                for track in self.seq.tracks.iter_mut().filter(|t| !t.locked) {
                    for clip in &mut track.clips {
                        if clip.link.as_ref().is_some_and(|l| links.contains(l)) {
                            clip.link = None;
                        }
                    }
                }
                Ok(())
            }
            SequenceEdit::SetMagnetic { magnetic } => {
                self.seq.magnetic = *magnetic;
                Ok(())
            }
            SequenceEdit::SetClip { clip_id, fit } => {
                let (t, c) = self.find(clip_id)?;
                if self.seq.tracks[t].locked {
                    return Err("That track is locked".into());
                }
                self.seq.tracks[t].clips[c].fit = *fit;
                Ok(())
            }
            SequenceEdit::SetSound {
                clip_ids,
                gain_db,
                fade_in_us,
                fade_out_us,
                muted,
            } => {
                if clip_ids.is_empty() {
                    return Err("Name the clips".into());
                }
                for id in clip_ids {
                    let (t, c) = self.find(id)?;
                    if self.seq.tracks[t].locked {
                        return Err("That track is locked".into());
                    }
                    let clip = &mut self.seq.tracks[t].clips[c];
                    let mut mix = clip.mix;
                    if let Some(gain) = gain_db {
                        if !gain.is_finite() {
                            return Err("gainDb must be a number".into());
                        }
                        mix.gain_db = *gain;
                    }
                    mix.fade_in_us = fade_in_us.unwrap_or(mix.fade_in_us);
                    mix.fade_out_us = fade_out_us.unwrap_or(mix.fade_out_us);
                    mix.muted = muted.unwrap_or(mix.muted);
                    clip.mix = mix.clamped(clip.duration_us);
                }
                Ok(())
            }
            SequenceEdit::SetColour { clip_ids, grade } => {
                if clip_ids.is_empty() {
                    return Err("Name the clips".into());
                }
                for id in clip_ids {
                    let (t, c) = self.find(id)?;
                    let track = &mut self.seq.tracks[t];
                    if track.locked {
                        return Err("That track is locked".into());
                    }
                    if track.kind != TrackKind::Video {
                        return Err("Only a picture has a colour".into());
                    }
                    track.clips[c].grade = grade.clone().map(crate::style::Grade::clamped);
                }
                Ok(())
            }
            SequenceEdit::SetSpeed {
                clip_ids,
                speed,
                range,
                ripple,
            } => {
                let ids = match range {
                    Some(range) if clip_ids.is_empty() => self.split_out(range)?,
                    Some(_) => return Err("Give clips or a range, not both".into()),
                    None => clip_ids.clone(),
                };
                self.set_speed(&ids, *speed, ripple.unwrap_or(magnetic))
            }
            SequenceEdit::RestoreCuts { clip_ids } => self.restore_cuts(clip_ids),
            SequenceEdit::CloseGaps { at_us } => {
                let mut gaps = self.empty_parts(&[(0, self.seq.duration_us())]);
                if let Some(at) = at_us {
                    gaps.retain(|(a, b)| a <= at && at < b);
                }
                let closed = self.close_empty(&gaps);
                return Ok(EditOutcome {
                    removed: closed.first().copied(),
                });
            }
        }
        .map(|()| EditOutcome::default())
    }

    /// The recorded stretches cut from between `clip` and the next clip on its track, when they
    /// are one stream side by side. A recorder pause between them is no cut: nothing was
    /// recorded there.
    fn cut_after(&self, t: usize, c: usize) -> Option<Vec<(u64, u64)>> {
        let clips = &self.seq.tracks[t].clips;
        let (left, right) = (clips.get(c)?, clips.get(c + 1)?);
        if left.asset != right.asset
            || left.stream != right.stream
            || left.speed != right.speed
            || left.end_us() != right.start_us
            || left.out_us() + left.join_slack() >= right.in_us
            || self.is_still(&left.asset)
        {
            return None;
        }
        let cut: Vec<(u64, u64)> = self
            .asset(&left.asset)
            .ok()?
            .spans()
            .iter()
            .map(|s| (s.start_us.max(left.out_us()), s.end_us.min(right.in_us)))
            .filter(|(a, b)| b > a)
            .collect();
        (!cut.is_empty()).then_some(cut)
    }

    fn restore_cuts(&mut self, clip_ids: &[String]) -> Result<(), String> {
        // Left clips of every cut, latest first: restoring one moves only what comes after.
        let mut lefts: Vec<(u64, String)> = Vec::new();
        for (t, track) in self.seq.tracks.iter().enumerate() {
            if track.locked {
                continue;
            }
            for (c, clip) in track.clips.iter().enumerate() {
                if (clip_ids.is_empty() || clip_ids.contains(&clip.id))
                    && self.cut_after(t, c).is_some()
                {
                    lefts.push((clip.end_us(), clip.id.clone()));
                }
            }
        }
        lefts.sort_by(|a, b| b.cmp(a));
        let mut restored: BTreeSet<String> = BTreeSet::new();
        for (_, id) in lefts {
            let Ok((t, c)) = self.find(&id) else {
                continue;
            };
            // A partner's restore may have put this one back already.
            let Some(cut) = self.cut_after(t, c) else {
                continue;
            };
            let at = self.seq.tracks[t].clips[c].end_us();
            // The clip and the partners ending with it.
            let Ok(partners) = self.with_partners(std::slice::from_ref(&id)) else {
                continue;
            };
            let speed = self.seq.tracks[t].clips[c].speed;
            // Everything after moves along, and each recorded stretch comes back as a piece
            // playing at the clip's speed: across a recorder pause, the pieces stay apart as
            // they were recorded.
            let lens_of = |cut: &[(u64, u64)], speed: f64| -> Vec<u64> {
                cut.iter()
                    .map(|&(a, b)| fit_len(timeline_len(b - a, speed), speed, b - a))
                    .collect()
            };
            let lens = lens_of(&cut, speed);
            // Each partner ending here puts back its own cut, from its own source clock. A
            // partner cut differently (another source, other pauses or speed, or no cut at all)
            // has no matching media to restore, so the restore is refused rather than guessed.
            let mut group: Vec<(usize, Clip, Vec<(u64, u64)>)> = Vec::new();
            for p in &partners {
                let Ok((pt, pc)) = self.find(p) else {
                    continue;
                };
                let clip = &self.seq.tracks[pt].clips[pc];
                if clip.end_us() != at {
                    continue;
                }
                let own = if *p == id {
                    cut.clone()
                } else {
                    match self.cut_after(pt, pc) {
                        Some(own) if lens_of(&own, clip.speed) == lens => own,
                        _ => {
                            return Err(format!(
                                "A clip linked to this one on {} was cut differently, so its \
                                 media there is unknown. Unlink it to restore this cut alone.",
                                self.seq
                                    .number(&self.seq.tracks[pt].id)
                                    .unwrap_or_else(|| "another track".into())
                            ))
                        }
                    }
                };
                group.push((pt, clip.clone(), own));
            }
            let mut links = HashMap::new();
            self.insert_time(at, lens.iter().sum(), &mut links);
            let mut start = at;
            for (i, len) in lens.into_iter().enumerate() {
                let link = (group.len() > 1).then(|| self.link_id());
                for (t, member, own) in &group {
                    let piece = Clip {
                        id: self.clip_id(),
                        start_us: start,
                        in_us: own[i].0,
                        duration_us: len,
                        link: link.clone(),
                        ..member.clone()
                    };
                    restored.insert(piece.id.clone());
                    let clips = &mut self.seq.tracks[*t].clips;
                    let index = clips.partition_point(|c| c.start_us < start);
                    clips.insert(index, piece);
                }
                restored.extend(link);
                start += len;
            }
            for (_, member, _) in group {
                restored.insert(member.id);
                restored.extend(member.link);
            }
        }
        if restored.is_empty() {
            return Err("There is no cut to restore".into());
        }
        // What was one stretch is one clip again.
        for track in &mut self.seq.tracks {
            let mut i = 0;
            while i + 1 < track.clips.len() {
                let (left, right) = (&track.clips[i], &track.clips[i + 1]);
                let mine = restored.contains(&left.id)
                    || left.link.as_ref().is_some_and(|l| restored.contains(l));
                if mine && left.continues_into(right) {
                    let right = track.clips.remove(i + 1);
                    track.clips[i].duration_us += right.duration_us;
                } else {
                    i += 1;
                }
            }
        }
        Ok(())
    }

    /// Every unlocked track's clip edges, with 0.
    fn edges(&self) -> Vec<u64> {
        let mut edges: Vec<u64> = std::iter::once(0)
            .chain(
                self.seq
                    .tracks
                    .iter()
                    .filter(|t| !t.locked)
                    .flat_map(|t| t.clips.iter().flat_map(|c| [c.start_us, c.end_us()])),
            )
            .collect();
        edges.sort_unstable();
        edges.dedup();
        edges
    }

    /// Adds a track at the top of the video tracks or the bottom of the audio tracks.
    fn add_track(&mut self, kind: TrackKind) -> Result<usize, String> {
        if self.seq.tracks.iter().filter(|t| t.kind == kind).count() >= MAX_TRACKS {
            return Err(format!("Use at most {MAX_TRACKS} tracks of a kind"));
        }
        let id = format!("t{}", self.next_track);
        self.next_track += 1;
        let at = match kind {
            TrackKind::Video => self.seq.video_tracks().count(),
            TrackKind::Audio => self.seq.tracks.len(),
        };
        self.seq.tracks.insert(at, Track::new(id, kind));
        Ok(at)
    }

    fn move_track(&mut self, track_id: &str, up: bool) -> Result<(), String> {
        let t = self.track_index(track_id)?;
        let kind = self.seq.tracks[t].kind;
        // Video tracks list bottom to top (up is later); audio tracks top to bottom.
        let toward_later = match kind {
            TrackKind::Video => up,
            TrackKind::Audio => !up,
        };
        let other = if toward_later {
            Some(t + 1)
        } else {
            t.checked_sub(1)
        }
        .filter(|&o| o < self.seq.tracks.len() && self.seq.tracks[o].kind == kind)
        .ok_or("It is already at the end")?;
        self.seq.tracks.swap(t, other);
        Ok(())
    }

    /// The tracks of `kind` in stack order starting after track `from` (upwards for video,
    /// downwards for audio), or from the first when `from` is `None`.
    fn tracks_from(&self, kind: TrackKind, from: Option<usize>) -> Vec<usize> {
        let all: Vec<usize> = (0..self.seq.tracks.len())
            .filter(|&i| self.seq.tracks[i].kind == kind)
            .collect();
        match from {
            Some(f) => all.into_iter().filter(|&i| i > f).collect(),
            None => all,
        }
    }

    /// A free, unlocked track of `kind` for `[a, b)`, trying `preferred` first, then the ones
    /// after `after`; a new one when none is free.
    fn free_track(
        &mut self,
        kind: TrackKind,
        after: Option<usize>,
        a: u64,
        b: u64,
        taken: &[usize],
    ) -> Result<usize, String> {
        for t in self.tracks_from(kind, after) {
            let track = &self.seq.tracks[t];
            if !track.locked && !taken.contains(&t) && track.is_free(a, b) {
                return Ok(t);
            }
        }
        self.add_track(kind)
    }

    fn place(
        &mut self,
        asset_id: &str,
        at: u64,
        track_id: Option<&str>,
        streams: &[String],
        range: Option<SourceRange>,
    ) -> Result<(), String> {
        let asset = self.asset(asset_id)?;
        let chosen: Vec<&super::Stream> = asset
            .streams
            .iter()
            .filter(|s| streams.is_empty() || streams.contains(&s.id))
            .collect();
        if chosen.is_empty() {
            return Err("Nothing of that media to place".into());
        }
        // The pieces of the asset to place, back to back: a recording between its pauses.
        let pieces: Vec<(u64, u64)> = if asset.is_still() {
            let len = range.map_or(IMAGE_CLIP_US, |r| r.end_us.saturating_sub(r.start_us));
            vec![(0, len.min(asset.duration_us))]
        } else {
            let want = range.unwrap_or(SourceRange {
                start_us: 0,
                end_us: asset.default_clip_us(),
            });
            asset
                .spans()
                .iter()
                .map(|s| (s.start_us.max(want.start_us), s.end_us.min(want.end_us)))
                .filter(|(a, b)| b > a)
                .collect()
        };
        let total: u64 = pieces.iter().map(|(a, b)| b - a).sum();
        if total == 0 {
            return Err("That part of the media is empty".into());
        }
        let first_kind = match chosen[0].kind {
            StreamKind::Picture => TrackKind::Video,
            StreamKind::Sound => TrackKind::Audio,
        };
        // The track it is dropped on takes the first stream of its kind.
        let drop = match track_id {
            Some(id) => {
                let t = self.track_index(id)?;
                if self.seq.tracks[t].locked {
                    return Err("That track is locked".into());
                }
                Some(t)
            }
            // Not dropped on a track: the first one with room, else a new one.
            None => None,
        };
        let drop = match drop {
            Some(t) => t,
            None => self.free_track(first_kind, None, at, at + total, &[])?,
        };
        let drop_kind = self.seq.tracks[drop].kind;
        let mut links = HashMap::new();
        if !self.seq.tracks[drop].is_free(at, at + total) {
            if self.seq.magnetic {
                self.insert_time(at, total, &mut links);
            } else {
                self.clear(drop, at, at + total, &mut links);
            }
        }
        // Each stream's track: the drop track for the first of its kind, then free ones after
        // the last one used (by id: adding a track moves the others' indices).
        let drop_id = self.seq.tracks[drop].id.clone();
        let mut placed: Vec<(String, String)> = Vec::new(); // (stream, track id)
        for stream in &chosen {
            let kind = match stream.kind {
                StreamKind::Picture => TrackKind::Video,
                StreamKind::Sound => TrackKind::Audio,
            };
            let track = if kind == drop_kind && !placed.iter().any(|(_, id)| *id == drop_id) {
                drop_id.clone()
            } else {
                let taken: Vec<usize> = placed
                    .iter()
                    .map(|(_, id)| self.track_index(id))
                    .collect::<Result<_, _>>()?;
                let after = taken
                    .iter()
                    .copied()
                    .filter(|&i| self.seq.tracks[i].kind == kind)
                    .max();
                let t = self.free_track(kind, after, at, at + total, &taken)?;
                self.seq.tracks[t].id.clone()
            };
            placed.push((stream.id.clone(), track));
        }
        let mut start = at;
        for (in_us, out_us) in pieces {
            let link = (placed.len() > 1).then(|| self.link_id());
            for (stream, track) in &placed {
                let t = self.track_index(track)?;
                let clip = Clip {
                    mix: Default::default(),
                    grade: None,
                    id: self.clip_id(),
                    asset: asset_id.into(),
                    stream: stream.clone(),
                    start_us: start,
                    in_us,
                    duration_us: out_us - in_us,
                    link: link.clone(),
                    follows: None,
                    fit: Fit::Contain,
                    speed: 1.0,
                };
                self.seq.tracks[t].clips.push(clip);
                self.seq.tracks[t].clips.sort_by_key(|c| c.start_us);
            }
            start += out_us - in_us;
        }
        Ok(())
    }

    fn move_clips(
        &mut self,
        clip_ids: &[String],
        delta: i64,
        track_id: Option<&str>,
        anchor_id: Option<&str>,
    ) -> Result<(), String> {
        let ids = self.with_partners(clip_ids)?;
        if ids.is_empty() {
            return Err("Choose clips to move".into());
        }
        // Which track each moved clip goes to: the anchor to `track_id`, the others of its kind
        // by as many tracks, the rest staying.
        let kind_index = |seq: &Sequence, t: usize| {
            seq.tracks[..t]
                .iter()
                .filter(|x| x.kind == seq.tracks[t].kind)
                .count()
        };
        let mut offset = 0i64;
        let mut offset_kind = None;
        if let (Some(track), Some(anchor)) = (track_id, anchor_id) {
            let (at, _) = self.find(anchor)?;
            let to = self.track_index(track)?;
            if self.seq.tracks[to].kind != self.seq.tracks[at].kind {
                return Err(match self.seq.tracks[at].kind {
                    TrackKind::Video => "Pictures go on video tracks".into(),
                    TrackKind::Audio => "Sound goes on audio tracks".into(),
                });
            }
            if self.seq.tracks[to].locked {
                return Err("That track is locked".into());
            }
            offset = kind_index(&self.seq, to) as i64 - kind_index(&self.seq, at) as i64;
            offset_kind = Some(self.seq.tracks[at].kind);
        }
        let mut moved: Vec<(TrackKind, i64, Clip)> = Vec::new(); // (kind, kind index, clip)
        let mut vacated = Vec::new();
        for t in 0..self.seq.tracks.len() {
            let kind = self.seq.tracks[t].kind;
            let index = kind_index(&self.seq, t) as i64;
            let target = if offset_kind == Some(kind) {
                index + offset
            } else {
                index
            };
            let clips = std::mem::take(&mut self.seq.tracks[t].clips);
            for clip in clips {
                if ids.contains(&clip.id) {
                    vacated.push((clip.start_us, clip.end_us()));
                    moved.push((kind, target, clip));
                } else {
                    self.seq.tracks[t].clips.push(clip);
                }
            }
        }
        if moved.iter().any(|(_, index, _)| *index < 0) {
            return Err("There is no track there".into());
        }
        let block_start = moved.iter().map(|(_, _, c)| c.start_us).min().unwrap_or(0);
        let block_end = moved.iter().map(|(_, _, c)| c.end_us()).max().unwrap_or(0);
        let delta = delta.max(-(block_start as i64));
        let target = block_start.saturating_add_signed(delta);
        let mut links = HashMap::new();
        let dest = if self.seq.magnetic {
            let closed = self.close_empty(&vacated);
            after_closing(target, &closed)
        } else {
            target
        };
        // Tracks for the clips, made when missing (moving above the top track).
        let mut placed: Vec<(usize, Clip)> = Vec::new();
        for (kind, index, mut clip) in moved {
            while self.seq.tracks.iter().filter(|t| t.kind == kind).count() as i64 <= index {
                self.add_track(kind)?;
            }
            let t = (0..self.seq.tracks.len())
                .filter(|&i| self.seq.tracks[i].kind == kind)
                .nth(index as usize)
                .unwrap();
            if self.seq.tracks[t].locked {
                return Err("That track is locked".into());
            }
            clip.start_us = dest + (clip.start_us - block_start);
            placed.push((t, clip));
        }
        let occupied = placed
            .iter()
            .any(|(t, c)| !self.seq.tracks[*t].is_free(c.start_us, c.end_us()));
        if occupied {
            if self.seq.magnetic {
                self.insert_time(dest, block_end - block_start, &mut links);
            } else {
                for (t, c) in &placed {
                    self.clear(*t, c.start_us, c.end_us(), &mut links);
                }
            }
        }
        for (t, clip) in placed {
            self.seq.tracks[t].clips.push(clip);
            self.seq.tracks[t].clips.sort_by_key(|c| c.start_us);
        }
        Ok(())
    }

    fn duplicate(&mut self, clip_ids: &[String], at_us: Option<u64>) -> Result<(), String> {
        let ids = self.with_partners(clip_ids)?;
        if ids.is_empty() {
            return Err("Choose clips to duplicate".into());
        }
        let mut copies: Vec<(String, Clip)> = Vec::new(); // (track id, clip)
        for track in &self.seq.tracks {
            for clip in track.clips.iter().filter(|c| ids.contains(&c.id)) {
                if track.locked {
                    return Err("That track is locked".into());
                }
                copies.push((track.id.clone(), clip.clone()));
            }
        }
        let start = copies.iter().map(|(_, c)| c.start_us).min().unwrap_or(0);
        let end = copies.iter().map(|(_, c)| c.end_us()).max().unwrap_or(0);
        let len = end - start;
        // Where the copies start: right after the clips, or where they are pasted.
        let to = at_us.unwrap_or(end);
        let mut new_links: HashMap<String, String> = HashMap::new();
        let mut placed = Vec::new();
        for (track, mut clip) in copies {
            clip.id = self.clip_id();
            clip.follows = None;
            if let Some(old) = clip.link.take() {
                let link = match new_links.get(&old) {
                    Some(link) => link.clone(),
                    None => {
                        let link = self.link_id();
                        new_links.insert(old, link.clone());
                        link
                    }
                };
                clip.link = Some(link);
            }
            clip.start_us = clip.start_us - start + to;
            placed.push((self.track_index(&track)?, clip));
        }
        let mut links = HashMap::new();
        let occupied = placed
            .iter()
            .any(|(t, c)| !self.seq.tracks[*t].is_free(c.start_us, c.end_us()));
        if occupied {
            if self.seq.magnetic {
                self.insert_time(to, len, &mut links);
            } else {
                for (t, c) in &placed {
                    self.clear(*t, c.start_us, c.end_us(), &mut links);
                }
            }
        }
        for (t, clip) in placed {
            self.seq.tracks[t].clips.push(clip);
            self.seq.tracks[t].clips.sort_by_key(|c| c.start_us);
        }
        Ok(())
    }

    fn trim(&mut self, clip_id: &str, edge: Edge, to: u64, ripple: bool) -> Result<(), String> {
        let (t, c) = self.find(clip_id)?;
        if self.seq.tracks[t].locked {
            return Err("That track is locked".into());
        }
        let clip = self.seq.tracks[t].clips[c].clone();
        let old = match edge {
            Edge::Start => clip.start_us,
            Edge::End => clip.end_us(),
        };
        // The clip and the partners whose same edge is at the same place.
        let group: Vec<String> = self
            .with_partners(std::slice::from_ref(&clip.id))?
            .into_iter()
            .filter(|id| {
                self.seq.clip(id).is_some_and(|(_, p)| match edge {
                    Edge::Start => p.start_us == old,
                    Edge::End => p.end_us() == old,
                })
            })
            .collect();
        let members: Vec<(usize, usize)> = group
            .iter()
            .map(|id| self.find(id))
            .collect::<Result<_, _>>()?;
        let mut links = HashMap::new();
        let shrinking = match edge {
            Edge::Start => to > old,
            Edge::End => to < old,
        };
        if to == old {
            return Err("Nothing changed".into());
        }
        if shrinking {
            let d = to.abs_diff(old);
            if members
                .iter()
                .any(|&(t, c)| self.seq.tracks[t].clips[c].duration_us <= d)
            {
                return Err("A clip can't be trimmed away; delete it instead".into());
            }
            for &(t, c) in &members {
                let still = self.is_still(&self.seq.tracks[t].clips[c].asset);
                let member = &mut self.seq.tracks[t].clips[c];
                if edge == Edge::Start {
                    member.start_us += d;
                    if !still {
                        member.in_us += member.source_offset(d);
                    }
                }
                member.duration_us -= d;
            }
            if ripple {
                let freed = match edge {
                    Edge::Start => (old, to),
                    Edge::End => (to, old),
                };
                self.close_empty(&[freed]);
            }
            return Ok(());
        }
        // Lengthening: as far as every member's media goes.
        let mut d = to.abs_diff(old);
        for &(t, c) in &members {
            let member = &self.seq.tracks[t].clips[c];
            let asset = self.asset(&member.asset)?;
            let room = if asset.is_still() {
                asset.duration_us.saturating_sub(member.duration_us)
            } else {
                let span = asset
                    .span_at(member.in_us)
                    .ok_or("That clip's media is missing")?;
                // The media left, as timeline time at the clip's speed.
                let media = match edge {
                    Edge::Start => member.in_us - span.start_us,
                    Edge::End => span.end_us.saturating_sub(member.out_us()),
                };
                let longest = timeline_len(member.source_len_us() + media, member.speed);
                fit_len(longest, member.speed, member.source_len_us() + media)
                    .saturating_sub(member.duration_us)
            };
            d = d.min(room);
        }
        if edge == Edge::Start && !ripple {
            d = d.min(old);
        }
        let range = |d: u64| match edge {
            Edge::Start => (old - d.min(old), old),
            Edge::End => (old, old + d),
        };
        let free = |editor: &Self, d: u64| {
            let (a, b) = range(d);
            members
                .iter()
                .all(|&(t, _)| editor.seq.tracks[t].is_free(a, b))
        };
        if d > 0 && !free(self, d) {
            if ripple {
                // Make room: everything from the edge on moves along.
                self.insert_time(old, d, &mut links);
            } else {
                // Only as far as the nearest clip in the way.
                d = members
                    .iter()
                    .map(|&(t, c)| {
                        let track = &self.seq.tracks[t];
                        match edge {
                            Edge::Start => {
                                let before = track.clips[..c].last().map_or(0, Clip::end_us);
                                old - before.min(old)
                            }
                            Edge::End => {
                                let after = track.clips.get(c + 1).map_or(u64::MAX, |n| n.start_us);
                                after - old
                            }
                        }
                    })
                    .min()
                    .unwrap_or(0)
                    .min(d);
            }
        }
        if d == 0 {
            return Err(match edge {
                Edge::End => "There's no more media after this clip, or no room for it".into(),
                Edge::Start => "There's no more media before this clip, or no room for it".into(),
            });
        }
        // Positions may have moved with the room made: find the members again.
        let members: Vec<(usize, usize)> = group
            .iter()
            .map(|id| self.find(id))
            .collect::<Result<_, _>>()?;
        for (t, c) in members {
            let still = self.is_still(&self.seq.tracks[t].clips[c].asset);
            let member = &mut self.seq.tracks[t].clips[c];
            let out = member.out_us();
            member.duration_us += d;
            if edge == Edge::Start {
                // After making room the clip moved right by `d`; either way it now starts at
                // `old - d` or (rippled) stays at `old`. Its media still ends where it did.
                member.start_us = member.start_us.saturating_sub(d);
                if !still {
                    member.in_us = out - member.source_len_us();
                }
            }
        }
        Ok(())
    }

    /// Each clip keeps where it starts and the media it plays, and its length follows the
    /// speed. Shorter clips leave room (closed up when rippling); longer ones make room after
    /// themselves when rippling, else play as far as the next clip lets them.
    fn set_speed(&mut self, clip_ids: &[String], speed: f64, ripple: bool) -> Result<(), String> {
        if !(MIN_SPEED..=MAX_SPEED).contains(&speed) {
            return Err(format!("Choose a speed from {MIN_SPEED}x to {MAX_SPEED}x"));
        }
        // Speeds are kept to a thousandth, so 1/3 and 33.3% are one speed.
        let speed = (speed * 1000.0).round() / 1000.0;
        let ids = self.with_partners(clip_ids)?;
        // (id, media it plays, new length)
        let mut changes: Vec<(String, u64, u64)> = Vec::new();
        for id in &ids {
            let (t, c) = self.find(id)?;
            let clip = &self.seq.tracks[t].clips[c];
            if self.is_still(&clip.asset) {
                continue;
            }
            let media = clip.source_len_us();
            let len = fit_len(timeline_len(media, speed), speed, media).max(1);
            changes.push((id.clone(), media, len));
        }
        if changes.is_empty() {
            return Err("A picture has no speed: drag its edge to show it longer".into());
        }
        let mut freed = Vec::new();
        let mut growing: Vec<(u64, u64, String)> = Vec::new(); // (end, growth, id)
        for (id, _, len) in &changes {
            let (t, c) = self.find(id)?;
            let clip = &mut self.seq.tracks[t].clips[c];
            clip.speed = speed;
            if *len <= clip.duration_us {
                freed.push((clip.start_us + len, clip.end_us()));
                clip.duration_us = *len;
            } else {
                growing.push((clip.end_us(), len - clip.duration_us, id.clone()));
            }
        }
        if ripple {
            self.close_empty(&freed);
        }
        // Latest first, the clips ending together (linked picture and sound) as one: the room
        // made after one does not move those before it.
        growing.sort_by(|a, b| b.cmp(a));
        let mut done = 0;
        while done < growing.len() {
            let (_, growth, ref id) = growing[done];
            let end = self
                .find(id)
                .map(|(t, c)| self.seq.tracks[t].clips[c].end_us())?;
            let group: Vec<String> = growing[done..]
                .iter()
                .take_while(|(e, g, _)| (*e, *g) == (growing[done].0, growth))
                .map(|(_, _, id)| id.clone())
                .collect();
            done += group.len();
            let members: Vec<(usize, usize)> = group
                .iter()
                .map(|id| self.find(id))
                .collect::<Result<_, _>>()?;
            let free = members
                .iter()
                .all(|&(t, _)| self.seq.tracks[t].is_free(end, end + growth));
            let mut d = growth;
            if !free {
                if ripple {
                    let mut links = HashMap::new();
                    self.insert_time(end, growth, &mut links);
                } else {
                    d = members
                        .iter()
                        .map(|&(t, c)| {
                            self.seq.tracks[t]
                                .clips
                                .get(c + 1)
                                .map_or(u64::MAX, |n| n.start_us.saturating_sub(end))
                        })
                        .min()
                        .unwrap_or(0)
                        .min(growth);
                }
            }
            for id in &group {
                let (t, c) = self.find(id)?;
                self.seq.tracks[t].clips[c].duration_us += d;
            }
        }
        Ok(())
    }

    /// Splits every unlocked track at `range`'s ends and lists the clips inside it that can
    /// change speed (graphics and pictures left out).
    fn split_out(&mut self, range: &EditedRange) -> Result<Vec<String>, String> {
        if range.end_us <= range.start_us {
            return Err("A range runs from a time to a later one".into());
        }
        let mut links = HashMap::new();
        for at in [range.start_us, range.end_us] {
            for t in self.unlocked() {
                let graphic = self.seq.tracks[t]
                    .clip_at(at)
                    .is_some_and(|c| self.is_graphic(&c.asset));
                if !graphic {
                    self.split_track(t, at, &mut links);
                }
            }
        }
        let ids: Vec<String> = self
            .unlocked()
            .into_iter()
            .flat_map(|t| self.seq.tracks[t].clips.iter())
            .filter(|c| range.start_us <= c.start_us && c.end_us() <= range.end_us)
            .filter(|c| !self.is_still(&c.asset))
            .map(|c| c.id.clone())
            .collect();
        if ids.is_empty() {
            return Err("No clip with sound or moving pictures plays there".into());
        }
        Ok(ids)
    }

    fn split(&mut self, at: u64, clip_ids: &[String]) -> Result<(), String> {
        let tracks: Vec<usize> = if clip_ids.is_empty() {
            // Graphics are never split; the other tracks are.
            self.unlocked()
                .into_iter()
                .filter(|&t| {
                    !self.seq.tracks[t]
                        .clip_at(at)
                        .is_some_and(|c| self.is_graphic(&c.asset))
                })
                .collect()
        } else {
            let ids = self.with_partners(clip_ids)?;
            let mut tracks: Vec<usize> = ids
                .iter()
                .map(|id| self.find(id).map(|(t, _)| t))
                .collect::<Result<_, _>>()?;
            if ids.iter().any(|id| {
                self.find(id)
                    .is_ok_and(|(t, c)| self.is_graphic(&self.seq.tracks[t].clips[c].asset))
            }) {
                return Err("A graphic can't be split: change its length instead".into());
            }
            tracks.sort_unstable();
            tracks.dedup();
            // Only the chosen clips: a track's other clip at `at` is one of them or none.
            tracks.retain(|&t| {
                self.seq.tracks[t]
                    .clip_at(at)
                    .is_some_and(|c| ids.contains(&c.id))
            });
            tracks
        };
        let mut links = HashMap::new();
        let mut any = false;
        for t in tracks {
            any |= self.split_track(t, at, &mut links);
        }
        if !any {
            return Err("There's no clip to split here".into());
        }
        Ok(())
    }
}

/// The longest timeline length up to `len` that plays no more than `source_max` of media at
/// `speed` (rounding can take a microsecond more).
fn fit_len(len: u64, speed: f64, source_max: u64) -> u64 {
    let mut len = len;
    while len > 0 && source_len(len, speed) > source_max {
        len -= 1;
    }
    len
}

/// Where position `t` (before) is after the `closed` ranges (before, disjoint) closed up.
fn after_closing(t: u64, closed: &[(u64, u64)]) -> u64 {
    let mut shift = 0;
    for &(a, b) in closed {
        if t >= b {
            shift += b - a;
        } else if t > a {
            return a - shift;
        }
    }
    t - shift
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sequence::tests::{image, recording, video};

    const S: u64 = 1_000_000;

    fn run(seq: &Sequence, assets: &[Asset], edit: SequenceEdit) -> Sequence {
        apply(seq, assets, &edit)
            .unwrap_or_else(|e| panic!("{edit:?}: {e}"))
            .0
    }

    /// (track number, asset, stream, start, in, length) for every clip, in track order.
    fn layout(seq: &Sequence) -> Vec<(String, String, u64, u64, u64)> {
        seq.tracks
            .iter()
            .flat_map(|t| {
                let n = seq.number(&t.id).unwrap();
                t.clips.iter().map(move |c| {
                    (
                        n.clone(),
                        c.stream.clone(),
                        c.start_us / 1000,
                        c.in_us / 1000,
                        c.duration_us / 1000,
                    )
                })
            })
            .collect()
    }

    fn rec_project() -> (Vec<Asset>, Sequence) {
        let assets = vec![recording("rec", 10 * S, &[])];
        let seq = starting_sequence(&assets, "rec").unwrap();
        (assets, seq)
    }

    fn clip_on(seq: &Sequence, number: &str, at: u64) -> String {
        let track = seq
            .tracks
            .iter()
            .find(|t| seq.number(&t.id).unwrap() == number)
            .unwrap();
        track.clip_at(at).unwrap().id.clone()
    }

    fn cut(ranges: &[(u64, u64)]) -> SequenceEdit {
        SequenceEdit::DeleteRange {
            ranges: ranges
                .iter()
                .map(|&(start_us, end_us)| EditedRange { start_us, end_us })
                .collect(),
            ripple: None,
        }
    }

    /// A 10 s recording with a graphic on a track above it from 4 s to 6 s.
    fn with_graphic() -> (Vec<Asset>, Sequence, String) {
        let (mut assets, seq) = rec_project();
        let mut graphic = image("g");
        graphic.kind = crate::sequence::AssetKind::Graphic;
        assets.push(graphic);
        let seq = run(
            &seq,
            &assets,
            SequenceEdit::AddTrack {
                track_kind: TrackKind::Video,
            },
        );
        let top = seq.video_tracks().last().unwrap().id.clone();
        let seq = run(
            &seq,
            &assets,
            SequenceEdit::PlaceAsset {
                asset_id: "g".into(),
                at_us: 4 * S,
                track_id: Some(top.clone()),
                streams: Vec::new(),
                range: Some(SourceRange {
                    start_us: 0,
                    end_us: 2 * S,
                }),
            },
        );
        let id = clip_on(&seq, "V3", 5 * S);
        (assets, seq, id)
    }

    /// SND-14: a sound that came with a graphic goes where the graphic goes.
    #[test]
    fn a_graphics_sound_follows_it() {
        let (assets, mut seq, graphic) = with_graphic();
        let mut sound = seq
            .tracks
            .iter()
            .find(|t| t.kind == TrackKind::Audio)
            .unwrap()
            .clips[0]
            .clone();
        sound.id = "c90".into();
        sound.link = None;
        sound.start_us = 4 * S - 100_000;
        sound.duration_us = S;
        sound.follows = Some(graphic.clone());
        let mut effects = Track::new("t90".into(), TrackKind::Audio);
        effects.name = crate::sound_library::TRACK_NAME.into();
        effects.role = Some(Role::Effects);
        effects.clips.push(sound);
        seq.tracks.push(effects);
        let at = |seq: &Sequence| seq.clip("c90").map(|(_, c)| c.start_us);
        let shift = |ids: &[&str], delta_us: i64| SequenceEdit::MoveClips {
            clip_ids: ids.iter().map(|i| i.to_string()).collect(),
            delta_us,
            track_id: None,
            anchor_id: None,
        };

        let moved = run(&seq, &assets, shift(&[&graphic], 2 * S as i64));
        assert_eq!(at(&moved), Some(6 * S - 100_000));
        // Both chosen: it moves once.
        let both = run(&seq, &assets, shift(&[&graphic, "c90"], S as i64));
        assert_eq!(at(&both), Some(5 * S - 100_000));
        // The sound alone: the graphic stays, and the new distance is kept from then on.
        let alone = run(&seq, &assets, shift(&["c90"], 300_000));
        assert_eq!(alone.clip(&graphic).unwrap().1.start_us, 4 * S);
        let later = run(&alone, &assets, shift(&[&graphic], S as i64));
        assert_eq!(at(&later), Some(5 * S + 200_000));
        // Something else on its track is in the way: it stays, and nothing is written over.
        let mut busy = seq.clone();
        let mut other = seq.clip("c90").unwrap().1.clone();
        other.id = "c91".into();
        other.follows = None;
        other.start_us = 6 * S;
        busy.tracks.last_mut().unwrap().clips.push(other);
        let moved = run(&busy, &assets, shift(&[&graphic], 2 * S as i64));
        assert_eq!(at(&moved), Some(4 * S - 100_000));
        assert_eq!(moved.clip("c91").unwrap().1.start_us, 6 * S);
        // A copy of the graphic has no claim on it; deleting the graphic takes it.
        let gone = run(
            &seq,
            &assets,
            SequenceEdit::Delete {
                clip_ids: vec![graphic.clone()],
                ripple: Some(false),
            },
        );
        assert_eq!(at(&gone), None);
        let kept = run(
            &seq,
            &assets,
            SequenceEdit::Delete {
                clip_ids: vec!["c90".into()],
                ripple: Some(false),
            },
        );
        assert!(kept.clip(&graphic).is_some());
    }

    #[test]
    fn a_sound_effects_track_the_app_added_goes_once_empty() {
        let (assets, mut seq) = rec_project();
        let sound = seq
            .tracks
            .iter()
            .find(|t| t.kind == TrackKind::Audio)
            .and_then(|t| t.clips.first())
            .unwrap()
            .clone();
        let mut add = |id: &str, name: &str, filled: bool| {
            let mut track = Track::new(id.into(), TrackKind::Audio);
            track.name = name.into();
            track.role = Some(crate::sequence::Role::Effects);
            if filled {
                track.clips.push(crate::sequence::Clip {
                    id: format!("{id}-clip"),
                    link: None,
                    follows: None,
                    ..sound.clone()
                });
            }
            seq.tracks.push(track);
        };
        add("app", crate::sound_library::TRACK_NAME, true);
        add("hype", crate::hype::TRACK_NAME, true);
        add("mine", "My hits", true);
        add("empty", crate::hype::TRACK_NAME, false);
        let has = |seq: &Sequence, id: &str| seq.track(id).is_some();
        let delete = |seq: &Sequence, ids: &[&str]| {
            run(
                seq,
                &assets,
                SequenceEdit::Delete {
                    clip_ids: ids.iter().map(|id| id.to_string()).collect(),
                    ripple: Some(false),
                },
            )
        };
        let after = delete(&seq, &["app-clip", "mine-clip"]);
        assert!(!has(&after, "app"), "the app's own track goes");
        assert!(has(&after, "hype"), "one with clips stays");
        assert!(has(&after, "mine"), "one the user named stays");
        assert!(has(&after, "empty"), "one that was empty before stays");
    }

    #[test]
    fn placing_on_a_new_track_is_one_edit() {
        let (mut assets, seq) = rec_project();
        assets.push(image("i"));
        let place = |track_kind| SequenceEdit::OnNewTrack {
            track_kind,
            edit: Box::new(SequenceEdit::PlaceAsset {
                asset_id: "i".into(),
                at_us: 2 * S,
                track_id: None,
                streams: Vec::new(),
                range: None,
            }),
        };
        let (next, _) = apply(&seq, &assets, &place(TrackKind::Video)).unwrap();
        let top = next.video_tracks().last().unwrap();
        assert!(!seq.tracks.iter().any(|t| t.id == top.id));
        assert_eq!(top.clips.len(), 1);
        // A picture on a new audio track fails, and leaves no track behind.
        assert!(apply(&seq, &assets, &place(TrackKind::Audio)).is_err());
    }

    #[test]
    fn cuts_skip_the_time_a_graphic_plays_over() {
        let (assets, seq, graphic) = with_graphic();
        // Wholly inside: refused.
        let inside = apply(&seq, &assets, &cut(&[(4 * S + 200_000, 5 * S)])).unwrap_err();
        assert_eq!(inside, GRAPHIC_IN_THE_WAY);
        // Across both edges: only the parts outside go, and that is what is said beforehand.
        assert_eq!(
            cut_outside_graphics(&seq, &assets, &[(3 * S, 7 * S)]),
            [(3 * S, 4 * S), (6 * S, 7 * S)]
        );
        let seq = run(&seq, &assets, cut(&[(3 * S, 7 * S)]));
        assert_eq!(seq.duration_us(), 8 * S);
        let (_, clip) = seq.clip(&graphic).unwrap();
        assert_eq!((clip.start_us, clip.duration_us), (3 * S, 2 * S));
        // What plays under it is the same moment of the recording as before.
        let screen = seq.tracks[0].clip_at(3 * S).unwrap();
        assert_eq!(screen.local_us(3 * S), Some(4 * S));
    }

    /// CUT-2: a late cut chopped a 1.1 s hit to 0.2 s (26 Dec).
    #[test]
    fn a_short_effect_that_began_before_a_cut_plays_out() {
        let (assets, mut seq, _) = with_graphic();
        let mut hit = seq
            .tracks
            .iter()
            .find(|t| t.kind == TrackKind::Audio)
            .unwrap()
            .clips[0]
            .clone();
        hit.id = "c90".into();
        hit.link = None;
        hit.start_us = S;
        hit.duration_us = 1_100_000;
        let mut riser = hit.clone();
        riser.id = "c91".into();
        riser.start_us = 6 * S + 500_000;
        riser.duration_us = 3_500_000;
        let mut effects = Track::new("t90".into(), TrackKind::Audio);
        effects.name = crate::sound_library::TRACK_NAME.into();
        effects.role = Some(Role::Effects);
        effects.clips = vec![hit, riser];
        seq.tracks.push(effects);
        // The hit plays out; the long riser is cut like any sound.
        assert_eq!(
            cut_outside_graphics(&seq, &assets, &[(1_200_000, 3 * S), (8 * S, 9 * S)]),
            [(2_100_000, 3 * S), (8 * S, 9 * S)]
        );
        let cut_seq = run(&seq, &assets, cut(&[(1_200_000, 3 * S)]));
        assert_eq!(cut_seq.clip("c90").unwrap().1.duration_us, 1_100_000);
        // A cut wholly under the hit is refused with its own reason.
        let inside = apply(&seq, &assets, &cut(&[(1_200_000, 2 * S)])).unwrap_err();
        assert_eq!(inside, EFFECT_IN_THE_WAY);
        // One that starts inside the cut goes with it.
        assert_eq!(
            cut_outside_graphics(&seq, &assets, &[(500_000, 3 * S)]),
            [(500_000, 3 * S)]
        );
    }

    #[test]
    fn cuts_before_a_graphic_move_it_along() {
        let (assets, seq, graphic) = with_graphic();
        let seq = run(&seq, &assets, cut(&[(S, 2 * S)]));
        let (_, clip) = seq.clip(&graphic).unwrap();
        assert_eq!((clip.start_us, clip.duration_us), (3 * S, 2 * S));
    }

    #[test]
    fn graphics_are_never_split_or_trimmed_away_by_other_edits() {
        let (assets, seq, graphic) = with_graphic();
        // Splitting everything at 5 s passes the graphic by.
        let split = run(
            &seq,
            &assets,
            SequenceEdit::Split {
                at_us: 5 * S,
                clip_ids: Vec::new(),
            },
        );
        assert_eq!(split.clip(&graphic).unwrap().1.duration_us, 2 * S);
        // Asking to split the graphic itself is refused.
        assert!(apply(
            &seq,
            &assets,
            &SequenceEdit::Split {
                at_us: 5 * S,
                clip_ids: vec![graphic.clone()],
            }
        )
        .is_err());
        // A ripple trim that would cut into it is refused.
        let split = run(
            &seq,
            &assets,
            SequenceEdit::Split {
                at_us: 5 * S,
                clip_ids: vec![clip_on(&seq, "V1", 5 * S)],
            },
        );
        let trim = apply(
            &split,
            &assets,
            &SequenceEdit::RippleTrim {
                at_us: 4 * S + 500_000,
                side: TrimSide::Next,
            },
        );
        assert_eq!(trim.unwrap_err(), GRAPHIC_IN_THE_WAY);
        // Its own length still changes when asked.
        let longer = run(
            &seq,
            &assets,
            SequenceEdit::TrimClip {
                clip_id: graphic.clone(),
                edge: Edge::End,
                to_us: 7 * S,
                ripple: None,
            },
        );
        assert_eq!(longer.clip(&graphic).unwrap().1.duration_us, 3 * S);
    }

    #[test]
    fn a_recording_starts_as_linked_clips_on_v1_v2_a1_a2() {
        let (_, seq) = rec_project();
        assert_eq!(
            layout(&seq),
            vec![
                ("V1".into(), "screen".into(), 0, 0, 10_000),
                ("V2".into(), "webcam".into(), 0, 0, 10_000),
                ("A1".into(), "mic".into(), 0, 0, 10_000),
                ("A2".into(), "system".into(), 0, 0, 10_000),
            ]
        );
        let links: BTreeSet<_> = seq.clips().map(|(_, c)| c.link.clone()).collect();
        assert_eq!(links.len(), 1, "all four linked");
        assert!(links.iter().all(Option::is_some));
    }

    #[test]
    fn a_paused_recording_starts_as_one_linked_set_per_span() {
        let assets = vec![recording("rec", 10 * S, &[(4 * S, 5 * S)])];
        let seq = starting_sequence(&assets, "rec").unwrap();
        let v1: Vec<_> = layout(&seq).into_iter().filter(|c| c.0 == "V1").collect();
        assert_eq!(
            v1,
            vec![
                ("V1".into(), "screen".into(), 0, 0, 4_000),
                ("V1".into(), "screen".into(), 4_000, 5_000, 5_000),
            ]
        );
        let first = seq.tracks[0].clips[0].link.clone();
        let second = seq.tracks[0].clips[1].link.clone();
        assert_ne!(first, second);
    }

    #[test]
    fn cutting_time_ripples_every_track_and_splits_linked_sets() {
        let (assets, seq) = rec_project();
        let seq = run(&seq, &assets, cut(&[(2 * S, 3 * S)]));
        assert_eq!(seq.duration_us(), 9 * S);
        for track in &seq.tracks {
            let parts: Vec<_> = track
                .clips
                .iter()
                .map(|c| (c.start_us, c.in_us, c.duration_us))
                .collect();
            assert_eq!(parts, vec![(0, 0, 2 * S), (2 * S, 3 * S, 7 * S)]);
        }
        // Left pieces stay linked together, and right pieces together, apart from the left.
        let left: BTreeSet<_> = seq.tracks.iter().map(|t| t.clips[0].link.clone()).collect();
        let right: BTreeSet<_> = seq.tracks.iter().map(|t| t.clips[1].link.clone()).collect();
        assert_eq!((left.len(), right.len()), (1, 1));
        assert_ne!(left, right);
    }

    #[test]
    fn a_duplicate_follows_its_clips_with_their_sound_and_partners() {
        let (assets, seq) = rec_project();
        // Keep 2 s to 4 s, with its sound turned down, and duplicate it.
        let seq = run(&seq, &assets, cut(&[(0, 2 * S), (4 * S, 10 * S)]));
        let picture = clip_on(&seq, "V1", 0);
        let seq = run(
            &seq,
            &assets,
            SequenceEdit::SetSound {
                clip_ids: vec![picture.clone()],
                gain_db: Some(-6.0),
                fade_in_us: None,
                fade_out_us: None,
                muted: None,
            },
        );
        let twice = run(
            &seq,
            &assets,
            SequenceEdit::Duplicate {
                clip_ids: vec![picture.clone()],
                at_us: None,
            },
        );
        assert_eq!(twice.duration_us(), 4 * S);
        let copies: Vec<&Clip> = twice
            .clips()
            .map(|(_, c)| c)
            .filter(|c| c.start_us == 2 * S)
            .collect();
        assert_eq!(copies.len(), seq.clips().count(), "every partner is copied");
        assert!(copies
            .iter()
            .all(|c| c.in_us == 2 * S && c.duration_us == 2 * S));
        assert!(copies.iter().all(|c| c.id != picture && c.link.is_some()));
        let first_link = seq.clip(&picture).unwrap().1.link.clone();
        assert!(
            copies.iter().all(|c| c.link != first_link),
            "the copies are linked to each other, not to the originals"
        );
        for (old, new) in seq
            .clips()
            .zip(twice.clips().filter(|(_, c)| c.start_us == 2 * S))
        {
            assert_eq!(old.1.mix, new.1.mix, "the sound is copied too");
        }
    }

    #[test]
    fn a_clip_gets_its_own_colour_keeps_it_when_split_and_goes_back() {
        let (assets, seq) = rec_project();
        let of = |seq: &Sequence, kind| {
            let track = seq.tracks.iter().find(|t| t.kind == kind).unwrap();
            track.clips[0].id.clone()
        };
        let (picture, sound) = (of(&seq, TrackKind::Video), of(&seq, TrackKind::Audio));
        let set = |id: &String, grade| SequenceEdit::SetColour {
            clip_ids: vec![id.clone()],
            grade,
        };
        let warm = crate::style::Grade {
            warmth: 0.2,
            exposure: 9.0,
            ..Default::default()
        };
        let own = run(&seq, &assets, set(&picture, Some(warm.clone())));
        let clip = own.clip(&picture).unwrap().1;
        let kept = clip.grade.clone().unwrap();
        assert_eq!((kept.warmth, kept.exposure), (0.2, 2.0), "held in range");
        let at_us = clip.start_us + clip.duration_us / 2;
        let halves = run(
            &own,
            &assets,
            SequenceEdit::Split {
                at_us,
                clip_ids: vec![picture.clone()],
            },
        );
        let warm_ones = halves
            .clips()
            .filter(|(_, c)| c.grade == Some(kept.clone()));
        assert_eq!(warm_ones.count(), 2);
        let back = run(&own, &assets, set(&picture, None));
        assert!(back.clip(&picture).unwrap().1.grade.is_none());
        assert!(apply(&seq, &assets, &set(&sound, Some(warm))).is_err());
    }

    #[test]
    fn a_paste_puts_a_copy_at_the_playhead_splitting_what_is_there() {
        let (assets, seq) = rec_project();
        // Keep 2 s to 4 s and 4 s to 10 s as two clips; copy the first, paste it at 6 s.
        let seq = run(
            &seq,
            &assets,
            SequenceEdit::Split {
                at_us: 2 * S,
                clip_ids: vec![],
            },
        );
        let first = clip_on(&seq, "V1", 0);
        let pasted = run(
            &seq,
            &assets,
            SequenceEdit::Duplicate {
                clip_ids: vec![first.clone()],
                at_us: Some(6 * S),
            },
        );
        assert_eq!(
            pasted.duration_us(),
            12 * S,
            "magnetic: the rest moves along"
        );
        let v1 = pasted
            .tracks
            .iter()
            .find(|t| pasted.number(&t.id).unwrap() == "V1")
            .unwrap();
        let spans: Vec<(u64, u64, u64)> = v1
            .clips
            .iter()
            .map(|c| (c.start_us, c.duration_us, c.in_us))
            .collect();
        assert_eq!(
            spans,
            vec![
                (0, 2 * S, 0),
                (2 * S, 4 * S, 2 * S),
                (6 * S, 2 * S, 0),
                (8 * S, 4 * S, 6 * S)
            ],
            "the clip under 6 s is split and the copy goes between"
        );
        // Not magnetic: the copy covers what is there and the length stays.
        let mut loose = seq.clone();
        loose.magnetic = false;
        let covered = run(
            &loose,
            &assets,
            SequenceEdit::Duplicate {
                clip_ids: vec![first],
                at_us: Some(6 * S),
            },
        );
        assert_eq!(covered.duration_us(), 10 * S);
    }

    #[test]
    fn a_muted_clip_keeps_its_gain_for_unmuting() {
        let (assets, seq) = rec_project();
        let picture = clip_on(&seq, "V1", 0);
        let sound = |muted, gain_db| SequenceEdit::SetSound {
            clip_ids: vec![picture.clone()],
            gain_db,
            fade_in_us: None,
            fade_out_us: None,
            muted,
        };
        let seq = run(&seq, &assets, sound(None, Some(-6.0)));
        let muted = run(&seq, &assets, sound(Some(true), None));
        let mix = muted.clip(&picture).unwrap().1.mix;
        assert!(mix.muted && mix.gain_db == -6.0);
        assert_eq!(mix.gain(), 0.0, "nothing is heard");
        let back = run(&muted, &assets, sound(Some(false), None));
        assert_eq!(
            back.clip(&picture).unwrap().1.mix,
            seq.clip(&picture).unwrap().1.mix
        );
    }

    #[test]
    fn without_magnetic_a_cut_leaves_a_gap() {
        let (assets, seq) = rec_project();
        let seq = run(&seq, &assets, SequenceEdit::SetMagnetic { magnetic: false });
        let seq = run(&seq, &assets, cut(&[(2 * S, 3 * S)]));
        assert_eq!(seq.duration_us(), 10 * S);
        assert_eq!(seq.tracks[0].clips[1].start_us, 3 * S);
        // A cut for jump cuts or words always closes up.
        let seq = run(
            &seq,
            &assets,
            SequenceEdit::DeleteRange {
                ranges: vec![EditedRange {
                    start_us: 5 * S,
                    end_us: 6 * S,
                }],
                ripple: Some(true),
            },
        );
        assert_eq!(seq.duration_us(), 9 * S);
    }

    #[test]
    fn closing_gaps_pulls_every_track_back_together() {
        let (assets, seq) = rec_project();
        let all = |seq: &Sequence| seq.clips().map(|(_, c)| c.id.clone()).collect();
        let seq = run(&seq, &assets, SequenceEdit::SetMagnetic { magnetic: false });
        // Clips start 2 s in, with a hole at 5-6 s.
        let seq = run(
            &seq,
            &assets,
            SequenceEdit::MoveClips {
                clip_ids: all(&seq),
                delta_us: 2 * S as i64,
                track_id: None,
                anchor_id: None,
            },
        );
        let seq = run(&seq, &assets, cut(&[(5 * S, 6 * S)]));
        assert_eq!(seq.duration_us(), 12 * S);

        // The one at the start, then the one in the middle.
        let start = SequenceEdit::CloseGaps { at_us: Some(0) };
        let (one, outcome) = apply(&seq, &assets, &start).unwrap();
        assert_eq!(outcome.removed, Some((0, 2 * S)));
        assert_eq!(one.duration_us(), 10 * S);
        for track in &one.tracks {
            assert_eq!(track.clips[0].start_us, 0);
            assert_eq!(track.clips[1].start_us, 4 * S, "the other gap stays");
        }
        let every = SequenceEdit::CloseGaps { at_us: None };
        let closed = run(&seq, &assets, every.clone());
        assert_eq!(closed.duration_us(), 9 * S);
        for track in &closed.tracks {
            assert_eq!(track.clips[0].start_us, 0);
            assert_eq!(track.clips[1].start_us, track.clips[0].end_us());
            assert_eq!(track.clips[1].in_us, 4 * S, "no media is lost");
        }
        let none = apply(&closed, &assets, &every).unwrap_err();
        assert_eq!(none, "There are no gaps to close");
        let on_a_clip = SequenceEdit::CloseGaps { at_us: Some(S) };
        let none = apply(&closed, &assets, &on_a_clip).unwrap_err();
        assert_eq!(none, "There is no gap here");
    }

    #[test]
    fn a_gap_something_plays_over_stays() {
        let (assets, seq) = rec_project();
        let seq = run(&seq, &assets, SequenceEdit::SetMagnetic { magnetic: false });
        let camera = clip_on(&seq, "V2", 0);
        let seq = run(
            &seq,
            &assets,
            SequenceEdit::Unlink {
                clip_ids: vec![camera.clone()],
            },
        );
        let seq = run(
            &seq,
            &assets,
            SequenceEdit::Delete {
                clip_ids: vec![camera],
                ripple: None,
            },
        );
        // V2 is empty, but the rest of the recording plays there.
        assert!(apply(&seq, &assets, &SequenceEdit::CloseGaps { at_us: None }).is_err());
    }

    #[test]
    fn deleting_a_linked_set_closes_the_gap_but_b_roll_over_it_keeps_it() {
        let (mut assets, seq) = rec_project();
        assets.push(image("img"));
        let seq = run(&seq, &assets, cut(&[(4 * S, 4 * S + 1)]));
        let seq = run(
            &seq,
            &assets,
            SequenceEdit::Split {
                at_us: 6 * S,
                clip_ids: vec![],
            },
        );
        // Delete the middle set (4 s to 6 s): everything after moves back.
        let middle = clip_on(&seq, "V1", 5 * S);
        let deleted = run(
            &seq,
            &assets,
            SequenceEdit::Delete {
                clip_ids: vec![middle.clone()],
                ripple: None,
            },
        );
        assert_eq!(deleted.duration_us(), seq.duration_us() - 2 * S);
        assert!(deleted.tracks.iter().all(|t| t.clips.len() == 2));
        // With an image over it on V3, the screen goes but the time stays.
        let with_image = run(
            &seq,
            &assets,
            SequenceEdit::PlaceAsset {
                asset_id: "img".into(),
                at_us: 4 * S,
                track_id: None,
                streams: vec![],
                range: Some(SourceRange {
                    start_us: 0,
                    end_us: 2 * S,
                }),
            },
        );
        let image_track = with_image
            .tracks
            .iter()
            .find(|t| t.clips.iter().any(|c| c.asset == "img"))
            .unwrap();
        assert_eq!(
            with_image.number(&image_track.id).unwrap(),
            "V3",
            "a free track above"
        );
        let middle = clip_on(&with_image, "V1", 5 * S);
        let kept = run(
            &with_image,
            &assets,
            SequenceEdit::Delete {
                clip_ids: vec![middle],
                ripple: None,
            },
        );
        assert_eq!(kept.duration_us(), with_image.duration_us());
    }

    #[test]
    fn moving_a_linked_set_reorders_like_the_old_main_track() {
        let (assets, seq) = rec_project();
        // Three sets: 0-3, 3-6, 6-10.
        let seq = run(
            &seq,
            &assets,
            SequenceEdit::Split {
                at_us: 3 * S,
                clip_ids: vec![],
            },
        );
        let seq = run(
            &seq,
            &assets,
            SequenceEdit::Split {
                at_us: 6 * S,
                clip_ids: vec![],
            },
        );
        // Drag the last set to the start.
        let last = clip_on(&seq, "V1", 7 * S);
        let moved = run(
            &seq,
            &assets,
            SequenceEdit::MoveClips {
                clip_ids: vec![last],
                delta_us: -6 * S as i64,
                track_id: None,
                anchor_id: None,
            },
        );
        for track in &moved.tracks {
            let ins: Vec<_> = track
                .clips
                .iter()
                .map(|c| (c.start_us / S, c.in_us / S))
                .collect();
            assert_eq!(ins, vec![(0, 6), (4, 0), (7, 3)], "{}", track.id);
        }
        // Dropping it back on itself changes nothing.
        let first = clip_on(&moved, "V1", 0);
        let again = apply(
            &moved,
            &assets,
            &SequenceEdit::MoveClips {
                clip_ids: vec![first],
                delta_us: S as i64,
                track_id: None,
                anchor_id: None,
            },
        );
        assert!(again.is_err());
    }

    #[test]
    fn without_magnetic_a_move_overwrites_and_leaves_a_gap() {
        let (assets, seq) = rec_project();
        let seq = run(&seq, &assets, SequenceEdit::SetMagnetic { magnetic: false });
        let seq = run(
            &seq,
            &assets,
            SequenceEdit::Split {
                at_us: 8 * S,
                clip_ids: vec![],
            },
        );
        let last = clip_on(&seq, "V1", 9 * S);
        let moved = run(
            &seq,
            &assets,
            SequenceEdit::MoveClips {
                clip_ids: vec![last],
                delta_us: -8 * S as i64,
                track_id: None,
                anchor_id: None,
            },
        );
        let v1: Vec<_> = moved.tracks[0]
            .clips
            .iter()
            .map(|c| (c.start_us / S, c.in_us / S, c.duration_us / S))
            .collect();
        assert_eq!(
            v1,
            vec![(0, 8, 2), (2, 2, 6)],
            "over the start, a gap where it was"
        );
    }

    #[test]
    fn unlinked_camera_moves_alone_and_can_change_track() {
        let (assets, seq) = rec_project();
        let camera = clip_on(&seq, "V2", 0);
        let seq = run(
            &seq,
            &assets,
            SequenceEdit::Unlink {
                clip_ids: vec![camera.clone()],
            },
        );
        assert!(
            seq.clips().all(|(_, c)| c.link.is_none()),
            "the whole set unlinks"
        );
        let seq = run(&seq, &assets, SequenceEdit::SetMagnetic { magnetic: false });
        let v3 = {
            let mut s = seq.clone();
            s = run(
                &s,
                &assets,
                SequenceEdit::AddTrack {
                    track_kind: TrackKind::Video,
                },
            );
            s
        };
        let target = v3
            .tracks
            .iter()
            .find(|t| v3.number(&t.id).as_deref() == Some("V3"))
            .unwrap()
            .id
            .clone();
        let moved = run(
            &v3,
            &assets,
            SequenceEdit::MoveClips {
                clip_ids: vec![camera.clone()],
                delta_us: S as i64,
                track_id: Some(target.clone()),
                anchor_id: Some(camera.clone()),
            },
        );
        let (track, clip) = moved.clip(&camera).unwrap();
        assert_eq!((track.id.as_str(), clip.start_us), (target.as_str(), S));
        assert_eq!(moved.tracks[0].clips[0].start_us, 0, "the screen stays");
        // Pictures never go on audio tracks.
        let a1 = moved
            .tracks
            .iter()
            .find(|t| t.kind == TrackKind::Audio)
            .unwrap()
            .id
            .clone();
        assert!(apply(
            &moved,
            &assets,
            &SequenceEdit::MoveClips {
                clip_ids: vec![camera.clone()],
                delta_us: 0,
                track_id: Some(a1),
                anchor_id: Some(camera)
            },
        )
        .is_err());
    }

    #[test]
    fn trimming_moves_partners_and_ripples() {
        let (assets, seq) = rec_project();
        let seq = run(
            &seq,
            &assets,
            SequenceEdit::Split {
                at_us: 5 * S,
                clip_ids: vec![],
            },
        );
        let first = clip_on(&seq, "V1", 0);
        // Shorten the first set to 4 s: everything after closes up.
        let short = run(
            &seq,
            &assets,
            SequenceEdit::TrimClip {
                clip_id: first.clone(),
                edge: Edge::End,
                to_us: 4 * S,
                ripple: None,
            },
        );
        assert_eq!(short.duration_us(), 9 * S);
        for track in &short.tracks {
            assert_eq!(track.clips[0].duration_us, 4 * S);
            assert_eq!(track.clips[1].start_us, 4 * S);
            assert_eq!(track.clips[1].in_us, 5 * S);
        }
        // Restoring the cut second pushes the rest along again.
        let restored = run(
            &short,
            &assets,
            SequenceEdit::TrimClip {
                clip_id: first.clone(),
                edge: Edge::End,
                to_us: 5 * S,
                ripple: Some(true),
            },
        );
        assert_eq!(layout(&restored), layout(&seq));
        // Lengthening past the media stops at its end.
        let second = clip_on(&seq, "V1", 6 * S);
        assert!(apply(
            &seq,
            &assets,
            &SequenceEdit::TrimClip {
                clip_id: second,
                edge: Edge::End,
                to_us: 12 * S,
                ripple: None
            },
        )
        .is_err());
        // Trimming the start of the first set closes the gap at the start.
        let later = run(
            &seq,
            &assets,
            SequenceEdit::TrimClip {
                clip_id: first,
                edge: Edge::Start,
                to_us: S,
                ripple: None,
            },
        );
        assert_eq!(later.tracks[0].clips[0].start_us, 0);
        assert_eq!(later.tracks[0].clips[0].in_us, S);
        assert_eq!(later.duration_us(), 9 * S);
    }

    #[test]
    fn placing_media_inserts_when_magnetic_and_finds_free_tracks() {
        let (mut assets, seq) = rec_project();
        assets.push(video("m1", 3 * S));
        // Dropped on V1 in the middle of the recording: everything after 4 s moves 3 s along.
        let v1 = seq.tracks[0].id.clone();
        let placed = run(
            &seq,
            &assets,
            SequenceEdit::PlaceAsset {
                asset_id: "m1".into(),
                at_us: 4 * S,
                track_id: Some(v1),
                streams: vec![],
                range: None,
            },
        );
        assert_eq!(placed.duration_us(), 13 * S);
        let (track, picture) = placed
            .clips()
            .find(|(_, c)| c.asset == "m1" && c.stream == "picture")
            .unwrap();
        assert_eq!(
            (placed.number(&track.id).unwrap(), picture.start_us),
            ("V1".into(), 4 * S)
        );
        let (track, sound) = placed
            .clips()
            .find(|(_, c)| c.asset == "m1" && c.stream == "sound0")
            .unwrap();
        assert_eq!(
            (placed.number(&track.id).unwrap(), sound.start_us),
            ("A1".into(), 4 * S)
        );
        assert_eq!(picture.link, sound.link);
        assert!(picture.link.is_some());
        // Dropped on a new V3 over the recording: nothing moves, its sound gets its own track.
        let with_v3 = run(
            &seq,
            &assets,
            SequenceEdit::AddTrack {
                track_kind: TrackKind::Video,
            },
        );
        let v3 = with_v3.tracks[2].id.clone();
        let over = run(
            &with_v3,
            &assets,
            SequenceEdit::PlaceAsset {
                asset_id: "m1".into(),
                at_us: 2 * S,
                track_id: Some(v3),
                streams: vec![],
                range: None,
            },
        );
        assert_eq!(over.duration_us(), 10 * S);
        let (track, _) = over
            .clips()
            .find(|(_, c)| c.asset == "m1" && c.stream == "sound0")
            .unwrap();
        assert_eq!(over.number(&track.id).unwrap(), "A3");
    }

    #[test]
    fn ripple_trim_q_and_e_use_every_tracks_edges() {
        let (assets, seq) = rec_project();
        let seq = run(
            &seq,
            &assets,
            SequenceEdit::Split {
                at_us: 4 * S,
                clip_ids: vec![],
            },
        );
        let (q, outcome) = apply(
            &seq,
            &assets,
            &SequenceEdit::RippleTrim {
                at_us: 6 * S,
                side: TrimSide::Previous,
            },
        )
        .unwrap();
        assert_eq!(outcome.removed, Some((4 * S, 6 * S)));
        assert_eq!(q.duration_us(), 8 * S);
        let (e, outcome) = apply(
            &seq,
            &assets,
            &SequenceEdit::RippleTrim {
                at_us: S,
                side: TrimSide::Next,
            },
        )
        .unwrap();
        assert_eq!(outcome.removed, Some((S, 4 * S)));
        assert_eq!(e.tracks[2].clips[0].in_us, 0);
        assert_eq!(e.tracks[2].clips[1].in_us, 4 * S);
    }

    #[test]
    fn locked_tracks_never_change() {
        let (assets, seq) = rec_project();
        let a2 = seq.tracks[3].id.clone();
        let seq = run(
            &seq,
            &assets,
            SequenceEdit::SetTrack {
                track_id: a2,
                name: Some("Music".into()),
                hidden: None,
                muted: None,
                locked: Some(true),
                role: None,
            },
        );
        let cut = run(&seq, &assets, cut(&[(2 * S, 3 * S)]));
        assert_eq!(cut.tracks[3].clips, seq.tracks[3].clips);
        assert_eq!(cut.tracks[0].clips.len(), 2);
        assert_eq!(cut.number(&cut.tracks[3].id).unwrap(), "A2");
        assert_eq!(cut.tracks[3].name, "Music");
    }

    /// An agent's `setTrack` with only `muted` mutes the track and keeps its name, lock and role.
    #[test]
    fn set_track_keeps_what_it_leaves_out() {
        let (assets, seq) = rec_project();
        let id = seq.tracks[3].id.clone();
        let edit = |json: String| serde_json::from_str::<SequenceEdit>(&json).unwrap();
        let named = run(
            &seq,
            &assets,
            edit(format!(
                r#"{{"kind":"setTrack","trackId":"{id}","name":"Music","role":"background"}}"#
            )),
        );
        let muted = run(
            &named,
            &assets,
            edit(format!(
                r#"{{"kind":"setTrack","trackId":"{id}","muted":true}}"#
            )),
        );
        let track = &muted.tracks[3];
        assert!(track.muted);
        assert_eq!(track.name, "Music");
        assert_eq!(track.role, Some(Role::Background));
        assert_eq!(track.hidden, named.tracks[3].hidden);
        // `null` takes the role off; the name stays.
        let plain = run(
            &muted,
            &assets,
            edit(format!(
                r#"{{"kind":"setTrack","trackId":"{id}","role":null}}"#
            )),
        );
        assert_eq!(plain.tracks[3].role, None);
        assert_eq!(plain.tracks[3].name, "Music");
        assert!(plain.tracks[3].muted);
        // Written back the same way: a left-out field stays left out, a `null` stays.
        let back = serde_json::to_string(&edit(format!(
            r#"{{"kind":"setTrack","trackId":"{id}","role":null}}"#
        )))
        .unwrap();
        assert_eq!(
            serde_json::from_str::<SequenceEdit>(&back).unwrap(),
            edit(format!(
                r#"{{"kind":"setTrack","trackId":"{id}","role":null}}"#
            ))
        );
    }

    #[test]
    fn several_cuts_link_each_piece_only_with_its_partners() {
        let (assets, seq) = rec_project();
        let seq = run(&seq, &assets, cut(&[(2 * S, 3 * S), (6 * S, 7 * S)]));
        // Every track: 0-2, 3-6 and 7-10 of the source, three linked sets across the tracks.
        for track in &seq.tracks {
            let ins: Vec<_> = track.clips.iter().map(|c| c.in_us).collect();
            assert_eq!(ins, vec![0, 3 * S, 7 * S]);
        }
        for piece in 0..3 {
            let links: BTreeSet<_> = seq
                .tracks
                .iter()
                .map(|t| t.clips[piece].link.clone())
                .collect();
            assert_eq!(links.len(), 1, "piece {piece} is one set");
        }
        let sets: BTreeSet<_> = seq.tracks[0].clips.iter().map(|c| c.link.clone()).collect();
        assert_eq!(sets.len(), 3, "the pieces are separate sets");
    }

    #[test]
    fn locked_clips_keep_their_fit_links_and_track() {
        let (assets, seq) = rec_project();
        let mut locked = seq.clone();
        locked.tracks[1].locked = true;
        let camera = locked.tracks[1].clips[0].id.clone();
        let screen = locked.tracks[0].clips[0].id.clone();
        let refused = |edit: SequenceEdit| apply(&locked, &assets, &edit).unwrap_err();
        assert_eq!(
            refused(SequenceEdit::SetClip {
                clip_id: camera.clone(),
                fit: Fit::Cover
            }),
            "That track is locked"
        );
        assert_eq!(
            refused(SequenceEdit::Unlink {
                clip_ids: vec![camera.clone()]
            }),
            "That track is locked"
        );
        assert_eq!(
            refused(SequenceEdit::Link {
                clip_ids: vec![camera, screen.clone()]
            }),
            "That track is locked"
        );
        assert_eq!(
            refused(SequenceEdit::RemoveTrack {
                track_id: locked.tracks[1].id.clone()
            }),
            "Unlock the track to remove it"
        );
        // Unlinking the others leaves the locked camera's link alone until nothing shares it.
        let unlinked = run(
            &locked,
            &assets,
            SequenceEdit::Unlink {
                clip_ids: vec![screen],
            },
        );
        assert_eq!(unlinked.tracks[0].clips[0].link, None);
        assert_eq!(unlinked.tracks[1].clips[0].link, None, "alone, so it goes");
    }

    #[test]
    fn new_tracks_take_ids_no_other_track_had() {
        let (assets, seq) = rec_project();
        let last = seq.tracks.last().unwrap().id.clone();
        let removed = run(
            &seq,
            &assets,
            SequenceEdit::RemoveTrack {
                track_id: last.clone(),
            },
        );
        let add = SequenceEdit::AddTrack {
            track_kind: TrackKind::Audio,
        };
        // Without anything to avoid, the number comes back...
        let (again, _) = apply(&removed, &assets, &add).unwrap();
        assert_eq!(again.tracks.last().unwrap().id, last);
        // ...so callers pass the ids the document still knows (mix settings, shorts).
        let (fresh, _) = apply_reserving(&removed, &assets, &add, [last.as_str(), "t9"]).unwrap();
        assert_eq!(fresh.tracks.last().unwrap().id, "t10");
    }

    #[test]
    fn tracks_move_within_their_kind() {
        let (assets, seq) = rec_project();
        let v1 = seq.tracks[0].id.clone();
        let moved = run(
            &seq,
            &assets,
            SequenceEdit::MoveTrack {
                track_id: v1.clone(),
                up: true,
            },
        );
        assert_eq!(moved.tracks[1].id, v1);
        assert!(
            apply(
                &moved,
                &assets,
                &SequenceEdit::MoveTrack {
                    track_id: v1,
                    up: true
                }
            )
            .is_err(),
            "V2 is the top video track"
        );
        let a1 = seq.tracks[2].id.clone();
        assert!(
            apply(
                &seq,
                &assets,
                &SequenceEdit::MoveTrack {
                    track_id: a1,
                    up: true
                }
            )
            .is_err(),
            "A1 is the top audio track"
        );
    }

    #[test]
    fn images_stretch_and_keep_their_start() {
        let assets = vec![image("img")];
        let seq = run(
            &Sequence::default(),
            &assets,
            SequenceEdit::PlaceAsset {
                asset_id: "img".into(),
                at_us: 0,
                track_id: None,
                streams: vec![],
                range: None,
            },
        );
        assert_eq!(seq.duration_us(), IMAGE_CLIP_US);
        let id = seq.tracks[0].clips[0].id.clone();
        let long = run(
            &seq,
            &assets,
            SequenceEdit::TrimClip {
                clip_id: id,
                edge: Edge::End,
                to_us: 60 * S,
                ripple: None,
            },
        );
        assert_eq!(long.tracks[0].clips[0].duration_us, 60 * S);
        let split = run(
            &long,
            &assets,
            SequenceEdit::Split {
                at_us: 30 * S,
                clip_ids: vec![],
            },
        );
        assert_eq!(split.tracks[0].clips[1].in_us, 0);
    }

    #[test]
    fn restoring_cuts_puts_the_time_back_in_one_step() {
        let (assets, seq) = rec_project();
        let cut = run(
            &seq,
            &assets,
            super::tests::cut(&[(2 * S, 3 * S), (5 * S, 6 * S)]),
        );
        assert_eq!(cut.duration_us(), 8 * S);
        let all = run(
            &cut,
            &assets,
            SequenceEdit::RestoreCuts { clip_ids: vec![] },
        );
        assert_eq!(layout(&all), layout(&seq));
        // Just one: the first cut comes back, the second stays.
        let first = cut.tracks[0].clips[0].id.clone();
        let one = run(
            &cut,
            &assets,
            SequenceEdit::RestoreCuts {
                clip_ids: vec![first],
            },
        );
        assert_eq!(one.duration_us(), 9 * S);
        assert_eq!(one.tracks[2].clips[0].duration_us, 5 * S);
        assert!(apply(
            &seq,
            &assets,
            &SequenceEdit::RestoreCuts { clip_ids: vec![] }
        )
        .is_err());
    }

    /// Restoring puts back exactly the layout from before the cuts, recorder pauses and all:
    /// a pause is no cut, and a cut across one comes back as the pieces either side of it.
    #[test]
    fn restoring_cuts_across_recorder_pauses_leaves_no_gap() {
        let assets = vec![recording("rec", 10 * S, &[(4 * S, 5 * S), (6 * S, 7 * S)])];
        let seq = starting_sequence(&assets, "rec").unwrap();
        assert_eq!(seq.duration_us(), 8 * S);
        assert!(
            apply(
                &seq,
                &assets,
                &SequenceEdit::RestoreCuts { clip_ids: vec![] }
            )
            .is_err(),
            "pauses alone are no cut"
        );
        // Timeline 3s..6s is source 3..4, 5..6 and 7..8: across both pauses.
        for ranges in [
            vec![(3 * S, 6 * S)],
            vec![(3 * S, 4 * S)],
            vec![(S, 2 * S), (3 * S + S / 2, 7 * S)],
        ] {
            let cut = run(&seq, &assets, super::tests::cut(&ranges));
            assert!(cut.duration_us() < seq.duration_us());
            let all = run(
                &cut,
                &assets,
                SequenceEdit::RestoreCuts { clip_ids: vec![] },
            );
            assert_eq!(layout(&all), layout(&seq), "cut {ranges:?}");
            // One by one, latest first, comes to the same.
            let mut one = cut.clone();
            loop {
                let last = one.tracks[0]
                    .clips
                    .iter()
                    .rev()
                    .find(|c| {
                        let edit = SequenceEdit::RestoreCuts {
                            clip_ids: vec![c.id.clone()],
                        };
                        apply(&one, &assets, &edit).is_ok()
                    })
                    .map(|c| c.id.clone());
                let Some(id) = last else { break };
                one = run(
                    &one,
                    &assets,
                    SequenceEdit::RestoreCuts { clip_ids: vec![id] },
                );
            }
            assert_eq!(layout(&one), layout(&seq), "cut {ranges:?}, one by one");
        }
    }

    /// Screen video on V1 and separately recorded sound on A1, each cut at timeline 2 s:
    /// the video plays source 0-2 s then 3-5 s, the sound 10-12 s then from `12 s + sound_gap_us`.
    fn linked_sources(sound_gap_us: u64) -> (Vec<Asset>, Sequence) {
        let assets = vec![video("v", 10 * S), video("a", 20 * S)];
        let clip = |id: &str, asset: &str, stream: &str, start_us, in_us| Clip {
            id: id.into(),
            asset: asset.into(),
            stream: stream.into(),
            start_us,
            in_us,
            duration_us: 2 * S,
            link: None,
            follows: None,
            fit: Fit::default(),
            speed: 1.0,
            mix: crate::sequence::ClipMix::default(),
            grade: None,
        };
        let mut v1 = Track::new("t0".into(), TrackKind::Video);
        v1.clips = vec![
            clip("c0", "v", "picture", 0, 0),
            clip("c1", "v", "picture", 2 * S, 3 * S),
        ];
        let mut a1 = Track::new("t1".into(), TrackKind::Audio);
        a1.clips = vec![
            clip("c2", "a", "sound0", 0, 10 * S),
            clip("c3", "a", "sound0", 2 * S, 12 * S + sound_gap_us),
        ];
        let seq = Sequence {
            tracks: vec![v1, a1],
            magnetic: true,
        };
        let link = SequenceEdit::Link {
            clip_ids: vec!["c0".into(), "c2".into()],
        };
        (assets.clone(), run(&seq, &assets, link))
    }

    /// GAP-017: each linked partner restores its own removed media, from either track.
    #[test]
    fn restoring_a_cut_keeps_each_linked_sources_own_clock() {
        let (assets, seq) = linked_sources(S);
        for from in ["c0", "c2"] {
            let restored = run(
                &seq,
                &assets,
                SequenceEdit::RestoreCuts {
                    clip_ids: vec![from.into()],
                },
            );
            assert_eq!(
                layout(&restored),
                vec![
                    ("V1".into(), "picture".into(), 0, 0, 5000),
                    ("A1".into(), "sound0".into(), 0, 10_000, 5000),
                ],
                "restored from {from}"
            );
        }
        let all = run(
            &seq,
            &assets,
            SequenceEdit::RestoreCuts { clip_ids: vec![] },
        );
        assert_eq!(all.tracks[1].clips[0].in_us, 10 * S);
        assert_eq!(all.tracks[1].clips[0].duration_us, 5 * S);
    }

    /// A partner with no cut, or a cut of another length, has nothing known to put back.
    #[test]
    fn restoring_refuses_a_partner_cut_differently() {
        for gap in [0, S / 2, 2 * S] {
            let (assets, seq) = linked_sources(gap);
            for from in ["c0", "c2"] {
                let edit = SequenceEdit::RestoreCuts {
                    clip_ids: vec![from.into()],
                };
                if gap == 0 && from == "c2" {
                    // The sound plays on without a cut: there is nothing to restore from it.
                    assert!(apply(&seq, &assets, &edit).is_err());
                    continue;
                }
                let err = apply(&seq, &assets, &edit).unwrap_err();
                assert!(
                    err.contains("cut differently"),
                    "gap {gap}, from {from}: {err}"
                );
            }
        }
    }

    fn speed(ids: &[String], speed: f64) -> SequenceEdit {
        SequenceEdit::SetSpeed {
            clip_ids: ids.to_vec(),
            speed,
            range: None,
            ripple: None,
        }
    }

    /// A range's speed: every track is split at its ends and plays faster inside it, the rest
    /// closing up after it.
    #[test]
    fn a_range_plays_faster_on_every_track() {
        let (assets, seq) = rec_project();
        let fast = run(
            &seq,
            &assets,
            SequenceEdit::SetSpeed {
                clip_ids: Vec::new(),
                speed: 2.0,
                range: Some(EditedRange {
                    start_us: 2 * S,
                    end_us: 4 * S,
                }),
                ripple: None,
            },
        );
        assert_eq!(fast.duration_us(), 9 * S);
        for track in &fast.tracks {
            let spans: Vec<_> = track
                .clips
                .iter()
                .map(|c| (c.start_us, c.in_us, c.duration_us, c.speed))
                .collect();
            assert_eq!(
                spans,
                vec![
                    (0, 0, 2 * S, 1.0),
                    (2 * S, 2 * S, S, 2.0),
                    (3 * S, 4 * S, 6 * S, 1.0)
                ]
            );
            assert_eq!(track.clips[1].local_us(2 * S + S / 2), Some(3 * S));
        }
        let none = apply(
            &seq,
            &assets,
            &SequenceEdit::SetSpeed {
                clip_ids: vec![clip_on(&seq, "V1", 0)],
                speed: 2.0,
                range: Some(EditedRange {
                    start_us: 2 * S,
                    end_us: 4 * S,
                }),
                ripple: None,
            },
        );
        assert!(none.is_err(), "clips and a range together");
    }

    #[test]
    fn a_faster_clip_keeps_its_media_and_closes_up() {
        let (assets, seq) = rec_project();
        let screen = clip_on(&seq, "V1", 0);
        let fast = run(&seq, &assets, speed(std::slice::from_ref(&screen), 2.0));
        // Every linked clip plays the whole recording in half the time.
        assert_eq!(fast.duration_us(), 5 * S);
        for track in &fast.tracks {
            let clip = &track.clips[0];
            assert_eq!((clip.start_us, clip.in_us, clip.duration_us), (0, 0, 5 * S));
            assert_eq!((clip.speed, clip.out_us()), (2.0, 10 * S));
            assert_eq!(clip.local_us(S), Some(2 * S));
        }
        // Splitting keeps the speed and carries on in the media.
        let split = run(
            &fast,
            &assets,
            SequenceEdit::Split {
                at_us: S,
                clip_ids: vec![],
            },
        );
        let parts: Vec<_> = split.tracks[0]
            .clips
            .iter()
            .map(|c| (c.start_us, c.in_us, c.duration_us, c.speed))
            .collect();
        assert_eq!(parts, vec![(0, 0, S, 2.0), (S, 2 * S, 4 * S, 2.0)]);
        assert!(split.tracks[0].clips[0].continues_into(&split.tracks[0].clips[1]));
        // Trimming the start skips media at the clip's speed.
        let right = split.tracks[0].clips[1].id.clone();
        let trimmed = run(
            &split,
            &assets,
            SequenceEdit::TrimClip {
                clip_id: right.clone(),
                edge: Edge::Start,
                to_us: 2 * S,
                ripple: Some(false),
            },
        );
        let clip = trimmed.clip(&right).unwrap().1;
        assert_eq!(
            (clip.start_us, clip.in_us, clip.duration_us),
            (2 * S, 4 * S, 3 * S)
        );
        // Back to normal speed: the media takes its own length again.
        let normal = run(&fast, &assets, speed(&[screen], 1.0));
        assert_eq!(layout(&normal), layout(&seq));
    }

    #[test]
    fn a_slower_clip_makes_room_or_stops_at_the_next_one() {
        let (mut assets, seq) = rec_project();
        assets.push(video("m1", 4 * S));
        let seq = run(&seq, &assets, cut(&[(5 * S, 6 * S)]));
        // Two linked sets: 0-5 s and 5-9 s. The first at half speed pushes the second along.
        let first = clip_on(&seq, "V1", 0);
        let slow = run(&seq, &assets, speed(std::slice::from_ref(&first), 0.5));
        assert_eq!(slow.duration_us(), 14 * S);
        for track in &slow.tracks {
            assert_eq!(track.clips[0].duration_us, 10 * S);
            assert_eq!(track.clips[1].start_us, 10 * S);
        }
        // Without magnetic it plays only as far as the next clip: less of its media.
        let loose = run(&seq, &assets, SequenceEdit::SetMagnetic { magnetic: false });
        let held = run(&loose, &assets, speed(std::slice::from_ref(&first), 0.5));
        assert_eq!(held.duration_us(), 9 * S);
        let clip = held.clip(&first).unwrap().1;
        assert_eq!((clip.duration_us, clip.out_us()), (5 * S, 2 * S + S / 2));
        // Faster without magnetic leaves a gap.
        let gap = run(&loose, &assets, speed(&[first.clone()], 2.5));
        assert_eq!(gap.clip(&first).unwrap().1.duration_us, 2 * S);
        assert_eq!(gap.tracks[0].clips[1].start_us, 5 * S);
        // Out of range, and pictures, are refused.
        assert!(apply(&seq, &assets, &speed(&[first], 20.0)).is_err());
        let img = run(
            &seq,
            &[assets.clone(), vec![image("img")]].concat(),
            SequenceEdit::PlaceAsset {
                asset_id: "img".into(),
                at_us: 0,
                track_id: None,
                streams: vec![],
                range: None,
            },
        );
        let picture = img
            .clips()
            .find(|(_, c)| c.asset == "img")
            .unwrap()
            .1
            .id
            .clone();
        assert!(apply(
            &img,
            &[assets, vec![image("img")]].concat(),
            &speed(&[picture], 2.0)
        )
        .is_err());
    }

    #[test]
    fn restoring_a_cut_between_fast_clips_plays_it_at_their_speed() {
        let (assets, seq) = rec_project();
        let all: Vec<String> = seq.clips().map(|(_, c)| c.id.clone()).collect();
        let fast = run(&seq, &assets, speed(&all, 2.0));
        // Cut 1-2 s of the timeline: 2-4 s of the recording.
        let cut = run(&fast, &assets, cut(&[(S, 2 * S)]));
        assert_eq!(cut.duration_us(), 4 * S);
        let back = run(
            &cut,
            &assets,
            SequenceEdit::RestoreCuts { clip_ids: vec![] },
        );
        assert_eq!(back.duration_us(), 5 * S);
        for track in &back.tracks {
            assert_eq!(track.clips.len(), 1, "one stretch again");
            assert_eq!(track.clips[0].out_us(), 10 * S);
        }
    }

    /// The edits exactly as the timeline sends them.
    #[test]
    fn edits_read_the_ui_messages() {
        let messages = [
            r#"{"kind":"split","atUs":25000000,"clipIds":[]}"#,
            r#"{"kind":"rippleTrim","atUs":25000000,"side":"previous"}"#,
            r#"{"kind":"unlink","clipIds":["c2","c5"]}"#,
            r#"{"kind":"delete","clipIds":["c2"],"ripple":null}"#,
            r#"{"kind":"delete","clipIds":["c2"],"ripple":true}"#,
            r#"{"kind":"moveClips","clipIds":["c7"],"deltaUs":9491876,"trackId":null,"anchorId":"c7"}"#,
            r#"{"kind":"moveClips","clipIds":["c7"],"deltaUs":-5,"trackId":"t3","anchorId":"c7"}"#,
            r#"{"kind":"trimClip","clipId":"c1","edge":"end","toUs":17152437}"#,
            r#"{"kind":"trimClip","clipId":"c1","edge":"start","toUs":5,"ripple":true}"#,
            r#"{"kind":"placeAsset","assetId":"m-1","atUs":0,"trackId":null}"#,
            r#"{"kind":"placeAsset","assetId":"m-1","atUs":0,"trackId":"t1","range":{"startUs":0,"endUs":5}}"#,
            r#"{"kind":"addTrack","trackKind":"audio"}"#,
            r#"{"kind":"setTrack","trackId":"t1","name":"","hidden":false,"muted":true,"locked":false,"role":"mic"}"#,
            r#"{"kind":"setTrack","trackId":"t1","name":"B","hidden":true,"muted":false,"locked":true,"role":null}"#,
            r#"{"kind":"moveTrack","trackId":"t1","up":true}"#,
            r#"{"kind":"deleteRange","ranges":[{"startUs":1,"endUs":2}],"ripple":true}"#,
            r#"{"kind":"setMagnetic","magnetic":false}"#,
            r#"{"kind":"setClip","clipId":"c1","fit":"cover"}"#,
            r#"{"kind":"setSpeed","clipIds":["c1"],"speed":2}"#,
            r#"{"kind":"setSpeed","clipIds":["c1"],"speed":1.5,"ripple":false}"#,
            r#"{"kind":"restoreCuts","clipIds":[]}"#,
            r#"{"kind":"closeGaps"}"#,
            r#"{"kind":"closeGaps","atUs":0}"#,
            r#"{"kind":"link","clipIds":["a","b"]}"#,
            r#"{"kind":"removeTrack","trackId":"t1"}"#,
        ];
        for message in messages {
            serde_json::from_str::<SequenceEdit>(message)
                .unwrap_or_else(|e| panic!("{message}: {e}"));
        }
    }

    #[test]
    fn after_closing_maps_positions() {
        assert_eq!(after_closing(10, &[(2, 4), (6, 7)]), 7);
        assert_eq!(after_closing(3, &[(2, 4)]), 2);
        assert_eq!(after_closing(1, &[(2, 4)]), 1);
    }
}
