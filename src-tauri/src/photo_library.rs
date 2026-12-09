//! The photo library (PUB-1, 9 Dec): the user's own pictures for generated thumbnails, kept for
//! every project apart from the image library (which is illustrations for graphics): faces,
//! products, screenshots, logos. A thumbnail drawn with some of them gets them as pictures to
//! put in it, each with what it is. Pictures are copied in as they are added (PNG, JPEG or
//! WebP) and listed in `photos.json`.
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

const INDEX: &str = "photos.json";
/// A picture bigger than this is refused (a phone photo is a few MB).
const MAX_BYTES: u64 = 25 * 1024 * 1024;
/// Pictures sent with one drawing, at most.
pub const MAX_SENT: usize = 4;
/// A picture sent to the image model is shrunk to this on its longest side.
const SENT_LONGEST: u32 = 1536;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Photo {
    pub id: String,
    /// The file in the library's folder.
    pub file: String,
    /// What it is, as the image model is told: "George's face, smiling, looking left".
    pub label: String,
    pub added: String,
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
    let label = label.trim();
    if label.chars().count() < 3 || label.chars().count() > 120 {
        return Err("Say what the picture is in 3 to 120 characters (the image model reads it): \"George's face, smiling\"".into());
    }
    let size = std::fs::metadata(source)
        .map_err(|e| format!("{}: {e}", source.display()))?
        .len();
    if size > MAX_BYTES {
        return Err("The picture is over 25 MB".into());
    }
    let bytes = std::fs::read(source).map_err(|e| format!("{}: {e}", source.display()))?;
    let extension = match crate::publish::image_kind(&bytes) {
        Some("png") => "png",
        Some("jpg") => "jpg",
        _ if bytes.len() > 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" => "webp",
        _ => return Err("Add a PNG, JPEG or WebP picture".into()),
    };
    image::load_from_memory(&bytes).map_err(|e| format!("The picture could not be read: {e}"))?;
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
    std::fs::write(dir.join(&file), &bytes).map_err(|e| e.to_string())?;
    let photo = Photo {
        id,
        file,
        label: label.to_string(),
        added: chrono::Utc::now().to_rfc3339(),
    };
    photos.push(photo.clone());
    save(dir, &photos)?;
    Ok(photo)
}

/// Takes a picture out of the library, its file too.
pub fn remove(dir: &Path, which: &str) -> Result<Photo, String> {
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
            Ok((photo.label, mime, bytes))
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
}
