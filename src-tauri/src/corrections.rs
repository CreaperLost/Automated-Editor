//! What the user did with the agent's work on this project (LOOP-1), from the records the app
//! already keeps: proposal decisions, item by item, the agent's actions the user undid, and the
//! user's own steps after the agent's (time put back, graphics rewritten, zooms or layouts
//! changed). Only counted and shown: nothing here changes a method, style or template. The
//! agent offers a rule from a pattern (`library` `kind: preset` `op: propose_rule`) and the user
//! accepts it, or not, in the Agent panel.
use crate::project::history::{Author, History, Step};
use crate::proposals::{Batch, Change, ItemState, Proposals, Status};
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Example words kept per kind of rejected cut.
const EXAMPLES: usize = 3;

/// Counts by kind of what the user did.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Corrections {
    /// Cut kind → (accepted, rejected, a few rejected texts).
    pub cuts: BTreeMap<String, (usize, usize, Vec<String>)>,
    /// Timeline-edit batches the user rejected or undid, with their reasons.
    pub edits_turned_down: Vec<String>,
    /// The app's actions the agent ran that were undone, by action.
    pub actions_undone: BTreeMap<String, usize>,
    /// The user's own steps after the agent's, by what they changed.
    pub user_steps: BTreeMap<String, usize>,
    /// Of those, ones that put time back (a cut restored).
    pub time_put_back: Vec<String>,
}

fn kind_name<T: serde::Serialize>(kind: &T) -> String {
    serde_json::to_value(kind)
        .ok()
        .and_then(|v| v.as_str().map(String::from))
        .unwrap_or_else(|| "cut".into())
}

/// What a user step changed, for counting: its label without numbers.
fn step_kind(step: &Step) -> String {
    if !step.files.is_empty() {
        return "graphic files".into();
    }
    let label = step.label.trim();
    if label.starts_with("Added ") && label.ends_with(" s") {
        return "time put back".into();
    }
    if label.starts_with("Cut ") && label.ends_with(" s") {
        return "time cut".into();
    }
    label
        .split(|c: char| c.is_ascii_digit())
        .next()
        .unwrap_or(label)
        .trim()
        .trim_end_matches([',', ':'])
        .to_string()
}

/// Gathers the corrections from `proposals` and the undo history's `steps`, oldest first.
pub fn gather(proposals: &Proposals, steps: &[(&Step, bool)]) -> Corrections {
    let mut out = Corrections::default();
    for batch in &proposals.batches {
        gather_batch(&mut out, batch);
    }
    // The user's own steps once an agent has worked here, and still in the edit.
    let mut agent_seen = false;
    for (step, undone) in steps {
        if step.by == Author::Agent {
            agent_seen = true;
            continue;
        }
        if !agent_seen || *undone || step.undoes_run.is_some() {
            continue;
        }
        let kind = step_kind(step);
        if kind.is_empty() {
            continue;
        }
        if kind == "time put back" {
            out.time_put_back.push(step.label.clone());
        }
        *out.user_steps.entry(kind).or_default() += 1;
    }
    out
}

fn gather_batch(out: &mut Corrections, batch: &Batch) {
    match &batch.change {
        Change::Cuts { items, .. } => {
            for item in items {
                let entry = out.cuts.entry(kind_name(&item.kind)).or_default();
                match item.state {
                    ItemState::Accepted => entry.0 += 1,
                    ItemState::Rejected => {
                        entry.1 += 1;
                        if entry.2.len() < EXAMPLES {
                            entry.2.push(item.text.chars().take(60).collect());
                        }
                    }
                    ItemState::Pending => {}
                }
            }
        }
        Change::Edits { .. } | Change::Hype { .. }
            if matches!(batch.status, Status::Rejected | Status::Undone) =>
        {
            out.edits_turned_down
                .push(batch.reason.chars().take(120).collect());
        }
        Change::Action { action } if batch.status == Status::Undone => {
            *out.actions_undone.entry(action.clone()).or_default() += 1;
        }
        _ => {}
    }
}

impl Corrections {
    pub fn is_empty(&self) -> bool {
        self.cuts.values().all(|c| c.1 == 0)
            && self.edits_turned_down.is_empty()
            && self.actions_undone.is_empty()
            && self.user_steps.is_empty()
    }

