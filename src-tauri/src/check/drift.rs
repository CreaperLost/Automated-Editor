//! Shorts that drift from the video (DRIFT-1). A short or clip edited on its own keeps its own
//! timeline, so words cut from the video later still play in it. Its check says how many, with
//! one fix that cuts them there too; the video's check names each short that has some.
use super::{speech_transcripts, Builder, Finding, Fix, Kind, Severity};
use crate::project::revision::EditDocument;
use crate::shorts::Short;
use crate::transcript::WordKind;
use crate::zoom::EditedRange;
use std::path::Path;

/// Words of the video's voice that play in `short` (its timeline, `short_document`) but no
/// longer in the video: their stretches on the short's timeline, a run of them as one, and how
/// many words there are.
fn cut_words_still_played(
    root: &Path,
    base: &EditDocument,
    short: &Short,
    short_document: &EditDocument,
) -> (Vec<EditedRange>, usize) {
    // Following the video, or playing a take's voice: nothing to drift.
    if short.edit.is_none() || short.take.is_some() {
        return (Vec::new(), 0);
    }
    let mut count = 0;
    // Every word the short plays, on its timeline: (start, end, its clip, cut from the video).
    // Pieces gathered out of the video's order put them out of the source's order.
    let mut plays: Vec<(u64, u64, usize, bool)> = Vec::new();
    for (transcript, video) in speech_transcripts(root, base) {
        let Ok(own) = short_document.transcript_clock(&transcript.track_id) else {
            continue;
        };
        for word in transcript.words.iter().filter(|w| w.kind == WordKind::Word) {
            let Some((clip, start_us, end_us)) =
                own.edited_span_in_clip(word.source_start_us, word.source_end_us)
            else {
                continue;
            };
            let mid = word.source_start_us + (word.source_end_us - word.source_start_us) / 2;
            let cut = video.source_to_edited_us(mid).is_none();
            count += usize::from(cut);
            plays.push((start_us, end_us, clip, cut));
        }
    }
    plays.sort_by_key(|&(a, b, ..)| (a, b));
    // A run of cut words in one clip, no kept word between, is one cut; a run never reaches
    // across clips, so a piece with no words between them stays.
    let mut ranges: Vec<EditedRange> = Vec::new();
    let mut run: Option<usize> = None;
    for (start_us, end_us, clip, cut) in plays {
        if !cut {
            run = None;
            continue;
        }
        match ranges.last_mut() {
            Some(last) if run == Some(clip) => last.end_us = last.end_us.max(end_us),
            _ => ranges.push(EditedRange { start_us, end_us }),
        }
        run = Some(clip);
    }
    (ranges, count)
}

fn words(n: usize) -> String {
    match n {
        1 => "1 word".into(),
        n => format!("{n} words"),
    }
}

/// The finding for a short's own check, with its fix, when words cut from the video still play
/// in it.
pub fn of_short(
    root: &Path,
    base: &EditDocument,
    short: &Short,
    short_document: &EditDocument,
) -> Option<Finding> {
    let (ranges, count) = cut_words_still_played(root, base, short, short_document);
    let first = ranges.first()?;
    let mut finding = Finding::new(
        Kind::ShortDrift,
        Severity::Warning,
        format!("{} you cut from the video still play here", words(count)),
        format!(
            "This short has its own edit, so cuts made in the video since don't reach it. The \
             first is at {}. Cut them here too, or keep them if they belong in the short.",
            super::clock(first.start_us)
        ),
    );
    finding.at(first.start_us, first.end_us).fix(
        match count {
            1 => "Cut it here too".to_string(),
            _ => "Cut them here too".to_string(),
        },
        Fix::CutRanges { ranges },
    );
    Some(finding)
}

/// The video's check: one note naming each short or clip that still plays words cut from it.
pub(super) fn notes(out: &mut Builder, root: &Path, document: &EditDocument) {
    let mut drifted = Vec::new();
    for short in document.shorts.iter().filter(|s| s.edit.is_some()) {
        let Ok(timeline) = crate::shorts::short_timeline(document, short) else {
            continue;
        };
        let (_, count) = cut_words_still_played(root, document, short, &timeline);
        if count > 0 {
            drifted.push(format!("\"{}\" ({})", short.title, words(count)));
        }
    }
    if drifted.is_empty() {
        return;
    }
    out.push(
        Kind::ShortDrift,
        Severity::Info,
        "Shorts still play words cut from the video".into(),
        format!(
            "{}. Check each one to cut them there too.",
            drifted.join(", ")
        ),
    );
}

#[cfg(test)]
mod tests {
    use super::super::tests::{document, save_words, S};
    use super::super::{run, with_clip_fixes, Fix, Kind};
    use crate::sequence::edit::SequenceEdit;
    use crate::zoom::EditedRange;

    fn cut(document: &mut crate::project::revision::EditDocument, start_us: u64, end_us: u64) {
        let edit = SequenceEdit::DeleteRange {
            ranges: vec![EditedRange { start_us, end_us }],
            ripple: Some(true),
        };
        document.sequence =
            crate::sequence::edit::apply(&document.sequence, &document.assets, &edit)
                .unwrap()
                .0;
    }

    fn short(id: &str, start: u64, end: u64) -> crate::shorts::Short {
        serde_json::from_value(serde_json::json!({
            "id": id,
            "title": format!("Short {id}"),
            "sourceStartUs": start,
            "sourceEndUs": end,
        }))
        .unwrap()
    }

