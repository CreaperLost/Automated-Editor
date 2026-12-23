//! Flashes and twitches (CHK-3), notes only:
//! - the camera or screen showing for under half a second between two whole-frame graphics;
//! - a zoom out followed at once by a zoom in on nearly the same place.
//!
//! An effect placed over the flash (a hit, a glitch) is there on purpose, so it is left alone.
use super::{clock, seconds, Builder, Fix, Kind, Severity};
use crate::effects::EffectKind;
use crate::project::revision::EditDocument;
use crate::sequence::edit::{Edge, SequenceEdit};
use std::path::Path;

/// The picture showing for less than this between two graphics is a flash.
const FLASH_MAX_US: u64 = 500_000;
/// A zoom that starts again this soon after the last one ended is a twitch.
const TWITCH_MAX_US: u64 = 2_000_000;
/// How far apart two zooms' centres can be, across or down, and still be the same place.
const SAME_PLACE: f64 = 0.12;
/// How different two zooms' sizes can be and still be the same view.
const SAME_SCALE: f64 = 1.35;

pub(super) fn find(out: &mut Builder, root: &Path, document: &EditDocument) {
    flashes(out, root, document);
    twitches(out, document);
}

/// Where high-energy effects play, in edited time.
fn effect_ranges(document: &EditDocument) -> Vec<(u64, u64)> {
    document
        .effects
        .iter()
        .filter(|e| {
            matches!(
                e.kind,
                EffectKind::SnapZoom
                    | EffectKind::Shake
                    | EffectKind::Flash
                    | EffectKind::Freeze
                    | EffectKind::Tint
                    | EffectKind::CamPunch
                    | EffectKind::BackdropFlash
                    | EffectKind::Verdict
                    | EffectKind::FailFace
                    | EffectKind::ClearIn
            )
        })
        .filter_map(|e| {
            let clock = document.picture_clock(e.asset.as_deref()?);
            clock.edited_span_of(e.start_us, e.end_us)
        })
        .collect()
}

fn flashes(out: &mut Builder, root: &Path, document: &EditDocument) {
    let ranges = crate::graphics::render::whole_frame_ranges(root, document);
    let effects = effect_ranges(document);
    for pair in ranges.windows(2) {
        let (from, to) = (pair[0].1, pair[1].0);
        if to - from >= FLASH_MAX_US || effects.iter().any(|&(a, b)| a < to && from < b) {
            continue;
        }
        let finding = out.push(
            Kind::PictureFlash,
            Severity::Info,
            "The picture flashes between two graphics".into(),
            format!(
                "It shows for {} at {}, too short to read as a return to it. Hold the first \
                 graphic until the second one starts.",
                seconds(to - from),
                clock(from)
            ),
        );
        finding.at(from, to);
        if let Some(clip_id) = holdable(root, document, from, to) {
            finding.fix(
                "Hold the first graphic",
                Fix::HoldClip {
                    clip_id,
                    end_us: to,
                },
            );
        }
    }
}

/// The edit that makes a clip play until `end_us` without moving anything else.
pub(crate) fn hold_edit(clip_id: String, end_us: u64) -> SequenceEdit {
    SequenceEdit::TrimClip {
        clip_id,
        edge: Edge::End,
        to_us: end_us,
        ripple: Some(false),
    }
}

/// The graphic that ends at `from`, when it can play on until `to`.
fn holdable(root: &Path, document: &EditDocument, from: u64, to: u64) -> Option<String> {
    let id = document
        .sequence
        .video_tracks()
        .filter(|t| !t.hidden)
        .flat_map(|t| &t.clips)
        .find(|c| {
            c.end_us() == from
                && document.asset(&c.asset).is_some_and(|a| a.is_graphic())
                && crate::graphics::folder(root, &c.asset).exists()
        })?
        .id
        .clone();
    let edit = hold_edit(id.clone(), to);
    let (held, _) =
        crate::sequence::edit::apply(&document.sequence, &document.assets, &edit).ok()?;
    let (_, clip) = held.clip(&id)?;
    (clip.end_us() == to).then_some(id)
}

