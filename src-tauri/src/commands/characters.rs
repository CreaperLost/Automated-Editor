//! Settings › Characters (GEN-2): the series' cast the agent casts from, made and changed by
//! hand. Every change goes through `character_library`; the maker blocks stay the agent's.
use crate::character_library::{self as library, Change, Character};
use serde::Serialize;
use std::path::{Path, PathBuf};

/// A character as the Characters page lists it.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CharacterView {
    pub id: String,
    pub name: String,
    pub voice: String,
    pub note: String,
    /// Its look references' file names.
    pub looks: Vec<String>,
    /// The shot makers with a block of settings for it (read-only here).
    pub makers: Vec<String>,
    /// The first look reference, small, as a `data:` URL; None with no pictures.
    pub picture: Option<String>,
}

/// One look reference, to show.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LookPicture {
    pub file: String,
    /// A `data:` URL.
    pub src: String,
}

/// Widest side of a list thumbnail and of a picture on a character's page.
const LIST_SIDE: u32 = 160;
const PAGE_SIDE: u32 = 360;

/// A picture as a `data:` URL: PNG and JPEG made small; WebP and SVG as they are (the app
/// decodes neither).
fn picture(path: &Path, side: u32) -> Result<String, String> {
    use base64::Engine;
    let encode = |bytes: &[u8]| base64::engine::general_purpose::STANDARD.encode(bytes);
    let extension = path
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    if extension == "svg" || extension == "webp" {
        let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let mime = if extension == "svg" {
            "image/svg+xml"
        } else {
            "image/webp"
        };
        return Ok(format!("data:{mime};base64,{}", encode(&bytes)));
    }
    let small = image::open(path)
        .map_err(|e| format!("{}: {e}", path.display()))?
        .thumbnail(side, side);
    let mut png = std::io::Cursor::new(Vec::new());
    small
        .write_to(&mut png, image::ImageFormat::Png)
        .map_err(|e| e.to_string())?;
    Ok(format!("data:image/png;base64,{}", encode(png.get_ref())))
}

fn view(dir: &Path, character: Character) -> CharacterView {
    let picture = character
        .looks
        .first()
        .and_then(|look| picture(&library::look_path(dir, &character, look), LIST_SIDE).ok());
    CharacterView {
        picture,
        makers: character.makers.keys().cloned().collect(),
        id: character.id,
        name: character.name,
        voice: character.voice,
        note: character.note,
        looks: character.looks,
    }
}

pub fn characters_list_impl(dir: &Path) -> Vec<CharacterView> {
    library::list(dir)
        .into_iter()
        .map(|c| view(dir, c))
        .collect()
}

/// Character `id`'s look references; one that can't be read is left out.
pub fn character_pictures_impl(dir: &Path, id: &str) -> Result<Vec<LookPicture>, String> {
    let character = library::find(dir, id)?;
    Ok(character
        .looks
        .iter()
        .filter_map(|look| {
            let src = picture(&library::look_path(dir, &character, look), PAGE_SIDE).ok()?;
            Some(LookPicture {
                file: look.clone(),
                src,
            })
        })
        .collect())
}

/// The voices a character can pick, from the code (no key, no network).
pub fn character_voices_impl() -> Vec<crate::faceless::voices::VoiceChoice> {
    crate::faceless::voices::choices()
}

/// Makes a character (`id` None) or changes character `id`: its name, voice and note.
pub fn character_save_impl(
    dir: &Path,
    id: Option<&str>,
    name: &str,
    voice: &str,
    note: &str,
) -> Result<CharacterView, String> {
    let change = Change {
        voice: Some(voice.to_string()),
        note: Some(note.to_string()),
        ..Default::default()
    };
    match id {
        Some(id) => {
            if library::find(dir, id)?.name != name.trim() {
                library::rename(dir, id, name)?;
            }
        }
        // `save` changes a character of the same name: a new one must not.
        None => {
            if library::find(dir, name).is_ok() {
                return Err(format!(
                    "There is already a character called {}",
                    name.trim()
                ));
            }
        }
    }
    Ok(view(dir, library::save(dir, name, change, &[])?))
}

/// Copies pictures `paths` in as character `id`'s look references.
pub fn character_looks_add_impl(
    dir: &Path,
    id: &str,
    paths: &[String],
) -> Result<CharacterView, String> {
    let name = library::find(dir, id)?.name;
    let paths: Vec<PathBuf> = paths.iter().map(PathBuf::from).collect();
    Ok(view(
        dir,
        library::save(dir, &name, Change::default(), &paths)?,
    ))
}

