//! Pictures brought into a graphic from outside the image library (FCL-6): a screenshot or a
//! picture of the user's, or one an image model draws in the video's look. Each is kept in the
//! graphic's `images/` folder beside library pictures, and `pictures.json` records where it
//! came from, so the check before export knows what to credit and what to disclose.
use crate::image_library::{self as library, Look, GRAPHIC_DIR};
use crate::publish::generate::Draw;
use serde::{Deserialize, Serialize};
use std::path::Path;

/// The variable a picture part shows its picture from.
pub const VARIABLE: &str = "picture";
/// The variable a picture part shows its label from (FCL-16): "Recreation" or "Illustration"
/// on a made picture standing in for a real one.
pub const MARK_VARIABLE: &str = "mark";
/// The labels a made picture standing in for a real one can carry.
pub const MARKS: [&str; 2] = ["Recreation", "Illustration"];
/// The graphic's record of the pictures brought in.
pub const RECORD: &str = "pictures.json";
/// A picture's longest side, at most: larger ones are scaled down when they come in.
const LONGEST: u32 = 2560;
/// A drawn picture's longest side.
const DRAWN_LONGEST: u32 = 1920;
/// Library pictures of the look sent with a brief, so the drawing follows the look.
const REFERENCES: usize = 2;

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Origin {
    /// A file: a screenshot or a picture the user gave.
    File,
    /// Drawn by an image model.
    Drawn,
    /// Found on the web, its licence read from the file's own page (FCL-16).
    Web,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Picture {
    /// Its path in the graphic's folder (`images/own-chat-window.png`).
    pub file: String,
    pub origin: Origin,
    /// A file's credit, as the description gives it; empty for one with no web origin (the
    /// user's own, or made by the agent).
    #[serde(default)]
    pub source: String,
    /// The file's own name, when it came from one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
    /// What a drawn picture shows, as asked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub brief: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cost_usd: Option<f64>,
    /// A web picture's licence as its page gives it ("CC BY 4.0", "Public domain").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub licence: Option<String>,
    /// A web picture's own page, where the licence was read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page: Option<String>,
    /// A made picture's on-screen label (one of [`MARKS`]) when it stands in for a real one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mark: Option<String>,
}

impl Picture {
    /// In a line: what it is and what it asks for.
    pub fn line(&self) -> String {
        match self.origin {
            Origin::Drawn => format!(
                "{}: drawn by {} ({})",
                self.file,
                self.model.as_deref().unwrap_or("an image model"),
                self.brief.as_deref().unwrap_or("")
            ),
            Origin::File if self.source.is_empty() => {
                format!("{}: no web origin, no credit", self.file)
            }
            Origin::File => format!("{}: credit {}", self.file, self.source),
            Origin::Web => format!(
                "{}: {} from {}{}",
                self.file,
                self.licence.as_deref().unwrap_or("licence unknown"),
                self.page.as_deref().unwrap_or("the web"),
                if self.source.is_empty() {
                    String::new()
                } else {
                    format!(", credit {}", self.source)
                }
            ),
        }
    }

    /// The credit the description must give, when there is one.
    pub fn credit(&self) -> Option<&str> {
        (matches!(self.origin, Origin::File | Origin::Web) && !self.source.trim().is_empty())
            .then_some(self.source.trim())
    }
}

/// The label for `mark` ("recreation" or "illustration", any case), or why not.
pub fn mark(mark: &str) -> Result<String, String> {
    MARKS
        .iter()
        .find(|m| m.eq_ignore_ascii_case(mark.trim()))
        .map(|m| m.to_string())
        .ok_or_else(|| format!("`mark` is recreation or illustration, not \"{mark}\""))
}

/// A web picture's licence, as its own page gives it (FCL-16).
#[derive(Clone, Debug, PartialEq)]
pub struct WebLicence {
    /// "Public domain", "CC0" or "CC BY 4.0".
    pub name: String,
    /// Who made it, when the page says.
    pub author: Option<String>,
    /// The credit the description gives: empty for public domain and CC0.
    pub credit: String,
}

/// The text inside the first element with class `class` in `html`, tags stripped.
fn class_text(html: &str, class: &str) -> Option<String> {
    let at = html.find(&format!("class=\"{class}\""))?;
    let open = at + html[at..].find('>')? + 1;
    let close = open + html[open..].find("</")?;
    let text = strip_tags(&html[open..close]);
    (!text.is_empty()).then_some(text)
}

fn strip_tags(html: &str) -> String {
    let mut out = String::new();
    let mut inside = false;
    for c in html.chars() {
        match c {
            '<' => inside = true,
            '>' => inside = false,
            _ if !inside => out.push(c),
            _ => {}
        }
    }
    out.replace("&amp;", "&")
        .replace("&#160;", " ")
        .replace("&nbsp;", " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// The text of the cell after the cell with id `id` (a Commons file page's information table).
fn cell_after(html: &str, id: &str) -> Option<String> {
    let at = html.find(&format!("id=\"{id}\""))?;
    let rest = &html[at..];
    let next = rest[1..].find("<td")? + 1;
    let open = next + rest[next..].find('>')? + 1;
    let close = open + rest[open..].find("</td>")?;
    let text = strip_tags(&rest[open..close]);
    (!text.is_empty()).then_some(text)
}

/// The licence named by a short name or a creativecommons.org link: public domain, CC0 or
/// CC BY (with its version); anything else (share-alike, non-commercial, no derivatives, all
/// rights reserved) is refused.
fn allowed(name: &str) -> Result<String, String> {
    let lower = name.trim().to_lowercase();
    let refused = || {
        Err(format!(
            "Its page gives the licence \"{}\": only public domain, CC0 or CC BY pictures can \
             come in",
            name.trim()
        ))
    };
    if lower.contains("publicdomain/zero") || lower == "cc0" || lower.starts_with("cc0 ") {
        return Ok("CC0".into());
    }
    if lower.contains("publicdomain/mark")
        || lower == "public domain"
        || lower.starts_with("pd-")
        || lower == "pd"
    {
        return Ok("Public domain".into());
    }
    let by = lower
        .split("/licenses/by/")
        .nth(1)
        .map(|v| v.trim_end_matches('/').to_string())
        .or_else(|| {
            lower
                .strip_prefix("cc by ")
                .or_else(|| lower.strip_prefix("cc-by-"))
                .map(str::to_string)
        });
    match by {
        Some(version)
            if !version.is_empty() && version.chars().all(|c| c.is_ascii_digit() || c == '.') =>
        {
            Ok(format!("CC BY {version}"))
        }
        _ => refused(),
    }
}

/// Reads the licence of picture `image_url` from `html`, the picture's own page at
/// `page_url`: a Commons file page's machine-readable licence, else a `rel="license"` link to
/// creativecommons.org. The picture must be on the page, and CC BY needs an author to credit.
pub fn licence_from_page(
    page_url: &str,
    html: &str,
    image_url: &str,
) -> Result<WebLicence, String> {
    let file = image_url
        .split(['?', '#'])
        .next()
        .unwrap_or_default()
        .rsplit('/')
        .next()
        .unwrap_or_default();
    if file.is_empty() || !html.contains(file) {
        return Err(format!(
            "The picture {file} isn't on {page_url}: give the picture's own page (its file \
             page, where its licence is), not a search result"
        ));
    }
    let (name, author) = if let Some(short) = class_text(html, "licensetpl_short") {
        let author =
            class_text(html, "licensetpl_attr").or_else(|| cell_after(html, "fileinfotpl_aut"));
        (allowed(&short)?, author)
    } else if let Some(at) = html.find("rel=\"license\"") {
        let tag_start = html[..at].rfind('<').unwrap_or(at);
        let tag_end = at + html[at..].find('>').unwrap_or(0);
        let tag = &html[tag_start..tag_end];
        let href = tag
            .split("href=\"")
            .nth(1)
            .and_then(|h| h.split('"').next())
            .unwrap_or_default();
        if !href.contains("creativecommons.org") {
            return Err(format!(
                "{page_url} links a licence that isn't a Creative Commons one ({href}): only \
                 public domain, CC0 or CC BY pictures can come in"
            ));
        }
        let author = html
            .find("cc:attributionName")
            .and_then(|at| {
                let close = at + html[at..].find('>')? + 1;
                let end = close + html[close..].find('<')?;
                Some(strip_tags(&html[close..end]))
            })
            .filter(|a| !a.is_empty());
        (allowed(href)?, author)
    } else {
        return Err(format!(
            "{page_url} gives no licence for the picture: only public domain, CC0 or CC BY \
             pictures whose own page says so can come in"
        ));
    };
    let credit = if name.starts_with("CC BY") {
        let author = author.clone().ok_or(format!(
            "{page_url} gives the picture as {name} but names nobody to credit: pick another"
        ))?;
        format!("Picture: {author}, {name}, {page_url}")
    } else {
        String::new()
    };
    Ok(WebLicence {
        name,
        author,
        credit,
    })
}

/// The credits the graphics of project `root` ask for (web pictures under CC BY, credited
/// files, shown in them), each once, in folder order.
pub fn credits(root: &Path) -> Vec<String> {
    let Ok(folders) = std::fs::read_dir(root.join(super::GRAPHICS_DIR)) else {
        return Vec::new();
    };
    let mut dirs: Vec<std::path::PathBuf> = folders.flatten().map(|e| e.path()).collect();
    dirs.sort();
    let mut out: Vec<String> = Vec::new();
    for dir in dirs {
        for picture in shown(&dir) {
            if let Some(credit) = picture.credit() {
                if !out.iter().any(|c| c == credit) {
                    out.push(credit.to_string());
                }
            }
        }
    }
    out
}

/// `description` with the credits it doesn't give yet added at its end (FCL-16: at release).
pub fn with_credits(description: &str, credits: &[String]) -> String {
    let lower = description.to_lowercase();
    let missing: Vec<&String> = credits
        .iter()
        .filter(|c| !lower.contains(&c.to_lowercase()))
        .collect();
    if missing.is_empty() {
        return description.to_string();
    }
    let mut out = description.trim_end().to_string();
    out.push_str("\n\n");
    out.push_str(
        &missing
            .iter()
            .map(|c| c.as_str())
            .collect::<Vec<_>>()
            .join("\n"),
    );
    out
}

/// The pictures recorded in a graphic's folder, whose files are still there.
pub fn recorded(graphic_dir: &Path) -> Vec<Picture> {
    let all: Vec<Picture> = crate::files::load_json(&graphic_dir.join(RECORD)).unwrap_or_default();
    all.into_iter()
        .filter(|p| graphic_dir.join(&p.file).is_file())
        .collect()
}

/// The recorded pictures the graphic still shows: its variables (`graphic.json`) or its own
/// page, scripts or styles name the file. One swapped for another stays recorded, so an undo
/// brings it back credited, but it is no longer credited or disclosed (30 Dec: a page taken
/// again asked for the same credit twice).
pub fn shown(graphic_dir: &Path) -> Vec<Picture> {
    let all = recorded(graphic_dir);
    if all.is_empty() {
        return all;
    }
    let mut text = String::new();
    let mut folders = vec![graphic_dir.to_path_buf()];
    while let Some(folder) = folders.pop() {
        let Ok(entries) = std::fs::read_dir(&folder) else {
            continue;
        };
        for path in entries.flatten().map(|e| e.path()) {
            if path.is_dir() {
                folders.push(path);
                continue;
            }
            let name = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or_default();
            let ext = path
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or_default();
            let names_files = name == super::SOURCE_FILE
                || matches!(
                    ext.to_ascii_lowercase().as_str(),
                    "html" | "htm" | "js" | "mjs" | "css" | "svg"
                );
            if names_files {
                text.push_str(&std::fs::read_to_string(&path).unwrap_or_default());
                text.push('\n');
            }
        }
    }
    all.into_iter().filter(|p| text.contains(&p.file)).collect()
}

/// The record with `picture` in it (one taking the same file is replaced), as the file holds it.
pub fn record_with(graphic_dir: &Path, picture: Picture) -> Result<Vec<u8>, String> {
    let mut all = recorded(graphic_dir);
    all.retain(|p| p.file != picture.file);
    all.push(picture);
    serde_json::to_vec_pretty(&all).map_err(|e| e.to_string())
}

/// A short file name from words: lower case, letters, digits and dashes.
fn slug(words: &str) -> String {
    let out = crate::ids::slug(words, 32);
    if out.is_empty() {
        "picture".into()
    } else {
        out
    }
}

/// A free path for a new picture: `images/<prefix>-<slug>.<ext>`, numbered when taken.
pub fn free_path(graphic_dir: &Path, prefix: &str, words: &str, ext: &str) -> String {
    let stem = format!("{prefix}-{}", slug(words));
    (1..)
        .map(|n| {
            if n == 1 {
                format!("{GRAPHIC_DIR}/{stem}.{ext}")
            } else {
                format!("{GRAPHIC_DIR}/{stem}-{n}.{ext}")
            }
        })
        .find(|p| !graphic_dir.join(p).exists())
        .unwrap_or_default()
}

/// A picture file as a graphic keeps it: PNG or JPEG, scaled down when its longest side is
/// over [`LONGEST`]. Returns the bytes, their extension and the size.
pub fn take(bytes: &[u8]) -> Result<(Vec<u8>, &'static str, (u32, u32)), String> {
    let ext = crate::publish::image_kind(bytes)
        .ok_or("Only PNG and JPEG pictures can come in (a screenshot is PNG)")?;
    let img =
        image::load_from_memory(bytes).map_err(|e| format!("The picture can't be read: {e}"))?;
    let (w, h) = (img.width(), img.height());
    if w.max(h) <= LONGEST {
        return Ok((bytes.to_vec(), ext, (w, h)));
    }
    let small = img.resize(LONGEST, LONGEST, image::imageops::FilterType::Lanczos3);
    let size = (small.width(), small.height());
    Ok((encode(&small, ext)?, ext, size))
}

fn encode(img: &image::DynamicImage, ext: &str) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    if ext == "png" {
        img.write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png)
            .map_err(|e| e.to_string())?;
    } else {
        let encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 90);
        img.to_rgb8()
            .write_with_encoder(encoder)
            .map_err(|e| e.to_string())?;
    }
    Ok(out)
}

