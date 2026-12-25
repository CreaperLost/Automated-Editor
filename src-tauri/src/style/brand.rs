//! A style's files as a graphic renders them, beyond the contract's tokens: a style block loads
//! the type part's fonts and names the logo (`--brand-logo`). The parts' files are part of the
//! render's hash, so changing a part renders the graphics that use it again.
use super::parts::Kit;
use super::Style;
use std::path::Path;

/// Where a render's copy of the style's files goes inside the staged composition.
pub const STAGE_DIR: &str = "aeroedits-brand";
/// A font face the app ships, for a style that names its family without a file of its own.
pub struct Face {
    pub file: &'static str,
    pub family: &'static str,
    /// Its weight in CSS: one, or the range it stands for.
    pub weight: &'static str,
    pub italic: bool,
    pub bytes: &'static [u8],
}

macro_rules! face {
    ($file:literal, $family:literal, $weight:literal, $italic:literal) => {
        Face {
            file: $file,
            family: $family,
            weight: $weight,
            italic: $italic,
            bytes: include_bytes!(concat!("../../assets/fonts/", $file)),
        }
    };
}

/// Inter Display at one of the captions' weights, standing for every weight near it.
const fn inter(at: usize, file: &'static str, weight: &'static str) -> Face {
    Face {
        file,
        family: crate::captions::fonts::BUNDLED_FAMILY,
        weight,
        italic: false,
        bytes: crate::captions::fonts::BUNDLED[at].1,
    }
}

/// Newsreader, IBM Plex Mono and Inter Display (SIL Open Font License,
/// `assets/fonts/LICENSE-*.txt`). Only Inter has Greek letters.
static SHIPPED: [Face; 9] = [
    face!("newsreader-400-normal.woff2", "Newsreader", "400", false),
    face!("newsreader-400-italic.woff2", "Newsreader", "400", true),
    face!("newsreader-700-normal.woff2", "Newsreader", "700", false),
    face!("IBMPlexMono-Regular.woff2", "IBM Plex Mono", "400", false),
    face!("IBMPlexMono-Bold.woff2", "IBM Plex Mono", "700", false),
    inter(0, "InterDisplay-Medium.ttf", "100 549"),
    inter(1, "InterDisplay-SemiBold.ttf", "550 649"),
    inter(2, "InterDisplay-Bold.ttf", "650 749"),
    inter(3, "InterDisplay-ExtraBold.ttf", "750 900"),
];

/// The faces the app ships for `family` (none for most).
pub fn shipped(family: &str) -> Vec<&'static Face> {
    SHIPPED
        .iter()
        .filter(|f| f.family.eq_ignore_ascii_case(family.trim()))
        .collect()
}

/// The shipped faces a type part uses: its fonts that name a shipped family and no file.
fn shipped_faces(kit: &Kit) -> Vec<&'static Face> {
    let mut out: Vec<&'static Face> = Vec::new();
    for font in kit.type_.fonts.each() {
        if font.file.is_none() {
            for face in shipped(&font.family) {
                if !out.iter().any(|o| std::ptr::eq(*o, face)) {
                    out.push(face);
                }
            }
        }
    }
    out
}

/// The `<style>` a render adds for `style`'s fonts and logo.
pub fn css(style: &Style, kit: &Kit) -> String {
    let fonts = &kit.type_.fonts;
    let mut css = String::new();
    for (font, which) in [
        (&fonts.title, "title"),
        (&fonts.body, "body"),
        (&fonts.data, "data"),
        (&fonts.marked, "marked"),
    ] {
        if let (Some(file), false) = (&font.file, font.family.is_empty()) {
            css.push_str(&format!(
                "@font-face {{ font-family: \"{}\"; src: url(\"{STAGE_DIR}/{file}\"); }} /* {which} */\n",
                font.family
            ));
        }
    }
    for face in shipped_faces(kit) {
        css.push_str(&format!(
            "@font-face {{ font-family: \"{}\"; src: url(\"{STAGE_DIR}/{}\"); font-weight: {}; font-style: {}; }}\n",
            face.family,
            face.file,
            face.weight,
            if face.italic { "italic" } else { "normal" }
        ));
    }
    if let Some(logo) = &style.logo {
        css.push_str(&format!(
            ":root {{ --brand-logo: url(\"{STAGE_DIR}/{logo}\"); }}\n"
        ));
    }
    css
}

/// `html` with `css` as the last style in its head, so it wins over the composition's own.
pub fn inject_css(html: &str, css: &str) -> String {
    inject_style(html, "aeroedits-brand", css)
}

/// `html` with `css` as the last style in its head, under the given id.
pub(crate) fn inject_style(html: &str, id: &str, css: &str) -> String {
    let block = format!("<style id=\"{id}\">\n{css}</style>\n");
    match html.find("</head>") {
        Some(at) => format!("{}{block}{}", &html[..at], &html[at..]),
        None => format!("{block}{html}"),
    }
}

