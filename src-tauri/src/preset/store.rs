//! Where presets are kept: the built-in ones in code, the user's one folder each in
//! `<config>/AeroEdits/presets/<name>/` (`preset.json`, `method.md`, `rules.md`). The user's
//! can be renamed: projects store a preset's name, so `renamed.json` leads old names to it. Each
//! save that changes one keeps what it replaced in `versions/<n>/`, the same three files.
//! A copy of a built-in keeps the built-in as it was then in `builtin.json`, so it can say
//! when the built-in has changed since and take those changes ([`newer_in`]). A removed one
//! is set aside ([`crate::style::removed`]) and can be brought back.
use super::{builtin, is_builtin, Preset};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

pub const FILE: &str = "preset.json";
pub const METHOD: &str = "method.md";
pub const RULES: &str = "rules.md";
const MAX_PRESETS: usize = 100;
const RENAMES_FILE: &str = "renamed.json";
const MAX_RENAME_HOPS: usize = 16;
const VERSIONS: &str = "versions";
/// Versions kept of a preset; older ones go.
const MAX_VERSIONS: usize = 50;
/// The built-in a copy was made from, as it was then.
const BASE: &str = "builtin.json";

/// The app's presets folder (`AEROEDITS_PRESETS_DIR` overrides it).
pub fn dir() -> PathBuf {
    std::env::var_os("AEROEDITS_PRESETS_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| crate::style::store::config().join("presets"))
}

/// A preset's name is also a folder name.
pub fn check_name(name: &str) -> Result<(), String> {
    crate::style::store::check_folder_name(name, "preset")
}

pub fn folder_of(preset: &Preset) -> Option<PathBuf> {
    (!is_builtin(&preset.name)).then(|| dir().join(&preset.name))
}

/// Preset `name` from `presets` (the built-ins first; any case).
/// The preset named `name`, or written as `preset` lists it ("gta-6" for GTA 6).
pub fn load_in(presets: &Path, name: &str) -> Result<Preset, String> {
    load_exact(presets, name).or_else(|error| {
        let wanted = crate::graphics::library::slug(name.trim());
        builtin()
            .into_iter()
            .map(|p| p.name)
            .chain(crate::style::store::folders_with(presets, FILE))
            .find(|n| {
                crate::graphics::library::slug(n) == wanted && !n.eq_ignore_ascii_case(name.trim())
            })
            .map_or(Err(error), |real| load_exact(presets, &real))
    })
}

fn load_exact(presets: &Path, name: &str) -> Result<Preset, String> {
    let wanted = name.trim();
    if let Some(preset) = builtin()
        .into_iter()
        .find(|p| p.name.eq_ignore_ascii_case(wanted))
    {
        return Ok(preset);
    }
    check_name(wanted).map_err(|_| no_preset(presets, wanted))?;
    let folder = folder_named(presets, &current_name(presets, wanted))
        .ok_or_else(|| no_preset(presets, wanted))?;
    read_files(&presets.join(&folder), &folder).map_err(|e| match e {
        Unreadable::Missing => no_preset(presets, wanted),
        Unreadable::Invalid(why) => why,
    })
}

enum Unreadable {
    Missing,
    Invalid(String),
}

/// The preset whose files are in `at` (its folder, or one of its versions).
fn read_files(at: &Path, name: &str) -> Result<Preset, Unreadable> {
    let text = std::fs::read_to_string(at.join(FILE)).map_err(|_| Unreadable::Missing)?;
    let mut preset: Preset = serde_json::from_str(&text)
        .map_err(|e| Unreadable::Invalid(format!("{}: {e}", at.join(FILE).display())))?;
    preset.name = name.to_string();
    preset.method = std::fs::read_to_string(at.join(METHOD))
        .unwrap_or_default()
        .replace("\r\n", "\n");
    preset.rules = std::fs::read_to_string(at.join(RULES))
        .unwrap_or_default()
        .replace("\r\n", "\n");
    Ok(preset)
}

/// The folder of preset `name` (any case), as it is on disk.
fn folder_named(presets: &Path, name: &str) -> Option<String> {
    std::fs::read_dir(presets)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().join(FILE).is_file())
        .map(|e| e.file_name().to_string_lossy().to_string())
        .find(|n| n.eq_ignore_ascii_case(name))
}

fn renames(presets: &Path) -> BTreeMap<String, String> {
    crate::style::store::read_renames(&presets.join(RENAMES_FILE))
}

/// Remembers that preset `old` is now `new`; names that led to `old` now lead to `new`.
fn record_rename(presets: &Path, old: &str, new: &str) -> Result<(), String> {
    let mut map = renames(presets);
    for target in map.values_mut() {
        if target.eq_ignore_ascii_case(old) {
            *target = new.to_string();
        }
    }
    map.retain(|k, _| !k.eq_ignore_ascii_case(new));
    map.insert(old.to_lowercase(), new.to_string());
    crate::style::store::write_renames(&presets.join(RENAMES_FILE), &map)
}

