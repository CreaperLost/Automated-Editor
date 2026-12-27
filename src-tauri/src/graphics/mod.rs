//! Motion graphics: HyperFrames compositions kept as editable source in the project and
//! rendered by the app for the canvas they play on.
//!
//! A graphic is an asset ([`AssetKind::Graphic`]) whose path is its folder,
//! `<project>/graphics/<asset id>/`: an `index.html` composition (and any files it uses) plus
//! `graphic.json` with its name, the template it came from and its variable values. The folder
//! is the source and is never written by a render. Renders are a cache (see [`render`]), one per
//! canvas size and length, so the same graphic plays full screen in a 16:9 video and in a 9:16
//! short. On the timeline a graphic is drawn over everything (captions too) and is never cut
//! into (see `sequence::edit`).
pub mod clear;
pub mod depth;
pub mod gate;
pub mod gsap;
pub mod library;
pub mod live;
pub mod look;
pub mod pictures;
pub mod place;
pub mod render;
pub mod restyle;
pub mod runtime;
pub mod site;
pub mod templates;
pub mod three;
pub mod versions;
pub mod window;

use crate::sequence::{Asset, AssetKind, Role, Stream, StreamKind, IMAGE_MAX_US};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::path::{Path, PathBuf};

pub const GRAPHICS_DIR: &str = "graphics";
pub const SOURCE_FILE: &str = "graphic.json";
pub const ENTRY: &str = "index.html";
/// Rendered graphics, by asset: `<project>/assets/graphics/<asset id>/`.
pub const CACHE_DIR: &str = "assets/graphics";
const MAX_SOURCE_BYTES: u64 = 64 * 1024 * 1024;
const MAX_NAME_CHARS: usize = 80;

/// What `graphic.json` holds.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GraphicSource {
    pub name: String,
    /// The template it was made from, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub template: Option<String>,
    /// Values for the composition's declared variables; missing ones use its defaults.
    #[serde(default)]
    pub variables: Map<String, Value>,
    /// The style it uses: absent for the project's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style: Option<String>,
    /// Look tokens of its own over the video's (`radius`, `ease`...): shown as overrides.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub look: std::collections::BTreeMap<String, String>,
    /// A palette of its own over its style's (KIT-3's options): a colours part's name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub colours: Option<String>,
    /// A motion pack of its own over its style's: a motion part's name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub motion: Option<String>,
    /// The graphic this is a version of: its family's first ([`versions`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version_of: Option<String>,
    /// What this version changes, in a few words.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// How it joins the style's parts: its layouts, verbs and signature marks.
    #[serde(flatten)]
    pub manifest: Manifest,
}

/// What a graphic declares about itself (KIT-1): the shapes it lays itself out for, the motion
/// verbs it uses, and what it keeps of its own when the parts are swapped.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Manifest {
    /// `wide` (16:9), `tall` (9:16), `split` (a part of a short's split).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub layouts: Vec<String>,
    /// The verbs of `motion.js` it uses.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub verbs: Vec<String>,
    /// A colour, font or move of its own that won't follow a swap, and why.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub signature: Vec<Signature>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase", default)]
pub struct Signature {
    /// What it keeps: `#E11D48`, `font: Bebas Neue`, `ease: elastic.out`.
    pub mark: String,
    /// Why it is part of the graphic, in a few words.
    pub why: String,
}

impl Manifest {
    pub fn validate(&self) -> Result<(), String> {
        use crate::style::parts::{LAYOUTS, VERBS};
        if let Some(bad) = self.layouts.iter().find(|l| !LAYOUTS.contains(&l.as_str())) {
            return Err(format!(
                "A graphic's layout is one of {}, not \"{bad}\"",
                LAYOUTS.join(", ")
            ));
        }
        if let Some(bad) = self.verbs.iter().find(|v| !VERBS.contains(&v.as_str())) {
            return Err(format!(
                "A graphic's verb is one of {}, not \"{bad}\"",
                VERBS.join(", ")
            ));
        }
        if self.signature.len() > 6 {
            return Err("Keep at most 6 signature marks".into());
        }
        for mark in &self.signature {
            if mark.mark.trim().is_empty()
                || mark.mark.chars().count() > 80
                || mark.why.chars().count() > 160
            {
                return Err(
                    "Give each signature mark its `mark` (up to 80 characters) and `why` (up to 160)"
                        .into(),
                );
            }
        }
        Ok(())
    }

    /// `self` with the verbs `html` uses filled in when none are declared.
    pub fn with_verbs_of(mut self, html: &str) -> Self {
        if self.verbs.is_empty() {
            self.verbs = crate::style::parts::verbs_in(html)
                .into_iter()
                .map(str::to_string)
                .collect();
        }
        self
    }
}

/// One variable a composition declares in `data-composition-variables`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VariableDecl {
    pub id: String,
    /// string, number, color, boolean or enum.
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub default: Value,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<EnumOption>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnumOption {
    pub value: Value,
    #[serde(default)]
    pub label: String,
}

pub fn folder(root: &Path, asset_id: &str) -> PathBuf {
    root.join(GRAPHICS_DIR).join(asset_id)
}

pub fn cache_folder(root: &Path, asset_id: &str) -> PathBuf {
    root.join(CACHE_DIR).join(asset_id)
}

pub fn read_source(dir: &Path) -> Result<GraphicSource, String> {
    let path = dir.join(SOURCE_FILE);
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))
}

pub fn write_source(dir: &Path, source: &GraphicSource) -> Result<(), String> {
    source.manifest.validate()?;
    let text = serde_json::to_string_pretty(source).map_err(|e| e.to_string())?;
    let path = dir.join(SOURCE_FILE);
    write_shared(&path, (text + "\n").as_bytes())
        .map_err(|e| format!("{}: {e}", path.display()))?;
    render::sources_changed();
    Ok(())
}