    /// The report the agent reads.
    pub fn text(&self) -> String {
        if self.is_empty() {
            return "No corrections yet: the user hasn't turned down or redone any of the \
                    agent's work here."
                .into();
        }
        let mut lines =
            vec!["What the user did with the agent's work on this project:".to_string()];
        for (kind, (accepted, rejected, examples)) in &self.cuts {
            if *rejected == 0 && *accepted == 0 {
                continue;
            }
            let mut line = format!("- {kind} cuts: {accepted} accepted, {rejected} rejected");
            if !examples.is_empty() {
                line.push_str(&format!(
                    " (rejected: {})",
                    examples
                        .iter()
                        .map(|e| format!("\"{e}\""))
                        .collect::<Vec<_>>()
                        .join(", ")
                ));
            }
            lines.push(line);
        }
        for reason in &self.edits_turned_down {
            lines.push(format!("- timeline edits turned down: {reason}"));
        }
        for (action, n) in &self.actions_undone {
            lines.push(format!("- the agent's {action} undone {n}x"));
        }
        if !self.user_steps.is_empty() {
            let mut steps: Vec<(&String, &usize)> = self.user_steps.iter().collect();
            steps.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
            lines.push(format!(
                "- the user's own changes since: {}",
                steps
                    .iter()
                    .map(|(k, n)| format!("{k} {n}x"))
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        }
        if !self.time_put_back.is_empty() {
            lines.push(format!(
                "- time put back: {}",
                self.time_put_back.join(", ")
            ));
        }
        lines.push(
            "The same correction twice is a rule to offer: `library` `kind: preset` \
             `op: propose_rule` (their words, the example). The user accepts it; one rejection \
             is not a rule."
                .into(),
        );
        lines.join("\n")
    }
}

/// A pattern counts once it shows in this many projects; one project is one video's taste.
pub const MIN_PROJECTS: usize = 2;

/// One project's corrections, read while it is closed, with the preset and style it uses and
/// the settings it changed from its preset.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ProjectCorrections {
    pub name: String,
    pub preset: String,
    pub style: String,
    pub found: Corrections,
    /// `presetChanges` without what is always the project's own: part → changed fields.
    pub changes: Map<String, Value>,
}

/// What `project.json` says of the preset and style (only these are read).
#[derive(serde::Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct Picked {
    preset: String,
    style: String,
    preset_changes: Map<String, Value>,
}

/// The corrections of the project in `root`; `None` when the folder holds no project. Reads
/// only: the project may be closed, and nothing in it is written.
pub fn read(root: &Path) -> Option<ProjectCorrections> {
    let file = crate::project::folder::load_project_file(root)
        .ok()
        .flatten()?;
    let picked: Picked = crate::files::load_json(&root.join("project.json")).unwrap_or_default();
    let proposals = crate::proposals::load(root).unwrap_or_default();
    let history = History::read(root);
    let mut steps = history.recent_steps(500);
    steps.reverse();
    // What the user changed: what the app set from the recordings (a Mac's Dock left whole,
    // the footage's size and rate) is not a change, and is never learned as one.
    let changes = match crate::project::revision::load_edit_document(root) {
        Ok(Some(document)) => {
            let mut changes = crate::preset::changes(&document);
            crate::preset::strip_not_chosen(&document, &mut changes);
            crate::project::format::strip_recorded(&document, &mut changes);
            changes
        }
        _ => {
            let mut changes = picked.preset_changes;
            crate::preset::strip_own(&mut changes);
            changes
        }
    };
    Some(ProjectCorrections {
        name: file.name,
        preset: picked.preset,
        style: picked.style,
        found: gather(&proposals, &steps),
        changes,
    })
}

/// The corrections of every project in `roots` that holds one, each once.
pub fn across(roots: &[PathBuf]) -> Across {
    let mut seen = std::collections::HashSet::new();
    Across {
        projects: roots
            .iter()
            .filter(|root| seen.insert(dunce::canonicalize(root).unwrap_or((*root).clone())))
            .filter_map(|root| read(root))
            .collect(),
    }
}

/// The corrections of many projects, to find what repeats (LOOP-1).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Across {
    pub projects: Vec<ProjectCorrections>,
}

/// A setting changed the same way in several projects of one preset: a change to offer it.
#[derive(Clone, Debug, PartialEq)]
pub struct Repeated {
    pub preset: String,
    /// From the preset's part down to the field (`captions`, `maxWordsPerLine`).
    pub path: Vec<String>,
    pub value: Value,
    /// The projects that changed it so.
    pub projects: Vec<String>,
}

