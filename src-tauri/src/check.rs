//! Check before export: problems a viewer would notice, found from the edit itself (nothing is
//! decoded, no model runs), each with where it is on the timeline and, when one is safe, a fix
//! that applies as one undo step. The export dialog lists them; agents get them from the
//! `check` action and fix them before asking to export. What only a graphic's drawn frames show
//! (a face covered, words under a platform's bars) is measured apart, as it decodes and waits
//! for renders (`mcp::graphic_checks::findings`), and joins the report with [`with_frames`].
use crate::project::revision::EditDocument;
use crate::sequence::{Asset, Role};
use crate::timeline::TimelineMapper;
use crate::transcript::{sounds::sound_kind, store, Transcript, WordKind};
use serde::Serialize;
use std::path::Path;

mod asks;
pub(crate) mod drift;
pub(crate) mod flashes;
mod said_shown;
mod voice_pace;

/// A gap in the picture shorter than this (a frame at 30 fps) never reaches a frame.
const BLACK_MIN_US: u64 = 34_000;
/// A hole in the picture this short still shows as a black flash when a frame falls in it.
const HOLE_MIN_US: u64 = 1_000;
/// A piece of the edit between two cuts shorter than this, with no word in it, is a blip.
const FRAGMENT_MAX_US: u64 = 300_000;
/// Without a transcript only a piece too short to hold a word counts as a blip.
const FRAGMENT_NO_WORDS_MAX_US: u64 = 120_000;
/// Word-edge refinement trims up to 200 ms of quiet from a word; more than that cut from a
/// kept word (and this share of it) takes sound with it.
const CLIPPED_REMOVED_MIN_US: u64 = 200_000;
const CLIPPED_SHARE: f64 = 0.3;
/// A zoom on screen for less than this flashes.
const ZOOM_MIN_US: u64 = 1_000_000;
/// YouTube shows chapters only when there are at least 3, each at least 10 s.
const MIN_CHAPTERS: usize = 3;
const CHAPTER_MIN_US: u64 = 10_000_000;
/// What YouTube plays at; it turns louder videos down but never quieter ones up.
pub const YOUTUBE_LUFS: f32 = -14.0;
/// How far a normalize target may sit below YouTube's before the video sounds quiet.
const QUIET_TARGET_MARGIN: f32 = 2.0;
/// Room left between raised captions and the webcam bubble, as a share of the canvas height.
const CAPTION_CLEARANCE_PCT: f32 = 1.5;
/// A caption on screen for less than this, or showing words faster than
/// [`CAPTION_MAX_WORDS_PER_S`], is gone before it can be read.
const CAPTION_MIN_US: u64 = 300_000;
const CAPTION_MAX_WORDS_PER_S: f64 = 6.0;
/// Caption letters against what is right behind them, at least WCAG's ratio for large text
/// (1.4.3: 3:1). Captions are large text at any size the app draws them.
const CAPTION_MIN_CONTRAST: f64 = 3.0;
/// The outline's colour and strength as captions draw it (`captions::colorize`).
const CAPTION_OUTLINE_ALPHA: f64 = 0.9;
/// Findings of one kind listed at most; the rest are summed up in the last one.
const MAX_PER_KIND: usize = 40;

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "camelCase")]
pub enum Severity {
    /// The export fails or comes out broken.
    Error,
    /// Something a viewer will likely notice.
    Warning,
    /// Worth knowing; often fine.
    Info,
}

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    MissingMedia,
    BlackFrames,
    NoSound,
    Fragment,
    ClippedWord,
    SaidTwice,
    ZoomTooShort,
    CaptionsCoverWebcam,
    CaptionsTooFast,
    CaptionsLowContrast,
    CaptionsWithoutTranscript,
    ChapterCut,
    ChapterTooShort,
    TooFewChapters,
    Loudness,
    ProposalsPending,
    MusicLicence,
    ImageLicence,
    ImageLook,
    ImageCredit,
    ImageDisclosure,
    OutOfSync,
    PastMediaEnd,
    RepeatedFootage,
    GraphicFont,
    GraphicReadingTime,
    GraphicTextSmall,
    GraphicSampleText,
    GraphicCoversFace,
    GraphicWordsBehindPerson,
    GraphicHidesCaptions,
    CaptionsCrossSplit,
    GraphicUnderPlatformUi,
    GraphicFramesNotChecked,
    NothingChanges,
    QuietGameplay,
    SaidNumberDiffers,
    SaidCountDiffers,
    GraphicLate,
    GraphicSilent,
    CaptionsRepeatGraphic,
    PictureFlash,
    ZoomTwitch,
    DirectionHeard,
    ScriptLineTwice,
    ScriptLineMissing,
    AskNotShown,
    NameSpelling,
    VoicePace,
    ShortDrift,
}

impl Kind {
    pub fn name(self) -> String {
        serde_json::to_value(self)
            .ok()
            .and_then(|v| v.as_str().map(String::from))
            .unwrap_or_default()
    }
}

/// A fix that applies without asking anything more.
#[derive(Clone, Debug, PartialEq)]
pub enum Fix {
    /// Ripple-delete this edited range from every track.
    Cut {
        start_us: u64,
        end_us: u64,
    },
    DeleteZoom {
        id: String,
    },
    CaptionOffset {
        offset_pct: f32,
    },
    RemoveChapter {
        id: String,
    },
    Normalize {
        target_lufs: f32,
    },
    /// Plays this clip on until `end_us`; nothing else moves.
    HoldClip {
        clip_id: String,
        end_us: u64,
    },
    /// Adds these effects (snap zooms over a stretch where nothing changes). Every one the
    /// check offers is added in one undo step.
    AddEffects {
        effects: Vec<crate::effects::ScreenEffect>,
    },
    /// Gives the channel's names their spelling in the transcripts (captions follow) and the
    /// titles and descriptions. Not an undo step, as a fixed word isn't.
    Respell,
    /// Ripple-deletes these edited ranges, in one undo step.
    CutRanges {
        ranges: Vec<crate::zoom::EditedRange>,
    },
}

#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Finding {
    /// Names this problem while the edit stays at this revision.
    pub id: String,
    pub kind: Kind,
    pub severity: Severity,
    pub title: String,
    pub detail: String,
    /// Where it is on the edited timeline; none when it is about the whole video.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start_us: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub end_us: Option<u64>,
    /// What the fix does, for its button; none when it needs someone to decide.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fix_label: Option<String>,
    #[serde(skip)]
    pub fix: Option<Fix>,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CheckReport {
    pub revision: u64,
    pub duration_us: u64,
    /// Errors first, then warnings, then the rest; each in timeline order.
    pub findings: Vec<Finding>,
}

struct Builder {
    findings: Vec<Finding>,
}

impl Builder {
    fn push(
        &mut self,
        kind: Kind,
        severity: Severity,
        title: String,
        detail: String,
    ) -> &mut Finding {
        self.findings
            .push(Finding::new(kind, severity, title, detail));
        self.findings.last_mut().unwrap()
    }
}

impl Finding {
    /// A finding with no moment or fix yet, and no id until [`finished`] gives it one.
    pub(crate) fn new(kind: Kind, severity: Severity, title: String, detail: String) -> Self {
        Self {
            id: String::new(),
            kind,
            severity,
            title,
            detail,
            start_us: None,
            end_us: None,
            fix_label: None,
            fix: None,
        }
    }

    pub(crate) fn at(&mut self, start_us: u64, end_us: u64) -> &mut Self {
        self.start_us = Some(start_us);
        self.end_us = Some(end_us.max(start_us));
        self
    }

    fn fix(&mut self, label: impl Into<String>, fix: Fix) -> &mut Self {
        self.fix_label = Some(label.into());
        self.fix = Some(fix);
        self
    }
}

/// `m:ss.s` on the edited timeline.
pub fn clock(us: u64) -> String {
    let tenths = us / 100_000;
    format!("{}:{:02}.{}", tenths / 600, tenths / 10 % 60, tenths % 10)
}

fn seconds(us: u64) -> String {
    format!("{:.2} s", us as f64 / 1e6)
}

/// Checks the edit in `document` (the project at `root`). `missing` names the assets whose
/// files are gone.
pub fn run(root: &Path, document: &EditDocument, missing: &[&str]) -> CheckReport {
    let mut out = Builder {
        findings: Vec::new(),
    };
    let speech = speech_transcripts(root, document);
    missing_media(&mut out, document, missing);
    picture_gaps(&mut out, document);
    let has_sound = sound(&mut out, document);
    cuts(&mut out, document, &speech);
    clipped_words(&mut out, &speech);
    zooms(&mut out, document);
    captions(&mut out, root, document);
    caption_speed(&mut out, root, document);
    caption_contrast(&mut out, document);
    chapters(&mut out, document);
    if has_sound {
        loudness(&mut out, document);
    }
    proposals(&mut out, root);
    music_licences(&mut out, document);
    image_licences(&mut out, root, document);
    brought_pictures(&mut out, root, document);
    linked_sync(&mut out, document);
    past_media_end(&mut out, document);
    repeated_footage(&mut out, document);
    graphic_fonts(&mut out, root, document);
    graphic_reading_time(&mut out, root, document);
    graphic_sample_text(&mut out, root, document);
    graphic_text_size(&mut out, root, document);
    silent_graphics(&mut out, document);
    said_shown::find(&mut out, root, document, &speech);
    flashes::find(&mut out, root, document);
    asks::find(&mut out, root, document, &speech);
    directions_heard(&mut out, root, document);
    against_script(&mut out, root, document, &speech);
    names_spelled(&mut out, root, document);
    pace(&mut out, document, &speech);
    voice_pace::find(&mut out, root, document);
    drift::notes(&mut out, root, document);
    CheckReport {
        revision: document.revision,
        duration_us: document.duration_us(),
        findings: finished(out.findings),
    }
}

/// `report` with what the graphics' frames showed.
pub fn with_frames(mut report: CheckReport, frames: Vec<Finding>) -> CheckReport {
    report.findings.extend(frames);
    report.findings = finished(report.findings);
    report
}

/// Capped, in report order (errors first, each severity in timeline order), each with its id.
pub(crate) fn finished(findings: Vec<Finding>) -> Vec<Finding> {
    let mut findings = cap(findings);
    findings.sort_by(|a, b| {
        (a.severity, a.start_us.is_some(), a.start_us).cmp(&(
            b.severity,
            b.start_us.is_some(),
            b.start_us,
        ))
    });
    // Ids from the kind and the moment (or the thing) it is about, made unique.
    let mut taken = std::collections::HashSet::new();
    for finding in &mut findings {
        let about = match &finding.fix {
            Some(Fix::DeleteZoom { id }) | Some(Fix::RemoveChapter { id }) => id.clone(),
            _ => finding
                .start_us
                .map(|us| (us / 1000).to_string())
                .unwrap_or_else(|| "all".into()),
        };
        let base = format!("{}-{about}", finding.kind.name());
        let id = crate::ids::free_id(&base, |id| taken.contains(id));
        taken.insert(id.clone());
        finding.id = id;
    }
    findings
}

/// At most [`MAX_PER_KIND`] findings of each kind; the last one says how many more there are.
fn cap(findings: Vec<Finding>) -> Vec<Finding> {
    let mut out: Vec<Finding> = Vec::with_capacity(findings.len());
    let mut counts = std::collections::HashMap::<String, usize>::new();
    for finding in findings {
        let seen = counts.entry(finding.kind.name()).or_default();
        *seen += 1;
        if *seen <= MAX_PER_KIND {
            out.push(finding);
        }
    }
    for (kind, count) in counts {
        if count > MAX_PER_KIND {
            if let Some(last) = out.iter_mut().rev().find(|f| f.kind.name() == kind) {
                last.detail.push_str(&format!(
                    " ({} more like this are not listed.)",
                    count - MAX_PER_KIND
                ));
            }
        }
    }
    out
}

/// The transcripts of the speech on the timeline, each with the clock of its sound.
fn speech_transcripts(root: &Path, document: &EditDocument) -> Vec<(Transcript, TimelineMapper)> {
    let mut keys: Vec<String> = Vec::new();
    for track in document.sequence.audio_tracks() {
        for clip in &track.clips {
            if crate::sequence::clip_role(&document.assets, track, clip) == Some(Role::Mic) {
                let key = clip.source().key();
                if !keys.contains(&key) {
                    keys.push(key);
                }
            }
        }
    }
    keys.into_iter()
        .filter_map(|key| {
            let transcript = store::load_transcript(root, &key).ok()??;
            let mapper = document.transcript_clock(&key).ok()?;
            Some((transcript, mapper))
        })
        .collect()
}

fn missing_media(out: &mut Builder, document: &EditDocument, missing: &[&str]) {
    for asset in document
        .assets
        .iter()
        .filter(|a| missing.contains(&a.id.as_str()))
    {
        let Some(first) = document
            .sequence
            .clips()
            .filter(|(_, c)| c.asset == asset.id)
            .map(|(_, c)| c)
            .min_by_key(|c| c.start_us)
        else {
            continue;
        };
        out.push(
            Kind::MissingMedia,
            Severity::Error,
            format!("\"{}\" is missing", asset.name),
            format!(
                "Its file is gone ({}), so export stops. Put the file back or remove its clips.",
                asset.path
            ),
        )
        .at(first.start_us, first.end_us());
    }
}

/// `report` with only the fixes a clip can take: those on its own timeline (`own_timeline`), or
/// none (the video's 9:16 version). The others change the whole video.
pub fn with_clip_fixes(mut report: CheckReport, own_timeline: bool) -> CheckReport {
    for finding in &mut report.findings {
        let there = matches!(
            finding.fix,
            Some(Fix::Cut { .. } | Fix::HoldClip { .. } | Fix::CutRanges { .. })
        );
        if !(own_timeline && there) {
            finding.fix = None;
            finding.fix_label = None;
        }
    }
    report
}

/// Stretches where no visible video track shows anything: black frames.
fn picture_gaps(out: &mut Builder, document: &EditDocument) {
    let duration = document.duration_us();
    if duration == 0 {
        return;
    }
    let mut shown: Vec<(u64, u64)> = document
        .sequence
        .video_tracks()
        .filter(|t| !t.hidden)
        .flat_map(|t| t.clips.iter().map(|c| (c.start_us, c.end_us())))
        .collect();
    shown.sort_unstable();
    let mut gaps = Vec::new();
    let mut cursor = 0u64;
    for (a, b) in shown {
        if a > cursor {
            gaps.push((cursor, a));
        }
        cursor = cursor.max(b);
    }
    if cursor < duration {
        gaps.push((cursor, duration));
    }
    for (a, b) in gaps.into_iter().filter(|(a, b)| b - a >= HOLE_MIN_US) {
        let empty = document.sequence.tracks.iter().all(|t| t.is_free(a, b));
        let finding = out.push(
            Kind::BlackFrames,
            Severity::Warning,
            "Black frames".into(),
            format!(
                "{} with no picture from {} to {}{}.",
                seconds(b - a),
                clock(a),
                clock(b),
                if empty { "" } else { " (sound keeps playing)" }
            ),
        );
        finding.at(a, b);
        if empty {
            finding.fix(
                "Close the gap",
                Fix::Cut {
                    start_us: a,
                    end_us: b,
                },
            );
        }
    }
}

/// Whether the export has any sound; says so when it has none.
fn sound(out: &mut Builder, document: &EditDocument) -> bool {
    let audible = document
        .sequence
        .audio_tracks()
        .any(|t| !t.muted && !t.clips.is_empty());
    if !audible && document.duration_us() > 0 {
        out.push(
            Kind::NoSound,
            Severity::Warning,
            "No sound".into(),
            "Every audio track is empty or muted, so the video exports silent.".into(),
        );
    }
    audible
}

/// A stretch of the edit that plays its sound's moments back to back, with whether a cut
/// (a jump in the recording, or a gap) comes right before and after it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Piece {
    pub edited_start: u64,
    pub edited_end: u64,
    pub source_start: u64,
    pub source_end: u64,
    pub cut_before: bool,
    pub cut_after: bool,
}

/// The pieces of `clock`, in timeline order.
pub(crate) fn pieces(clock: &TimelineMapper) -> Vec<Piece> {
    let mut out: Vec<Piece> = Vec::new();
    let mut edited = 0u64;
    let mut broke = false;
    for interval in clock.intervals() {
        let length = interval.duration_us();
        if !interval.is_recording() {
            broke = true;
            edited += length;
            continue;
        }
        match out.last_mut() {
            Some(last) if !broke && last.source_end == interval.start_us => {
                last.edited_end = edited + length;
                last.source_end = interval.end_us;
            }
            last => {
                let cut = last.is_some();
                if let Some(last) = last {
                    last.cut_after = true;
                }
                out.push(Piece {
                    edited_start: edited,
                    edited_end: edited + length,
                    source_start: interval.start_us,
                    source_end: interval.end_us,
                    cut_before: cut,
                    cut_after: false,
                });
            }
        }
        broke = false;
        edited += length;
    }
    out
}

/// The clocks the cuts are counted on, each with its sound's key: every voice's on the
/// timeline, in the order they are first heard, else every recording's picture.
pub(crate) fn edit_clocks(document: &EditDocument) -> Vec<(Option<String>, TimelineMapper)> {
    let mut voices: Vec<(u64, crate::sequence::StreamRef)> = Vec::new();
    for track in document.sequence.audio_tracks() {
        for clip in &track.clips {
            if crate::sequence::clip_role(&document.assets, track, clip) != Some(Role::Mic) {
                continue;
            }
            match voices.iter_mut().find(|(_, s)| *s == clip.source()) {
                Some(known) => known.0 = known.0.min(clip.start_us),
                None => voices.push((clip.start_us, clip.source())),
            }
        }
    }
    voices.sort_by_key(|v| v.0);
    if !voices.is_empty() {
        return voices
            .into_iter()
            .map(|(_, source)| (Some(source.key()), document.stream_clock(&source)))
            .collect();
    }
    document
        .assets
        .iter()
        .filter(|a| a.is_recording())
        .map(|a| (None, document.picture_clock(&a.id)))
        .collect()
}