fn twitches(out: &mut Builder, document: &EditDocument) {
    let mut zooms: Vec<_> = document
        .zooms_with_ranges()
        .into_iter()
        .filter(|z| !z.edited_ranges.is_empty())
        .collect();
    zooms.sort_by_key(|z| z.edited_ranges[0].start_us);
    for pair in zooms.windows(2) {
        let (first, next) = (&pair[0], &pair[1]);
        let from = first.edited_ranges[first.edited_ranges.len() - 1].end_us;
        let to = next.edited_ranges[0].start_us;
        let scale = first.scale.max(next.scale) / first.scale.min(next.scale).max(0.01);
        // Zooms that touch are one move; the camera never pulls back between them.
        if to <= from
            || to - from >= TWITCH_MAX_US
            || first.media != next.media
            || (first.center_x - next.center_x).abs() > SAME_PLACE
            || (first.center_y - next.center_y).abs() > SAME_PLACE
            || scale > SAME_SCALE
        {
            continue;
        }
        out.push(
            Kind::ZoomTwitch,
            Severity::Info,
            "Zooms out and straight back in".into(),
            format!(
                "The zoom ends at {} and starts again {} later on nearly the same place. One \
                 zoom over both reads calmer: remove them and create it from {} to {}.",
                clock(from),
                seconds(to - from),
                clock(first.edited_ranges[0].start_us),
                clock(next.edited_ranges[next.edited_ranges.len() - 1].end_us)
            ),
        )
        .at(from, to);
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{document, S};
    use super::super::{run, CheckReport, Finding};
    use super::*;
    use crate::zoom::{ZoomKeyframe, ZoomOrigin, ZoomSource};

    const MS: u64 = 1_000;

    fn of(report: &CheckReport, kind: Kind) -> Vec<&Finding> {
        report.findings.iter().filter(|f| f.kind == kind).collect()
    }

    /// Two whole-frame cards, the second starting `gap` after the first ends at 7 s.
    fn two_cards(root: &Path, gap: u64) -> EditDocument {
        let mut doc = document(60);
        for (at, length) in [(5 * S, 2 * S), (7 * S + gap, 3 * S)] {
            let asset =
                crate::graphics::create(root, "title", None, &serde_json::Map::new()).unwrap();
            let edit = SequenceEdit::OnNewTrack {
                track_kind: crate::sequence::TrackKind::Video,
                edit: Box::new(SequenceEdit::PlaceAsset {
                    asset_id: asset.id.clone(),
                    at_us: at,
                    track_id: None,
                    streams: Vec::new(),
                    range: Some(crate::sequence::SourceRange {
                        start_us: 0,
                        end_us: length,
                    }),
                }),
            };
            doc.assets.push(asset);
            doc.sequence = crate::sequence::edit::apply(&doc.sequence, &doc.assets, &edit)
                .unwrap()
                .0;
        }
        doc
    }

    #[test]
    fn a_flash_between_two_cards_is_noted_and_held_away() {
        let dir = tempfile::tempdir().unwrap();
        let mut doc = two_cards(dir.path(), 300 * MS);
        let report = run(dir.path(), &doc, &[]);
        let found = of(&report, Kind::PictureFlash);
        assert_eq!(found.len(), 1, "{:?}", report.findings);
        assert_eq!(found[0].severity, Severity::Info);
        assert_eq!(
            (found[0].start_us, found[0].end_us),
            (Some(7 * S), Some(7 * S + 300 * MS))
        );
        let Some(Fix::HoldClip { clip_id, end_us }) = found[0].fix.clone() else {
            panic!("no fix: {:?}", found[0]);
        };
        let before = doc.sequence.duration_us();
        doc.sequence = crate::sequence::edit::apply(
            &doc.sequence,
            &doc.assets,
            &hold_edit(clip_id.clone(), end_us),
        )
        .unwrap()
        .0;
        assert_eq!(
            doc.sequence.clip(&clip_id).unwrap().1.end_us(),
            7 * S + 300 * MS
        );
        assert_eq!(doc.sequence.duration_us(), before, "nothing else moved");
        assert!(of(&run(dir.path(), &doc, &[]), Kind::PictureFlash).is_empty());
    }

    #[test]
    fn a_real_return_to_the_camera_and_cards_that_touch_are_fine() {
        let dir = tempfile::tempdir().unwrap();
        for gap in [0, S] {
            let doc = two_cards(dir.path(), gap);
            assert!(of(&run(dir.path(), &doc, &[]), Kind::PictureFlash).is_empty());
        }
    }

    #[test]
    fn an_effect_over_the_flash_is_there_on_purpose() {
        let dir = tempfile::tempdir().unwrap();
        let mut doc = two_cards(dir.path(), 300 * MS);
        let effect = |start: u64| {
            serde_json::from_value(serde_json::json!({
                "id": "e1", "kind": "flash", "asset": "rec",
                "startUs": start, "endUs": start + 200 * MS
            }))
            .unwrap()
        };
        doc.effects = vec![effect(7 * S + 50 * MS)];
        assert!(of(&run(dir.path(), &doc, &[]), Kind::PictureFlash).is_empty());
        doc.effects = vec![effect(20 * S)];
        assert_eq!(of(&run(dir.path(), &doc, &[]), Kind::PictureFlash).len(), 1);
    }

    fn zoom(id: &str, start_s: f64, end_s: f64, x: f64) -> ZoomKeyframe {
        ZoomKeyframe {
            id: id.into(),
            source_start_us: (start_s * 1e6) as u64,
            source_end_us: (end_s * 1e6) as u64,
            center_x: x,
            center_y: 0.4,
            scale: 1.6,
            transition_us: 300 * MS,
            origin: ZoomOrigin::Click,
            contributing_event_seqs: Vec::new(),
            source: ZoomSource::Manual,
            edited_ranges: Vec::new(),
            media: None,
            fixed: false,
        }
    }

    #[test]
    fn a_zoom_out_and_straight_back_in_is_noted() {
        let dir = tempfile::tempdir().unwrap();
        let twitches = |next: ZoomKeyframe| {
            let mut doc = document(60);
            doc.zooms = vec![zoom("z1", 5.0, 9.0, 0.3), next];
            let report = run(dir.path(), &doc, &[]);
            of(&report, Kind::ZoomTwitch)
                .iter()
                .map(|f| (f.start_us.unwrap(), f.end_us.unwrap()))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            twitches(zoom("z2", 10.0, 14.0, 0.35)),
            vec![(9 * S, 10 * S)]
        );
        // Another subject, a longer rest, and one move that carries on are all fine.
        assert!(twitches(zoom("z2", 10.0, 14.0, 0.8)).is_empty());
        assert!(twitches(zoom("z2", 11.5, 15.0, 0.35)).is_empty());
        assert!(twitches(zoom("z2", 9.0, 14.0, 0.35)).is_empty());
    }

    #[test]
    fn a_zoom_in_and_out_within_a_second_is_flagged() {
        let dir = tempfile::tempdir().unwrap();
        let mut doc = document(60);
        doc.zooms = vec![zoom("z1", 5.0, 5.9, 0.3)];
        assert_eq!(of(&run(dir.path(), &doc, &[]), Kind::ZoomTooShort).len(), 1);
        doc.zooms = vec![zoom("z1", 5.0, 6.5, 0.3)];
        assert!(of(&run(dir.path(), &doc, &[]), Kind::ZoomTooShort).is_empty());
    }
}