/// The preset's name now: `name` while a preset has it, else the name it was renamed to.
pub fn current_name(presets: &Path, name: &str) -> String {
    let map = renames(presets);
    let mut current = name.trim().to_string();
    for _ in 0..MAX_RENAME_HOPS {
        if folder_named(presets, &current).is_some() {
            return current;
        }
        match map.get(&current.to_lowercase()) {
            Some(next) => current = next.clone(),
            None => break,
        }
    }
    name.trim().to_string()
}

fn no_preset(presets: &Path, name: &str) -> String {
    format!(
        "There is no preset \"{name}\" (there are: {})",
        list_in(presets)
            .iter()
            .map(|p| p.name.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    )
}

pub fn load(name: &str) -> Result<Preset, String> {
    load_in(&dir(), name)
}

/// Preset `name`, or Tutorial when there is no such preset any more. Read from disk only when
/// its files changed.
pub fn resolve(name: &str) -> Preset {
    cached(name).unwrap_or_else(|| load_in(&dir(), super::DEFAULT).unwrap_or_default())
}

pub fn cached(name: &str) -> Option<Preset> {
    if is_builtin(name) {
        return load_in(&dir(), name).ok();
    }
    type Cache = BTreeMap<String, (Vec<Option<std::time::SystemTime>>, Option<Preset>)>;
    static CACHE: OnceLock<Mutex<Cache>> = OnceLock::new();
    let presets = dir();
    let folder = presets.join(current_name(&presets, name));
    let stamp: Vec<_> = [FILE, METHOD, RULES]
        .iter()
        .map(|f| {
            std::fs::metadata(folder.join(f))
                .and_then(|m| m.modified())
                .ok()
        })
        .collect();
    let cache = CACHE.get_or_init(Default::default);
    if let Some((when, preset)) = cache.lock().ok().and_then(|c| c.get(name).cloned()) {
        if when == stamp && stamp[0].is_some() {
            return preset;
        }
    }
    let preset = load_in(&presets, name).ok();
    if let Ok(mut cache) = cache.lock() {
        cache.insert(name.to_string(), (stamp, preset.clone()));
    }
    preset
}

/// Every preset: the built-ins, then the user's by name.
pub fn list_in(presets: &Path) -> Vec<Preset> {
    let mut own: Vec<Preset> = crate::style::store::folders_with(presets, FILE)
        .iter()
        .filter(|name| !is_builtin(name))
        .filter_map(|name| load_in(presets, name).ok())
        .collect();
    own.sort_by_key(|p| p.name.to_lowercase());
    builtin().into_iter().chain(own).collect()
}

pub fn list() -> Vec<Preset> {
    list_in(&dir())
}

/// A preset as the editor or an agent saves it. `previous` renames one; a built-in is never
/// changed (save it under a name of your own).
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PresetInput {
    pub name: String,
    #[serde(default)]
    pub previous: Option<String>,
    pub preset: Preset,
    #[serde(default)]
    pub method: String,
    #[serde(default)]
    pub rules: String,
}

pub fn save_in(presets: &Path, input: &PresetInput) -> Result<Preset, String> {
    let name = input.name.trim().to_string();
    check_name(&name)?;
    if is_builtin(&name) {
        return Err(format!(
            "\"{name}\" is a built-in preset: save your changes under a name of your own"
        ));
    }
    let previous = input
        .previous
        .as_deref()
        .map(str::trim)
        .filter(|p| !p.is_empty() && !is_builtin(p))
        .map(|p| load_in(presets, p).map(|p| p.name))
        .transpose()?;
    let target = presets.join(&name);
    let renamed = previous.as_deref().is_some_and(|p| p != name);
    if previous.is_none() || renamed {
        if folder_named(presets, &name).is_some() {
            return Err(format!("There is already a preset \"{name}\""));
        }
        if target.exists() {
            return Err(format!(
                "Something called \"{name}\" is already in the presets folder"
            ));
        }
        if previous.is_none() && list_in(presets).len() >= MAX_PRESETS + builtin().len() {
            return Err(format!("Keep at most {MAX_PRESETS} presets"));
        }
    }
    let mut preset = input.preset.clone();
    preset.name = name.clone();
    preset.method = input.method.replace("\r\n", "\n");
    preset.rules = input.rules.replace("\r\n", "\n");
    preset.validate()?;
    if let (true, Some(old)) = (renamed, &previous) {
        std::fs::rename(presets.join(old), &target)
            .map_err(|e| format!("{}: {e}", target.display()))?;
        record_rename(presets, old, &name)?;
    }
    std::fs::create_dir_all(&target).map_err(|e| format!("{}: {e}", target.display()))?;
    // What this replaces is kept when anything changed; a save that changes nothing is no new
    // version. A preset saved before versions were counted is its first.
    let replaced = read_files(&target, &name).ok();
    let same = |old: &Preset| {
        let mut was = old.clone();
        was.version = preset.version;
        was.saved_at.clone_from(&preset.saved_at);
        was == preset
    };
    match &replaced {
        Some(old) if same(old) => {
            preset.version = old.version.max(1);
            preset.saved_at.clone_from(&old.saved_at);
        }
        Some(old) => {
            keep_version(&target, old)?;
            preset.version = old.version.max(1) + 1;
            preset.saved_at = saved_now();
        }
        None => {
            preset.version = 1;
            preset.saved_at = saved_now();
        }
    }
    write_files(&target, &preset)?;
    Ok(preset)
}

fn saved_now() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}

