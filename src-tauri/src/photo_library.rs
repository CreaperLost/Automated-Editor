//! The photo library (PUB-1, 9 Dec): the user's own pictures for generated thumbnails, kept for
//! every project apart from the image library (which is illustrations for graphics): faces,
//! products, screenshots, logos. A thumbnail drawn with some of them gets them as pictures to
//! put in it, each with what it is. Pictures are copied in as they are added (PNG, JPEG or
//! WebP) and listed in `photos.json`. Thumbnails whose look is copied are kept here too, apart
//! from the people and things ([`PhotoKind`]; PUB-3).
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

const INDEX: &str = "photos.json";
/// A picture bigger than this is refused (a phone photo is a few MB).
const MAX_BYTES: u64 = 25 * 1024 * 1024;
/// Several pictures can be added at once: one at a time reads and writes the list.
static LIST: parking_lot::Mutex<()> = parking_lot::Mutex::new(());
/// Pictures sent with one drawing, at most.
pub const MAX_SENT: usize = 4;
/// A picture sent to the image model is shrunk to this on its longest side.
const SENT_LONGEST: u32 = 1536;

/// Thumbnails whose look is copied in one drawing, at most.
pub const MAX_LOOKS: usize = 3;
/// The longest label, in characters.
pub const MAX_LABEL: usize = 120;

/// What a picture is for.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "camelCase")]
pub enum PhotoKind {
    /// A person or thing to put in a drawing.
    #[default]
    Thing,
    /// A thumbnail whose look is copied, never its words or faces.
    Look,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Photo {
    pub id: String,
    /// The file in the library's folder.
    pub file: String,
    /// What it is, as the image model is told: "George's face, smiling, looking left".
    pub label: String,
    pub added: String,
    #[serde(default)]
    pub kind: PhotoKind,
    /// The topic or channel it belongs to, to find it by.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub topic: String,
    /// The character it shows from several sides on one picture, when it is a character sheet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sheet: Option<String>,
}

impl Photo {
    /// What the image model is told it is. A sheet shows someone several times over.
    pub fn told(&self) -> String {
        match &self.sheet {
            None => self.label.clone(),
            Some(name) => format!(
                "{name}, on a character sheet: the same one from several sides, to know how they \
                 look. Show them once, as the text asks, never the sheet or its gray"
            ),
        }
    }
}

/// The library's folder, beside the user's other settings.
pub fn dir() -> PathBuf {
    crate::transcript::settings::config_dir().join("photos")
}

pub fn list(dir: &Path) -> Vec<Photo> {
    crate::files::load_json::<Vec<Photo>>(&dir.join(INDEX)).unwrap_or_default()
}

fn save(dir: &Path, photos: &[Photo]) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    crate::files::save_json(&dir.join(INDEX), &photos.to_vec())
}

/// One picture by id, or by its label when only one has it.
pub fn find(dir: &Path, which: &str) -> Result<Photo, String> {
    let which = which.trim();
    let photos = list(dir);
    if let Some(p) = photos.iter().find(|p| p.id == which) {
        return Ok(p.clone());
    }
    let named: Vec<&Photo> = photos
        .iter()
        .filter(|p| p.label.eq_ignore_ascii_case(which))
        .collect();
    match named.as_slice() {
        [one] => Ok((*one).clone()),
        [] => Err(format!(
            "No photo \"{which}\" in the photo library{}",
            if photos.is_empty() {
                " (it is empty: add the user's pictures first)".to_string()
            } else {
                format!(
                    "; it has: {}",
                    photos
                        .iter()
                        .map(|p| format!("{} ({})", p.id, p.label))
                        .collect::<Vec<_>>()
                        .join(", ")
                )
            }
        )),
        _ => Err(format!("Several photos are \"{which}\": give its id")),
    }
}

/// Copies picture `source` into the library as `label`.
pub fn add(dir: &Path, source: &Path, label: &str) -> Result<Photo, String> {
    add_file(dir, source, label, PhotoKind::Thing, "")
}