fn cuts(out: &mut Builder, document: &EditDocument, speech: &[(Transcript, TimelineMapper)]) {
    // Two microphones of one recording have the same cuts: each blip is said once.
    let mut told: Vec<(u64, u64)> = Vec::new();
    for (key, mapper) in edit_clocks(document) {
        cuts_of(out, &mut told, key.as_deref(), &pieces(&mapper), speech);
    }
}

/// The cuts of one voice.
fn cuts_of(
    out: &mut Builder,
    told: &mut Vec<(u64, u64)>,
    key: Option<&str>,
    pieces: &[Piece],
    speech: &[(Transcript, TimelineMapper)],
) {
    // The words of that sound, when it is transcribed.
    let texts: Option<Vec<(u64, u64, &str)>> = speech
        .iter()
        .find(|(t, _)| key == Some(t.track_id.as_str()))
        .map(|(t, _)| {
            t.words
                .iter()
                .filter(|w| w.kind == WordKind::Word)
                .map(|w| (w.source_start_us, w.source_end_us, w.text.as_str()))
                .collect()
        });
    if let Some(texts) = &texts {
        said_twice(out, pieces, texts);
    }
    let words: Option<Vec<(u64, u64)>> = texts
        .as_ref()
        .map(|t| t.iter().map(|&(a, b, _)| (a, b)).collect());
    for piece in pieces.iter().filter(|p| p.cut_before && p.cut_after) {
        let length = piece.edited_end - piece.edited_start;
        let blip = match &words {
            Some(words) => {
                length < FRAGMENT_MAX_US
                    && !words.iter().any(|&(a, b)| {
                        let mid = a + (b - a) / 2;
                        (piece.source_start..piece.source_end).contains(&mid)
                    })
            }
            None => length < FRAGMENT_NO_WORDS_MAX_US,
        };
        // Someone else talks there: no blip.
        let others = || {
            speech
                .iter()
                .filter(|(t, _)| key != Some(t.track_id.as_str()))
                .any(|(t, mapper)| {
                    t.words
                        .iter()
                        .filter(|w| w.kind == WordKind::Word)
                        .filter_map(|w| {
                            mapper.source_to_edited_us(
                                w.source_start_us + (w.source_end_us - w.source_start_us) / 2,
                            )
                        })
                        .any(|at| (piece.edited_start..piece.edited_end).contains(&at))
                })
        };
        let at = (piece.edited_start, piece.edited_end);
        if blip && !told.contains(&at) && !others() {
            told.push(at);
            out.push(
                Kind::Fragment,
                Severity::Warning,
                "Blip between two cuts".into(),
                format!(
                    "{} of sound with no words plays between two cuts at {}; it usually \
                     sounds like a click or half a breath.",
                    seconds(length),
                    clock(piece.edited_start)
                ),
            )
            .at(piece.edited_start, piece.edited_end)
            .fix(
                "Cut it",
                Fix::Cut {
                    start_us: piece.edited_start,
                    end_us: piece.edited_end,
                },
            );
        }
    }
}

/// The most words a join is checked for saying again.
const SAID_TWICE_MAX_WORDS: usize = 3;

/// A word as compared across a cut: lower case, letters, digits and apostrophes only.
fn comparable(text: &str) -> String {
    text.chars()
        .map(crate::transcript::language::fold_apostrophe)
        .filter(|c| c.is_alphanumeric() || *c == '\'')
        .flat_map(char::to_lowercase)
        .collect()
}

/// Words people say twice on purpose ("πω πω", "ωχ ωχ", "σιγά σιγά", "no no"), as
/// [`crate::transcript::edit::normalize`] writes them: 10 of 12 warnings on a Greek edit were
/// these (24 Dec).
const SAID_IN_PAIRS: &str =
    "πω ωχ ωπ ωπα οπα ω ωω α αχ χα χι χο μπα βου μπαμ σιγα λιγο πολυ γρηγορα \
    ελα αντε παμε ναι οχι καλα πρωτα ισα μολις μπραβο ωραια \
    no yes yeah oh wow ha haha hey bye okay ok go very really boom";

/// The words up to here are a finished sentence, so the same words after it were most
/// likely meant ("It caught fire. It caught fire!", "No? No, only...").
fn ends_sentence(text: &str) -> bool {
    let text = text.trim_end_matches(|c: char| c.is_whitespace() || "\"'”’»)".contains(c));
    // A trailing off ("I was...") is a start given up on, not an end.
    !text.ends_with("..") && !text.ends_with('…') && text.ends_with(['.', '!', '?', ';', '\u{37e}'])
}

/// Whether `text` begins with a capital letter.
fn capital(text: &str) -> bool {
    text.chars()
        .find(|c| c.is_alphabetic())
        .is_some_and(char::is_uppercase)
}

/// Cuts with the same words on both sides ("every single ‖ single pastry"): the join plays
/// them twice, usually the leftover of a restart that was trimmed as a pause. Said again after a
/// finished sentence they are left alone (CHK-4), and so are words said twice with a comma
/// between, the way people talk ("πάρα, ‖ πάρα πολύ", "σόρι, ‖ σόρι": 18 of 18 warnings on the
/// GTA 6 myths edit, 26 Dec), unless the second starts again with a capital ("single, ‖ Single
/// pastry"), which is how a restart is written (CHK-6).
fn said_twice(out: &mut Builder, pieces: &[Piece], words: &[(u64, u64, &str)]) {
    let kept = |p: &Piece| -> Vec<&str> {
        words
            .iter()
            .filter(|&&(a, b, _)| (p.source_start..p.source_end).contains(&(a + (b - a) / 2)))
            .map(|&(_, _, t)| t)
            .filter(|t| !comparable(t).is_empty())
            .collect()
    };
    for pair in pieces.windows(2) {
        let (prev, next) = (&pair[0], &pair[1]);
        if !prev.cut_after {
            continue;
        }
        let (said_before, said_after) = (kept(prev), kept(next));
        let Some(&last) = said_before.last() else {
            continue;
        };
        if ends_sentence(last) {
            continue;
        }
        let before: Vec<String> = said_before.iter().map(|t| comparable(t)).collect();
        let after: Vec<String> = said_after.iter().map(|t| comparable(t)).collect();
        let longest = (1..=SAID_TWICE_MAX_WORDS.min(before.len()).min(after.len()))
            .rev()
            .find(|&n| before[before.len() - n..] == after[..n]);
        let Some(n) = longest else {
            continue;
        };
        let restarted = capital(said_after[0]) && !capital(said_before[before.len() - n]);
        if last.trim_end().ends_with(',') && !restarted {
            continue;
        }
        // "Πω ‖ πω": a pause between the two was cut, not a false start.
        let in_pairs = |word: &String| {
            let word = crate::transcript::edit::normalize(word);
            SAID_IN_PAIRS.split_whitespace().any(|w| w == word)
        };
        if after[..n].iter().all(in_pairs) {
            continue;
        }
        let phrase = after[..n].join(" ");
        out.push(
            Kind::SaidTwice,
            Severity::Warning,
            format!("\"{phrase}\" said twice at a cut"),
            format!(
                "The cut at {} has \"{phrase}\" on both sides, so it plays twice. Cut one of \
                 them, or restore the cut if it was said twice on purpose.",
                clock(next.edited_start)
            ),
        )
        .at(
            prev.edited_end.saturating_sub(500_000),
            next.edited_start + 500_000,
        );
    }
}

/// The blips a cutting pass leaves once `cuts` (ranges of `document`'s edited time) are cut:
/// what plays between two cuts, shorter than `max_us`, with no part of a transcribed word in
/// it (any microphone's), and with `keep_sound_events` no tagged sound either. Ranges of the
/// edit before the cuts, to cut with them; none when `max_us` is 0. Without a transcript only
/// a piece too short to hold a word is a blip, as in the check.
pub(crate) fn blips_after(
    root: &Path,
    document: &EditDocument,
    cuts: &[(u64, u64)],
    max_us: u64,
    keep_sound_events: bool,
) -> Vec<(u64, u64)> {
    if max_us == 0 {
        return Vec::new();
    }
    let speech = speech_transcripts(root, document);
    let max_us = match speech.is_empty() {
        true => max_us.min(FRAGMENT_NO_WORDS_MAX_US),
        false => max_us,
    };
    let kept: Vec<(u64, u64)> = speech
        .iter()
        .flat_map(|(transcript, mapper)| {
            transcript
                .words
                .iter()
                .filter(|w| {
                    w.kind == WordKind::Word
                        || keep_sound_events
                        || sound_kind(&w.text).is_reaction()
                })
                .flat_map(|w| mapper.source_range_to_edited(w.source_start_us, w.source_end_us))
        })
        .collect();
    let cuts = crate::ranges::merge(cuts.iter().copied().filter(|(a, b)| a < b).collect());
    let blips = edit_clocks(document)
        .iter()
        .flat_map(|(_, mapper)| blips_between(&pieces(mapper), &cuts, max_us, &kept))
        .collect();
    crate::ranges::merge(blips)
}

/// Those of one voice, whose `pieces` play now: `kept` are the words of every voice.
fn blips_between(
    pieces: &[Piece],
    cuts: &[(u64, u64)],
    max_us: u64,
    kept: &[(u64, u64)],
) -> Vec<(u64, u64)> {
    // What plays once the cuts are made, with whether a cut comes right before and after it.
    let mut left: Vec<(u64, u64, bool, bool)> = Vec::new();
    for piece in pieces {
        let (from, to) = (piece.edited_start, piece.edited_end);
        let mut start = from;
        let mut cut_before = piece.cut_before || cuts.iter().any(|&(_, b)| b == from);
        for &(a, b) in cuts.iter().filter(|&&(a, b)| a < to && b > from) {
            if a > start {
                left.push((start, a, cut_before, true));
            }
            start = start.max(b);
            cut_before = true;
        }
        if start < to {
            let cut_after = piece.cut_after || cuts.iter().any(|&(a, _)| a == to);
            left.push((start, to, cut_before, cut_after));
        }
    }
    // The video's first and last moments have nothing on their other side.
    if let Some(first) = left.first_mut() {
        first.2 = false;
    }
    if let Some(last) = left.last_mut() {
        last.3 = false;
    }
    left.into_iter()
        .filter(|&(a, b, before, after)| {
            before && after && b - a < max_us && !kept.iter().any(|&(s, e)| s < b && a < e)
        })
        .map(|(a, b, _, _)| (a, b))
        .collect()
}

/// Kept words that lost more than word-edge refinement trims: cut partway through.
fn clipped_words(out: &mut Builder, speech: &[(Transcript, TimelineMapper)]) {
    for (transcript, mapper) in speech {
        for word in transcript.words.iter().filter(|w| w.kind == WordKind::Word) {
            let length = word.source_end_us.saturating_sub(word.source_start_us);
            if length == 0 {
                continue;
            }
            let kept_ranges =
                mapper.source_range_to_edited(word.source_start_us, word.source_end_us);
            // In the word's own time: a word played faster is shorter, not cut.
            let kept = mapper.source_kept_us(word.source_start_us, word.source_end_us);
            let removed = length - kept.min(length);
            if kept == 0
                || removed < CLIPPED_REMOVED_MIN_US
                || (removed as f64) < length as f64 * CLIPPED_SHARE
            {
                continue;
            }
            let (start, end) = (kept_ranges[0].0, kept_ranges.last().unwrap().1);
            out.push(
                Kind::ClippedWord,
                Severity::Warning,
                format!("\"{}\" cut partway", word.text.trim()),
                format!(
                    "A cut takes {} of this word's {}, so it may sound cut off. Restore the \
                     cut next to it or cut the whole word.",
                    seconds(removed),
                    seconds(length)
                ),
            )
            .at(start, end);
        }
    }
}

fn zooms(out: &mut Builder, document: &EditDocument) {
    for zoom in document.zooms_with_ranges() {
        let shown: u64 = zoom
            .edited_ranges
            .iter()
            .map(|r| r.end_us - r.start_us)
            .sum();
        let Some(first) = zoom.edited_ranges.first() else {
            continue;
        };
        let (start, end) = (first.start_us, zoom.edited_ranges.last().unwrap().end_us);
        if shown < ZOOM_MIN_US {
            out.push(
                Kind::ZoomTooShort,
                Severity::Warning,
                "Zoom flashes by".into(),
                format!(
                    "Cuts leave this zoom {} on screen, so it zooms in and straight back out.",
                    seconds(shown)
                ),
            )
            .at(start, end)
            .fix(
                "Delete the zoom",
                Fix::DeleteZoom {
                    id: zoom.id.clone(),
                },
            );
        }
        // A cut through a zoom's glide in or out no longer makes it jump: the glide is timed on
        // the edited video (`zoom::kept_stretches`).
    }
}

/// The pace a preset asks for (its choices' `pace`): a change on screen at least every
/// `changeEveryS`, and no talk-free stretch longer than `quietS` left at normal speed.
/// Missing or 0 checks nothing (Tutorial).
fn pace_choices(document: &EditDocument) -> (Option<u64>, Option<u64>) {
    let preset = crate::preset::of(document);
    let us = |key: &str| {
        preset
            .choices
            .get("pace")
            .and_then(|pace| pace.get(key))
            .and_then(|v| v.as_f64())
            .filter(|s| *s > 0.0)
            .map(|s| (s * 1e6) as u64)
    };
    (us("changeEveryS"), us("quietS"))
}

/// Where the picture changes on the edited timeline: cuts, zoom and effect starts, clips on
/// video tracks coming and going (graphics, B-roll, camera) and layout switches. Sorted.
fn picture_changes(document: &EditDocument) -> Vec<u64> {
    let mut at: Vec<u64> = Vec::new();
    for (_, clock) in edit_clocks(document) {
        at.extend(
            pieces(&clock)
                .iter()
                .filter(|p| p.cut_before)
                .map(|p| p.edited_start),
        );
    }
    at.extend(
        document
            .zooms_with_ranges()
            .iter()
            .filter_map(|z| z.edited_ranges.first().map(|r| r.start_us)),
    );
    for effect in &document.effects {
        if effect.kind.sound() {
            continue;
        }
        if let Some(asset) = &effect.asset {
            let clock = document.picture_clock(asset);
            at.extend(clock.source_to_edited_us(effect.start_us));
        }
    }
    for track in document.sequence.video_tracks() {
        for clip in &track.clips {
            at.push(clip.start_us);
            at.push(clip.end_us());
        }
    }
    for section in &document.layouts.sections {
        let asset = section.media.clone().or_else(|| {
            document
                .assets
                .iter()
                .find(|a| a.is_recording())
                .map(|a| a.id.clone())
        });
        if let Some(asset) = asset {
            at.extend(
                document
                    .picture_clock(&asset)
                    .source_to_edited_us(section.source_start_us),
            );
        }
    }
    at.sort_unstable();
    at.dedup();
    at
}

/// Where the graphics the video's parts placed (AUTO-4: a myth's opener, card and stamp) play
/// on the edited timeline. Merged.
fn part_graphics(document: &EditDocument) -> Vec<(u64, u64)> {
    let spans = document
        .parts
        .iter()
        .flat_map(|part| &part.placed)
        .filter(|placed| matches!(placed.mark, crate::parts::Mark::Clip { .. }))
        .filter_map(|placed| document.sequence.clip(&placed.id))
        .filter(|(_, clip)| document.asset(&clip.asset).is_some_and(|a| a.is_graphic()))
        .map(|(_, clip)| (clip.start_us, clip.end_us()))
        .collect();
    crate::ranges::merge(spans)
}

/// Stretches longer than `most` between neighbouring `marks` (with the video's start and
/// `end`), as (start, end).
fn longer_gaps(marks: &[u64], end: u64, most: u64) -> Vec<(u64, u64)> {
    let mut points: Vec<u64> = std::iter::once(0)
        .chain(marks.iter().copied().filter(|&t| t < end))
        .chain(std::iter::once(end))
        .collect();
    points.sort_unstable();
    points
        .windows(2)
        .filter(|w| w[1] - w[0] > most)
        .map(|w| (w[0], w[1]))
        .collect()
}

/// Gaming pace (the preset's `pace`): stretches where nothing on screen changes, and long
/// stretches with no one talking, to speed up or cut.
fn pace(out: &mut Builder, document: &EditDocument, speech: &[(Transcript, TimelineMapper)]) {
    let (change_every, quiet) = pace_choices(document);
    let end = document.duration_us();
    if let Some(most) = change_every {
        let words = word_starts(speech);
        let mut zooms = crate::limits::zooms(document);
        // A part's card, stamp or opener moves by itself, and the method keeps everything else
        // off it: no change is asked for while one plays.
        let gaps: Vec<(u64, u64)> = crate::ranges::subtract(
            &longer_gaps(&picture_changes(document), end, most),
            &part_graphics(document),
        )
        .into_iter()
        .filter(|(a, b)| b - a > most)
        .collect();
        for (start, stop) in gaps {
            let found = out
                .push(
                    Kind::NothingChanges,
                    Severity::Warning,
                    "Nothing changes on screen".into(),
                    format!(
                        "{} with no cut, zoom, effect or graphic at {} (the preset wants a \
                         change every {}).",
                        seconds(stop - start),
                        clock(start),
                        seconds(most)
                    ),
                )
                .at(start, stop);
            let effects = still_zooms(document, (start, stop), most, &words, &mut zooms);
            let fills = effects.len() >= zooms_needed(stop - start, most);
            if !effects.is_empty() {
                found.fix(
                    match effects.len() {
                        1 => "Add a snap zoom".to_string(),
                        n => format!("Add {n} snap zooms"),
                    },
                    Fix::AddEffects { effects },
                );
            }
            if !fills {
                found.detail.push_str(
                    " Add a camera punch, a sticker or a cut: zooms can't fill it (a graphic, \
                     no screen recording or the preset's zooms a minute).",
                );
            }
        }
    }
    let Some(most) = quiet else {
        return;
    };
    let mut said: Vec<u64> = Vec::new();
    for (transcript, mapper) in speech {
        for word in transcript.words.iter().filter(|w| w.kind == WordKind::Word) {
            said.extend(mapper.source_to_edited_us(word.source_start_us));
            said.extend(mapper.source_to_edited_us(word.source_end_us.saturating_sub(1)));
        }
    }
    if said.is_empty() {
        return;
    }
    for (start, stop) in longer_gaps(&said, end, most) {
        out.push(
            Kind::QuietGameplay,
            Severity::Info,
            "Long stretch with no talking".into(),
            format!(
                "No one talks for {} at {}: unless the game shows something worth watching, \
                 speed it up (`speed`, 2 to 4 times, with a whoosh) or cut it.",
                seconds(stop - start),
                clock(start)
            ),
        )
        .at(start, stop);
    }
}