/// Writes a preset's three files into `at`, each whole or not at all.
fn write_files(at: &Path, preset: &Preset) -> Result<(), String> {
    std::fs::create_dir_all(at).map_err(|e| format!("{}: {e}", at.display()))?;
    let write = |file: &str, text: &str| {
        let path = at.join(file);
        let temp = at.join(format!(".{file}.tmp"));
        std::fs::write(&temp, text).map_err(|e| format!("{}: {e}", path.display()))?;
        std::fs::rename(&temp, &path).map_err(|e| format!("{}: {e}", path.display()))
    };
    let json = serde_json::to_string_pretty(preset).map_err(|e| e.to_string())?;
    write(FILE, &(json + "\n"))?;
    write(METHOD, &preset.method)?;
    write(RULES, &preset.rules)
}

/// The numbers of the versions kept in preset folder `at`, oldest first.
fn kept_versions(at: &Path) -> Vec<u32> {
    let mut kept: Vec<u32> = std::fs::read_dir(at.join(VERSIONS))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| e.file_name().to_string_lossy().parse().ok())
        .collect();
    kept.sort_unstable();
    kept
}

/// Keeps `old` as a version in preset folder `at`, dropping the oldest past the limit.
fn keep_version(at: &Path, old: &Preset) -> Result<(), String> {
    let number = old.version.max(1);
    let mut kept = old.clone();
    kept.version = number;
    write_files(&at.join(VERSIONS).join(number.to_string()), &kept)?;
    let all = kept_versions(at);
    for gone in all.iter().take(all.len().saturating_sub(MAX_VERSIONS)) {
        let _ = std::fs::remove_dir_all(at.join(VERSIONS).join(gone.to_string()));
    }
    Ok(())
}

/// One save of a preset, as the list of them shows it.
#[derive(Clone, Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VersionView {
    pub version: u32,
    pub saved_at: String,
    pub current: bool,
    pub summary: String,
}

/// Every save kept of preset `name`, the current one first.
pub fn versions_in(presets: &Path, name: &str) -> Result<Vec<VersionView>, String> {
    let current = load_in(presets, name)?;
    let view = |preset: &Preset, current: bool| VersionView {
        version: preset.version.max(1),
        saved_at: preset.saved_at.clone(),
        current,
        summary: super::workflow::summary(preset),
    };
    let mut out = vec![view(&current, true)];
    if is_builtin(&current.name) {
        return Ok(out);
    }
    let at = presets.join(&current.name);
    for number in kept_versions(&at).into_iter().rev() {
        let folder = at.join(VERSIONS).join(number.to_string());
        if let Ok(old) = read_files(&folder, &current.name) {
            out.push(view(&old, false));
        }
    }
    Ok(out)
}

/// Makes version `version` of preset `name` the current one, as a new version: what it replaces
/// stays in the list.
pub fn restore_in(presets: &Path, name: &str, version: u32) -> Result<Preset, String> {
    let current = load_in(presets, name)?;
    if is_builtin(&current.name) {
        return Err(format!("{} is built in and has no versions", current.name));
    }
    if version == current.version.max(1) {
        return Err(format!("{} is at version {version} already", current.name));
    }
    let folder = presets
        .join(&current.name)
        .join(VERSIONS)
        .join(version.to_string());
    let old = read_files(&folder, &current.name)
        .map_err(|_| format!("{} has no version {version}", current.name))?;
    save_in(
        presets,
        &PresetInput {
            name: current.name.clone(),
            previous: Some(current.name),
            method: old.method.clone(),
            rules: old.rules.clone(),
            preset: old,
        },
    )
}

pub fn versions(name: &str) -> Result<Vec<VersionView>, String> {
    versions_in(&dir(), name)
}

pub fn restore(name: &str, version: u32) -> Result<Preset, String> {
    restore_in(&dir(), name, version)
}

pub fn save(input: &PresetInput) -> Result<Preset, String> {
    save_in(&dir(), input)
}

pub fn remove_in(presets: &Path, name: &str) -> Result<(), String> {
    if is_builtin(name) {
        return Err(format!(
            "\"{name}\" is a built-in preset and can't be removed"
        ));
    }
    let preset = load_in(presets, name)?;
    // Set aside so it can be brought back; its old names go with it.
    let mut map = renames(presets);
    let led: BTreeMap<String, String> = map
        .iter()
        .filter(|(_, target)| target.eq_ignore_ascii_case(&preset.name))
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    crate::style::removed::set_aside(presets, &preset.name, led.clone())?;
    if !led.is_empty() {
        map.retain(|_, target| !target.eq_ignore_ascii_case(&preset.name));
        let _ = crate::style::store::write_renames(&presets.join(RENAMES_FILE), &map);
    }
    Ok(())
}

