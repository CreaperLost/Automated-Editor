//! Removed presets and styles are set aside, not deleted, so they can be brought back (ORG-2).
//! A removed one waits in `<folder>/.removed/<id>/`: its own folder, as it was, and
//! `removed.json` (its name, when, and the old names that led to it). The newest
//! [`MAX_REMOVED`] are kept.
use std::collections::BTreeMap;
use std::path::Path;

pub const FOLDER: &str = ".removed";
const NOTE: &str = "removed.json";
/// Removed ones kept per folder; older ones go for good.
pub const MAX_REMOVED: usize = 50;

/// One removed preset or style, as the list of them shows it.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Removed {
    pub id: String,
    pub name: String,
    pub removed_at: String,
    /// Old names that led to it, so projects that stored one find it again.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub renames: BTreeMap<String, String>,
}

/// Moves folder `name` of `dir` aside; `renames` are the old names that led to it.
pub fn set_aside(dir: &Path, name: &str, renames: BTreeMap<String, String>) -> Result<(), String> {
    let id = format!(
        "{}-{}",
        chrono::Utc::now().format("%Y%m%d%H%M%S%f"),
        &uuid::Uuid::new_v4().simple().to_string()[..6]
    );
    let at = dir.join(FOLDER).join(&id);
    std::fs::create_dir_all(&at).map_err(|e| format!("{}: {e}", at.display()))?;
    let from = dir.join(name);
    std::fs::rename(&from, at.join(name)).map_err(|e| {
        let _ = std::fs::remove_dir_all(&at);
        format!("{}: {e}", from.display())
    })?;
    let note = Removed {
        id,
        name: name.to_string(),
        removed_at: chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
        renames,
    };
    let text = serde_json::to_string_pretty(&note).map_err(|e| e.to_string())?;
    std::fs::write(at.join(NOTE), text + "\n").map_err(|e| format!("{}: {e}", at.display()))?;
    let all = list(dir);
    for gone in all.iter().skip(MAX_REMOVED) {
        let _ = std::fs::remove_dir_all(dir.join(FOLDER).join(&gone.id));
    }
    Ok(())
}

/// Every removed one in `dir`, the newest first.
pub fn list(dir: &Path) -> Vec<Removed> {
    let mut all: Vec<Removed> = std::fs::read_dir(dir.join(FOLDER))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| crate::files::load_json::<Removed>(&e.path().join(NOTE)))
        .filter(|r| dir.join(FOLDER).join(&r.id).join(&r.name).is_dir())
        .collect();
    all.sort_by(|a, b| b.id.cmp(&a.id));
    all
}

/// Puts removed `id` back in `dir` under its name and returns it. `taken` says whether a
/// preset or style has that name now (`noun` names which).
pub fn bring_back(
    dir: &Path,
    id: &str,
    noun: &str,
    taken: impl Fn(&str) -> bool,
) -> Result<Removed, String> {
    let note = (crate::ids::is_plain_id(id))
        .then(|| list(dir).into_iter().find(|r| r.id == id))
        .flatten()
        .ok_or_else(|| format!("There is no removed {noun} {id}"))?;
    if taken(&note.name) || dir.join(&note.name).exists() {
        return Err(format!(
            "There is a {noun} called \"{}\" again: rename that one first",
            note.name
        ));
    }
    let at = dir.join(FOLDER).join(id);
    std::fs::rename(at.join(&note.name), dir.join(&note.name))
        .map_err(|e| format!("{}: {e}", dir.join(&note.name).display()))?;
    let _ = std::fs::remove_dir_all(&at);
    Ok(note)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_removed_folder_comes_back_and_only_so_many_wait() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("Mine")).unwrap();
        std::fs::write(root.join("Mine").join("a.json"), "{}").unwrap();
        let led = BTreeMap::from([("old".to_string(), "Mine".to_string())]);
        set_aside(root, "Mine", led.clone()).unwrap();
        assert!(!root.join("Mine").exists());
        let listed = list(root);
        assert_eq!(listed.len(), 1);
        assert_eq!(
            (listed[0].name.as_str(), &listed[0].renames),
            ("Mine", &led)
        );

        // Not while another has its name.
        std::fs::create_dir_all(root.join("Mine")).unwrap();
        assert!(bring_back(root, &listed[0].id, "preset", |_| false)
            .unwrap_err()
            .contains("again"));
        std::fs::remove_dir_all(root.join("Mine")).unwrap();
        assert!(bring_back(root, "../x", "preset", |_| false).is_err());
        let back = bring_back(root, &listed[0].id, "preset", |_| false).unwrap();
        assert_eq!(back.name, "Mine");
        assert!(root.join("Mine").join("a.json").is_file());
        assert!(list(root).is_empty());

        for n in 0..MAX_REMOVED + 3 {
            let name = format!("P{n}");
            std::fs::create_dir_all(root.join(&name)).unwrap();
            set_aside(root, &name, BTreeMap::new()).unwrap();
        }
        assert_eq!(list(root).len(), MAX_REMOVED);
    }
}