    #[test]
    fn words_cut_from_the_video_after_a_short_got_its_own_edit_are_named_and_cut_there() {
        let dir = tempfile::tempdir().unwrap();
        save_words(
            dir.path(),
            // In milliseconds.
            &[
                ("open", 1_000, 1_400),
                ("the", 2_000, 2_300),
                ("green", 2_400, 2_800),
                ("button", 3_000, 3_500),
                ("now.", 5_000, 5_400),
            ],
        );
        let mut video = document(20);
        // One short follows the video, one has its own edit from before the cut.
        video.shorts = vec![short("a", 0, 10 * S), short("b", 0, 10 * S)];
        video.shorts[1].edit = Some(crate::shorts::ShortEdit {
            sequence: crate::shorts::video_sequence(&video.shorts[1], &video).unwrap(),
            ..Default::default()
        });
        // "the green" and "button" go from the video.
        cut(&mut video, 2 * S, 4 * S);

        let note: Vec<_> = run(dir.path(), &video, &[])
            .findings
            .into_iter()
            .filter(|f| f.kind == Kind::ShortDrift)
            .collect();
        assert_eq!(note.len(), 1, "{note:#?}");
        assert!(
            note[0].detail.starts_with("\"Short b\" (3 words)"),
            "{}",
            note[0].detail
        );

        let followed = crate::shorts::short_document(&video, &video.shorts[0], false).unwrap();
        assert!(super::of_short(dir.path(), &video, &video.shorts[0], &followed).is_none());

        let own = crate::shorts::short_document(&video, &video.shorts[1], false).unwrap();
        let found = super::of_short(dir.path(), &video, &video.shorts[1], &own).unwrap();
        assert_eq!(
            found.title,
            "3 words you cut from the video still play here"
        );
        let Some(Fix::CutRanges { ranges }) = found.fix.clone() else {
            panic!("no fix: {found:?}");
        };
        // "the green button" is one run: no kept word between them.
        assert_eq!(
            ranges,
            vec![EditedRange {
                start_us: 2 * S,
                end_us: 3 * S + 500_000
            }]
        );
        // The short's check keeps the fix: it is on the short's own timeline.
        let report = super::super::with_frames(run(dir.path(), &own, &[]), vec![found]);
        let report = with_clip_fixes(report, true);
        assert!(report
            .findings
            .iter()
            .any(|f| f.kind == Kind::ShortDrift && f.fix.is_some()));

        // Cut there, the short matches the video again.
        let mut fixed = video.clone();
        let edit = SequenceEdit::DeleteRange {
            ranges,
            ripple: Some(true),
        };
        let own_edit = fixed.shorts[1].edit.as_mut().unwrap();
        own_edit.sequence = crate::sequence::edit::apply(&own_edit.sequence, &fixed.assets, &edit)
            .unwrap()
            .0;
        let own = crate::shorts::short_document(&fixed, &fixed.shorts[1], false).unwrap();
        assert!(super::of_short(dir.path(), &fixed, &fixed.shorts[1], &own).is_none());
    }

    /// 31 Dec: a gathered clip plays its pieces out of the video's order. The finding points
    /// at the first word on the short, not the first in the video.
    #[test]
    fn words_of_pieces_out_of_order_are_found_in_the_short_s_order() {
        let dir = tempfile::tempdir().unwrap();
        save_words(
            dir.path(),
            &[
                ("open", 1_000, 1_400),
                ("the", 2_000, 2_300),
                ("menu.", 3_000, 3_500),
                ("now", 5_000, 5_400),
                ("saved", 8_000, 8_300),
                ("it.", 8_400, 8_800),
            ],
        );
        let mut video = document(20);
        video.shorts = vec![short("a", 0, 10 * S)];
        let assets = video.assets.clone();
        let apply = |sequence: crate::sequence::Sequence, edit: SequenceEdit| {
            crate::sequence::edit::apply(&sequence, &assets, &edit)
                .unwrap()
                .0
        };
        // Its own edit plays 4-10 s first, then 0-4 s.
        let mut sequence = crate::shorts::video_sequence(&video.shorts[0], &video).unwrap();
        sequence = apply(
            sequence,
            SequenceEdit::Split {
                at_us: 4 * S,
                clip_ids: Vec::new(),
            },
        );
        let first: Vec<String> = sequence
            .video_tracks()
            .chain(sequence.audio_tracks())
            .flat_map(|t| &t.clips)
            .filter(|c| c.start_us == 0)
            .map(|c| c.id.clone())
            .collect();
        sequence = apply(
            sequence,
            SequenceEdit::Duplicate {
                clip_ids: first.clone(),
                at_us: Some(10 * S),
            },
        );
        sequence = apply(
            sequence,
            SequenceEdit::Delete {
                clip_ids: first,
                ripple: Some(true),
            },
        );
        assert_eq!(sequence.duration_us(), 10 * S);
        video.shorts[0].edit = Some(crate::shorts::ShortEdit {
            sequence,
            ..Default::default()
        });
        // "open" and "saved it." go from the video.
        cut(&mut video, 7_900_000, 9 * S);
        cut(&mut video, 900_000, 1_500_000);

        let own = crate::shorts::short_document(&video, &video.shorts[0], false).unwrap();
        let found = super::of_short(dir.path(), &video, &video.shorts[0], &own).unwrap();
        assert_eq!(
            found.title,
            "3 words you cut from the video still play here"
        );
        assert!(
            found.detail.contains("The first is at 0:04.0"),
            "{}",
            found.detail
        );
        assert_eq!(found.start_us, Some(4 * S));
        let Some(Fix::CutRanges { ranges }) = found.fix.clone() else {
            panic!("no fix: {found:?}");
        };
        let at = |start_us: u64, end_us: u64| EditedRange { start_us, end_us };
        // "saved it." is one run; "open" plays later on the short.
        assert_eq!(ranges, vec![at(4 * S, 4_800_000), at(7 * S, 7_400_000)]);
    }
}
