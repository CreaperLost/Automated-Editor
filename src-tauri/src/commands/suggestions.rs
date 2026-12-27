//! Settings › Suggestions (LOOP-1): changes to presets and styles learned from the user's
//! corrections across projects, each accepted or skipped by the user.
use super::AppState;
use crate::suggestions::{self, Ask, Kind, State, Suggestion, Suggestions};
use parking_lot::Mutex;
use serde::Serialize;
use std::path::PathBuf;

/// One writer of `suggestions.json` at a time (the window and an agent's calls).
static LOCK: Mutex<()> = Mutex::new(());

#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SuggestionsView {
    /// Oldest first.
    pub waiting: Vec<Suggestion>,
    /// Newest first.
    pub decided: Vec<Suggestion>,
    /// How many projects the app read (none on accepting or skipping).
    pub projects: usize,
    /// The open project, when accepting one changed it (it follows its preset or style).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub project: Option<crate::project::OpenedProject>,
}

fn view(all: &Suggestions, projects: usize) -> SuggestionsView {
    SuggestionsView {
        waiting: all.waiting().cloned().collect(),
        decided: all
            .list
            .iter()
            .rev()
            .filter(|s| s.state != State::Waiting)
            .cloned()
            .collect(),
        projects,
        project: None,
    }
}

/// The projects to learn from: Home's (with the `recent` ones kept elsewhere) and the one open.
pub fn project_roots(state: &AppState, recent: &[String]) -> Vec<PathBuf> {
    let mut roots: Vec<PathBuf> = super::home::home_videos_impl(recent.to_vec())
        .into_iter()
        .filter(|v| !v.missing)
        .map(|v| PathBuf::from(v.path))
        .collect();
    if let Some(open) = state.opened_project.lock().as_ref() {
        roots.push(open.root().to_path_buf());
    }
    roots
}

/// Reads the corrections of every project, adds the app's own suggestions (settings changed
/// the same way in several projects) and lists them all.
pub fn suggestions_impl(state: &AppState, recent: Vec<String>) -> Result<SuggestionsView, String> {
    Ok(refreshed(state, &recent)?.1)
}

/// The corrections across projects, and the suggestions with the app's own added.
pub fn refreshed(
    state: &AppState,
    recent: &[String],
) -> Result<(crate::corrections::Across, SuggestionsView), String> {
    let across = crate::corrections::across(&project_roots(state, recent));
    let _guard = LOCK.lock();
    let path = suggestions::file();
    let mut all = suggestions::load_in(&path);
    if all.add_repeated(&across.repeated()) > 0 {
        suggestions::save_in(&path, &all)?;
    }
    let view = view(&all, across.projects.len());
    Ok((across, view))
}

/// An agent's suggestion (`library` `op: suggest`); its id.
pub fn suggestion_add_impl(ask: Ask) -> Result<String, String> {
    let _guard = LOCK.lock();
    let path = suggestions::file();
    let mut all = suggestions::load_in(&path);
    let id = all.add(ask)?;
    suggestions::save_in(&path, &all)?;
    Ok(id)
}

/// The waiting suggestions, for the agent.
pub fn suggestions_text() -> String {
    suggestions::load_in(&suggestions::file()).text()
}

/// Makes suggestion `id`'s change: into its preset or style, app-wide (a built-in's goes into
/// a copy, which the open project follows if it followed the built-in).
pub fn suggestion_accept_impl(state: &AppState, id: String) -> Result<SuggestionsView, String> {
    let suggestion = {
        let _guard = LOCK.lock();
        let all = suggestions::load_in(&suggestions::file());
        let s = all.get(&id)?.clone();
        if s.state != State::Waiting {
            return Err(format!("{id} is already decided"));
        }
        s
    };
    let revision = || {
        let opened = state.opened_project.lock();
        opened.as_ref().map(|r| r.document().revision)
    };
    let before = revision();
    let saved_in = match suggestion.kind {
        Kind::Preset => {
            let patch = suggestions::preset_patch(&suggestion)?;
            super::preset::preset_patch_impl(state, &suggestion.name, &patch, None)?
                .0
                .name
        }
        Kind::Style => {
            let set = suggestion.set.as_ref().ok_or("It changes nothing")?;
            super::style::style_patch_impl(state, &suggestion.name, set, None)?
                .0
                .name
        }
    };
    let _guard = LOCK.lock();
    let path = suggestions::file();
    let mut all = suggestions::load_in(&path);
    all.accepted(&id, &saved_in)?;
    suggestions::save_in(&path, &all)?;
    let mut out = view(&all, 0);
    if revision() != before {
        let opened = state.opened_project.lock();
        out.project = opened.as_ref().map(|r| r.summary.clone());
    }
    Ok(out)
}

/// Leaves suggestion `id` out; the same change is never suggested again.
pub fn suggestion_skip_impl(id: String) -> Result<SuggestionsView, String> {
    let _guard = LOCK.lock();
    let path = suggestions::file();
    let mut all = suggestions::load_in(&path);
    all.skip(&id)?;
    suggestions::save_in(&path, &all)?;
    Ok(view(&all, 0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn an_accepted_suggestion_changes_its_preset_and_a_skipped_one_changes_nothing() {
        let state = AppState::new();
        let base = crate::preset::store::load("Tutorial").unwrap();
        crate::preset::store::save(&crate::preset::store::PresetInput {
            name: "Loop test".into(),
            previous: None,
            preset: base,
            method: String::new(),
            rules: String::new(),
        })
        .unwrap();
        let ask = |set: Option<serde_json::Value>, rule: Option<&str>| Ask {
            kind: Kind::Preset,
            name: "Loop test".into(),
            set,
            rule: rule.map(String::from),
            why: "Changed in two videos".into(),
            projects: vec!["Video A".into(), "Video B".into()],
            by: "claude-code".into(),
        };
        let words = suggestion_add_impl(ask(
            Some(json!({"values": {"captions": {"maxWords": 2}}})),
            None,
        ))
        .unwrap();
        let rule = suggestion_add_impl(ask(None, Some("Keep \"so\" at a sentence start"))).unwrap();
        let listed = suggestions_impl(&state, Vec::new()).unwrap();
        assert!(listed.waiting.iter().any(|s| s.id == words));
        let after = suggestion_accept_impl(&state, words.clone()).unwrap();
        let accepted = after.decided.iter().find(|s| s.id == words).unwrap();
        assert_eq!(accepted.saved_in.as_deref(), Some("Loop test"));
        let preset = crate::preset::store::load("Loop test").unwrap();
        assert_eq!(preset.values["captions"]["maxWords"], json!(2));
        assert!(suggestion_accept_impl(&state, words).is_err(), "only once");
        suggestion_skip_impl(rule.clone()).unwrap();
        assert!(!crate::preset::store::load("Loop test")
            .unwrap()
            .rules
            .contains("sentence start"));
        assert!(
            suggestion_add_impl(ask(None, Some("Keep \"so\" at a sentence start")))
                .unwrap_err()
                .contains("skipped")
        );
    }
}