/// [`add`], saying what it is for and its topic.
pub fn add_file(
    dir: &Path,
    source: &Path,
    label: &str,
    kind: PhotoKind,
    topic: &str,
) -> Result<Photo, String> {
    let size = std::fs::metadata(source)
        .map_err(|e| format!("{}: {e}", source.display()))?
        .len();
    if size > MAX_BYTES {
        return Err("The picture is over 25 MB".into());
    }
    let bytes = std::fs::read(source).map_err(|e| format!("{}: {e}", source.display()))?;
    add_bytes(dir, &bytes, label, kind, topic)
}

/// Keeps a picture's bytes in the library as `label`.
pub fn add_bytes(
    dir: &Path,
    bytes: &[u8],
    label: &str,
    kind: PhotoKind,
    topic: &str,
) -> Result<Photo, String> {
    add_kept(dir, bytes, label, kind, topic, None)
}

/// [`add_bytes`], as the character sheet of `sheet` when given.
pub fn add_kept(
    dir: &Path,
    bytes: &[u8],
    label: &str,
    kind: PhotoKind,
    topic: &str,
    sheet: Option<String>,
) -> Result<Photo, String> {
    let label = label.trim();
    if label.chars().count() < 3 || label.chars().count() > MAX_LABEL {
        return Err("Say what the picture is in 3 to 120 characters (the image model reads it): \"George's face, smiling\"".into());
    }
    let extension = match crate::publish::image_kind(bytes) {
        Some("png") => "png",
        Some("jpg") => "jpg",
        _ if bytes.len() > 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" => "webp",
        _ => return Err("Add a PNG, JPEG or WebP picture".into()),
    };
    image::load_from_memory(bytes).map_err(|e| format!("The picture could not be read: {e}"))?;
    let _one = LIST.lock();
    let mut photos = list(dir);
    let stem: String = label
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect::<String>()
        .split('-')
        .filter(|s| !s.is_empty())
        .take(5)
        .collect::<Vec<_>>()
        .join("-");
    let stem = if stem.is_empty() {
        "photo".into()
    } else {
        stem
    };
    let mut id = stem.clone();
    let mut n = 2;
    while photos.iter().any(|p| p.id == id) {
        id = format!("{stem}-{n}");
        n += 1;
    }
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let file = format!("{id}.{extension}");
    std::fs::write(dir.join(&file), bytes).map_err(|e| e.to_string())?;
    let photo = Photo {
        id,
        file,
        label: label.to_string(),
        added: chrono::Utc::now().to_rfc3339(),
        kind,
        topic: topic.trim().chars().take(40).collect(),
        sheet,
    };
    photos.push(photo.clone());
    save(dir, &photos)?;
    Ok(photo)
}

/// Keeps a thumbnail as a look to copy. One it has already is not kept twice.
pub fn add_look(dir: &Path, bytes: &[u8], label: &str, topic: &str) -> Result<Photo, String> {
    let same = |p: &Photo| {
        let file = dir.join(&p.file);
        std::fs::metadata(&file).is_ok_and(|m| m.len() == bytes.len() as u64)
            && std::fs::read(&file).is_ok_and(|kept| kept == bytes)
    };
    if let Some(kept) = list(dir)
        .into_iter()
        .find(|p| p.kind == PhotoKind::Look && same(p))
    {
        return Ok(kept);
    }
    let label: String = label.trim().chars().take(MAX_LABEL).collect();
    add_bytes(dir, bytes, &label, PhotoKind::Look, topic)
}

/// The id of the YouTube video `link` leads to.
fn youtube_id(link: &str) -> Option<String> {
    let link = url::Url::parse(link.trim()).ok()?;
    let host = link.host_str()?.to_lowercase();
    let parts: Vec<&str> = link.path_segments()?.filter(|p| !p.is_empty()).collect();
    let id = if host == "youtu.be" {
        parts.first()?.to_string()
    } else if host == "youtube.com" || host.ends_with(".youtube.com") {
        match parts.as_slice() {
            ["watch"] => link.query_pairs().find(|(k, _)| k == "v")?.1.into_owned(),
            ["shorts" | "live" | "embed", id, ..] => id.to_string(),
            _ => return None,
        }
    } else {
        return None;
    };
    let plain = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
    (id.len() == 11 && id.chars().all(plain)).then_some(id)
}

