//! Where styles are kept: the built-in ones in code, the user's one folder each in
//! `<config>/AeroEdits/styles/<name>/` (`style.json`, with its font and logo files beside it).
//! A style renamed keeps answering to its old names (projects and graphics store names).
use super::{builtin, is_builtin, Style};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

pub const FILE: &str = "style.json";
const MAX_STYLES: usize = 100;
const MAX_FILE_BYTES: u64 = 20 * 1024 * 1024;
const LOGO_EXTENSIONS: &[&str] = &["png", "svg", "jpg", "jpeg", "webp"];
const FONT_EXTENSIONS: &[&str] = &["woff2", "woff", "ttf", "otf"];
const REFERENCE_EXTENSIONS: &[&str] = &[
    "png", "jpg", "jpeg", "webp", "gif", "svg", "mp4", "mov", "webm", "mkv",
];
/// A reference clip may be larger than a font or logo.
const MAX_CLIP_BYTES: u64 = 300 * 1024 * 1024;
const RENAMES_FILE: &str = "renamed.json";
const MAX_RENAME_HOPS: usize = 16;

/// The app's styles folder (`AEROEDITS_STYLES_DIR` overrides it; tests use a folder of their
/// own, never the user's).
pub fn dir() -> PathBuf {
    std::env::var_os("AEROEDITS_STYLES_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| config().join("styles"))
}

/// The app's config folder, or a test run's own.
pub(crate) fn config() -> PathBuf {
    #[cfg(test)]
    {
        static TEST: OnceLock<tempfile::TempDir> = OnceLock::new();
        TEST.get_or_init(|| tempfile::tempdir().unwrap())
            .path()
            .to_path_buf()
    }
    #[cfg(not(test))]
    crate::transcript::settings::config_dir()
}

/// A name that is also a folder name: letters, digits, spaces, `-` and `_`, 1 to 40.
pub(crate) fn check_folder_name(name: &str, noun: &str) -> Result<(), String> {
    let ok = !name.trim().is_empty()
        && name == name.trim()
        && name.chars().count() <= 40
        && name
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_'));
    if ok {
        Ok(())
    } else {
        Err(format!(
            "Name a {noun} with letters, digits, spaces, - or _ (at most 40)"
        ))
    }
}

/// The folders in `dir` holding a `file`, by name.
pub(crate) fn folders_with(dir: &Path, file: &str) -> Vec<String> {
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().join(file).is_file())
        .map(|e| e.file_name().to_string_lossy().to_string())
        .collect()
}

/// A folder's record of which name became which.
pub(crate) fn read_renames(path: &Path) -> BTreeMap<String, String> {
    crate::files::load_json(path).unwrap_or_default()
}

pub(crate) fn write_renames(path: &Path, renames: &BTreeMap<String, String>) -> Result<(), String> {
    let text = serde_json::to_string_pretty(renames).map_err(|e| e.to_string())?;
    std::fs::write(path, text + "\n").map_err(|e| format!("{}: {e}", path.display()))
}

/// A style's name is also a folder name.
pub fn check_name(name: &str) -> Result<(), String> {
    check_folder_name(name, "style")
}

/// A file name in a style's folder (no paths).
pub fn plain_file(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 120
        && !name.starts_with('.')
        && !name.contains(['/', '\\', ':'])
        && name != FILE
}

/// A style's folder, if it has one (built-in styles have none).
pub fn folder_of(style: &Style) -> Option<PathBuf> {
    (!is_builtin(&style.name)).then(|| dir().join(&style.name))
}

/// Style `name` from `styles` (the built-ins first), or the style it was renamed to.
pub fn load_in(styles: &Path, name: &str) -> Result<Style, String> {
    let wanted = name.trim();
    if let Some(style) = builtin()
        .into_iter()
        .find(|s| s.name.eq_ignore_ascii_case(wanted))
    {
        return Ok(style);
    }
    check_name(wanted).map_err(|_| format!("There is no style \"{wanted}\""))?;
    let name = current_name(styles, wanted);
    let path = styles.join(&name).join(FILE);
    let text = std::fs::read_to_string(&path).map_err(|_| no_style(styles, wanted))?;
    let mut style: Style =
        serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    style.design = std::fs::read_to_string(styles.join(&name).join(super::DESIGN_FILE))
        .unwrap_or_default()
        .trim()
        .to_string();
    style.name = name;
    style
        .validate()
        .map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(style)
}

