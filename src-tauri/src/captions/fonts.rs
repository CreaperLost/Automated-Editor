//! The captions' typeface: the style's title font (its file, or that family installed on this
//! computer), else the bundled Inter Display, at the caption weight. Letters the font lacks (Greek
//! in a Latin-only font) come from Inter Display at the same weight, so every caption draws.
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

/// Inter Display (SIL Open Font License, `assets/fonts/LICENSE-Inter.txt`), by weight.
pub(crate) const BUNDLED: [(u16, &[u8]); 4] = [
    (
        500,
        include_bytes!("../../assets/fonts/InterDisplay-Medium.ttf"),
    ),
    (
        600,
        include_bytes!("../../assets/fonts/InterDisplay-SemiBold.ttf"),
    ),
    (
        700,
        include_bytes!("../../assets/fonts/InterDisplay-Bold.ttf"),
    ),
    (
        800,
        include_bytes!("../../assets/fonts/InterDisplay-ExtraBold.ttf"),
    ),
];
pub const BUNDLED_FAMILY: &str = "Inter Display";
pub const WEIGHT_RANGE: (u16, u16) = (100, 900);
/// A font file larger than this is not read.
const MAX_FONT_BYTES: u64 = 40 * 1024 * 1024;

fn weight_name(weight: u16) -> &'static str {
    match weight {
        0..=150 => "Thin",
        151..=250 => "Extra Light",
        251..=350 => "Light",
        351..=450 => "Regular",
        451..=550 => "Medium",
        551..=650 => "Semibold",
        651..=750 => "Bold",
        751..=850 => "Extra Bold",
        _ => "Black",
    }
}

/// The bundled weight nearest `weight`; halfway goes heavier, since captions need weight.
fn nearest_bundled(weight: u16) -> usize {
    BUNDLED
        .iter()
        .enumerate()
        .min_by_key(|(_, (w, _))| ((*w as i32 - weight as i32).abs() * 2, u16::MAX - *w))
        .map(|(i, _)| i)
        .unwrap_or(2)
}

/// Inter Display at the bundled weight nearest `weight`.
pub fn bundled(weight: u16) -> &'static fontdue::Font {
    static FONTS: [OnceLock<fontdue::Font>; 4] = [
        OnceLock::new(),
        OnceLock::new(),
        OnceLock::new(),
        OnceLock::new(),
    ];
    let i = nearest_bundled(weight);
    FONTS[i].get_or_init(|| {
        fontdue::Font::from_bytes(BUNDLED[i].1, fontdue::FontSettings::default())
            .expect("bundled caption font parses")
    })
}

/// The font captions draw with and the one that fills in letters it lacks.
#[derive(Clone)]
pub struct Typeface {
    /// A font of the kit's; `None` draws everything with the fallback.
    primary: Option<Arc<fontdue::Font>>,
    fallback: &'static fontdue::Font,
    /// Which font it is and why, for the user and agents.
    pub label: String,
}

impl Typeface {
    pub fn bundled(weight: u16) -> Self {
        let i = nearest_bundled(weight);
        Self {
            primary: None,
            fallback: bundled(weight),
            label: format!("{BUNDLED_FAMILY} {}", weight_name(BUNDLED[i].0)),
        }
    }

    /// The font that draws `ch`.
    pub fn font_for(&self, ch: char) -> &fontdue::Font {
        match &self.primary {
            Some(font) if ch.is_whitespace() || font.lookup_glyph_index(ch) != 0 => font,
            _ => self.fallback,
        }
    }

    /// `font` for every letter it has, this typeface for the rest.
    pub fn with(&self, font: Arc<fontdue::Font>) -> Self {
        Self {
            primary: Some(font),
            ..self.clone()
        }
    }

    /// The font whose line height and spacing a caption takes.
    pub fn main(&self) -> &fontdue::Font {
        self.primary.as_deref().unwrap_or(self.fallback)
    }