/// The middle 16:9 of a picture YouTube sends with bars above and below, as a JPEG.
fn without_bars(bytes: &[u8]) -> Result<Vec<u8>, String> {
    let img = image::load_from_memory(bytes)
        .map_err(|e| format!("The thumbnail could not be read: {e}"))?;
    let (w, h) = (img.width(), img.height());
    let img = if w * 9 < h * 16 {
        let kept = w * 9 / 16;
        img.crop_imm(0, (h - kept) / 2, w, kept)
    } else {
        img
    };
    let mut out = Vec::new();
    img.to_rgb8()
        .write_with_encoder(image::codecs::jpeg::JpegEncoder::new_with_quality(
            &mut out, 92,
        ))
        .map_err(|e| e.to_string())?;
    Ok(out)
}

/// Adds the thumbnail of the YouTube video at `link`, as a look to copy, named by its title.
pub fn add_link(dir: &Path, link: &str, topic: &str) -> Result<Photo, String> {
    let id = youtube_id(link).ok_or("Paste the link of a YouTube video")?;
    let client = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(20))
        .build()
        .map_err(|e| e.to_string())?;
    // The largest it has; older videos only have the small ones.
    let mut picture = None;
    for name in ["maxresdefault", "hq720", "hqdefault"] {
        let answer = client
            .get(format!("https://i.ytimg.com/vi/{id}/{name}.jpg"))
            .send()
            .map_err(|e| format!("Could not reach YouTube: {e}"))?;
        if answer.status().is_success() {
            picture = Some(answer.bytes().map_err(|e| e.to_string())?);
            break;
        }
    }
    let picture = picture.ok_or("YouTube has no thumbnail for that video")?;
    let title = client
        .get(format!(
            "https://www.youtube.com/oembed?format=json&url=https://www.youtube.com/watch?v={id}"
        ))
        .send()
        .ok()
        .and_then(|answer| answer.text().ok())
        .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
        .and_then(|about| {
            let title = about["title"].as_str()?.trim();
            let channel = about["author_name"].as_str().unwrap_or("").trim();
            Some(match channel {
                "" => title.to_string(),
                channel => format!("{channel}: {title}"),
            })
        })
        .filter(|title| title.chars().count() >= 3)
        .unwrap_or_else(|| format!("YouTube video {id}"));
    add_look(dir, &without_bars(&picture)?, &title, topic)
}

/// Copies a picture out of the library, to the file `to`.
pub fn save_as(dir: &Path, which: &str, to: &Path) -> Result<(), String> {
    let photo = find(dir, which)?;
    // Read whole first: `to` may be the library's own file.
    let bytes = std::fs::read(dir.join(&photo.file))
        .map_err(|e| format!("The picture could not be read: {e}"))?;
    std::fs::write(to, bytes).map_err(|e| format!("{}: {e}", to.display()))
}

/// Pictures picked for one drawing, ready to send.
#[derive(Default)]
pub struct Picked {
    /// People and things to put in it: label, MIME type, bytes.
    pub things: Vec<(String, String, Vec<u8>)>,
    /// Thumbnails whose look is copied: MIME type, bytes.
    pub looks: Vec<(String, Vec<u8>)>,
}

/// The pictures `which` names, by what each is for.
pub fn picked(dir: &Path, which: &[String]) -> Result<Picked, String> {
    let mut out = Picked::default();
    for id in which {
        let photo = find(dir, id)?;
        let (mime, bytes) = sent(dir, &photo)?;
        match photo.kind {
            PhotoKind::Thing => out.things.push((photo.told(), mime, bytes)),
            PhotoKind::Look => out.looks.push((mime, bytes)),
        }
    }
    if out.things.len() > MAX_SENT {
        return Err(format!("Give at most {MAX_SENT} photos"));
    }
    if out.looks.len() > MAX_LOOKS {
        return Err(format!("Copy the look of at most {MAX_LOOKS} thumbnails"));
    }
    Ok(out)
}

