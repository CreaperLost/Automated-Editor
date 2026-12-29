//! Presets from the editor and agents: the list, the open project's preset and what it changed
//! from it, following another (one undo step), taking changes back, and saving presets
//! (app-wide), from the project's settings or as written.
use super::require_handle;
use crate::commands::AppState;
use crate::preset::{self, store, PresetView};
use crate::project::OpenedProject;
use serde::Serialize;
use serde_json::{Map, Value};

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PresetsView {
    pub presets: Vec<PresetView>,
    /// The open project's preset and the presets its new shorts and clips start from, if a
    /// project is open.
    pub project_preset: Option<String>,
    pub shorts_preset: Option<String>,
    pub clips_preset: Option<String>,
    /// What the open project changed from its preset, by part, as a merge patch (what is always
    /// the project's own left out).
    pub changes: Map<String, Value>,
    /// How many values that is.
    pub changed: usize,
    /// The preset's value of every setting, by part, to put one back.
    pub inherited: Map<String, Value>,
    /// The look a short starts from in its preset: `shorts` (made from a take, the shorts
    /// preset's) and `clips` (cut from the video, the clips preset's), so a short's settings
    /// can show what it changed from its preset and take one back. Its hand framing and
    /// graphic places are its own and left out.
    pub short_looks: Map<String, Value>,
    pub folder: String,
    /// The user's presets whose built-in changed since they were copied from it, by name
    /// (ORG-2).
    pub newer: std::collections::BTreeMap<String, store::Newer>,
    /// Presets removed, the newest first; each can be brought back.
    pub removed: Vec<crate::style::removed::Removed>,
}

/// A preset's short look without what is always a short's own.
fn short_look(name: &str) -> Value {
    let layout = store::resolve(name).short_layout();
    let mut look = serde_json::to_value(&layout).unwrap_or_default();
    if let Value::Object(map) = &mut look {
        map.remove("cameraClips");
        map.remove("graphicSlots");
        // Written only when on; listed always, so a short that turned it on shows it.
        map.insert("pushIns".into(), Value::Bool(layout.push_ins));
    }
    look
}

pub fn presets_impl(
    state: &AppState,
    project_handle: Option<String>,
) -> Result<PresetsView, String> {
    let (project_preset, shorts_preset, clips_preset, changes, changed, inherited, short_looks) =
        match project_handle {
            Some(handle) => {
                let opened = state.opened_project.lock();
                let reader = opened.as_ref().ok_or("No opened project")?;
                require_handle(reader, &handle)?;
                let document = reader.document();
                let mut changes = preset::changes(document);
                preset::strip_not_chosen(document, &mut changes);
                (
                    Some(preset::of(document).name),
                    Some(preset::store::resolve(&document.shorts_preset).name),
                    Some(preset::store::resolve(&document.clips_preset).name),
                    changes,
                    preset::changed_count(document),
                    preset::of(document).inherited(),
                    Map::from_iter([
                        ("shorts".to_string(), short_look(&document.shorts_preset)),
                        ("clips".to_string(), short_look(&document.clips_preset)),
                    ]),
                )
            }
            None => (None, None, None, Map::new(), 0, Map::new(), Map::new()),
        };
    // Made before a preset of the user's own is saved, so "Open the presets folder" has one.
    let _ = std::fs::create_dir_all(store::dir());
    let presets = store::list();
    let newer = presets
        .iter()
        .filter(|p| !preset::is_builtin(&p.name))
        .filter_map(|p| store::newer(&p.name).map(|n| (p.name.clone(), n)))
        .collect();
    Ok(PresetsView {
        presets: presets.iter().map(preset::view).collect(),
        project_preset,
        shorts_preset,
        clips_preset,
        changes,
        changed,
        inherited,
        short_looks,
        folder: store::dir().display().to_string(),
        newer,
        removed: store::removed(),
    })
}

