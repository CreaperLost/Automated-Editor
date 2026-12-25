//! Graphics of one clip only. A clip plays the video's graphics, and a graphic's words are the
//! graphic's, so a change for the clip goes on a copy that plays there: the video keeps its own.
use super::{require_handle, AppState};
use crate::graphics;
use crate::project::revision::EditDocument;
use crate::project::{OpenedProject, ProjectReader};
use crate::sequence::edit::SequenceEdit;
use crate::shorts::{Short, ShortEdit};
use serde_json::{Map, Value};
use std::collections::BTreeMap;

/// Clip `short_id` of `document`, with a timeline of its own to change.
fn own_timeline(document: &mut EditDocument, short_id: &str) -> Result<usize, String> {
    let i = document
        .shorts
        .iter()
        .position(|s| s.id == short_id)
        .ok_or("That clip no longer exists")?;
    if document.shorts[i].edit.is_none() {
        let sequence = crate::shorts::video_sequence(&document.shorts[i], document)?;
        let noise_mutes = document.noise_mutes.clone();
        document.shorts[i].edit = Some(ShortEdit {
            sequence,
            noise_mutes,
        });
    }
    Ok(i)
}

/// `next` with clip `i` playing copies of the graphics in `changes`, their variables changed.
/// Returns the copies' ids by the graphic they stand for.
fn on_copies(
    reader: &ProjectReader,
    next: &mut EditDocument,
    i: usize,
    changes: &BTreeMap<String, Map<String, Value>>,
) -> Result<BTreeMap<String, String>, String> {
    let root = reader.root();
    let mut made: BTreeMap<String, String> = BTreeMap::new();
    let done = (|| {
        for (id, variables) in changes {
            let from = graphics::folder(root, id);
            let mut source = graphics::read_source(&from)?;
            let declared = graphics::declarations(&from)?;
            source.variables = graphics::merge_variables(&declared, &source.variables, variables)?;
            // Not a version: "use" on the video's graphic must not change this one.
            source.version_of = None;
            source.note = None;
            let asset = graphics::create_from_folder(root, &from, None)?;
            made.insert(id.clone(), asset.id.clone());
            graphics::write_source(&graphics::folder(root, &asset.id), &source)?;
            next.assets.push(asset);
        }
        Ok(())
    })();
    if let Err(error) = done {
        forget(reader, &made);
        return Err(error);
    }
    if let Some(edit) = &mut next.shorts[i].edit {
        for clip in edit.sequence.tracks.iter_mut().flat_map(|t| &mut t.clips) {
            if let Some(copy) = made.get(&clip.asset) {
                clip.asset = copy.clone();
            }
        }
    }
    // A copy changed again: the one before plays nowhere now.
    let unused: Vec<String> = made
        .keys()
        .filter(|id| !graphics::versions::plays(next, id))
        .filter(|id| graphics::versions::family(next, root, id).len() == 1)
        .cloned()
        .collect();
    next.assets.retain(|a| !unused.contains(&a.id));
    Ok(made)
}

fn forget(reader: &ProjectReader, made: &BTreeMap<String, String>) {
    for id in made.values() {
        let _ = std::fs::remove_dir_all(graphics::folder(reader.root(), id));
    }
}

fn commit(
    state: &AppState,
    reader: &mut ProjectReader,
    expected_revision: u64,
    next: EditDocument,
    made: &BTreeMap<String, String>,
    label: String,
) -> Result<OpenedProject, String> {
    reader.name_next_step(label);
    let project = reader
        .commit_document(expected_revision, next)
        .inspect_err(|_| forget(reader, made))?;
    state
        .playback
        .lock()
        .apply_document(&reader.history().current)?;
    Ok(project)
}

/// Changes graphic `asset_id`'s variables in clip `short_id` only. Returns the id it plays there.
pub fn project_clip_graphic_set_impl(
    state: &AppState,
    project_handle: String,
    expected_revision: u64,
    short_id: String,
    asset_id: String,
    variables: Map<String, Value>,
) -> Result<(OpenedProject, String), String> {
    let _guard = state.command_lock.lock();
    let mut opened = state.opened_project.lock();
    let reader = opened.as_mut().ok_or("No opened project")?;
    require_handle(reader, &project_handle)?;
    let mut next = reader.document().clone();
    let i = own_timeline(&mut next, &short_id)?;
    require_played(&next.shorts[i], &asset_id)?;
    let changes = BTreeMap::from([(asset_id.clone(), variables)]);
    let made = on_copies(reader, &mut next, i, &changes)?;
    let label = format!("Change a graphic in \"{}\"", next.shorts[i].title);
    let project = commit(state, reader, expected_revision, next, &made, label)?;
    Ok((project, made[&asset_id].clone()))
}

fn require_played(short: &Short, asset_id: &str) -> Result<Vec<String>, String> {
    let clips: Vec<String> = short
        .edit
        .iter()
        .flat_map(|e| e.sequence.clips())
        .filter(|(_, c)| c.asset == asset_id)
        .map(|(_, c)| c.id.clone())
        .collect();
    if clips.is_empty() {
        return Err(format!(
            "Graphic {asset_id} does not play in \"{}\"",
            short.title
        ));
    }
    Ok(clips)
}

