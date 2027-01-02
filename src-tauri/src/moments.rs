//! Moments for high-energy edits (HYP-1): one list, in edited time, of the jokes, fails, wins,
//! shocks and reactions a hype pass hits with a sound, a zoom or a pop word. Built from
//! signals the app already measures: loud lines and reaction phrases (CLIP-2), game loudness
//! spikes and input bursts, laughter in the transcript, sudden quiet in the game sound,
//! and one cheap AI pass for punchlines. Kept in the project as `moments.json` and dropped
//! when a cut moves the edit's times.
use crate::transcript::sounds::{sound_kind, SoundKind};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

const FILE: &str = "moments.json";
/// Signals this close (edited time) are one moment.
pub const MERGE_US: u64 = 1_000_000;
/// An input burst this close to a moment makes it stronger.
const BURST_NEAR_US: u64 = 500_000;
/// The speaker reacts to a game sound within this long after it.
const REACTS_US: u64 = 2_500_000;
/// A game sound nothing backs is at most this strong.
const UNSURE_STRENGTH: f32 = 0.3;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Joke,
    Fail,
    Win,
    Shock,
    Reaction,
}

impl Kind {
    pub fn parse(text: &str) -> Option<Kind> {
        Some(match text.trim().to_lowercase().as_str() {
            "joke" | "punchline" => Kind::Joke,
            "fail" => Kind::Fail,
            "win" => Kind::Win,
            "shock" => Kind::Shock,
            "reaction" => Kind::Reaction,
            _ => return None,
        })
    }

    pub fn label(self) -> &'static str {
        match self {
            Kind::Joke => "joke",
            Kind::Fail => "fail",
            Kind::Win => "win",
            Kind::Shock => "shock",
            Kind::Reaction => "reaction",
        }
    }
}

/// Where a signal comes from. Ranked by how exactly it marks the beat: a sound's onset is
/// exact, a line's start is the reaction's, the AI names a whole line.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Source {
    Line,
    Ai,
    Laugh,
    Quiet,
    Spike,
}