/// Commits `next` as one undo step and redraws.
fn commit(
    state: &AppState,
    project_handle: &str,
    expected_revision: u64,
    edit: impl FnOnce(
        &crate::project::revision::EditDocument,
    ) -> Result<crate::project::revision::EditDocument, String>,
) -> Result<OpenedProject, String> {
    let _guard = state.command_lock.lock();
    let mut opened = state.opened_project.lock();
    let reader = opened.as_mut().ok_or("No opened project")?;
    require_handle(reader, project_handle)?;
    let next = edit(reader.document())?;
    if &next == reader.document() {
        return Ok(reader.view_or_summary(None));
    }
    next.validate()?;
    let project = reader.commit_document(expected_revision, next)?;
    state
        .playback
        .lock()
        .apply_document(&reader.history().current)?;
    Ok(project)
}

/// What a preset is picked for: the video itself, or the new shorts or clips made from it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum PresetTarget {
    #[default]
    Video,
    /// New shorts made from a take.
    Shorts,
    /// New clips cut from the video.
    Clips,
}

/// The project follows preset `name` (or its new shorts or clips start from it), one undo
/// step: what it changed stays changed. Following another preset also dresses it in that
/// preset's style when it still wears its old preset's.
pub fn project_preset_set_impl(
    state: &AppState,
    project_handle: String,
    expected_revision: u64,
    name: String,
    target: PresetTarget,
) -> Result<OpenedProject, String> {
    let preset = store::load(&name)?;
    commit(state, &project_handle, expected_revision, |document| {
        match target {
            PresetTarget::Video => {}
            PresetTarget::Shorts | PresetTarget::Clips => {
                let mut next = document.clone();
                if target == PresetTarget::Shorts {
                    next.shorts_preset = preset.name.clone();
                } else {
                    next.clips_preset = preset.name.clone();
                }
                return Ok(next);
            }
        }
        let old = preset::of(document);
        let mut next = preset::switch(document, &preset.name)?;
        next.preset = preset.name.clone();
        if document.style == old.style && !preset.style.is_empty() {
            next.style = crate::style::store::load(&preset.style)
                .map(|s| s.name)
                .unwrap_or_else(|_| document.style.clone());
        }
        Ok(next)
    })
}

/// Sets what the project's cleanup passes start from, one undo step.
pub fn project_cleanup_set_impl(
    state: &AppState,
    project_handle: String,
    expected_revision: u64,
    cleanup: preset::settings::CleanupSettings,
) -> Result<OpenedProject, String> {
    cleanup.validate()?;
    commit(state, &project_handle, expected_revision, |document| {
        let mut next = document.clone();
        next.cleanup = cleanup;
        Ok(next)
    })
}

/// Sets what the project's Export dialog starts with, one undo step. `confirmed`: the user has
/// said what the video's resolution and frame rate are (`project::format`).
pub fn project_export_set_impl(
    state: &AppState,
    project_handle: String,
    expected_revision: u64,
    export: preset::settings::ExportPreferences,
    confirmed: bool,
) -> Result<OpenedProject, String> {
    export.validate()?;
    commit(state, &project_handle, expected_revision, |document| {
        let mut next = document.clone();
        next.export = export;
        if confirmed {
            crate::project::format::confirm(&mut next);
        }
        Ok(next)
    })
}

/// Renames the user's preset `name` to `to`; projects that follow it keep following it (their
/// old name for it leads to it, see `preset::store`).
pub fn preset_rename_impl(
    _state: &AppState,
    name: String,
    to: String,
) -> Result<PresetView, String> {
    let current = store::load(&name)?;
    if preset::is_builtin(&current.name) {
        return Err(format!("{} is built in and keeps its name", current.name));
    }
    let saved = store::save(&store::PresetInput {
        name: to.trim().to_string(),
        previous: Some(current.name.clone()),
        method: current.method.clone(),
        rules: current.rules.clone(),
        preset: current.clone(),
    })?;
    Ok(preset::view(&saved))
}