pub fn remove(name: &str) -> Result<(), String> {
    remove_in(&dir(), name)
}

/// The presets removed from `presets`, the newest first.
pub fn removed_in(presets: &Path) -> Vec<crate::style::removed::Removed> {
    crate::style::removed::list(presets)
}

pub fn removed() -> Vec<crate::style::removed::Removed> {
    removed_in(&dir())
}

/// Brings removed preset `id` back under its name, with its versions and the old names that
/// led to it: projects that followed it follow it again.
pub fn bring_back_in(presets: &Path, id: &str) -> Result<Preset, String> {
    let back = crate::style::removed::bring_back(presets, id, "preset", |n| {
        is_builtin(n) || folder_named(presets, n).is_some()
    })?;
    if !back.renames.is_empty() {
        let mut map = renames(presets);
        for (old, target) in back.renames {
            map.entry(old).or_insert(target);
        }
        crate::style::store::write_renames(&presets.join(RENAMES_FILE), &map)?;
    }
    load_in(presets, &back.name)
}

pub fn bring_back(id: &str) -> Result<Preset, String> {
    bring_back_in(&dir(), id)
}

/// `builtin.json`: the built-in a copy was made from, as it was when copied.
#[derive(serde::Serialize, serde::Deserialize)]
struct Base {
    builtin: String,
    preset: Preset,
    method: String,
    rules: String,
}

fn read_base(presets: &Path, name: &str) -> Option<(String, Preset)> {
    let base: Base = crate::files::load_json(&presets.join(name).join(BASE))?;
    let mut preset = base.preset;
    preset.name = base.builtin.clone();
    preset.method = base.method;
    preset.rules = base.rules;
    Some((base.builtin, preset))
}

fn write_base(presets: &Path, name: &str, builtin: &Preset) -> Result<(), String> {
    let path = presets.join(name).join(BASE);
    let text = serde_json::to_string_pretty(&Base {
        builtin: builtin.name.clone(),
        preset: builtin.clone(),
        method: builtin.method.clone(),
        rules: builtin.rules.clone(),
    })
    .map_err(|e| e.to_string())?;
    std::fs::write(&path, text + "\n").map_err(|e| format!("{}: {e}", path.display()))
}

/// Notes that the user's preset `name` was made as a copy of `from`: a built-in (kept as it is
/// now), or a copy of one (which built-in, and as it was then). Anything else notes nothing.
pub fn record_copy_in(presets: &Path, name: &str, from: &str) -> Result<(), String> {
    let from = from.trim();
    if let Some(builtin) = builtin()
        .into_iter()
        .find(|p| p.name.eq_ignore_ascii_case(from))
    {
        return write_base(presets, name, &builtin);
    }
    let Ok(source) = load_in(presets, from) else {
        return Ok(());
    };
    match read_base(presets, &source.name) {
        Some((_, base)) => write_base(presets, name, &base),
        None => Ok(()),
    }
}

pub fn record_copy(name: &str, from: &str) -> Result<(), String> {
    record_copy_in(&dir(), name, from)
}

/// The parts a preset is compared by: each top-level field, each edit part of its settings
/// (`values.captions`...), its method and rules. Which save it is and its approval are not parts.
fn parts_of(preset: &Preset) -> BTreeMap<String, serde_json::Value> {
    use serde_json::Value;
    let mut parts = BTreeMap::new();
    if let Ok(Value::Object(map)) = serde_json::to_value(preset) {
        for (key, value) in map {
            match (key.as_str(), value) {
                ("version" | "savedAt" | "approved", _) => {}
                ("values", Value::Object(values)) => {
                    for (part, value) in values {
                        parts.insert(format!("values.{part}"), value);
                    }
                }
                (_, value) => {
                    parts.insert(key, value);
                }
            }
        }
    }
    parts.insert("method".into(), Value::String(preset.method.clone()));
    parts.insert("rules".into(), Value::String(preset.rules.clone()));
    parts.retain(|_, v| !is_empty(v));
    parts
}

fn is_empty(value: &serde_json::Value) -> bool {
    use serde_json::Value;
    match value {
        Value::Null => true,
        Value::String(s) => s.is_empty(),
        Value::Array(a) => a.is_empty(),
        Value::Object(o) => o.is_empty(),
        _ => false,
    }
}