/// A snap zoom the check offers where nothing changes: gentle, on the middle of the picture,
/// easing back out.
const STILL_ZOOM_US: u64 = 1_200_000;
const STILL_ZOOM_SCALE: f32 = 1.2;
/// A zoom moves this far at most to start on a word.
const STILL_ZOOM_REACH_US: u64 = 1_500_000;

/// Where words start on the edited timeline, sorted.
fn word_starts(speech: &[(Transcript, TimelineMapper)]) -> Vec<u64> {
    let mut at: Vec<u64> = speech
        .iter()
        .flat_map(|(transcript, mapper)| {
            transcript
                .words
                .iter()
                .filter(|w| w.kind == WordKind::Word)
                .filter_map(|w| mapper.source_to_edited_us(w.source_start_us))
        })
        .collect();
    at.sort_unstable();
    at
}

/// How many changes a still stretch `length` long needs so none of its parts is longer than
/// `most`.
fn zooms_needed(length: u64, most: u64) -> usize {
    (length.div_ceil(most.max(1)) as usize)
        .saturating_sub(1)
        .max(1)
}

/// Snap zooms that leave no part of the still stretch `span` longer than `most`: evenly
/// spaced, each moved onto the nearest word starting near it where that still leaves no part
/// longer than `most`, none under a graphic and none
/// over the preset's zooms a minute (`taken` holds the zooms there are, and gets these).
fn still_zooms(
    document: &EditDocument,
    (start, stop): (u64, u64),
    most: u64,
    words: &[u64],
    taken: &mut Vec<u64>,
) -> Vec<crate::effects::ScreenEffect> {
    use crate::effects::{Area, EffectKind, Hype, ScreenEffect};
    let per_minute = crate::limits::of(document).zooms_per_minute;
    let n = zooms_needed(stop - start, most);
    let step = (stop - start) / (n as u64 + 1);
    let mut next = document.clone();
    let mut effects = Vec::new();
    // Where the last change is: a zoom moved onto a word must still leave no part longer
    // than `most`, before it or for the zooms after it, and never start on the one before.
    let mut previous = start;
    for k in 1..=n as u64 {
        let even = start + k * step;
        let after = n as u64 - k;
        let earliest = (previous + STILL_ZOOM_US)
            .max(even.saturating_sub(STILL_ZOOM_REACH_US))
            .max(stop.saturating_sub((after + 1) * most));
        let latest = (previous + most).min(even + STILL_ZOOM_REACH_US);
        let at = if earliest > latest {
            even
        } else {
            words
                .iter()
                .copied()
                .filter(|&w| (earliest..=latest).contains(&w))
                .min_by_key(|&w| w.abs_diff(even))
                .unwrap_or(even.clamp(earliest, latest))
        };
        let until = at + STILL_ZOOM_US;
        if until >= stop || crate::hype::in_graphic(document, at) {
            continue;
        }
        if per_minute.is_some_and(|most| !crate::limits::room_in_a_minute(taken, at, most)) {
            continue;
        }
        let Ok((asset, source_start, source_end)) = crate::effects::anchor(document, at, until)
        else {
            continue;
        };
        let effect = ScreenEffect {
            id: crate::effects::new_id(&next),
            kind: EffectKind::SnapZoom,
            asset: Some(asset),
            start_us: source_start,
            end_us: source_end,
            area: Area {
                x: 0.0,
                y: 0.0,
                w: 1.0,
                h: 1.0,
            },
            amount: Some(STILL_ZOOM_SCALE),
            graphic: None,
            hype: Some(Hype {
                frames: Some(2),
                ease_out: true,
                ..Hype::default()
            }),
        };
        let Ok(effect) = crate::effects::checked(&next, effect) else {
            continue;
        };
        next.effects.push(effect.clone());
        taken.push(at);
        effects.push(effect);
        previous = at;
    }
    effects
}

/// Graphics that come in with no sound where the preset wants one on each (SND-14).
fn silent_graphics(out: &mut Builder, document: &EditDocument) {
    for (start, end, name) in crate::graphic_sounds::silent(document) {
        out.push(
            Kind::GraphicSilent,
            Severity::Info,
            format!("\"{name}\" comes in silent"),
            "This preset puts a short sound on each graphic: `library` `kind: sound` \
             `op: cues` places each graphic's own, unless the silence is meant."
                .into(),
        )
        .at(start, end);
    }
}

/// The size of a camera's picture: from the recording's manifest, else the asset's own.
fn camera_size(asset: &Asset, stream: &str) -> (u32, u32) {
    let from_manifest = || -> Option<(u32, u32)> {
        let bytes = std::fs::read(Path::new(&asset.path).join("manifest.json")).ok()?;
        let manifest: crate::project::ProjectManifest = serde_json::from_slice(&bytes).ok()?;
        let track = manifest.tracks.iter().find(|t| t.id == stream)?;
        Some((track.width?, track.height?))
    };
    if asset.is_recording() {
        from_manifest().unwrap_or((1280, 720))
    } else if asset.width > 0 && asset.height > 0 {
        (asset.width, asset.height)
    } else {
        (1280, 720)
    }
}

fn captions(out: &mut Builder, root: &Path, document: &EditDocument) {
    let settings = &document.captions;
    if !settings.enabled || document.short_layout.is_some() {
        return;
    }
    let cues = crate::export::caption_track_cues(document, settings, |key| {
        store::load_transcript(root, key).ok().flatten()
    });
    let Some(cues) = cues else {
        out.push(
            Kind::CaptionsWithoutTranscript,
            Severity::Warning,
            "Captions are on but nothing is transcribed".into(),
            "No captions will show. Transcribe the speech, or switch captions off.".into(),
        );
        return;
    };
    if settings.key_lines_only && cues.is_empty() {
        out.push(
            Kind::CaptionsWithoutTranscript,
            Severity::Warning,
            "Captions show on key lines only, and no line is marked".into(),
            "No captions will show. Mark the key lines with a coloured word, or show every line."
                .into(),
        );
        return;
    }
    let layout = &document.layout;
    let Ok((canvas_w, canvas_h)) = layout.preview_dimensions() else {
        return;
    };
    let cues: Vec<_> = cues.into_iter().map(|(_, cue)| cue).collect();
    let look = crate::captions::CaptionLook::of(document);
    let layouts = crate::layouts::resolve::of_document(document);
    let mut sizes = std::collections::HashMap::<(String, String), (u32, u32)>::new();
    // (cue start, cue end, the bubble's top and bottom) of each caption over the bubble.
    let mut covered: Vec<(u64, u64, u32, u32)> = Vec::new();
    for cue in &cues {
        let mid = cue.start_us + (cue.end_us - cue.start_us) / 2;
        // Only while a bubble shows (another layout puts the camera elsewhere).
        let crate::layouts::Layout::Bubble(bubble) = layouts.layout_at(mid) else {
            continue;
        };
        let Some((_, clip)) = document.top_clip_at(mid, Role::Webcam) else {
            continue;
        };
        let Some(asset) = document.asset(&clip.asset) else {
            continue;
        };
        let (src_w, src_h) = *sizes
            .entry((clip.asset.clone(), clip.stream.clone()))
            .or_insert_with(|| camera_size(asset, &clip.stream));
        let (bx, by, bw, bh) =
            crate::render::webcam_bubble_rect(canvas_w, canvas_h, src_w, src_h, layout, bubble);
        let Some((w, h)) = crate::captions::cue_size(cue, settings, &look, canvas_w, canvas_h)
        else {
            continue;
        };
        let (x, y) = crate::captions::placement(settings, canvas_w, canvas_h, w, h);
        if x < bx + bw && bx < x + w && y < by + bh && by < y + h {
            covered.push((cue.start_us, cue.end_us, by, by + bh));
        }
    }
    let Some(&(first_start, first_end, _, _)) = covered.first() else {
        return;
    };
    let finding = out.push(
        Kind::CaptionsCoverWebcam,
        Severity::Warning,
        "Captions cover the webcam".into(),
        format!(
            "{} of {} captions overlap the webcam bubble, the first at {}.",
            covered.len(),
            cues.len(),
            clock(first_start)
        ),
    );
    finding.at(first_start, first_end);
    // Captions moved clear of the bubble: above it from the bottom, below it from the top.
    let clearance = CAPTION_CLEARANCE_PCT / 100.0 * canvas_h as f32;
    let needed_px = match settings.position.as_str() {
        "bottom" => covered
            .iter()
            .map(|&(_, _, top, _)| canvas_h as f32 - top as f32 + clearance)
            .fold(0.0, f32::max),
        "top" => covered
            .iter()
            .map(|&(_, _, _, bottom)| bottom as f32 + clearance)
            .fold(0.0, f32::max),
        _ => return,
    };
    let offset_pct = (needed_px / canvas_h as f32 * 100.0 * 2.0).ceil() / 2.0;
    if offset_pct > settings.offset_pct && offset_pct <= crate::captions::OFFSET_PCT_RANGE.1 {
        finding.fix(
            format!(
                "Move captions {} the bubble ({offset_pct}% from the {})",
                if settings.position == "bottom" {
                    "above"
                } else {
                    "below"
                },
                settings.position
            ),
            Fix::CaptionOffset { offset_pct },
        );
    }
}

/// Captions shown too briefly to read: one finding for all of them, at the first.
fn caption_speed(out: &mut Builder, root: &Path, document: &EditDocument) {
    let settings = &document.captions;
    if !settings.enabled {
        return;
    }
    let Some(cues) = crate::export::caption_track_cues(document, settings, |key| {
        store::load_transcript(root, key).ok().flatten()
    }) else {
        return;
    };
    let fast: Vec<_> = cues
        .iter()
        .map(|(_, cue)| cue)
        .filter(|cue| {
            let shown = cue.end_us.saturating_sub(cue.start_us);
            shown < CAPTION_MIN_US
                || cue.words.len() as f64 / (shown.max(1) as f64 / 1e6) > CAPTION_MAX_WORDS_PER_S
        })
        .collect();
    let Some(first) = fast.first() else {
        return;
    };
    out.push(
        Kind::CaptionsTooFast,
        Severity::Info,
        "Some captions go by too fast to read".into(),
        format!(
            "{} of {} captions are on screen under {} s or show more than {} words a second, \
             the first at {}. Fewer words per caption gives each one longer.",
            fast.len(),
            cues.len(),
            CAPTION_MIN_US as f64 / 1e6,
            CAPTION_MAX_WORDS_PER_S,
            clock(first.start_us)
        ),
    )
    .at(first.start_us, first.end_us);
}

/// A `#RRGGBB` colour as 0 to 1 per channel, as the frame holds it (sRGB, not linear).
fn srgb(hex: &str) -> [f64; 3] {
    crate::project::layout::parse_hex_rgb(hex)
        .unwrap_or([255, 255, 255])
        .map(|c| c as f64 / 255.0)
}

