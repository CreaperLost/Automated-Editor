//! The hype pass (HYP-3): for each HYP-1 moment, by kind and strength, a library sound, a
//! snap zoom or shake (HYP-2) and, on the strongest now and then, a pop word (HYP-4). As many
//! a minute and as far apart as the style's sound numbers say (`Style.sound`); none inside a
//! graphic over a recording, and no zoom or shake runs across a cut. The sounds go on their
//! own track, ducked under speech. Now and then a HYP-6 effect too: a freeze on the strongest
//! shock or fail, a music drop before a strong win (ending on its beat, where `hit-boom`
//! lands), echo or pitch up on the word a joke or reaction lands on. With no screen recording
//! (a narration, a camera-only take) the sounds and sound effects still go on, anchored on
//! the speech, and nothing moves the picture. Proposed as one batch
//! ([`crate::proposals::Change::Hype`]); accepting it is one undo step that replaces what the
//! pass placed before.
use crate::effects::{self, Area, EffectKind, ScreenEffect};
use crate::moments::{Kind, Moment};
use crate::project::revision::EditDocument;
use crate::sequence::{Asset, Role};
use crate::sound_library::Sound;
use serde::{Deserialize, Serialize};
use std::path::Path;

/// The pass's own sound track: accepting again clears it first.
pub const TRACK_NAME: &str = "Hype";
/// The ids of the effects and pop words the pass placed start with this.
pub const ID_PREFIX: &str = "hype-";
/// How far the hits go down under speech.
pub const DUCK_DB: f32 = 8.0;
/// A moment this strong may get a pop word...
const POP_STRENGTH: f32 = 0.75;
/// ...when the last one popped at least this long before.
const POP_GAP_US: u64 = 6_000_000;
/// A zoom or shake cut short by a cut keeps at least this much, else goes.
const LEAST_VISUAL_US: u64 = 300_000;
const MINUTE_US: u64 = 60_000_000;
/// Longer library sounds (risers) are not hits.
const LONGEST_HIT_US: u64 = 2_500_000;

// The HYP-6 numbers are guesses until George has reviewed a hyped edit.
/// A shock or fail this strong may freeze the picture...
const FREEZE_STRENGTH: f32 = 0.85;
/// ...for this long...
const FREEZE_US: u64 = 1_500_000;
/// ...when the last freeze was at least this long before.
const FREEZE_GAP_US: u64 = MINUTE_US;
/// A freeze cut short by a cut keeps at least this much, else goes.
const LEAST_FREEZE_US: u64 = 750_000;
/// A win this strong with music under it gets a music drop...
const DROP_STRENGTH: f32 = 0.8;
/// ...this long, ending on its beat...
const DROP_US: u64 = 1_000_000;
/// ...when the last drop ended at least this long before.
const DROP_GAP_US: u64 = 30_000_000;
/// A drop cut short by a cut keeps at least this much, else goes.
const LEAST_DROP_US: u64 = 500_000;
/// A joke or reaction gets echo or pitch up (in turn) on the word it lands on...
const VOICE_GAP_US: u64 = 20_000_000;
/// ...a word playing at its beat or starting this soon after it...
const WORD_REACH_US: u64 = 300_000;
/// ...and at least this long.
const LEAST_WORD_US: u64 = 120_000;

/// A snap zoom or shake at a hit.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Visual {
    pub kind: EffectKind,
    pub amount: f32,
    pub duration_us: u64,
    /// A snap zoom on the camera's face.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub face: bool,
}

/// One moment, hit.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Hit {
    /// The beat, edited time: the sound's loudest moment and the zoom or shake start here.
    pub at_us: u64,
    pub kind: Kind,
    pub strength: f32,
    /// A sound library id.
    pub sound: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub visual: Option<Visual>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pop: Option<String>,
    /// HYP-6 effects at this hit: a freeze, a music drop, a voice effect on a word.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub extras: Vec<Extra>,
}

/// A HYP-6 effect at a hit, on the edited timeline.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Extra {
    pub kind: EffectKind,
    pub from_us: u64,
    pub to_us: u64,
    /// The word a voice effect is on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub word: Option<String>,
}

/// A spoken word on the edited timeline, for voice effects.
#[derive(Clone, Debug, PartialEq)]
pub struct Word {
    pub from_us: u64,
    pub to_us: u64,
    pub text: String,
}

/// Library tags for a kind's sound: for a strong moment, then a lighter one.
fn tags(kind: Kind) -> (&'static str, &'static str) {
    match kind {
        Kind::Shock => ("boom", "impact"),
        Kind::Fail => ("thud", "thud"),
        Kind::Win => ("success", "pop"),
        Kind::Joke => ("pop", "pop"),
        Kind::Reaction => ("punch", "hit"),
    }
}