/// `preset` with its part `part` set to `value` (absent: taken out).
fn with_part(
    preset: &Preset,
    part: &str,
    value: Option<&serde_json::Value>,
) -> Result<Preset, String> {
    use serde_json::Value;
    let mut next = preset.clone();
    match part {
        "method" => next.method = value.and_then(Value::as_str).unwrap_or_default().into(),
        "rules" => next.rules = value.and_then(Value::as_str).unwrap_or_default().into(),
        _ => {
            let mut whole = serde_json::to_value(preset).map_err(|e| e.to_string())?;
            let map = whole.as_object_mut().ok_or("Not a preset")?;
            let (slot, key) = match part.strip_prefix("values.") {
                Some(key) => (
                    map.entry("values")
                        .or_insert_with(|| Value::Object(Default::default()))
                        .as_object_mut()
                        .ok_or("Not a preset")?,
                    key,
                ),
                None => (map, part),
            };
            match value {
                Some(value) => slot.insert(key.to_string(), value.clone()),
                None => slot.remove(key),
            };
            let mut read: Preset = serde_json::from_value(whole).map_err(|e| e.to_string())?;
            read.name.clone_from(&preset.name);
            read.method.clone_from(&preset.method);
            read.rules.clone_from(&preset.rules);
            next = read;
        }
    }
    Ok(next)
}

/// A part's name in plain words.
fn part_label(part: &str) -> String {
    let words = match part {
        "description" => "When to use it",
        "style" => "Style",
        "short" => "How a new short looks",
        "choices" => "The method's choices",
        "kinds" => "Graphic kinds",
        "parts" => "What each part of the video gets",
        "playbook" => "How the graphics are used",
        "faceless" => "Faceless genre",
        "method" => "The agent's method",
        "rules" => "Rules",
        "exceptions" => "Exceptions",
        "checks" => "Checks before export",
        "values.captions" => "Captions",
        "values.layout" => "Layout",
        "values.layouts" => "Layouts",
        "values.zoomSettings" => "Zooms",
        "values.audio" => "Sound",
        "values.cleanup" => "Clean-up",
        "values.export" => "Export",
        other => return other.strip_prefix("values.").unwrap_or(other).to_string(),
    };
    words.to_string()
}

/// What changed in the built-in a saved preset was copied from, since it was copied.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Newer {
    pub builtin: String,
    pub parts: Vec<NewerPart>,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NewerPart {
    pub part: String,
    pub label: String,
    /// The saved preset changed this part too: taking the built-in's loses that change, so it
    /// is taken only when asked for by name.
    pub yours: bool,
}

/// What the built-in that preset `name` was copied from changed since, part by part, leaving
/// out parts the preset already has the same as the built-in now. None when nothing did, or
/// the preset is no copy of a built-in.
pub fn newer_in(presets: &Path, name: &str) -> Option<Newer> {
    let current = load_in(presets, name).ok()?;
    if is_builtin(&current.name) {
        return None;
    }
    let (builtin_name, base) = read_base(presets, &current.name)?;
    let now = builtin().into_iter().find(|p| p.name == builtin_name)?;
    let (base, now, mine) = (parts_of(&base), parts_of(&now), parts_of(&current));
    let keys: std::collections::BTreeSet<&String> = base.keys().chain(now.keys()).collect();
    let parts: Vec<NewerPart> = keys
        .into_iter()
        .filter(|k| base.get(*k) != now.get(*k) && mine.get(*k) != now.get(*k))
        .map(|k| NewerPart {
            part: k.clone(),
            label: part_label(k),
            yours: mine.get(k) != base.get(k),
        })
        .collect();
    (!parts.is_empty()).then_some(Newer {
        builtin: builtin_name,
        parts,
    })
}

pub fn newer(name: &str) -> Option<Newer> {
    newer_in(&dir(), name)
}

/// Takes what the built-in changed into preset `name`, as a new version: `parts` by name, or
/// (none given) every changed part the preset didn't change itself. Taking them all, it is
/// compared with the built-in as it is now from then on (the parts it changed too are its own);
/// taking parts by name, only those are, so the rest are still offered. Returns the preset and
/// the labels of the parts taken.
pub fn take_builtin_in(
    presets: &Path,
    name: &str,
    parts: Option<&[String]>,
) -> Result<(Preset, Vec<String>), String> {
    let current = load_in(presets, name)?;
    let newer = newer_in(presets, &current.name)
        .ok_or_else(|| format!("{} has nothing newer to take", current.name))?;
    let now = builtin()
        .into_iter()
        .find(|p| p.name == newer.builtin)
        .ok_or_else(|| format!("There is no built-in {} any more", newer.builtin))?;
    let chosen: Vec<&NewerPart> = match parts {
        Some(wanted) => {
            for part in wanted {
                if !newer.parts.iter().any(|p| &p.part == part) {
                    return Err(format!(
                        "{} didn't change \"{part}\" (it changed: {})",
                        newer.builtin,
                        newer
                            .parts
                            .iter()
                            .map(|p| p.part.as_str())
                            .collect::<Vec<_>>()
                            .join(", ")
                    ));
                }
            }
            newer
                .parts
                .iter()
                .filter(|p| wanted.contains(&p.part))
                .collect()
        }
        None => newer.parts.iter().filter(|p| !p.yours).collect(),
    };
    if chosen.is_empty() {
        return Err(format!(
            "{} changed only parts you changed too: take them by name",
            newer.builtin
        ));
    }
    let theirs = parts_of(&now);
    let mut next = current.clone();
    for part in &chosen {
        next = with_part(&next, &part.part, theirs.get(&part.part))?;
    }
    let saved = save_in(
        presets,
        &PresetInput {
            name: current.name.clone(),
            previous: Some(current.name.clone()),
            method: next.method.clone(),
            rules: next.rules.clone(),
            preset: next,
        },
    )?;
    // Taken by name: the built-in as it was, with only those parts as they are now.
    let base = match (parts, read_base(presets, &saved.name)) {
        (Some(_), Some((_, mut base))) => {
            for part in &chosen {
                base = with_part(&base, &part.part, theirs.get(&part.part))?;
            }
            base
        }
        _ => now,
    };
    write_base(presets, &saved.name, &base)?;
    Ok((saved, chosen.iter().map(|p| p.label.clone()).collect()))
}