/// One hint of a moment, before signals that agree are joined.
#[derive(Clone, Debug, PartialEq)]
pub struct Signal {
    pub source: Source,
    /// The beat (edited time): where a sound or zoom lands.
    pub at_us: u64,
    pub from_us: u64,
    pub to_us: u64,
    /// The spoken line it is on (its start), so the AI's pick and the loudness of one line
    /// join even when their beats are apart.
    pub line_us: Option<u64>,
    /// `None` when the signal alone can't tell the kind.
    pub kind: Option<Kind>,
    /// 0 to 1.
    pub strength: f32,
    pub why: String,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Moment {
    /// The beat, edited microseconds.
    pub at_us: u64,
    pub from_us: u64,
    pub to_us: u64,
    pub kind: Kind,
    /// 0 to 1: how hard to hit it.
    pub strength: f32,
    /// The signals behind it, in a few words each.
    pub why: Vec<String>,
    /// What is said there, if anything.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub text: String,
    /// Only a loud game sound: no word, laugh or key press goes with it. As often an engine or
    /// a door as a moment (GTA 6, 24 Dec), so the hype pass leaves it alone.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub unsure: bool,
}

/// The kind a reaction phrase says.
fn phrase_kind(phrase: &str) -> Kind {
    match phrase {
        "let's go"
        | "lets go"
        | "finally"
        | "we did it"
        | "i did it"
        | "ναι ρε"
        | "τα καταφερα"
        | "τα καταφεραμε" => Kind::Win,
        "oh no" | "ωχ" | "αμαν" | "πεθανα" => Kind::Fail,
        "look at this" | "check this out" | "κοιτα εδω" | "δειτε εδω" => {
            Kind::Reaction
        }
        _ => Kind::Shock,
    }
}

/// A line that is only louder, with no reaction in its words and nothing else at its time, is a
/// moment from this much over the talk around it. On two gameplay videos (GTA 6 and 10 Dec) five
/// of the six lines under it read as plain talk; from it up most did not.
const LOUD_ALONE_DB: f64 = 4.5;

fn loud_strength(db: f64) -> f32 {
    0.4 + (db as f32 - crate::lively::LOUD_DB as f32) / 16.0
}

/// Only a slightly louder line: it backs another signal, but is no moment by itself.
fn only_louder(signal: &Signal) -> bool {
    signal.source == Source::Line
        && signal.kind.is_none()
        && signal.strength < loud_strength(LOUD_ALONE_DB)
}

/// Signals from CLIP-2's loud lines and phrases.
pub fn from_lines(found: &[crate::lively::Moment]) -> Vec<Signal> {
    found
        .iter()
        .map(|m| {
            let loud = m.over_db.filter(|o| *o >= crate::lively::LOUD_DB);
            let mut strength: f32 = match loud {
                Some(db) => loud_strength(db),
                None => 0.45,
            };
            if loud.is_some() && m.phrase.is_some() {
                strength += 0.1;
            }
            let why = match (loud, m.phrase) {
                (Some(db), Some(p)) => format!("loud +{db:.0} dB, \"{p}\""),
                (Some(db), None) => format!("loud +{db:.0} dB"),
                (None, Some(p)) => format!("\"{p}\""),
                (None, None) => String::new(),
            };
            Signal {
                source: Source::Line,
                at_us: m.phrase_us.unwrap_or(m.edited_us),
                from_us: m.edited_us,
                to_us: m.edited_end_us,
                line_us: Some(m.edited_us),
                kind: m.phrase.map(phrase_kind),
                strength: strength.min(0.9),
                why,
                text: m.text.clone(),
            }
        })
        .collect()
}

/// Signals from game loudness spikes: (edited start, dB over the game's normal level).
pub fn from_spikes(spikes: &[(u64, f32)]) -> Vec<Signal> {
    spikes
        .iter()
        .map(|&(at, over)| Signal {
            source: Source::Spike,
            at_us: at,
            from_us: at,
            to_us: at + 500_000,
            line_us: None,
            kind: None,
            strength: (0.3 + (over - 8.0) / 20.0).clamp(0.3, 0.9),
            why: format!("game spike +{over:.0} dB"),
            text: String::new(),
        })
        .collect()
}

/// Signals from sudden quiet in the game sound (edited time).
pub fn from_quiet(drops: &[u64]) -> Vec<Signal> {
    drops
        .iter()
        .map(|&at| Signal {
            source: Source::Quiet,
            at_us: at,
            from_us: at,
            to_us: at + 1_000_000,
            line_us: None,
            kind: Some(Kind::Fail),
            strength: 0.4,
            why: "sudden quiet".into(),
            text: String::new(),
        })
        .collect()
}

/// Signals from sounds the transcript tagged (laughter, a scream, cheering), kept words only.
pub fn from_events(words: &[crate::transcript::edit::TranscriptViewWord]) -> Vec<Signal> {
    words
        .iter()
        .filter(|w| w.word.kind == crate::transcript::WordKind::AudioEvent)
        .filter_map(|w| {
            let (at, end) = (w.edited_start_us?, w.edited_end_us?);
            let (kind, why) = match sound_kind(&w.word.text) {
                SoundKind::Laugh => (Kind::Joke, "laughter"),
                SoundKind::Scream => (Kind::Shock, "scream"),
                SoundKind::Cheer => (Kind::Win, "cheering"),
                SoundKind::Other => return None,
            };
            Some(Signal {
                source: Source::Laugh,
                at_us: at,
                from_us: at,
                to_us: end.max(at),
                line_us: None,
                kind: Some(kind),
                strength: 0.6,
                why: why.into(),
                text: w.word.text.clone(),
            })
        })
        .collect()
}

/// The signals joined into moments, in time order: signals within [`MERGE_US`] of each other
/// or on the same line are one moment. Its beat is the most exact signal's; its kind the AI's,
/// else laughter's, else a phrase's; a loud line alone is a reaction, a spike alone a shock.
/// Each signal past the first adds 0.1 to the strongest one's strength, and so does an input
/// burst (edited time) at the beat. A game sound with no burst, and no reaction from just before
/// it to [`REACTS_US`] after, is `unsure` and weak.
pub fn combine(mut signals: Vec<Signal>, bursts: &[(u64, u64)]) -> Vec<Moment> {
    signals.sort_by_key(|s| s.at_us);
    let reactions: Vec<u64> = signals
        .iter()
        .filter(|s| matches!(s.source, Source::Line | Source::Ai | Source::Laugh))
        .map(|s| s.at_us)
        .collect();
    let mut groups: Vec<Vec<Signal>> = Vec::new();
    for signal in signals {
        let joins = groups.iter_mut().rev().take(8).find(|g| {
            g.iter().any(|s| {
                signal.at_us.abs_diff(s.at_us) <= MERGE_US
                    || (signal.line_us.is_some() && signal.line_us == s.line_us)
            })
        });
        match joins {
            Some(group) => group.push(signal),
            None => groups.push(vec![signal]),
        }
    }
    let pressed_at = |at: u64| {
        bursts
            .iter()
            .any(|&(a, b)| at + BURST_NEAR_US >= a && at <= b + BURST_NEAR_US)
    };
    groups
        .into_iter()
        .filter(|group| !group.iter().all(only_louder) || pressed_at(group[0].at_us))
        .map(|group| {
            let lead = group
                .iter()
                .max_by(|a, b| a.source.cmp(&b.source).then(b.at_us.cmp(&a.at_us)))
                .unwrap();
            let at = lead.at_us;
            let kind_of = |source: Source| {
                group
                    .iter()
                    .filter(|s| s.source == source)
                    .find_map(|s| s.kind)
            };
            let has = |source: Source| group.iter().any(|s| s.source == source);
            let kind = kind_of(Source::Ai)
                .or(kind_of(Source::Laugh))
                .or(kind_of(Source::Line))
                .or(kind_of(Source::Quiet))
                .unwrap_or(if has(Source::Line) {
                    Kind::Reaction
                } else {
                    Kind::Shock
                });
            let mut why: Vec<String> = Vec::new();
            for s in &group {
                if !s.why.is_empty() && !why.contains(&s.why) {
                    why.push(s.why.clone());
                }
            }
            let mut strength = group.iter().map(|s| s.strength).fold(0.0, f32::max)
                + 0.1 * (group.len() - 1) as f32;
            let pressed = pressed_at(at);
            if pressed {
                strength += 0.1;
                why.push("inputs".into());
            }
            let unsure = !pressed
                && group.iter().all(|s| s.source == Source::Spike)
                && !reactions
                    .iter()
                    .any(|&r| r + MERGE_US >= at && r <= at + REACTS_US);
            if unsure {
                strength = strength.min(UNSURE_STRENGTH);
            }
            let text = group
                .iter()
                .find(|s| !s.text.is_empty() && s.source != Source::Laugh)
                .or(group.iter().find(|s| !s.text.is_empty()))
                .map(|s| s.text.clone())
                .unwrap_or_default();
            Moment {
                at_us: at,
                from_us: group.iter().map(|s| s.from_us).min().unwrap_or(at),
                to_us: group.iter().map(|s| s.to_us).max().unwrap_or(at),
                kind,
                strength: (strength.min(1.0) * 100.0).round() / 100.0,
                why,
                text,
                unsure,
            }
        })
        .collect()
}

/// One transcribed sound: its words and how loud they are.
pub struct Speech<'a> {
    /// Its kept words, in play order.
    pub words: &'a [crate::transcript::edit::TranscriptViewWord],
    /// The mean square over a stretch of its source time, if measured.
    pub level: &'a dyn Fn(u64, u64) -> Option<f64>,
}