    /// Letters of `text` the kit's font lacks, drawn with the fallback instead.
    pub fn borrowed(&self, text: &str) -> Vec<char> {
        let Some(font) = &self.primary else {
            return Vec::new();
        };
        let mut out: Vec<char> = text
            .chars()
            .filter(|c| !c.is_whitespace() && font.lookup_glyph_index(*c) == 0)
            .collect();
        out.sort_unstable();
        out.dedup();
        out
    }
}

/// The typeface for `kit`'s title font (its type part's) at `weight`.
pub fn resolve(kit: &crate::style::parts::Kit, weight: u16) -> Typeface {
    let folder = kit.type_folder().unwrap_or_default();
    resolve_in(&kit.type_.fonts.title, &folder, &kit.type_.name, weight)
}

/// How far a word leans when it has to stand in for a slanted one: about 11 degrees.
pub const SLANT: f32 = 0.2;

/// The font of a caption's marked word, when `kit`'s type part names one for it.
pub fn marked(kit: &crate::style::parts::Kit) -> Option<Arc<fontdue::Font>> {
    let font = &kit.type_.fonts.marked;
    if let Some(file) = &font.file {
        return load(&kit.type_folder()?.join(file));
    }
    let faces = crate::style::brand::shipped(&font.family);
    let face = faces.iter().find(|f| f.italic).or(faces.first())?;
    static SHIPPED: OnceLock<Mutex<HashMap<&'static str, Arc<fontdue::Font>>>> = OnceLock::new();
    let mut kept = SHIPPED.get_or_init(Default::default).lock().ok()?;
    if let Some(font) = kept.get(face.file) {
        return Some(font.clone());
    }
    let bytes = unpacked(face.bytes.to_vec())?;
    let font = Arc::new(fontdue::Font::from_bytes(bytes, fontdue::FontSettings::default()).ok()?);
    kept.insert(face.file, font.clone());
    Some(font)
}

/// The typeface for `font` (its file in `folder`) of style `owner` at `weight`.
fn resolve_in(font: &crate::style::Font, folder: &Path, owner: &str, weight: u16) -> Typeface {
    let plain = Typeface::bundled(weight);
    let family = font.family.trim();
    if family.is_empty() {
        return plain;
    }
    let with = |font: Arc<fontdue::Font>, how: String| Typeface {
        primary: Some(font),
        label: how,
        ..plain.clone()
    };
    if let Some(file) = &font.file {
        let path = folder.join(file);
        let extension = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let readable = matches!(extension.as_str(), "ttf" | "otf" | "woff" | "woff2");
        if readable {
            if let Some(font) = load(&path) {
                return with(font, format!("{family} (the {owner} style's font file)"));
            }
        }
        if let Some(found) = installed(family, weight).and_then(|p| Some((load(&p)?, p))) {
            return with(found.0, installed_label(family, &found.1, owner));
        }
        let why = if readable {
            format!("the {owner} style's font file {file} is missing or damaged")
        } else {
            format!(
                "the {owner} style's font is a .{extension} file, which captions can't read: \
                 give the style a .ttf, .otf, .woff or .woff2, or install {family}"
            )
        };
        return Typeface {
            label: format!("{} ({why})", plain.label),
            ..plain
        };
    }
    if normalized(family) == "inter" || normalized(family) == normalized(BUNDLED_FAMILY) {
        return Typeface {
            label: format!("{} (the {owner} style's font)", plain.label),
            ..plain
        };
    }
    match installed(family, weight).and_then(|p| Some((load(&p)?, p))) {
        Some((font, path)) => with(font, installed_label(family, &path, owner)),
        None => Typeface {
            label: format!(
                "{} ({family}, the {owner} style's font, is not installed on this computer)",
                plain.label
            ),
            ..plain
        },
    }
}

fn installed_label(family: &str, path: &Path, owner: &str) -> String {
    let file = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
    format!("{family} (the {owner} style's font, installed: {file})")
}

