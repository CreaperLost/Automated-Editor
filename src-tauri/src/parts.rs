//! The video's parts (AUTO-4): the myths of a GTA 6 video, the missions of a walkthrough, the
//! steps of a tutorial. The agent (or the user, on the Chapters panel) says where each starts,
//! its title and, for a myth, where the answer comes and whether it holds; the preset says what
//! a kind of part gets ([`crate::preset::Preset::parts`]) and this works out when each piece
//! plays. `commands::parts` puts them on the timeline as one undo step.
//!
//! The list is kept with the edit, each part with the pieces placed for it as they were then
//! ([`Mark`]). So a corrected list replaces the pieces nobody touched, leaves the ones that were
//! changed or taken out, and never reaches anything it did not place.
use crate::project::revision::EditDocument;
use crate::sequence::ClipMix;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

pub const MAX_PARTS: usize = 60;
const MAX_ANSWERS: usize = 12;

/// The swoosh covers the frame this long after it starts: the cut hides there.
pub const OPENER_COVERS_US: u64 = 600_000;
/// A cut this far before a part's first word, or just after its start, is the cut into it.
const CUT_BEFORE_US: u64 = 1_500_000;
const CUT_AFTER_US: u64 = 150_000;
/// The opener is almost gone this long before its end: what comes under it starts then.
const OPENER_LEAVES_US: u64 = 250_000;
/// The build-up to an answer.
const BUILD_UP_US: u64 = 2_000_000;
const LEAST_BUILD_UP_US: u64 = 500_000;
/// A card needs this long to unfold and be read.
const LEAST_CARD_US: u64 = 1_500_000;
/// A stamp cut short by the next part still shows this long.
const LEAST_VERDICT_US: u64 = 1_200_000;
/// The background's colour behind the person, and a short's verdict colour.
const FLASH_US: u64 = 1_500_000;
const COLOUR_US: u64 = 1_200_000;
/// "Busted", where a colour says it.
const RED: &str = "#E5262E";
/// Two times this close are the same moment.
pub const SAME_US: u64 = 40_000;

#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "camelCase")]
pub enum PartKind {
    #[default]
    Myth,
    Mission,
    Step,
}

impl PartKind {
    pub const ALL: [Self; 3] = [Self::Myth, Self::Mission, Self::Step];

    pub fn name(self) -> &'static str {
        match self {
            Self::Myth => "myth",
            Self::Mission => "mission",
            Self::Step => "step",
        }
    }

    pub fn plural(self) -> &'static str {
        match self {
            Self::Myth => "myths",
            Self::Mission => "missions",
            Self::Step => "steps",
        }
    }

    /// What it is called on screen with its number. George has not settled what missions and
    /// steps get, so they have no words yet.
    fn on_screen(self, greek: bool) -> Option<&'static str> {
        match (self, greek) {
            (Self::Myth, true) => Some("Μύθος"),
            (Self::Myth, false) => Some("Myth"),
            _ => None,
        }
    }
}

/// What a preset gives one kind of part. A graphic is named by the preset's scene type (its
/// `kinds`), so the style may bring its own for it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase", default)]
pub struct PartGets {
    pub kind: PartKind,
    /// The scene type that opens it, over the cut into it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub opener: Option<String>,
    /// The scene type that says it as it is spoken.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub card: Option<String>,
    /// A colour that builds, with a riser, up to each answer.
    pub build_up: bool,
    /// The scene type on the word that answers it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub verdict: Option<String>,
    /// The scene type of an answer in passing, or over the full-screen camera.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quick_verdict: Option<String>,
    pub chapter: bool,
}

/// Checks a preset's parts against its scene types.
pub fn validate_gets(
    parts: &[PartGets],
    kinds: &[crate::preset::scenes::GraphicKind],
) -> Result<(), String> {
    for (n, gets) in parts.iter().enumerate() {
        if parts[..n].iter().any(|p| p.kind == gets.kind) {
            return Err(format!("`parts` names {} twice", gets.kind.plural()));
        }
        for scene in [&gets.opener, &gets.card, &gets.verdict, &gets.quick_verdict]
            .into_iter()
            .flatten()
        {
            if crate::preset::scenes::find(kinds, scene).is_none() {
                return Err(format!(
                    "`parts`: a {} takes \"{scene}\", which is not one of the preset's kinds",
                    gets.kind.name()
                ));
            }
        }
    }
    Ok(())
}

/// A moment of a recording, so it stays on it through cuts.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Anchor {
    pub media: String,
    pub source_us: u64,
    /// Where it plays; absent when cut. For the UI: cleared before the edit is stored.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edited_us: Option<u64>,
}

impl Anchor {
    /// What plays at `at_us`: the top recording or video, else a sound. Never a graphic: its
    /// clock says nothing about the video.
    pub fn at(document: &EditDocument, at_us: u64) -> Option<Self> {
        let media = |c: &&crate::sequence::Clip| {
            document
                .asset(&c.asset)
                .is_some_and(|a| !a.is_graphic() && a.kind != crate::sequence::AssetKind::Image)
        };
        let clips = |t: &crate::sequence::Track| t.clip_at(at_us).filter(media).cloned();
        let clip = document
            .sequence
            .video_tracks()
            .rev()
            .find_map(clips)
            .or_else(|| document.sequence.audio_tracks().find_map(clips))?;
        Some(Self {
            media: clip.asset.clone(),
            source_us: clip.local_us(at_us)?,
            edited_us: None,
        })
    }

