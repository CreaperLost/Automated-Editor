//! What a cut made stale (AUTO-4, candidate 8). Cuts already go round graphics and let short
//! sound effects play out (`sequence::edit`), and a chapter or part set on a cut word moves to
//! the next kept one ([`crate::transcript::kept`]). What is left is the video's parts: their
//! pieces are timed from where the parts start, end and are answered, so after a call that cut,
//! the app sends the list it keeps again, in the same undo step, and the answer says what moved.
use crate::parts::{Anchor, AnswerInput, PartInput, VideoPart};
use crate::project::revision::EditDocument;

/// Two lengths this close are the same.
const SAME_US: u64 = 40_000;

/// Whether the edit got shorter between `before` and `after`: something was cut.
pub fn cut(before: &EditDocument, after: &EditDocument) -> bool {
    after.duration_us() + SAME_US <= before.duration_us()
}

/// Where `anchor` plays, or, when it was cut, where the next kept moment of its media plays.
pub fn edited_or_next(document: &EditDocument, anchor: &Anchor) -> Option<u64> {
    let clock = document.asset_clock(&anchor.media);
    clock.source_to_edited_us(anchor.source_us).or_else(|| {
        clock
            .intervals()
            .iter()
            .filter(|i| i.is_recording() && i.start_us >= anchor.source_us)
            .min_by_key(|i| i.start_us)
            .and_then(|i| clock.source_to_edited_us(i.start_us))
    })
}

/// The list of parts `document` keeps, as the agent would send it now; a part whose start
/// is gone with nothing kept after it is left out.
pub fn parts_now(document: &EditDocument) -> Vec<PartInput> {
    let one = |part: &VideoPart| -> Option<PartInput> {
        Some(PartInput {
            kind: part.kind,
            number: Some(part.number),
            title: part.title.clone(),
            at_us: edited_or_next(document, &part.at)?,
            said_us: part.said.as_ref().and_then(|s| edited_or_next(document, s)),
            answers: part
                .answers
                .iter()
                .filter_map(|a| {
                    Some(AnswerInput {
                        at_us: edited_or_next(document, &a.at)?,
                        is_true: a.is_true,
                        quick: a.quick,
                    })
                })
                .collect(),
        })
    };
    document.parts.iter().filter_map(one).collect()
}

/// The answer's line once the parts were placed again: how many pieces moved.
pub fn parts_line(placed: &crate::commands::parts::PartsPlaced) -> Option<String> {
    let moved = placed
        .parts
        .iter()
        .flat_map(|p| &p.pieces)
        .filter(|p| !p.kept)
        .count();
    (moved > 0).then(|| {
        format!(
            "After the cut the app placed the video's parts again: {moved} {} moved to fit.",
            if moved == 1 { "piece" } else { "pieces" }
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sequence::edit::SequenceEdit;
    use crate::zoom::EditedRange;

    const S: u64 = 1_000_000;

    #[test]
    fn a_part_on_a_cut_moment_moves_to_the_next_kept_one() {
        let mut doc =
            EditDocument::from_recording(crate::sequence::tests::recording("rec", 60 * S, &[]))
                .unwrap();
        let at = |us| Anchor::at(&doc, us).unwrap();
        doc.parts = vec![VideoPart {
            id: "p1".into(),
            kind: crate::parts::PartKind::Myth,
            number: 1,
            title: "Fly a plane".into(),
            at: at(10 * S),
            said: None,
            answers: vec![crate::parts::Answer {
                at: at(30 * S),
                is_true: false,
                quick: false,
            }],
            placed: Vec::new(),
        }];
        let before = doc.clone();
        let edit = SequenceEdit::DeleteRange {
            ranges: vec![EditedRange {
                start_us: 8 * S,
                end_us: 12 * S,
            }],
            ripple: Some(true),
        };
        doc.sequence = crate::sequence::edit::apply(&doc.sequence, &doc.assets, &edit)
            .unwrap()
            .0;
        assert!(cut(&before, &doc));
        let list = parts_now(&doc);
        // Its start went with the cut: it starts where the edit goes on; the answer moves up.
        assert_eq!(list[0].at_us, 8 * S);
        assert_eq!(list[0].answers[0].at_us, 26 * S);
        assert!(!cut(&doc, &doc));
    }
}