/// Pop words by kind, taken in turn, in the language the video is spoken in.
fn pop_words(kind: Kind, greek: bool) -> &'static [&'static str] {
    if greek {
        return match kind {
            Kind::Shock => &["ΔΕΝ ΥΠΑΡΧΕΙ", "ΤΙ ΕΓΙΝΕ;!"],
            Kind::Fail => &["ΩΧ ΟΧΙ", "ΠΑΕΙ ΑΥΤΟ"],
            Kind::Win => &["ΠΑΜΕ!", "ΕΤΣΙ ΜΠΡΑΒΟ"],
            Kind::Joke => &["ΧΑΧΑ", "ΕΛΕΟΣ"],
            Kind::Reaction => &["ΤΙ ΛΕΕΙ;", "ΠΩ ΠΩ"],
        };
    }
    match kind {
        Kind::Shock => &["NO WAY", "WHAT?!"],
        Kind::Fail => &["OOF", "NOOO"],
        Kind::Win => &["LET'S GO", "CLUTCH"],
        Kind::Joke => &["LOL", "HAHA"],
        Kind::Reaction => &["WAIT WHAT", "WOW"],
    }
}

/// Whether the speech is Greek: a third of its words are enough, as gamers mix English in.
fn spoken_in_greek(words: &[Word]) -> bool {
    let greek = words
        .iter()
        .filter(|w| crate::transcript::language::has_greek(&w.text))
        .count();
    greek * 3 > words.len()
}

/// The `n`th sound for `kind` at `strength` among `sounds`: short ones with its tag, taken in
/// turn; else any short hit.
fn sound_for(sounds: &[Sound], kind: Kind, strength: f32, n: usize) -> Option<String> {
    let (strong, light) = tags(kind);
    let tag = if strength >= POP_STRENGTH {
        strong
    } else {
        light
    };
    let short = |s: &&Sound| s.duration_us <= LONGEST_HIT_US;
    let tagged = |t: &str| -> Vec<&Sound> {
        sounds
            .iter()
            .filter(short)
            .filter(|s| s.tags.iter().any(|x| x == t))
            .collect()
    };
    let mut found = tagged(tag);
    for t in [strong, light, "hit"] {
        if found.is_empty() {
            found = tagged(t);
        }
    }
    (!found.is_empty()).then(|| found[n % found.len()].id.clone())
}

/// The kind of move and its size for a moment.
fn visual_for(kind: Kind, strength: f32) -> (EffectKind, f32, u64) {
    let s = strength.clamp(0.0, 1.0);
    match kind {
        Kind::Shock => (EffectKind::Shake, 0.4 + 0.5 * s, 500_000),
        Kind::Fail => (EffectKind::Shake, 0.3 + 0.4 * s, 600_000),
        Kind::Win | Kind::Joke | Kind::Reaction => (EffectKind::SnapZoom, 1.15 + 0.3 * s, 800_000),
    }
}

/// A graphic shows at `at_us`.
pub(crate) fn in_graphic(document: &EditDocument, at_us: u64) -> bool {
    document
        .sequence
        .video_tracks()
        .filter(|t| !t.hidden)
        .flat_map(|t| &t.clips)
        .any(|c| {
            c.start_us <= at_us
                && at_us < c.end_us()
                && document.asset(&c.asset).is_some_and(|a| a.is_graphic())
        })
}

/// A screen or camera recording plays somewhere in the edit. Without one (a faceless
/// narration) the graphics are the picture, and moments inside them still get sounds.
fn shows_recording(document: &EditDocument) -> bool {
    document
        .sequence
        .video_tracks()
        .filter(|t| !t.hidden)
        .flat_map(|t| t.clips.iter().map(move |c| (t, c)))
        .any(|(t, c)| {
            matches!(
                crate::sequence::clip_role(&document.assets, t, c),
                Some(Role::Screen | Role::Webcam)
            )
        })
}

/// The clip of `role` playing at `at_us` on a not muted audio track.
fn sounding(document: &EditDocument, role: Role, at_us: u64) -> Option<&crate::sequence::Clip> {
    document
        .sequence
        .audio_tracks()
        .filter(|t| !t.muted)
        .flat_map(|t| t.clips.iter().map(move |c| (t, c)))
        .find(|(t, c)| {
            c.start_us <= at_us
                && at_us < c.end_us()
                && crate::sequence::clip_role(&document.assets, t, c) == Some(role)
        })
        .map(|(_, c)| c)
}

/// The clip a sound effect at `at_us` anchors on: the screen playing there, else the speech.
fn anchor_clip(document: &EditDocument, at_us: u64) -> Option<&crate::sequence::Clip> {
    playing(document, Role::Screen, at_us).or_else(|| sounding(document, Role::Mic, at_us))
}