/// What the image model is told: an illustration of `brief` in `look`, standing for an idea,
/// or with `mark`, standing in for the real person, place or document it describes.
pub fn prompt(
    brief: &str,
    look: &Look,
    aspect: &str,
    with_references: bool,
    mark: Option<&str>,
) -> String {
    let mut out = format!(
        "An illustration for a video, {aspect}.\n\nWhat it shows: {}\n\nThe look: {} Ground \
         {}, accent {} (on the one thing that matters).",
        brief.trim(),
        look.description.trim(),
        look.ground,
        look.accent
    );
    if with_references {
        out.push_str(
            "\n\nThe pictures attached are drawn in this look: match their drawing, line, \
             colour and how much they show, not their subject.",
        );
    }
    out.push_str(match mark {
        Some(_) => {
            "\n\nIt stands in for the real person, place or document described, and the video \
             labels it on screen: drawn, never passed off as a photograph. No words, letters or \
             numbers, no logos, no watermark."
        }
        None => {
            "\n\nIt stands for the idea: not a photograph, not a real screen, product, person or \
             event. No words, letters or numbers, no logos, no watermark."
        }
    });
    out
}

/// A drawn picture, ready to keep.
pub struct Drawn {
    pub bytes: Vec<u8>,
    pub size: (u32, u32),
    pub cost_usd: Option<f64>,
}