/// What the moment finder reads, all in edited time but the words' loudness.
pub struct Inputs<'a> {
    /// Each recording's speech.
    pub speech: Vec<Speech<'a>>,
    /// Game loudness spikes: start and dB over the game's normal level.
    pub spikes: Vec<(u64, f32)>,
    /// Sudden quiet in the game sound.
    pub quiet: Vec<u64>,
    /// Keyboard and mouse bursts.
    pub bursts: Vec<(u64, u64)>,
}

/// The moments of `inputs`, with `model`'s punchlines when given. A failed AI pass leaves the
/// rest standing; its error comes back beside them.
pub fn find(
    inputs: &Inputs,
    model: Option<&mut dyn crate::ai::client::JsonModel>,
) -> (Vec<Moment>, Option<String>) {
    let mut signals = Vec::new();
    let mut lines = Vec::new();
    for speech in &inputs.speech {
        let lively = crate::lively::moments(speech.words, speech.level, usize::MAX);
        signals.extend(from_lines(&lively));
        signals.extend(from_events(speech.words));
        lines.extend(crate::lively::spoken_lines(speech.words));
    }
    lines.sort_by_key(|l| l.edited_us);
    signals.extend(from_spikes(&inputs.spikes));
    signals.extend(from_quiet(&inputs.quiet));
    let mut failed = None;
    if let Some(model) = model {
        match crate::ai::moments::find(model, lines) {
            Ok(found) => signals.extend(found),
            Err(e) => failed = Some(e),
        }
    }
    (combine(signals, &inputs.bursts), failed)
}