/// The word a beat at `at_us` lands on: playing there, or starting just after.
fn word_at(words: &[Word], at_us: u64) -> Option<&Word> {
    words
        .iter()
        .find(|w| w.from_us <= at_us && at_us < w.to_us)
        .or_else(|| {
            words
                .iter()
                .find(|w| w.from_us > at_us && w.from_us <= at_us + WORD_REACH_US)
        })
        .filter(|w| w.to_us >= w.from_us + LEAST_WORD_US)
}

/// The clip of `role` playing at `at_us` on a visible video track.
fn playing(document: &EditDocument, role: Role, at_us: u64) -> Option<&crate::sequence::Clip> {
    document
        .sequence
        .video_tracks()
        .filter(|t| !t.hidden)
        .flat_map(|t| t.clips.iter().map(move |c| (t, c)))
        .find(|(t, c)| {
            c.start_us <= at_us
                && at_us < c.end_us()
                && crate::sequence::clip_role(&document.assets, t, c) == Some(role)
        })
        .map(|(_, c)| c)
}

/// The hits for `moments` on `document`: at most `per_minute` in each minute of the edit and
/// `gap_us` apart, the strongest first; none on an unsure moment, inside a graphic over a recording or past the
/// end. `words` (spoken, edited time) get the voice effects.
pub fn plan(
    document: &EditDocument,
    moments: &[Moment],
    sounds: &[Sound],
    words: &[Word],
    per_minute: usize,
    gap_us: u64,
) -> Vec<Hit> {
    let end = document.duration_us();
    let recording = shows_recording(document);
    let greek = spoken_in_greek(words);
    let mut wanted: Vec<&Moment> = moments
        .iter()
        .filter(|m| !m.unsure && m.at_us < end && !(recording && in_graphic(document, m.at_us)))
        .collect();
    wanted.sort_by(|a, b| {
        b.strength
            .total_cmp(&a.strength)
            .then(a.at_us.cmp(&b.at_us))
    });
    // Each minute of the edit holds at most `per_minute`, taken strongest first.
    let mut kept: Vec<&Moment> = Vec::new();
    for m in wanted {
        let minute = m.at_us / MINUTE_US;
        let full = kept
            .iter()
            .filter(|k| k.at_us / MINUTE_US == minute)
            .count()
            >= per_minute;
        if !full && kept.iter().all(|k| k.at_us.abs_diff(m.at_us) >= gap_us) {
            kept.push(m);
        }
    }
    // Freezes go to the strongest shocks and fails first, one a minute, unless the preset has
    // none (`limits.freezeFrames`).
    let freezes_allowed = !crate::limits::of(document).no_freezes;
    let mut freezes: Vec<u64> = Vec::new();
    for m in &kept {
        if freezes_allowed
            && matches!(m.kind, Kind::Shock | Kind::Fail)
            && m.strength >= FREEZE_STRENGTH
            && freezes
                .iter()
                .all(|&f| f.abs_diff(m.at_us) >= FREEZE_GAP_US)
        {
            freezes.push(m.at_us);
        }
    }
    let has_drop_hit = sounds.iter().any(|s| s.id == effects::DROP_HIT);
    let mut last_drop: Option<u64> = None;
    let mut last_voice: Option<u64> = None;
    let mut voices = 0usize;
    kept.sort_by_key(|m| m.at_us);
    let mut turns = std::collections::HashMap::<Kind, usize>::new();
    // Pop words take turns among the pops, not the hits: a pop skipped for the gap must not
    // leave every pop of a kind on the same word.
    let mut pop_turns = std::collections::HashMap::<Kind, usize>::new();
    let mut last_pop: Option<u64> = None;
    let mut hits = Vec::new();
    for m in kept {
        let n = *turns.entry(m.kind).and_modify(|n| *n += 1).or_insert(0);
        let Some(sound) = sound_for(sounds, m.kind, m.strength, n) else {
            continue;
        };
        let visual = playing(document, Role::Screen, m.at_us).and_then(|clip| {
            let (kind, amount, length) = visual_for(m.kind, m.strength);
            // Never across a cut: it ends with the clip it starts on.
            let length = length.min(clip.end_us() - m.at_us);
            (length >= LEAST_VISUAL_US).then(|| Visual {
                kind,
                amount,
                duration_us: length,
                face: kind == EffectKind::SnapZoom
                    && playing(document, Role::Webcam, m.at_us).is_some(),
            })
        });
        // A pop word is anchored in a recording's time: none without one.
        let anchored = document
            .clock_asset(None)
            .and_then(|a| document.asset_clock(a).edited_to_source_us(m.at_us))
            .is_some();
        let pop = (anchored
            && m.strength >= POP_STRENGTH
            && last_pop.is_none_or(|p| m.at_us >= p + POP_GAP_US))
        .then(|| {
            last_pop = Some(m.at_us);
            let words = pop_words(m.kind, greek);
            let turn = pop_turns.entry(m.kind).or_insert(0);
            *turn += 1;
            words[(*turn - 1) % words.len()].to_string()
        });
        let mut sound = sound;
        let mut extras = Vec::new();
        if freezes.contains(&m.at_us) {
            // Never across a cut: it ends with the screen clip it starts on.
            if let Some(clip) = playing(document, Role::Screen, m.at_us) {
                let to = (m.at_us + FREEZE_US).min(clip.end_us());
                if to >= m.at_us + LEAST_FREEZE_US {
                    extras.push(Extra {
                        kind: EffectKind::Freeze,
                        from_us: m.at_us,
                        to_us: to,
                        word: None,
                    });
                }
            }
        }
        if m.kind == Kind::Win
            && m.strength >= DROP_STRENGTH
            && has_drop_hit
            && m.at_us > 0
            && last_drop.is_none_or(|d| m.at_us >= d + DROP_GAP_US)
            && sounding(document, Role::Music, m.at_us).is_some()
        {
            // The music stops before the beat and comes back with a boom on it; the drop
            // stays on the clip (screen or speech) playing just before the beat.
            let from = m.at_us.saturating_sub(DROP_US);
            let from = anchor_clip(document, m.at_us - 1).map_or(m.at_us, |c| from.max(c.start_us));
            if m.at_us >= from + LEAST_DROP_US && sounding(document, Role::Music, from).is_some() {
                extras.push(Extra {
                    kind: EffectKind::MusicDrop,
                    from_us: from,
                    to_us: m.at_us,
                    word: None,
                });
                sound = effects::DROP_HIT.to_string();
                last_drop = Some(m.at_us);
            }
        }
        if matches!(m.kind, Kind::Joke | Kind::Reaction)
            && last_voice.is_none_or(|v| m.at_us >= v + VOICE_GAP_US)
        {
            let word = word_at(words, m.at_us).filter(|w| {
                anchor_clip(document, w.from_us).is_some_and(|c| w.to_us <= c.end_us())
            });
            if let Some(word) = word {
                let kind = if voices.is_multiple_of(2) {
                    EffectKind::Echo
                } else {
                    EffectKind::PitchUp
                };
                voices += 1;
                last_voice = Some(m.at_us);
                extras.push(Extra {
                    kind,
                    from_us: word.from_us,
                    to_us: word.to_us,
                    word: Some(word.text.clone()),
                });
            }
        }
        hits.push(Hit {
            at_us: m.at_us,
            kind: m.kind,
            strength: m.strength,
            sound,
            visual,
            pop,
            extras,
        });
    }
    hits
}