/// Writes a graphic's file, which a background render may be reading at that moment: Windows
/// refuses the write while it is open there (a sharing violation), so it is tried again for up
/// to two seconds.
fn write_shared(path: &Path, contents: &[u8]) -> std::io::Result<()> {
    const SHARING_VIOLATION: i32 = 32;
    const LOCK_VIOLATION: i32 = 33;
    let mut tries = 0;
    loop {
        match std::fs::write(path, contents) {
            Err(e)
                if tries < 20
                    && matches!(e.raw_os_error(), Some(SHARING_VIOLATION | LOCK_VIOLATION)) =>
            {
                tries += 1;
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            done => return done,
        }
    }
}

/// The variables `index.html` declares, in its order.
pub fn declarations(dir: &Path) -> Result<Vec<VariableDecl>, String> {
    let path = dir.join(ENTRY);
    let html = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    parse_declarations(&html)
}

pub fn parse_declarations(html: &str) -> Result<Vec<VariableDecl>, String> {
    let Some(raw) = attribute(html, "data-composition-variables") else {
        return Ok(Vec::new());
    };
    serde_json::from_str(&raw).map_err(|e| format!("data-composition-variables: {e}"))
}

/// The value of the first `name="..."` (or `'...'`) attribute in `html`, entities decoded.
fn attribute(html: &str, name: &str) -> Option<String> {
    let (start, end) = attribute_span(html, name)?;
    Some(decode_entities(&html[start..end]))
}

/// Where the value of the first `name="..."` (or `'...'`) attribute in `html` lies, quotes
/// excluded.
fn attribute_span(html: &str, name: &str) -> Option<(usize, usize)> {
    let at = html.find(&format!("{name}="))? + name.len() + 1;
    let rest = &html[at..];
    let quote = rest.chars().next().filter(|c| *c == '"' || *c == '\'')?;
    let end = rest[1..].find(quote)? + 1;
    Some((at + 1, at + end))
}

fn decode_entities(text: &str) -> String {
    text.replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
}

/// `html` with the declared defaults of the variables in `values` set to those values, so a
/// staged copy shows them without a variables file (HyperFrames' `check` and `snapshot` take
/// none).
pub fn with_defaults(html: &str, values: &Map<String, Value>) -> Result<String, String> {
    let Some((start, end)) = attribute_span(html, "data-composition-variables") else {
        return Ok(html.to_string());
    };
    let quote = &html[start - 1..start];
    let mut declared: Vec<Value> = serde_json::from_str(&decode_entities(&html[start..end]))
        .map_err(|e| format!("data-composition-variables: {e}"))?;
    for decl in &mut declared {
        if let Some(value) = decl["id"].as_str().and_then(|id| values.get(id)) {
            decl["default"] = value.clone();
        }
    }
    let json = serde_json::to_string(&declared).map_err(|e| e.to_string())?;
    let escaped = json
        .replace('&', "&amp;")
        .replace(quote, if quote == "\"" { "&quot;" } else { "&#39;" });
    Ok(format!("{}{escaped}{}", &html[..start], &html[end..]))
}

/// Checks `patch` against the declarations: known ids, values of the declared type. `null`
/// puts a variable back to its default.
pub fn merge_variables(
    declared: &[VariableDecl],
    current: &Map<String, Value>,
    patch: &Map<String, Value>,
) -> Result<Map<String, Value>, String> {
    let mut out = current.clone();
    for (id, value) in patch {
        let Some(decl) = declared.iter().find(|d| &d.id == id) else {
            let known: Vec<&str> = declared.iter().map(|d| d.id.as_str()).collect();
            return Err(format!(
                "This graphic has no variable \"{id}\" (it has: {})",
                known.join(", ")
            ));
        };
        if value.is_null() {
            out.remove(id);
            continue;
        }
        let fits = match decl.kind.as_str() {
            "number" => value.as_f64().is_some_and(|n| {
                n.is_finite()
                    && decl.min.is_none_or(|min| n >= min)
                    && decl.max.is_none_or(|max| n <= max)
            }),
            "boolean" => value.is_boolean(),
            "color" => value.as_str().is_some_and(is_color),
            "enum" => decl.options.iter().any(|o| &o.value == value),
            _ => value
                .as_str()
                .is_some_and(|s| s.chars().count() <= 2000 && !s.contains('\0')),
        };
        if !fits {
            return Err(format!(
                "\"{id}\" takes a {}{}",
                decl.kind,
                match decl.kind.as_str() {
                    "enum" => format!(
                        ": one of {}",
                        decl.options
                            .iter()
                            .map(|o| o.value.to_string())
                            .collect::<Vec<_>>()
                            .join(", ")
                    ),
                    "color" => " like #FACC15".into(),
                    "number" => match (decl.min, decl.max) {
                        (Some(min), Some(max)) => format!(" from {min} to {max}"),
                        _ => String::new(),
                    },
                    _ => String::new(),
                }
            ));
        }
        out.insert(id.clone(), value.clone());
    }
    Ok(out)
}

fn is_color(s: &str) -> bool {
    let hex = s.strip_prefix('#').unwrap_or("");
    matches!(hex.len(), 3 | 6 | 8) && hex.chars().all(|c| c.is_ascii_hexdigit())
}

/// What the editor shows about a graphic.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GraphicView {
    pub asset_id: String,
    pub name: String,
    pub template: Option<String>,
    pub folder: String,
    pub variables: Map<String, Value>,
    pub declarations: Vec<VariableDecl>,
    pub render: render::RenderState,
    /// Its own style: absent for the project's.
    pub style: Option<String>,
    /// Look tokens of its own over the video's (a role as `color-accent`).
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub look: std::collections::BTreeMap<String, String>,
    /// Its own palette and motion pack over its style's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub colours: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub motion: Option<String>,
    /// Written on the parts (KIT-1): its colours are the palette's roles.
    #[serde(default)]
    pub on_parts: bool,
    /// The graphic this is a version of, and what the version changes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version_of: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

pub fn view(root: &Path, asset: &Asset) -> Result<GraphicView, String> {
    let dir = folder(root, &asset.id);
    let source = read_source(&dir)?;
    Ok(GraphicView {
        asset_id: asset.id.clone(),
        name: source.name,
        template: source.template,
        folder: dir.display().to_string(),
        variables: source.variables,
        declarations: declarations(&dir).unwrap_or_default(),
        render: render::state_of(&asset.id),
        // A style renamed since shows by its name now.
        style: source
            .style
            .map(|s| crate::style::store::current_name(&crate::style::store::dir(), &s)),
        look: source.look,
        colours: source.colours,
        motion: source.motion,
        on_parts: std::fs::read_to_string(dir.join(ENTRY))
            .is_ok_and(|html| gate::on_contract(&html)),
        version_of: source.version_of,
        note: source.note,
    })
}

/// What the editor and agents send for "the project's style" as a graphic's choice.
pub const PROJECT_STYLE: &str = "project";

/// Checks a graphic's style choice as the editor or an agent gives it: `project` (or empty)
/// for the project's, or a style's name. Returns what `graphic.json` stores.
pub fn style_choice(given: &str) -> Result<Option<String>, String> {
    match given.trim() {
        "" | PROJECT_STYLE => Ok(None),
        name => Ok(Some(crate::style::store::load(name)?.name)),
    }
}

/// Makes a graphic in the project from template `template` (see [`templates::all`]): copies
/// its files into `graphics/<new id>/` and returns the asset for the edit document.
pub fn create(
    root: &Path,
    template: &str,
    name: Option<&str>,
    variables: &Map<String, Value>,
) -> Result<Asset, String> {
    let found = templates::find(template)?;
    let id = crate::sequence::sources::new_asset_id(false);
    let dir = folder(root, &id);
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let made = (|| {
        for (path, contents) in found.files {
            let target = dir.join(path);
            if let Some(parent) = target.parent() {
                std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            std::fs::write(&target, contents).map_err(|e| format!("{}: {e}", target.display()))?;
        }
        let declared = parse_declarations(found.html())?;
        let variables = merge_variables(&declared, &Map::new(), variables)?;
        let name = name
            .map(str::trim)
            .filter(|n| !n.is_empty())
            .map(|n| n.chars().take(MAX_NAME_CHARS).collect::<String>())
            .unwrap_or_else(|| found.label.to_string());
        write_source(
            &dir,
            &GraphicSource {
                name,
                template: Some(found.name.to_string()),
                variables,
                style: None,
                look: Default::default(),
                colours: None,
                motion: None,
                version_of: None,
                note: None,
                manifest: found.manifest(),
            },
        )
    })();
    if let Err(error) = made {
        let _ = std::fs::remove_dir_all(&dir);
        return Err(error);
    }
    asset_for(&id, &dir)
}

/// Makes a graphic in the project as a copy of graphic folder `from` (a library item): the
/// project gets its own copy and never points outside itself.
pub fn create_from_folder(root: &Path, from: &Path, name: Option<&str>) -> Result<Asset, String> {
    let id = crate::sequence::sources::new_asset_id(false);
    let dir = folder(root, &id);
    let made = (|| {
        render::copy_dir(from, &dir)?;
        let _ = std::fs::remove_file(dir.join(library::ITEM_FILE));
        let mut source = read_source(&dir)?;
        if let Some(name) = name.map(str::trim).filter(|n| !n.is_empty()) {
            source.name = name.chars().take(MAX_NAME_CHARS).collect();
        }
        write_source(&dir, &source)
    })();
    if let Err(error) = made {
        let _ = std::fs::remove_dir_all(&dir);
        return Err(error);
    }
    asset_for(&id, &dir)
}

/// The asset for graphic folder `dir` (already in the project's `graphics/`).
pub fn asset_for(id: &str, dir: &Path) -> Result<Asset, String> {
    let source = read_source(dir)?;
    // The size it was made for ([`design_for`]); 16:9 when it says none.
    let html = std::fs::read_to_string(dir.join(ENTRY)).unwrap_or_default();
    let size = |name: &str, or: u32| {
        root_attribute(&html, name)
            .and_then(|v| v.trim().parse::<u32>().ok())
            .filter(|&v| v > 0)
            .unwrap_or(or)
    };
    let (width, height) = (size("data-width", 1920), size("data-height", 1080));
    let dir = dunce::canonicalize(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    Ok(Asset {
        licence: None,
        id: id.to_string(),
        name: source.name,
        kind: AssetKind::Graphic,
        path: dir.to_string_lossy().into_owned(),
        streams: vec![Stream {
            id: "picture".into(),
            kind: StreamKind::Picture,
            role: Role::Overlay,
            name: "Picture".into(),
            audio_path: None,
            fps: None,
        }],
        duration_us: IMAGE_MAX_US,
        width,
        height,
        pauses: Vec::new(),
        missing: false,
    })
}

/// Shortest and longest a placed graphic plays.
pub const MIN_LENGTH_US: u64 = 500_000;
pub const MAX_LENGTH_US: u64 = 600_000_000;
/// The name AeroEdits gives the video tracks it puts graphics on.
pub const TRACK_NAME: &str = "Graphics";

/// `document` with graphic `asset` added and placed at `at_us` for `length_us`, as one change:
/// on a graphics track free there (a new one on top when none is). Placing never pushes the
/// video along. Returns the new document and the clip's id.
pub fn place(
    document: &crate::project::revision::EditDocument,
    asset: Asset,
    at_us: u64,
    length_us: u64,
) -> Result<(crate::project::revision::EditDocument, String), String> {
    let at = at_us.min(document.duration_us());
    let mut next = document.clone();
    let asset_id = asset.id.clone();
    if next.asset(&asset_id).is_none() {
        next.assets.push(asset);
    }
    let taken: Vec<String> = next.track_ids_in_use().map(String::from).collect();
    let (sequence, clip_id) = place_on(
        &next.sequence,
        &next.assets,
        &taken,
        &asset_id,
        at,
        length_us,
    )?;
    next.sequence = sequence;
    Ok((next, clip_id))
}

/// `sequence` with graphic `asset_id` (one of `assets`) placed at `at` for `length_us`: on a
/// graphics track free there (a new one on top when none is), never pushing anything along.
/// `taken` are the track ids in use project-wide. The video's timeline and a short's own
/// timeline place graphics alike. Returns the sequence and the clip's id.
pub fn place_on(
    sequence: &crate::sequence::Sequence,
    assets: &[Asset],
    taken: &[String],
    asset_id: &str,
    at: u64,
    length_us: u64,
) -> Result<(crate::sequence::Sequence, String), String> {
    use crate::sequence::edit::{apply_reserving, SequenceEdit};
    use crate::sequence::{SourceRange, TrackKind};
    let length = length_us.clamp(MIN_LENGTH_US, MAX_LENGTH_US);
    let asset_id = asset_id.to_string();
    let graphic = |id: &str| assets.iter().any(|a| a.id == id && a.is_graphic());
    // A track that holds only graphics (or is named for them) and is free for the whole span.
    let free = sequence
        .video_tracks()
        .rev()
        .find(|t| {
            !t.locked
                && (t.name == TRACK_NAME
                    || (!t.clips.is_empty() && t.clips.iter().all(|c| graphic(&c.asset))))
                && t.is_free(at, at + length)
        })
        .map(|t| t.id.clone());
    let mut sequence = sequence.clone();
    let track_id = match free {
        Some(id) => id,
        None => {
            let (added, _) = apply_reserving(
                &sequence,
                assets,
                &SequenceEdit::AddTrack {
                    track_kind: TrackKind::Video,
                },
                taken.iter().map(String::as_str),
            )?;
            let id = added
                .video_tracks()
                .find(|t| sequence.track(&t.id).is_none())
                .map(|t| t.id.clone())
                .ok_or("Could not add a track for the graphic")?;
            let (named, _) = apply_reserving(
                &added,
                assets,
                &SequenceEdit::SetTrack {
                    track_id: id.clone(),
                    name: Some(TRACK_NAME.into()),
                    hidden: Some(false),
                    muted: Some(false),
                    locked: Some(false),
                    role: Some(None),
                },
                taken.iter().map(String::as_str),
            )?;
            sequence = named;
            id
        }
    };
    let before: Vec<String> = sequence.clips().map(|(_, c)| c.id.clone()).collect();
    let (placed, _) = apply_reserving(
        &sequence,
        assets,
        &SequenceEdit::PlaceAsset {
            asset_id: asset_id.clone(),
            at_us: at,
            track_id: Some(track_id),
            streams: Vec::new(),
            range: Some(SourceRange {
                start_us: 0,
                end_us: length,
            }),
        },
        taken.iter().map(String::as_str),
    )?;
    if placed.duration_us() > sequence.duration_us().max(at + length) {
        return Err("Placing the graphic would have moved the video".into());
    }
    let clip_id = placed
        .clips()
        .find(|(_, c)| c.asset == asset_id && !before.contains(&c.id))
        .map(|(_, c)| c.id.clone())
        .ok_or("The graphic was not placed")?;
    Ok((placed, clip_id))
}

/// `relative` as a plain path inside a graphic's folder (not `graphic.json`, which goes through
/// the variables).
fn plain_path(relative: &str) -> Result<&Path, String> {
    let path = inside_path(relative)?;
    if relative.eq_ignore_ascii_case(SOURCE_FILE) {
        return Err("graphic.json is changed through the graphic's variables".into());
    }
    Ok(path)
}

/// Puts back file `relative` of a graphic's folder exactly as it was (undo and redo, SAFE-3);
/// `graphic.json` too. The same checks as [`write_file`].
pub fn restore_file(dir: &Path, relative: &str, contents: &[u8]) -> Result<(), String> {
    let path = inside_path(relative)?;
    let target = dir.join(path);
    no_links(dir, path)?;
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    no_links(dir, path)?;
    write_shared(&target, contents).map_err(|e| format!("{}: {e}", target.display()))
}

/// `relative` as a plain path inside a graphic's folder.
fn inside_path(relative: &str) -> Result<&Path, String> {
    let path = Path::new(relative);
    let plain = !relative.is_empty()
        && relative.len() <= 200
        && !path.is_absolute()
        && path
            .components()
            .all(|c| matches!(c, std::path::Component::Normal(_)));
    if !plain {
        return Err(
            "Give a path inside the graphic's folder, like index.html or assets/logo.svg".into(),
        );
    }
    Ok(path)
}

/// The text of `relative` inside a graphic's folder, for an agent changing part of it.
pub fn read_file(dir: &Path, relative: &str) -> Result<String, String> {
    let path = plain_path(relative)?;
    no_links(dir, path)?;
    std::fs::read_to_string(dir.join(path))
        .map_err(|e| format!("Could not read {relative} in the graphic's folder: {e}"))
}

/// Writes `contents` to `relative` inside a graphic's folder, for agents without a shell.
/// Only plain relative paths inside the folder; `graphic.json` goes through the variables.
pub fn write_file(dir: &Path, relative: &str, contents: &[u8]) -> Result<(), String> {
    let path = plain_path(relative)?;
    if contents.len() as u64 > MAX_SOURCE_BYTES {
        return Err("That file is too big for a graphic".into());
    }
    let target = dir.join(path);
    // A link in the way (the folder, a subfolder or the file) could lead outside the folder.
    no_links(dir, path)?;
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    no_links(dir, path)?;
    // A page written the HyperFrames way links GSAP from a CDN: it gets the local copy instead.
    let localized = relative
        .to_ascii_lowercase()
        .ends_with(".html")
        .then(|| std::str::from_utf8(contents).ok())
        .flatten()
        .and_then(|html| {
            let gsap = gsap::localize(html);
            let three = three::localize(gsap.as_deref().unwrap_or(html));
            three.or(gsap)
        });
    let contents = localized.as_ref().map_or(contents, |html| html.as_bytes());
    write_shared(&target, contents).map_err(|e| format!("{}: {e}", target.display()))?;
    // Its manifest's verbs follow what its script calls.
    if path == Path::new(ENTRY) {
        if let (Ok(mut source), Ok(html)) = (read_source(dir), std::str::from_utf8(contents)) {
            let verbs: Vec<String> = crate::style::parts::verbs_in(html)
                .into_iter()
                .map(str::to_string)
                .collect();
            if source.manifest.verbs != verbs {
                source.manifest.verbs = verbs;
                write_source(dir, &source)?;
            }
        }
    }
    render::sources_changed();
    Ok(())
}

/// Refuses a symlink or junction at `dir` or at any part of `relative` that exists, like the
/// project's own paths ([`crate::project::reader::safe_path`]).
fn no_links(dir: &Path, relative: &Path) -> Result<(), String> {
    let refused =
        || "The graphic's folder has a link in that path; write somewhere else".to_string();
    let mut path = dir.to_path_buf();
    let parts = std::iter::once(None).chain(relative.components().map(Some));
    for part in parts {
        if let Some(part) = part {
            path.push(part);
        }
        match std::fs::symlink_metadata(&path) {
            Ok(meta) if meta.file_type().is_symlink() || is_reparse_point(&meta) => {
                return Err(refused())
            }
            Ok(_) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.to_string()),
        }
    }
    Ok(())
}

#[cfg(windows)]
fn is_reparse_point(meta: &std::fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
    meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
}

#[cfg(not(windows))]
fn is_reparse_point(_: &std::fs::Metadata) -> bool {
    false
}

/// How a graphic comes on and goes off. The app decides it from where the graphic plays and
/// sets it on the root as `data-entrance` when it renders; the composition reads it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Entrance {
    /// Shown whole from its first frame to its last: no fade or slide in or out. Every graphic
    /// that fills the frame, and every graphic over the screen.
    #[default]
    Cut,
    /// Its card fades (or slides) in and out: only a graphic laid over the full-screen camera,
    /// such as a lower third on a camera-only stretch.
    Ease,
}

impl Entrance {
    pub fn as_str(self) -> &'static str {
        match self {
            Entrance::Cut => "cut",
            Entrance::Ease => "ease",
        }
    }
}

