//! The thumbnail studio's pictures (PUB-3): every thumbnail drawn, changed, taken from the edit or
//! picked from a file for one video, kept side by side in `publish/drawings/`. Keeping one never
//! makes it the video's thumbnail; that is the user's own choice (`set_thumbnail`). A removed one
//! can be put back until the next is removed.
use super::{check_target, digest, dir, fitted, package, thumbnail_path};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

const FOLDER: &str = "drawings";
const INDEX: &str = "drawings.json";
/// Several drawings end at once: one at a time reads and writes the list.
static LIST: parking_lot::Mutex<()> = parking_lot::Mutex::new(());

/// Where a picture came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    /// Drawn from words and pictures.
    Drawn,
    /// Another one, changed with words.
    Changed,
    /// A file of the user's.
    Picture,
    /// A frame of the edit.
    Frame,
    /// The thumbnail the video had before the studio knew of it.
    Earlier,
}

/// What a picture was made from.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct About {
    /// What was asked for.
    pub asked: String,
    /// The words on it.
    pub words: String,
    /// What the library's pictures sent with it were, by their labels.
    pub pictures: Vec<String>,
    /// The drawing it was changed from.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
    /// The library's picture it was changed from.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from_photo: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cost_usd: Option<f64>,
    /// What to look at before using it.
    pub notes: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Drawing {
    /// The video's id and the picture's digest, so the same picture is kept once.
    pub id: String,
    /// `video`, or a short's id.
    pub target: String,
    /// Its place in the order they were made, from 1.
    pub number: u32,
    pub file: String,
    pub kind: Kind,
    pub about: About,
    pub at: String,
    #[serde(default)]
    pub removed: bool,
}

fn folder(root: &Path) -> PathBuf {
    dir(root).join(FOLDER)
}

fn read(root: &Path) -> Result<Vec<Drawing>, String> {
    let all: Option<Vec<Drawing>> = crate::files::read_json(&folder(root).join(INDEX))?;
    Ok(all.unwrap_or_default())
}

fn save(root: &Path, all: &[Drawing]) -> Result<(), String> {
    std::fs::create_dir_all(folder(root)).map_err(|e| e.to_string())?;
    crate::files::save_json(&folder(root).join(INDEX), &all.to_vec())
}

fn id_of(target: &str, bytes: &[u8]) -> String {
    format!("{target}-{}", digest(bytes))
}

/// Keeps `bytes` (a PNG or JPEG) as a picture of `target`. One it has already is not kept twice;
/// a removed one comes back.
pub fn keep(
    root: &Path,
    target: &str,
    kind: Kind,
    about: About,
    bytes: &[u8],
) -> Result<Drawing, String> {
    check_target(target)?;
    let (bytes, ext) = fitted(bytes)?;
    let id = id_of(target, &bytes);
    let _one = LIST.lock();
    // A project deleted while its picture was drawn does not come back as a folder.
    if !root.is_dir() {
        return Err("The project's folder is gone".into());
    }
    let mut all = read(root)?;
    if let Some(at) = all.iter().position(|d| d.id == id) {
        if all[at].removed {
            all[at].removed = false;
            save(root, &all)?;
        }
        return Ok(all[at].clone());
    }
    let number = all
        .iter()
        .filter(|d| d.target == target)
        .map(|d| d.number)
        .max()
        .unwrap_or(0)
        + 1;
    let file = format!("{id}.{ext}");
    std::fs::create_dir_all(folder(root)).map_err(|e| e.to_string())?;
    crate::files::write_atomic(&folder(root).join(&file), &bytes)?;
    let drawing = Drawing {
        id,
        target: target.into(),
        number,
        file,
        kind,
        about,
        at: chrono::Utc::now().to_rfc3339(),
        removed: false,
    };
    all.push(drawing.clone());
    save(root, &all)?;
    Ok(drawing)
}

/// `target`'s pictures, newest first.
pub fn list(root: &Path, target: &str) -> Result<Vec<Drawing>, String> {
    let mut all = read(root)?;
    all.retain(|d| d.target == target && !d.removed);
    all.sort_by_key(|d| std::cmp::Reverse(d.number));
    Ok(all)
}

/// The bytes of `target`'s thumbnail as it is now.
fn thumbnail_now(root: &Path, target: &str) -> Option<Vec<u8>> {
    std::fs::read(thumbnail_path(root, &package(root, target))?).ok()
}

/// The id of the picture that is `target`'s thumbnail now.
pub fn in_use(root: &Path, target: &str) -> Option<String> {
    thumbnail_now(root, target).map(|bytes| id_of(target, &bytes))
}