/// WCAG's relative luminance of an sRGB colour, 0 to 1.
fn luminance(rgb: [f64; 3]) -> f64 {
    let [r, g, b] = rgb.map(|c| {
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    });
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

/// `top` at `alpha` over `under`, mixed as captions are drawn onto the frame (in sRGB).
fn over(top: [f64; 3], alpha: f64, under: [f64; 3]) -> [f64; 3] {
    [0, 1, 2].map(|i| top[i] * alpha + under[i] * (1.0 - alpha))
}

fn contrast(a: [f64; 3], b: [f64; 3]) -> f64 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// The weakest contrast caption text has with what is right behind its letters, over a black
/// and a white picture: the box (mixed over the picture) or the picture, and the outline round
/// the letters when there is one, whichever stands out more.
fn caption_text_contrast(captions: &crate::captions::CaptionSettings) -> (f64, &'static str) {
    let text = srgb(&captions.text_color);
    let box_color = srgb(&captions.background_color);
    let opacity = captions.background_opacity.clamp(0.0, 1.0) as f64;
    [([0.0; 3], "dark"), ([1.0; 3], "light")]
        .into_iter()
        .map(|(picture, name)| {
            let behind = if captions.background {
                over(box_color, opacity, picture)
            } else {
                picture
            };
            let mut best = contrast(text, behind);
            if captions.outline {
                let ring = over([0.0; 3], CAPTION_OUTLINE_ALPHA, behind);
                best = best.max(contrast(text, ring));
            }
            (best, name)
        })
        .fold((f64::INFINITY, "dark"), |worst, this| {
            if this.0 < worst.0 {
                this
            } else {
                worst
            }
        })
}

/// Caption text that its box or outline does not set apart from a dark or a light picture.
/// The style's look decides it, so one finding for the video; the emphasis word is left alone
/// (an accent, one word in a caption).
fn caption_contrast(out: &mut Builder, document: &EditDocument) {
    if !document.captions.enabled {
        return;
    }
    let mut captions = document.captions.clone();
    let style = crate::style::of(document);
    crate::style::dress_captions(&mut captions, &style, crate::style::is_portrait(document));
    let (ratio, picture) = caption_text_contrast(&captions);
    if ratio >= CAPTION_MIN_CONTRAST {
        return;
    }
    let backing = match (captions.background, captions.outline) {
        (true, true) => "its box and outline",
        (true, false) => "its box",
        (false, true) => "its outline",
        (false, false) => "nothing (no box or outline)",
    };
    out.push(
        Kind::CaptionsLowContrast,
        Severity::Warning,
        "Captions are hard to read on some pictures".into(),
        format!(
            "Caption text {} has {backing} behind it, so over a {picture} picture it stands \
             out only {ratio:.1}:1 (at least {CAPTION_MIN_CONTRAST}:1 reads). Change the \
             style's caption text colour, or turn on its outline or a stronger box.",
            captions.text_color
        ),
    );
}

fn chapters(out: &mut Builder, document: &EditDocument) {
    if document.chapters.is_empty() {
        return;
    }
    for chapter in &document.chapters {
        if crate::chapters::edited_at(chapter, document).is_none() {
            out.push(
                Kind::ChapterCut,
                Severity::Warning,
                format!("Chapter \"{}\" was cut", chapter.title),
                "The moment it starts at is no longer in the edit, so export leaves it out. \
                 Remove it, or make chapters again after the last cut."
                    .into(),
            )
            .fix(
                "Remove the chapter",
                Fix::RemoveChapter {
                    id: chapter.id.clone(),
                },
            );
        }
    }
    let placed = crate::chapters::timeline(&document.chapters, document);
    let duration = document.duration_us();
    if (1..MIN_CHAPTERS).contains(&placed.len()) {
        out.push(
            Kind::TooFewChapters,
            Severity::Info,
            format!(
                "Only {} chapter{}",
                placed.len(),
                if placed.len() == 1 { "" } else { "s" }
            ),
            format!("YouTube shows chapters only when a video has at least {MIN_CHAPTERS}."),
        );
    }
    for (i, (start, title)) in placed.iter().enumerate() {
        let end = placed.get(i + 1).map_or(duration, |next| next.0);
        let length = end.saturating_sub(*start);
        if length < CHAPTER_MIN_US {
            out.push(
                Kind::ChapterTooShort,
                Severity::Warning,
                format!("Chapter \"{title}\" is short"),
                format!(
                    "It lasts {}; YouTube shows no chapters at all when one is under 10 s.",
                    seconds(length)
                ),
            )
            .at(*start, end);
        }
    }
}

fn loudness(out: &mut Builder, document: &EditDocument) {
    let audio = &document.audio;
    let fix = Fix::Normalize {
        target_lufs: YOUTUBE_LUFS,
    };
    if !audio.normalize {
        out.push(
            Kind::Loudness,
            Severity::Info,
            "Loudness is not normalized".into(),
            format!(
                "YouTube plays videos at {YOUTUBE_LUFS} LUFS and never turns a quiet one up; \
                 normalizing makes the level match other videos."
            ),
        )
        .fix(format!("Normalize to {YOUTUBE_LUFS} LUFS"), fix);
    } else if audio.target_lufs < YOUTUBE_LUFS - QUIET_TARGET_MARGIN {
        out.push(
            Kind::Loudness,
            Severity::Info,
            "Normalized quieter than YouTube".into(),
            format!(
                "The target is {} LUFS; YouTube plays at {YOUTUBE_LUFS} and never turns a \
                 quiet video up, so it will sound quieter than others.",
                audio.target_lufs
            ),
        )
        .fix(format!("Normalize to {YOUTUBE_LUFS} LUFS"), fix);
    }
}

fn proposals(out: &mut Builder, root: &Path) {
    let Ok(proposals) = crate::proposals::load(root) else {
        return;
    };
    let pending = proposals
        .batches
        .iter()
        .filter(|b| b.status == crate::proposals::Status::Pending)
        .count();
    if pending > 0 {
        out.push(
            Kind::ProposalsPending,
            Severity::Info,
            format!(
                "{pending} agent proposal{} waiting",
                if pending == 1 { "" } else { "s" }
            ),
            "They are not in the edit until accepted in the Agent panel.".into(),
        );
    }
}

/// Music playing in the edit must need no credit (George, 21 Oct): music whose licence asks
/// for credit, or isn't known, is flagged; so are sound effects whose licence asks for credit
/// (an effect with none set is usually the user's own).
fn music_licences(out: &mut Builder, document: &EditDocument) {
    let mut seen = Vec::new();
    for track in document.sequence.audio_tracks().filter(|t| !t.muted) {
        for clip in &track.clips {
            let role = crate::sequence::clip_role(&document.assets, track, clip);
            if !matches!(role, Some(Role::Music | Role::Effects)) || seen.contains(&clip.asset) {
                continue;
            }
            seen.push(clip.asset.clone());
            let Some(asset) = document.asset(&clip.asset) else {
                continue;
            };
            let music = role == Some(Role::Music);
            let why = match &asset.licence {
                Some(l) if l.kind.needs_no_credit() => continue,
                None if !music => continue,
                Some(l) => match crate::music_library::refused(l) {
                    Some(why) => why,
                    None => continue,
                },
                None => "its licence isn't known",
            };
            out.push(
                Kind::MusicLicence,
                Severity::Warning,
                format!("\"{}\" may need credit", asset.name),
                format!(
                    "It plays as {}, but {why}. Use one free for monetised videos with no \
                     credit (CC0, public domain), or set its licence if you know it.",
                    if music { "music" } else { "a sound effect" }
                ),
            )
            .at(clip.start_us, clip.end_us());
        }
    }
}

/// Pictures brought into graphics from outside the library (FCL-6): a credited file whose
/// credit the video's description doesn't give, and drawn pictures while the package's AI
/// disclosure is off. Once per graphic.
fn brought_pictures(out: &mut Builder, root: &Path, document: &EditDocument) {
    let package = crate::publish::packages(root).remove("video");
    let description = package
        .as_ref()
        .map(|p| p.description.to_lowercase())
        .unwrap_or_default();
    let mut seen: Vec<&str> = Vec::new();
    for clip in document.sequence.video_tracks().flat_map(|t| &t.clips) {
        let Some(asset) = document.asset(&clip.asset).filter(|a| a.is_graphic()) else {
            continue;
        };
        if seen.contains(&asset.id.as_str()) {
            continue;
        }
        seen.push(&asset.id);
        let pictures = crate::graphics::pictures::shown(&crate::graphics::folder(root, &asset.id));
        let mut uncredited: Vec<&str> = Vec::new();
        for credit in pictures.iter().filter_map(|p| p.credit()) {
            if !description.contains(&credit.to_lowercase()) && !uncredited.contains(&credit) {
                uncredited.push(credit);
            }
        }
        if !uncredited.is_empty() {
            out.push(
                Kind::ImageCredit,
                Severity::Warning,
                format!("\"{}\" shows pictures to credit", asset.name),
                format!(
                    "Credit {} in the description (`publish` `op: set`), as they were brought \
                     in.",
                    uncredited.join("; ")
                ),
            )
            .at(clip.start_us, clip.end_us());
        }
        let drawn = pictures
            .iter()
            .any(|p| p.origin == crate::graphics::pictures::Origin::Drawn);
        if drawn && package.as_ref().is_some_and(|p| !p.ai_disclosure) {
            out.push(
                Kind::ImageDisclosure,
                Severity::Warning,
                format!("\"{}\" shows a drawn picture", asset.name),
                "An image model drew it, and the package's AI disclosure is off: turn it on \
                 (`publish` `op: set` `aiDisclosure: true`) or swap the picture."
                    .into(),
            )
            .at(clip.start_us, clip.end_us());
        }
    }
}

/// Graphics on the timeline carrying a library picture whose licence asks for credit or a
/// check (a portrait, a wordmark, a flag): once per graphic, naming what each asks.
fn image_licences(out: &mut Builder, root: &Path, document: &EditDocument) {
    let mut seen: Vec<&str> = Vec::new();
    for clip in document.sequence.video_tracks().flat_map(|t| &t.clips) {
        let Some(asset) = document.asset(&clip.asset).filter(|a| a.is_graphic()) else {
            continue;
        };
        if seen.contains(&asset.id.as_str()) {
            continue;
        }
        seen.push(&asset.id);
        let dir = crate::graphics::folder(root, &asset.id);
        // One look per video (GFX-5): pictures drawn for another look than the graphic's style.
        let own = crate::graphics::read_source(&dir)
            .ok()
            .and_then(|s| s.style);
        let look = crate::image_library::look_of(document, own.as_deref());
        let strangers = crate::image_library::other_looks_in(&dir, &look.id);
        if !strangers.is_empty() {
            let names: Vec<String> = strangers.iter().map(|i| i.file_name()).collect();
            out.push(
                Kind::ImageLook,
                Severity::Warning,
                format!("\"{}\" mixes in another look's pictures", asset.name),
                format!(
                    "{} {} drawn for another look than this video's ({}). Swap {} for the {} \
                     look's.",
                    names.join(", "),
                    if names.len() == 1 { "is" } else { "are" },
                    look.id,
                    if names.len() == 1 { "it" } else { "them" },
                    look.id
                ),
            )
            .at(clip.start_us, clip.end_us());
        }
        let unfree = crate::image_library::unfree_in(&dir);
        if unfree.is_empty() {
            continue;
        }
        let asks: Vec<String> = unfree
            .iter()
            .map(|i| {
                format!(
                    "{}: {}",
                    i.file_name(),
                    i.rights.as_deref().unwrap_or("its licence isn't known")
                )
            })
            .collect();
        out.push(
            Kind::ImageLicence,
            Severity::Warning,
            format!(
                "\"{}\" shows pictures that need credit or a check",
                asset.name
            ),
            format!(
                "{}. Use them only with the user's word, credited as asked (in the \
                 description), or swap them for a library illustration.",
                asks.join("; ")
            ),
        )
        .at(clip.start_us, clip.end_us());
    }
}

/// Names in a `font-family` list that are always there: CSS's generic families, the system
/// font's names, and the style's fonts by variable (checked as the style's).
fn always_there(family: &str) -> bool {
    let f = family.trim().to_ascii_lowercase();
    f.starts_with("var(")
        || matches!(
            f.as_str(),
            "serif"
                | "sans-serif"
                | "monospace"
                | "cursive"
                | "fantasy"
                | "system-ui"
                | "ui-sans-serif"
                | "ui-serif"
                | "ui-monospace"
                | "ui-rounded"
                | "-apple-system"
                | "blinkmacsystemfont"
                | "inherit"
                | "initial"
                | "unset"
                | "segoe ui"
        )
}

/// The first family of each `font-family` declaration in a composition: the one it asks for
/// (later ones are fallbacks).
fn wanted_families(html: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for (i, _) in html.match_indices("font-family") {
        let rest = &html[i + "font-family".len()..];
        let Some(rest) = rest.trim_start().strip_prefix(':') else {
            continue;
        };
        // Up to the declaration's end, or an inline style attribute's.
        let value = rest.split([';', '}', '>', '\n']).next().unwrap_or("");
        let first = value
            .split(',')
            .next()
            .unwrap_or("")
            .trim()
            .trim_matches(['\'', '"'])
            .trim();
        if !first.is_empty() && !always_there(first) && !out.iter().any(|f| f == first) {
            out.push(first.to_string());
        }
    }
    out
}

/// Graphics whose fonts aren't there when they render: their style's fonts, and families a
/// composition names itself. The renderer then draws a fallback, so the graphic looks wrong.
fn graphic_fonts(out: &mut Builder, root: &Path, document: &EditDocument) {
    let mut styles_seen: Vec<String> = Vec::new();
    let mut assets_seen: Vec<&str> = Vec::new();
    for clip in document.sequence.video_tracks().flat_map(|t| &t.clips) {
        let Some(asset) = document.asset(&clip.asset).filter(|a| a.is_graphic()) else {
            continue;
        };
        if assets_seen.contains(&asset.id.as_str()) {
            continue;
        }
        assets_seen.push(&asset.id);
        let dir = crate::graphics::folder(root, &asset.id);
        let style_name = crate::graphics::read_source(&dir)
            .ok()
            .and_then(|s| s.style)
            .unwrap_or_else(|| document.style.clone());
        if !styles_seen.contains(&style_name) {
            styles_seen.push(style_name.clone());
            let style = crate::style::store::resolve(&style_name);
            for (which, status) in style.fonts_status() {
                if let Err(why) = status {
                    out.push(
                        Kind::GraphicFont,
                        Severity::Warning,
                        format!("Style {}'s {which} font isn't there", style.name),
                        format!(
                            "Its graphics (\"{}\" first) render in a fallback. {why}.",
                            asset.name
                        ),
                    )
                    .at(clip.start_us, clip.end_us());
                }
            }
        }
        let html = std::fs::read_to_string(dir.join(crate::graphics::ENTRY)).unwrap_or_default();
        for family in wanted_families(&html) {
            let font = crate::style::Font {
                family: family.clone(),
                file: None,
            };
            // A family the style carries as a file is loaded by the render.
            let kit = crate::style::store::resolve(&style_name).kit();
            let fonts = &kit.type_.fonts;
            if fonts
                .each()
                .iter()
                .any(|f| f.family.eq_ignore_ascii_case(&family) && f.file.is_some())
            {
                continue;
            }
            if crate::captions::fonts::availability(&font, None, &[]).is_err() {
                out.push(
                    Kind::GraphicFont,
                    Severity::Warning,
                    format!("\"{}\" asks for a font that isn't there", asset.name),
                    format!(
                        "{family} is not installed on this computer, so it renders in a \
                         fallback. Use the style's fonts (var(--type-font-title), \
                         var(--type-font-body)) or one that is installed."
                    ),
                )
                .at(clip.start_us, clip.end_us());
            }
        }
    }
}

/// Words a viewer reads in a second.
const READ_WORDS_PER_S: f64 = 3.0;

/// How many words a graphic puts on screen, and the words: its text variables (as set, else their defaults) and
/// any text written into its composition.
fn graphic_words(dir: &Path) -> (usize, String) {
    let html = std::fs::read_to_string(dir.join(crate::graphics::ENTRY)).unwrap_or_default();
    let set = crate::graphics::read_source(dir)
        .map(|s| s.variables)
        .unwrap_or_default();
    let mut texts: Vec<String> = crate::graphics::parse_declarations(&html)
        .unwrap_or_default()
        .iter()
        .filter(|d| d.kind == "string")
        .filter_map(|d| set.get(&d.id).unwrap_or(&d.default).as_str())
        .map(String::from)
        .collect();
    texts.extend(crate::graphics::gate::fixed_text(&html));
    let all = shown_once(texts).join(" ");
    // A list's lines are written one text split by `|` (the verdict's evidence, a table's
    // rows): each line is read on its own.
    let count = all
        .split(|c: char| c.is_whitespace() || c == '|')
        .filter(|w| !w.is_empty())
        .count();
    (count, all.replace('|', " / "))
}

/// `texts` without one that repeats part of another: a quote's marked words are read once,
/// as part of the quote (dogfood, 2 Jan: a quote card counted its highlight twice). Only whole
/// words repeat: "art" is not read inside "start".
fn shown_once(texts: Vec<String>) -> Vec<String> {
    let words = |t: &str| -> Vec<String> {
        t.split(|c: char| c.is_whitespace() || c == '|')
            .map(|w| {
                w.trim_matches(|c: char| !c.is_alphanumeric())
                    .to_lowercase()
            })
            .filter(|w| !w.is_empty())
            .collect()
    };
    let all: Vec<Vec<String>> = texts.iter().map(|t| words(t)).collect();
    let inside = |me: &[String], other: &[String]| {
        other.len() > me.len() && other.windows(me.len()).any(|w| w == me)
    };
    texts
        .into_iter()
        .enumerate()
        .filter(|(i, _)| {
            let me = &all[*i];
            !me.is_empty()
                && !all
                    .iter()
                    .enumerate()
                    .any(|(j, other)| j != *i && inside(me, other))
                // Two equal texts: the first is read.
                && !all[..*i].contains(me)
        })
        .map(|(_, t)| t)
        .collect()
}

/// The texts a graphic made from a template shows, when every one is still that template's
/// example; `None` when it has no template, no example text, or any of it was changed.
fn template_example_left(dir: &Path) -> Option<Vec<String>> {
    let source = crate::graphics::read_source(dir).ok()?;
    let template = crate::graphics::templates::find(source.template.as_deref()?).ok()?;
    if template.says_what_it_should() {
        return None;
    }
    let examples: Vec<_> = crate::graphics::parse_declarations(template.html())
        .ok()?
        .into_iter()
        .filter(|d| d.kind == "string" && d.default.as_str().is_some_and(|t| !t.is_empty()))
        .collect();
    let html = std::fs::read_to_string(dir.join(crate::graphics::ENTRY)).ok()?;
    let own = crate::graphics::parse_declarations(&html).ok()?;
    let shown = |id: &str| {
        source
            .variables
            .get(id)
            .or_else(|| own.iter().find(|d| d.id == id).map(|d| &d.default))
            .cloned()
    };
    let untouched = examples
        .iter()
        .all(|d| shown(&d.id).as_ref() == Some(&d.default));
    (untouched && !examples.is_empty()).then(|| {
        examples
            .iter()
            .filter_map(|d| d.default.as_str().map(String::from))
            .collect()
    })
}

/// Graphics made from a template whose every text is still the template's example ("Save
/// before you switch branches"): its variables were left out when it was added.
fn graphic_sample_text(out: &mut Builder, root: &Path, document: &EditDocument) {
    let mut seen: Vec<&str> = Vec::new();
    for clip in document.sequence.video_tracks().flat_map(|t| &t.clips) {
        let Some(asset) = document.asset(&clip.asset).filter(|a| a.is_graphic()) else {
            continue;
        };
        if seen.contains(&asset.id.as_str()) {
            continue;
        }
        seen.push(&asset.id);
        let dir = crate::graphics::folder(root, &asset.id);
        let Some(left) = template_example_left(&dir) else {
            continue;
        };
        // Its words are the video's own chapters.
        let html = std::fs::read_to_string(dir.join(crate::graphics::ENTRY)).unwrap_or_default();
        if crate::graphics::read_source(&dir)
            .is_ok_and(|s| crate::graphics::place::fills_parts(&html, &s.variables, document))
        {
            continue;
        }
        out.push(
            Kind::GraphicSampleText,
            Severity::Warning,
            format!("\"{}\" still shows its template's example text", asset.name),
            format!(
                "It reads \"{}\". Give it its own (`graphic_set` `variables`).",
                left.join(" / ")
            ),
        )
        .at(clip.start_us, clip.end_us());
    }
}

/// Graphics on screen for less time than their words take to read (about three a second):
/// a hint, as a diagram read at a glance can hold more.
fn graphic_reading_time(out: &mut Builder, root: &Path, document: &EditDocument) {
    for clip in document.sequence.video_tracks().flat_map(|t| &t.clips) {
        let Some(asset) = document.asset(&clip.asset).filter(|a| a.is_graphic()) else {
            continue;
        };
        let (words, text) = graphic_words(&crate::graphics::folder(root, &asset.id));
        let needs_us = (words as f64 / READ_WORDS_PER_S * 1e6) as u64;
        if words == 0 || needs_us <= clip.duration_us {
            continue;
        }
        out.push(
            Kind::GraphicReadingTime,
            Severity::Info,
            format!("\"{}\" may be too short to read", asset.name),
            format!(
                "It shows {words} words (\"{}\") for {}; reading them takes about {}. \
                 Lengthen it, cut words, or keep it if it is read at a glance.",
                said_shown::shorten(&text),
                seconds(clip.duration_us),
                seconds(needs_us)
            ),
        )
        .at(clip.start_us, clip.end_us());
    }
}

/// The smallest text a graphic should show, as a share of the screen's short side (GAP-030).
/// Apple's smallest recommended iOS text size is 11 pt; a phone about 390 pt wide shows a 9:16
/// video full width, and a 16:9 one full width turned sideways, so the short side spans about
/// 390 pt and 11 pt is 2.8% of it.
const MIN_TEXT_SHARE: f64 = 0.028;

/// A CSS `font-size` value in vmin of a composition whose short side is `short_px`, with the
/// look's tokens (`--type-*`...): `8vmin`, `40px`, `var(--type-text)`, `calc(var(--type-label)
/// * 0.8)`. `None` for what can't be told from the file alone (em, %, clamp...).
fn font_size_vmin(
    value: &str,
    tokens: &std::collections::BTreeMap<String, String>,
    short_px: f64,
    depth: u8,
) -> Option<f64> {
    let value = value.trim().trim_end_matches("!important").trim();
    if depth > 4 {
        return None;
    }
    if let Some(n) = value.strip_suffix("vmin") {
        return n.trim().parse().ok();
    }
    if let Some(n) = value.strip_suffix("px") {
        return n.trim().parse::<f64>().ok().map(|px| px / short_px * 100.0);
    }
    if let Some(name) = value
        .strip_prefix("var(--")
        .and_then(|v| v.strip_suffix(')'))
    {
        let name = name.split(',').next()?.trim();
        return font_size_vmin(tokens.get(name)?, tokens, short_px, depth + 1);
    }
    let inner = value.strip_prefix("calc(")?.strip_suffix(')')?;
    let (a, b) = inner.split_once('*')?;
    let (a, b) = (a.trim(), b.trim());
    match (a.parse::<f64>(), b.parse::<f64>()) {
        (_, Ok(k)) => font_size_vmin(a, tokens, short_px, depth + 1).map(|v| v * k),
        (Ok(k), _) => font_size_vmin(b, tokens, short_px, depth + 1).map(|v| v * k),
        _ => None,
    }
}

/// Graphics with text smaller than a phone shows legibly ([`MIN_TEXT_SHARE`]), read from the
/// sizes their composition asks for with the style's look. Text sized some other way (em, %)
/// is not measured.
fn graphic_text_size(out: &mut Builder, root: &Path, document: &EditDocument) {
    let Ok(canvas) = document.layout.preview_dimensions() else {
        return;
    };
    let (w, h) = crate::graphics::render::render_size(canvas.0, canvas.1);
    let canvas_short = w.min(h) as f64;
    let mut seen: Vec<&str> = Vec::new();
    for clip in document.sequence.video_tracks().flat_map(|t| &t.clips) {
        let Some(asset) = document.asset(&clip.asset).filter(|a| a.is_graphic()) else {
            continue;
        };
        if seen.contains(&asset.id.as_str()) {
            continue;
        }
        seen.push(&asset.id);
        let spec = crate::graphics::render::Spec::for_clip(
            root,
            document,
            asset,
            clip,
            canvas,
            &[],
            crate::graphics::render::Quality::Draft,
        );
        let short_px = spec.width.min(spec.height).max(1) as f64;
        let tokens: std::collections::BTreeMap<String, String> = spec
            .look
            .lines()
            .filter_map(|line| {
                let (name, value) = line.trim().strip_prefix("--")?.split_once(':')?;
                Some((
                    name.trim().to_string(),
                    value.trim().trim_end_matches(';').to_string(),
                ))
            })
            .collect();
        let html =
            std::fs::read_to_string(spec.dir.join(crate::graphics::ENTRY)).unwrap_or_default();
        let smallest = html
            .match_indices("font-size")
            .filter_map(|(i, _)| {
                let rest = html[i + "font-size".len()..]
                    .trim_start()
                    .strip_prefix(':')?;
                let value = rest.split([';', '}', '"', '\n']).next()?;
                font_size_vmin(value, &tokens, short_px, 0)
            })
            .fold(f64::INFINITY, f64::min);
        // In canvas terms: a composition in part of a short's frame has a smaller short side.
        let share = smallest * short_px / canvas_short / 100.0;
        if !share.is_finite() || share + 1e-9 >= MIN_TEXT_SHARE {
            continue;
        }
        out.push(
            Kind::GraphicTextSmall,
            Severity::Info,
            format!("\"{}\" has text too small for a phone", asset.name),
            format!(
                "Its smallest text is {:.1}% of the screen's short side; below {:.1}% it is \
                 hard to read on a phone. Raise the style's graphics size or that font-size.",
                share * 100.0,
                MIN_TEXT_SHARE * 100.0
            ),
        )
        .at(clip.start_us, clip.end_us());
    }
}

/// More than this between linked sound and picture of one media is heard as lip-sync drift.
const SYNC_SLACK_US: u64 = 20_000;

/// Where a clip's media would start on the timeline, were it played from its beginning.
fn media_origin(clip: &crate::sequence::Clip) -> i128 {
    clip.start_us as i128 - crate::sequence::timeline_len(clip.in_us, clip.speed) as i128
}

/// Linked clips of one media (a recording's screen and microphone, a video and its sound)
/// that no longer line up: something moved one without the other.
fn linked_sync(out: &mut Builder, document: &EditDocument) {
    let mut groups: std::collections::BTreeMap<(&str, &str), Vec<&crate::sequence::Clip>> =
        Default::default();
    for (_, clip) in document.sequence.clips() {
        if let Some(link) = clip.link.as_deref() {
            groups
                .entry((link, clip.asset.as_str()))
                .or_default()
                .push(clip);
        }
    }
    for clips in groups.values().filter(|c| c.len() > 1) {
        let first = clips[0];
        let Some(worst) = clips[1..]
            .iter()
            .filter(|c| c.speed == first.speed)
            .max_by_key(|c| (media_origin(c) - media_origin(first)).unsigned_abs())
        else {
            continue;
        };
        let off = (media_origin(worst) - media_origin(first)).unsigned_abs() as u64;
        if off <= SYNC_SLACK_US {
            continue;
        }
        let name = document
            .asset(&first.asset)
            .map(|a| a.name.clone())
            .unwrap_or_default();
        out.push(
            Kind::OutOfSync,
            Severity::Warning,
            "Sound and picture out of sync".into(),
            format!(
                "Linked clips of \"{name}\" are {} ms apart at {}: one moved without the other. \
                 Move it back, or undo the edit that moved it.",
                off / 1000,
                clock(first.start_us.min(worst.start_us))
            ),
        )
        .at(
            first.start_us.min(worst.start_us),
            first.end_us().max(worst.end_us()),
        );
    }
}

/// Clips that play past the end of their media: a frozen frame or silence.
fn past_media_end(out: &mut Builder, document: &EditDocument) {
    for (_, clip) in document.sequence.clips() {
        let Some(asset) = document.asset(&clip.asset) else {
            continue;
        };
        if asset.is_still() || asset.duration_us == 0 {
            continue;
        }
        let over = clip.out_us().saturating_sub(asset.duration_us);
        if over < BLACK_MIN_US {
            continue;
        }
        let over_edited = crate::sequence::timeline_len(over, clip.speed);
        out.push(
            Kind::PastMediaEnd,
            Severity::Warning,
            "A clip runs past its media".into(),
            format!(
                "\"{}\" ends {} before this clip does, at {}: the rest is a frozen frame or \
                 silence. Trim the clip.",
                asset.name,
                seconds(over),
                clock(clip.end_us().saturating_sub(over_edited))
            ),
        )
        .at(clip.end_us().saturating_sub(over_edited), clip.end_us());
    }
}

/// Footage that plays this long twice is a repeat a viewer notices.
const REPEAT_MIN_US: u64 = 1_000_000;

/// The same part of one recording or video shown twice, at different moments: a viewer sees the
/// scene again. Stills and graphics repeat freely; two copies on screen at once (a background
/// copy under the picture) are a look, not a repeat; nor is a copy played slower
/// (slow motion); nor is an opening teaser, the hook the retention review copies to the start (RET-2).
/// The screen and the camera of one moment are one repeat, not two.
fn repeated_footage(out: &mut Builder, document: &EditDocument) {
    let mut shown: std::collections::BTreeMap<(&str, &str), Vec<&crate::sequence::Clip>> =
        Default::default();
    for track in document.sequence.video_tracks().filter(|t| !t.hidden) {
        for clip in &track.clips {
            if document.asset(&clip.asset).is_some_and(|a| !a.is_still()) {
                shown
                    .entry((clip.asset.as_str(), clip.stream.as_str()))
                    .or_default()
                    .push(clip);
            }
        }
    }
    // Where a repeat already told plays: recording, first showing and second.
    let mut told: Vec<(&str, u64, u64, u64)> = Vec::new();
    for ((asset, _), clips) in shown.iter_mut().filter(|(_, c)| c.len() > 1) {
        clips.sort_by_key(|c| c.start_us);
        for (i, later) in clips.iter().enumerate().skip(1) {
            let Some((earlier, from, to)) = clips[..i]
                .iter()
                .filter(|e| e.end_us() <= later.start_us && later.speed >= e.speed)
                .filter(|e| !is_teaser(e, &clips[..=i]))
                .map(|e| (e, e.in_us.max(later.in_us), e.out_us().min(later.out_us())))
                .filter(|(_, from, to)| to.saturating_sub(*from) >= REPEAT_MIN_US)
                .max_by_key(|(_, from, to)| to - from)
            else {
                continue;
            };
            let name = document
                .asset(&later.asset)
                .map(|a| a.name.clone())
                .unwrap_or_default();
            // Where the repeated part plays the second time.
            let start =
                later.start_us + crate::sequence::timeline_len(from - later.in_us, later.speed);
            let end =
                (start + crate::sequence::timeline_len(to - from, later.speed)).min(later.end_us());
            let first = earlier.start_us
                + crate::sequence::timeline_len(from - earlier.in_us, earlier.speed);
            if told.iter().any(|&(a, f, s, e)| {
                a == *asset
                    && f.abs_diff(first) < REPEAT_MIN_US
                    && s.abs_diff(start) < REPEAT_MIN_US
                    && e.abs_diff(end) < REPEAT_MIN_US
            }) {
                continue;
            }
            told.push((*asset, first, start, end));
            out.push(
                Kind::RepeatedFootage,
                Severity::Warning,
                "The same footage plays twice".into(),
                format!(
                    "{} of \"{name}\" at {} already played at {}. Cut one, or use other \
                     footage there.",
                    seconds(to - from),
                    clock(start),
                    clock(first)
                ),
            )
            .at(start, end);
        }
    }
}

/// Whether `clip` belongs to a teaser: it plays within the opening, and the footage then jumps
/// back to an earlier moment before it is reached again. `until` is what plays up to and with
/// the second showing, in order.
fn is_teaser(clip: &crate::sequence::Clip, until: &[&crate::sequence::Clip]) -> bool {
    clip.end_us() <= crate::ai::retention::HOOK_MAX_US
        && until
            .iter()
            .any(|c| c.start_us >= clip.end_us() && c.in_us < clip.in_us)
}

/// The words the edit keeps, in the order they play.
pub(crate) fn heard_words(root: &Path, document: &EditDocument) -> Vec<crate::script::Heard> {
    heard_in(&speech_transcripts(root, document))
}

/// The words the edit keeps, read against the user's script: spoken directions to the editor
/// (DIR-1) are left out, since they are in no script and are done and cut, never kept. One the
/// user deleted ("part of the video") stays in, as any other words.
pub(crate) fn script_words(root: &Path, document: &EditDocument) -> Vec<crate::script::Heard> {
    script_words_in(root, document, &speech_transcripts(root, document))
}

fn script_words_in(
    root: &Path,
    document: &EditDocument,
    speech: &[(Transcript, TimelineMapper)],
) -> Vec<crate::script::Heard> {
    let mut directions = crate::directions::find(root, document);
    let notes = crate::notes::load(root).unwrap_or_default();
    directions.retain(|d| {
        !notes.iter().any(|n| {
            n.spoken
                .as_ref()
                .is_some_and(|s| s.ignored && d.holds(&n.at.media, n.at.source_us, s.end_us))
        })
    });
    if directions.is_empty() {
        return heard_in(speech);
    }
    let speech: Vec<(Transcript, TimelineMapper)> = speech
        .iter()
        .map(|(transcript, mapper)| {
            let mut transcript = transcript.clone();
            let media = transcript
                .track_id
                .split_once('.')
                .map_or(transcript.track_id.clone(), |(asset, _)| asset.to_string());
            transcript.words.retain(|w| {
                !directions
                    .iter()
                    .any(|d| d.holds(&media, w.source_start_us, w.source_end_us))
            });
            (transcript, mapper.clone())
        })
        .collect();
    heard_in(&speech)
}

fn heard_in(speech: &[(Transcript, TimelineMapper)]) -> Vec<crate::script::Heard> {
    let mut words: Vec<crate::script::Heard> = speech
        .iter()
        .flat_map(|(transcript, mapper)| {
            transcript
                .words
                .iter()
                .filter(|w| w.kind == WordKind::Word)
                .filter_map(|w| {
                    let (start_us, end_us) =
                        mapper.edited_span_of(w.source_start_us, w.source_end_us)?;
                    Some(crate::script::Heard {
                        id: w.id.clone(),
                        text: w.text.trim().to_string(),
                        start_us,
                        end_us,
                    })
                })
        })
        .collect();
    words.sort_by_key(|w| w.start_us);
    words
}

/// Captions, titles and descriptions that spell a name of the channel's names list another way
/// (NAM-1): a transcript made before the name was on the list, or words typed since.
fn names_spelled(out: &mut Builder, root: &Path, document: &EditDocument) {
    let names = crate::names::of_project(&crate::transcript::settings::config_dir(), root);
    let Ok(lines) = crate::names::respell_project(&names, root, document, false) else {
        return;
    };
    if lines.is_empty() {
        return;
    }
    out.push(
        Kind::NameSpelling,
        Severity::Warning,
        "Names spelled another way than the channel's list".into(),
        format!("{}.", lines.join("; ")),
    )
    .fix("Spell them the channel's way", Fix::Respell);
}

/// The edit against the user's script (SCR-1), when the project has one: lines said twice and
/// lines not in it.
fn against_script(
    out: &mut Builder,
    root: &Path,
    document: &EditDocument,
    speech: &[(Transcript, TimelineMapper)],
) {
    let Ok(Some(script)) = crate::script::load(root) else {
        return;
    };
    let heard = script_words_in(root, document, speech);
    if heard.is_empty() {
        return;
    }
    for line in crate::script::compare(&script, &heard).lines {
        for take in &line.again {
            out.push(
                Kind::ScriptLineTwice,
                Severity::Warning,
                "A line of the script is said more than once".into(),
                format!(
                    "\"{}\" plays again later; keep the last complete take.",
                    line.text
                ),
            )
            .at(heard[take.from].start_us, heard[take.to].end_us);
        }
        if line.keep.is_none_or(|t| !t.complete) {
            let finding = out.push(
                Kind::ScriptLineMissing,
                Severity::Info,
                "A line of the script is not in the edit".into(),
                format!(
                    "\"{}\" was cut, never said, or said in other words.",
                    line.text
                ),
            );
            if let Some(take) = line.keep {
                finding.at(heard[take.from].start_us, heard[take.to].end_us);
            }
        }
    }
}

/// Directions to the editor (DIR-1) whose words are still in the edit. No fix: a sentence that
/// only happens to start with the word must never go with the others. A note whose words the
/// transcript no longer has (corrected, or transcribed again) says nothing about the edit.
fn directions_heard(out: &mut Builder, root: &Path, document: &EditDocument) {
    let mut notes = crate::notes::load(root).unwrap_or_default();
    crate::notes::add_spoken(root, document, &mut notes);
    let said = crate::directions::find(root, document);
    notes.retain(|note| {
        note.spoken.as_ref().is_some_and(|spoken| {
            said.iter().any(|d| {
                d.media == note.at.media
                    && note.at.source_us < d.end_us
                    && d.start_us < spoken.end_us
            })
        })
    });
    for view in crate::notes::placed(notes, document) {
        let Some((start, end)) = view.heard else {
            continue;
        };
        out.push(
            Kind::DirectionHeard,
            Severity::Warning,
            "A direction to the editor is still heard".into(),
            format!(
                "\"{}\" was said to the editor. Cut these words, or delete its note when it is \
                 part of the video.",
                view.note.text
            ),
        )
        .at(start, end);
    }
}

/// The report as text, for agents and the CLI: one line per finding with its id.
pub fn report_text(report: &CheckReport) -> String {
    if report.findings.is_empty() {
        return format!(
            "No problems found (revision {}, {} long).",
            report.revision,
            clock(report.duration_us)
        );
    }
    let count = |s: Severity| report.findings.iter().filter(|f| f.severity == s).count();
    let mut lines = vec![format!(
        "Check of revision {}: {} errors, {} warnings, {} notes.",
        report.revision,
        count(Severity::Error),
        count(Severity::Warning),
        count(Severity::Info)
    )];
    lines.extend(report.findings.iter().map(finding_line));
    if report.findings.iter().any(|f| f.fix.is_some()) {
        lines.push(
            "`check` with `fix` (ids, or [\"all\"]) applies the fixes, each one undo step.".into(),
        );
    }
    lines.join("\n")
}

/// What is left after fixes, briefly: the counts, and only the errors and warnings in full.
pub fn left_text(report: &CheckReport) -> String {
    let count = |s: Severity| report.findings.iter().filter(|f| f.severity == s).count();
    let mut lines = vec![format!(
        "Now, at revision {}: {} errors, {} warnings, {} notes (this is the check after the \
         fixes; `check` again only after another edit).",
        report.revision,
        count(Severity::Error),
        count(Severity::Warning),
        count(Severity::Info)
    )];
    lines.extend(
        report
            .findings
            .iter()
            .filter(|f| f.severity != Severity::Info)
            .map(finding_line),
    );
    lines.join("\n")
}

/// `- [warning] 1:02.3-1:02.5 fragment-62300: Blip between two cuts ... Fix: Cut it.`
fn finding_line(f: &Finding) -> String {
    let severity = match f.severity {
        Severity::Error => "error",
        Severity::Warning => "warning",
        Severity::Info => "note",
    };
    let at = match (f.start_us, f.end_us) {
        (Some(a), Some(b)) if b > a => format!(" {}-{}", clock(a), clock(b)),
        (Some(a), _) => format!(" {}", clock(a)),
        _ => String::new(),
    };
    let fix = f
        .fix_label
        .as_ref()
        .map(|label| format!(" Fix: {label}."))
        .unwrap_or_default();
    // Titles are headings in the dialog, so most have no full stop of their own.
    let stop = if f.title.ends_with(['.', '!', '?', ':']) || f.detail.is_empty() {
        ""
    } else {
        "."
    };
    format!(
        "- [{severity}]{at} {}: {}{stop} {}{fix}",
        f.id, f.title, f.detail
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gaps_count_from_the_start_and_to_the_end() {
        let s = 1_000_000;
        assert_eq!(
            longer_gaps(&[2 * s, 3 * s, 12 * s, 30 * s], 20 * s, 4 * s),
            vec![(3 * s, 12 * s), (12 * s, 20 * s)]
        );
        assert!(longer_gaps(&[], 3 * s, 4 * s).is_empty());
        assert_eq!(longer_gaps(&[], 9 * s, 4 * s), vec![(0, 9 * s)]);
    }
    use crate::sequence::edit::SequenceEdit;
    use crate::transcript::{test_word, ProviderKind};
    use crate::zoom::EditedRange;

    pub(super) const S: u64 = 1_000_000;
    const MS: u64 = 1_000;

    pub(super) fn document(seconds: u64) -> EditDocument {
        EditDocument::from_recording(crate::sequence::tests::recording("rec", seconds * S, &[]))
            .unwrap()
    }

    fn cut(document: &mut EditDocument, ranges: &[(u64, u64)]) {
        let edit = SequenceEdit::DeleteRange {
            ranges: ranges
                .iter()
                .map(|&(start_us, end_us)| EditedRange { start_us, end_us })
                .collect(),
            ripple: Some(true),
        };
        document.sequence =
            crate::sequence::edit::apply(&document.sequence, &document.assets, &edit)
                .unwrap()
                .0;
    }

    pub(super) fn save_words(root: &Path, words: &[(&str, u64, u64)]) {
        let mut words: Vec<_> = words.iter().map(|(t, s, e)| test_word(t, *s, *e)).collect();
        for (i, w) in words.iter_mut().enumerate() {
            w.id = format!("w-{i}");
        }
        let transcript = Transcript::new(
            "rec.mic".into(),
            ProviderKind::Parakeet,
            "test".into(),
            None,
            words,
        );
        store::save_transcript(root, &transcript).unwrap();
    }

    #[test]
    fn a_still_stretch_gets_snap_zooms_in_one_fix_and_then_passes() {
        // GTA 6 wants a change every 4 s; 30 s of one shot has none.
        let dir = tempfile::tempdir().unwrap();
        let mut doc = document(30);
        doc.preset = crate::preset::GTA6.into();
        let report = run(dir.path(), &doc, &[]);
        let still: Vec<&Finding> = report
            .findings
            .iter()
            .filter(|f| f.kind == Kind::NothingChanges)
            .collect();
        assert_eq!(still.len(), 1);
        let Some(Fix::AddEffects { effects }) = still[0].fix.clone() else {
            panic!("no zooms offered: {:?}", still[0]);
        };
        // 30 s at a change every 4 s needs 7, and 6 a minute is the preset's most.
        assert_eq!(effects.len(), 6);
        assert!(still[0].detail.contains("zooms can't fill it"));
        doc.effects = effects;
        let gaps = longer_gaps(&picture_changes(&doc), 30 * S, 4 * S);
        assert_eq!(gaps.len(), 1, "{gaps:?}");
        // Asked again, no more zooms fit in that minute.
        let again = run(dir.path(), &doc, &[]);
        assert!(again
            .findings
            .iter()
            .filter(|f| f.kind == Kind::NothingChanges)
            .all(|f| f.fix.is_none()));
    }

    /// A myth's card plays 10 s: the method keeps stickers and clips off it, so the check
    /// asks for no change under it, only in the still stretch after it (dogfood, 2 Jan).
    #[test]
    fn nothing_is_asked_for_under_a_card_the_parts_placed() {
        let dir = tempfile::tempdir().unwrap();
        let asset =
            crate::graphics::create(dir.path(), "myth-card", Some("Card"), &Default::default())
                .unwrap();
        let mut doc = document(20);
        doc.preset = crate::preset::GTA6.into();
        doc.assets.push(asset.clone());
        let edit = SequenceEdit::OnNewTrack {
            track_kind: crate::sequence::TrackKind::Video,
            edit: Box::new(SequenceEdit::PlaceAsset {
                asset_id: asset.id.clone(),
                at_us: 2 * S,
                track_id: None,
                streams: Vec::new(),
                range: Some(crate::sequence::SourceRange {
                    start_us: 0,
                    end_us: 10 * S,
                }),
            }),
        };
        doc.sequence = crate::sequence::edit::apply(&doc.sequence, &doc.assets, &edit)
            .unwrap()
            .0;
        let card = doc
            .sequence
            .clips()
            .find(|(_, c)| c.asset == asset.id)
            .unwrap()
            .1
            .id
            .clone();
        let still = |doc: &EditDocument| -> Vec<(Option<u64>, Option<u64>)> {
            run(dir.path(), doc, &[])
                .findings
                .iter()
                .filter(|f| f.kind == Kind::NothingChanges)
                .map(|f| (f.start_us, f.end_us))
                .collect()
        };
        // Placed by hand, a 10 s graphic with nothing on it is still flagged.
        assert_eq!(
            still(&doc),
            vec![(Some(2 * S), Some(12 * S)), (Some(12 * S), Some(20 * S))]
        );
        let mark = crate::parts::Mark::clip(&doc, &card, |_| String::new()).unwrap();
        let at = crate::parts::Anchor::at(&doc, 2 * S).unwrap();
        doc.parts = vec![crate::parts::VideoPart {
            id: "p1".into(),
            kind: crate::parts::PartKind::Myth,
            number: 1,
            title: "Fly a plane".into(),
            at,
            said: None,
            answers: Vec::new(),
            placed: vec![crate::parts::Placed {
                piece: crate::parts::Piece::Card,
                answer: 0,
                id: card,
                asked: String::new(),
                mark,
                lifted: false,
            }],
        }];
        assert_eq!(still(&doc), vec![(Some(12 * S), Some(20 * S))]);
    }

    #[test]
    fn zooms_moved_onto_words_still_leave_no_stretch_too_long() {
        // 9 s with no change wants two zooms (at 3 s and 6 s); the one word, at 4.5 s, is in
        // reach of both. Moving both onto it made one zoom twice and left 4.5 s still.
        let dir = tempfile::tempdir().unwrap();
        save_words(dir.path(), &[("look", 4500, 4800)]);
        let mut doc = document(9);
        doc.preset = crate::preset::GTA6.into();
        let report = run(dir.path(), &doc, &[]);
        let still: Vec<&Finding> = report
            .findings
            .iter()
            .filter(|f| f.kind == Kind::NothingChanges)
            .collect();
        assert_eq!(still.len(), 1, "{:?}", report.findings);
        let Some(Fix::AddEffects { effects }) = still[0].fix.clone() else {
            panic!("no zooms offered: {:?}", still[0]);
        };
        assert_eq!(effects.len(), 2, "{effects:?}");
        assert_ne!(effects[0].start_us, effects[1].start_us);
        doc.effects = effects;
        let gaps = longer_gaps(&picture_changes(&doc), 9 * S, 4 * S);
        assert!(gaps.is_empty(), "{gaps:?}");
    }

    #[test]
    fn a_zoom_moves_onto_a_word_when_there_is_room() {
        // 10 s wants two zooms (even at 3.3 s and 6.7 s); a word at 3.6 s is close enough to
        // take without leaving more than 4 s still. At 12 s the zooms must be at 4 s and 8 s.
        let dir = tempfile::tempdir().unwrap();
        save_words(dir.path(), &[("look", 3600, 3900)]);
        let mut doc = document(10);
        doc.preset = crate::preset::GTA6.into();
        let report = run(dir.path(), &doc, &[]);
        let still = report
            .findings
            .iter()
            .find(|f| f.kind == Kind::NothingChanges)
            .unwrap();
        let Some(Fix::AddEffects { effects }) = still.fix.clone() else {
            panic!("no zooms offered: {still:?}");
        };
        assert_eq!(effects[0].start_us, 3600 * MS, "{effects:?}");
        doc.effects = effects;
        assert!(longer_gaps(&picture_changes(&doc), 10 * S, 4 * S).is_empty());
    }

    fn kinds(report: &CheckReport) -> Vec<Kind> {
        report.findings.iter().map(|f| f.kind).collect()
    }

    #[test]
    fn a_plain_recording_only_suggests_loudness() {
        let dir = tempfile::tempdir().unwrap();
        let report = run(dir.path(), &document(60), &[]);
        assert_eq!(kinds(&report), vec![Kind::Loudness]);
        let fix = report.findings[0].fix.clone();
        assert_eq!(fix, Some(Fix::Normalize { target_lufs: -14.0 }));
        assert_eq!(report.findings[0].id, "loudness-all");
    }

    #[test]
    fn linked_clips_moved_apart_and_clips_past_their_media_are_found() {
        let dir = tempfile::tempdir().unwrap();
        let mut doc = document(60);
        let audio = doc
            .sequence
            .tracks
            .iter()
            .position(|t| t.kind == crate::sequence::TrackKind::Audio)
            .unwrap();
        assert!(doc.sequence.tracks[audio].clips[0].link.is_some());
        doc.sequence.tracks[audio].clips[0].start_us += 500 * MS;
        let report = run(dir.path(), &doc, &[]);
        assert!(
            kinds(&report).contains(&Kind::OutOfSync),
            "{:?}",
            kinds(&report)
        );
        assert!(!kinds(&report).contains(&Kind::PastMediaEnd));
        // Made a second longer than the recording has.
        doc.sequence.tracks[audio].clips[0].duration_us += S;
        assert!(kinds(&run(dir.path(), &doc, &[])).contains(&Kind::PastMediaEnd));
    }

    #[test]
    fn footage_shown_twice_is_found_and_split_or_stacked_footage_is_not() {
        let dir = tempfile::tempdir().unwrap();
        let mut doc = document(30);
        // A split plays each part once: no repeat.
        let split = SequenceEdit::Split {
            at_us: 10 * S,
            clip_ids: Vec::new(),
        };
        doc.sequence = crate::sequence::edit::apply(&doc.sequence, &doc.assets, &split)
            .unwrap()
            .0;
        assert!(!kinds(&run(dir.path(), &doc, &[])).contains(&Kind::RepeatedFootage));
        // The screen's 2-6 s shown again after the end of the video.
        let video = doc
            .sequence
            .tracks
            .iter()
            .position(|t| t.kind == crate::sequence::TrackKind::Video)
            .unwrap();
        let mut again = doc.sequence.tracks[video].clips[0].clone();
        again.id = "again".into();
        again.link = None;
        again.start_us = 30 * S;
        again.in_us = 2 * S;
        again.duration_us = 4 * S;
        doc.sequence.tracks[video].clips.push(again.clone());
        let report = run(dir.path(), &doc, &[]);
        let repeats: Vec<&Finding> = report
            .findings
            .iter()
            .filter(|f| f.kind == Kind::RepeatedFootage)
            .collect();
        assert_eq!(repeats.len(), 1, "{:?}", report.findings);
        assert_eq!(repeats[0].start_us, Some(30 * S));
        assert_eq!(repeats[0].end_us, Some(34 * S));
        assert!(
            repeats[0].detail.contains("0:02.0"),
            "{}",
            repeats[0].detail
        );
        // Played again slower, it is slow motion on purpose.
        let last = doc.sequence.tracks[video].clips.len() - 1;
        doc.sequence.tracks[video].clips[last].speed = 0.5;
        doc.sequence.tracks[video].clips[last].duration_us = 8 * S;
        assert!(!kinds(&run(dir.path(), &doc, &[])).contains(&Kind::RepeatedFootage));
        doc.sequence.tracks[video].clips[last].speed = 1.0;
        doc.sequence.tracks[video].clips[last].duration_us = 4 * S;
        // Under a second of overlap is fine.
        let clips = &mut doc.sequence.tracks[video].clips;
        let last = clips.len() - 1;
        clips[last].in_us = 29_500 * MS;
        clips[last].duration_us = 500 * MS;
        assert!(!kinds(&run(dir.path(), &doc, &[])).contains(&Kind::RepeatedFootage));
    }

    /// The hook the retention review copies to the start plays again later on purpose; the same
    /// copy in the middle of the video is a repeat, told once for the screen and the camera.
    #[test]
    fn an_opening_teaser_is_no_repeat_and_two_streams_are_one() {
        let dir = tempfile::tempdir().unwrap();
        let with_copy = |at_us: u64, in_us: u64| {
            let mut doc = document(60);
            let video = doc
                .sequence
                .tracks
                .iter()
                .position(|t| t.kind == crate::sequence::TrackKind::Video)
                .unwrap();
            let whole = doc.sequence.tracks[video].clips[0].clone();
            let part = |id: &str, start_us, in_us, duration_us| {
                let mut clip = whole.clone();
                clip.id = id.into();
                clip.link = None;
                clip.start_us = start_us;
                clip.in_us = in_us;
                clip.duration_us = duration_us;
                clip
            };
            let mut clips = vec![part("copy", at_us, in_us, 5 * S)];
            if at_us > 0 {
                clips.insert(0, part("before", 0, 0, at_us));
            }
            clips.push(part("rest", at_us + 5 * S, at_us, 60 * S - at_us));
            let mut camera = doc.sequence.tracks[video].clone();
            camera.id = "camera".into();
            camera.clips = clips
                .iter()
                .map(|c| {
                    let mut c = c.clone();
                    c.id = format!("camera-{}", c.id);
                    c.stream = "camera".into();
                    c
                })
                .collect();
            doc.sequence.tracks[video].clips = clips;
            doc.sequence.tracks.push(camera);
            doc
        };
        let repeats = |doc: &EditDocument| {
            kinds(&run(dir.path(), doc, &[]))
                .iter()
                .filter(|k| **k == Kind::RepeatedFootage)
                .count()
        };
        assert_eq!(repeats(&with_copy(0, 40 * S)), 0);
        assert_eq!(repeats(&with_copy(20 * S, 40 * S)), 1);
        // The opening simply played twice in a row is a repeat, not a teaser.
        assert_eq!(repeats(&with_copy(0, 0)), 1);
    }

    #[test]
    fn a_blip_between_cuts_is_found_and_a_short_word_is_not() {
        let dir = tempfile::tempdir().unwrap();
        // Words at 1-2 s and "so" at 5.0-5.2 s; everything else around them is cut.
        save_words(dir.path(), &[("hello", 1000, 2000), ("so", 5000, 5200)]);
        let mut doc = document(20);
        doc.audio.normalize = true;
        // Keep 0-2 s, a 0.2 s blip at 3.0-3.2 s, "so" at 4.95-5.25 s, then 8 s on.
        cut(&mut doc, &[(5250 * MS, 8 * S)]);
        cut(&mut doc, &[(3200 * MS, 4950 * MS)]);
        cut(&mut doc, &[(2 * S, 3 * S)]);
        let report = run(dir.path(), &doc, &[]);
        let blips: Vec<&Finding> = report
            .findings
            .iter()
            .filter(|f| f.kind == Kind::Fragment)
            .collect();
        assert_eq!(blips.len(), 1, "{:?}", report.findings);
        assert_eq!(blips[0].start_us, Some(2 * S));
        assert_eq!(
            blips[0].fix,
            Some(Fix::Cut {
                start_us: 2 * S,
                end_us: 2200 * MS
            })
        );
    }

    /// Cuts `cuts` with the blips they leave, as a pass does.
    fn cut_as_a_pass(root: &Path, doc: &mut EditDocument, cuts: &[(u64, u64)], max_us: u64) {
        let mut all = cuts.to_vec();
        all.extend(blips_after(root, doc, cuts, max_us, false));
        cut(doc, &all);
    }

    fn fragments(root: &Path, doc: &EditDocument) -> usize {
        run(root, doc, &[])
            .findings
            .iter()
            .filter(|f| f.kind == Kind::Fragment)
            .count()
    }

    #[test]
    fn a_pass_cuts_the_blip_its_two_cuts_leave() {
        let dir = tempfile::tempdir().unwrap();
        save_words(dir.path(), &[("hello", 1000, 2000), ("there", 5000, 5500)]);
        let mut doc = document(20);
        // Two cuts 0.15 s apart: 2.0-3.0 s and 3.15-4.9 s.
        let cuts = [(2 * S, 3 * S), (3150 * MS, 4900 * MS)];
        assert_eq!(
            blips_after(dir.path(), &doc, &cuts, 300 * MS, false),
            vec![(3 * S, 3150 * MS)]
        );
        cut_as_a_pass(dir.path(), &mut doc, &cuts, 300 * MS);
        assert_eq!(fragments(dir.path(), &doc), 0);
        // 2 s, the blip and 1.75 s are gone.
        assert_eq!(doc.duration_us(), 20 * S - 2900 * MS);
        // A blip an earlier edit left goes with the next pass, wherever it cuts.
        let mut doc = document(20);
        cut(&mut doc, &cuts);
        assert_eq!(fragments(dir.path(), &doc), 1);
        let later = [(10 * S, 11 * S)];
        assert_eq!(
            blips_after(dir.path(), &doc, &later, 300 * MS, false),
            vec![(2 * S, 2150 * MS)]
        );
    }

    #[test]
    fn a_short_piece_with_a_word_in_it_stays() {
        let dir = tempfile::tempdir().unwrap();
        // "so" at 3.0-3.1 s sits in the 0.15 s left between the cuts.
        save_words(
            dir.path(),
            &[
                ("hello", 1000, 2000),
                ("so", 3000, 3100),
                ("there", 5000, 5500),
            ],
        );
        let mut doc = document(20);
        let cuts = [(2 * S, 3 * S), (3150 * MS, 4900 * MS)];
        assert!(blips_after(dir.path(), &doc, &cuts, 300 * MS, false).is_empty());
        cut_as_a_pass(dir.path(), &mut doc, &cuts, 300 * MS);
        assert_eq!(doc.duration_us(), 20 * S - 2750 * MS);
    }

    #[test]
    fn a_tagged_sound_keeps_its_piece_only_when_asked() {
        let dir = tempfile::tempdir().unwrap();
        let mut words: Vec<_> = [("hello", 1000, 2000), ("[typing]", 3000, 3100)]
            .iter()
            .map(|(t, s, e)| test_word(t, *s, *e))
            .collect();
        words[1].kind = WordKind::AudioEvent;
        for (i, w) in words.iter_mut().enumerate() {
            w.id = format!("w-{i}");
        }
        let transcript = Transcript::new(
            "rec.mic".into(),
            ProviderKind::Parakeet,
            "test".into(),
            None,
            words,
        );
        store::save_transcript(dir.path(), &transcript).unwrap();
        let doc = document(20);
        let cuts = [(2 * S, 3 * S), (3150 * MS, 4900 * MS)];
        assert_eq!(
            blips_after(dir.path(), &doc, &cuts, 300 * MS, false).len(),
            1
        );
        assert!(blips_after(dir.path(), &doc, &cuts, 300 * MS, true).is_empty());
    }

    #[test]
    fn a_blip_length_of_zero_changes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        save_words(dir.path(), &[("hello", 1000, 2000), ("there", 5000, 5500)]);
        let mut doc = document(20);
        let cuts = [(2 * S, 3 * S), (3150 * MS, 4900 * MS)];
        assert!(blips_after(dir.path(), &doc, &cuts, 0, false).is_empty());
        cut_as_a_pass(dir.path(), &mut doc, &cuts, 0);
        assert_eq!(doc.duration_us(), 20 * S - 2750 * MS);
        // The check still flags what is left.
        assert_eq!(fragments(dir.path(), &doc), 1);
    }

    #[test]
    fn a_word_cut_beyond_edge_refinement_is_flagged() {
        let dir = tempfile::tempdir().unwrap();
        save_words(dir.path(), &[("long", 1000, 2000), ("fine", 3000, 3500)]);
        let mut doc = document(10);
        doc.audio.normalize = true;
        // 0.5 s off the end of "long"; 0.1 s off "fine" is within refinement.
        cut(&mut doc, &[(3400 * MS, 4 * S)]);
        cut(&mut doc, &[(1500 * MS, 2500 * MS)]);
        let report = run(dir.path(), &doc, &[]);
        let clipped: Vec<&Finding> = report
            .findings
            .iter()
            .filter(|f| f.kind == Kind::ClippedWord)
            .collect();
        assert_eq!(clipped.len(), 1, "{:?}", report.findings);
        assert!(clipped[0].title.contains("long"));
    }

    #[test]
    fn a_cut_with_the_same_words_on_both_sides_is_flagged() {
        let dir = tempfile::tempdir().unwrap();
        // "every single, single pastry"; the pause between the two "single"s is cut.
        save_words(
            dir.path(),
            &[
                ("every", 1000, 1300),
                ("single,", 1300, 1700),
                ("Single", 3000, 3400),
                ("pastry", 3400, 3900),
                ("then", 6000, 6300),
                ("more", 7000, 7300),
            ],
        );
        let mut doc = document(10);
        doc.audio.normalize = true;
        cut(&mut doc, &[(6400 * MS, 6900 * MS)]);
        cut(&mut doc, &[(1800 * MS, 2900 * MS)]);
        let report = run(dir.path(), &doc, &[]);
        let twice: Vec<&Finding> = report
            .findings
            .iter()
            .filter(|f| f.kind == Kind::SaidTwice)
            .collect();
        assert_eq!(twice.len(), 1, "{:?}", report.findings);
        assert!(twice[0].title.contains("\"single\""), "{}", twice[0].title);
        assert_eq!(twice[0].start_us, Some(1300 * MS));
    }

    #[test]
    fn words_said_again_after_a_finished_sentence_are_meant() {
        // The words before the cut and after it, and whether that is a false start.
        for (before, after, wrong) in [
            (["Πήρε", "φωτιά."], ["Πήρε", "φωτιά,"], false),
            (["So,", "no?"], ["No,", "only"], false),
            (["Λοιπόν", "όχι;"], ["Όχι,", "μόνο"], false),
            (["it", "was"], ["it", "was"], true),
            (["I", "was..."], ["I", "was"], true),
            // Said in pairs, however it is written.
            (["και", "πω,"], ["πω", "φίλε"], false),
            (["πάμε", "Σιγά"], ["σιγά,", "εδώ"], false),
            (["and", "no"], ["no,", "wait"], false),
            (["every", "single"], ["single", "one"], true),
            // Said twice with a comma between, the way people talk (CHK-6, 26 Dec).
            (["είναι", "πάρα,"], ["πάρα", "πολύ"], false),
            (["σόρι,", "σόρι,"], ["σόρι", "ρε"], false),
            (["μη", "φύγεις,"], ["μη", "φύγεις"], false),
            (["it's", "really,"], ["really", "good"], false),
            // A comma and then a capital: started again.
            (["every", "single,"], ["Single", "pastry"], true),
            (["και", "τότε,"], ["Και", "τότε"], true),
        ] {
            let dir = tempfile::tempdir().unwrap();
            save_words(
                dir.path(),
                &[
                    (before[0], 1000, 1300),
                    (before[1], 1300, 1700),
                    (after[0], 3000, 3400),
                    (after[1], 3400, 3900),
                ],
            );
            let mut doc = document(10);
            doc.audio.normalize = true;
            cut(&mut doc, &[(1800 * MS, 2900 * MS)]);
            let report = run(dir.path(), &doc, &[]);
            let found = report.findings.iter().any(|f| f.kind == Kind::SaidTwice);
            assert_eq!(found, wrong, "{before:?} | {after:?}");
        }
    }

    #[test]
    fn the_longest_phrase_said_twice_is_named() {
        let words = [
            (0, 100, "you"),
            (100, 200, "can"),
            (300, 400, "You"),
            (400, 500, "can"),
            (500, 600, "see"),
        ];
        let pieces = [
            Piece {
                edited_start: 0,
                edited_end: 250,
                source_start: 0,
                source_end: 250,
                cut_before: false,
                cut_after: true,
            },
            Piece {
                edited_start: 250,
                edited_end: 550,
                source_start: 280,
                source_end: 580,
                cut_before: true,
                cut_after: false,
            },
        ];
        let mut out = Builder {
            findings: Vec::new(),
        };
        said_twice(&mut out, &pieces, &words);
        assert_eq!(out.findings.len(), 1);
        assert!(out.findings[0].title.contains("\"you can\""));
    }

    #[test]
    fn black_gaps_get_a_fix_only_when_nothing_plays() {
        let dir = tempfile::tempdir().unwrap();
        let mut doc = document(20);
        doc.audio.normalize = true;
        // Lift 5-6 s out of every track without closing it.
        let edit = SequenceEdit::DeleteRange {
            ranges: vec![EditedRange {
                start_us: 5 * S,
                end_us: 6 * S,
            }],
            ripple: Some(false),
        };
        doc.sequence = crate::sequence::edit::apply(&doc.sequence, &doc.assets, &edit)
            .unwrap()
            .0;
        let report = run(dir.path(), &doc, &[]);
        let black = report
            .findings
            .iter()
            .find(|f| f.kind == Kind::BlackFrames)
            .expect("a gap");
        assert_eq!((black.start_us, black.end_us), (Some(5 * S), Some(6 * S)));
        assert_eq!(
            black.fix,
            Some(Fix::Cut {
                start_us: 5 * S,
                end_us: 6 * S
            })
        );
    }

    /// 24 Dec: a 6 ms hole between two pieces of a clip flashed black and `check` was silent.
    #[test]
    fn a_hole_shorter_than_a_frame_is_told_and_a_clip_can_close_it() {
        let dir = tempfile::tempdir().unwrap();
        let mut doc = document(20);
        doc.audio.normalize = false;
        let edit = SequenceEdit::DeleteRange {
            ranges: vec![EditedRange {
                start_us: 5 * S,
                end_us: 5 * S + 6_000,
            }],
            ripple: Some(false),
        };
        doc.sequence = crate::sequence::edit::apply(&doc.sequence, &doc.assets, &edit)
            .unwrap()
            .0;
        let report = run(dir.path(), &doc, &[]);
        let fixes = |report: &CheckReport| -> Vec<Fix> {
            report
                .findings
                .iter()
                .filter_map(|f| f.fix.clone())
                .collect()
        };
        let hole = Fix::Cut {
            start_us: 5 * S,
            end_us: 5 * S + 6_000,
        };
        assert!(fixes(&report).contains(&hole));
        assert_eq!(fixes(&with_clip_fixes(report.clone(), true)), [hole]);
        assert!(fixes(&with_clip_fixes(report, false)).is_empty());
    }

    #[test]
    fn chapters_that_were_cut_or_are_short_are_flagged() {
        let dir = tempfile::tempdir().unwrap();
        let mut doc = document(120);
        doc.audio.normalize = true;
        let chapter = |id: &str, at: u64, title: &str| crate::chapters::Chapter {
            id: id.into(),
            source_us: at,
            title: title.into(),
            media: None,
            edited_us: None,
        };
        doc.chapters = vec![
            chapter("a", 0, "Intro"),
            chapter("b", 30 * S, "Gone"),
            chapter("c", 60 * S, "Short"),
            chapter("d", 65 * S, "Rest"),
        ];
        cut(&mut doc, &[(25 * S, 35 * S)]);
        let report = run(dir.path(), &doc, &[]);
        let cut_one = report
            .findings
            .iter()
            .find(|f| f.kind == Kind::ChapterCut)
            .unwrap();
        assert_eq!(cut_one.fix, Some(Fix::RemoveChapter { id: "b".into() }));
        assert_eq!(cut_one.id, "chapter_cut-b");
        let short: Vec<&Finding> = report
            .findings
            .iter()
            .filter(|f| f.kind == Kind::ChapterTooShort)
            .collect();
        assert_eq!(short.len(), 1);
        assert!(short[0].title.contains("Short"));
    }

    #[test]
    fn captions_over_the_bubble_get_moved_above_it() {
        let dir = tempfile::tempdir().unwrap();
        save_words(
            dir.path(),
            &[
                ("a", 1000, 1300),
                ("caption", 1300, 1700),
                ("long", 1700, 2000),
                ("enough", 2000, 2400),
                ("to", 2400, 2500),
                ("reach", 2500, 2900),
            ],
        );
        let mut doc = document(10);
        doc.audio.normalize = true;
        doc.captions.enabled = true;
        doc.captions.font_size_pct = 12.0;
        let report = run(dir.path(), &doc, &[]);
        let covered = report
            .findings
            .iter()
            .find(|f| f.kind == Kind::CaptionsCoverWebcam)
            .expect("captions over the bottom-left bubble");
        let Some(Fix::CaptionOffset { offset_pct }) = covered.fix.clone() else {
            panic!("no fix: {covered:?}");
        };
        // Applied, the check is clean.
        doc.captions.offset_pct = offset_pct;
        let report = run(dir.path(), &doc, &[]);
        assert!(
            !kinds(&report).contains(&Kind::CaptionsCoverWebcam),
            "{:?}",
            report.findings
        );
    }

    #[test]
    fn key_lines_only_with_no_line_marked_is_flagged() {
        let dir = tempfile::tempdir().unwrap();
        save_words(dir.path(), &[("a", 1000, 1300), ("line", 1300, 1700)]);
        let mut doc = document(10);
        doc.captions.enabled = true;
        let flagged = |doc: &EditDocument| {
            kinds(&run(dir.path(), doc, &[])).contains(&Kind::CaptionsWithoutTranscript)
        };
        assert!(!flagged(&doc));
        doc.captions.key_lines_only = true;
        assert!(flagged(&doc));
    }

    #[test]
    fn caption_text_that_does_not_stand_out_is_flagged() {
        let plain = crate::captions::CaptionSettings::default();
        // White with the dark outline: fine on any picture.
        assert!(caption_text_contrast(&plain).0 > 6.0);
        // White with nothing behind it disappears on a light picture.
        let bare = crate::captions::CaptionSettings {
            outline: false,
            ..plain.clone()
        };
        let (ratio, picture) = caption_text_contrast(&bare);
        assert!((ratio - 1.0).abs() < 1e-9 && picture == "light");
        // A strong dark box carries it again; a faint one does not.
        let boxed = |opacity| crate::captions::CaptionSettings {
            background: true,
            background_opacity: opacity,
            ..bare.clone()
        };
        assert!(caption_text_contrast(&boxed(0.55)).0 >= CAPTION_MIN_CONTRAST);
        assert!(caption_text_contrast(&boxed(0.1)).0 < CAPTION_MIN_CONTRAST);
        // Dark text with the dark outline vanishes on a dark picture.
        let dark = crate::captions::CaptionSettings {
            text_color: "#1D1D1F".into(),
            ..plain.clone()
        };
        let (ratio, picture) = caption_text_contrast(&dark);
        assert!(ratio < CAPTION_MIN_CONTRAST && picture == "dark", "{ratio}");
    }

    #[test]
    fn every_built_in_style_has_readable_captions() {
        for style in crate::style::builtin() {
            let id = &style.name;
            for portrait in [false, true] {
                let mut captions = crate::captions::CaptionSettings::default();
                crate::style::dress_captions(&mut captions, &style, portrait);
                let (ratio, picture) = caption_text_contrast(&captions);
                assert!(
                    ratio >= CAPTION_MIN_CONTRAST,
                    "{id} (portrait {portrait}): {ratio:.2} on {picture}"
                );
            }
        }
    }

    #[test]
    fn captions_gone_before_they_can_be_read_get_a_hint() {
        let dir = tempfile::tempdir().unwrap();
        save_words(
            dir.path(),
            &[
                ("one", 1000, 1040),
                ("two", 1040, 1080),
                ("three", 1080, 1120),
                ("four", 1120, 1160),
                ("five.", 1160, 1200),
                ("Then", 4000, 4400),
                ("slowly", 4400, 5000),
            ],
        );
        let mut doc = document(10);
        doc.captions.enabled = true;
        let report = run(dir.path(), &doc, &[]);
        let hint = report
            .findings
            .iter()
            .find(|f| f.kind == Kind::CaptionsTooFast)
            .expect("five words in 200 ms, held 400 ms more");
        assert!(
            hint.detail.starts_with("1 of 2 captions"),
            "{}",
            hint.detail
        );
        assert_eq!(hint.start_us, Some(1_000_000));
        doc.captions.enabled = false;
        assert!(!kinds(&run(dir.path(), &doc, &[])).contains(&Kind::CaptionsTooFast));
    }

    /// Review of #323: a text is read once only when its whole words repeat in another.
    #[test]
    fn a_text_inside_another_word_is_still_read() {
        let texts = |list: &[&str]| list.iter().map(|t| t.to_string()).collect::<Vec<_>>();
        assert_eq!(
            shown_once(texts(&["Art", "Where to start", "Heart of it"])),
            texts(&["Art", "Where to start", "Heart of it"])
        );
        assert_eq!(
            shown_once(texts(&["an hour of human time.", "Human time", "Time"])),
            texts(&["an hour of human time."])
        );
        // List lines are words apart at their `|`.
        assert_eq!(
            shown_once(texts(&["Needs a person|No data", "No data"])),
            texts(&["Needs a person|No data"])
        );
        assert_eq!(shown_once(texts(&["", "  ", "Yes"])), texts(&["Yes"]));
    }

    /// Dogfood, 2 Jan (the saved faceless short): a quote's marked words were counted a second
    /// time, and a verdict's evidence lines ran together at their `|`.
    #[test]
    fn marked_words_count_once_and_list_lines_apart() {
        let dir = tempfile::tempdir().unwrap();
        let make = |template: &str, pairs: &[(&str, &str)]| {
            let variables: serde_json::Map<String, serde_json::Value> = pairs
                .iter()
                .map(|(k, v)| (k.to_string(), serde_json::Value::from(*v)))
                .collect();
            let asset = crate::graphics::create(dir.path(), template, None, &variables).unwrap();
            graphic_words(&crate::graphics::folder(dir.path(), &asset.id))
        };
        let quote = [
            ("label", "Apple's paper"),
            (
                "quote",
                "an hour of data costs at least an hour of human time.",
            ),
            ("highlight", "at least an hour of human time"),
            ("note", "Teleoperation"),
            ("source", "Source: Apple's paper"),
        ];
        let (words, text) = make("quote", &quote);
        assert_eq!(text.matches("at least an hour").count(), 1, "{text}");
        assert_eq!(text.matches("Apple's paper").count(), 1, "{text}");
        // 12 in the quote, 1 note, 3 in the source, and whatever the card itself writes.
        let (fixed, _) = make(
            "quote",
            &[
                ("label", ""),
                ("quote", ""),
                ("highlight", ""),
                ("note", ""),
                ("source", ""),
            ],
        );
        assert_eq!(words, 16 + fixed, "{text}");
        let (words, text) = make(
            "verdict",
            &[
                ("claim", "Learns without people"),
                (
                    "evidence",
                    "Every new task needs a person|No comparison with others",
                ),
                ("label", "Still open"),
                ("source", "Source: the paper"),
                ("verdict", "Unproven"),
            ],
        );
        assert!(text.contains("a person / No comparison"), "{text}");
        assert!(!text.contains('|'), "{text}");
        let (fixed, _) = make(
            "verdict",
            &[
                ("claim", ""),
                ("evidence", ""),
                ("label", ""),
                ("source", ""),
                ("verdict", ""),
            ],
        );
        assert_eq!(words, 3 + 10 + 2 + 3 + 1 + fixed, "{text}");
    }

    #[test]
    fn a_graphic_with_more_words_than_its_time_gets_a_hint() {
        let dir = tempfile::tempdir().unwrap();
        let mut variables = serde_json::Map::new();
        variables.insert(
            "statement".into(),
            "Reset the chat whenever it drifts, but keep the plan file it wrote, because the plan is what carries the work forward".into(),
        );
        let asset =
            crate::graphics::create(dir.path(), "key-point", Some("Rule"), &variables).unwrap();
        let (words, _) = graphic_words(&crate::graphics::folder(dir.path(), &asset.id));
        assert!(words >= 22, "{words}");
        let place = |length_us: u64| {
            let mut doc = document(60);
            doc.assets.push(asset.clone());
            let edit = SequenceEdit::OnNewTrack {
                track_kind: crate::sequence::TrackKind::Video,
                edit: Box::new(SequenceEdit::PlaceAsset {
                    asset_id: asset.id.clone(),
                    at_us: 5 * S,
                    track_id: None,
                    streams: Vec::new(),
                    range: Some(crate::sequence::SourceRange {
                        start_us: 0,
                        end_us: length_us,
                    }),
                }),
            };
            doc.sequence = crate::sequence::edit::apply(&doc.sequence, &doc.assets, &edit)
                .unwrap()
                .0;
            run(dir.path(), &doc, &[])
        };
        let short = place(2 * S);
        let hint = short
            .findings
            .iter()
            .find(|f| f.kind == Kind::GraphicReadingTime)
            .expect("two seconds for twenty-odd words");
        assert_eq!(hint.severity, Severity::Info);
        assert!(hint.detail.contains("2.00 s"), "{}", hint.detail);
        assert!(!kinds(&place(10 * S)).contains(&Kind::GraphicReadingTime));
    }

    /// CHK-5: "Like" is what the Like overlay should say, not an example left behind.
    #[test]
    fn a_like_overlay_left_as_it_is_is_no_example_text() {
        let dir = tempfile::tempdir().unwrap();
        let made = |template: &str| {
            let asset =
                crate::graphics::create(dir.path(), template, None, &Default::default()).unwrap();
            template_example_left(&crate::graphics::folder(dir.path(), &asset.id))
        };
        for template in ["like", "comment", "share"] {
            assert_eq!(made(template), None, "{template}");
        }
        assert!(made("key-point").is_some());
    }

    #[test]
    fn a_template_graphic_left_with_its_example_text_is_flagged() {
        let dir = tempfile::tempdir().unwrap();
        let check = |variables: serde_json::Map<String, serde_json::Value>| {
            let asset = crate::graphics::create(dir.path(), "key-point", None, &variables).unwrap();
            let mut doc = document(60);
            doc.assets.push(asset.clone());
            let edit = SequenceEdit::OnNewTrack {
                track_kind: crate::sequence::TrackKind::Video,
                edit: Box::new(SequenceEdit::PlaceAsset {
                    asset_id: asset.id.clone(),
                    at_us: 5 * S,
                    track_id: None,
                    streams: Vec::new(),
                    range: None,
                }),
            };
            doc.sequence = crate::sequence::edit::apply(&doc.sequence, &doc.assets, &edit)
                .unwrap()
                .0;
            run(dir.path(), &doc, &[])
                .findings
                .into_iter()
                .find(|f| f.kind == Kind::GraphicSampleText)
        };
        let left = check(Default::default()).expect("no variables given");
        assert_eq!(left.severity, Severity::Warning);
        assert!(left.title.contains("Key point"), "{}", left.title);
        assert!(
            left.detail.contains("Save before you switch"),
            "{}",
            left.detail
        );
        assert_eq!(left.start_us, Some(5 * S));
        // One text of its own is enough: the rest may be the template's on purpose.
        let mut variables = serde_json::Map::new();
        variables.insert("statement".into(), "Three clicks clean a tutorial".into());
        assert!(check(variables).is_none());
        // A shot the graphics shot maker made has none of it (GEN-3).
        use crate::faceless::shots::ShotMaker;
        let shot = crate::faceless::shots::Graphics
            .make(
                &crate::faceless::shots::ShotSpec {
                    shot: crate::faceless::script::Shot {
                        what: "Ana finds the letter".into(),
                        template: Some("key-point".into()),
                        ..Default::default()
                    },
                    ..Default::default()
                },
                5 * S,
            )
            .unwrap();
        assert!(check(shot.variables).is_none());
    }

    /// Text under 2.8% of the screen's short side is flagged as too small for a phone; the
    /// sizes are read from the composition and the look's tokens (GAP-030).
    #[test]
    fn graphic_text_too_small_for_a_phone_is_flagged() {
        let tokens: std::collections::BTreeMap<String, String> = [
            ("type-label".to_string(), "3vmin".to_string()),
            ("type-text".to_string(), "var(--type-label)".to_string()),
        ]
        .into();
        let size = |v: &str| font_size_vmin(v, &tokens, 1080.0, 0);
        assert_eq!(size("var(--type-text)"), Some(3.0));
        assert!((size("calc(var(--type-label) * 0.8)").unwrap() - 2.4).abs() < 1e-9);
        assert!((size("calc(0.5 * var(--type-label))").unwrap() - 1.5).abs() < 1e-9);
        assert_eq!(size("54px"), Some(5.0));
        assert_eq!(size("1.2em"), None);

        let dir = tempfile::tempdir().unwrap();
        let asset = crate::graphics::create(dir.path(), "blank", Some("Tiny"), &Default::default())
            .unwrap();
        let entry = crate::graphics::folder(dir.path(), &asset.id).join(crate::graphics::ENTRY);
        let html = std::fs::read_to_string(&entry).unwrap();
        let check = |css: &str| {
            std::fs::write(
                &entry,
                html.replacen("</style>", &format!("{css}</style>"), 1),
            )
            .unwrap();
            let mut doc = document(60);
            doc.assets.push(asset.clone());
            let edit = SequenceEdit::OnNewTrack {
                track_kind: crate::sequence::TrackKind::Video,
                edit: Box::new(SequenceEdit::PlaceAsset {
                    asset_id: asset.id.clone(),
                    at_us: 5 * S,
                    track_id: None,
                    streams: Vec::new(),
                    range: Some(crate::sequence::SourceRange {
                        start_us: 0,
                        end_us: 3 * S,
                    }),
                }),
            };
            doc.sequence = crate::sequence::edit::apply(&doc.sequence, &doc.assets, &edit)
                .unwrap()
                .0;
            run(dir.path(), &doc, &[])
                .findings
                .into_iter()
                .find(|f| f.kind == Kind::GraphicTextSmall)
        };
        let small = check(".note { font-size: 20px; }").expect("20 px of 1080 is 1.9%");
        assert!(small.detail.contains("1.9%"), "{}", small.detail);
        assert!(
            check(".note { font-size: 40px; }").is_none(),
            "3.7% is fine"
        );
    }

    /// Every built-in graphic, in the default style, is readable on a phone in either shape.
    #[test]
    fn built_in_graphics_are_readable_on_a_phone() {
        for portrait in [false, true] {
            for entry in std::fs::read_dir("graphics/templates").unwrap() {
                let name = entry.unwrap().file_name().into_string().unwrap();
                let dir = tempfile::tempdir().unwrap();
                let asset =
                    crate::graphics::create(dir.path(), &name, None, &Default::default()).unwrap();
                let mut doc = EditDocument::default();
                if portrait {
                    doc.layout.aspect_ratio = "9:16".into();
                }
                doc.assets.push(asset.clone());
                let mut track = crate::sequence::Track::new(
                    "tg".to_string(),
                    crate::sequence::TrackKind::Video,
                );
                track.clips.push(crate::sequence::Clip {
                    mix: Default::default(),
                    grade: None,
                    id: "g".into(),
                    asset: asset.id.clone(),
                    stream: "picture".into(),
                    start_us: 0,
                    in_us: 0,
                    duration_us: 3 * S,
                    link: None,
                    follows: None,
                    fit: crate::sequence::Fit::Contain,
                    speed: 1.0,
                });
                doc.sequence.tracks.push(track);
                let mut found = Builder {
                    findings: Vec::new(),
                };
                graphic_text_size(&mut found, dir.path(), &doc);
                assert!(
                    found.findings.is_empty(),
                    "{name} (portrait {portrait}): {}",
                    found.findings[0].detail
                );
            }
        }
    }

    #[test]
    fn a_composition_asks_for_the_first_family_of_each_list() {
        let html = r#"<style>body{font-family:-apple-system,"Segoe UI",sans-serif}
            .title { font-family: 'Fancy Display', Inter, serif; }
            .note{font-family:var(--type-font-body),sans-serif}
            .tag{font-family: "Fancy Display"}</style>
            <div style="font-family: Mono Pro; color: red">x</div>"#;
        assert_eq!(wanted_families(html), ["Fancy Display", "Mono Pro"]);
        assert_eq!(
            wanted_families(
                r#"<p style="font-family: Quoted Sans">a</p><style>h1{font-family: "Other One", serif}</style>"#
            ),
            ["Quoted Sans", "Other One"]
        );
        assert!(wanted_families("<p>no fonts</p>").is_empty());
    }

    #[test]
    fn a_direction_still_heard_is_flagged_until_its_words_are_cut() {
        let dir = tempfile::tempdir().unwrap();
        let mut doc = document(60);
        save_words(
            dir.path(),
            &[
                ("Hello.", 5_000, 6_000),
                ("Editor,", 10_000, 10_400),
                ("zoom", 10_500, 10_900),
                ("in.", 11_000, 11_400),
                ("Next.", 12_000, 13_000),
            ],
        );
        let heard = |doc: &EditDocument| {
            run(dir.path(), doc, &[])
                .findings
                .into_iter()
                .find(|f| f.kind == Kind::DirectionHeard)
        };
        let found = heard(&doc).expect("said and not cut");
        assert_eq!(
            (found.start_us, found.end_us),
            (Some(10 * S), Some(11 * S + 400 * MS))
        );
        assert!(found.fix.is_none() && found.detail.contains("zoom in."));
        // The transcript is corrected: the note kept from before is not a direction any more.
        let mut kept = Vec::new();
        assert!(crate::notes::add_spoken(dir.path(), &doc, &mut kept));
        crate::notes::save(dir.path(), &kept).unwrap();
        assert!(heard(&doc).is_some());
        let said = |word: &'static str| {
            [
                ("Hello.", 5_000, 6_000),
                (word, 10_000, 10_400),
                ("zoom", 10_500, 10_900),
                ("in.", 11_000, 11_400),
                ("Next.", 12_000, 13_000),
            ]
        };
        save_words(dir.path(), &said("We"));
        assert!(heard(&doc).is_none());
        save_words(dir.path(), &said("Editor,"));
        assert!(heard(&doc).is_some());
        crate::notes::save(dir.path(), &[]).unwrap();
        cut(&mut doc, &[(10 * S, 11 * S + 400 * MS)]);
        assert!(heard(&doc).is_none());
        // Its note stays at the place the words were, still open.
        let mut notes = Vec::new();
        assert!(crate::notes::add_spoken(dir.path(), &doc, &mut notes));
        assert!(!crate::notes::add_spoken(dir.path(), &doc, &mut notes));
        let views = crate::notes::placed(notes.clone(), &doc);
        assert_eq!((views[0].edited_us, views[0].heard), (Some(10 * S), None));
        // Deleted by the user: gone, and not found again.
        notes[0].spoken.as_mut().unwrap().ignored = true;
        assert!(!crate::notes::add_spoken(dir.path(), &doc, &mut notes));
        assert!(crate::notes::placed(notes, &doc).is_empty());
    }

    #[test]
    fn the_script_flags_lines_said_twice_and_missing_and_nothing_without_one() {
        let dir = tempfile::tempdir().unwrap();
        let doc = document(60);
        let said = "Open the settings page now. Open the settings page now.";
        let words: Vec<(&str, u64, u64)> = said
            .split_whitespace()
            .enumerate()
            .map(|(i, w)| (w, 1_000 + i as u64 * 500, 1_400 + i as u64 * 500))
            .collect();
        save_words(dir.path(), &words);
        let of = |kind: Kind| {
            run(dir.path(), &doc, &[])
                .findings
                .into_iter()
                .filter(|f| f.kind == kind)
                .collect::<Vec<_>>()
        };
        assert!(of(Kind::ScriptLineTwice).is_empty() && of(Kind::ScriptLineMissing).is_empty());
        crate::script::save(
            dir.path(),
            "Open the settings page now. Paste the key here.",
        )
        .unwrap();
        let twice = of(Kind::ScriptLineTwice);
        assert_eq!(twice.len(), 1);
        assert_eq!(
            (twice[0].start_us, twice[0].end_us),
            (Some(S), Some(3_400 * MS))
        );
        let missing = of(Kind::ScriptLineMissing);
        assert_eq!(missing.len(), 1);
        assert!(missing[0].detail.contains("Paste the key here."));
    }

    /// 2 Jan dogfood: a spoken direction of seven words was named "Outside the script", where
    /// the agent is told such words stay.
    #[test]
    fn a_spoken_direction_is_not_read_against_the_script() {
        let dir = tempfile::tempdir().unwrap();
        let doc = document(60);
        let said = "Open the settings page now. Editor, zoom in on the button here. \
                    Paste the key here.";
        let words: Vec<(&str, u64, u64)> = said
            .split_whitespace()
            .enumerate()
            .map(|(i, w)| (w, 1_000 + i as u64 * 500, 1_400 + i as u64 * 500))
            .collect();
        save_words(dir.path(), &words);
        let script = "Open the settings page now. Paste the key here.";
        let off = || {
            let heard = script_words(dir.path(), &doc);
            let report = crate::script::compare(script, &heard);
            assert!(report
                .lines
                .iter()
                .all(|l| l.keep.is_some_and(|t| t.complete)));
            report
                .off_script
                .iter()
                .map(|t| heard[t.from].text.clone())
                .collect::<Vec<_>>()
        };
        assert!(off().is_empty());
        // Deleted by the user, it is part of the video: words like any others.
        let mut notes = Vec::new();
        assert!(crate::notes::add_spoken(dir.path(), &doc, &mut notes));
        notes[0].spoken.as_mut().unwrap().ignored = true;
        crate::notes::save(dir.path(), &notes).unwrap();
        assert_eq!(off(), ["Editor,"]);
    }

    #[test]
    fn names_spelled_another_way_are_found_and_the_fix_respells_them() {
        let dir = tempfile::tempdir().unwrap();
        let doc = document(60);
        save_words(
            dir.path(),
            &[
                ("then", 0, 400),
                ("lucía", 500, 900),
                ("drove.", 1_000, 1_400),
            ],
        );
        crate::publish::save_package(
            dir.path(),
            "video",
            crate::publish::Package {
                title: "Where lucia went".into(),
                description: "lucia drives.".into(),
                ..Default::default()
            },
        )
        .unwrap();
        let names = vec!["Lucia".to_string()];
        assert!(crate::names::respell_project(&[], dir.path(), &doc, true)
            .unwrap()
            .is_empty());
        let found = crate::names::respell_project(&names, dir.path(), &doc, false).unwrap();
        assert_eq!(found.len(), 2, "{found:?}");
        assert!(
            found[0].starts_with("captions: \"lucía\" -> \"Lucia\""),
            "{found:?}"
        );
        // Looking changes nothing; the fix writes it.
        let words = |root: &Path| {
            store::load_transcript(root, "rec.mic")
                .unwrap()
                .unwrap()
                .words[1]
                .text
                .clone()
        };
        assert_eq!(words(dir.path()), "lucía");
        crate::names::respell_project(&names, dir.path(), &doc, true).unwrap();
        assert_eq!(words(dir.path()), "Lucia");
        let package = crate::publish::package(dir.path(), "video");
        assert_eq!(
            (package.title.as_str(), package.description.as_str()),
            ("Where Lucia went", "Lucia drives.")
        );
        assert!(
            crate::names::respell_project(&names, dir.path(), &doc, false)
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn missing_media_is_an_error_and_sorts_first() {
        let dir = tempfile::tempdir().unwrap();
        let report = run(dir.path(), &document(10), &["rec"]);
        assert_eq!(report.findings[0].kind, Kind::MissingMedia);
        assert_eq!(report.findings[0].severity, Severity::Error);
        assert!(report_text(&report).contains("[error]"));
    }

    #[test]
    fn a_finding_line_reads_as_two_sentences() {
        let finding = |title: &str| Finding {
            id: "chapter_too_short-0".into(),
            kind: Kind::MissingMedia,
            severity: Severity::Warning,
            title: title.into(),
            detail: "It lasts 5.71 s.".into(),
            start_us: Some(0),
            end_us: Some(5_710_000),
            fix_label: None,
            fix: None,
        };
        assert_eq!(
            finding_line(&finding("Chapter \"Intro\" is short")),
            "- [warning] 0:00.0-0:05.7 chapter_too_short-0: Chapter \"Intro\" is short. It lasts 5.71 s."
        );
        assert!(finding_line(&finding("Is it short?")).contains("short? It"));
    }

    /// Reads a copy of a real project (`AEROEDITS_PROBE_PROJECT`, its `project.json` and
    /// `transcripts`): its words as their own script (SCR-2), words said twice (CHK-4) and its
    /// effects tracks repacked (SND-15).
    #[test]
    #[ignore]
    fn probe_a_real_edit() {
        let root = std::path::PathBuf::from(std::env::var_os("AEROEDITS_PROBE_PROJECT").unwrap());
        let bytes = std::fs::read(root.join("project.json")).unwrap();
        let doc: EditDocument = serde_json::from_slice(&bytes).unwrap();
        let heard = heard_in(&speech_transcripts(&root, &doc));
        let own: Vec<&str> = heard.iter().map(|w| w.text.as_str()).collect();
        let report = crate::script::compare(&own.join(" "), &heard);
        let missing = report.lines.iter().filter(|l| l.keep.is_none()).count();
        let again: usize = report.lines.iter().map(|l| l.again.len()).sum();
        eprintln!(
            "{} words, {} lines, {missing} missing, {again} offered as repeats, {} off script",
            heard.len(),
            report.lines.len(),
            report.off_script.len()
        );
        for line in report
            .lines
            .iter()
            .filter(|l| l.keep.is_none() || !l.again.is_empty())
        {
            eprintln!("  {} ({} again)", line.text, line.again.len());
        }
        let verdict = "Ο μύθος δεν ισχύει.";
        let one = crate::script::compare(verdict, &heard);
        eprintln!("\"{verdict}\" alone: {} repeats", one.lines[0].again.len());
        for f in run(&root, &doc, &[]).findings {
            if f.kind == Kind::SaidTwice {
                eprintln!("{:?} {} | {}", f.start_us, f.title, f.detail);
            }
        }
        let count = |s: &crate::sequence::Sequence| -> Vec<usize> {
            s.tracks
                .iter()
                .filter(|t| crate::sound_library::is_app_track(t))
                .map(|t| t.clips.len())
                .collect()
        };
        let clips = |s: &crate::sequence::Sequence| {
            let mut all: Vec<_> = s.clips().map(|(_, c)| c.clone()).collect();
            all.sort_by(|a, b| a.id.cmp(&b.id));
            all
        };
        let mut packed = doc.sequence.clone();
        crate::sound_library::repack(&mut packed, &doc.audio.tracks);
        eprintln!(
            "effects tracks {:?} -> {:?}",
            count(&doc.sequence),
            count(&packed)
        );
        assert_eq!(clips(&packed), clips(&doc.sequence));
    }
}
