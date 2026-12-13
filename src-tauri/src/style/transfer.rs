//! A style as one file (UI-17): `<name>.aerostyle` holds its `style.json`, `design.md`, logo,
//! references and the parts of the user's own it joins (palette, type and surface with its font
//! files, motion pack with its verbs, ground), so another computer gets the same look. It is
//! gzipped JSON with the files in base64. Graphics of its kinds and sounds of its cues are named,
//! not carried: an import lists the ones this computer lacks.
use super::parts::{self, Kind};
use super::{is_builtin, store, Style};
use base64::Engine;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::Read;
use std::path::{Path, PathBuf};

pub const EXTENSION: &str = "aerostyle";
const FORMAT: &str = "aeroedits-style";
const VERSION: u32 = 1;
/// A file in a style file, as a style takes a logo or a font (reference clips are left out).
const MAX_FILE_BYTES: u64 = 20 * 1024 * 1024;
/// The style file itself, and what it holds once unpacked.
const MAX_BUNDLE_BYTES: u64 = 200 * 1024 * 1024;
const MAX_UNPACKED_BYTES: u64 = 400 * 1024 * 1024;

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Bundle {
    format: String,
    version: u32,
    name: String,
    style: serde_json::Value,
    #[serde(default)]
    design: String,
    /// The style's own files (logo, references) by name, base64.
    #[serde(default)]
    files: BTreeMap<String, String>,
    /// The user's parts it joins; built-in parts are in every AeroEdits.
    #[serde(default)]
    parts: Vec<BundledPart>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct BundledPart {
    kind: String,
    name: String,
    part: serde_json::Value,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    script: Option<String>,
    /// A type part's font files by name, base64.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    files: BTreeMap<String, String>,
}

/// What an export wrote.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Exported {
    pub path: String,
    /// Parts of the user's own it carries ("palette Neon").
    pub parts: Vec<String>,
    /// What it could not carry, and why.
    pub left_out: Vec<String>,
}

/// What an import added.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Imported {
    /// The style's name here (another when the file's name was taken).
    pub name: String,
    /// The name in the file.
    pub was: String,
    /// Parts added ("palette Neon 2"); a part already here and the same is used as it is.
    pub parts: Vec<String>,
    /// Graphics and sounds it names that this computer lacks.
    pub missing: Vec<String>,
}

fn b64() -> base64::engine::GeneralPurpose {
    base64::engine::general_purpose::STANDARD
}

fn kind_word(kind: Kind) -> &'static str {
    match kind {
        Kind::Colours => "palette",
        Kind::Type => "type",
        Kind::Motion => "motion",
        Kind::Ground => "ground",
    }
}

fn kind_key(kind: Kind) -> &'static str {
    match kind {
        Kind::Colours => "colours",
        Kind::Type => "type",
        Kind::Motion => "motion",
        Kind::Ground => "ground",
    }
}

/// A file's bytes, or why it is left out.
fn read_small(path: &Path, what: &str) -> Result<Vec<u8>, String> {
    let size = std::fs::metadata(path)
        .map_err(|e| format!("{what}: {e}"))?
        .len();
    if size > MAX_FILE_BYTES {
        return Err(format!(
            "{what} ({} MB): over {} MB, too big for a style file",
            size.div_ceil(1024 * 1024),
            MAX_FILE_BYTES / (1024 * 1024)
        ));
    }
    std::fs::read(path).map_err(|e| format!("{what}: {e}"))
}

/// The user's part `name` of `kind`, as the file carries it.
fn bundle_part(kind: Kind, name: &str) -> Result<BundledPart, String> {
    let mut files = BTreeMap::new();
    let mut script = None;
    let part = match kind {
        Kind::Colours => serde_json::to_value(parts::palette(name)?),
        Kind::Motion => {
            let mut pack = parts::motion(name)?;
            script = pack.script.take();
            serde_json::to_value(pack)
        }
        Kind::Ground => Ok(serde_json::Value::String(parts::ground(name)?.css)),
        Kind::Type => {
            let part = parts::type_part(name)?;
            let folder = parts::type_folder(name).ok_or("A built-in has no folder")?;
            for font in [&part.fonts.title, &part.fonts.body, &part.fonts.data] {
                if let Some(file) = &font.file {
                    let bytes = read_small(&folder.join(file), &format!("font {file}"))?;
                    files.insert(file.clone(), b64().encode(bytes));
                }
            }
            serde_json::to_value(part)
        }
    }
    .map_err(|e| e.to_string())?;
    Ok(BundledPart {
        kind: kind_key(kind).into(),
        name: name.to_string(),
        part,
        script,
        files,
    })
}