    pub fn edited(&self, document: &EditDocument) -> Option<u64> {
        document
            .asset_clock(&self.media)
            .source_to_edited_us(self.source_us)
    }

    fn near(&self, other: &Self) -> bool {
        self.media == other.media && self.source_us.abs_diff(other.source_us) <= SAME_US
    }
}

/// Where a part is answered, and how.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Answer {
    pub at: Anchor,
    pub is_true: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub quick: bool,
}

/// One part of the video, as the list says it, with what was placed for it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VideoPart {
    pub id: String,
    pub kind: PartKind,
    pub number: u32,
    pub title: String,
    pub at: Anchor,
    /// Where the title is said, when that is after the start.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub said: Option<Anchor>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub answers: Vec<Answer>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub placed: Vec<Placed>,
}

/// What a part is made of on the timeline.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Piece {
    Opener,
    Card,
    BuildUp,
    Riser,
    Verdict,
    /// The colour behind the person at a quick verdict.
    Flash,
    /// The sound of a verdict that is a colour, not a graphic.
    VerdictSound,
    Chapter,
}

impl Piece {
    pub fn name(self) -> &'static str {
        match self {
            Self::Opener => "opener",
            Self::Card => "card",
            Self::BuildUp => "build-up",
            Self::Riser => "riser",
            Self::Verdict => "verdict",
            Self::Flash => "background colour",
            Self::VerdictSound => "verdict sound",
            Self::Chapter => "chapter",
        }
    }
}

/// A piece placed for a part.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Placed {
    pub piece: Piece,
    /// Which of the part's answers it belongs to.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub answer: usize,
    /// Its clip, effect or chapter.
    pub id: String,
    /// What the list asked of it: another title or verdict is another piece.
    pub asked: String,
    pub mark: Mark,
    /// Taken out by the app so a cut could go through it, to be placed again after the cut
    /// ([`lift_for_cuts`]): not taken out by hand.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub lifted: bool,
}

fn is_zero(n: &usize) -> bool {
    *n == 0
}

/// A placed piece as it was left, to see whether anyone changed it since. Times are those of
/// the recording under it, which a cut elsewhere does not move.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "is")]
pub enum Mark {
    Clip {
        asset: String,
        under: Option<Anchor>,
        length_us: u64,
        /// A hash of a graphic's words, look and source.
        look: String,
        mix: ClipMix,
        /// The sounds that follow it: media, how long after its start, level.
        sounds: Vec<(String, i64, ClipMix)>,
    },
    Effect {
        effect: crate::effects::ScreenEffect,
    },
    Chapter {
        chapter: crate::chapters::Chapter,
    },
}

/// What became of a placed piece.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Now {
    AsPlaced,
    Changed,
    Gone,
}

impl Mark {
    /// Timeline clip `id` as it is; `look` hashes a graphic's own state.
    pub fn clip(document: &EditDocument, id: &str, look: impl Fn(&str) -> String) -> Option<Self> {
        let (_, clip) = document.sequence.clip(id)?;
        let mut sounds: Vec<(String, i64, ClipMix)> = document
            .sequence
            .clips()
            .filter(|(_, c)| c.follows.as_deref() == Some(id))
            .map(|(_, c)| {
                (
                    c.asset.clone(),
                    c.start_us as i64 - clip.start_us as i64,
                    c.mix,
                )
            })
            .collect();
        sounds.sort_by(|a, b| (&a.0, a.1).cmp(&(&b.0, b.1)));
        Some(Self::Clip {
            asset: clip.asset.clone(),
            under: Anchor::at(document, clip.start_us),
            length_us: clip.duration_us,
            look: look(&clip.asset),
            mix: clip.mix,
            sounds,
        })
    }

    pub fn effect(document: &EditDocument, id: &str) -> Option<Self> {
        let effect = document.effects.iter().find(|e| e.id == id)?.clone();
        Some(Self::Effect { effect })
    }

    pub fn chapter(document: &EditDocument, id: &str) -> Option<Self> {
        let mut chapter = document.chapters.iter().find(|c| c.id == id)?.clone();
        chapter.edited_us = None;
        Some(Self::Chapter { chapter })
    }
}

/// Whether the timeline time `at` is still the moment `under`: a cut may have taken that moment
/// itself, and then the next kept one is under it.
fn still_under(document: &EditDocument, under: &Option<Anchor>, at: u64) -> bool {
    let now = Anchor::at(document, at);
    match (under, &now) {
        (None, None) => true,
        (Some(was), Some(now)) => {
            was.near(now)
                || (was.media == now.media && was.edited(document).is_none() && {
                    let clock = document.asset_clock(&was.media);
                    clock
                        .intervals()
                        .iter()
                        .filter(|i| i.is_recording() && i.start_us >= was.source_us)
                        .map(|i| i.start_us)
                        .min()
                        .is_some_and(|next| next.abs_diff(now.source_us) <= SAME_US)
                })
        }
        _ => false,
    }
}