/// Takes the project's changes back to its preset's values (what is always its own stays):
/// all of them, a `part` (`captions`, `layout`...), or one `field` of it. One undo step.
pub fn project_preset_reset_impl(
    state: &AppState,
    project_handle: String,
    expected_revision: u64,
    part: Option<String>,
    field: Option<String>,
) -> Result<OpenedProject, String> {
    commit(
        state,
        &project_handle,
        expected_revision,
        |document| match (part.as_deref(), field.as_deref()) {
            (Some(part), Some(field)) => {
                let inherited = preset::of(document).inherited();
                let mut value = serde_json::to_value(document).map_err(|e| e.to_string())?;
                let was = inherited
                    .get(part)
                    .and_then(|p| p.get(field))
                    .cloned()
                    .unwrap_or(Value::Null);
                let slot = value
                    .get_mut(part)
                    .and_then(Value::as_object_mut)
                    .ok_or_else(|| format!("No part {part}"))?;
                if was.is_null() {
                    slot.remove(field);
                } else {
                    slot.insert(field.to_string(), was);
                }
                serde_json::from_value(value).map_err(|e| e.to_string())
            }
            (part, _) => preset::reset(document, part),
        },
    )
}

/// Saves the open project's settings into a preset: its own (`name` absent; a built-in can't
/// change) or a new one called `name`, which the project then follows. The project's changes
/// become the preset's values, so it has none left.
pub fn preset_save_from_project_impl(
    state: &AppState,
    project_handle: String,
    expected_revision: u64,
    name: Option<String>,
    workflow: Option<preset::workflow::Workflow>,
) -> Result<OpenedProject, String> {
    let (current, values, style, project_name) = {
        let opened = state.opened_project.lock();
        let reader = opened.as_ref().ok_or("No opened project")?;
        require_handle(reader, &project_handle)?;
        let document = reader.document();
        (
            preset::of(document),
            preset::captured(document),
            document.style.clone(),
            reader.summary.name.clone(),
        )
    };
    let target = match name.as_deref().map(str::trim).filter(|n| !n.is_empty()) {
        Some(name) => name.to_string(),
        None if preset::is_builtin(&current.name) => {
            return Err(format!(
                "{} is built in and never changes: save as a new preset",
                current.name
            ))
        }
        None => current.name.clone(),
    };
    let fresh = target != current.name;
    let mut next = current.clone();
    next.values = values;
    if fresh {
        next.style = style;
    }
    if let Some(workflow) = workflow {
        workflow.apply_to(&mut next, &project_name);
    }
    store::save(&store::PresetInput {
        name: target.clone(),
        previous: (!fresh).then(|| current.name.clone()),
        method: current.method.clone(),
        rules: current.rules.clone(),
        preset: next,
    })?;
    if fresh {
        store::record_copy(&target, &current.name)?;
    }
    commit(state, &project_handle, expected_revision, |document| {
        let mut next = preset::switch(document, &target)?;
        next.preset = target.clone();
        // The values are the preset's now: nothing is changed here any more.
        preset::reset(&next, None)
    })
}

/// Saves a preset as written (the editor's method and rules editor, agents' choices). Projects
/// following it follow the new values; the open one redraws. `from`: the preset a new one is
/// a copy of, so it can say later when its built-in is newer.
pub fn preset_save_impl(
    state: &AppState,
    input: store::PresetInput,
    from: Option<String>,
) -> Result<PresetView, String> {
    let before = changes_before(state, input.previous.as_deref().unwrap_or(&input.name));
    let saved = store::save(&input)?;
    if let (None, Some(from)) = (&input.previous, from) {
        store::record_copy(&saved.name, &from)?;
    }
    follow(state, before);
    Ok(preset::view(&saved))
}

/// What taking a built-in's changes did.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TakenView {
    pub preset: PresetView,
    /// The parts taken, in plain words.
    pub taken: Vec<String>,
}