/// Writes style `name` (one of the user's) to `out` as a style file; `.aerostyle` is added when
/// `out` has no extension.
pub fn export(name: &str, out: &Path) -> Result<Exported, String> {
    if is_builtin(name) {
        return Err(format!(
            "\"{name}\" is built in: every AeroEdits has it. Make a copy to export your own version"
        ));
    }
    let mut style = store::load(name)?;
    let folder = store::folder_of(&style).ok_or("A built-in has no folder")?;
    let mut files = BTreeMap::new();
    let mut left_out = Vec::new();
    if let Some(logo) = style.logo.clone() {
        match read_small(&folder.join(&logo), &format!("logo {logo}")) {
            Ok(bytes) => {
                files.insert(logo, b64().encode(bytes));
            }
            Err(why) => {
                left_out.push(why);
                style.logo = None;
            }
        }
    }
    style.references.retain(|reference| {
        let file = &reference.file;
        match read_small(&folder.join(file), &format!("reference {file}")) {
            Ok(bytes) => {
                files.insert(file.clone(), b64().encode(bytes));
                true
            }
            Err(why) => {
                left_out.push(why);
                false
            }
        }
    });

    let mut bundled = Vec::new();
    let type_part = parts::type_part(&style.parts.type_)?;
    for (kind, part) in [
        (Kind::Colours, style.parts.colours.as_str()),
        (Kind::Type, style.parts.type_.as_str()),
        (Kind::Motion, style.parts.motion.as_str()),
        (Kind::Ground, type_part.ground.as_str()),
    ] {
        if !part.is_empty() && !parts::is_builtin(kind, part) {
            bundled.push(bundle_part(kind, part)?);
        }
    }
    let bundle = Bundle {
        format: FORMAT.into(),
        version: VERSION,
        name: style.name.clone(),
        style: serde_json::to_value(&style).map_err(|e| e.to_string())?,
        design: style.design.clone(),
        files,
        parts: bundled,
    };
    let json = serde_json::to_vec(&bundle).map_err(|e| e.to_string())?;
    let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    std::io::Write::write_all(&mut encoder, &json).map_err(|e| e.to_string())?;
    let bytes = encoder.finish().map_err(|e| e.to_string())?;
    let out = if out.extension().is_none() {
        out.with_extension(EXTENSION)
    } else {
        out.to_path_buf()
    };
    crate::files::write_atomic(&out, &bytes).map_err(|e| format!("{}: {e}", out.display()))?;
    Ok(Exported {
        path: out.display().to_string(),
        parts: bundle
            .parts
            .iter()
            .filter_map(|p| {
                Some(format!(
                    "{} {}",
                    kind_word(Kind::parse(&p.kind).ok()?),
                    p.name
                ))
            })
            .collect(),
        left_out,
    })
}

fn read_bundle(path: &Path) -> Result<Bundle, String> {
    let not_ours = || format!("{} is not a style file from AeroEdits", path.display());
    let size = std::fs::metadata(path)
        .map_err(|e| format!("{}: {e}", path.display()))?
        .len();
    if size > MAX_BUNDLE_BYTES {
        return Err(format!("{} is too big for a style file", path.display()));
    }
    let file = std::fs::File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut json = Vec::new();
    flate2::read::GzDecoder::new(file)
        .take(MAX_UNPACKED_BYTES + 1)
        .read_to_end(&mut json)
        .map_err(|_| not_ours())?;
    if json.len() as u64 > MAX_UNPACKED_BYTES {
        return Err(format!("{} is too big for a style file", path.display()));
    }
    let bundle: Bundle = serde_json::from_slice(&json).map_err(|_| not_ours())?;
    if bundle.format != FORMAT {
        return Err(not_ours());
    }
    if bundle.version > VERSION {
        return Err(format!(
            "{} was made by a newer AeroEdits: update this one to import it",
            path.display()
        ));
    }
    Ok(bundle)
}