/// Takes a picture out of the library, its file too.
pub fn remove(dir: &Path, which: &str) -> Result<Photo, String> {
    let _one = LIST.lock();
    let photo = find(dir, which)?;
    let photos: Vec<Photo> = list(dir).into_iter().filter(|p| p.id != photo.id).collect();
    save(dir, &photos)?;
    let _ = std::fs::remove_file(dir.join(&photo.file));
    Ok(photo)
}

/// A picture as it is sent to an image model: a JPEG at most [`SENT_LONGEST`] on its longest
/// side, as (MIME type, bytes).
pub fn sent(dir: &Path, photo: &Photo) -> Result<(String, Vec<u8>), String> {
    let bytes = std::fs::read(dir.join(&photo.file))
        .map_err(|e| format!("The photo {} is missing: {e}", photo.id))?;
    let img = image::load_from_memory(&bytes)
        .map_err(|e| format!("The photo {} could not be read: {e}", photo.id))?;
    let img = if img.width().max(img.height()) > SENT_LONGEST {
        img.resize(
            SENT_LONGEST,
            SENT_LONGEST,
            image::imageops::FilterType::Lanczos3,
        )
    } else {
        img
    };
    let mut out = Vec::new();
    img.to_rgb8()
        .write_with_encoder(image::codecs::jpeg::JpegEncoder::new_with_quality(
            &mut out, 90,
        ))
        .map_err(|e| e.to_string())?;
    Ok(("image/jpeg".into(), out))
}

/// The pictures `which` names, with their labels, ready to send.
pub fn chosen(dir: &Path, which: &[String]) -> Result<Vec<(String, String, Vec<u8>)>, String> {
    if which.len() > MAX_SENT {
        return Err(format!("Give at most {MAX_SENT} photos"));
    }
    which
        .iter()
        .map(|w| {
            let photo = find(dir, w)?;
            let (mime, bytes) = sent(dir, &photo)?;
            Ok((photo.told(), mime, bytes))
        })
        .collect()
}

