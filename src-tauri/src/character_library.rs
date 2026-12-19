//! Characters (GEN-2): a series' cast, kept for every production beside the user's other
//! settings. A character has a name (the speaker its lines are written under), a voice, look
//! references (pictures copied into its folder) and one free block per shot maker (stickman
//! pose and line settings, a 3D model, reference stills for AI video), read by that maker.
//! Listed in `characters.json`; each character's pictures sit in `<id>/`.
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

const INDEX: &str = "characters.json";
/// A look reference bigger than this is refused.
const MAX_BYTES: u64 = 25 * 1024 * 1024;
const MAX_LOOKS: usize = 12;
const MAX_CHARACTERS: usize = 200;
const LOOK_TYPES: [&str; 5] = ["png", "jpg", "jpeg", "webp", "svg"];

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Character {
    pub id: String,
    /// The speaker its lines are written under.
    pub name: String,
    /// The voice its lines are read in (the channel's speech model's voice id).
    #[serde(default)]
    pub voice: String,
    /// Who it is, in a line.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
    /// Look references: files in the character's folder.
    #[serde(default)]
    pub looks: Vec<String>,
    /// One block per shot maker, keyed by the maker's name; each maker reads its own.
    #[serde(default)]
    pub makers: BTreeMap<String, Value>,
    pub added: String,
}

/// What `save` changes: only what is given. A maker block of null takes it away.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Change {
    #[serde(default)]
    pub voice: Option<String>,
    #[serde(default)]
    pub note: Option<String>,
    #[serde(default)]
    pub makers: BTreeMap<String, Value>,
}

/// The library's folder, beside the user's other settings.
pub fn dir() -> PathBuf {
    crate::transcript::settings::config_dir().join("characters")
}

pub fn list(dir: &Path) -> Vec<Character> {
    crate::files::load_json::<Vec<Character>>(&dir.join(INDEX)).unwrap_or_default()
}

fn store(dir: &Path, characters: &[Character]) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    crate::files::save_json(&dir.join(INDEX), &characters.to_vec())
}

/// A look reference's full path.
pub fn look_path(dir: &Path, character: &Character, look: &str) -> PathBuf {
    dir.join(&character.id).join(look)
}

/// One character by id or name (case ignored).
pub fn find(dir: &Path, which: &str) -> Result<Character, String> {
    let which = which.trim();
    let characters = list(dir);
    characters
        .iter()
        .find(|c| c.id == which || c.name.eq_ignore_ascii_case(which))
        .cloned()
        .ok_or_else(|| {
            if characters.is_empty() {
                format!("No character \"{which}\": the library has none yet (`op: save`)")
            } else {
                format!(
                    "No character \"{which}\"; the library has: {}",
                    characters
                        .iter()
                        .map(|c| c.name.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                )
            }
        })
}

fn slug(name: &str) -> String {
    let slug = name
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect::<String>()
        .split('-')
        .filter(|s| !s.is_empty())
        .take(5)
        .collect::<Vec<_>>()
        .join("-");
    if slug.is_empty() {
        "character".into()
    } else {
        slug
    }
}

fn checked_name(name: &str) -> Result<&str, String> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 40 {
        return Err("Name the character in 1 to 40 characters".into());
    }
    if name.eq_ignore_ascii_case(crate::faceless::genre::NARRATOR) {
        return Err("\"narrator\" is the narration's speaker, not a character".into());
    }
    Ok(name)
}