/// Writes the file's `files` into `into`, each a plain name, and answers their paths.
fn unpack(
    files: &BTreeMap<String, String>,
    into: &Path,
) -> Result<BTreeMap<String, PathBuf>, String> {
    let mut paths = BTreeMap::new();
    for (name, data) in files {
        if !store::plain_file(name) {
            return Err(format!("The style file holds a bad file name \"{name}\""));
        }
        let bytes = b64()
            .decode(data)
            .map_err(|_| format!("The style file's {name} is damaged"))?;
        let path = into.join(name);
        std::fs::write(&path, bytes).map_err(|e| format!("{}: {e}", path.display()))?;
        paths.insert(name.clone(), path);
    }
    Ok(paths)
}

/// `name`, or `name 2`, `name 3`… the first that `taken` says is free (at most 40 characters).
fn free_name(name: &str, taken: impl Fn(&str) -> bool) -> Result<String, String> {
    if !taken(name) {
        return Ok(name.to_string());
    }
    for n in 2..100 {
        let suffix = format!(" {n}");
        let keep = 40 - suffix.len();
        let stem: String = name.chars().take(keep).collect();
        let candidate = format!("{}{suffix}", stem.trim_end());
        if !taken(&candidate) {
            return Ok(candidate);
        }
    }
    Err(format!("Too many styles or parts called \"{name}\""))
}

fn part_exists(kind: Kind, name: &str) -> bool {
    parts::names(kind)
        .iter()
        .any(|n| n.eq_ignore_ascii_case(name))
}

/// Whether the user's part `name` here is the one the file carries: the same values, verbs and
/// font files.
fn same_part(kind: Kind, name: &str, carried: &BundledPart) -> bool {
    match bundle_part(kind, name) {
        Ok(here) => {
            let decoded = |files: &BTreeMap<String, String>| -> BTreeMap<String, Vec<u8>> {
                files
                    .iter()
                    .map(|(k, v)| (k.clone(), b64().decode(v).unwrap_or_default()))
                    .collect()
            };
            normalized(kind, &carried.part).as_ref() == Some(&here.part)
                && here.script == carried.script
                && decoded(&here.files) == decoded(&carried.files)
        }
        Err(_) => false,
    }
}

/// The carried part read as its kind and written back, so it compares with one read here.
fn normalized(kind: Kind, part: &serde_json::Value) -> Option<serde_json::Value> {
    match kind {
        Kind::Colours => serde_json::to_value(
            serde_json::from_value::<parts::Palette>(part.clone())
                .ok()?
                .normalized(),
        )
        .ok(),
        Kind::Motion => {
            serde_json::to_value(serde_json::from_value::<parts::MotionPack>(part.clone()).ok()?)
                .ok()
        }
        Kind::Type => {
            serde_json::to_value(serde_json::from_value::<parts::TypePart>(part.clone()).ok()?).ok()
        }
        Kind::Ground => Some(serde_json::Value::String(part.as_str()?.trim().to_string())),
    }
}