/// A board of `photos` (up to 12), numbered in order, for the agent to see: PNG.
pub fn board(dir: &Path, photos: &[Photo]) -> Result<Vec<u8>, String> {
    const TILE: u32 = 320;
    let shown: Vec<&Photo> = photos.iter().take(12).collect();
    if shown.is_empty() {
        return Err("The photo library is empty".into());
    }
    let across = shown.len().min(4) as u32;
    let rows = (shown.len() as u32).div_ceil(across);
    let mut sheet =
        image::RgbImage::from_pixel(across * TILE, rows * TILE, image::Rgb([24, 24, 27]));
    for (n, photo) in shown.iter().enumerate() {
        let Ok(img) = std::fs::read(dir.join(&photo.file))
            .map_err(|e| e.to_string())
            .and_then(|b| image::load_from_memory(&b).map_err(|e| e.to_string()))
        else {
            continue;
        };
        let fitted = img.resize(TILE - 8, TILE - 8, image::imageops::FilterType::Triangle);
        let (x, y) = ((n as u32 % across) * TILE, (n as u32 / across) * TILE);
        image::imageops::overlay(
            &mut sheet,
            &fitted.to_rgb8(),
            (x + (TILE - fitted.width()) / 2) as i64,
            (y + (TILE - fitted.height()) / 2) as i64,
        );
    }
    let mut out = Vec::new();
    image::DynamicImage::ImageRgb8(sheet)
        .write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png)
        .map_err(|e| e.to_string())?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(path: &Path, w: u32, h: u32) {
        image::RgbImage::from_pixel(w, h, image::Rgb([200, 120, 90]))
            .save(path)
            .unwrap();
    }

    #[test]
    fn photos_are_added_found_sent_small_and_removed() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("photos");
        let face = tmp.path().join("me.png");
        png(&face, 3000, 2000);
        let a = add(&dir, &face, "George's face, smiling").unwrap();
        assert_eq!(a.id, "george-s-face-smiling");
        let b = add(&dir, &face, "George's face, smiling").unwrap();
        assert_eq!(b.id, "george-s-face-smiling-2");
        assert_eq!(list(&dir).len(), 2);
        // By id, or by a label only one has.
        assert_eq!(find(&dir, &b.id).unwrap(), b);
        assert!(find(&dir, "george's face, smiling")
            .unwrap_err()
            .contains("Several"));
        assert!(find(&dir, "a cat")
            .unwrap_err()
            .contains("it has: george-s-face-smiling"));
        let sent = chosen(&dir, &[a.id.clone()]).unwrap();
        let small = image::load_from_memory(&sent[0].2).unwrap();
        assert_eq!((small.width(), small.height()), (1536, 1024));
        assert_eq!(sent[0].0, "George's face, smiling");
        assert!(board(&dir, &list(&dir)).is_ok());
        remove(&dir, &a.id).unwrap();
        assert_eq!(list(&dir), vec![b.clone()]);
        assert!(!dir.join(&a.file).exists());
        // Not a picture, or no label.
        let text = tmp.path().join("notes.txt");
        std::fs::write(&text, "hello").unwrap();
        assert!(add(&dir, &text, "Some notes").is_err());
        assert!(add(&dir, &face, "").is_err());
        assert!(chosen(&dir, &vec![b.id.clone(); 5]).is_err());
    }

    #[test]
    fn looks_are_kept_apart_from_people_and_things() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("a.png");
        png(&file, 640, 360);
        let dir = tmp.path().join("photos");
        let face = add(&dir, &file, "My face").unwrap();
        let look = add_file(&dir, &file, "Yellow words", PhotoKind::Look, " gta ").unwrap();
        assert_eq!((look.kind, look.topic.as_str()), (PhotoKind::Look, "gta"));
        let out = picked(&dir, &[look.id.clone(), face.id]).unwrap();
        assert_eq!((out.things.len(), out.looks.len()), (1, 1));
        assert!(picked(&dir, &vec![look.id; 4]).is_err());
        // A thumbnail is saved once, whatever it is called the second time, and copied out whole.
        let bytes = std::fs::read(&file).unwrap();
        let again = add_look(&dir, &bytes, "Another name", "").unwrap();
        assert_eq!((again.id.as_str(), list(&dir).len()), ("yellow-words", 2));
        let out = tmp.path().join("out.png");
        save_as(&dir, &again.id, &out).unwrap();
        assert_eq!(std::fs::read(&out).unwrap(), bytes);
        save_as(&dir, &again.id, &dir.join(&again.file)).unwrap();
        assert_eq!(std::fs::read(dir.join(&again.file)).unwrap(), bytes);
        // One saved before there were kinds is a thing.
        let old: Photo = serde_json::from_str(
            r#"{"id":"a","file":"a.png","label":"A car","added":"2026-12-09"}"#,
        )
        .unwrap();
        assert_eq!(old.kind, PhotoKind::Thing);
    }

    #[test]
    fn a_youtube_link_gives_its_video_and_nothing_else_does() {
        for link in [
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ&t=4",
            "https://youtu.be/dQw4w9WgXcQ?si=x",
            "https://m.youtube.com/shorts/dQw4w9WgXcQ",
        ] {
            assert_eq!(youtube_id(link).as_deref(), Some("dQw4w9WgXcQ"), "{link}");
        }
        for link in [
            "https://youtube.com/@someone",
            "https://example.com/watch?v=dQw4w9WgXcQ",
            "https://youtu.be/../../x",
            "not a link",
        ] {
            assert_eq!(youtube_id(link), None, "{link}");
        }
        // The bars of YouTube's 4:3 picture go.
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("a.png");
        png(&file, 480, 360);
        let cut = without_bars(&std::fs::read(&file).unwrap()).unwrap();
        assert_eq!(crate::publish::image_size(&cut), Some((480, 270)));
    }
}