/// Gives the character of sheet `id` (of the photo library `photos`) that sheet as a look
/// reference; one not in the cast yet joins it.
pub fn character_from_sheet_impl(
    dir: &Path,
    photos: &Path,
    id: &str,
) -> Result<CharacterView, String> {
    let photo = crate::photo_library::find(photos, id)?;
    let name = photo.sheet.ok_or("That picture is no character sheet")?;
    let path = photos.join(&photo.file);
    // The same sheet is not kept twice.
    if let Ok(there) = library::find(dir, &name) {
        let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let has = there.looks.iter().any(|look| {
            std::fs::read(library::look_path(dir, &there, look)).is_ok_and(|kept| kept == bytes)
        });
        if has {
            return Ok(view(dir, there));
        }
    }
    let saved = library::save(dir, &name, Change::default(), &[path])?;
    Ok(view(dir, saved))
}

pub fn character_look_remove_impl(
    dir: &Path,
    id: &str,
    look: &str,
) -> Result<CharacterView, String> {
    Ok(view(dir, library::remove_look(dir, id, look)?))
}

pub fn character_remove_impl(dir: &Path, id: &str) -> Result<(), String> {
    library::remove(dir, id).map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_characters_page_makes_changes_and_removes_a_character() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().join("characters");
        assert!(characters_list_impl(&dir).is_empty());
        let made = character_save_impl(&dir, None, " Mara ", "alloy", "a tired inventor").unwrap();
        assert_eq!((made.name.as_str(), made.voice.as_str()), ("Mara", "alloy"));
        assert!(made.picture.is_none());
        // A second "mara" is refused, not merged into the first.
        assert!(character_save_impl(&dir, None, "mara", "", "").is_err());

        // Pictures: a PNG made small, an SVG as it is.
        let png = temp.path().join("front.png");
        image::RgbaImage::from_pixel(800, 400, image::Rgba([200, 40, 40, 255]))
            .save(&png)
            .unwrap();
        let svg = temp.path().join("side.svg");
        std::fs::write(&svg, "<svg xmlns='http://www.w3.org/2000/svg'/>").unwrap();
        let paths = [png.display().to_string(), svg.display().to_string()];
        let with = character_looks_add_impl(&dir, &made.id, &paths).unwrap();
        assert_eq!(with.looks, ["front.png", "side.svg"]);
        let thumb = with.picture.as_deref().unwrap();
        assert!(thumb.starts_with("data:image/png;base64,"));
        let pictures = character_pictures_impl(&dir, &made.id).unwrap();
        assert_eq!(pictures.len(), 2);
        assert!(pictures[1].src.starts_with("data:image/svg+xml;base64,"));

        // A new name, voice and note; the id and pictures stay.
        let changed = character_save_impl(&dir, Some(&made.id), "Mara Vell", "nova", "").unwrap();
        assert_eq!(
            (
                changed.id.as_str(),
                changed.voice.as_str(),
                changed.note.as_str()
            ),
            ("mara", "nova", "")
        );
        assert_eq!(changed.looks.len(), 2);
        // A sheet from the thumbnail studio joins the character of its name, once.
        let photos = temp.path().join("photos");
        let bytes = std::fs::read(&png).unwrap();
        let add = |name: Option<&str>| {
            crate::photo_library::add_kept(
                &photos,
                &bytes,
                "A sheet",
                Default::default(),
                "",
                name.map(String::from),
            )
            .unwrap()
            .id
        };
        let sheet = add(Some("Joe"));
        for _ in 0..2 {
            let joe = character_from_sheet_impl(&dir, &photos, &sheet).unwrap();
            assert_eq!((joe.name.as_str(), joe.looks.len()), ("Joe", 1));
        }
        assert!(character_from_sheet_impl(&dir, &photos, &add(None)).is_err());
        character_remove_impl(&dir, "joe").unwrap();
        let fewer = character_look_remove_impl(&dir, &made.id, "front.png").unwrap();
        assert_eq!(fewer.looks, ["side.svg"]);
        assert!(fewer.picture.unwrap().starts_with("data:image/svg+xml"));

        character_remove_impl(&dir, &made.id).unwrap();
        assert!(characters_list_impl(&dir).is_empty());
        assert!(character_save_impl(&dir, Some("mara"), "Mara", "", "").is_err());
    }
}