pub fn take_builtin(name: &str, parts: Option<&[String]>) -> Result<(Preset, Vec<String>), String> {
    take_builtin_in(&dir(), name, parts)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(name: &str) -> PresetInput {
        PresetInput {
            name: name.into(),
            previous: None,
            preset: Preset {
                description: "Mine".into(),
                ..Preset::default()
            },
            method: "# Steps\n".into(),
            rules: "Never cut the intro.\n".into(),
        }
    }

    /// A copy of GTA 6 made when the built-in had an older method and fewer checks.
    fn old_copy(presets: &Path) -> Preset {
        let gta = load_in(presets, "GTA 6").unwrap();
        let mut copy = gta.clone();
        copy.description = "My own GTA".into();
        save_in(
            presets,
            &PresetInput {
                name: "My gta 6".into(),
                previous: None,
                method: copy.method.clone(),
                rules: "Keep the crashes.\n".into(),
                preset: copy,
            },
        )
        .unwrap();
        record_copy_in(presets, "My gta 6", "GTA 6").unwrap();
        // The built-in as it was then: another method, no checks, its own description.
        let mut then = gta;
        then.method = "# Old steps\n".into();
        then.checks = vec!["An old check".into()];
        then.description = "Older words".into();
        write_base(presets, "My gta 6", &then).unwrap();
        // The copy was saved with the old method too.
        let mut mine = load_in(presets, "My gta 6").unwrap();
        mine.method = then.method.clone();
        mine.checks = then.checks.clone();
        save_in(
            presets,
            &PresetInput {
                name: "My gta 6".into(),
                previous: Some("My gta 6".into()),
                method: mine.method.clone(),
                rules: mine.rules.clone(),
                preset: mine.clone(),
            },
        )
        .unwrap()
    }

    /// ORG-2: a copy says what its built-in changed since, and takes it as a new version,
    /// keeping what the user changed unless asked.
    #[test]
    fn a_copy_takes_what_its_builtin_changed_since() {
        let dir = tempfile::tempdir().unwrap();
        let presets = dir.path();
        let gta = load_in(presets, "GTA 6").unwrap();
        let before = old_copy(presets);
        let newer = newer_in(presets, "My gta 6").unwrap();
        assert_eq!(newer.builtin, "GTA 6");
        let listed: Vec<(&str, bool)> = newer
            .parts
            .iter()
            .map(|p| (p.part.as_str(), p.yours))
            .collect();
        assert_eq!(
            listed,
            [("checks", false), ("description", true), ("method", false)]
        );
        assert_eq!(newer.parts[2].label, "The agent's method");
        assert!(newer_in(presets, "GTA 6").is_none());

        let (taken, labels) = take_builtin_in(presets, "My gta 6", None).unwrap();
        assert_eq!(labels, ["Checks before export", "The agent's method"]);
        assert_eq!(taken.method, gta.method);
        assert_eq!(taken.checks, gta.checks);
        // The user's own words and rules stay.
        assert_eq!(taken.description, "My own GTA");
        assert_eq!(taken.rules, "Keep the crashes.\n");
        assert_eq!(taken.version, before.version + 1);
        // Compared with the built-in as it is now: nothing newer, and a restore can undo it.
        assert!(newer_in(presets, "My gta 6").is_none());
        assert!(take_builtin_in(presets, "My gta 6", None).is_err());
        let back = restore_in(presets, "My gta 6", before.version).unwrap();
        assert_eq!(back.method, "# Old steps\n");
    }

    #[test]
    fn a_part_the_user_changed_is_taken_only_by_name() {
        let dir = tempfile::tempdir().unwrap();
        let presets = dir.path();
        old_copy(presets);
        assert!(
            take_builtin_in(presets, "My gta 6", Some(&["rules".into()]))
                .unwrap_err()
                .contains("didn't change")
        );
        let (taken, labels) =
            take_builtin_in(presets, "My gta 6", Some(&["description".into()])).unwrap();
        assert_eq!(labels, ["When to use it"]);
        assert_eq!(
            taken.description,
            load_in(presets, "GTA 6").unwrap().description
        );
        // What wasn't taken is still offered: taking one part loses no other.
        let left: Vec<(String, bool)> = newer_in(presets, "My gta 6")
            .unwrap()
            .parts
            .into_iter()
            .map(|p| (p.part, p.yours))
            .collect();
        assert_eq!(
            left,
            [("checks".to_string(), false), ("method".to_string(), false)]
        );
        assert_eq!(taken.method, "# Old steps\n");
        // Taking the rest leaves nothing newer.
        let (_, labels) = take_builtin_in(presets, "My gta 6", None).unwrap();
        assert_eq!(labels, ["Checks before export", "The agent's method"]);
        assert!(newer_in(presets, "My gta 6").is_none());
    }

    /// With only parts the user changed too left, taking "them all" takes nothing and keeps
    /// the offer, instead of dropping it quietly.
    #[test]
    fn taking_all_with_only_the_users_parts_left_refuses() {
        let dir = tempfile::tempdir().unwrap();
        let presets = dir.path();
        old_copy(presets);
        take_builtin_in(
            presets,
            "My gta 6",
            Some(&["checks".into(), "method".into()]),
        )
        .unwrap();
        let error = take_builtin_in(presets, "My gta 6", None).unwrap_err();
        assert!(error.contains("take them by name"), "{error}");
        let left = newer_in(presets, "My gta 6").unwrap();
        assert_eq!(left.parts.len(), 1);
        assert_eq!(left.parts[0].part, "description");
    }

    /// A copy of a copy is compared with the built-in the first was made from; a preset made
    /// from scratch says nothing.
    #[test]
    fn a_copy_of_a_copy_knows_its_builtin() {
        let dir = tempfile::tempdir().unwrap();
        let presets = dir.path();
        let first = old_copy(presets);
        save_in(
            presets,
            &PresetInput {
                name: "Racing".into(),
                previous: None,
                method: first.method.clone(),
                rules: first.rules.clone(),
                preset: first,
            },
        )
        .unwrap();
        record_copy_in(presets, "Racing", "My gta 6").unwrap();
        assert_eq!(newer_in(presets, "Racing").unwrap().builtin, "GTA 6");
        save_in(presets, &input("Mine")).unwrap();
        record_copy_in(presets, "Mine", "Racing long").unwrap();
        assert!(newer_in(presets, "Mine").is_none());
    }

    /// ORG-2: a removed preset waits, and comes back with its versions and old names.
    #[test]
    fn a_removed_preset_can_be_brought_back() {
        let dir = tempfile::tempdir().unwrap();
        let presets = dir.path();
        save_in(presets, &input("Racing")).unwrap();
        let mut renamed = input("Racing long");
        renamed.previous = Some("Racing".into());
        renamed.rules = "Other\n".into();
        save_in(presets, &renamed).unwrap();
        remove_in(presets, "Racing long").unwrap();
        assert!(load_in(presets, "Racing").is_err());
        assert_eq!(list_in(presets).len(), builtin().len());
        let removed = removed_in(presets);
        assert_eq!(removed.len(), 1);
        assert_eq!(removed[0].name, "Racing long");
        // Not over a preset that took its name meanwhile.
        save_in(presets, &input("Racing long")).unwrap();
        assert!(bring_back_in(presets, &removed[0].id)
            .unwrap_err()
            .contains("rename that one first"));
        remove_in(presets, "Racing long").unwrap();
        let back = bring_back_in(presets, &removed[0].id).unwrap();
        assert_eq!((back.name.as_str(), back.version), ("Racing long", 2));
        assert_eq!(versions_in(presets, "Racing long").unwrap().len(), 2);
        // A project that stored the first name finds it again.
        assert_eq!(load_in(presets, "Racing").unwrap().name, "Racing long");
        assert_eq!(removed_in(presets).len(), 1);
    }

    /// `preset` lists "gta-6"; `library` and the rest find it by that too (G5 dogfood).
    #[test]
    fn a_preset_is_found_as_the_preset_list_writes_it() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(load_in(dir.path(), "gta-6").unwrap().name, "GTA 6");
        assert_eq!(
            load_in(dir.path(), "Faceless-short").unwrap().name,
            "Faceless short"
        );
        assert!(load_in(dir.path(), "gta-6-2")
            .unwrap_err()
            .contains("There is no preset"));
    }

    #[test]
    fn each_change_is_a_version_that_can_be_restored() {
        let dir = tempfile::tempdir().unwrap();
        let presets = dir.path();
        let saved = save_in(presets, &input("Mine")).unwrap();
        assert_eq!(saved.version, 1);
        assert!(!saved.saved_at.is_empty());

        // Saved again unchanged: no new version.
        let mut again = input("Mine");
        again.previous = Some("Mine".into());
        assert_eq!(save_in(presets, &again).unwrap().version, 1);
        assert_eq!(versions_in(presets, "Mine").unwrap().len(), 1);

        // A change: the old one is kept, whichever part changed.
        let mut changed = again.clone();
        changed.preset.checks = vec!["The intro is under 20 s".into()];
        changed.rules = "Keep the intro.\n".into();
        assert_eq!(save_in(presets, &changed).unwrap().version, 2);
        let listed = versions_in(presets, "Mine").unwrap();
        assert_eq!(
            listed
                .iter()
                .map(|v| (v.version, v.current))
                .collect::<Vec<_>>(),
            [(2, true), (1, false)]
        );
        assert!(
            listed[0].summary.contains("The intro is under 20 s"),
            "{}",
            listed[0].summary
        );

        // Restored: version 1's content, as version 3, with version 2 still there.
        let back = restore_in(presets, "Mine", 1).unwrap();
        assert_eq!(back.version, 3);
        assert_eq!(back.rules, "Never cut the intro.\n");
        assert!(back.checks.is_empty());
        assert_eq!(load_in(presets, "Mine").unwrap().version, 3);
        assert_eq!(
            versions_in(presets, "Mine")
                .unwrap()
                .iter()
                .map(|v| v.version)
                .collect::<Vec<_>>(),
            [3, 2, 1]
        );
        assert!(restore_in(presets, "Mine", 3)
            .unwrap_err()
            .contains("already"));
        assert!(restore_in(presets, "Mine", 9)
            .unwrap_err()
            .contains("no version"));
        assert!(restore_in(presets, "Tutorial", 1).is_err());

        // A rename takes its versions along; a preset's versions aren't presets of their own.
        let mut renamed = changed.clone();
        renamed.name = "Ours".into();
        renamed.previous = Some("Mine".into());
        assert_eq!(save_in(presets, &renamed).unwrap().version, 4);
        assert_eq!(versions_in(presets, "Ours").unwrap().len(), 4);
        assert_eq!(list_in(presets).len(), builtin().len() + 1);
    }

    #[test]
    fn only_so_many_versions_are_kept() {
        let dir = tempfile::tempdir().unwrap();
        let presets = dir.path();
        save_in(presets, &input("Mine")).unwrap();
        for n in 0..MAX_VERSIONS + 5 {
            let mut next = input("Mine");
            next.previous = Some("Mine".into());
            next.rules = format!("Rule {n}\n");
            save_in(presets, &next).unwrap();
        }
        let listed = versions_in(presets, "Mine").unwrap();
        // The current one, and the limit of those before it.
        assert_eq!(listed.len(), MAX_VERSIONS + 1);
        assert_eq!(listed[0].version as usize, MAX_VERSIONS + 6);
    }

    #[test]
    fn presets_are_saved_listed_renamed_and_removed() {
        let dir = tempfile::tempdir().unwrap();
        let presets = dir.path();
        let mut first = input("Racing");
        first.preset.values = serde_json::json!({ "captions": { "enabled": true } })
            .as_object()
            .cloned()
            .unwrap();
        save_in(presets, &first).unwrap();
        let loaded = load_in(presets, "racing").unwrap();
        assert_eq!(loaded.name, "Racing");
        assert_eq!(loaded.rules, "Never cut the intro.\n");
        assert_eq!(loaded.values["captions"]["enabled"], true);
        assert!(save_in(presets, &input("Racing"))
            .unwrap_err()
            .contains("already"));
        let mut renamed = input("Racing long");
        renamed.previous = Some("Racing".into());
        save_in(presets, &renamed).unwrap();
        let names: Vec<String> = list_in(presets).into_iter().map(|p| p.name).collect();
        assert_eq!(
            names,
            [
                "Tutorial",
                "Gaming",
                "Shorts",
                "Clips",
                "Faceless long",
                "Faceless short",
                "Stickman long",
                "Stickman short",
                "GTA 6",
                "Racing long"
            ]
        );
        // Projects that stored the old name still find it.
        assert_eq!(load_in(presets, "racing").unwrap().name, "Racing long");
        for bad in ["", "../x", "Tutorial", "clips"] {
            assert!(save_in(presets, &input(bad)).is_err(), "{bad:?}");
        }
        let mut wrong = input("Bad");
        wrong.preset.values = serde_json::json!({ "captions": { "fontSizePct": 99 } })
            .as_object()
            .cloned()
            .unwrap();
        assert!(save_in(presets, &wrong).is_err());
        wrong.preset.values = serde_json::json!({ "shorts": [] })
            .as_object()
            .cloned()
            .unwrap();
        assert!(save_in(presets, &wrong).is_err());
        // A new preset may take an old name, which is its own from then on.
        save_in(presets, &input("Racing")).unwrap();
        assert_eq!(load_in(presets, "Racing").unwrap().name, "Racing");
        remove_in(presets, "Racing").unwrap();
        remove_in(presets, "Racing long").unwrap();
        assert!(load_in(presets, "Racing long").is_err());
        assert!(remove_in(presets, "Tutorial").is_err());
    }
}