fn normalized(family: &str) -> String {
    family
        .chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// A font file, read once while it stays the same size and age.
fn load(path: &Path) -> Option<Arc<fontdue::Font>> {
    type Cache = HashMap<PathBuf, (u64, Option<std::time::SystemTime>, Arc<fontdue::Font>)>;
    static CACHE: OnceLock<Mutex<Cache>> = OnceLock::new();
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() > MAX_FONT_BYTES {
        return None;
    }
    let stamp = (meta.len(), meta.modified().ok());
    let cache = CACHE.get_or_init(Default::default);
    if let Some((len, modified, font)) = cache.lock().ok()?.get(path) {
        if (*len, *modified) == stamp {
            return Some(font.clone());
        }
    }
    let bytes = unpacked(std::fs::read(path).ok()?)?;
    let font = Arc::new(fontdue::Font::from_bytes(bytes, fontdue::FontSettings::default()).ok()?);
    cache
        .lock()
        .ok()?
        .insert(path.to_path_buf(), (stamp.0, stamp.1, font.clone()));
    Some(font)
}

/// A web font (WOFF or WOFF2, known by its first bytes, whatever its name) as the TrueType or
/// OpenType font it packs; any other font as it is.
fn unpacked(bytes: Vec<u8>) -> Option<Vec<u8>> {
    match bytes.get(..4) {
        Some(b"wOFF") => wuff::decompress_woff1(&bytes).ok(),
        Some(b"wOF2") => wuff::decompress_woff2(&bytes).ok(),
        _ => Some(bytes),
    }
    .filter(|font| font.len() as u64 <= MAX_FONT_BYTES)
}

fn font_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if cfg!(windows) {
        if let Some(windir) = std::env::var_os("WINDIR") {
            dirs.push(PathBuf::from(windir).join("Fonts"));
        }
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            dirs.push(PathBuf::from(local).join("Microsoft/Windows/Fonts"));
        }
    } else if cfg!(target_os = "macos") {
        dirs.push("/System/Library/Fonts".into());
        dirs.push("/Library/Fonts".into());
        if let Some(home) = std::env::var_os("HOME") {
            dirs.push(PathBuf::from(home).join("Library/Fonts"));
        }
    } else {
        dirs.push("/usr/share/fonts/truetype".into());
        if let Some(home) = std::env::var_os("HOME") {
            dirs.push(PathBuf::from(home).join(".local/share/fonts"));
        }
    }
    dirs
}

/// The installed upright, static file of `family` nearest `weight`.
fn installed(family: &str, weight: u16) -> Option<PathBuf> {
    installed_faces(family)
        .into_iter()
        .min_by_key(|(w, _)| (*w as i32 - weight as i32).abs())
        .map(|(_, path)| path)
}

/// How far an installed weight may be from the one asked for and still count as it.
const WEIGHT_SLACK: i32 = 100;

/// Whether `font` (its file in `folder`, or installed on this computer) is there for a render
/// at each of `weights`: `Ok` says how, `Err` why not and what is there instead. A style's
/// file is one weight, drawn at all of them.
pub fn availability(
    font: &crate::style::Font,
    folder: Option<&Path>,
    weights: &[u16],
) -> Result<String, String> {
    let family = font.family.trim();
    if family.is_empty() {
        return Ok("the system's font".into());
    }
    if let Some(file) = font.file.as_deref().filter(|f| !f.trim().is_empty()) {
        let path = match folder {
            Some(folder) if !Path::new(file).is_absolute() => folder.join(file),
            _ => PathBuf::from(file),
        };
        return if path.is_file() {
            Ok(format!("{family}, the style's file {file}"))
        } else {
            Err(format!("{family}'s file {file} is missing from the style"))
        };
    }
    if !crate::style::brand::shipped(family).is_empty() {
        return Ok(format!("{family}, built into Aero Studio"));
    }
    let faces = installed_faces(family);
    if faces.is_empty() {
        let like = similar_installed(family);
        return Err(format!(
            "{family} is not installed on this computer and the style has no file for it{}: \
             give its file (`file`, a .ttf, .otf or .woff2 path), install it, or leave the \
             family empty for the system's font",
            if like.is_empty() {
                String::new()
            } else {
                format!(" (installed with a name like it: {})", like.join(", "))
            }
        ));
    }
    let mut have: Vec<u16> = faces.iter().map(|(w, _)| *w).collect();
    have.sort_unstable();
    have.dedup();
    let missing: Vec<String> = weights
        .iter()
        .filter(|w| {
            !have
                .iter()
                .any(|h| (*h as i32 - **w as i32).abs() <= WEIGHT_SLACK)
        })
        .map(|w| w.to_string())
        .collect();
    let have_text = have
        .iter()
        .map(|w| w.to_string())
        .collect::<Vec<_>>()
        .join(", ");
    if missing.is_empty() {
        Ok(format!("{family}, installed at {have_text}"))
    } else {
        Err(format!(
            "{family} is installed only at {have_text}, and the style uses {}: install that \
             weight or give the style a file",
            missing.join(", ")
        ))
    }
}