/// Where source time `us` of `clips`' media plays on the timeline, if it does.
pub fn on_timeline(clips: &[crate::sequence::Clip], us: u64) -> Option<u64> {
    clips
        .iter()
        .find_map(|c| c.timeline_range(us, us + 1).map(|(a, _)| a))
}

/// What `moments.json` holds.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Stored {
    /// The edit's times when they were found ([`stamp`]).
    pub stamp: String,
    pub revision: u64,
    pub moments: Vec<Moment>,
    /// The model of the AI pass, when one ran.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ai: Option<String>,
}

fn path(root: &Path) -> PathBuf {
    root.join(FILE)
}

/// The edit's times, in a word: every clip's place, source and speed. A cut changes it; a
/// zoom, a layout, a caption or a sound effect doesn't.
pub fn stamp(document: &crate::project::revision::EditDocument) -> String {
    // FNV-1a, so the stamp is the same on every build.
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    let mut eat = |bytes: &[u8]| {
        for b in bytes {
            hash ^= *b as u64;
            hash = hash.wrapping_mul(0x0100_0000_01b3);
        }
    };
    // Sound effects (the hype pass's own) move no time.
    let effect = |asset: &str| {
        document.asset(asset).is_some_and(|a| {
            !a.streams.is_empty()
                && a.streams
                    .iter()
                    .all(|s| s.role == crate::sequence::Role::Effects)
        })
    };
    for track in &document.sequence.tracks {
        if !track.clips.is_empty() && track.clips.iter().all(|c| effect(&c.asset)) {
            continue;
        }
        eat(track.id.as_bytes());
        for clip in track.clips.iter().filter(|c| !effect(&c.asset)) {
            eat(clip.asset.as_bytes());
            eat(clip.stream.as_bytes());
            for n in [clip.start_us, clip.in_us, clip.duration_us] {
                eat(&n.to_le_bytes());
            }
            eat(&clip.speed.to_le_bytes());
        }
    }
    format!("{hash:016x}")
}

/// Keeps `moments`, found on the edit whose [`stamp`] and revision are given.
pub fn save(
    root: &Path,
    stamp: String,
    revision: u64,
    moments: Vec<Moment>,
    ai: Option<String>,
) -> Result<Stored, String> {
    let stored = Stored {
        stamp,
        revision,
        moments,
        ai,
    };
    crate::files::save_json(&path(root), &stored)?;
    Ok(stored)
}

/// The moments found for the edit as it is now. Ones found before a cut are removed: their
/// times point at other footage now.
pub fn load(root: &Path, document: &crate::project::revision::EditDocument) -> Option<Stored> {
    let stored: Stored = crate::files::load_json(&path(root))?;
    if stored.stamp == stamp(document) {
        return Some(stored);
    }
    let _ = std::fs::remove_file(path(root));
    None
}