/// On the root: a graphic that covers only part of the frame (a lower third, a callout), so it
/// may ease in and out over the full-screen camera. Without it a graphic fills the frame.
pub const OVERLAY_ATTR: &str = "data-overlay";

/// A variable a graphic may declare to be told the words said while it plays, as
/// `word@seconds|word@seconds` from its start: `graphic_add` fills it from the transcript (the
/// myth card types its title as it is said).
pub const SPOKEN_VARIABLE: &str = "spoken";

/// A string variable that holds data for the script (a JSON list or object: a stick figure's
/// key poses), not words on screen: the gate's text checks leave it out.
pub fn is_data(decl: &VariableDecl) -> bool {
    decl.kind == "string"
        && decl.default.as_str().is_some_and(|t| {
            let t = t.trim();
            (t.starts_with('[') || t.starts_with('{')) && serde_json::from_str::<Value>(t).is_ok()
        })
}

/// `words` (edited start, text) said from `at_us` for `span_us`, as `word@seconds|...`.
pub fn spoken_text(words: &[(u64, String)], at_us: u64, span_us: u64) -> String {
    words
        .iter()
        .filter(|(t, _)| (at_us..at_us + span_us).contains(t))
        .map(|(t, w)| {
            let word: String = w.chars().filter(|c| !matches!(c, '|' | '@')).collect();
            format!("{}@{:.2}", word.trim(), (t - at_us) as f64 / 1e6)
        })
        .collect::<Vec<_>>()
        .join("|")
}