/// Up to six installed font files whose names start like `family`'s first word, for a family
/// that isn't there.
fn similar_installed(family: &str) -> Vec<String> {
    let first = family.split_whitespace().next().unwrap_or(family);
    let key: String = normalized(first).chars().take(4).collect();
    if key.len() < 3 {
        return Vec::new();
    }
    let mut out: Vec<String> = Vec::new();
    for dir in font_dirs() {
        for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            let path = entry.path();
            let lower = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            if !(lower.ends_with(".ttf") || lower.ends_with(".otf")) {
                continue;
            }
            let stem = path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .split(['-', '_'])
                .next()
                .unwrap_or("")
                .to_string();
            if normalized(&stem).starts_with(&key) && !out.contains(&stem) {
                out.push(stem);
            }
            if out.len() == 6 {
                return out;
            }
        }
    }
    out
}

/// The installed upright, static files of `family`, with their weights. Only files whose name
/// starts with the family's (`Montserrat-Bold.ttf`, `segoeuib.ttf`) are opened, so a folder of
/// a thousand fonts is not read through.
fn installed_faces(family: &str) -> Vec<(u16, PathBuf)> {
    let key = normalized(family);
    if key.is_empty() {
        return Vec::new();
    }
    let mut faces = Vec::new();
    for dir in font_dirs() {
        for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            let path = entry.path();
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            let lower = name.to_ascii_lowercase();
            if !(lower.ends_with(".ttf") || lower.ends_with(".otf"))
                || !normalized(name).starts_with(&key)
                || entry.metadata().map_or(true, |m| m.len() > MAX_FONT_BYTES)
            {
                continue;
            }
            let Ok(bytes) = std::fs::read(&path) else {
                continue;
            };
            let Ok(face) = ttf_parser::Face::parse(&bytes, 0) else {
                continue;
            };
            if face.is_italic() || face.is_oblique() || face.is_variable() {
                continue;
            }
            let named = face.names().into_iter().any(|n| {
                matches!(
                    n.name_id,
                    ttf_parser::name_id::TYPOGRAPHIC_FAMILY | ttf_parser::name_id::FAMILY
                ) && n.to_string().is_some_and(|s| normalized(&s) == key)
            });
            if !named {
                continue;
            }
            faces.push((face.weight().to_number(), path));
        }
    }
    faces
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_bundled_weight_draws_greek_and_the_nearest_is_picked() {
        for (weight, _) in BUNDLED {
            let font = bundled(weight);
            for c in "αβγδεζηθικλμνξοπρσςτυφχψωάέήίόύώϊϋΐΰΑΩΆΈΉΊΌΎΏΪΫ;·".chars()
            {
                assert_ne!(font.lookup_glyph_index(c), 0, "no {c} at {weight}");
            }
        }
        assert_eq!(BUNDLED[nearest_bundled(650)].0, 700);
        assert_eq!(BUNDLED[nearest_bundled(760)].0, 800);
        assert_eq!(BUNDLED[nearest_bundled(600)].0, 600);
        assert_eq!(BUNDLED[nearest_bundled(300)].0, 500);
        assert_eq!(Typeface::bundled(650).label, "Inter Display Bold");
    }

    fn font(family: &str, file: Option<&str>) -> crate::style::Font {
        crate::style::Font {
            family: family.into(),
            file: file.map(Into::into),
        }
    }

    fn resolve(font: crate::style::Font, folder: &Path, weight: u16) -> Typeface {
        super::resolve_in(&font, &folder.join("Mine"), "Mine", weight)
    }

    /// `sfnt` packed as WOFF 1.0: each table zlib-compressed, in the order the font lists them.
    fn woff1(sfnt: &[u8]) -> Vec<u8> {
        use std::io::Write;
        let u16_at = |at: usize| u16::from_be_bytes([sfnt[at], sfnt[at + 1]]);
        let u32_at = |at: usize| u32::from_be_bytes(sfnt[at..at + 4].try_into().unwrap());
        let count = u16_at(4) as usize;
        let mut directory = Vec::new();
        let mut data = Vec::new();
        let data_start = 44 + 20 * count;
        let mut sfnt_size = 12 + 16 * count as u32;
        for i in 0..count {
            let record = 12 + 16 * i;
            let (offset, length) = (u32_at(record + 8) as usize, u32_at(record + 12) as usize);
            let table = &sfnt[offset..offset + length];
            let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::best());
            z.write_all(table).unwrap();
            let packed = z.finish().unwrap();
            let stored = if packed.len() < table.len() {
                packed
            } else {
                table.to_vec()
            };
            directory.extend_from_slice(&sfnt[record..record + 4]);
            directory.extend_from_slice(&((data_start + data.len()) as u32).to_be_bytes());
            directory.extend_from_slice(&(stored.len() as u32).to_be_bytes());
            directory.extend_from_slice(&(length as u32).to_be_bytes());
            directory.extend_from_slice(&sfnt[record + 4..record + 8]);
            data.extend_from_slice(&stored);
            data.resize(data.len().next_multiple_of(4), 0);
            sfnt_size += (length as u32).next_multiple_of(4);
        }
        let mut out = Vec::new();
        out.extend_from_slice(b"wOFF");
        out.extend_from_slice(&sfnt[0..4]);
        out.extend_from_slice(&((data_start + data.len()) as u32).to_be_bytes());
        out.extend_from_slice(&(count as u16).to_be_bytes());
        out.extend_from_slice(&[0, 0]);
        out.extend_from_slice(&sfnt_size.to_be_bytes());
        out.extend_from_slice(&[0, 1, 0, 0]);
        out.extend_from_slice(&[0; 20]);
        out.extend_from_slice(&directory);
        out.extend_from_slice(&data);
        out
    }

    #[test]
    fn a_kit_file_is_used_and_lends_nothing_it_has() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("Mine")).unwrap();
        std::fs::write(dir.path().join("Mine/brand.ttf"), BUNDLED[0].1).unwrap();
        let face = resolve(font("Brand Sans", Some("brand.ttf")), dir.path(), 700);
        assert!(face
            .label
            .starts_with("Brand Sans (the Mine style's font file)"));
        assert!(face.borrowed("Γειά σου").is_empty());
        // A web font is unpacked, whatever it is named.
        std::fs::write(dir.path().join("Mine/brand.woff"), woff1(BUNDLED[0].1)).unwrap();
        let face = resolve(font("Brand Sans", Some("brand.woff")), dir.path(), 700);
        assert!(face
            .label
            .starts_with("Brand Sans (the Mine style's font file)"));
        assert_ne!(face.main().lookup_glyph_index('Γ'), 0);
        // A file it can't read: the bundled one, saying why.
        std::fs::write(dir.path().join("Mine/broken.woff2"), b"wOF2 not really").unwrap();
        let face = resolve(
            font("Nowhere Font Xyz", Some("broken.woff2")),
            dir.path(),
            700,
        );
        assert!(
            face.label.contains("broken.woff2 is missing or damaged"),
            "{}",
            face.label
        );
        let face = resolve(font("Nowhere Font Xyz", Some("brand.eot")), dir.path(), 700);
        assert!(face.label.contains("can't read"), "{}", face.label);
        // Not installed anywhere: the bundled one.
        let face = resolve(font("Nowhere Font Xyz", None), dir.path(), 700);
        assert!(face.label.contains("is not installed"), "{}", face.label);
        let face = resolve(font("Inter", None), dir.path(), 600);
        assert_eq!(face.label, "Inter Display Semibold (the Mine style's font)");
    }
}