/// Adds the style in the style file at `path`, with the parts it carries, under its own name
/// (or `<name> 2` when that is taken). A part already here with the same name is used when it is
/// the same, else the carried one is added under a free name.
pub fn import(path: &Path) -> Result<Imported, String> {
    let bundle = read_bundle(path)?;
    let styles = store::dir();
    std::fs::create_dir_all(&styles).map_err(|e| format!("{}: {e}", styles.display()))?;
    let scratch = tempfile::Builder::new()
        .prefix(".import-")
        .tempdir_in(&styles)
        .map_err(|e| format!("{}: {e}", styles.display()))?;

    // Grounds first: a type part names its ground.
    let order = |p: &BundledPart| match Kind::parse(&p.kind) {
        Ok(Kind::Ground) => 0,
        Ok(Kind::Type) => 2,
        _ => 1,
    };
    let mut carried: Vec<&BundledPart> = bundle.parts.iter().collect();
    carried.sort_by_key(|p| order(p));
    let mut renamed: BTreeMap<(&'static str, String), String> = BTreeMap::new();
    let mut added = Vec::new();
    for part in carried {
        let kind = Kind::parse(&part.kind)?;
        parts::check_name(&part.name)?;
        if parts::is_builtin(kind, &part.name) {
            continue;
        }
        let name = if part_exists(kind, &part.name) {
            if same_part(kind, &part.name, part) {
                continue;
            }
            free_name(&part.name, |n| {
                part_exists(kind, n) || parts::is_builtin(kind, n)
            })?
        } else {
            part.name.clone()
        };
        let mut value = part.part.clone();
        if kind == Kind::Type {
            let folder = scratch.path().join(format!("type-{}", added.len()));
            std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
            let files = unpack(&part.files, &folder)?;
            let mut type_part: parts::TypePart =
                serde_json::from_value(value).map_err(|e| format!("Not a type part: {e}"))?;
            if let Some(ground) = renamed.get(&("ground", type_part.ground.clone())) {
                type_part.ground = ground.clone();
            }
            let fonts = &mut type_part.fonts;
            for font in [&mut fonts.title, &mut fonts.body, &mut fonts.data] {
                if let Some(file) = &font.file {
                    let path = files
                        .get(file)
                        .ok_or_else(|| format!("The style file lacks the font {file}"))?;
                    font.file = Some(path.display().to_string());
                }
            }
            value = serde_json::to_value(type_part).map_err(|e| e.to_string())?;
        }
        parts::save(&parts::PartInput {
            kind: part.kind.clone(),
            name: name.clone(),
            part: value,
            script: part.script.clone(),
        })?;
        added.push(format!("{} {name}", kind_word(kind)));
        if name != part.name {
            renamed.insert((kind_key(kind), part.name.clone()), name);
        }
    }

    let mut style: Style = serde_json::from_value(bundle.style.clone())
        .map_err(|e| format!("The style file's style is damaged: {e}"))?;
    for (key, slot) in [
        ("colours", &mut style.parts.colours),
        ("type", &mut style.parts.type_),
        ("motion", &mut style.parts.motion),
    ] {
        if let Some(name) = renamed.get(&(key, slot.clone())) {
            *slot = name.clone();
        }
    }
    let files_dir = scratch.path().join("files");
    std::fs::create_dir_all(&files_dir).map_err(|e| e.to_string())?;
    let files = unpack(&bundle.files, &files_dir)?;
    let full = |file: &str| -> Result<String, String> {
        files
            .get(file)
            .map(|p| p.display().to_string())
            .ok_or_else(|| format!("The style file lacks its {file}"))
    };
    if let Some(logo) = style.logo.clone() {
        style.logo = Some(full(&logo)?);
    }
    for reference in &mut style.references {
        reference.file = full(&reference.file)?;
    }
    let was = bundle.name.trim().to_string();
    store::check_name(&was)?;
    let own = store::list_in(&styles);
    let name = free_name(&was, |n| {
        is_builtin(n)
            || own.iter().any(|s| s.name.eq_ignore_ascii_case(n))
            || styles.join(n).exists()
    })?;
    let saved = store::save_in(
        &styles,
        &store::StyleInput {
            name: name.clone(),
            previous: None,
            style,
            design: Some(bundle.design.clone()),
        },
    )?;

    let library = crate::graphics::library::dir();
    let sounds = crate::sound_library::dir();
    let mut missing = Vec::new();
    for kind in &saved.kinds {
        for graphic in &kind.graphics {
            if crate::graphics::templates::find(graphic).is_err()
                && crate::graphics::library::find(&library, graphic).is_err()
            {
                missing.push(format!("graphic \"{graphic}\" (scene type {})", kind.name));
            }
        }
    }
    for cue in &saved.sound.cues {
        if crate::sound_library::find(&sounds, &cue.sound).is_err() {
            missing.push(format!("sound \"{}\" ({})", cue.sound, cue.role));
        }
    }
    Ok(Imported {
        name: saved.name,
        was,
        parts: added,
        missing,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::style::{builtin, Reference};

    fn unique(stem: &str) -> String {
        format!("{stem} {}", &uuid::Uuid::new_v4().simple().to_string()[..6])
    }

    /// A style of the user's joining a palette, a type part with a font file and ground, and a
    /// motion pack with verbs, all the user's, with a logo and a reference.
    fn saved_style(dir: &Path) -> (Style, [String; 4]) {
        let [palette, type_, motion, ground] =
            [unique("pal"), unique("type"), unique("mot"), unique("gnd")];
        let mut colours = parts::view().colours[0].part.clone();
        colours.label = "Neon".into();
        colours.light.accent = "#FF00AA".into();
        parts::save(&parts::PartInput {
            kind: "colours".into(),
            name: palette.clone(),
            part: serde_json::to_value(&colours).unwrap(),
            script: None,
        })
        .unwrap();
        parts::save(&parts::PartInput {
            kind: "ground".into(),
            name: ground.clone(),
            part: serde_json::json!("linear-gradient(#000, #111)"),
            script: None,
        })
        .unwrap();
        let font = dir.join("Font.woff2");
        std::fs::write(&font, b"wOF2 not really a font").unwrap();
        let mut type_part = parts::type_part("app").unwrap();
        type_part.ground = ground.clone();
        type_part.fonts.title.family = "Made Up".into();
        type_part.fonts.title.file = Some(font.display().to_string());
        parts::save(&parts::PartInput {
            kind: "type".into(),
            name: type_.clone(),
            part: serde_json::to_value(&type_part).unwrap(),
            script: None,
        })
        .unwrap();
        let pack = parts::motion("snappy").unwrap();
        parts::save(&parts::PartInput {
            kind: "motion".into(),
            name: motion.clone(),
            part: serde_json::to_value(&pack).unwrap(),
            script: Some("window.__aeroMotionVerbs = { idle() {} };".into()),
        })
        .unwrap();

        let logo = dir.join("logo.png");
        std::fs::write(&logo, b"\x89PNG logo").unwrap();
        let reference = dir.join("ref.jpg");
        std::fs::write(&reference, b"\xFF\xD8 a frame").unwrap();
        let mut style = builtin().remove(0);
        style.parts.colours = palette.clone();
        style.parts.type_ = type_.clone();
        style.parts.motion = motion.clone();
        style.logo = Some(logo.display().to_string());
        style.references = vec![Reference {
            file: reference.display().to_string(),
            note: "the opening".into(),
            thumbnail: false,
        }];
        style.rules = vec!["Never an opaque card over the face.".into()];
        let name = unique("Exported");
        let saved = store::save(&store::StyleInput {
            name,
            previous: None,
            style,
            design: Some("# Design\n\nBright and loud.".into()),
        })
        .unwrap();
        (saved, [palette, type_, motion, ground])
    }

    #[test]
    fn an_exported_style_imports_as_the_same_style() {
        let dir = tempfile::tempdir().unwrap();
        let (style, names) = saved_style(dir.path());
        let out = dir.path().join("mine");
        let exported = export(&style.name, &out).unwrap();
        assert!(
            exported.path.ends_with("mine.aerostyle"),
            "{}",
            exported.path
        );
        assert_eq!(exported.parts.len(), 4, "{:?}", exported.parts);
        assert!(exported.left_out.is_empty());

        // On this computer every part is already here and the same, so only the style is new.
        let imported = import(Path::new(&exported.path)).unwrap();
        assert_eq!(imported.was, style.name);
        assert_eq!(imported.name, format!("{} 2", style.name));
        assert!(imported.parts.is_empty(), "{:?}", imported.parts);
        let copy = store::load(&imported.name).unwrap();
        assert_eq!(copy.parts, style.parts);
        assert_eq!(copy.design, style.design);
        assert_eq!(copy.rules, style.rules);
        assert_eq!(copy.references[0].note, "the opening");
        let folder = store::dir().join(&copy.name);
        assert_eq!(
            std::fs::read(folder.join(copy.logo.as_ref().unwrap())).unwrap(),
            b"\x89PNG logo"
        );
        assert_eq!(
            std::fs::read(folder.join(&copy.references[0].file)).unwrap(),
            b"\xFF\xD8 a frame"
        );
        // Everything but its name is what was exported: the card draws the same.
        let mut same = copy.clone();
        same.name = style.name.clone();
        assert_eq!(
            serde_json::to_value(&same).unwrap(),
            serde_json::to_value(&style).unwrap()
        );

        // Another computer has a different palette under the same name: the carried one is
        // added beside it, and the style joins that one.
        let mut other = parts::palette(&names[0]).unwrap();
        other.light.accent = "#00FF00".into();
        parts::save(&parts::PartInput {
            kind: "colours".into(),
            name: names[0].clone(),
            part: serde_json::to_value(&other).unwrap(),
            script: None,
        })
        .unwrap();
        let again = import(Path::new(&exported.path)).unwrap();
        let palette = format!("{} 2", names[0]);
        assert_eq!(again.parts, [format!("palette {palette}")]);
        let joined = store::load(&again.name).unwrap();
        assert_eq!(joined.parts.colours, palette);
        assert_eq!(parts::palette(&palette).unwrap().light.accent, "#FF00AA");
        assert_eq!(joined.parts.type_, names[1]);
    }

    #[test]
    fn a_missing_part_is_added_with_its_files_and_verbs() {
        let dir = tempfile::tempdir().unwrap();
        let (style, [_, type_, motion, ground]) = saved_style(dir.path());
        let exported = export(&style.name, &dir.path().join("x.aerostyle")).unwrap();
        // As on a computer without them.
        std::fs::remove_dir_all(parts::dir(Kind::Type).join(&type_)).unwrap();
        std::fs::remove_file(parts::dir(Kind::Motion).join(format!("{motion}.json"))).unwrap();
        std::fs::remove_file(parts::dir(Kind::Motion).join(format!("{motion}.js"))).unwrap();
        std::fs::remove_file(parts::dir(Kind::Ground).join(format!("{ground}.css"))).unwrap();
        let imported = import(Path::new(&exported.path)).unwrap();
        assert_eq!(imported.parts.len(), 3, "{:?}", imported.parts);
        let part = parts::type_part(&type_).unwrap();
        assert_eq!(part.ground, ground);
        let font = parts::type_folder(&type_)
            .unwrap()
            .join(part.fonts.title.file.unwrap());
        assert_eq!(std::fs::read(font).unwrap(), b"wOF2 not really a font");
        assert!(parts::motion(&motion)
            .unwrap()
            .script
            .unwrap()
            .contains("idle"));
        assert_eq!(
            parts::ground(&ground).unwrap().css,
            "linear-gradient(#000, #111)"
        );
    }

    #[test]
    fn built_ins_and_other_files_are_refused() {
        let dir = tempfile::tempdir().unwrap();
        let builtin = builtin().remove(0).name;
        assert!(export(&builtin, &dir.path().join("b"))
            .unwrap_err()
            .contains("built in"));
        let junk = dir.path().join("junk.aerostyle");
        std::fs::write(&junk, b"hello").unwrap();
        assert!(import(&junk).unwrap_err().contains("not a style file"));
        let json = serde_json::json!({ "format": "aeroedits-style", "version": 9, "name": "x", "style": {} });
        let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        std::io::Write::write_all(&mut encoder, json.to_string().as_bytes()).unwrap();
        std::fs::write(&junk, encoder.finish().unwrap()).unwrap();
        assert!(import(&junk).unwrap_err().contains("newer AeroEdits"));
    }

    #[test]
    fn a_bad_file_name_in_a_style_file_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let files = BTreeMap::from([("../escape.png".to_string(), b64().encode(b"x"))]);
        assert!(unpack(&files, dir.path())
            .unwrap_err()
            .contains("bad file name"));
        assert!(!dir.path().parent().unwrap().join("escape.png").exists());
    }

    #[test]
    fn a_free_name_counts_up_within_forty_characters() {
        assert_eq!(free_name("A", |n| n == "A").unwrap(), "A 2");
        assert_eq!(free_name("A", |n| n == "A" || n == "A 2").unwrap(), "A 3");
        let long = "x".repeat(40);
        let free = free_name(&long, |n| n == long).unwrap();
        assert_eq!(free.chars().count(), 40);
        assert!(free.ends_with(" 2"));
    }
}