/// On the root: a graphic that brings itself in and out with a move of its own (a stamp, a
/// sticker's pop, paper unfolding) whether the app cuts or eases it, so its first and last
/// frames may be empty.
pub const OWN_ENTRANCE_ATTR: &str = "data-own-entrance";

/// Whether the composition brings itself in and out ([`OWN_ENTRANCE_ATTR`]).
pub fn has_own_entrance(html: &str) -> bool {
    root_has(html, OWN_ENTRANCE_ATTR)
}

/// On the root: a graphic that measures time (a progress bar), so part of it moves until its end.
pub const MEASURES_TIME_ATTR: &str = "data-measures-time";

/// On the root: a scene that acts for its whole clip (stick figures), not a card that lands and
/// holds.
pub const ACTS_ATTR: &str = "data-acts";

/// Where the root composition element's `data-composition-id` attribute is: the first one
/// given a value, so a `[data-composition-id]` selector in a style (the look's) is passed by.
pub fn root_at(html: &str) -> Option<usize> {
    html.match_indices("data-composition-id")
        .map(|(at, _)| at)
        .find(|&at| {
            html[at + "data-composition-id".len()..]
                .trim_start()
                .starts_with('=')
        })
}

/// Whether the root composition element's opening tag has attribute `name`.
pub fn root_has(html: &str, name: &str) -> bool {
    let Some(at) = root_at(html) else {
        return false;
    };
    let start = html[..at].rfind('<').unwrap_or(0);
    let end = html[at..].find('>').map_or(html.len(), |e| at + e);
    html[start..end]
        .split(|c: char| c.is_whitespace() || c == '<')
        .any(|word| word == name || word.starts_with(&format!("{name}=")))
}

