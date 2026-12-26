//! How often the agent may place a reaction (AUTO-4, piece 3): a preset's `choices.limits`,
//! kept by the app, never told to the agent as a rule. George picked this on 26 Dec: "a rule with
//! a number is code".
//!
//! - `stickerGapS`: the least time between two stickers (the `sticker` template).
//! - `zoomsPerMinute`: snap zooms and camera punches in any minute.
//! - `memesPerMinute`: meme clips in any minute.
//! - `freezeFrames: false`: no freeze frame, from the hype pass or the agent (GTA 6, George 23 Dec).
//!
//! A preset without one has no such limit (Tutorial). The user placing by hand is never limited.
use crate::project::revision::EditDocument;
use serde_json::Value;

const MINUTE_US: u64 = 60_000_000;

/// The limits of the preset `document` follows.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Limits {
    pub sticker_gap_us: Option<u64>,
    pub zooms_per_minute: Option<usize>,
    pub memes_per_minute: Option<usize>,
    /// `freezeFrames: false`: the picture never freezes.
    pub no_freezes: bool,
}

pub fn of(document: &EditDocument) -> Limits {
    from_choices(crate::preset::of(document).choices.get("limits"))
}

fn from_choices(limits: Option<&Value>) -> Limits {
    let number = |key: &str| {
        limits
            .and_then(|l| l.get(key))
            .and_then(Value::as_f64)
            .filter(|n| *n > 0.0)
    };
    Limits {
        sticker_gap_us: number("stickerGapS").map(|s| (s * 1e6) as u64),
        zooms_per_minute: number("zoomsPerMinute").map(|n| n.round() as usize),
        memes_per_minute: number("memesPerMinute").map(|n| n.round() as usize),
        no_freezes: limits
            .and_then(|l| l.get("freezeFrames"))
            .and_then(Value::as_bool)
            == Some(false),
    }
}

/// Whether one more at `at_us` keeps every minute that holds it to `per_minute`, with the others
/// at `others` (edited time).
pub fn room_in_a_minute(others: &[u64], at_us: u64, per_minute: usize) -> bool {
    // The fullest minute holding `at_us` starts at `at_us` or at one of the others before it.
    let starts = others
        .iter()
        .copied()
        .filter(|&t| t <= at_us && at_us - t < MINUTE_US)
        .chain([at_us]);
    starts
        .map(|start| {
            others
                .iter()
                .filter(|&&t| t >= start && t - start < MINUTE_US)
                .count()
        })
        .all(|n| n < per_minute)
}

/// Whether `at_us` is at least `gap_us` from each of `others`.
pub fn room_after_gap(others: &[u64], at_us: u64, gap_us: u64) -> bool {
    others.iter().all(|&t| t.abs_diff(at_us) >= gap_us)
}

/// Where the stickers start on the video's timeline.
pub fn stickers(document: &EditDocument, root: &std::path::Path) -> Vec<u64> {
    document
        .sequence
        .video_tracks()
        .flat_map(|t| &t.clips)
        .filter(|c| {
            document
                .asset(&c.asset)
                .filter(|a| a.is_graphic())
                .and_then(|a| {
                    crate::graphics::read_source(&crate::graphics::folder(root, &a.id)).ok()
                })
                .is_some_and(|s| s.template.as_deref() == Some("sticker"))
        })
        .map(|c| c.start_us)
        .collect()
}

/// Where snap zooms and camera punches start on the video's timeline.
pub fn zooms(document: &EditDocument) -> Vec<u64> {
    use crate::effects::EffectKind;
    document
        .effects
        .iter()
        .filter(|e| matches!(e.kind, EffectKind::SnapZoom | EffectKind::CamPunch))
        .filter_map(|e| crate::effects::edited_span(document, e).map(|(a, _)| a))
        .collect()
}

/// Where meme clips start on the video's timeline.
pub fn memes(document: &EditDocument) -> Vec<u64> {
    document
        .sequence
        .tracks
        .iter()
        .filter(|t| t.name == crate::meme_library::TRACK_NAME)
        .flat_map(|t| &t.clips)
        .map(|c| c.start_us)
        .collect()
}

/// The answer when one more would go over: what the limit is and how to change it.
pub fn refusal(what: &str, at_us: u64, rule: &str) -> String {
    format!(
        "Not placed: a {what} at {} would go over the preset's limit ({rule}). Pick another \
         moment, or the user changes the limit in Settings, Presets.",
        crate::check::clock(at_us)
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    const S: u64 = 1_000_000;

    #[test]
    fn a_minute_holds_no_more_than_asked_wherever_it_starts() {
        let others = [10 * S, 30 * S, 50 * S];
        // Three in 10-50 s: a fourth anywhere from 0 to 70 s makes four in some minute.
        assert!(!room_in_a_minute(&others, 40 * S, 3));
        assert!(!room_in_a_minute(&others, 69 * S, 3));
        assert!(room_in_a_minute(&others, 71 * S, 3));
        assert!(room_in_a_minute(&others, 40 * S, 4));
        assert!(room_in_a_minute(&[], 0, 1));
    }

    #[test]
    fn zooms_and_memes_are_found_on_the_edited_timeline() {
        use crate::effects::{EffectKind, ScreenEffect};
        let mut document =
            EditDocument::from_recording(crate::sequence::tests::recording("rec", 60 * S, &[]))
                .unwrap();
        let effect = |kind: EffectKind, at: u64| ScreenEffect {
            id: format!("e{at}"),
            kind,
            asset: Some("rec".into()),
            start_us: at,
            end_us: at + S,
            area: crate::effects::Area {
                x: 0.0,
                y: 0.0,
                w: 1.0,
                h: 1.0,
            },
            amount: None,
            graphic: None,
            hype: None,
        };
        document.effects = vec![
            effect(EffectKind::SnapZoom, 5 * S),
            effect(EffectKind::CamPunch, 9 * S),
            effect(EffectKind::Shake, 12 * S),
        ];
        let mut found = zooms(&document);
        found.sort();
        assert_eq!(found, [5 * S, 9 * S]);
        assert!(memes(&document).is_empty());
        assert!(!room_in_a_minute(&found, 30 * S, 2));
    }

    #[test]
    fn a_gap_is_kept_both_ways_and_missing_limits_are_none() {
        assert!(!room_after_gap(&[20 * S], 25 * S, 10 * S));
        assert!(!room_after_gap(&[20 * S], 15 * S, 10 * S));
        assert!(room_after_gap(&[20 * S], 30 * S, 10 * S));
        assert_eq!(from_choices(None), Limits::default());
        let set =
            serde_json::json!({ "stickerGapS": 10, "zoomsPerMinute": 6, "memesPerMinute": 0 });
        assert_eq!(
            from_choices(Some(&set)),
            Limits {
                sticker_gap_us: Some(10 * S),
                zooms_per_minute: Some(6),
                memes_per_minute: None,
                no_freezes: false,
            }
        );
        let frozen = serde_json::json!({ "freezeFrames": false });
        assert!(from_choices(Some(&frozen)).no_freezes);
        let on = serde_json::json!({ "freezeFrames": true });
        assert!(!from_choices(Some(&on)).no_freezes);
    }
}
