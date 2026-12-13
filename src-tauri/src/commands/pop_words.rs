//! Pop words' commands (HYP-4): add some at moments of the edit, or remove some. Each change
//! is one undo step.
use super::{mutate_opened, AppState};
use crate::captions::pop::{self, PopWord, MAX_POP_WORDS};
use crate::project::OpenedProject;

/// Adds `add` (text, edited time) and removes the pop words with ids in `remove`.
pub fn project_pop_words_edit_impl(
    state: &AppState,
    project_handle: String,
    expected_revision: u64,
    add: Vec<(String, u64)>,
    remove: Vec<String>,
) -> Result<OpenedProject, String> {
    mutate_opened(state, project_handle, |reader| {
        let mut next = reader.document().clone();
        for id in &remove {
            let count = next.pop_words.len();
            next.pop_words.retain(|w| &w.id != id);
            if next.pop_words.len() == count {
                return Err(format!("No pop word {id}"));
            }
        }
        let asset = next
            .clock_asset(None)
            .ok_or("Pop words need a recording on the timeline")?
            .to_string();
        let clock = next.asset_clock(&asset);
        let mut serial = next
            .pop_words
            .iter()
            .filter_map(|w| w.id.strip_prefix("pop-")?.parse::<u64>().ok())
            .max()
            .unwrap_or(0);
        for (text, at) in add {
            let text = pop::cleaned(&text)?;
            let source_us = clock
                .edited_to_source_us(at)
                .ok_or_else(|| format!("Nothing of the recording plays at {at} us"))?;
            serial += 1;
            next.pop_words.push(PopWord {
                id: format!("pop-{serial}"),
                text,
                source_us,
                media: Some(asset.clone()),
            });
        }
        if next.pop_words.len() > MAX_POP_WORDS {
            return Err(format!("A video has {MAX_POP_WORDS} pop words at most"));
        }
        next.pop_words.sort_by_key(|w| w.source_us);
        reader.name_next_step("Change pop words".into());
        reader.commit_document(expected_revision, next)
    })
}