/// The value of the root composition element's attribute `name`, if it has one.
pub fn root_attribute(html: &str, name: &str) -> Option<String> {
    let at = root_at(html)?;
    let start = html[..at].rfind('<').unwrap_or(0);
    let end = html[at..].find('>').map_or(html.len(), |e| at + e);
    let tag = &html[start..end];
    let mut from = 0;
    while let Some(found) = tag[from..].find(name) {
        let i = from + found;
        from = i + name.len();
        let before = tag[..i].chars().next_back();
        if !before.is_some_and(char::is_whitespace) {
            continue;
        }
        let rest = tag[from..].trim_start();
        let Some(rest) = rest.strip_prefix('=') else {
            continue;
        };
        let rest = rest.trim_start();
        let quote = rest.chars().next()?;
        if quote == '"' || quote == '\'' {
            return rest[1..].find(quote).map(|e| rest[1..1 + e].to_string());
        }
        let e = rest.find(char::is_whitespace).unwrap_or(rest.len());
        return Some(rest[..e].to_string());
    }
    None
}

/// Whether the composition says it covers only part of the frame ([`OVERLAY_ATTR`]).
pub fn is_overlay(html: &str) -> bool {
    root_has(html, OVERLAY_ATTR)
}

/// Where a graphic sits on the video (KIT-6): `full` fills the frame, `overlay` covers part of
/// it (a lower third, a callout: [`OVERLAY_ATTR`] on its root). A preset may allow only some.
pub const PLACEMENTS: [&str; 2] = ["full", "overlay"];

/// The placement of the composition `html`: one of [`PLACEMENTS`].
pub fn placement(html: &str) -> &'static str {
    if is_overlay(html) {
        "overlay"
    } else {
        "full"
    }
}

/// Where the camera alone takes the frame on `document`'s timeline (a camera-only layout),
/// sorted and merged. Empty without a camera.
pub fn full_camera_ranges(document: &crate::project::revision::EditDocument) -> Vec<(u64, u64)> {
    let has_camera = document.sequence.video_tracks().any(|t| {
        t.clips.iter().any(|c| {
            crate::sequence::clip_role(&document.assets, t, c)
                == Some(crate::sequence::Role::Webcam)
        })
    });
    if !has_camera {
        return Vec::new();
    }
    let ranges = crate::layouts::resolve::of_document(document)
        .ranges_where(|l| matches!(l, crate::layouts::Layout::CameraOnly(_)));
    let mut ranges: Vec<(u64, u64)> = ranges.into_iter().filter(|r| r.1 > r.0).collect();
    ranges.sort();
    let mut merged: Vec<(u64, u64)> = Vec::with_capacity(ranges.len());
    for (a, b) in ranges {
        match merged.last_mut() {
            Some(last) if a <= last.1 + ENTRANCE_SLACK_US => last.1 = last.1.max(b),
            _ => merged.push((a, b)),
        }
    }
    merged
}

/// About a frame: a graphic this close to a camera stretch's ends is still over it.
const ENTRANCE_SLACK_US: u64 = 34_000;

/// How graphic clip `clip` comes on and goes off, given where the camera fills the frame
/// ([`full_camera_ranges`]). It eases only when it plays wholly over the full-screen camera and
/// does not fill the frame itself; `fills_frame` is asked only then.
pub fn entrance_for(
    full_camera: &[(u64, u64)],
    clip: &crate::sequence::Clip,
    fills_frame: impl FnOnce() -> bool,
) -> Entrance {
    let over_camera = full_camera.iter().any(|&(a, b)| {
        a <= clip.start_us + ENTRANCE_SLACK_US && clip.end_us() <= b + ENTRANCE_SLACK_US
    });
    if over_camera && !fills_frame() {
        Entrance::Ease
    } else {
        Entrance::Cut
    }
}

/// Sets the root composition's `data-*` attributes and the viewport to the canvas a render is
/// for, and how it comes on and goes off. The composition lays itself out in the viewport, so
/// one source fits any canvas.
pub fn size_composition(
    html: &str,
    width: u32,
    height: u32,
    seconds: f64,
    entrance: Entrance,
) -> String {
    let mut html = html.to_string();
    if let Some(at) = root_at(&html) {
        let start = html[..at].rfind('<').unwrap_or(0);
        let end = html[at..].find('>').map_or(html.len(), |e| at + e);
        let mut tag = html[start..end].to_string();
        tag = set_attribute(&tag, "data-width", &width.to_string());
        tag = set_attribute(&tag, "data-height", &height.to_string());
        tag = set_attribute(&tag, "data-duration", &format!("{seconds:.3}"));
        tag = set_attribute(&tag, "data-entrance", entrance.as_str());
        html.replace_range(start..end, &tag);
    }
    if let Some(at) = html.find("name=\"viewport\"") {
        let start = html[..at].rfind('<').unwrap_or(0);
        let end = html[at..].find('>').map_or(html.len(), |e| at + e);
        let tag = set_attribute(
            &html[start..end],
            "content",
            &format!("width={width}, height={height}"),
        );
        html.replace_range(start..end, &tag);
    }
    html
}