/// Makes the character `name`, or changes the one already called that: what `change` gives,
/// and `looks` (files) copied in beside its others.
pub fn save(
    dir: &Path,
    name: &str,
    change: Change,
    looks: &[PathBuf],
) -> Result<Character, String> {
    let name = checked_name(name)?;
    for (maker, block) in &change.makers {
        if !crate::faceless::genre::SHOT_MAKERS.contains(&maker.as_str()) {
            return Err(format!(
                "Maker blocks are keyed {} (not \"{maker}\")",
                crate::faceless::genre::SHOT_MAKERS.join(", ")
            ));
        }
        if !(block.is_object() || block.is_null()) {
            return Err(format!(
                "The {maker} block is an object of its settings (null takes it away)"
            ));
        }
    }
    for look in looks {
        let extension = look
            .extension()
            .map(|e| e.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        if !LOOK_TYPES.contains(&extension.as_str()) {
            return Err(format!(
                "{}: a look reference is a PNG, JPEG, WebP or SVG picture",
                look.display()
            ));
        }
        let size = std::fs::metadata(look)
            .map_err(|e| format!("{}: {e}", look.display()))?
            .len();
        if size > MAX_BYTES {
            return Err(format!("{} is over 25 MB", look.display()));
        }
    }
    let mut characters = list(dir);
    let at = match characters
        .iter()
        .position(|c| c.name.eq_ignore_ascii_case(name))
    {
        Some(at) => at,
        None => {
            if characters.len() >= MAX_CHARACTERS {
                return Err(format!(
                    "The library holds {MAX_CHARACTERS} characters at most"
                ));
            }
            let id = crate::ids::free_id(&slug(name), |id| characters.iter().any(|c| c.id == id));
            characters.push(Character {
                id,
                name: name.to_string(),
                added: chrono::Utc::now().to_rfc3339(),
                ..Default::default()
            });
            characters.len() - 1
        }
    };
    let character = &mut characters[at];
    if let Some(voice) = change.voice {
        character.voice = voice.trim().to_string();
    }
    if let Some(note) = change.note {
        character.note = note.trim().to_string();
    }
    for (maker, block) in change.makers {
        if block.is_null() {
            character.makers.remove(&maker);
        } else {
            character.makers.insert(maker, block);
        }
    }
    if character.looks.len() + looks.len() > MAX_LOOKS {
        return Err(format!(
            "A character has {MAX_LOOKS} look references at most"
        ));
    }
    let folder = dir.join(&character.id);
    std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    for look in looks {
        let stem = look
            .file_stem()
            .map(|s| slug(&s.to_string_lossy()))
            .unwrap_or_else(|| "look".into());
        let extension = look
            .extension()
            .map(|e| e.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        let file = crate::ids::free_id(&stem, |s| {
            character
                .looks
                .iter()
                .any(|l| l == &format!("{s}.{extension}"))
        });
        let file = format!("{file}.{extension}");
        std::fs::copy(look, folder.join(&file))
            .map_err(|e| format!("Could not copy {}: {e}", look.display()))?;
        character.looks.push(file);
    }
    let saved = character.clone();
    store(dir, &characters)?;
    Ok(saved)
}

/// Gives a character a new name; its id and pictures stay. Productions cast under the old
/// name keep it.
pub fn rename(dir: &Path, which: &str, name: &str) -> Result<Character, String> {
    let name = checked_name(name)?;
    let id = find(dir, which)?.id;
    let mut characters = list(dir);
    if characters
        .iter()
        .any(|c| c.id != id && c.name.eq_ignore_ascii_case(name))
    {
        return Err(format!("There is already a character called {name}"));
    }
    let character = characters
        .iter_mut()
        .find(|c| c.id == id)
        .ok_or("The character went while it was renamed")?;
    character.name = name.to_string();
    let renamed = character.clone();
    store(dir, &characters)?;
    Ok(renamed)
}

/// Takes look reference `look` (a file in its folder) from a character, the file too.
pub fn remove_look(dir: &Path, which: &str, look: &str) -> Result<Character, String> {
    let id = find(dir, which)?.id;
    let mut characters = list(dir);
    let character = characters
        .iter_mut()
        .find(|c| c.id == id)
        .ok_or("The character went while its picture was taken off")?;
    let at = character
        .looks
        .iter()
        .position(|l| l == look)
        .ok_or_else(|| format!("{} has no look reference \"{look}\"", character.name))?;
    character.looks.remove(at);
    let changed = character.clone();
    store(dir, &characters)?;
    let _ = std::fs::remove_file(look_path(dir, &changed, look));
    Ok(changed)
}

/// Takes a character out of the library, its pictures too. Productions cast with it keep
/// their voices.
pub fn remove(dir: &Path, which: &str) -> Result<Character, String> {
    let character = find(dir, which)?;
    let characters: Vec<Character> = list(dir)
        .into_iter()
        .filter(|c| c.id != character.id)
        .collect();
    store(dir, &characters)?;
    let _ = std::fs::remove_dir_all(dir.join(&character.id));
    Ok(character)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_character_is_saved_changed_found_and_removed() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().join("characters");
        let picture = temp.path().join("Mara Front.png");
        std::fs::write(&picture, b"not checked").unwrap();
        let change = |value: Value| serde_json::from_value::<Change>(value).unwrap();
        let mara = save(
            &dir,
            "Mara",
            change(json!({ "voice": "alloy", "note": "a tired inventor",
                "makers": { "stickman": { "line": 4, "pose": "hands on hips" } } })),
            std::slice::from_ref(&picture),
        )
        .unwrap();
        assert_eq!((mara.id.as_str(), mara.voice.as_str()), ("mara", "alloy"));
        assert_eq!(mara.looks, ["mara-front.png"]);
        assert!(look_path(&dir, &mara, "mara-front.png").is_file());
        // Saving again under the same name changes only what is given.
        let again = save(
            &dir,
            "mara",
            change(json!({ "makers": { "scene3d": { "model": "mara.glb" }, "stickman": null } })),
            &[picture],
        )
        .unwrap();
        assert_eq!(again.voice, "alloy");
        assert_eq!(again.looks, ["mara-front.png", "mara-front-2.png"]);
        assert_eq!(again.makers.keys().collect::<Vec<_>>(), ["scene3d"]);
        assert_eq!(list(&dir).len(), 1);
        assert_eq!(find(&dir, "MARA").unwrap(), again);
        // Bad makers, files and names are refused.
        assert!(save(&dir, "Bo", change(json!({ "makers": { "lego": {} } })), &[]).is_err());
        assert!(save(&dir, "Bo", change(json!({ "makers": { "still": 3 } })), &[]).is_err());
        assert!(save(&dir, "Bo", Change::default(), &[temp.path().join("a.txt")]).is_err());
        assert!(save(&dir, "Narrator", Change::default(), &[]).is_err());
        assert!(serde_json::from_value::<Change>(json!({ "colour": "red" })).is_err());
        // A new name keeps the id and pictures; a taken name is refused.
        save(&dir, "Bo", Change::default(), &[]).unwrap();
        assert!(rename(&dir, "mara", "BO").is_err());
        assert!(rename(&dir, "mara", "narrator").is_err());
        let renamed = rename(&dir, "mara", "Mara Vell").unwrap();
        assert_eq!((renamed.id.as_str(), renamed.looks.len()), ("mara", 2));
        assert_eq!(rename(&dir, "Bo", "bo").unwrap().name, "bo");
        // A look reference comes off with its file.
        let fewer = remove_look(&dir, "mara", "mara-front.png").unwrap();
        assert_eq!(fewer.looks, ["mara-front-2.png"]);
        assert!(!dir.join("mara/mara-front.png").exists());
        assert!(remove_look(&dir, "mara", "mara-front.png").is_err());
        remove(&dir, "bo").unwrap();
        remove(&dir, "mara").unwrap();
        assert!(list(&dir).is_empty());
        assert!(!dir.join("mara").exists());
        assert!(find(&dir, "Mara").is_err());
    }
}