/// `document` with `hits` placed and what the pass placed before taken away. Sounds imported
/// into the project are added to `imported`.
pub fn apply(
    document: &EditDocument,
    root: &Path,
    hits: &[Hit],
    imported: &mut Vec<Asset>,
) -> Result<EditDocument, String> {
    let mut next = document.clone();
    next.effects.retain(|e| !e.id.starts_with(ID_PREFIX));
    next.pop_words.retain(|w| !w.id.starts_with(ID_PREFIX));
    let sounds: Vec<(u64, String)> = hits.iter().map(|h| (h.at_us, h.sound.clone())).collect();
    crate::sound_library::place_hits(&mut next, root, TRACK_NAME, &sounds, DUCK_DB, imported)?;
    let whole = Area {
        x: 0.0,
        y: 0.0,
        w: 1.0,
        h: 1.0,
    };
    let mut placed = 0;
    let mut next_id = || {
        placed += 1;
        format!("{ID_PREFIX}{placed}")
    };
    for hit in hits {
        let Some(visual) = &hit.visual else { continue };
        let (asset, start, end) =
            effects::anchor(&next, hit.at_us, hit.at_us + visual.duration_us)?;
        let effect = effects::checked(
            &next,
            ScreenEffect {
                id: next_id(),
                kind: visual.kind,
                asset: Some(asset),
                start_us: start,
                end_us: end,
                area: whole,
                amount: Some(visual.amount),
                graphic: None,
                hype: Some(effects::Hype {
                    face: visual.face,
                    ..effects::Hype::default()
                }),
            },
        )?;
        next.effects.push(effect);
    }
    // The HYP-6 effects: one that no longer fits the edit is left out, not the whole pass.
    for extra in hits.iter().flat_map(|h| &h.extras) {
        let anchored = if extra.kind.sound() {
            effects::anchor_sound(&next, extra.from_us, extra.to_us)
        } else {
            effects::anchor(&next, extra.from_us, extra.to_us)
        };
        let Ok((asset, start, end)) = anchored else {
            continue;
        };
        let effect = ScreenEffect {
            id: next_id(),
            kind: extra.kind,
            asset: Some(asset),
            start_us: start,
            end_us: end,
            area: whole,
            amount: None,
            graphic: None,
            hype: None,
        };
        if let Ok(effect) = effects::checked(&next, effect) {
            next.effects.push(effect);
        }
    }
    if next.effects.len() > effects::MAX_EFFECTS {
        return Err(format!(
            "A video has {} effects at most",
            effects::MAX_EFFECTS
        ));
    }
    if hits.iter().any(|h| h.pop.is_some()) {
        let asset = next
            .clock_asset(None)
            .ok_or("Pop words need a recording on the timeline")?
            .to_string();
        let clock = next.asset_clock(&asset);
        for (n, hit) in hits.iter().enumerate() {
            let Some(text) = &hit.pop else { continue };
            let Some(source_us) = clock.edited_to_source_us(hit.at_us) else {
                continue;
            };
            next.pop_words.push(crate::captions::pop::PopWord {
                id: format!("{ID_PREFIX}pop-{}", n + 1),
                text: crate::captions::pop::cleaned(text)?,
                source_us,
                media: Some(asset.clone()),
            });
        }
        if next.pop_words.len() > crate::captions::pop::MAX_POP_WORDS {
            return Err(format!(
                "A video has {} pop words at most",
                crate::captions::pop::MAX_POP_WORDS
            ));
        }
        next.pop_words.sort_by_key(|w| w.source_us);
    }
    Ok(next)
}