/// Makes the graphic in `dir` start at the size it plays at (`canvas`: the video's 9:16 or 16:9,
/// or a short's part of the split), so whoever writes it designs for that shape: its root's
/// `data-width`/`data-height` and the viewport say so. Renders still size it to their canvas.
pub fn design_for(dir: &Path, asset: &mut Asset, canvas: (u32, u32)) -> Result<(), String> {
    let path = dir.join(ENTRY);
    let html = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut sized = html.clone();
    if let Some(at) = root_at(&sized) {
        let start = sized[..at].rfind('<').unwrap_or(0);
        let end = sized[at..].find('>').map_or(sized.len(), |e| at + e);
        let mut tag = set_attribute(&sized[start..end], "data-width", &canvas.0.to_string());
        tag = set_attribute(&tag, "data-height", &canvas.1.to_string());
        sized.replace_range(start..end, &tag);
    }
    if let Some(at) = sized.find("name=\"viewport\"") {
        let start = sized[..at].rfind('<').unwrap_or(0);
        let end = sized[at..].find('>').map_or(sized.len(), |e| at + e);
        let tag = set_attribute(
            &sized[start..end],
            "content",
            &format!("width={}, height={}", canvas.0, canvas.1),
        );
        sized.replace_range(start..end, &tag);
    }
    if sized != html {
        std::fs::write(&path, sized).map_err(|e| format!("{}: {e}", path.display()))?;
    }
    asset.width = canvas.0;
    asset.height = canvas.1;
    Ok(())
}

/// The size a graphic on `document`'s own timeline plays at: its frame's render size.
pub fn video_canvas(document: &crate::project::revision::EditDocument) -> (u32, u32) {
    let (width, height) = document.layout.preview_dimensions().unwrap_or((1920, 1080));
    render::render_size(width, height)
}

/// `html` with attribute `name` set to `value` on the root composition element.
pub fn with_root_attribute(html: &str, name: &str, value: &str) -> String {
    let mut html = html.to_string();
    if let Some(at) = root_at(&html) {
        let start = html[..at].rfind('<').unwrap_or(0);
        let end = html[at..].find('>').map_or(html.len(), |e| at + e);
        let tag = set_attribute(&html[start..end], name, value);
        html.replace_range(start..end, &tag);
    }
    html
}

/// `html` with attribute `name` set on its `<html>` tag, when it has one.
pub fn with_html_attribute(html: &str, name: &str, value: &str) -> String {
    let mut html = html.to_string();
    let lower = html.to_ascii_lowercase();
    let start = lower.match_indices("<html").map(|(at, _)| at).find(|&at| {
        let in_comment = lower[..at].rfind("<!--") > lower[..at].rfind("-->");
        !in_comment && lower[at + 5..].starts_with(|c: char| c.is_whitespace() || c == '>')
    });
    if let Some(start) = start {
        let end = html[start..].find('>').map_or(html.len(), |e| start + e);
        let tag = set_attribute(&html[start..end], name, value);
        html.replace_range(start..end, &tag);
    }
    html
}

/// A part of a short's split up to this wide (width over height) is laid out as a phone frame.
pub const SPLIT_PORTRAIT_MAX: f64 = 1.5;

/// `css` (a style sheet, or a page with its styles) for a `width` x `height` part of a short's
/// split: a part of a portrait phone frame, so up to [`SPLIT_PORTRAIT_MAX`] wide its
/// `(orientation: portrait)` rules apply and its landscape ones don't, as in the whole 9:16
/// frame, in its scripts' `matchMedia` too. The 16:9 layout would set it small, sized for a whole video frame. Wider parts keep
/// their own orientation.
pub fn as_split_part(css: &str, width: u32, height: u32) -> String {
    if width as f64 / height.max(1) as f64 > SPLIT_PORTRAIT_MAX {
        return css.to_string();
    }
    let mut out = String::with_capacity(css.len());
    let mut rest = css;
    while let Some(open) = rest.find('(') {
        out.push_str(&rest[..open]);
        let query = &rest[open..];
        let close = query.find(')').map_or(query.len(), |c| c + 1);
        // A bracket opened inside this one (a script's `matchMedia("(orientation: …)")`):
        // read from the inner one.
        if let Some(inner) = query[1..close].find('(') {
            out.push_str(&query[..inner + 1]);
            rest = &query[inner + 1..];
            continue;
        }
        let inside: String = query[1..close.saturating_sub(1).max(1)]
            .chars()
            .filter(|c| !c.is_whitespace())
            .collect::<String>()
            .to_ascii_lowercase();
        // Always true, never true: both compose with `and` in a longer query.
        match inside.as_str() {
            "orientation:portrait" => out.push_str("(min-width: 0px)"),
            "orientation:landscape" => out.push_str("(max-width: 0px)"),
            _ => out.push_str(&query[..close]),
        }
        rest = &query[close..];
    }
    out.push_str(rest);
    out
}

/// `tag` (an element's opening tag without its `>`) with attribute `name` set to `value`.
fn set_attribute(tag: &str, name: &str, value: &str) -> String {
    let needle = format!(" {name}=");
    // After a space or a line break (an indented attribute has spaces before it anyway).
    let found = tag
        .find(&needle)
        .or_else(|| tag.find(&format!("\n{name}=")));
    if let Some(at) = found {
        let value_at = at + needle.len();
        let quote = tag[value_at..].chars().next();
        if let Some(q @ ('"' | '\'')) = quote {
            if let Some(close) = tag[value_at + 1..].find(q) {
                let mut out = tag.to_string();
                out.replace_range(value_at + 1..value_at + 1 + close, value);
                return out;
            }
        }
    }
    let trimmed = tag.trim_end_matches('/').trim_end();
    format!("{trimmed} {name}=\"{value}\"")
}