/// Draws `brief` in `look` at `aspect` ("16:9", "9:16"), with the look's nearest library
/// pictures as references, and keeps it as a JPEG of at most [`DRAWN_LONGEST`].
pub fn draw(
    brief: &str,
    look: &Look,
    aspect: &str,
    mark: Option<&str>,
    model: &str,
    draw: &dyn Draw,
) -> Result<Drawn, String> {
    if brief.split_whitespace().count() < 3 {
        return Err("Describe the picture in `brief`: what it shows, in a few words".into());
    }
    let mut refs: Vec<&library::Image> = library::search(brief, Some(&[look.id.as_str()]));
    if refs.is_empty() {
        refs = library::catalog()
            .images
            .iter()
            .filter(|i| i.look == look.id)
            .collect();
    }
    let references: Vec<(String, Vec<u8>)> = refs
        .iter()
        .filter(|i| i.look == look.id)
        .take(REFERENCES)
        .map(|i| {
            let mime = if i.file.ends_with(".svg") {
                "image/svg+xml"
            } else {
                "image/webp"
            };
            (mime.to_string(), i.bytes().to_vec())
        })
        .collect();
    let made = draw.draw(
        model,
        &prompt(brief, look, aspect, !references.is_empty(), mark),
        &references,
        aspect,
    )?;
    let img = image::load_from_memory(&made.bytes)
        .map_err(|e| format!("The image model's picture could not be read: {e}"))?;
    let img = if img.width().max(img.height()) > DRAWN_LONGEST {
        img.resize(
            DRAWN_LONGEST,
            DRAWN_LONGEST,
            image::imageops::FilterType::Lanczos3,
        )
    } else {
        img
    };
    Ok(Drawn {
        bytes: encode(&img, "jpg")?,
        size: (img.width(), img.height()),
        cost_usd: made.cost_usd,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use parking_lot::Mutex;

    pub(crate) fn png(w: u32, h: u32) -> Vec<u8> {
        let img = image::RgbImage::from_fn(w, h, |x, _| image::Rgb([(x % 256) as u8, 40, 30]));
        let mut out = Vec::new();
        image::DynamicImage::ImageRgb8(img)
            .write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png)
            .unwrap();
        out
    }

    struct Fake(Mutex<Vec<(String, usize, String)>>);

    impl Draw for Fake {
        fn draw(
            &self,
            _model: &str,
            prompt: &str,
            references: &[(String, Vec<u8>)],
            aspect: &str,
        ) -> Result<crate::publish::generate::Drawn, String> {
            self.0
                .lock()
                .push((prompt.to_string(), references.len(), aspect.to_string()));
            Ok(crate::publish::generate::Drawn {
                bytes: png(2048, 3640),
                cost_usd: Some(0.07),
            })
        }
    }

    #[test]
    fn a_picture_comes_in_scaled_and_named_freely() {
        let (bytes, ext, size) = take(&png(400, 300)).unwrap();
        assert_eq!((ext, size), ("png", (400, 300)));
        assert_eq!(bytes, png(400, 300), "a small one is kept as it is");
        let (_, _, size) = take(&png(5120, 2880)).unwrap();
        assert_eq!(size, (2560, 1440));
        assert!(take(b"GIF89a....").is_err());

        let dir = tempfile::tempdir().unwrap();
        let first = free_path(dir.path(), "own", "Chat window, after!", "png");
        assert_eq!(first, "images/own-chat-window-after.png");
        std::fs::create_dir_all(dir.path().join("images")).unwrap();
        std::fs::write(dir.path().join(&first), b"x").unwrap();
        assert_eq!(
            free_path(dir.path(), "own", "Chat window, after!", "png"),
            "images/own-chat-window-after-2.png"
        );
        assert_eq!(
            free_path(dir.path(), "drawn", "…", "jpg"),
            "images/drawn-picture.jpg"
        );
    }

    const IMAGE: &str = "https://upload.wikimedia.org/wikipedia/commons/a/ab/Lovelace_portrait.jpg";
    const PAGE: &str = "https://commons.wikimedia.org/wiki/File:Lovelace_portrait.jpg";

    /// A Commons file page as it reads: the picture's link and its machine-readable licence.
    fn commons(short: &str, author: &str) -> String {
        format!(
            r#"<a href="{IMAGE}"><img src="{IMAGE}"></a>
            <table><tr><td id="fileinfotpl_aut">Author</td><td><a href="/wiki/User:Ann">{author}</a></td></tr></table>
            <span class="licensetpl_short" style="display:none;">{short}</span>"#
        )
    }

    /// FCL-16: a web picture's licence comes from its own page; only public domain, CC0 and
    /// CC BY (with someone to credit) come in.
    #[test]
    fn a_web_picture_s_licence_is_read_from_its_own_page() {
        let by = licence_from_page(PAGE, &commons("CC BY 4.0", "Ann Smith"), IMAGE).unwrap();
        assert_eq!(by.name, "CC BY 4.0");
        assert_eq!(by.credit, format!("Picture: Ann Smith, CC BY 4.0, {PAGE}"));
        let pd = licence_from_page(PAGE, &commons("Public domain", ""), IMAGE).unwrap();
        assert_eq!(
            (pd.name.as_str(), pd.credit.as_str()),
            ("Public domain", "")
        );
        // Share-alike, non-commercial: refused.
        for short in ["CC BY-SA 4.0", "CC BY-NC 2.0"] {
            let refused = licence_from_page(PAGE, &commons(short, "Ann"), IMAGE).unwrap_err();
            assert!(
                refused.contains("only public domain, CC0 or CC BY"),
                "{refused}"
            );
        }
        // No licence on the page.
        let bare = format!(r#"<img src="{IMAGE}"><p>Nice picture</p>"#);
        assert!(licence_from_page(PAGE, &bare, IMAGE)
            .unwrap_err()
            .contains("gives no licence"));
        // A page that doesn't hold the picture (a search result) is not its page.
        let search = "<a href=\"https://commons.wikimedia.org/w/index.php?search=lovelace\">x</a>";
        assert!(licence_from_page(PAGE, search, IMAGE)
            .unwrap_err()
            .contains("isn't on"));
        // CC BY with nobody named to credit.
        let anonymous = format!(
            r#"<img src="{IMAGE}"><a rel="license" href="https://creativecommons.org/licenses/by/4.0/">CC BY</a>"#
        );
        assert!(licence_from_page(PAGE, &anonymous, IMAGE)
            .unwrap_err()
            .contains("names nobody"));
        // A rel="license" link to CC0, and a CC BY one with its attribution name.
        let zero = format!(
            r#"<img src="{IMAGE}"><a rel="license" href="https://creativecommons.org/publicdomain/zero/1.0/">CC0</a>"#
        );
        assert_eq!(licence_from_page(PAGE, &zero, IMAGE).unwrap().name, "CC0");
        let named = format!(
            r#"<img src="{IMAGE}"><span property="cc:attributionName">Bo Lee</span><a rel="license" href="https://creativecommons.org/licenses/by/2.0/">CC BY</a>"#
        );
        let named = licence_from_page(PAGE, &named, IMAGE).unwrap();
        assert_eq!(named.credit, format!("Picture: Bo Lee, CC BY 2.0, {PAGE}"));
    }

    /// FCL-16: the credits a project's graphics ask for go once each at the end of the
    /// description, and not again when it already gives them.
    #[test]
    fn credits_are_added_to_a_description_once() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("graphics").join("g1");
        std::fs::create_dir_all(dir.join("images")).unwrap();
        std::fs::write(dir.join("images/web-a.jpg"), b"x").unwrap();
        std::fs::write(dir.join("images/drawn-b.jpg"), b"x").unwrap();
        let credit = format!("Picture: Ann Smith, CC BY 4.0, {PAGE}");
        let web = Picture {
            file: "images/web-a.jpg".into(),
            origin: Origin::Web,
            source: credit.clone(),
            from: Some(IMAGE.into()),
            brief: None,
            model: None,
            cost_usd: None,
            licence: Some("CC BY 4.0".into()),
            page: Some(PAGE.into()),
            mark: None,
        };
        let drawn = Picture {
            file: "images/drawn-b.jpg".into(),
            origin: Origin::Drawn,
            source: String::new(),
            from: None,
            brief: Some("a portrait".into()),
            model: Some("m".into()),
            cost_usd: None,
            licence: None,
            page: None,
            mark: Some("Recreation".into()),
        };
        std::fs::write(
            dir.join(RECORD),
            serde_json::to_vec(&vec![web, drawn]).unwrap(),
        )
        .unwrap();
        // Recorded but no longer shown: no credit asked.
        assert!(credits(root.path()).is_empty());
        std::fs::write(
            dir.join(super::super::SOURCE_FILE),
            r#"{"variables": {"picture": "images/web-a.jpg"}}"#,
        )
        .unwrap();
        std::fs::write(
            dir.join(super::super::ENTRY),
            r#"<img src="images/drawn-b.jpg">"#,
        )
        .unwrap();
        assert_eq!(shown(&dir).len(), 2);
        let credits = credits(root.path());
        assert_eq!(credits, vec![credit.clone()]);
        let out = with_credits("What it shows.", &credits);
        assert_eq!(out, format!("What it shows.\n\n{credit}"));
        assert_eq!(with_credits(&out, &credits), out);
        assert_eq!(mark("RECREATION").unwrap(), "Recreation");
        assert!(mark("photo").is_err());
    }

    #[test]
    fn the_record_keeps_one_entry_per_file_and_forgets_missing_files() {
        let dir = tempfile::tempdir().unwrap();
        let own = Picture {
            file: "images/own-a.png".into(),
            origin: Origin::File,
            source: String::new(),
            from: Some("a.png".into()),
            brief: None,
            model: None,
            cost_usd: None,
            licence: None,
            page: None,
            mark: None,
        };
        std::fs::create_dir_all(dir.path().join("images")).unwrap();
        std::fs::write(dir.path().join(&own.file), b"x").unwrap();
        let bytes = record_with(dir.path(), own.clone()).unwrap();
        std::fs::write(dir.path().join(RECORD), bytes).unwrap();
        let credited = Picture {
            source: "Screenshot: example.com".into(),
            ..own.clone()
        };
        std::fs::write(
            dir.path().join(RECORD),
            record_with(dir.path(), credited.clone()).unwrap(),
        )
        .unwrap();
        assert_eq!(recorded(dir.path()), vec![credited.clone()]);
        assert_eq!(
            credited.line(),
            "images/own-a.png: credit Screenshot: example.com"
        );
        std::fs::remove_file(dir.path().join(&own.file)).unwrap();
        assert!(recorded(dir.path()).is_empty());
    }

    #[test]
    fn a_drawing_follows_the_look_and_stands_for_an_idea() {
        let look = library::look("broadsheet").unwrap();
        let fake = Fake(Mutex::new(Vec::new()));
        assert!(
            draw("robot", look, "9:16", None, "m", &fake).is_err(),
            "too short a brief"
        );
        let made = draw(
            "a robot reading a long contract",
            look,
            "9:16",
            None,
            "m",
            &fake,
        )
        .unwrap();
        assert_eq!(made.size, (1080, 1920));
        assert!(made.bytes.starts_with(&[0xFF, 0xD8, 0xFF]));
        assert_eq!(made.cost_usd, Some(0.07));
        let asked = fake.0.lock();
        let (prompt, refs, aspect) = &asked[0];
        assert_eq!((*refs, aspect.as_str()), (REFERENCES, "9:16"));
        assert!(prompt.contains(&look.ground) && prompt.contains(&look.accent));
        assert!(prompt.contains("not a photograph"));
        assert!(prompt.contains("robot reading a long contract"));
    }
}