/// Takes into the user's preset `name` what its built-in changed since it was copied (ORG-2):
/// `parts` by name, or every changed part the preset didn't change itself. A new version, so
/// it can be restored; projects following it follow, the open one redraws.
pub fn preset_take_builtin_impl(
    state: &AppState,
    name: String,
    parts: Option<Vec<String>>,
) -> Result<TakenView, String> {
    let before = changes_before(state, &name);
    let (saved, taken) = store::take_builtin(&name, parts.as_deref())?;
    follow(state, before);
    Ok(TakenView {
        preset: preset::view(&saved),
        taken,
    })
}

/// Brings a removed preset back (ORG-2). A project that followed it follows it again.
pub fn preset_bring_back_impl(state: &AppState, id: String) -> Result<PresetView, String> {
    let removed = store::removed().into_iter().find(|r| r.id == id);
    // The open project still names it (or an old name that led to it), read against Tutorial
    // meanwhile.
    let before = {
        let opened = state.opened_project.lock();
        opened.as_ref().and_then(|reader| {
            let document = reader.document();
            removed
                .as_ref()
                .is_some_and(|r| names_it(r, &document.preset))
                .then(|| preset::stored(document).ok())?
        })
    };
    let back = store::bring_back(&id)?;
    follow(state, before);
    Ok(preset::view(&back))
}

/// Whether a project that stores preset name `stored` followed removed preset `removed`: its
/// name, or one of the old names that led to it.
fn names_it(removed: &crate::style::removed::Removed, stored: &str) -> bool {
    let stored = stored.trim();
    removed.name.eq_ignore_ascii_case(stored)
        || removed
            .renames
            .keys()
            .any(|old| old.eq_ignore_ascii_case(stored))
}

/// Makes an earlier version of preset `name` the current one, as a new version. Projects
/// following it follow; the open one redraws.
pub fn preset_restore_impl(
    state: &AppState,
    name: String,
    version: u32,
) -> Result<PresetView, String> {
    let before = changes_before(state, &name);
    let restored = store::restore(&name, version)?;
    follow(state, before);
    Ok(preset::view(&restored))
}

pub fn preset_remove_impl(state: &AppState, name: String) -> Result<(), String> {
    let before = changes_before(state, &name);
    store::remove(&name)?;
    follow(state, before);
    Ok(())
}

/// The open project as stored (its changes from its preset), when it follows preset `name`:
/// taken before that preset changes, so the project then follows the new values.
fn changes_before(state: &AppState, name: &str) -> Option<Value> {
    let opened = state.opened_project.lock();
    let reader = opened.as_ref()?;
    preset::of(reader.document())
        .name
        .eq_ignore_ascii_case(name.trim())
        .then(|| preset::stored(reader.document()).ok())?
}

/// The open project read again from `stored` against its preset as it is now: values it never
/// changed follow the preset (one undo step when anything changed).
fn follow(state: &AppState, stored: Option<Value>) {
    let Some(stored) = stored else { return };
    let mut opened = state.opened_project.lock();
    let Some(reader) = opened.as_mut() else {
        return;
    };
    let Ok(next) = preset::read(stored) else {
        return;
    };
    if &next != reader.document() && next.validate().is_ok() {
        let revision = reader.document().revision;
        if reader.commit_document(revision, next).is_ok() {
            let _ = state
                .playback
                .lock()
                .apply_document(&reader.history().current);
        }
    }
}