/// A picture that stands in while a graphic renders: dark, with its name.
pub fn placeholder_frame(width: u32, height: u32, label: &str) -> crate::media::VideoFrame {
    use crate::media::{ColorInfo, PixelFormat, VideoFrame};
    // Small: the GPU scales it to the canvas.
    let scale = (960.0 / width.max(height).max(1) as f32).min(1.0);
    let w = ((width as f32 * scale).round() as u32).max(16);
    let h = ((height as f32 * scale).round() as u32).max(16);
    let mut bgra = vec![0u8; (w * h * 4) as usize];
    for px in bgra.chunks_exact_mut(4) {
        px.copy_from_slice(&[42, 23, 15, 235]);
    }
    let font = crate::captions::font();
    let size = (w.min(h) as f32 * 0.07).max(10.0);
    let glyphs: Vec<_> = label.chars().map(|c| font.rasterize(c, size)).collect();
    let text_w: f32 = glyphs.iter().map(|(m, _)| m.advance_width).sum();
    let mut pen_x = ((w as f32 - text_w) / 2.0).max(0.0);
    let baseline = h as f32 / 2.0 + size * 0.35;
    for (metrics, coverage) in glyphs {
        let gx = (pen_x + metrics.xmin as f32).round() as i64;
        let gy = (baseline - metrics.height as f32 - metrics.ymin as f32).round() as i64;
        for row in 0..metrics.height {
            for col in 0..metrics.width {
                let (x, y) = (gx + col as i64, gy + row as i64);
                if x < 0 || y < 0 || x >= w as i64 || y >= h as i64 {
                    continue;
                }
                let a = coverage[row * metrics.width + col] as u32;
                let i = ((y as u32 * w + x as u32) * 4) as usize;
                for c in 0..3 {
                    let under = bgra[i + c] as u32;
                    bgra[i + c] = ((under * (255 - a) + 230 * a) / 255) as u8;
                }
            }
        }
        pen_x += metrics.advance_width;
    }
    VideoFrame {
        pts_us: 0,
        width: w,
        height: h,
        stride: w * 4,
        format: PixelFormat::Bgra8888,
        color: ColorInfo::rec709_full(),
        data: bgra.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn templates_are_found_by_their_tags() {
        for template in templates::all().iter().filter(|t| t.name != "blank") {
            assert!(!template.tags().is_empty(), "{} has no tags", template.name);
        }
        let gta: Vec<String> = templates::views()
            .into_iter()
            .filter(|t| t.matches("GTA myth"))
            .map(|t| t.name)
            .collect();
        assert_eq!(
            gta,
            ["myth-card", "myth-verdict", "swoosh-title", "check-verdict"]
        );
    }

    #[test]
    fn the_root_is_found_past_the_looks_selector() {
        let html = "<style>[data-composition-id] { --surface-radius: 1vmin; }</style>\n\
                    <div id=\"root\" data-composition-id=\"graphic\" data-overlay>";
        let marked = with_root_attribute(html, "data-mode", "over");
        assert!(marked.contains("data-composition-id=\"graphic\" data-overlay data-mode=\"over\""));
        assert!(
            marked.starts_with("<style>[data-composition-id] {"),
            "{marked}"
        );
        assert!(root_has(&marked, "data-overlay"));
        assert!(root_has(
            &with_root_attribute(&marked, "data-mode", "split"),
            "data-mode"
        ));
    }

    #[test]
    fn a_split_part_of_a_short_takes_the_portrait_rules() {
        let css = "a { width: calc(1vw * (2)); } @media (orientation: portrait) { b {} } \
                   @media (Orientation:landscape) and (min-height: 10px) { c {} }";
        let part = as_split_part(css, 1080, 864);
        assert_eq!(
            part,
            "a { width: calc(1vw * (2)); } @media (min-width: 0px) { b {} } \
             @media (max-width: 0px) and (min-height: 10px) { c {} }"
        );
        // A script's query too, so its layout matches the style sheet's.
        assert_eq!(
            as_split_part(
                r#"matchMedia("(orientation: portrait)").matches"#,
                1080,
                864
            ),
            r#"matchMedia("(min-width: 0px)").matches"#
        );
        // A part wider than 3:2 keeps its own orientation.
        assert_eq!(as_split_part(css, 1080, 384), css);
        // No closing bracket: left as it is.
        assert_eq!(as_split_part("x (orientation", 1080, 864), "x (orientation");
    }

    #[test]
    fn declarations_are_read_from_the_html_attribute() {
        let html = r##"<html data-composition-variables='[{"id":"title","type":"string","label":"Title","default":"Hi"},{"id":"accent","type":"color","label":"Accent","default":"#FACC15"}]'>"##;
        let declared = parse_declarations(html).unwrap();
        assert_eq!(declared.len(), 2);
        assert_eq!(declared[1].kind, "color");
        assert_eq!(declared[0].default, json!("Hi"));
    }

    #[test]
    fn variables_are_checked_against_their_declarations() {
        let declared: Vec<VariableDecl> = serde_json::from_value(json!([
            {"id":"title","type":"string","label":"Title","default":""},
            {"id":"accent","type":"color","label":"Accent","default":"#fff"},
            {"id":"count","type":"number","label":"Count","default":1,"min":1,"max":9},
            {"id":"side","type":"enum","label":"Side","default":"left",
             "options":[{"value":"left","label":"Left"},{"value":"right","label":"Right"}]}
        ]))
        .unwrap();
        let patch = |v: Value| v.as_object().unwrap().clone();
        let merged = merge_variables(
            &declared,
            &Map::new(),
            &patch(json!({"title":"A","accent":"#FACC15","count":3,"side":"right"})),
        )
        .unwrap();
        assert_eq!(merged.len(), 4);
        let unknown =
            merge_variables(&declared, &merged, &patch(json!({"titel":"A"}))).unwrap_err();
        assert!(
            unknown.contains("titel") && unknown.contains("title"),
            "{unknown}"
        );
        assert!(merge_variables(&declared, &merged, &patch(json!({"accent":"yellow"}))).is_err());
        assert!(merge_variables(&declared, &merged, &patch(json!({"count":12}))).is_err());
        assert!(merge_variables(&declared, &merged, &patch(json!({"side":"up"}))).is_err());
        let reset = merge_variables(&declared, &merged, &patch(json!({"title":null}))).unwrap();
        assert!(!reset.contains_key("title"));
    }

    #[test]
    fn the_root_and_viewport_take_the_canvas_size() {
        let html = "<meta name=\"viewport\" content=\"width=1920, height=1080\" />\n<div\n  id=\"root\"\n  data-composition-id=\"graphic\"\n  data-width=\"1920\"\n  data-height=\"1080\"\n  data-duration=\"4\"\n>";
        let sized = size_composition(html, 1080, 1920, 6.5, Entrance::Cut);
        assert!(sized.contains("data-width=\"1080\""), "{sized}");
        assert!(sized.contains("data-height=\"1920\""));
        assert!(sized.contains("data-duration=\"6.500\""));
        assert!(sized.contains("data-entrance=\"cut\""));
        assert!(sized.contains("content=\"width=1080, height=1920\""));
        // A root without the attributes gets them.
        let bare = size_composition(
            "<div data-composition-id=\"g\">",
            640,
            360,
            2.0,
            Entrance::Ease,
        );
        assert!(bare.contains("data-width=\"640\"") && bare.contains("data-duration=\"2.000\""));
        assert!(bare.contains("data-entrance=\"ease\""), "{bare}");
        // Rendering again replaces it rather than adding a second one.
        let again = size_composition(&sized, 1080, 1920, 6.5, Entrance::Ease);
        assert_eq!(again.matches("data-entrance").count(), 1, "{again}");
        assert!(again.contains("data-entrance=\"ease\""));
    }

    fn graphic_clip(start_us: u64, duration_us: u64) -> crate::sequence::Clip {
        crate::sequence::Clip {
            mix: Default::default(),
            grade: None,
            id: "g1".into(),
            asset: "graphic-1".into(),
            stream: "v".into(),
            start_us,
            in_us: 0,
            duration_us,
            link: None,
            follows: None,
            fit: Default::default(),
            speed: 1.0,
        }
    }

    #[test]
    fn a_graphic_filling_the_frame_always_cuts() {
        let camera = [(0, 20_000_000)];
        // Over the screen, and over the full-screen camera: a full-screen card cuts either way.
        assert_eq!(
            entrance_for(&[], &graphic_clip(1_000_000, 4_000_000), || true),
            Entrance::Cut
        );
        assert_eq!(
            entrance_for(&camera, &graphic_clip(1_000_000, 4_000_000), || true),
            Entrance::Cut
        );
    }

    #[test]
    fn an_overlay_eases_only_over_the_full_screen_camera() {
        let camera = [(2_000_000, 10_000_000)];
        let overlay = || false;
        // Wholly over the camera stretch: it eases.
        assert_eq!(
            entrance_for(&camera, &graphic_clip(3_000_000, 4_000_000), overlay),
            Entrance::Ease
        );
        // A frame's slack at the stretch's ends still counts.
        assert_eq!(
            entrance_for(&camera, &graphic_clip(1_990_000, 8_020_000), overlay),
            Entrance::Ease
        );
        // Over the screen, or running past the camera stretch: it cuts.
        assert_eq!(
            entrance_for(&[], &graphic_clip(3_000_000, 4_000_000), overlay),
            Entrance::Cut
        );
        assert_eq!(
            entrance_for(&camera, &graphic_clip(8_000_000, 4_000_000), overlay),
            Entrance::Cut
        );
        assert_eq!(
            entrance_for(&camera, &graphic_clip(500_000, 4_000_000), overlay),
            Entrance::Cut
        );
    }

    #[test]
    fn the_overlay_mark_is_read_from_the_root() {
        assert!(is_overlay(
            "<div id=\"root\" data-composition-id=\"g\" data-overlay data-duration=\"3\">"
        ));
        assert!(is_overlay(
            "<div\n  data-composition-id=\"g\"\n  data-overlay\n>"
        ));
        assert!(!is_overlay(
            "<div data-composition-id=\"g\"></div><div data-overlay></div>"
        ));
        assert!(!is_overlay(
            "<div data-composition-id=\"g\" data-overlay-ish>"
        ));
        assert_eq!(
            placement("<div data-composition-id=\"g\" data-overlay>"),
            "overlay"
        );
        // The cards fill the frame; the gaming overlays (a stamp, a sticker) come and go
        // with a move of their own, as does the swoosh wipe that fills it.
        for template in templates::all() {
            let html = template.html();
            assert!(
                !is_overlay(html) || has_own_entrance(html),
                "{}: an overlay template brings itself in",
                template.name
            );
        }
    }

    #[test]
    fn every_template_cuts_unless_told_to_ease() {
        // The bundled cards fill the frame, so their fades run only when the app asks for an
        // ease (a template in a short's slot over a camera scene), never by default.
        for template in templates::all()
            .iter()
            .filter(|t| !has_own_entrance(t.html()))
        {
            let html = template.html();
            assert!(
                html.contains("root.dataset.entrance === \"ease\""),
                "{} does not read data-entrance",
                template.name
            );
        }
    }

    #[test]
    fn every_template_is_a_valid_graphic() {
        let root = tempfile::tempdir().unwrap();
        for template in templates::all() {
            let declared = parse_declarations(template.html()).unwrap();
            assert!(
                !declared.is_empty() || template.name == "blank",
                "{}",
                template.name
            );
            let asset = create(root.path(), template.name, None, &Map::new()).unwrap();
            assert_eq!(asset.kind, AssetKind::Graphic);
            let dir = PathBuf::from(&asset.path);
            assert!(dir.join(ENTRY).is_file());
            assert_eq!(
                read_source(&dir).unwrap().template.as_deref(),
                Some(template.name)
            );
            let html = std::fs::read_to_string(dir.join(ENTRY)).unwrap();
            assert!(html.contains("data-composition-id"), "{}", template.name);
            assert!(
                !html.contains("http://") && !html.contains("https://"),
                "{} reaches the network",
                template.name
            );
        }
    }

    #[test]
    fn written_files_stay_inside_the_graphic() {
        let dir = tempfile::tempdir().unwrap();
        write_file(dir.path(), "assets/logo.svg", b"<svg/>").unwrap();
        assert!(dir.path().join("assets/logo.svg").is_file());
        for bad in ["../x.html", "/abs.html", "", "graphic.json", "a/../../b"] {
            assert!(write_file(dir.path(), bad, b"x").is_err(), "{bad}");
        }
    }

    #[test]
    fn a_write_never_follows_a_link_out_of_the_graphic() {
        let dir = tempfile::tempdir().unwrap();
        let graphic = dir.path().join("graphic");
        let outside = dir.path().join("outside");
        std::fs::create_dir_all(&graphic).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::write(outside.join("note.txt"), "keep").unwrap();
        let link = graphic.join("assets");
        #[cfg(unix)]
        std::os::unix::fs::symlink(&outside, &link).unwrap();
        #[cfg(windows)]
        {
            let made = std::process::Command::new("cmd")
                .args(["/C", "mklink", "/J"])
                .arg(&link)
                .arg(&outside)
                .output();
            if !made.is_ok_and(|o| o.status.success()) {
                return; // No junctions here (a restricted sandbox).
            }
        }
        let refused = write_file(&graphic, "assets/note.txt", b"overwritten").unwrap_err();
        assert!(refused.contains("link"), "{refused}");
        assert_eq!(
            std::fs::read_to_string(outside.join("note.txt")).unwrap(),
            "keep"
        );
        // The graphic's folder itself being a link is refused too.
        assert!(write_file(&link, "index.html", b"x").is_err());
    }

    #[test]
    fn the_placeholder_has_the_requested_shape() {
        let frame = placeholder_frame(1920, 1080, "Rendering");
        assert_eq!((frame.width, frame.height), (960, 540));
        let frame = placeholder_frame(480, 270, "Rendering");
        assert_eq!((frame.width, frame.height), (480, 270));
    }
}