impl Repeated {
    /// The preset patch that makes it the preset's own (`library` `set`).
    pub fn patch(&self) -> Value {
        let mut value = self.value.clone();
        for key in self.path.iter().rev() {
            value = Value::Object(Map::from_iter([(key.clone(), value)]));
        }
        serde_json::json!({ "values": value })
    }
}

/// Every leaf of `value` with its path (lists are one leaf).
fn leaves(value: &Value, path: &mut Vec<String>, out: &mut Vec<(Vec<String>, Value)>) {
    match value {
        Value::Object(map) if !map.is_empty() => {
            for (key, value) in map {
                path.push(key.clone());
                leaves(value, path, out);
                path.pop();
            }
        }
        _ => out.push((path.clone(), value.clone())),
    }
}

fn at<'a>(value: &'a Value, path: &[String]) -> Option<&'a Value> {
    path.iter().try_fold(value, |v, key| v.get(key))
}

impl Across {
    /// The projects of each preset, by preset name (as the projects write it).
    fn by_preset(&self) -> BTreeMap<String, Vec<&ProjectCorrections>> {
        let mut out: BTreeMap<String, Vec<&ProjectCorrections>> = BTreeMap::new();
        for project in &self.projects {
            out.entry(project.preset.clone()).or_default().push(project);
        }
        out
    }

    /// Settings changed to the same value in [`MIN_PROJECTS`] or more projects of a preset,
    /// that the preset doesn't have now, and that no other value was given as often. Most
    /// projects first.
    pub fn repeated(&self) -> Vec<Repeated> {
        let mut out = Vec::new();
        for (preset, projects) in self.by_preset() {
            if projects.len() < MIN_PROJECTS {
                continue;
            }
            let Ok(current) = crate::preset::store::load(&preset) else {
                continue;
            };
            let now = Value::Object(current.inherited());
            // Path → value (as text) → (value, projects).
            let mut found: BTreeMap<Vec<String>, BTreeMap<String, (Value, Vec<String>)>> =
                BTreeMap::new();
            for project in &projects {
                let mut list = Vec::new();
                leaves(
                    &Value::Object(project.changes.clone()),
                    &mut Vec::new(),
                    &mut list,
                );
                for (path, value) in list {
                    if path.is_empty() {
                        continue;
                    }
                    found
                        .entry(path)
                        .or_default()
                        .entry(value.to_string())
                        .or_insert_with(|| (value, Vec::new()))
                        .1
                        .push(project.name.clone());
                }
            }
            for (path, values) in found {
                let mut ranked: Vec<&(Value, Vec<String>)> = values.values().collect();
                ranked.sort_by_key(|(_, names)| std::cmp::Reverse(names.len()));
                let (value, names) = ranked[0];
                let tied = ranked.get(1).is_some_and(|(_, n)| n.len() == names.len());
                if names.len() < MIN_PROJECTS || tied || at(&now, &path) == Some(value) {
                    continue;
                }
                out.push(Repeated {
                    preset: current.name.clone(),
                    path,
                    value: value.clone(),
                    projects: names.clone(),
                });
            }
        }
        out.sort_by_key(|r| std::cmp::Reverse(r.projects.len()));
        out
    }