impl Placed {
    /// Whether it is still what was placed.
    pub fn now(&self, document: &EditDocument, look: impl Fn(&str) -> String) -> Now {
        let same = |now: Option<Mark>| match now {
            None => Now::Gone,
            Some(now) if now == self.mark => Now::AsPlaced,
            Some(_) => Now::Changed,
        };
        match &self.mark {
            Mark::Effect { .. } => same(Mark::effect(document, &self.id)),
            Mark::Chapter { .. } => same(Mark::chapter(document, &self.id)),
            Mark::Clip {
                asset,
                under,
                length_us,
                look: was,
                mix,
                sounds,
            } => {
                let Some((_, clip)) = document.sequence.clip(&self.id) else {
                    return Now::Gone;
                };
                let Some(Mark::Clip {
                    asset: asset_now,
                    length_us: length_now,
                    look: look_now,
                    mix: mix_now,
                    sounds: sounds_now,
                    ..
                }) = Mark::clip(document, &self.id, look)
                else {
                    return Now::Gone;
                };
                let heard = sounds.len() == sounds_now.len()
                    && sounds
                        .iter()
                        .zip(&sounds_now)
                        .all(|(a, b)| a.0 == b.0 && a.2 == b.2 && a.1.abs_diff(b.1) <= SAME_US);
                if (asset, was, mix) == (&asset_now, &look_now, &mix_now)
                    && length_us.abs_diff(length_now) <= SAME_US
                    && heard
                    && still_under(document, under, clip.start_us)
                {
                    Now::AsPlaced
                } else {
                    Now::Changed
                }
            }
        }
    }
}