/// Changes preset `name` by a JSON merge patch over what `library` shows of it (`values`,
/// `short`, `choices`, `description`, `style`, `method`, `rules`). A built-in is never changed:
/// the change goes into a copy, `save_as` or "My <name>", which the open project follows if it
/// followed the built-in.
pub fn preset_patch_impl(
    state: &AppState,
    name: &str,
    patch: &Value,
    save_as: Option<&str>,
) -> Result<(PresetView, Option<String>), String> {
    let current = store::load(name)?;
    let mut value = serde_json::to_value(&current).map_err(|e| e.to_string())?;
    value["method"] = Value::String(current.method.clone());
    value["rules"] = Value::String(current.rules.clone());
    preset::merge(&mut value, patch);
    let method = value["method"].as_str().unwrap_or_default().to_string();
    let rules = value["rules"].as_str().unwrap_or_default().to_string();
    if let Some(choices) = value.get_mut("choices").and_then(Value::as_object_mut) {
        crate::mcp::skill::forget_review(choices);
    }
    let next: preset::Preset =
        serde_json::from_value(value).map_err(|e| format!("Not a preset: {e}"))?;
    let copy = match save_as.map(str::trim).filter(|t| !t.is_empty()) {
        Some(target) if target != current.name => Some(target.to_string()),
        _ if preset::is_builtin(&current.name) => {
            let taken: Vec<String> = store::list()
                .into_iter()
                .map(|p| p.name.to_lowercase())
                .collect();
            let base = format!("My {}", current.name.to_lowercase());
            Some(crate::ids::free_name(&base, |name| {
                taken.contains(&name.to_lowercase())
            }))
        }
        _ => None,
    };
    let target = copy.clone().unwrap_or_else(|| current.name.clone());
    let before = changes_before(state, &current.name).filter(|_| copy.is_none());
    let saved = store::save(&store::PresetInput {
        name: target.clone(),
        previous: copy.is_none().then(|| current.name.clone()),
        preset: next,
        method,
        rules,
    })?;
    if copy.is_some() {
        store::record_copy(&target, &current.name)?;
    }
    follow(state, before);
    // The open project follows the copy of the preset it followed.
    if copy.is_some() {
        let open = {
            let opened = state.opened_project.lock();
            opened.as_ref().map(|r| {
                (
                    r.summary.project_handle.clone(),
                    r.document().revision,
                    preset::of(r.document())
                        .name
                        .eq_ignore_ascii_case(&current.name),
                )
            })
        };
        if let Some((handle, revision, true)) = open {
            project_preset_set_impl(state, handle, revision, target.clone(), PresetTarget::Video)?;
        }
    }
    Ok((preset::view(&saved), copy))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A project that stored an old name of a removed preset follows it again when it comes
    /// back, so the open one redraws.
    #[test]
    fn a_removed_preset_is_named_by_its_old_names_too() {
        let removed = crate::style::removed::Removed {
            id: "x".into(),
            name: "Racing long".into(),
            removed_at: String::new(),
            renames: [("racing".to_string(), "Racing long".to_string())].into(),
        };
        assert!(names_it(&removed, "racing long"));
        assert!(names_it(&removed, "Racing"));
        assert!(!names_it(&removed, "Tutorial"));
    }

    #[test]
    fn the_view_gives_the_look_new_shorts_and_clips_start_from() {
        let dir = tempfile::tempdir().unwrap();
        let state = AppState::new();
        let folder = crate::project::folder::create_project_folder(dir.path(), "P", None).unwrap();
        let opened =
            super::super::open_project_impl(&state, folder.to_string_lossy().into()).unwrap();
        let view = presets_impl(&state, Some(opened.project_handle)).unwrap();
        for kind in ["shorts", "clips"] {
            let look = view.short_looks[kind].as_object().unwrap();
            let name = if kind == "shorts" {
                view.shorts_preset.as_deref().unwrap()
            } else {
                view.clips_preset.as_deref().unwrap()
            };
            let mut expected = serde_json::to_value(store::resolve(name).short_layout()).unwrap();
            let expected = expected.as_object_mut().unwrap();
            expected.remove("cameraClips");
            expected.remove("graphicSlots");
            expected.insert("pushIns".into(), Value::Bool(false));
            assert_eq!(look, expected, "{kind}");
            assert!(look.contains_key("captionSpot"));
        }
        assert!(presets_impl(&state, None).unwrap().short_looks.is_empty());
    }
}