    /// The report the agent reads: per preset (and style), what the user corrected in more
    /// than one project.
    pub fn text(&self) -> String {
        let mut lines = vec![format!(
            "Across {} project{} (a pattern counts from {MIN_PROJECTS}):",
            self.projects.len(),
            if self.projects.len() == 1 { "" } else { "s" }
        )];
        let mut any = false;
        for (preset, projects) in self.by_preset() {
            let mut found = Vec::new();
            // Cut kinds turned down in several projects.
            let mut cuts: BTreeMap<&str, (usize, usize, Vec<&str>)> = BTreeMap::new();
            let mut undone: BTreeMap<&str, usize> = BTreeMap::new();
            let mut own: BTreeMap<&str, (usize, usize)> = BTreeMap::new();
            let mut turned_down = Vec::new();
            for project in &projects {
                for (kind, (_, rejected, examples)) in &project.found.cuts {
                    if *rejected > 0 {
                        let entry = cuts.entry(kind).or_default();
                        entry.0 += 1;
                        entry.1 += rejected;
                        entry.2.extend(examples.iter().map(String::as_str));
                    }
                }
                for action in project.found.actions_undone.keys() {
                    *undone.entry(action).or_default() += 1;
                }
                for (kind, n) in &project.found.user_steps {
                    let entry = own.entry(kind).or_default();
                    entry.0 += 1;
                    entry.1 += n;
                }
                if !project.found.edits_turned_down.is_empty() {
                    turned_down.extend(
                        project
                            .found
                            .edits_turned_down
                            .iter()
                            .map(|r| format!("{} ({})", r, project.name)),
                    );
                }
            }
            for (kind, (in_projects, rejected, examples)) in cuts {
                if in_projects >= MIN_PROJECTS {
                    let examples: Vec<String> = examples
                        .iter()
                        .take(EXAMPLES)
                        .map(|e| format!("\"{e}\""))
                        .collect();
                    found.push(format!(
                        "  - {kind} cuts rejected {rejected}x in {in_projects} projects ({})",
                        examples.join(", ")
                    ));
                }
            }
            for (action, in_projects) in undone {
                if in_projects >= MIN_PROJECTS {
                    found.push(format!(
                        "  - the agent's {action} undone in {in_projects} projects"
                    ));
                }
            }
            for (kind, (in_projects, n)) in own {
                if in_projects >= MIN_PROJECTS {
                    found.push(format!(
                        "  - the user's own {kind} {n}x in {in_projects} projects"
                    ));
                }
            }
            if turned_down.len() >= MIN_PROJECTS {
                found.push(format!(
                    "  - timeline edits turned down: {}",
                    turned_down.join("; ")
                ));
            }
            if found.is_empty() {
                continue;
            }
            any = true;
            let styles: std::collections::BTreeSet<&str> =
                projects.iter().map(|p| p.style.as_str()).collect();
            lines.push(format!(
                "- preset {preset} ({} projects, style {}):",
                projects.len(),
                styles.into_iter().collect::<Vec<_>>().join(", ")
            ));
            lines.extend(found);
        }
        if !any {
            lines.push("- nothing corrected in more than one project yet.".into());
            return lines.join("\n");
        }
        lines.push(
            "A pattern here is a change to suggest, one each, in Settings › Suggestions: \
             `library` `kind: preset` or `style`, `op: suggest`, `name`, `set` (fields as in \
             `show`) or `rule` (presets), and `example` (what the user did, where). The user \
             accepts or skips each. Settings changed the same way in several projects are \
             suggested by the app itself."
                .into(),
        );
        lines.join("\n")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::proposals::CutItem;
    use crate::transcript::TranscriptSuggestionKind as Kind;

    fn step(label: &str, by: Author, files: bool) -> Step {
        let mut s: Step = serde_json::from_value(serde_json::json!({
            "before": "a", "after": "b", "label": label, "at": "2026-11-21T00:00:00Z"
        }))
        .unwrap();
        s.by = by;
        if files {
            s.files = vec!["f".into()];
        }
        s
    }

    fn item(kind: Kind, text: &str, state: ItemState) -> CutItem {
        CutItem {
            id: "c-1".into(),
            kind,
            stream: None,
            word_stamp: None,
            first_word_id: None,
            last_word_id: None,
            start_us: Some(0),
            end_us: Some(1),
            text: text.into(),
            reason: String::new(),
            state,
            revision: None,
        }
    }

    fn batch(change: Change, status: Status) -> Batch {
        Batch {
            id: "b-1".into(),
            agent: "claude-code".into(),
            reason: "Tighter opening".into(),
            created_at: String::new(),
            base_revision: 1,
            change,
            status,
            decided_at: None,
            auto: false,
            applied_revision: None,
            summary: Vec::new(),
        }
    }

    #[test]
    fn decisions_undone_actions_and_the_users_own_steps_are_counted() {
        let proposals = Proposals {
            next_id: 4,
            batches: vec![
                batch(
                    Change::Cuts {
                        items: vec![
                            item(Kind::Filler, "um", ItemState::Accepted),
                            item(Kind::Filler, "so", ItemState::Rejected),
                            item(Kind::Filler, "like", ItemState::Rejected),
                        ],
                        short: None,
                    },
                    Status::Accepted,
                ),
                batch(
                    Change::Action {
                        action: "zooms".into(),
                    },
                    Status::Undone,
                ),
                batch(
                    Change::Edits {
                        edits: Vec::new(),
                        zooms: Vec::new(),
                    },
                    Status::Rejected,
                ),
            ],
        };
        let early = step("Zooms", Author::User, false);
        let agent = step("Cut 3.0 s", Author::Agent, false);
        let back = step("Added 1.2 s", Author::User, false);
        let graphic = step("Changed a graphic", Author::User, true);
        let zooms = step("Zooms", Author::User, false);
        let undone = step("Layouts", Author::User, false);
        let steps = vec![
            (&early, false),
            (&agent, false),
            (&back, false),
            (&graphic, false),
            (&zooms, false),
            (&undone, true),
        ];
        let found = gather(&proposals, &steps);
        assert_eq!(found.cuts["filler"].0, 1);
        assert_eq!(found.cuts["filler"].1, 2);
        assert_eq!(found.actions_undone["zooms"], 1);
        assert_eq!(found.edits_turned_down, vec!["Tighter opening".to_string()]);
        // Before the agent and undone steps don't count.
        assert_eq!(found.user_steps.get("Zooms"), Some(&1));
        assert_eq!(found.user_steps.get("Layouts"), None);
        assert_eq!(found.user_steps["graphic files"], 1);
        assert_eq!(found.time_put_back, vec!["Added 1.2 s".to_string()]);
        let text = found.text();
        assert!(
            text.contains("- filler cuts: 1 accepted, 2 rejected (rejected: \"so\", \"like\")"),
            "{text}"
        );
        assert!(text.contains("propose_rule"), "{text}");
        assert!(gather(&Proposals::default(), &[])
            .text()
            .starts_with("No corrections"));
    }

    /// A closed project in `dir`: its preset, what it changed from it, and its proposals.
    fn project(dir: &Path, name: &str, changes: Value, proposals: &Proposals) {
        std::fs::create_dir_all(dir).unwrap();
        std::fs::write(
            dir.join(crate::project::folder::PROJECT_FILE),
            serde_json::json!({"version": 1, "name": name}).to_string(),
        )
        .unwrap();
        std::fs::write(
            dir.join("project.json"),
            serde_json::json!({"preset": "Tutorial", "style": "App", "presetChanges": changes})
                .to_string(),
        )
        .unwrap();
        crate::proposals::save(dir, proposals).unwrap();
    }

    #[test]
    fn what_repeats_across_projects_is_found_and_one_project_is_not_a_pattern() {
        let dir = tempfile::tempdir().unwrap();
        let rejected = |text: &str| Proposals {
            next_id: 2,
            batches: vec![batch(
                Change::Cuts {
                    items: vec![item(Kind::Filler, text, ItemState::Rejected)],
                    short: None,
                },
                Status::Accepted,
            )],
        };
        let three = serde_json::json!({"captions": {"maxWords": 3, "trackId": "t-1"}});
        project(
            &dir.path().join("a"),
            "Video A",
            three.clone(),
            &rejected("so"),
        );
        project(&dir.path().join("b"), "Video B", three, &rejected("like"));
        project(
            &dir.path().join("c"),
            "Video C",
            serde_json::json!({"captions": {"maxWords": 5}, "layout": {"padding": 0.1}}),
            &Proposals::default(),
        );
        let roots: Vec<PathBuf> = ["a", "b", "c", "a", "none"]
            .iter()
            .map(|n| dir.path().join(n))
            .collect();
        let found = across(&roots);
        assert_eq!(
            found.projects.len(),
            3,
            "each project once, a folder without one left out"
        );
        let repeated = found.repeated();
        assert_eq!(repeated.len(), 1, "{repeated:?}");
        let r = &repeated[0];
        assert_eq!(r.preset, "Tutorial");
        assert_eq!(r.path, vec!["captions".to_string(), "maxWords".to_string()]);
        assert_eq!(
            r.projects,
            vec!["Video A".to_string(), "Video B".to_string()]
        );
        assert_eq!(
            r.patch(),
            serde_json::json!({"values": {"captions": {"maxWords": 3}}})
        );
        let text = found.text();
        assert!(
            text.contains("filler cuts rejected 2x in 2 projects (\"so\", \"like\")"),
            "{text}"
        );
        assert!(text.contains("`op: suggest`"), "{text}");
        // The app's own suggestion from it, said in plain words.
        let mut all = crate::suggestions::Suggestions::default();
        assert_eq!(all.add_repeated(&repeated), 1);
        assert_eq!(all.add_repeated(&repeated), 0, "already waiting");
        let s = &all.list[0];
        assert_eq!(s.by, "app");
        assert!(
            s.lines[0].starts_with("Captions › max words: "),
            "{:?}",
            s.lines
        );
        assert!(s.lines[0].ends_with("→ 3"), "{:?}", s.lines);
        assert!(across(&roots[..1])
            .text()
            .contains("nothing corrected in more than one"));
    }
}