/// Keeps `target`'s thumbnail among its pictures when it is not there yet (set on the Export page
/// or by an agent), so choosing another never loses it.
pub fn adopt(root: &Path, target: &str) -> Result<(), String> {
    let Some(bytes) = thumbnail_now(root, target) else {
        return Ok(());
    };
    let id = id_of(target, &bytes);
    if read(root)?.iter().any(|d| d.id == id && !d.removed) {
        return Ok(());
    }
    keep(root, target, Kind::Earlier, About::default(), &bytes).map(|_| ())
}

fn find(all: &[Drawing], id: &str) -> Result<usize, String> {
    all.iter()
        .position(|d| d.id == id)
        .ok_or_else(|| "That picture is no longer there".to_string())
}

/// The picture and its bytes.
pub fn load(root: &Path, id: &str) -> Result<(Drawing, Vec<u8>), String> {
    let all = read(root)?;
    let drawing = all[find(&all, id)?].clone();
    let bytes = std::fs::read(folder(root).join(&drawing.file))
        .map_err(|e| format!("The picture could not be read: {e}"))?;
    Ok((drawing, bytes))
}

/// Takes a picture out of the list. Its file stays until the next one is removed, so
/// [`restore`] can put it back. The one in use is refused.
pub fn remove(root: &Path, id: &str) -> Result<Drawing, String> {
    let _one = LIST.lock();
    let mut all = read(root)?;
    let gone = all[find(&all, id)?].clone();
    if in_use(root, &gone.target).as_deref() == Some(id) {
        return Err("This is the video's thumbnail: use another one, or none, first".into());
    }
    let (earlier, mut left): (Vec<Drawing>, Vec<Drawing>) =
        all.drain(..).partition(|d| d.removed && d.id != id);
    for d in left.iter_mut().filter(|d| d.id == id) {
        d.removed = true;
    }
    save(root, &left)?;
    for d in earlier {
        let _ = std::fs::remove_file(folder(root).join(&d.file));
    }
    Ok(gone)
}

/// Puts back the picture removed last.
pub fn restore(root: &Path, id: &str) -> Result<Drawing, String> {
    let _one = LIST.lock();
    let mut all = read(root)?;
    let at = find(&all, id)?;
    all[at].removed = false;
    save(root, &all)?;
    Ok(all[at].clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(shade: u8) -> Vec<u8> {
        let mut out = Vec::new();
        image::DynamicImage::ImageRgb8(image::RgbImage::from_pixel(
            1280,
            720,
            image::Rgb([shade, 40, 60]),
        ))
        .write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png)
        .unwrap();
        out
    }

    fn drawn(root: &Path, shade: u8) -> Drawing {
        keep(root, "video", Kind::Drawn, About::default(), &png(shade)).unwrap()
    }

    #[test]
    fn a_kept_drawing_is_not_the_thumbnail_until_it_is_chosen() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let a = drawn(root, 10);
        let b = drawn(root, 20);
        assert_eq!((a.number, b.number), (1, 2));
        assert_eq!(in_use(root, "video"), None);
        // Newest first; the same picture once.
        let ids: Vec<String> = list(root, "video")
            .unwrap()
            .into_iter()
            .map(|d| d.id)
            .collect();
        assert_eq!(ids, [b.id.clone(), a.id.clone()]);
        assert_eq!(drawn(root, 10).id, a.id);
        assert!(list(root, "short-1").unwrap().is_empty());
        crate::publish::set_thumbnail(root, "video", &load(root, &a.id).unwrap().1).unwrap();
        assert_eq!(in_use(root, "video"), Some(a.id));
    }

    #[test]
    fn a_removed_drawing_comes_back_until_the_next_is_removed() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let (a, b, c) = (drawn(root, 10), drawn(root, 20), drawn(root, 30));
        remove(root, &a.id).unwrap();
        assert_eq!(list(root, "video").unwrap().len(), 2);
        restore(root, &a.id).unwrap();
        assert_eq!(list(root, "video").unwrap().len(), 3);
        remove(root, &a.id).unwrap();
        remove(root, &b.id).unwrap();
        assert!(restore(root, &a.id).is_err());
        assert!(!folder(root).join(&a.file).exists());
        // The one in use stays.
        crate::publish::set_thumbnail(root, "video", &load(root, &c.id).unwrap().1).unwrap();
        assert!(remove(root, &c.id).is_err());
        crate::publish::clear_thumbnail(root, "video").unwrap();
        assert_eq!(in_use(root, "video"), None);
        remove(root, &c.id).unwrap();
    }

    #[test]
    fn a_thumbnail_set_elsewhere_joins_the_drawings() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        adopt(root, "video").unwrap();
        assert!(list(root, "video").unwrap().is_empty());
        crate::publish::set_thumbnail(root, "video", &png(90)).unwrap();
        adopt(root, "video").unwrap();
        adopt(root, "video").unwrap();
        let all = list(root, "video").unwrap();
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].kind, Kind::Earlier);
        assert_eq!(in_use(root, "video"), Some(all[0].id.clone()));
    }
}