/// A hash of what a graphic shows: its values, look and source. Empty for what is no graphic.
pub fn look_of(root: &std::path::Path, asset: &str) -> String {
    use sha2::{Digest, Sha256};
    let dir = crate::graphics::folder(root, asset);
    let Ok(source) = crate::graphics::read_source(&dir) else {
        return String::new();
    };
    let mut hash = Sha256::new();
    hash.update(serde_json::to_vec(&source).unwrap_or_default());
    hash.update(crate::graphics::read_file(&dir, crate::graphics::ENTRY).unwrap_or_default());
    hash.finalize()[..8]
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// Takes out every clip the app placed for a part, as it placed it, that plays in one of the
/// timeline ranges `cuts`, with the sounds that follow it, so the cut goes through where it
/// would stop at a graphic. Each is marked `lifted`, and placing the parts again after the cut
/// puts it back where its words are then. One changed by hand stays in the way. Returns how
/// many were taken out.
pub fn lift_for_cuts(
    document: &mut EditDocument,
    root: &std::path::Path,
    cuts: &[(u64, u64)],
) -> usize {
    if document.parts.is_empty() || cuts.is_empty() {
        return 0;
    }
    let mut lift: Vec<(usize, usize)> = Vec::new();
    for (p, part) in document.parts.iter().enumerate() {
        for (n, placed) in part.placed.iter().enumerate() {
            if !matches!(placed.mark, Mark::Clip { .. }) {
                continue;
            }
            let Some((_, clip)) = document.sequence.clip(&placed.id) else {
                continue;
            };
            let (start, end) = (clip.start_us, clip.end_us());
            if !cuts.iter().any(|&(a, b)| a < end && b > start) {
                continue;
            }
            if placed.now(document, |a| look_of(root, a)) == Now::AsPlaced {
                lift.push((p, n));
            }
        }
    }
    if lift.is_empty() {
        return 0;
    }
    let ids: Vec<String> = lift
        .iter()
        .map(|&(p, n)| document.parts[p].placed[n].id.clone())
        .collect();
    for track in &mut document.sequence.tracks {
        track.clips.retain(|c| {
            !ids.contains(&c.id) && !c.follows.as_ref().is_some_and(|f| ids.contains(f))
        });
    }
    for &(p, n) in &lift {
        document.parts[p].placed[n].lifted = true;
    }
    lift.len()
}

/// A part with its times on the edited timeline, as given.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PartInput {
    pub kind: PartKind,
    /// Default: one after the part of its kind before it, from 1.
    pub number: Option<u32>,
    pub title: String,
    pub at_us: u64,
    /// Where the title is said; default the start.
    pub said_us: Option<u64>,
    pub answers: Vec<AnswerInput>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AnswerInput {
    pub at_us: u64,
    pub is_true: bool,
    pub quick: bool,
}

/// `parts` in the order they play, numbered, or what is wrong with them.
pub fn in_order(mut parts: Vec<PartInput>, duration_us: u64) -> Result<Vec<PartInput>, String> {
    if parts.len() > MAX_PARTS {
        return Err(format!("A video has {MAX_PARTS} parts at most"));
    }
    parts.sort_by_key(|p| p.at_us);
    let mut last = [0u32; PartKind::ALL.len()];
    for n in 0..parts.len() {
        let next_at = parts.get(n + 1).map(|p| p.at_us);
        let part = &mut parts[n];
        part.title = part.title.split_whitespace().collect::<Vec<_>>().join(" ");
        if part.title.is_empty() {
            return Err(format!(
                "The {} at {} has no title",
                part.kind.name(),
                clock(part.at_us)
            ));
        }
        let at = |e: &str| format!("\"{}\": {e}", part.title);
        if part.title.chars().count() > crate::chapters::MAX_TITLE_CHARS {
            return Err(at(&format!(
                "its title is over {} characters",
                crate::chapters::MAX_TITLE_CHARS
            )));
        }
        if part.at_us >= duration_us {
            return Err(at("it starts after the video ends"));
        }
        if next_at.is_some_and(|next| next < part.at_us + SAME_US) {
            return Err(at("another part starts at the same moment"));
        }
        if part.said_us.is_some_and(|said| said < part.at_us) {
            return Err(at("it is said before it starts"));
        }
        if part.answers.len() > MAX_ANSWERS {
            return Err(at(&format!("it has over {MAX_ANSWERS} answers")));
        }
        if part.kind != PartKind::Myth && !part.answers.is_empty() {
            return Err(at("only a myth has an answer"));
        }
        if part
            .answers
            .iter()
            .any(|a| a.at_us <= part.at_us || a.at_us >= duration_us)
        {
            return Err(at(
                "an answer comes after its start and before the video ends",
            ));
        }
        part.answers.sort_by_key(|a| a.at_us);
        let kind = part.kind as usize;
        let number = part.number.unwrap_or(last[kind] + 1);
        last[kind] = number;
        part.number = Some(number);
    }
    Ok(parts)
}

fn clock(us: u64) -> String {
    crate::mcp::tools::clock(us)
}

/// What a piece is and when it plays.
#[derive(Clone, Debug, PartialEq)]
pub struct Want {
    pub piece: Piece,
    pub answer: usize,
    pub at_us: u64,
    /// Default the graphic's or the sound's own.
    pub length_us: Option<u64>,
    pub what: What,
}

#[derive(Clone, Debug, PartialEq)]
pub enum What {
    /// The preset's scene type and values for its variables (those it does not declare are left
    /// out: a style's own graphic may not have them all).
    Graphic {
        scene: String,
        values: Map<String, Value>,
        /// Filled with the words said while it plays.
        spoken: bool,
    },
    Effect {
        kind: crate::effects::EffectKind,
        color: Option<String>,
    },
    /// A sound of the library that lands on `at_us`.
    Sound(String),
    /// One of the sounds for a job (`busted`, `confirmed`).
    SoundFor(&'static str),
    Chapter(String),
}

impl Want {
    /// What the list asks of it, without when: compared on the next call.
    pub fn asked(&self) -> String {
        match &self.what {
            What::Graphic { scene, values, .. } => {
                format!("{scene} {}", Value::Object(values.clone()))
            }
            What::Effect { kind, color } => {
                format!("{} {}", kind.label(), color.as_deref().unwrap_or_default())
            }
            What::Sound(id) => id.clone(),
            What::SoundFor(job) => job.to_string(),
            What::Chapter(title) => title.clone(),
        }
    }
}

/// The video as planning needs it.
pub struct Scene<'a> {
    pub duration_us: u64,
    /// Where one shot ends and the next starts.
    pub cuts: &'a [u64],
    /// Where the camera alone fills the frame.
    pub full_camera: &'a [(u64, u64)],
    /// Where the camera stands large beside the screen: start, end, and whether it is on the left.
    pub beside_camera: &'a [(u64, u64, bool)],
    pub portrait: bool,
    pub greek: bool,
    /// Graphics bring sounds in this preset.
    pub sounds: bool,
    /// The style's colour for "right".
    pub good: &'a str,
    /// How long the opener's graphic plays, and the stamp's.
    pub opener_us: u64,
    pub verdict_us: u64,
    pub card_us: u64,
}

fn values(pairs: &[(&str, &str)]) -> Map<String, Value> {
    pairs
        .iter()
        .map(|(k, v)| (k.to_string(), Value::String(v.to_string())))
        .collect()
}

/// "Μύθος #3", or empty for a kind with no words of its own yet.
pub fn label(part: &PartInput, greek: bool) -> String {
    match (part.kind.on_screen(greek), part.number) {
        (Some(word), Some(number)) => format!("{word} #{number}"),
        _ => String::new(),
    }
}

/// The cut into a part whose first word is at `at`: the nearest one just before it, else the
/// word itself.
pub fn cut_into(cuts: &[u64], at: u64) -> u64 {
    cuts.iter()
        .copied()
        .filter(|&c| c + CUT_BEFORE_US >= at && c <= at + CUT_AFTER_US)
        .min_by_key(|c| c.abs_diff(at))
        .unwrap_or(at)
}

/// What each of `parts` (from [`in_order`]) gets and when, and what has no room, in words.
pub fn plan(
    parts: &[PartInput],
    gets: &[PartGets],
    scene: &Scene,
) -> Vec<(Vec<Want>, Vec<String>)> {
    let opens = |p: &PartInput| {
        let has = gets.iter().any(|g| g.kind == p.kind && g.opener.is_some());
        let cut = cut_into(scene.cuts, p.at_us);
        if has {
            cut.saturating_sub(OPENER_COVERS_US)
        } else {
            p.at_us
        }
    };
    parts
        .iter()
        .enumerate()
        .map(|(n, part)| {
            let Some(gets) = gets.iter().find(|g| g.kind == part.kind) else {
                return Default::default();
            };
            let next = parts.get(n + 1).map_or(scene.duration_us, opens);
            one(part, gets, next, opens(part), scene)
        })
        .collect()
}

/// One part, whose next one opens at `next` and which itself opens at `opens`.
fn one(
    part: &PartInput,
    gets: &PartGets,
    next: u64,
    opens: u64,
    scene: &Scene,
) -> (Vec<Want>, Vec<String>) {
    use crate::effects::EffectKind;
    let label = label(part, scene.greek);
    let named = |other: &str| match label.is_empty() {
        true => other.to_string(),
        false => label.clone(),
    };
    let (mut out, mut notes) = (Vec::new(), Vec::new());
    let mut want = |piece, answer, at_us, length_us, what| {
        out.push(Want {
            piece,
            answer,
            at_us,
            length_us,
            what,
        })
    };
    let said = part.said_us.unwrap_or(part.at_us);
    let mut card_from = said;
    if let Some(opener) = &gets.opener {
        want(
            Piece::Opener,
            0,
            opens,
            None,
            What::Graphic {
                scene: opener.clone(),
                values: values(&[("title", &named(&part.title))]),
                spoken: false,
            },
        );
        // Under the opener nobody would see it unfold; its words said meanwhile are typed at once.
        card_from = said.max((opens + scene.opener_us).saturating_sub(OPENER_LEAVES_US));
    }
    let first_answer = part.answers.first().map(|a| a.at_us);
    if let Some(card) = &gets.card {
        // A 9:16 frame keeps the claim up as a strip until it is settled.
        let until = match (scene.portrait, first_answer) {
            (true, Some(answer)) => answer,
            _ => (card_from + scene.card_us).min(first_answer.unwrap_or(u64::MAX)),
        }
        .min(if part.answers.is_empty() || !scene.portrait {
            next
        } else {
            u64::MAX
        });
        if until >= card_from + LEAST_CARD_US {
            let mut on = values(&[("label", &label), ("title", &part.title)]);
            if scene.portrait {
                on.insert("look".into(), "strip".into());
            }
            want(
                Piece::Card,
                0,
                card_from,
                Some(until - card_from),
                What::Graphic {
                    scene: card.clone(),
                    values: on,
                    spoken: true,
                },
            );
        } else {
            notes.push(format!(
                "no card: only {:.1} s between its opening and {}",
                until.saturating_sub(card_from) as f64 / 1e6,
                if first_answer == Some(until) {
                    "the answer"
                } else if until == scene.duration_us {
                    "the end of the video"
                } else {
                    "the next part"
                }
            ));
        }
    }
    let mut free_from = part.at_us;
    for (n, answer) in part.answers.iter().enumerate() {
        let at = answer.at_us;
        let job = if answer.is_true {
            "confirmed"
        } else {
            "busted"
        };
        if gets.build_up {
            let from = at.saturating_sub(BUILD_UP_US).max(free_from);
            if at >= from + LEAST_BUILD_UP_US {
                want(
                    Piece::BuildUp,
                    n,
                    from,
                    Some(at - from),
                    What::Effect {
                        kind: EffectKind::Tint,
                        color: answer.is_true.then(|| scene.good.to_string()),
                    },
                );
                if scene.sounds {
                    want(Piece::Riser, n, at, None, What::Sound("riser-short".into()));
                }
            } else {
                notes.push(format!("no build-up at {}: too soon after it", clock(at)));
            }
        }
        let colour = (!answer.is_true).then(|| RED.to_string());
        let over_camera = scene.full_camera.iter().any(|&(a, b)| a <= at && at < b);
        // The stamp stands in the middle: any large camera while it plays is a face under it.
        let length = scene.verdict_us;
        let meets = |a: u64, b: u64| a < at + length && at < b;
        let beside = scene.beside_camera.iter().find(|&&(a, b, _)| meets(a, b));
        let by_camera = beside.is_some() || scene.full_camera.iter().any(|&(a, b)| meets(a, b));
        let quick = gets
            .quick_verdict
            .as_ref()
            .filter(|_| answer.quick || by_camera || gets.verdict.is_none());
        let room = part
            .answers
            .get(n + 1)
            .map_or(next, |a| a.at_us)
            .saturating_sub(at);
        if scene.portrait && gets.verdict.is_some() {
            // A tall frame has no room for a stamp: the picture itself takes the colour.
            want(
                Piece::Verdict,
                n,
                at,
                Some(COLOUR_US),
                What::Effect {
                    kind: EffectKind::Verdict,
                    color: colour,
                },
            );
            if scene.sounds {
                want(Piece::VerdictSound, n, at, None, What::SoundFor(job));
            }
        } else if let Some(quick) = quick {
            want(
                Piece::Verdict,
                n,
                at,
                None,
                What::Graphic {
                    scene: quick.clone(),
                    values: match beside {
                        // On the game's side.
                        Some((_, _, false)) => values(&[("result", job), ("at", "left")]),
                        _ => values(&[("result", job)]),
                    },
                    spoken: false,
                },
            );
            if over_camera {
                want(
                    Piece::Flash,
                    n,
                    at,
                    Some(FLASH_US),
                    What::Effect {
                        kind: EffectKind::BackdropFlash,
                        color: colour,
                    },
                );
            }
        } else if let Some(verdict) = &gets.verdict {
            let word = match (answer.is_true, scene.greek) {
                (true, true) => "ΙΣΧΥΕΙ",
                (false, true) => "ΚΑΤΑΡΡΙΦΘΗΚΕ",
                (true, false) => "Confirmed",
                (false, false) => "Busted",
            };
            want(
                Piece::Verdict,
                n,
                at,
                // Off before the next part opens, where that leaves time to read it.
                (LEAST_VERDICT_US..length).contains(&room).then_some(room),
                What::Graphic {
                    scene: verdict.clone(),
                    values: values(&[("verdict", word), ("result", job), ("label", &label)]),
                    spoken: false,
                },
            );
        }
        free_from = at + LEAST_VERDICT_US;
    }
    if gets.chapter {
        let title = match label.is_empty() {
            true => part.title.clone(),
            false => format!("{label}: {}", part.title),
        };
        want(
            Piece::Chapter,
            0,
            part.at_us,
            None,
            What::Chapter(
                title
                    .chars()
                    .take(crate::chapters::MAX_TITLE_CHARS)
                    .collect(),
            ),
        );
    }
    (out, notes)
}

/// For each of `new`, which of `old` it is: the same kind at the same moment, else with the same
/// title, else with the same number; each old part once.
pub fn matched(new: &[VideoPart], old: &[VideoPart]) -> Vec<Option<usize>> {
    let mut out = vec![None; new.len()];
    let mut taken = vec![false; old.len()];
    let same: [fn(&VideoPart, &VideoPart) -> bool; 3] = [
        |a, b| a.at.near(&b.at),
        |a, b| a.title.to_lowercase() == b.title.to_lowercase(),
        |a, b| a.number == b.number,
    ];
    for same in same {
        for (n, part) in new.iter().enumerate() {
            if out[n].is_some() {
                continue;
            }
            let found = (0..old.len())
                .find(|&o| !taken[o] && old[o].kind == part.kind && same(part, &old[o]));
            if let Some(o) = found {
                taken[o] = true;
                out[n] = Some(o);
            }
        }
    }
    out
}

/// For each of `new`'s answers, which of `old`'s it is: at the same moment, else in the same
/// place in the list.
pub fn matched_answers(new: &[Answer], old: &[Answer]) -> Vec<Option<usize>> {
    let mut out: Vec<Option<usize>> = new
        .iter()
        .map(|a| old.iter().position(|b| a.at.near(&b.at)))
        .collect();
    for n in 0..new.len() {
        if out[n].is_none() && n < old.len() && !out.contains(&Some(n)) {
            out[n] = Some(n);
        }
    }
    out
}

/// The parts for the UI, with where each moment plays now.
pub fn attach_edited(parts: &mut [VideoPart], document: &EditDocument) {
    for part in parts {
        let anchors = std::iter::once(&mut part.at)
            .chain(part.said.as_mut())
            .chain(part.answers.iter_mut().map(|a| &mut a.at));
        for anchor in anchors {
            anchor.edited_us = anchor.edited(document);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const S: u64 = 1_000_000;

    fn gets() -> Vec<PartGets> {
        crate::preset::builtin()
            .into_iter()
            .find(|p| p.name == crate::preset::GTA6)
            .unwrap()
            .parts
    }

    fn scene<'a>(cuts: &'a [u64], full_camera: &'a [(u64, u64)]) -> Scene<'a> {
        Scene {
            duration_us: 60 * S,
            cuts,
            full_camera,
            beside_camera: &[],
            portrait: false,
            greek: true,
            sounds: true,
            good: "#00FF00",
            opener_us: 1_750_000,
            verdict_us: 3 * S,
            card_us: 5 * S,
        }
    }

    fn myth(title: &str, at_us: u64, answers: &[(u64, bool)]) -> PartInput {
        PartInput {
            title: title.into(),
            at_us,
            answers: answers
                .iter()
                .map(|&(at_us, is_true)| AnswerInput {
                    at_us,
                    is_true,
                    quick: false,
                })
                .collect(),
            ..PartInput::default()
        }
    }

    fn planned(parts: Vec<PartInput>, scene: &Scene) -> Vec<(Vec<Want>, Vec<String>)> {
        plan(&in_order(parts, scene.duration_us).unwrap(), &gets(), scene)
    }

    fn of(wants: &[Want], piece: Piece) -> &Want {
        wants
            .iter()
            .find(|w| w.piece == piece)
            .unwrap_or_else(|| panic!("no {piece:?} in {wants:#?}"))
    }

    fn values_of(want: &Want) -> &Map<String, Value> {
        match &want.what {
            What::Graphic { values, .. } => values,
            other => panic!("not a graphic: {other:?}"),
        }
    }

    #[test]
    fn a_myth_gets_every_piece_at_its_moment() {
        let plan = planned(
            vec![myth("Ο βυθός έχει τέρας", 10 * S, &[(25 * S, false)])],
            &scene(&[0, 9_800_000, 30 * S], &[]),
        );
        let (wants, notes) = &plan[0];
        assert!(notes.is_empty(), "{notes:?}");
        // The bands cover the frame on the cut, 0.6 s after they start.
        let opener = of(wants, Piece::Opener);
        assert_eq!(opener.at_us, 9_200_000);
        assert_eq!(values_of(opener)["title"], "Μύθος #1");
        // Under them the card would not be seen unfolding.
        let card = of(wants, Piece::Card);
        assert_eq!(card.at_us, 9_200_000 + 1_500_000);
        assert_eq!(card.length_us, Some(5 * S));
        assert_eq!(values_of(card)["title"], "Ο βυθός έχει τέρας");
        assert!(!values_of(card).contains_key("look"));
        let build = of(wants, Piece::BuildUp);
        assert_eq!((build.at_us, build.length_us), (23 * S, Some(2 * S)));
        assert_eq!(of(wants, Piece::Riser).at_us, 25 * S);
        let verdict = of(wants, Piece::Verdict);
        assert_eq!((verdict.at_us, verdict.length_us), (25 * S, None));
        assert_eq!(values_of(verdict)["verdict"], "ΚΑΤΑΡΡΙΦΘΗΚΕ");
        assert_eq!(values_of(verdict)["result"], "busted");
        let chapter = of(wants, Piece::Chapter);
        assert_eq!(chapter.at_us, 10 * S);
        assert_eq!(
            chapter.what,
            What::Chapter("Μύθος #1: Ο βυθός έχει τέρας".into())
        );
        assert_eq!(wants.len(), 6, "{wants:#?}");
    }

    #[test]
    fn a_part_at_the_very_start_or_far_from_a_cut_still_opens() {
        let cuts = [0, 5 * S];
        assert_eq!(cut_into(&cuts, 0), 0);
        assert_eq!(cut_into(&cuts, 5_900_000), 5 * S);
        assert_eq!(
            cut_into(&cuts, 4_900_000),
            5 * S,
            "just after its first word"
        );
        assert_eq!(cut_into(&cuts, 9 * S), 9 * S, "no cut near: its word");
        let plan = planned(vec![myth("Ένα", 0, &[(20 * S, true)])], &scene(&cuts, &[]));
        assert_eq!(of(&plan[0].0, Piece::Opener).at_us, 0);
    }

    #[test]
    fn what_has_no_room_is_left_out_and_said() {
        // Answered 2 s after it starts, then again at once, and the next part right behind.
        let plan = planned(
            vec![
                myth("Γρήγορος", 10 * S, &[(12 * S, false), (12_600_000, true)]),
                myth("Επόμενος", 15 * S, &[]),
            ],
            &scene(&[10 * S, 15 * S], &[]),
        );
        let (wants, notes) = &plan[0];
        assert!(!wants.iter().any(|w| w.piece == Piece::Card));
        assert!(
            notes
                .iter()
                .any(|n| n.starts_with("no card:") && n.contains("the answer")),
            "{notes:?}"
        );
        assert!(
            notes.iter().any(|n| n.starts_with("no build-up at")),
            "{notes:?}"
        );
        // The last verdict is off before the next part's bands come on.
        let last = wants
            .iter()
            .find(|w| w.piece == Piece::Verdict && w.answer == 1)
            .unwrap();
        assert_eq!(last.length_us, Some(14_400_000 - 12_600_000));
        // A part with no answer has its opening and card, and no verdict.
        assert!(!plan[1].0.iter().any(|w| w.piece == Piece::Verdict));
        of(&plan[1].0, Piece::Card);
    }

    #[test]
    fn a_verdict_beside_the_camera_is_a_mark_on_the_games_side() {
        let part = || vec![myth("Α", 5 * S, &[(25 * S, false)])];
        let at = |camera_left: bool| {
            let sides = [(27 * S, 40 * S, camera_left)];
            let cuts = [5 * S];
            let mut scene = scene(&cuts, &[]);
            // The camera comes while the stamp would still be up.
            scene.beside_camera = &sides;
            let plan = planned(part(), &scene);
            assert!(!plan[0].0.iter().any(|w| w.piece == Piece::Flash));
            match &of(&plan[0].0, Piece::Verdict).what {
                What::Graphic { scene, values, .. } => {
                    assert_eq!(scene, "quick verdict");
                    values.get("at").and_then(Value::as_str).map(String::from)
                }
                other => panic!("{other:?}"),
            }
        };
        assert_eq!(at(false).as_deref(), Some("left"));
        assert_eq!(at(true), None, "right, as it comes");
    }

    #[test]
    fn a_verdict_over_the_camera_is_a_mark_and_a_colour_behind() {
        let camera = [(20 * S, 30 * S)];
        let plan = planned(
            vec![myth("Αλήθεια", 5 * S, &[(25 * S, true), (40 * S, false)])],
            &scene(&[5 * S], &camera),
        );
        let wants = &plan[0].0;
        let verdict = of(wants, Piece::Verdict);
        assert!(
            matches!(&verdict.what, What::Graphic { scene, .. } if scene == "quick verdict"),
            "a stamp there would cover the face: {verdict:?}"
        );
        let flash = of(wants, Piece::Flash);
        assert_eq!((flash.at_us, flash.answer), (25 * S, 0));
        assert!(
            matches!(&flash.what, What::Effect { color: None, .. }),
            "the style's green"
        );
        // Over the gameplay, the stamp.
        assert!(wants.iter().any(|w| w.answer == 1
            && matches!(&w.what, What::Graphic { scene, .. } if scene == "verdict")));
        assert!(!wants
            .iter()
            .any(|w| w.piece == Piece::Flash && w.answer == 1));
    }

    #[test]
    fn a_tall_video_keeps_the_claim_up_and_colours_the_verdict() {
        let tall = Scene {
            portrait: true,
            ..scene(&[5 * S], &[])
        };
        let plan = planned(vec![myth("Ψηλό", 5 * S, &[(25 * S, false)])], &tall);
        let wants = &plan[0].0;
        let card = of(wants, Piece::Card);
        assert_eq!(values_of(card)["look"], "strip");
        assert_eq!(card.at_us + card.length_us.unwrap(), 25 * S);
        assert!(matches!(
            &of(wants, Piece::Verdict).what,
            What::Effect { kind: crate::effects::EffectKind::Verdict, color: Some(red) } if red == RED
        ));
        assert_eq!(
            of(wants, Piece::VerdictSound).what,
            What::SoundFor("busted")
        );
    }

    #[test]
    fn the_list_is_checked_ordered_and_numbered() {
        let parts = in_order(
            vec![
                PartInput {
                    number: None,
                    ..myth("Δύο", 20 * S, &[])
                },
                PartInput {
                    number: Some(4),
                    ..myth(" Ένα  δύο ", 5 * S, &[])
                },
                PartInput {
                    kind: PartKind::Step,
                    ..myth("Step", 30 * S, &[])
                },
            ],
            60 * S,
        )
        .unwrap();
        assert_eq!(
            parts
                .iter()
                .map(|p| (p.title.as_str(), p.number.unwrap()))
                .collect::<Vec<_>>(),
            [("Ένα δύο", 4), ("Δύο", 5), ("Step", 1)]
        );
        let bad = |parts: Vec<PartInput>| in_order(parts, 60 * S).unwrap_err();
        assert!(bad(vec![myth(" ", S, &[])]).contains("no title"));
        assert!(bad(vec![myth("a", 61 * S, &[])]).contains("after the video ends"));
        assert!(bad(vec![myth("a", S, &[]), myth("b", S, &[])]).contains("same moment"));
        assert!(bad(vec![myth("a", 5 * S, &[(4 * S, true)])]).contains("an answer comes after"));
        assert!(bad(vec![PartInput {
            kind: PartKind::Mission,
            ..myth("a", S, &[(2 * S, true)])
        }])
        .contains("only a myth"));
        assert!(bad(vec![myth(&"α".repeat(101), S, &[])]).contains("over 100"));
    }

    #[test]
    fn only_myths_have_anything_yet() {
        let plan = planned(
            vec![
                PartInput {
                    kind: PartKind::Mission,
                    ..myth("The heist", 5 * S, &[])
                },
                myth("Ένα", 20 * S, &[]),
            ],
            &scene(&[], &[]),
        );
        assert!(plan[0].0.is_empty() && plan[0].1.is_empty());
        assert!(!plan[1].0.is_empty());
        for preset in crate::preset::builtin() {
            let has: Vec<_> = preset.parts.iter().map(|p| p.kind).collect();
            match preset.name == crate::preset::GTA6 {
                true => assert_eq!(has, [PartKind::Myth]),
                false => assert!(has.is_empty(), "{}", preset.name),
            }
        }
    }

    #[test]
    fn a_presets_parts_name_its_own_kinds_once_each() {
        let kinds = crate::preset::scenes::myths();
        let mut parts = gets();
        validate_gets(&parts, &kinds).unwrap();
        parts.push(parts[0].clone());
        assert!(validate_gets(&parts, &kinds).unwrap_err().contains("twice"));
        parts.truncate(1);
        parts[0].card = Some("nothing like it".into());
        assert!(validate_gets(&parts, &kinds)
            .unwrap_err()
            .contains("not one of the preset's kinds"));
    }

    #[test]
    fn a_corrected_list_finds_its_parts_again() {
        let part = |title: &str, number, at: u64| VideoPart {
            id: format!("{title}{number}"),
            kind: PartKind::Myth,
            number,
            title: title.into(),
            at: Anchor {
                media: "a1".into(),
                source_us: at,
                edited_us: None,
            },
            said: None,
            answers: Vec::new(),
            placed: Vec::new(),
        };
        let old = [
            part("One", 1, S),
            part("Two", 2, 9 * S),
            part("Three", 3, 20 * S),
        ];
        // Retitled; moved; a new one between, which takes nobody's place but the numbers move.
        let new = [
            part("First", 1, S),
            part("New", 2, 5 * S),
            part("two", 3, 12 * S),
            part("Three", 4, 20 * S),
        ];
        assert_eq!(matched(&new, &old), [Some(0), None, Some(1), Some(2)]);
    }
}
