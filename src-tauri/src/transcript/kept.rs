//! A mark set by word (a chapter, a part of the video, a graphic) when an earlier cut took that
//! word out: it moves to the next word the edit keeps, so nobody has to look the word up again.
use super::{Transcript, WordKind};
use crate::timeline::TimelineMapper;

/// Where a mark on a word lands in the edit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Kept {
    /// The word in the transcript's list.
    pub index: usize,
    /// Where it starts and ends in the edit.
    pub start_us: u64,
    pub end_us: u64,
    /// The word asked for was cut; this is the next one.
    pub moved: bool,
    /// No sentence ends between the word asked for and this one.
    pub same_sentence: bool,
}

/// Greek asks with ";".
pub fn ends_sentence(word: &str) -> bool {
    word.trim_end()
        .ends_with(['.', '?', '!', ';', '\u{2026}', '\u{037e}'])
}

/// Word `id` where the edit plays it, else the next spoken word that is kept, in the order the
/// words were said; `None` when nothing is kept after it.
pub fn next_kept(
    transcript: &Transcript,
    clock: &TimelineMapper,
    id: &str,
) -> Result<Option<Kept>, String> {
    let asked = transcript
        .words
        .iter()
        .position(|w| w.id == id)
        .ok_or_else(|| format!("No word {id} in the transcript of {}", transcript.track_id))?;
    let from = transcript.words[asked].source_start_us;
    let mut order: Vec<usize> = (0..transcript.words.len())
        .filter(|&i| {
            let w = &transcript.words[i];
            i == asked || (w.kind == WordKind::Word && (w.source_start_us, i) > (from, asked))
        })
        .collect();
    order.sort_by_key(|&i| (i != asked, transcript.words[i].source_start_us, i));
    let mut same_sentence = true;
    for index in order {
        let word = &transcript.words[index];
        if let Some(start_us) = clock.source_to_edited_us(word.source_start_us) {
            let end_us = clock
                .source_to_edited_us(word.source_end_us.saturating_sub(1))
                .map_or(start_us + 1, |end| end + 1)
                .max(start_us + 1);
            return Ok(Some(Kept {
                index,
                start_us,
                end_us,
                moved: index != asked,
                same_sentence,
            }));
        }
        same_sentence &= !ends_sentence(&word.text);
    }
    Ok(None)
}