/// One line a hit: "0:12.40 shock 0.85: hit-boom, shake 0.83, NO WAY".
pub fn line(hit: &Hit) -> String {
    let mut parts = vec![hit.sound.clone()];
    if let Some(v) = &hit.visual {
        let on = if v.face { " on the face" } else { "" };
        parts.push(format!("{} {:.2}{on}", v.kind.label(), v.amount));
    }
    parts.extend(hit.pop.clone());
    parts.extend(hit.extras.iter().map(|e| match &e.word {
        Some(word) => format!("{} on \"{word}\"", e.kind.label()),
        None => format!(
            "{} {:.1} s",
            e.kind.label(),
            (e.to_us - e.from_us) as f64 / 1e6
        ),
    }));
    format!(
        "{} {} {:.2}: {}",
        crate::mcp::tools::clock(hit.at_us),
        hit.kind.label(),
        hit.strength,
        parts.join(", ")
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sequence::edit::SequenceEdit;

    const S: u64 = 1_000_000;

    fn moment(at_us: u64, kind: Kind, strength: f32) -> Moment {
        Moment {
            at_us,
            from_us: at_us,
            to_us: at_us + S,
            kind,
            strength,
            why: Vec::new(),
            text: String::new(),
            unsure: false,
        }
    }

    /// A 3 minute take (screen and camera) with a cut at 1:00 and a card from 0:30 to 0:36.
    fn take() -> EditDocument {
        let mut document =
            EditDocument::from_recording(crate::sequence::tests::recording("rec", 181 * S, &[]))
                .unwrap();
        document.sequence = crate::sequence::edit::apply(
            &document.sequence,
            &document.assets,
            &SequenceEdit::DeleteRange {
                ranges: vec![crate::zoom::EditedRange {
                    start_us: 60 * S,
                    end_us: 61 * S,
                }],
                ripple: Some(true),
            },
        )
        .unwrap()
        .0;
        document.assets.push(
            serde_json::from_value(serde_json::json!({
                "id": "card", "name": "Card", "kind": "graphic", "path": "",
                "streams": [{ "id": "picture", "kind": "picture", "role": "overlay", "name": "Picture" }],
                "durationUs": 6 * S, "width": 1920, "height": 1080
            }))
            .unwrap(),
        );
        let first_audio = document
            .sequence
            .tracks
            .iter()
            .position(|t| t.kind == crate::sequence::TrackKind::Audio)
            .unwrap();
        document.sequence.tracks.insert(
            first_audio,
            serde_json::from_value(serde_json::json!({
                "id": "V9", "kind": "video", "name": "Graphics",
                "clips": [{ "id": "g1", "asset": "card", "stream": "picture",
                    "startUs": 30 * S, "inUs": 0, "durationUs": 6 * S }]
            }))
            .unwrap(),
        );
        document
    }

    fn sounds() -> Vec<Sound> {
        crate::sound_library::list(&crate::sound_library::dir()).unwrap()
    }

    /// HYP-1's made-up take: its ten planted moments, all hit when the style allows 12 a
    /// minute, each by kind.
    #[test]
    fn every_moment_of_the_hyp1_take_is_hit_by_kind() {
        let planted = [
            (20.0, Kind::Shock, 0.9),
            (32.0, Kind::Reaction, 0.6),
            (50.0, Kind::Shock, 0.8),
            (63.5, Kind::Joke, 0.7),
            (77.0, Kind::Reaction, 0.6),
            (95.0, Kind::Shock, 0.5),
            (107.0, Kind::Joke, 0.6),
            (120.0, Kind::Fail, 0.6),
            (140.0, Kind::Shock, 0.6),
            (162.0, Kind::Fail, 0.8),
        ];
        let moments: Vec<Moment> = planted
            .iter()
            .map(|&(at, kind, s)| moment((at * 1e6) as u64, kind, s))
            .collect();
        let document = take();
        let hits = plan(&document, &moments, &sounds(), &[], 12, 1_500_000);
        // 0:32 is inside the card: no hit there.
        assert_eq!(hits.len(), 9, "{hits:#?}");
        assert!(hits.iter().all(|h| h.at_us != 32 * S));
        let at = |s: u64| hits.iter().find(|h| h.at_us == s * S).unwrap();
        assert_eq!(at(20).sound, "hit-boom", "a strong shock booms");
        assert_eq!(at(20).visual.as_ref().unwrap().kind, EffectKind::Shake);
        assert_eq!(at(20).pop.as_deref(), Some("NO WAY"));
        assert_eq!(
            at(50).pop.as_deref(),
            Some("WHAT?!"),
            "the next shock's word"
        );
        assert_eq!(at(95).pop, None, "too weak for a word");
        let zoom = at(77).visual.as_ref().unwrap();
        assert_eq!(zoom.kind, EffectKind::SnapZoom);
        assert!(zoom.face, "a camera plays: the zoom goes to the face");
        assert_eq!(at(120).sound, "hit-soft", "a light fail thuds softly");
        assert_eq!(
            at(162).sound,
            "hit-soft",
            "a strong fail too (the thud tag)"
        );
    }

    /// George, 23 Dec: no frozen pictures in a GTA 6 video, an arrow goes over the moving one.
    #[test]
    fn a_gta6_video_never_freezes_the_picture() {
        let mut document = take();
        document.preset = crate::preset::GTA6.into();
        let moments = [
            moment(20 * S, Kind::Shock, 0.9),
            moment(120 * S, Kind::Fail, 0.95),
        ];
        let hits = plan(&document, &moments, &sounds(), &[], 12, 1_500_000);
        assert_eq!(hits.len(), 2);
        let frozen = hits
            .iter()
            .flat_map(|h| &h.extras)
            .filter(|e| e.kind == EffectKind::Freeze)
            .count();
        assert_eq!(frozen, 0, "frozen pictures");
    }

    /// Shocks 1.7 s apart get a pop every other hit (the pop gap): the pops still take the
    /// kind's words in turn (the G5 dogfood had four "WHAT?!" in a row).
    #[test]
    fn pops_of_a_kind_take_its_words_in_turn() {
        let moments: Vec<Moment> = (0..6)
            .map(|i| moment(40 * S + i * 1_700_000, Kind::Shock, 0.9))
            .collect();
        let hits = plan(&take(), &moments, &sounds(), &[], 12, 1_000_000);
        let pops: Vec<&str> = hits.iter().filter_map(|h| h.pop.as_deref()).collect();
        assert!(pops.len() >= 2, "{hits:#?}");
        assert!(pops.windows(2).all(|w| w[0] != w[1]), "{pops:?}");
    }

    /// The acceptance test: a denser take (about 20 moments a minute, some 1 s apart) at 12
    /// a minute holds 10-14 hits in each minute, none closer than 1.5 s, none inside the card,
    /// and no zoom or shake across the cut at 1:00.
    #[test]
    fn a_dense_take_at_twelve_a_minute_holds_ten_to_fourteen_a_minute_spaced() {
        let kinds = [
            Kind::Shock,
            Kind::Fail,
            Kind::Win,
            Kind::Joke,
            Kind::Reaction,
        ];
        let mut seed = 11u64;
        let mut next = || {
            seed = seed
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (seed >> 33) as f64 / (1u64 << 31) as f64
        };
        let mut moments = Vec::new();
        let mut t = 0.5;
        while t < 179.0 {
            let kind = kinds[(next() * 5.0) as usize % 5];
            moments.push(moment((t * 1e6) as u64, kind, 0.4 + 0.55 * next() as f32));
            t += 1.0 + 4.0 * next();
        }
        moments.push(moment(59_800_000, Kind::Shock, 0.99));
        moments.sort_by_key(|m| m.at_us);
        assert!(moments.len() > 50, "{}", moments.len());
        let document = take();
        let hits = plan(&document, &moments, &sounds(), &[], 12, 1_500_000);
        for minute in 0..3 {
            let n = hits.iter().filter(|h| h.at_us / (60 * S) == minute).count();
            assert!((10..=14).contains(&n), "minute {minute}: {n} hits");
        }
        for w in hits.windows(2) {
            assert!(w[1].at_us - w[0].at_us >= 1_500_000, "{w:#?}");
        }
        for h in &hits {
            assert!(
                !(30 * S..36 * S).contains(&h.at_us),
                "inside the card: {h:?}"
            );
            if let Some(v) = &h.visual {
                assert!(
                    h.at_us >= 60 * S || h.at_us + v.duration_us <= 60 * S,
                    "{h:?}"
                );
            }
        }
        let cut_short = hits.iter().find(|h| h.at_us == 59_800_000).unwrap();
        assert_eq!(
            cut_short.visual, None,
            "0.2 s before the cut: too short to shake"
        );
        assert!(hits.iter().filter(|h| h.pop.is_some()).count() >= 3);
    }

    fn word(from: f64, to: f64, text: &str) -> Word {
        Word {
            from_us: (from * 1e6) as u64,
            to_us: (to * 1e6) as u64,
            text: text.into(),
        }
    }

    /// The HYP-1 take with words said at its jokes and reactions: one freeze, on the strongest
    /// shock, and echo then pitch up on the words the jokes land on, 20 s apart at least.
    #[test]
    fn the_planted_take_gets_one_freeze_and_voice_effects_on_its_words() {
        let planted = [
            (20.0, Kind::Shock, 0.9),
            (50.0, Kind::Shock, 0.8),
            (63.5, Kind::Joke, 0.7),
            (77.0, Kind::Reaction, 0.6),
            (107.0, Kind::Joke, 0.6),
            (162.0, Kind::Fail, 0.8),
        ];
        let moments: Vec<Moment> = planted
            .iter()
            .map(|&(at, kind, s)| moment((at * 1e6) as u64, kind, s))
            .collect();
        let words = [
            word(63.4, 63.8, "no"),
            word(77.1, 77.5, "wow"),
            word(106.9, 107.5, "seriously"),
        ];
        let document = take();
        let hits = plan(&document, &moments, &sounds(), &words, 12, 1_500_000);
        let extras: Vec<(u64, &Extra)> = hits
            .iter()
            .flat_map(|h| h.extras.iter().map(move |e| (h.at_us, e)))
            .collect();
        let kinds: Vec<(u64, EffectKind, Option<&str>)> = extras
            .iter()
            .map(|(at, e)| (*at / S, e.kind, e.word.as_deref()))
            .collect();
        assert_eq!(
            kinds,
            [
                (20, EffectKind::Freeze, None),
                (63, EffectKind::Echo, Some("no")),
                (107, EffectKind::PitchUp, Some("seriously")),
            ],
            "{hits:#?}"
        );
        let freeze = extras[0].1;
        assert_eq!((freeze.from_us, freeze.to_us), (20 * S, 20 * S + FREEZE_US));
        assert_eq!(
            (extras[1].1.from_us, extras[1].1.to_us),
            (63_400_000, 63_800_000),
            "on the word"
        );
        let dir = tempfile::tempdir().unwrap();
        let done = apply(&document, dir.path(), &hits, &mut Vec::new()).unwrap();
        let placed: Vec<EffectKind> = done
            .effects
            .iter()
            .filter(|e| !e.kind.whole_frame())
            .map(|e| e.kind)
            .collect();
        assert_eq!(
            placed,
            [EffectKind::Freeze, EffectKind::Echo, EffectKind::PitchUp]
        );
        let mut ids: Vec<&str> = done.effects.iter().map(|e| e.id.as_str()).collect();
        assert!(ids.iter().all(|id| id.starts_with(ID_PREFIX)));
        ids.dedup();
        assert_eq!(ids.len(), done.effects.len(), "ids differ");
        let freeze = done
            .effects
            .iter()
            .find(|e| e.kind == EffectKind::Freeze)
            .unwrap();
        assert_eq!(
            effects::edited_span(&done, freeze),
            Some((20 * S, 20 * S + FREEZE_US))
        );
    }

    /// A faceless narration: a voice, a music bed and graphics filling the picture, no screen
    /// recording. The moments still get their sounds, a strong win a music drop with the boom
    /// on its beat, a joke echo on its word, all on the speech's clock; nothing visual.
    #[test]
    fn a_narration_with_no_screen_gets_sounds_and_no_visuals() {
        let mut document = EditDocument::default();
        for (id, role) in [("voice", "mic"), ("song", "music")] {
            document.assets.push(
                serde_json::from_value(serde_json::json!({
                    "id": id, "name": id, "kind": "audio", "path": "",
                    "streams": [{ "id": "sound0", "kind": "sound", "role": role, "name": id }],
                    "durationUs": 120 * S, "width": 0, "height": 0
                }))
                .unwrap(),
            );
            document.sequence = crate::sequence::edit::apply(
                &document.sequence,
                &document.assets,
                &SequenceEdit::PlaceAsset {
                    asset_id: id.into(),
                    at_us: 0,
                    track_id: None,
                    streams: vec![],
                    range: None,
                },
            )
            .unwrap()
            .0;
        }
        document.assets.push(
            serde_json::from_value(serde_json::json!({
                "id": "card", "name": "Card", "kind": "graphic", "path": "",
                "streams": [{ "id": "picture", "kind": "picture", "role": "overlay", "name": "Picture" }],
                "durationUs": 120 * S, "width": 1920, "height": 1080
            }))
            .unwrap(),
        );
        document.sequence.tracks.insert(
            0,
            serde_json::from_value(serde_json::json!({
                "id": "V9", "kind": "video", "name": "Graphics",
                "clips": [{ "id": "g1", "asset": "card", "stream": "picture",
                    "startUs": 0, "inUs": 0, "durationUs": 120 * S }]
            }))
            .unwrap(),
        );
        let moments = [
            moment(10 * S, Kind::Shock, 0.95),
            moment(30 * S, Kind::Win, 0.9),
            moment(50 * S, Kind::Joke, 0.8),
        ];
        let words = [word(50.0, 50.4, "what")];
        let hits = plan(&document, &moments, &sounds(), &words, 6, 1_500_000);
        assert_eq!(hits.len(), 3, "inside the graphics, still hit: {hits:#?}");
        assert!(hits.iter().all(|h| h.visual.is_none()
            && h.pop.is_none()
            && h.extras.iter().all(|e| e.kind.sound())));
        let win = &hits[1];
        assert_eq!(
            win.sound,
            effects::DROP_HIT,
            "the music comes back with a boom"
        );
        assert_eq!(
            (
                win.extras[0].kind,
                win.extras[0].from_us,
                win.extras[0].to_us
            ),
            (EffectKind::MusicDrop, 29 * S, 30 * S)
        );
        assert_eq!(hits[2].extras[0].kind, EffectKind::Echo);
        let dir = tempfile::tempdir().unwrap();
        let done = apply(&document, dir.path(), &hits, &mut Vec::new()).unwrap();
        assert_eq!(done.effects.len(), 2, "{:#?}", done.effects);
        for e in &done.effects {
            assert!(
                e.kind.sound() && e.asset.as_deref() == Some("voice"),
                "{e:?}"
            );
        }
        let drop = &done.effects[0];
        assert_eq!((drop.start_us, drop.end_us), (29 * S, 30 * S));
        let track = done
            .sequence
            .audio_tracks()
            .find(|t| t.name == TRACK_NAME)
            .unwrap();
        assert_eq!(track.clips.len(), 3);
    }

    #[test]
    fn a_greek_video_gets_greek_pop_words() {
        let document = take();
        let moments = [
            moment(5 * S, Kind::Reaction, 0.9),
            moment(20 * S, Kind::Shock, 0.9),
        ];
        let pops = |words: &[Word]| -> Vec<String> {
            plan(&document, &moments, &sounds(), words, 6, 1_500_000)
                .into_iter()
                .filter_map(|h| h.pop)
                .collect()
        };
        // English words in between don't change it.
        let greek = [
            word(1.0, 1.5, "ωραίος"),
            word(1.5, 2.0, "ο"),
            word(2.0, 2.5, "bro"),
        ];
        assert_eq!(pops(&greek), ["ΤΙ ΛΕΕΙ;", "ΔΕΝ ΥΠΑΡΧΕΙ"]);
        assert_eq!(pops(&[word(1.0, 1.5, "nice")]), ["WAIT WHAT", "NO WAY"]);
        assert_eq!(pops(&[]), ["WAIT WHAT", "NO WAY"]);
    }

    #[test]
    fn applying_again_replaces_the_last_pass() {
        let dir = tempfile::tempdir().unwrap();
        let document = take();
        let moments = [
            moment(5 * S, Kind::Shock, 0.9),
            moment(10 * S, Kind::Win, 0.6),
            moment(20 * S, Kind::Joke, 0.8),
        ];
        let hits = plan(&document, &moments, &sounds(), &[], 6, 1_500_000);
        assert_eq!(hits.len(), 3);
        let mut imported = Vec::new();
        let once = apply(&document, dir.path(), &hits, &mut imported).unwrap();
        let twice = apply(&once, dir.path(), &hits, &mut imported).unwrap();
        for done in [&once, &twice] {
            let track = done
                .sequence
                .audio_tracks()
                .find(|t| t.name == TRACK_NAME)
                .unwrap();
            assert_eq!(track.clips.len(), 3);
            assert_eq!(done.audio.tracks[&track.id].duck_db, Some(DUCK_DB));
            assert_eq!(done.effects.len(), 4, "three moves and the shock's freeze");
            assert_eq!(done.pop_words.len(), 2);
            assert_eq!(done.duration_us(), document.duration_us(), "nothing moved");
        }
        assert_eq!(
            twice
                .sequence
                .audio_tracks()
                .filter(|t| t.name == TRACK_NAME)
                .count(),
            1
        );
        // The boom's loudest moment lands on 0:05: it starts a little before.
        let boom = twice
            .sequence
            .audio_tracks()
            .find(|t| t.name == TRACK_NAME)
            .unwrap()
            .clips[0]
            .start_us;
        assert!(boom <= 5 * S && boom + 500_000 > 5 * S, "{boom}");
    }
}