/// `html` with the depth classes (`depth.css`) before its own styles, which may then set them
/// their own way, when it uses one.
fn inject_depth(html: &str) -> String {
    const CLASSES: [&str; 6] = ["stage", "solid", "slab", "tile", "tilt", "light"];
    if !CLASSES.iter().any(|c| html.contains(&format!("aero-{c}"))) {
        return html.to_string();
    }
    let block = format!(
        "<style id=\"aeroedits-depth\">\n{}</style>\n",
        super::parts::DEPTH_CSS.replace("\r\n", "\n")
    );
    match html.find("<style").or_else(|| html.find("</head>")) {
        Some(at) => format!("{}{block}{}", &html[..at], &html[at..]),
        None => format!("{block}{html}"),
    }
}

/// The type part's font files, by name in its folder.
fn font_files(kit: &Kit) -> impl Iterator<Item = &String> {
    kit.type_
        .fonts
        .each()
        .into_iter()
        .filter_map(|font| font.file.as_ref())
}

/// Copies the parts' and style's files into a render's staged composition and adds the style
/// block and the motion pack's numbers.
pub fn stage(style: &Style, motion: &str, stage: &Path) -> Result<(), String> {
    let kit = style.kit();
    let to = stage.join(STAGE_DIR);
    let copy = |from: &Path, file: &str, owner: &str| -> Result<(), String> {
        std::fs::create_dir_all(&to).map_err(|e| e.to_string())?;
        std::fs::copy(from.join(file), to.join(file))
            .map_err(|e| format!("{owner}: {file}: {e}"))?;
        Ok(())
    };
    if let (Some(from), Some(logo)) = (super::store::folder_of(style), &style.logo) {
        copy(&from, logo, &format!("Style \"{}\"", style.name))?;
    }
    if let Some(from) = kit.type_folder() {
        for file in font_files(&kit) {
            copy(&from, file, &format!("Type \"{}\"", kit.type_.name))?;
        }
    }
    for face in shipped_faces(&kit) {
        std::fs::create_dir_all(&to).map_err(|e| e.to_string())?;
        std::fs::write(to.join(face.file), face.bytes).map_err(|e| e.to_string())?;
    }
    let entry = stage.join(crate::graphics::ENTRY);
    let html = std::fs::read_to_string(&entry).map_err(|e| format!("{}: {e}", entry.display()))?;
    let html = inject_depth(&html);
    let html = inject_css(&html, &css(style, &kit));
    let html = super::parts::inject_motion(&html, motion);
    std::fs::write(&entry, html).map_err(|e| e.to_string())?;
    super::parts::stage_motion(stage)
}

/// The bytes that name a style in a render's hash: what [`stage`] gives the render (fonts, logo,
/// motion) and nothing else, so a changed caption or sound redraws no graphic (UI-26). Its colours
/// and sizes are in the render's look, hashed beside this.
pub fn fingerprint(style: &Style) -> Vec<u8> {
    let kit = style.kit();
    let mut out = css(style, &kit).into_bytes();
    out.extend(kit.motion.script.as_deref().unwrap_or("").as_bytes());
    out.extend(super::parts::MOTION_JS.as_bytes());
    out.extend(super::parts::DEPTH_CSS.as_bytes());
    if let (Some(folder), Some(logo)) = (super::store::folder_of(style), &style.logo) {
        out.extend_from_slice(logo.as_bytes());
        out.push(0);
        out.extend(std::fs::read(folder.join(logo)).unwrap_or_default());
    }
    if let Some(folder) = kit.type_folder() {
        for file in font_files(&kit) {
            out.extend_from_slice(file.as_bytes());
            out.push(0);
            out.extend(std::fs::read(folder.join(file)).unwrap_or_default());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// UI-26: only what a graphic shows draws it again.
    #[test]
    fn a_caption_or_frame_setting_does_not_change_the_graphics() {
        let style = Style::default();
        let mut other = style.clone();
        other.captions.emphasis_size = 1.6;
        assert_ne!(other, style);
        assert_eq!(fingerprint(&other), fingerprint(&style));
        let mut logo = style.clone();
        logo.logo = Some("logo.png".into());
        assert_ne!(fingerprint(&logo), fingerprint(&style));
    }

    #[test]
    fn a_graphic_with_solid_things_gets_the_depth_classes_before_its_own() {
        let html = "<head><style>.aero-solid{}</style></head><div class=\"aero-solid\">";
        let out = inject_depth(html);
        assert!(out.find("aeroedits-depth").unwrap() < out.find(".aero-solid{}").unwrap());
        assert_eq!(inject_depth("<head></head><p>flat"), "<head></head><p>flat");
    }

    #[test]
    fn the_block_sets_fonts_and_the_logo_and_goes_last_in_the_head() {
        let mut style = Style::default();
        let mut kit = style.kit();
        kit.type_.fonts.title.family = "Inter".into();
        kit.type_.fonts.title.file = Some("title-font.woff2".into());
        kit.type_.fonts.body.family = "Source Serif".into();
        style.logo = Some("logo.png".into());
        let block_css = css(&style, &kit);
        let html = inject_css("<head><style>a{}</style></head><body>", &block_css);
        let block = html.find("aeroedits-brand").unwrap();
        assert!(block > html.find("a{}").unwrap() && block < html.find("</head>").unwrap());
        assert!(html.contains("url(\"aeroedits-brand/title-font.woff2\")"));
        assert!(html.contains("--brand-logo"));
        assert!(!html.contains("--look-") && !html.contains("--brand-background"));
    }
}