/// Takes graphic `asset_id` out of clip `short_id` only; the clip's length stays.
pub fn project_clip_graphic_remove_impl(
    state: &AppState,
    project_handle: String,
    expected_revision: u64,
    short_id: String,
    asset_id: String,
) -> Result<OpenedProject, String> {
    let clip_ids = {
        let opened = state.opened_project.lock();
        let reader = opened.as_ref().ok_or("No opened project")?;
        require_handle(reader, &project_handle)?;
        let mut document = reader.document().clone();
        let i = own_timeline(&mut document, &short_id)?;
        require_played(&document.shorts[i], &asset_id)?
    };
    super::project_sequence_edit_impl(
        state,
        project_handle,
        expected_revision,
        SequenceEdit::Delete {
            clip_ids,
            ripple: Some(false),
        },
        Some(short_id),
    )
}

/// A numbered label, "Μύθος #6" or "Myth #6": its words and its number.
fn numbered(value: &str) -> Option<(&str, u32)> {
    let (words, number) = value.trim().rsplit_once('#')?;
    let words = words.trim();
    (!words.is_empty() && words.chars().count() <= 20 && !words.contains('#'))
        .then(|| Some((words, number.parse().ok()?)))?
}

/// The new label of every numbered graphic of a clip, given as they play: the first number met
/// is 1, the next one 2, so a clip of myths 6, 2 and 5 counts 1, 2, 3.
fn in_order(played: &[(String, Map<String, Value>)]) -> BTreeMap<String, Map<String, Value>> {
    let mut seen: Vec<u32> = Vec::new();
    let mut changes: BTreeMap<String, Map<String, Value>> = BTreeMap::new();
    for (id, variables) in played {
        for (name, value) in variables {
            let Some((words, number)) = value.as_str().and_then(numbered) else {
                continue;
            };
            let at = seen.iter().position(|n| *n == number).unwrap_or_else(|| {
                seen.push(number);
                seen.len() - 1
            });
            let new = at as u32 + 1;
            if new != number {
                changes
                    .entry(id.clone())
                    .or_default()
                    .insert(name.clone(), Value::from(format!("{words} #{new}")));
            }
        }
    }
    changes
}

/// Numbers the myths of clip `short_id` 1, 2, 3 in the order it plays them, on copies. `None`
/// when they are already. Returns how many graphics changed.
pub fn project_clip_number_impl(
    state: &AppState,
    project_handle: String,
    expected_revision: u64,
    short_id: String,
) -> Result<Option<(OpenedProject, usize)>, String> {
    let _guard = state.command_lock.lock();
    let mut opened = state.opened_project.lock();
    let reader = opened.as_mut().ok_or("No opened project")?;
    require_handle(reader, &project_handle)?;
    let mut next = reader.document().clone();
    let i = own_timeline(&mut next, &short_id)?;
    let mut clips: Vec<(u64, String)> = next.shorts[i]
        .edit
        .iter()
        .flat_map(|e| e.sequence.clips())
        .filter(|(_, c)| next.asset(&c.asset).is_some_and(|a| a.is_graphic()))
        .map(|(_, c)| (c.start_us, c.asset.clone()))
        .collect();
    clips.sort();
    let played: Vec<(String, Map<String, Value>)> = clips
        .into_iter()
        .filter_map(|(_, id)| {
            let source = graphics::read_source(&graphics::folder(reader.root(), &id)).ok()?;
            Some((id, source.variables))
        })
        .collect();
    let changes = in_order(&played);
    if changes.is_empty() {
        return Ok(None);
    }
    let made = on_copies(reader, &mut next, i, &changes)?;
    let label = format!("Number the myths of \"{}\"", next.shorts[i].title);
    let project = commit(state, reader, expected_revision, next, &made, label)?;
    Ok(Some((project, made.len())))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn played(id: &str, variables: Value) -> (String, Map<String, Value>) {
        (id.into(), variables.as_object().unwrap().clone())
    }

    /// 24 Dec, George's clips: myths 6, 2 and 5 of the video kept those numbers.
    #[test]
    fn the_myths_of_a_clip_count_from_one() {
        let changes = in_order(&[
            played(
                "card6",
                json!({ "label": "Μύθος #6", "title": "Αν πέσεις" }),
            ),
            played(
                "verdict6",
                json!({ "label": "Μύθος #6", "result": "confirmed" }),
            ),
            played("card2", json!({ "label": "Myth #2" })),
            played("swoosh5", json!({ "title": "Μύθος #5" })),
            played("plain", json!({ "title": "Best of #GTA6", "value": 6 })),
        ]);
        assert_eq!(changes["card6"]["label"], "Μύθος #1");
        assert_eq!(changes["verdict6"]["label"], "Μύθος #1");
        assert_eq!(changes["swoosh5"]["title"], "Μύθος #3");
        // Myth 2 is the clip's second already, and other words are left alone.
        assert_eq!(changes.len(), 3, "{changes:?}");
        assert_eq!(changes["card6"].len(), 1);
        assert!(in_order(&[played("a", json!({ "label": "Myth #1" }))]).is_empty());
    }
}