/// The status line: how many moments of each kind the edit has, when found.
pub fn status_line(stored: &Stored) -> String {
    let mut counts: Vec<String> = Vec::new();
    for kind in [
        Kind::Joke,
        Kind::Fail,
        Kind::Win,
        Kind::Shock,
        Kind::Reaction,
    ] {
        let n = stored
            .moments
            .iter()
            .filter(|m| m.kind == kind && !m.unsure)
            .count();
        if n > 0 {
            let s = if n == 1 { "" } else { "s" };
            counts.push(format!("{n} {}{s}", kind.label()));
        }
    }
    if counts.is_empty() {
        "Moments: none found in this edit (`more` `tool: moments`).".into()
    } else {
        format!(
            "Moments: {} found in this edit (`more` `tool: moments`).",
            counts.join(", ")
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const S: u64 = 1_000_000;

    fn line(at_s: f64, over: Option<f64>, phrase: Option<&'static str>) -> crate::lively::Moment {
        let at = (at_s * 1e6) as u64;
        crate::lively::Moment {
            from_word: "w-0".into(),
            to_word: "w-1".into(),
            edited_us: at,
            edited_end_us: at + 2 * S,
            text: "a line".into(),
            over_db: over,
            phrase,
            phrase_us: phrase.map(|_| at),
        }
    }

    #[test]
    fn a_reaction_phrase_names_its_kind() {
        assert_eq!(phrase_kind("we did it"), Kind::Win);
        assert_eq!(phrase_kind("τα καταφεραμε"), Kind::Win);
        assert_eq!(phrase_kind("oh no"), Kind::Fail);
        assert_eq!(phrase_kind("what the"), Kind::Shock);
    }

    /// 24 Dec, the GTA 6 edit: engines and lift doors were listed as strong as the explosion.
    /// HYP-1, 25 Dec: a line 4 dB up is him talking; it still backs a loud game sound.
    #[test]
    fn a_line_only_a_little_louder_is_no_moment_by_itself() {
        let line = |at: u64, db: f64, phrase: Option<&'static str>| crate::lively::Moment {
            from_word: "w-0".into(),
            to_word: "w-3".into(),
            edited_us: at,
            edited_end_us: at + 2_000_000,
            text: "This is the bar".into(),
            over_db: Some(db),
            phrase,
            phrase_us: None,
        };
        let signals = from_lines(&[
            line(10_000_000, 4.2, None),
            line(30_000_000, 5.0, None),
            line(50_000_000, 4.2, Some("wow")),
            line(70_000_000, 4.2, None),
        ]);
        let at = |spikes: &[(u64, f32)], bursts: &[(u64, u64)]| -> Vec<u64> {
            let mut all = signals.clone();
            all.extend(from_spikes(spikes));
            let found = combine(all, bursts);
            found.iter().map(|m| m.at_us / 1_000_000).collect()
        };
        assert_eq!(at(&[], &[]), [30, 50]);
        assert_eq!(at(&[(70_200_000, 15.0)], &[]), [30, 50, 70]);
        assert_eq!(at(&[], &[(10_000_000, 11_000_000)]), [10, 30, 50]);
    }

    #[test]
    fn a_game_sound_nothing_backs_is_unsure_and_weak() {
        // Alone; said "ουάου" 2 s after; 4 s after, too late; with key presses.
        let mut signals = from_spikes(&[
            (10 * S, 20.0),
            (30 * S, 20.0),
            (50 * S, 20.0),
            (70 * S, 20.0),
        ]);
        signals.extend(from_lines(&[
            line(32.0, None, Some("ουαου")),
            line(54.0, None, Some("ουαου")),
        ]));
        let found = combine(signals, &[(70 * S, 71 * S)]);
        let at = |s: u64| found.iter().find(|m| m.at_us == s * S).unwrap();
        assert!(at(10).unsure && at(50).unsure, "{found:?}");
        assert!(at(10).strength <= UNSURE_STRENGTH);
        assert!(!at(30).unsure && !at(70).unsure, "{found:?}");
        assert!(at(30).strength >= 0.9);
        assert!(!at(32).unsure && !at(54).unsure, "a reaction is a moment");
    }

    #[test]
    fn signals_that_agree_are_one_moment_with_the_exact_beat_and_more_strength() {
        let mut signals = from_lines(&[
            line(10.0, Some(10.0), None),
            line(40.0, None, Some("oh no")),
        ]);
        // A game spike 0.3 s after the loud line starts, one alone at 25 s.
        signals.extend(from_spikes(&[(10_300_000, 14.0), (25 * S, 9.0)]));
        // The AI calls the 40 s line a joke, landing at its end.
        signals.push(Signal {
            source: Source::Ai,
            at_us: 42 * S,
            from_us: 40 * S,
            to_us: 42 * S,
            line_us: Some(40 * S),
            kind: Some(Kind::Joke),
            strength: 0.7,
            why: "AI: joke".into(),
            text: "a line".into(),
        });
        let found = combine(signals, &[(9_800_000, 11 * S)]);
        assert_eq!(found.len(), 3, "{found:?}");
        assert_eq!(found[0].at_us, 10_300_000, "the spike's onset is the beat");
        assert_eq!(found[0].kind, Kind::Reaction);
        assert!(found[0].why.contains(&"inputs".to_string()));
        assert!(found[0].strength > 0.75, "{}", found[0].strength);
        assert_eq!((found[1].at_us, found[1].kind), (25 * S, Kind::Shock));
        assert_eq!((found[2].at_us, found[2].kind), (42 * S, Kind::Joke));
        assert_eq!(found[2].from_us, 40 * S);
    }

    #[test]
    fn stored_moments_go_when_a_cut_moves_the_edit() {
        let dir = tempfile::tempdir().unwrap();
        let mut document = crate::project::revision::EditDocument::default();
        let moment = combine(from_quiet(&[5 * S]), &[]);
        save(dir.path(), stamp(&document), 0, moment, None).unwrap();
        let stored = load(dir.path(), &document).unwrap();
        assert_eq!(stored.moments[0].kind, Kind::Fail);
        assert_eq!(
            status_line(&stored),
            "Moments: 1 fail found in this edit (`more` `tool: moments`)."
        );
        // A revision that changes no time keeps them.
        document.revision += 1;
        assert!(load(dir.path(), &document).is_some());
        document.sequence.tracks.push(
            serde_json::from_value(serde_json::json!({"id": "V9", "kind": "video", "clips": []}))
                .unwrap(),
        );
        assert!(load(dir.path(), &document).is_none());
        assert!(!dir.path().join(FILE).exists());
    }

    fn word(i: usize, text: &str, at_s: f64) -> crate::transcript::edit::TranscriptViewWord {
        let us = (at_s * 1e6) as u64;
        crate::transcript::edit::TranscriptViewWord {
            word: crate::transcript::TranscriptWord {
                id: format!("w-{i}"),
                text: text.into(),
                kind: crate::transcript::WordKind::Word,
                source_start_us: us,
                source_end_us: us + 300_000,
                confidence: None,
                speaker: None,
            },
            edited_start_us: Some(us),
            edited_end_us: Some(us + 300_000),
            caption_hidden: false,
            caption_break: false,
            caption_join: false,
        }
    }

    /// The acceptance test: a made-up 3 minute gameplay take with ten planted moments (four
    /// game spikes, two loud lines, a punchline only the AI can tell, laughter, sudden quiet
    /// and an "oh no"), the AI answered by a fake server. Every planted moment is found within
    /// 0.5 s, with no more than one extra a minute, and the AI pass goes in `spend.json`.
    #[test]
    fn a_made_up_gameplay_take_gives_every_planted_moment() {
        use crate::project::WaveformTrackContext;
        let dir = tempfile::tempdir().unwrap();
        const LEN_S: u64 = 180;
        let spikes_s = [20.0, 50.0, 95.0, 140.0];
        let quiet_s = 120.0;
        // The game sound: a steady bed, four short loud hits, and 6 s of silence at 2:00.
        let rate = 16_000u32;
        let samples: Vec<i16> = (0..rate as u64 * LEN_S)
            .map(|i| {
                let t = i as f64 / rate as f64;
                let amp = if spikes_s.iter().any(|s| (*s..s + 0.6).contains(&t)) {
                    20_000.0
                } else if (quiet_s..quiet_s + 6.0).contains(&t) {
                    0.0
                } else {
                    2_000.0
                };
                ((t * 180.0 * std::f64::consts::TAU).sin() * amp) as i16
            })
            .collect();
        let wav = crate::fixtures::generate_pcm16_wav(rate, 1, &samples);
        std::fs::create_dir_all(dir.path().join("audio")).unwrap();
        std::fs::write(dir.path().join("audio/game.wav"), &wav).unwrap();
        let end = LEN_S * S;
        let sound = WaveformTrackContext {
            root: dir.path().to_path_buf(),
            track_id: "game".into(),
            track_type: crate::project::TrackType::SystemAudio,
            segments: vec![crate::project::reader::SegmentSummary {
                track_id: "game".into(),
                relative_path: "audio/game.wav".into(),
                start_us: 0,
                end_us: end,
                size_bytes: wav.len() as u64,
                media_timescale: rate,
                media_start_value: 0,
                host_anchor_us: 0,
                is_keyframe_start: None,
                available: true,
            }],
            retained: vec![crate::project::RetainedInterval::recording(0, end)],
            edited_duration_us: end,
            muted: Vec::new(),
        };
        let scan = crate::project::silence::scan_game_sound(&sound).unwrap();
        // The game plays from 0, cut nowhere.
        let clip: crate::sequence::Clip = serde_json::from_value(serde_json::json!({
            "id": "c1", "asset": "a", "stream": "game", "startUs": 0, "inUs": 0,
            "durationUs": end
        }))
        .unwrap();
        let clips = [clip];
        // Commentary: a line of four words every 5 s from 0:02. Two are shouted, one is the
        // punchline, one says "oh no"; laughter at 1:47.
        let mut words = Vec::new();
        for k in 0..36 {
            let at = 2.0 + 5.0 * k as f64;
            let text = match k {
                12 => ["that's", "why", "I'm", "single."],
                32 => ["oh", "no,", "I", "died."],
                _ => ["this", "is", "a", "line."],
            };
            for (n, t) in text.iter().enumerate() {
                words.push(word(words.len(), t, at + 0.4 * n as f64));
            }
        }
        let mut laugh = word(words.len(), "[γελάει]", 107.0);
        laugh.word.kind = crate::transcript::WordKind::AudioEvent;
        words.push(laugh);
        words.sort_by_key(|w| w.edited_start_us);
        let level = |from: u64, _| {
            let loud = [32 * S, 77 * S]
                .iter()
                .any(|&a| (a..a + 2 * S).contains(&from));
            Some(if loud { 10.0 } else { 1.0 })
        };
        // Fast clicks around the 0:50 hit.
        let mut activity = crate::telemetry::activity::RecordingActivity::default();
        for n in 0..6 {
            activity.presses.push(crate::telemetry::activity::Press {
                t_us: 49_800_000 + n * 250_000,
                x: 0.5,
                y: 0.5,
                button: Some(1),
            });
        }
        let inputs = Inputs {
            speech: vec![Speech {
                words: &words,
                level: &level,
            }],
            spikes: scan
                .spikes
                .iter()
                .filter_map(|&(at, db)| Some((on_timeline(&clips, at)?, db)))
                .collect(),
            quiet: scan
                .quiet_drops
                .iter()
                .filter_map(|&at| on_timeline(&clips, at))
                .collect(),
            bursts: activity.action_bursts(),
        };
        // The AI calls line 12 a joke.
        let reply = serde_json::json!({
            "choices": [{ "message": { "content":
                "{\"moments\":[{\"line\":12,\"kind\":\"joke\",\"strength\":2}]}" } }],
            "usage": { "prompt_tokens": 700, "completion_tokens": 20, "cost": 0.0003 }
        })
        .to_string();
        let (url, server) = crate::ai::client::tests::fake_server(vec![(200, reply)]);
        let mut client = crate::ai::client::ChatClient::with_base_url(
            crate::ai::AiProvider::OpenRouter,
            url,
            "sk-test".into(),
            "m".into(),
        )
        .unwrap();
        let (found, failed) = find(&inputs, Some(&mut client));
        assert_eq!(failed, None);
        crate::spend::record_pass(dir.path(), "Moments", "OpenRouter", client.spent(), "");
        let request = &server.join().unwrap()[0];
        assert!(
            request.contains("[12] 1:02 that's why I'm single."),
            "{request}"
        );

        let planted: [(f64, Kind); 10] = [
            (20.0, Kind::Shock),
            (32.0, Kind::Reaction),
            (50.0, Kind::Shock),
            (63.5, Kind::Joke),
            (77.0, Kind::Reaction),
            (95.0, Kind::Shock),
            (107.0, Kind::Joke),
            (120.0, Kind::Fail),
            (140.0, Kind::Shock),
            (162.0, Kind::Fail),
        ];
        let mut matched = vec![false; found.len()];
        for (at_s, kind) in planted {
            let at = (at_s * 1e6) as u64;
            let hit = found
                .iter()
                .position(|m| m.at_us.abs_diff(at) <= 500_000)
                .unwrap_or_else(|| panic!("nothing at {at_s} s: {found:#?}"));
            assert_eq!(found[hit].kind, kind, "at {at_s} s: {:?}", found[hit]);
            matched[hit] = true;
        }
        let extra = matched.iter().filter(|m| !**m).count();
        assert!(
            extra as u64 <= LEN_S / 60,
            "{extra} extra in {LEN_S} s: {found:#?}"
        );
        let hit = found
            .iter()
            .find(|m| m.at_us.abs_diff(50 * S) <= 500_000)
            .unwrap();
        assert!(hit.why.contains(&"inputs".to_string()), "{hit:?}");
        let spent = crate::spend::load(dir.path());
        assert_eq!(spent.len(), 1);
        assert_eq!(spent[0].step, "Moments");
        assert_eq!(spent[0].cost_usd, Some(0.0003));
    }
}