fn no_style(styles: &Path, name: &str) -> String {
    format!(
        "There is no style \"{name}\" (there are: {})",
        list_in(styles)
            .iter()
            .map(|s| s.name.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    )
}

pub fn load(name: &str) -> Result<Style, String> {
    load_in(&dir(), name)
}

/// Style `name`, or Light when there is no such style any more.
pub fn resolve(name: &str) -> Style {
    cached(name).unwrap_or_default()
}

/// Style `name` if there is one, read from disk only when its file changed, so drawing a
/// frame can ask for it.
pub fn cached(name: &str) -> Option<Style> {
    type Cache = BTreeMap<String, (Option<std::time::SystemTime>, Option<Style>)>;
    static CACHE: OnceLock<Mutex<Cache>> = OnceLock::new();
    let styles = dir();
    let stamp = |n: &str| {
        let folder = styles.join(current_name(&styles, n));
        let style = std::fs::metadata(folder.join(FILE))
            .and_then(|m| m.modified())
            .ok();
        let design = std::fs::metadata(folder.join(super::DESIGN_FILE))
            .and_then(|m| m.modified())
            .ok();
        let style = style.max(design);
        let renames = std::fs::metadata(styles.join(RENAMES_FILE))
            .and_then(|m| m.modified())
            .ok();
        style.max(renames)
    };
    if is_builtin(name) {
        return load_in(&styles, name).ok();
    }
    let modified = stamp(name);
    let cache = CACHE.get_or_init(Default::default);
    if let Some((when, style)) = cache.lock().ok().and_then(|c| c.get(name).cloned()) {
        if when == modified && modified.is_some() {
            return style;
        }
    }
    let style = load_in(&styles, name).ok();
    if let Ok(mut cache) = cache.lock() {
        cache.insert(name.to_string(), (modified, style.clone()));
    }
    style
}

/// Every style: the built-ins, then the user's by name.
pub fn list_in(styles: &Path) -> Vec<Style> {
    let mut own: Vec<Style> = folders_with(styles, FILE)
        .iter()
        .filter(|name| !is_builtin(name))
        .filter_map(|name| load_in(styles, name).ok())
        .collect();
    own.sort_by_key(|s| s.name.to_lowercase());
    builtin().into_iter().chain(own).collect()
}

pub fn list() -> Vec<Style> {
    list_in(&dir())
}

/// A style as the editor or an agent saves it. Its font and logo files are each the style's
/// own file (kept), a full path (copied in), or absent. `previous` names the style it was (to
/// rename it, or to copy a built-in, which is never changed itself).
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StyleInput {
    pub name: String,
    #[serde(default)]
    pub previous: Option<String>,
    pub style: Style,
    /// Its `design.md`; absent keeps the one it has.
    #[serde(default)]
    pub design: Option<String>,
}

/// Saves a style (new, changed, renamed, or a copy of a built-in) and returns it.
pub fn save_in(styles: &Path, input: &StyleInput) -> Result<Style, String> {
    let name = input.name.trim().to_string();
    check_name(&name)?;
    if is_builtin(&name) {
        return Err(format!(
            "\"{name}\" is a built-in style: save your changes under a name of your own"
        ));
    }
    let previous = input
        .previous
        .as_deref()
        .map(str::trim)
        .filter(|p| !p.is_empty());
    // A built-in is copied, never changed: it has no folder to take files from.
    let previous = previous
        .filter(|p| !is_builtin(p))
        .map(|p| current_name(styles, p));
    let previous = previous.as_deref();
    let renamed = previous.is_some_and(|p| p != name);
    let target = styles.join(&name);
    if previous.is_none() || renamed {
        if target.join(FILE).is_file() {
            return Err(format!("There is already a style \"{name}\""));
        }
        if target.exists() {
            return Err(format!(
                "Something called \"{name}\" is already in the styles folder"
            ));
        }
    }
    if previous.is_none() && list_in(styles).len() >= MAX_STYLES + builtin().len() {
        return Err(format!("Keep at most {MAX_STYLES} styles"));
    }
    let source = match previous {
        Some(p) => {
            check_name(p)?;
            let dir = styles.join(p);
            if !dir.join(FILE).is_file() {
                return Err(format!("There is no style \"{p}\""));
            }
            Some(dir)
        }
        None => None,
    };
    let mut style = input.style.clone().normalized();
    style.name = name.clone();
    style.design = match &input.design {
        Some(design) => design.trim().to_string(),
        None if input.style.design.is_empty() => source
            .as_ref()
            .and_then(|dir| std::fs::read_to_string(dir.join(super::DESIGN_FILE)).ok())
            .unwrap_or_default()
            .trim()
            .to_string(),
        None => input.style.design.clone(),
    };
    // Checked without its files, which are taken in below.
    style.validate_parts()?;
    super::parts::palette(&style.parts.colours)?;
    super::parts::type_part(&style.parts.type_)?;
    super::parts::motion(&style.parts.motion)?;
    std::fs::create_dir_all(styles).map_err(|e| format!("{}: {e}", styles.display()))?;
    let stage = styles.join(format!(".saving-{}", uuid::Uuid::new_v4().simple()));
    std::fs::create_dir_all(&stage).map_err(|e| format!("{}: {e}", stage.display()))?;
    let made = (|| {
        let src = source.as_deref();
        style.logo = take_file(
            input.style.logo.as_deref(),
            src,
            &stage,
            "logo",
            LOGO_EXTENSIONS,
        )?;
        for (i, reference) in style.references.iter_mut().enumerate() {
            reference.file = take_file(
                Some(&reference.file),
                src,
                &stage,
                &format!("reference-{}", i + 1),
                REFERENCE_EXTENSIONS,
            )?
            .ok_or("Give each reference its `file`")?;
        }
        if !style.design.is_empty() {
            std::fs::write(
                stage.join(super::DESIGN_FILE),
                format!("{}\n", style.design),
            )
            .map_err(|e| e.to_string())?;
        }
        let text = serde_json::to_string_pretty(&style).map_err(|e| e.to_string())?;
        std::fs::write(stage.join(FILE), text + "\n").map_err(|e| e.to_string())
    })();
    if let Err(error) = made {
        let _ = std::fs::remove_dir_all(&stage);
        return Err(error);
    }
    if let (true, Some(old)) = (renamed, previous) {
        if let Err(error) = record_rename(styles, old, &name) {
            let _ = std::fs::remove_dir_all(&stage);
            return Err(error);
        }
    }
    // The old folder is set aside, not deleted, until the new one is in place.
    let aside = match &source {
        Some(old) => {
            let backup = styles.join(format!(".old-{}", uuid::Uuid::new_v4().simple()));
            if let Err(e) = std::fs::rename(old, &backup) {
                let _ = std::fs::remove_dir_all(&stage);
                return Err(format!("{}: {e}", old.display()));
            }
            Some((old, backup))
        }
        None => None,
    };
    if let Err(e) = std::fs::rename(&stage, &target) {
        let _ = std::fs::remove_dir_all(&stage);
        if let Some((old, backup)) = &aside {
            let _ = std::fs::rename(backup, old);
        }
        return Err(format!("{}: {e}", target.display()));
    }
    if let Some((_, backup)) = aside {
        let _ = std::fs::remove_dir_all(backup);
    }
    crate::graphics::render::sources_changed();
    Ok(style)
}

pub fn save(input: &StyleInput) -> Result<Style, String> {
    save_in(&dir(), input)
}

pub fn remove_in(styles: &Path, name: &str) -> Result<(), String> {
    if is_builtin(name) {
        return Err(format!(
            "\"{name}\" is a built-in style and can't be removed"
        ));
    }
    check_name(name)?;
    let name = current_name(styles, name);
    let dir = styles.join(&name);
    if !dir.join(FILE).is_file() {
        return Err(format!("There is no style \"{name}\""));
    }
    // Set aside so it can be brought back; its old names go with it.
    let mut map = renames(styles);
    let led: BTreeMap<String, String> = map
        .iter()
        .filter(|(_, target)| **target == name)
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    super::removed::set_aside(styles, &name, led.clone())?;
    if !led.is_empty() {
        map.retain(|_, target| *target != name);
        let _ = write_renames(&styles.join(RENAMES_FILE), &map);
    }
    crate::graphics::render::sources_changed();
    Ok(())
}

pub fn remove(name: &str) -> Result<(), String> {
    remove_in(&dir(), name)
}

/// The styles removed from `styles`, the newest first.
pub fn removed_in(styles: &Path) -> Vec<super::removed::Removed> {
    super::removed::list(styles)
}

/// Brings removed style `id` back under its name, with the old names that led to it.
pub fn bring_back_in(styles: &Path, id: &str) -> Result<Style, String> {
    let back = super::removed::bring_back(styles, id, "style", |n| {
        is_builtin(n) || styles.join(n).join(FILE).is_file()
    })?;
    if !back.renames.is_empty() {
        let mut map = renames(styles);
        for (old, target) in back.renames {
            map.entry(old).or_insert(target);
        }
        write_renames(&styles.join(RENAMES_FILE), &map)?;
    }
    crate::graphics::render::sources_changed();
    load_in(styles, &back.name)
}

pub fn bring_back(id: &str) -> Result<Style, String> {
    bring_back_in(&dir(), id)
}

fn renames(styles: &Path) -> BTreeMap<String, String> {
    read_renames(&styles.join(RENAMES_FILE))
}

fn record_rename(styles: &Path, old: &str, new: &str) -> Result<(), String> {
    let mut map = renames(styles);
    for target in map.values_mut() {
        if target == old {
            *target = new.to_string();
        }
    }
    map.remove(new);
    map.insert(old.to_string(), new.to_string());
    write_renames(&styles.join(RENAMES_FILE), &map)
}

/// The style's name now: `name` while a style has it, else the name it was renamed to.
pub fn current_name(styles: &Path, name: &str) -> String {
    if is_builtin(name) {
        return builtin()
            .into_iter()
            .find(|s| s.name.eq_ignore_ascii_case(name.trim()))
            .map(|s| s.name)
            .unwrap_or_default();
    }
    let map = renames(styles);
    let mut current = name.to_string();
    for _ in 0..MAX_RENAME_HOPS {
        if styles.join(&current).join(FILE).is_file() {
            return current;
        }
        match map.get(&current) {
            Some(next) => current = next.clone(),
            None => break,
        }
    }
    if styles.join(&current).join(FILE).is_file() {
        current
    } else {
        name.to_string()
    }
}

/// The style's file for `given`: its own file kept (linked or copied from `from`), a full path
/// copied in as `<stem>.<ext>`, or none.
/// A type part's font file: its own file in `folder` (kept), or a full path copied in as
/// `<stem>.<ext>`.
pub(crate) fn take_part_file(
    given: Option<&str>,
    folder: &Path,
    stem: &str,
) -> Result<Option<String>, String> {
    let Some(given) = given.map(str::trim).filter(|g| !g.is_empty()) else {
        return Ok(None);
    };
    if plain_file(given) && !Path::new(given).is_absolute() {
        return if folder.join(given).is_file() {
            Ok(Some(given.to_string()))
        } else {
            Err(format!("The type part has no file \"{given}\""))
        };
    }
    let path = PathBuf::from(given);
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .filter(|e| FONT_EXTENSIONS.contains(&e.as_str()))
        .ok_or_else(|| format!("A font is a {} file", FONT_EXTENSIONS.join(", ")))?;
    let size = std::fs::metadata(&path)
        .map_err(|e| format!("{}: {e}", path.display()))?
        .len();
    if size > MAX_FILE_BYTES {
        return Err("That font file is too big".into());
    }
    let name = format!("{stem}.{ext}");
    std::fs::copy(&path, folder.join(&name)).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(Some(name))
}

fn take_file(
    given: Option<&str>,
    from: Option<&Path>,
    stage: &Path,
    stem: &str,
    extensions: &[&str],
) -> Result<Option<String>, String> {
    let Some(given) = given.map(str::trim).filter(|g| !g.is_empty()) else {
        return Ok(None);
    };
    let own = plain_file(given) && !Path::new(given).is_absolute();
    let path = if own {
        from.map(|k| k.join(given))
            .filter(|p| p.is_file())
            .ok_or_else(|| format!("The style has no file \"{given}\""))?
    } else {
        PathBuf::from(given)
    };
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .filter(|e| extensions.contains(&e.as_str()))
        .ok_or_else(|| format!("A {stem} is a {} file", extensions.join(", ")))?;
    let size = std::fs::metadata(&path)
        .map_err(|e| format!("{}: {e}", path.display()))?
        .len();
    let clip = matches!(ext.as_str(), "mp4" | "mov" | "webm" | "mkv");
    if size > if clip { MAX_CLIP_BYTES } else { MAX_FILE_BYTES } {
        return Err(format!("That {stem} file is too big"));
    }
    let name = format!("{stem}.{ext}");
    // The style's own files are linked into the new folder where the disk allows, so saving a
    // style with clips doesn't copy them each time.
    let target = stage.join(&name);
    if !(own && std::fs::hard_link(&path, &target).is_ok()) {
        std::fs::copy(&path, &target).map_err(|e| format!("{}: {e}", path.display()))?;
    }
    Ok(Some(name))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(name: &str) -> StyleInput {
        StyleInput {
            name: name.into(),
            previous: None,
            style: Style::default(),
            design: None,
        }
    }

    #[test]
    fn styles_are_saved_listed_renamed_and_removed() {
        let dir = tempfile::tempdir().unwrap();
        let styles = dir.path();
        let logo = dir.path().join("mark.svg");
        std::fs::write(&logo, "<svg/>").unwrap();
        let mut first = input("Acme");
        first.style.logo = Some(logo.display().to_string());
        first.style.parts.colours = "workbench".into();
        first.design = Some("Warm and printed.".into());
        let saved = save_in(styles, &first).unwrap();
        assert_eq!(saved.logo.as_deref(), Some("logo.svg"));
        assert_eq!(saved.parts.colours, "workbench");
        assert!(styles.join("Acme").join("logo.svg").is_file());
        assert_eq!(load_in(styles, "Acme").unwrap().design, "Warm and printed.");
        let mut gone = input("Gone");
        gone.style.parts.motion = "no-such-pack".into();
        assert!(save_in(styles, &gone)
            .unwrap_err()
            .contains("no motion part"));
        assert!(save_in(styles, &input("Acme"))
            .unwrap_err()
            .contains("already"));
        // Renamed, keeping its logo by its own file name.
        let mut renamed = input("Acme Dark");
        renamed.previous = Some("Acme".into());
        renamed.style.logo = Some("logo.svg".into());
        assert_eq!(
            save_in(styles, &renamed).unwrap().logo.as_deref(),
            Some("logo.svg")
        );
        // Its design comes with it when not given.
        assert_eq!(
            load_in(styles, "Acme Dark").unwrap().design,
            "Warm and printed."
        );
        assert!(!styles.join("Acme").exists());
        assert_eq!(load_in(styles, "Acme").unwrap().name, "Acme Dark");
        let names: Vec<String> = list_in(styles).into_iter().map(|s| s.name).collect();
        let shipped = super::super::builtin();
        let expected: Vec<String> = shipped.into_iter().map(|s| s.name).collect();
        assert_eq!(names[..expected.len()], expected);
        assert_eq!(names[expected.len()..], ["Acme Dark"]);
        for bad in ["", "../x", "a/b", "App", "workbench"] {
            assert!(save_in(styles, &input(bad)).is_err(), "{bad:?}");
        }
        remove_in(styles, "Acme").unwrap();
        assert!(load_in(styles, "Acme Dark").is_err());
        assert!(load_in(styles, "Acme").is_err());
        assert!(remove_in(styles, "App").is_err());
        // Brought back, with its logo and the old name that led to it (ORG-2).
        let removed = removed_in(styles);
        assert_eq!(removed.len(), 1);
        assert_eq!(removed[0].name, "Acme Dark");
        let back = bring_back_in(styles, &removed[0].id).unwrap();
        assert_eq!(back.logo.as_deref(), Some("logo.svg"));
        assert_eq!(load_in(styles, "Acme").unwrap().name, "Acme Dark");
        assert_eq!(list_in(styles).len(), expected.len() + 1);
        assert!(removed_in(styles).is_empty());
    }

    #[test]
    fn references_are_taken_in_and_kept_through_a_rename() {
        let dir = tempfile::tempdir().unwrap();
        let styles = dir.path().join("styles");
        let clip = dir.path().join("Launch film.mp4");
        std::fs::write(&clip, "clip").unwrap();
        let mut first = input("Refs");
        first.style.references = vec![super::super::Reference {
            file: clip.display().to_string(),
            note: "the card reveal at 0:04".into(),
            ..Default::default()
        }];
        let saved = save_in(&styles, &first).unwrap();
        assert_eq!(saved.references[0].file, "reference-1.mp4");
        let mut renamed = input("Refs 2");
        renamed.previous = Some("Refs".into());
        renamed.style = saved.clone();
        let kept = save_in(&styles, &renamed).unwrap();
        assert_eq!(kept.references, saved.references);
        assert_eq!(
            std::fs::read_to_string(styles.join("Refs 2").join("reference-1.mp4")).unwrap(),
            "clip"
        );
        // Only images and clips.
        let mut text = input("Notes");
        text.style.references = vec![super::super::Reference {
            file: dir.path().join("notes.txt").display().to_string(),
            note: String::new(),
            ..Default::default()
        }];
        std::fs::write(dir.path().join("notes.txt"), "x").unwrap();
        assert!(save_in(&styles, &text).unwrap_err().contains("reference-1"));
    }

    /// A project or preset naming a style that is gone (Broadsheet, KIT-14) wears the App
    /// style; a style of the user's naming a gone part keeps the rest and takes App's part.
    #[test]
    fn a_style_or_part_that_is_gone_falls_back_to_app() {
        assert!(load("Broadsheet").is_err());
        assert_eq!(resolve("Broadsheet"), Style::default());
        let mut old = Style {
            name: "My paper".into(),
            ..Style::default()
        };
        old.parts.colours = "slate".into();
        old.parts.type_ = "broadsheet".into();
        assert_eq!(
            old.roles(Default::default()),
            Style::default().roles(Default::default())
        );
        assert_eq!(old.kit().type_, Style::default().kit().type_);
    }

    #[test]
    fn a_builtin_is_copied_never_changed() {
        let dir = tempfile::tempdir().unwrap();
        let mut copy = input("My paper");
        copy.previous = Some("Workbench".into());
        copy.style = load_in(dir.path(), "workbench").unwrap();
        copy.style.parts.motion = "snappy".into();
        save_in(dir.path(), &copy).unwrap();
        assert_eq!(
            load_in(dir.path(), "My paper").unwrap().parts.motion,
            "snappy"
        );
        assert_eq!(
            load_in(dir.path(), "Workbench").unwrap().parts.motion,
            "firm"
        );
    }

    #[test]
    fn a_save_never_deletes_what_is_in_the_way() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("Notes")).unwrap();
        std::fs::write(dir.path().join("Notes").join("todo.txt"), "keep").unwrap();
        assert!(save_in(dir.path(), &input("Notes")).is_err());
        assert!(dir.path().join("Notes").join("todo.txt").is_file());
    }
}
